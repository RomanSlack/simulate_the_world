//! `AtmosphereParams`: the whole clear-air model in a few numbers (spec, Outputs).

/// Representative wavelengths of the three channels, nm. Hillaire 2020 and Bruneton 2017
/// use 680/550/440; the direct-beam transmittance of the Rec.709 red and blue channels
/// (CIE-weighted over the solar spectrum) matches monochromatic 630 and 445 nm, so the
/// fitted parameter set uses those (atmosphere-0003, experiments.jsonl).
pub const WAVELENGTHS_NM: [f64; 3] = [630.0, 550.0, 445.0];

/// Ground albedo the sky uses when no surface layer supplies one (the reference scenes'
/// Lambertian 0.3). Not part of [`AtmosphereParams`]: the albedo is per frame and the
/// multiple-scattering LUT carries an albedo-proportional layer instead (ADR 0016).
pub const DEFAULT_GROUND_ALBEDO: [f32; 3] = [0.3; 3];

/// Half angle of the aerosol forward peak that the delta-M truncation treats as unscattered
/// for multiply scattered light (atmosphere-0009): within 10 deg the sky radiance a ray
/// scatters into itself is close to its own radiance, so that scattering changes nothing.
pub const FORWARD_PEAK_DEG: f64 = 10.0;

/// Number of entries of a [`MiePhaseTable`].
pub const MIE_PHASE_TABLE_SIZE: usize = 256;

/// Tabulated aerosol phase function per channel (1/sr). Entry i is at scattering angle
/// pi (i / (N - 1))^2, so a quarter of the entries lie inside 9 deg, where the
/// diffraction peak of coarse particles is (atmosphere-0004).
#[derive(Debug, PartialEq)]
pub struct MiePhaseTable {
    pub source: &'static str,
    pub values: [[f32; 3]; MIE_PHASE_TABLE_SIZE],
}

impl MiePhaseTable {
    /// Linear interpolation in the table's own angle mapping (what the GPU sampler does).
    pub fn eval(&self, cos_theta: f64) -> [f64; 3] {
        let x = (cos_theta.clamp(-1.0, 1.0).acos() / std::f64::consts::PI).sqrt() * (MIE_PHASE_TABLE_SIZE - 1) as f64;
        let i = (x.floor() as usize).min(MIE_PHASE_TABLE_SIZE - 2);
        let f = x - i as f64;
        [0, 1, 2].map(|c| self.values[i][c] as f64 * (1.0 - f) + self.values[i + 1][c] as f64 * f)
    }
}

/// Clear-air model. Versioned: a change is a world change (determinism hash).
///
/// Geometry is a sphere fitted under the camera (spec, "Planet shape"): `bottom_radius_m`
/// is the radius of the local ground and `ground_altitude_m` its altitude above sea
/// level. Rayleigh and ozone profiles are defined above sea level; the aerosol profile
/// is defined above the local ground (atmosphere-0002 decision, matching libRadtran,
/// which also places aerosol relative to the model surface).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AtmosphereParams {
    pub version: u32,
    /// Radius of the sphere at the local ground (m).
    pub bottom_radius_m: f32,
    /// Altitude of that ground above sea level (m).
    pub ground_altitude_m: f32,
    /// Altitude of the top of the modelled atmosphere above sea level (m).
    pub top_altitude_m: f32,
    /// Rayleigh scattering at sea level (1/m) and scale height (m).
    pub rayleigh_scattering: [f32; 3],
    pub rayleigh_scale_height_m: f32,
    /// Aerosol scattering and extinction at the local ground (1/m), scale height (m),
    /// Henyey-Greenstein asymmetry g.
    pub mie_scattering: [f32; 3],
    pub mie_extinction: [f32; 3],
    pub mie_scale_height_m: f32,
    pub mie_g: f32,
    /// Tabulated aerosol phase function; `None` means Henyey-Greenstein with `mie_g`.
    pub mie_phase_table: Option<&'static MiePhaseTable>,
    /// Ozone absorption at the tent peak (1/m), peak altitude above sea level and half width (m).
    pub ozone_absorption: [f32; 3],
    pub ozone_peak_m: f32,
    pub ozone_half_width_m: f32,
}

impl AtmosphereParams {
    /// The published Earth constants of Hillaire 2020 / Bruneton 2017 (sphere 6,360 km,
    /// top 100 km, aerosol from sea level, AOD 0.0053). Used to check the implementation
    /// against the papers; not the Natural Present sky.
    pub fn hillaire2020() -> Self {
        Self {
            version: 2,
            bottom_radius_m: 6_360_000.0,
            ground_altitude_m: 0.0,
            top_altitude_m: 100_000.0,
            rayleigh_scattering: [5.802e-6, 13.558e-6, 33.1e-6],
            rayleigh_scale_height_m: 8_000.0,
            mie_scattering: [3.996e-6; 3],
            mie_extinction: [4.44e-6; 3],
            mie_scale_height_m: 1_200.0,
            mie_g: 0.8,
            mie_phase_table: None,
            ozone_absorption: [0.650e-6, 1.881e-6, 0.085e-6],
            ozone_peak_m: 25_000.0,
            ozone_half_width_m: 15_000.0,
        }
    }

    /// Natural Present clear sky over the Salt Lake Valley floor (1,300 m), fitted to the
    /// libRadtran reference atmosphere of atmosphere-0002 (afglms gases, OPAC continental
    /// clean aerosol at AOD 0.082 above the local ground; reference ground albedo 0.3) by
    /// `STW_ATMO_WL=630,550,445 layers/atmosphere/tools/reference/derive_params.py`. Radius: libRadtran's 6,370 km
    /// plus the site altitude, so the reference comparison shares one geometry.
    pub fn natural_present_slc() -> Self {
        Self {
            version: 2,
            bottom_radius_m: 6_371_300.0,
            ground_altitude_m: 1_300.0,
            top_altitude_m: 100_000.0,
            rayleigh_scattering: [6.8068e-6, 11.8322e-6, 28.2239e-6],
            rayleigh_scale_height_m: 8_268.5,
            mie_scattering: [22.790e-6, 27.267e-6, 35.438e-6],
            mie_extinction: [24.292e-6, 28.897e-6, 37.272e-6],
            mie_scale_height_m: 2_837.3,
            mie_g: 0.685, // 550 nm column value; 0.676 at 630, 0.698 at 445
            // The OPAC mixture's phase function itself (11x a single HG lobe at 0 deg, 2.3x
            // at 180 deg); its asymmetry is the g above (atmosphere-0004).
            mie_phase_table: Some(&crate::phase_table::OPAC_CONTINENTAL_CLEAN),
            ozone_absorption: [2.50643e-6, 1.92271e-6, 0.35053e-6],
            ozone_peak_m: 25_000.0,
            ozone_half_width_m: 15_000.0,
        }
    }

    /// The same atmosphere with its ground at sea level (limb scene: the tangent points of
    /// a 400 km limb view lie about 2,000 km from the camera, over generic terrain).
    pub fn natural_present_sea_level() -> Self {
        Self { bottom_radius_m: 6_370_000.0, ground_altitude_m: 0.0, ..Self::natural_present_slc() }
    }

    /// The aerosol phase table the GPU uses: the tabulated function, or Henyey-Greenstein
    /// with `mie_g` sampled at the table's angles.
    pub fn mie_phase_values(&self) -> [[f32; 3]; MIE_PHASE_TABLE_SIZE] {
        if let Some(t) = self.mie_phase_table {
            return t.values;
        }
        let g = self.mie_g as f64;
        std::array::from_fn(|i| {
            let th = std::f64::consts::PI * (i as f64 / (MIE_PHASE_TABLE_SIZE - 1) as f64).powi(2);
            let k = 1.0 + g * g - 2.0 * g * th.cos();
            [((1.0 - g * g) / (4.0 * std::f64::consts::PI * k * k.sqrt())) as f32; 3]
        })
    }

    /// Fraction of aerosol scattering within [`FORWARD_PEAK_DEG`] of the forward direction,
    /// per channel: the part of the phase function the delta-M truncation keeps in the beam
    /// (atmosphere-0009). 0.13 for the OPAC table.
    pub fn mie_forward_fraction(&self) -> [f32; 3] {
        let th_max = FORWARD_PEAK_DEG.to_radians();
        let n = 2000;
        let mut f = [0.0f64; 3];
        for i in 0..n {
            let th = th_max * (i as f64 + 0.5) / n as f64;
            let p = match self.mie_phase_table {
                Some(t) => t.eval(th.cos()),
                None => {
                    let g = self.mie_g as f64;
                    let k = 1.0 + g * g - 2.0 * g * th.cos();
                    [(1.0 - g * g) / (4.0 * std::f64::consts::PI * k * k.sqrt()); 3]
                }
            };
            for c in 0..3 {
                f[c] += 2.0 * std::f64::consts::PI * p[c] * th.sin() * th_max / n as f64;
            }
        }
        f.map(|x| x as f32)
    }

    pub fn top_radius_m(&self) -> f64 {
        self.bottom_radius_m as f64 + (self.top_altitude_m as f64 - self.ground_altitude_m as f64)
    }

    /// Stable 64-bit hash of every field (FNV-1a over the little-endian bits), used to
    /// skip LUT recomputation when nothing changed.
    pub fn hash(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        let mut eat = |bits: u32| {
            for b in bits.to_le_bytes() {
                h ^= b as u64;
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        eat(self.version);
        for v in self.scalars() {
            eat(v.to_bits());
        }
        if let Some(t) = self.mie_phase_table {
            for v in t.values.iter().flatten() {
                eat(v.to_bits());
            }
        }
        h
    }

    fn scalars(&self) -> Vec<f32> {
        let mut v = vec![
            self.bottom_radius_m,
            self.ground_altitude_m,
            self.top_altitude_m,
            self.rayleigh_scale_height_m,
            self.mie_scale_height_m,
            self.mie_g,
            self.ozone_peak_m,
            self.ozone_half_width_m,
        ];
        for a in [
            self.rayleigh_scattering,
            self.mie_scattering,
            self.mie_extinction,
            self.ozone_absorption,
        ] {
            v.extend_from_slice(&a);
        }
        v
    }
}

/// GPU layout of the parameters (`AtmosphereGpu` in shaders/atmosphere.slang), km units.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct AtmosphereGpu {
    pub rayleigh: [f32; 4],
    pub mie_sca: [f32; 4],
    pub mie_ext: [f32; 4],
    pub ozone: [f32; 4],
    /// xyz: aerosol forward-peak fraction (delta-M, atmosphere-0009); w: ozone tent half width (km).
    pub misc: [f32; 4],
    pub radii: [f32; 4],
    pub steps: [u32; 4],
}

impl AtmosphereGpu {
    pub fn new(p: &AtmosphereParams, transmittance_steps: u32, multiscatter_steps: u32) -> Self {
        let km = |a: [f32; 3], w: f32| [a[0] * 1e3, a[1] * 1e3, a[2] * 1e3, w];
        Self {
            rayleigh: km(p.rayleigh_scattering, p.rayleigh_scale_height_m * 1e-3),
            mie_sca: km(p.mie_scattering, p.mie_scale_height_m * 1e-3),
            mie_ext: km(p.mie_extinction, p.mie_g),
            ozone: km(p.ozone_absorption, p.ozone_peak_m * 1e-3),
            misc: {
                let f = p.mie_forward_fraction();
                [f[0], f[1], f[2], p.ozone_half_width_m * 1e-3]
            },
            radii: [
                p.bottom_radius_m * 1e-3,
                (p.top_radius_m() * 1e-3) as f32,
                p.ground_altitude_m * 1e-3,
                0.0,
            ],
            steps: [transmittance_steps, multiscatter_steps, 0, 0],
        }
    }
}
