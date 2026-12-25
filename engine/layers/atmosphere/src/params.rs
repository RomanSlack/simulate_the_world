//! `AtmosphereParams`: the whole clear-air model in a few numbers (spec, Outputs).

use std::sync::LazyLock;

/// Representative wavelengths of the three channels, nm. Hillaire 2020 and Bruneton 2017
/// use 680/550/440; the direct-beam transmittance of the Rec.709 red and blue channels
/// (CIE-weighted over the solar spectrum) matches monochromatic 630 and 445 nm, so the
/// fitted parameter set uses those (atmosphere-0003, experiments.jsonl).
pub const WAVELENGTHS_NM: [f64; 3] = [630.0, 550.0, 445.0];

/// Ground albedo the sky uses when no surface layer supplies one (the reference scenes'
/// Lambertian 0.3). Not part of [`AtmosphereParams`]: the albedo is per frame and the
/// multiple-scattering LUT carries an albedo-proportional layer instead (ADR 0016).
pub const DEFAULT_GROUND_ALBEDO: [f32; 3] = [0.3; 3];

/// Column aerosol optical depth at 550 nm of [`AtmosphereParams::natural_present_slc`]
/// (OPAC continental clean, atmosphere-0002).
pub const NATURAL_PRESENT_AOD550: f32 = 0.082;

/// Column AOD at 550 nm of [`AtmosphereParams::natural_present_slc_clean_summer`].
pub const CLEAN_SUMMER_AOD550: f32 = 0.050;

/// Per-channel factors on the scattering coefficients, [Rayleigh, aerosol], that turn the
/// three monochromatic channels into band averages for scattered light (atmosphere-0014,
/// ADR 0022 Proposed). The channels' wavelengths (630/550/445 nm) match the CIE-weighted
/// direct-beam transmittance; light that reaches the eye by scattering is weighted by the
/// scattering coefficient as well, and the Rec.709 red colour-matching function is negative
/// from 465 to 550 nm, so for Rayleigh scattering the red channel's band average is 0.88 of
/// its 630 nm value. Extinction keeps the transmittance wavelengths. Derived from CIE 1931,
/// the Kurucz solar spectrum, Bodhaine et al. (1999) and the preset aerosol's Angstrom
/// exponent (1.25) by `tools/reference/scattering_band.py`; nothing fitted to a sky.
/// Against libRadtran it removes the 5 to 11 deg violet hue offset of the sky (sun -4 to
/// 64 deg).
pub const SCATTERING_BAND_KURUCZ_REC709: [[f32; 3]; 2] = [[0.8837, 1.0222, 1.0146], [0.9749, 1.0126, 1.0082]];

/// No band factors: scattering at the channel wavelengths (the papers, presets before
/// version 5).
pub const SCATTERING_BAND_NONE: [[f32; 3]; 2] = [[1.0; 3]; 2];

/// Half angle of the aerosol forward peak that the delta-M truncation treats as unscattered
/// for multiply scattered light (atmosphere-0009): within 10 deg the sky radiance a ray
/// scatters into itself is close to its own radiance, so that scattering changes nothing.
pub const FORWARD_PEAK_DEG: f64 = 10.0;

/// The same angle for a thick extra aerosol, approached by its share of the scattering. In deep
/// haze the light is smooth over a wider angle, and taking every later scattering as isotropic
/// throws too much of it back to space: with 10 deg the sky light under smoke of optical depth
/// 0.95 and a high sun is 17 to 34% below libRadtran, with 25 deg 8 to 15% below, with 35 deg
/// within 1.5% (4% for all sun heights and optical depths tested),
/// with 45 deg 9 to 20% above (tests/extra_aerosol.rs). On the finer multiple scattering table
/// of the sky train (S6) 35 deg gives -3 to +6% over all cases; the other angles were not rerun.
pub const HAZE_PEAK_DEG: f64 = 35.0;

/// Number of entries of a [`MiePhaseTable`].
pub const MIE_PHASE_TABLE_SIZE: usize = 256;

/// Tabulated aerosol phase function per channel (1/sr). Entry i is at scattering angle
/// pi (i / (N - 1))^2, so a quarter of the entries lie inside 9 deg, where the
/// diffraction peak of coarse particles is (atmosphere-0004).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MiePhaseTable {
    pub source: &'static str,
    pub values: [[f32; 3]; MIE_PHASE_TABLE_SIZE],
}

impl MiePhaseTable {
    /// Asymmetry parameter per channel, from the table itself.
    pub fn asymmetry(&self) -> [f64; 3] {
        let (mut sum, mut g) = ([0.0; 3], [0.0; 3]);
        let n = 4000;
        for i in 0..n {
            let th = std::f64::consts::PI * (i as f64 + 0.5) / n as f64;
            let p = self.eval(th.cos());
            for c in 0..3 {
                sum[c] += p[c] * th.sin();
                g[c] += p[c] * th.sin() * th.cos();
            }
        }
        [0, 1, 2].map(|c| g[c] / sum[c])
    }

    /// Linear interpolation in the table's own angle mapping (what the GPU sampler does).
    pub fn eval(&self, cos_theta: f64) -> [f64; 3] {
        let x = (cos_theta.clamp(-1.0, 1.0).acos() / std::f64::consts::PI).sqrt() * (MIE_PHASE_TABLE_SIZE - 1) as f64;
        let i = (x.floor() as usize).min(MIE_PHASE_TABLE_SIZE - 2);
        let f = x - i as f64;
        [0, 1, 2].map(|c| self.values[i][c] as f64 * (1.0 - f) + self.values[i + 1][c] as f64 * f)
    }
}

/// Nodes of a [`DensityProfile`]: 0 to 100 km in 1 km steps.
pub const PROFILE_SOURCE_NODES: usize = 101;
/// Nodes of the density table the GPU and the CPU model evaluate
/// ([`AtmosphereParams::density_nodes`], `AtmosphereGpu::profile`): heights 0 to 127 km
/// above the local ground in 1 km steps (128 is an array size bytemuck implements `Pod`
/// for; any top up to 127 km fits).
pub const PROFILE_NODES: usize = 128;
/// Spacing of both tables (km).
pub const PROFILE_STEP_KM: f64 = 1.0;

/// Layered density profile (atmosphere-0006): the reference atmosphere's own vertical
/// structure instead of single exponentials, on a 1 km grid from 0 to 100 km. Per node:
/// ln(Rayleigh density, 1 at sea level), ln(aerosol density, 1 at the local ground),
/// ozone density (peak 1). Rayleigh and ozone by altitude above sea level, aerosol by
/// height above the local ground (open question 6). Interpolated linearly in those
/// quantities (piecewise exponential for Rayleigh and aerosol), clamped at the ends.
#[derive(Debug, PartialEq)]
pub struct DensityProfile {
    pub source: &'static str,
    pub nodes: [[f32; 3]; PROFILE_SOURCE_NODES],
}

impl DensityProfile {
    /// Component `c` (0 ln Rayleigh, 1 ln aerosol, 2 ozone) at `km` on the table's axis.
    pub fn eval(&self, km: f64, c: usize) -> f64 {
        let x = (km / PROFILE_STEP_KM).clamp(0.0, (PROFILE_SOURCE_NODES - 1) as f64);
        let i = (x.floor() as usize).min(PROFILE_SOURCE_NODES - 2);
        let f = x - i as f64;
        self.nodes[i][c] as f64 * (1.0 - f) + self.nodes[i + 1][c] as f64 * f
    }
}

/// Depth of the stirred layer that [`AtmosphereParams::with_stirred_haze`] fills with haze (km
/// above the valley floor): the whole kilometre whose ground extinction meets the IMPROVE sites
/// (10.7 against a measured 10.5 Mm^-1 at AOD 0.050; 2 km gives 13.4, 4 km 9.1).
const STIRRED_KM: usize = 3;

/// The Natural Present profile with its boundary-layer haze stirred up to [`STIRRED_KM`]
/// instead of 1 km, and the factor on the ground extinction that keeps the haze column. The
/// free air above keeps its haze; one node lies between the two, as in the source profile.
static STIRRED_HAZE: LazyLock<(DensityProfile, f32)> = LazyLock::new(|| {
    let base = &crate::profile_table::AFGLMS_OPAC_CONTINENTAL_CLEAN.nodes;
    let column = |n: &[[f32; 3]; PROFILE_SOURCE_NODES]| -> f64 {
        n.windows(2)
            .map(|w| {
                let (a, b) = (w[0][1] as f64, w[1][1] as f64);
                if a == b { a.exp() } else { (b.exp() - a.exp()) / (b - a) }
            })
            .sum()
    };
    let mut nodes = *base;
    let mut factor = 1.0f64;
    for _ in 0..40 {
        for (k, n) in nodes.iter_mut().enumerate() {
            let free = |k: usize| base[k][1] - factor.ln() as f32;
            n[1] = match k {
                0..=STIRRED_KM => base[1][1] * k as f32,
                k if k == STIRRED_KM + 1 => 0.5 * (base[1][1] * STIRRED_KM as f32 + free(k + 1)),
                k => free(k),
            };
        }
        factor = column(base) / column(&nodes);
    }
    let source = "afglms + OPAC continental clean, haze stirred to 3 km (ADR 0301)";
    (DensityProfile { source, nodes }, factor as f32)
});

/// A second aerosol of the day beside the clear air's own (wildfire smoke, desert dust;
/// ADR 0302 and 0304 Proposed), well mixed between two heights above the local ground. It is
/// folded on the CPU into one effective aerosol ([`AtmosphereParams::aerosol`]), so the
/// shaders and their cost do not change; `None` and an `aod550` of 0 are the clear air.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtraAerosol {
    /// Column optical depth at 550 nm.
    pub aod550: f32,
    /// Angstrom exponent of its extinction over the visible.
    pub angstrom: f32,
    /// Single-scattering albedo at [`WAVELENGTHS_NM`].
    pub ssa: [f32; 3],
    pub phase: &'static MiePhaseTable,
    /// The layer, m above the local ground.
    pub base_m: f32,
    pub top_m: f32,
}

impl ExtraAerosol {
    /// Column optical depth at [`WAVELENGTHS_NM`].
    pub fn tau(&self) -> [f64; 3] {
        WAVELENGTHS_NM.map(|l| self.aod550 as f64 * (550.0 / l).powf(self.angstrom as f64))
    }

    // Share of the layer within half a node spacing of node `k`, so that a top or base
    // moving between two nodes changes the profile continuously.
    fn density(&self, k: usize) -> f64 {
        let (base, top) = (self.base_m as f64 * 1e-3 / PROFILE_STEP_KM, self.top_m as f64 * 1e-3 / PROFILE_STEP_KM);
        let (a, b) = ((k as f64 - 0.5).max(0.0), k as f64 + 0.5);
        ((top.min(b) - base.max(a)) / (b - a)).clamp(0.0, 1.0)
    }
}

/// The aerosol the sun, the sky and the aerial view see ([`AtmosphereParams::aerosol`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aerosol {
    /// Scattering and extinction at density 1, the local ground (1/m).
    pub scattering: [f32; 3],
    pub extinction: [f32; 3],
    pub g: f32,
    /// `None`: Henyey-Greenstein with `g`.
    pub phase: Option<MiePhaseTable>,
    /// Band factor on its scattering ([`AtmosphereParams::scattering_band`]).
    pub band: [f32; 3],
    pub nodes: [[f32; 4]; PROFILE_NODES],
    /// Half angle (deg) of the forward scattering left in the beam for light that scatters
    /// again: [`FORWARD_PEAK_DEG`] in clear air.
    pub peak_deg: f64,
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
    /// Rayleigh scattering at sea level (1/m) and scale height (m). With a
    /// `density_profile`, the scattering is at the profile's density 1 (sea level) and the
    /// scale height is not used; the same holds for the aerosol (density 1 at the ground)
    /// and the ozone fields (density 1 at the peak; peak and half width not used).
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
    /// Layered density profile (atmosphere-0006); `None` = the analytic profiles above
    /// (exponential Rayleigh and aerosol, ozone tent).
    pub density_profile: Option<&'static DensityProfile>,
    /// Factors on the Rayleigh and aerosol scattering coefficients for scattered light only
    /// (extinction unchanged): [`SCATTERING_BAND_KURUCZ_REC709`] or [`SCATTERING_BAND_NONE`]
    /// (atmosphere-0014).
    pub scattering_band: [[f32; 3]; 2],
    /// Smoke or dust of the day; `None` in clear air. The aerosol fields above describe the
    /// clear air alone: read the sum with [`AtmosphereParams::aerosol`].
    pub extra: Option<ExtraAerosol>,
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
            density_profile: None,
            scattering_band: SCATTERING_BAND_NONE,
            extra: None,
        }
    }

    /// Natural Present clear sky over the Salt Lake Valley floor (1,300 m): the libRadtran
    /// reference atmosphere of atmosphere-0002 (afglms gases, OPAC continental clean aerosol
    /// at AOD 0.082 above the local ground; reference ground albedo 0.3) as a layered
    /// density profile (atmosphere-0006), with per-channel coefficients that keep
    /// libRadtran's columns at 630/550/445 nm, both from
    /// `layers/atmosphere/tools/reference/derive_profile.py`. Radius: libRadtran's 6,370 km
    /// plus the site altitude, so the reference comparison shares one geometry. The scale
    /// heights and the ozone tent are the earlier exponential fit (`derive_params.py`),
    /// used only by the analytic fallback (`density_profile: None`).
    pub fn natural_present_slc() -> Self {
        Self {
            version: 3,
            bottom_radius_m: 6_371_300.0,
            ground_altitude_m: 1_300.0,
            top_altitude_m: 100_000.0,
            rayleigh_scattering: [6.471003e-6, 11.248448e-6, 26.831383e-6],
            rayleigh_scale_height_m: 8_268.5,
            mie_scattering: [25.554634e-6, 30.507064e-6, 39.431335e-6],
            mie_extinction: [27.118787e-6, 32.203952e-6, 41.339106e-6],
            mie_scale_height_m: 2_837.3,
            mie_g: 0.685, // 550 nm column value; 0.676 at 630, 0.698 at 445
            // The OPAC mixture's phase function itself (11x a single HG lobe at 0 deg, 2.3x
            // at 180 deg); its asymmetry is the g above (atmosphere-0004).
            mie_phase_table: Some(&crate::phase_table::OPAC_CONTINENTAL_CLEAN),
            ozone_absorption: [1.803662e-6, 1.383611e-6, 0.252244e-6],
            ozone_peak_m: 25_000.0,
            ozone_half_width_m: 15_000.0,
            density_profile: Some(&crate::profile_table::AFGLMS_OPAC_CONTINENTAL_CLEAN),
            scattering_band: SCATTERING_BAND_NONE,
            extra: None,
        }
    }

    /// Natural Present, clean summer (atmosphere-0013, ADR 0021 Proposed): the same OPAC
    /// continental clean aerosol at AOD 0.050 at 550 nm, [`CLEAN_SUMMER_AOD550`]. Source:
    /// AERONET NEON_ONAQ (40.18 N 112.45 W, remote Great Basin, no city), level 2.0 daily
    /// means, June and July 2015 to 2025, 597 days: lower quartile 0.049 (median 0.068;
    /// Angstrom 440-870 median 1.22, inside OPAC continental clean's 1.1 to 1.4). The
    /// lower quartile excludes the smoke and dust episodes of today's summers; it is a
    /// measured clean-continental state, not a pre-industrial model value. Version 5
    /// (atmosphere-0014): band-averaged scattering, [`SCATTERING_BAND_KURUCZ_REC709`].
    /// Version 6: the same column [stirred to 3 km](Self::with_stirred_haze).
    pub fn natural_present_slc_clean_summer() -> Self {
        Self {
            version: 6,
            scattering_band: SCATTERING_BAND_KURUCZ_REC709,
            ..Self::natural_present_slc().with_aod550(CLEAN_SUMMER_AOD550).with_stirred_haze()
        }
    }

    /// The Natural Present's haze column stirred through the lowest 3 km (ADR 0301 Proposed).
    /// OPAC keeps it in the lowest 1 to 2 km, which makes the valley floor 1.8 times hazier
    /// than the IMPROVE sites of the Great Basin and the Colorado Plateau on days with the
    /// same column (docs/research/air/air-distance.md). Only for presets with the Natural
    /// Present's `density_profile`.
    pub fn with_stirred_haze(self) -> Self {
        // STW_HAZE_STIRRED=0: the OPAC layer (A/B for ADR 0301)
        if std::env::var("STW_HAZE_STIRRED").is_ok_and(|v| v == "0") {
            return self;
        }
        let (profile, k) = &*STIRRED_HAZE;
        Self {
            mie_scattering: self.mie_scattering.map(|x| x * k),
            mie_extinction: self.mie_extinction.map(|x| x * k),
            density_profile: Some(profile),
            ..self
        }
    }

    /// The same aerosol type with its column optical depth at 550 nm scaled to `aod550`
    /// (from [`NATURAL_PRESENT_AOD550`]); profile shape, phase function and single-scattering
    /// albedo unchanged, as libRadtran's reference scales the OPAC mass profile
    /// (atmosphere-0013). Only for presets whose aerosol is the Natural Present's.
    pub fn with_aod550(self, aod550: f32) -> Self {
        let k = aod550 / NATURAL_PRESENT_AOD550;
        Self { mie_scattering: self.mie_scattering.map(|x| x * k), mie_extinction: self.mie_extinction.map(|x| x * k), ..self }
    }

    /// The analytic predecessor of [`Self::natural_present_slc`] (version 2: exponential
    /// Rayleigh and aerosol, ozone tent, fitted by
    /// `STW_ATMO_WL=630,550,445 layers/atmosphere/tools/reference/derive_params.py`). Kept
    /// to measure what the layered profile changed.
    pub fn natural_present_slc_exponential() -> Self {
        Self {
            version: 2,
            rayleigh_scattering: [6.8068e-6, 11.8322e-6, 28.2239e-6],
            mie_scattering: [22.790e-6, 27.267e-6, 35.438e-6],
            mie_extinction: [24.292e-6, 28.897e-6, 37.272e-6],
            ozone_absorption: [2.50643e-6, 1.92271e-6, 0.35053e-6],
            density_profile: None,
            ..Self::natural_present_slc()
        }
    }

    /// The same atmosphere with its ground at sea level (limb scene: the tangent points of
    /// a 400 km limb view lie about 2,000 km from the camera, over generic terrain).
    pub fn natural_present_sea_level() -> Self {
        Self { bottom_radius_m: 6_370_000.0, ground_altitude_m: 0.0, ..Self::natural_present_slc() }
    }

    fn active_extra(&self) -> Option<&ExtraAerosol> {
        self.extra.as_ref().filter(|e| e.aod550 > 0.0)
    }

    /// Clear air and `extra` as one aerosol. Columns are exact in every channel: extinction
    /// adds by optical depth, albedo and phase function by scattering optical depth, and the
    /// density profile is the sum at 550 nm. Only the mix's change with height is lost.
    pub fn aerosol(&self) -> Aerosol {
        let nodes = self.clear_nodes();
        let clear = Aerosol {
            scattering: self.mie_scattering,
            extinction: self.mie_extinction,
            g: self.mie_g,
            phase: self.mie_phase_table.copied(),
            band: self.scattering_band[1],
            nodes,
            peak_deg: FORWARD_PEAK_DEG,
        };
        let Some(e) = self.active_extra() else { return clear };
        let column = |n: &[[f32; 4]; PROFILE_NODES]| column_nodes(n)[PROFILE_NODES - 1][1] as f64 * 1e3;
        let clear_m = column(&nodes);
        let layer_m = ((e.top_m - e.base_m) as f64).max(1.0);
        let at = |k: usize| self.mie_extinction[1] as f64 * (nodes[k][1] as f64).exp() + e.aod550 as f64 / layer_m * e.density(k);
        let mut sum = nodes;
        for (k, n) in sum.iter_mut().enumerate() {
            n[1] = (at(k) / at(0).max(1e-12)).max(1e-30).ln() as f32;
        }
        let m = column(&sum);
        let tau = e.tau();
        let ext: [f64; 3] = std::array::from_fn(|c| self.mie_extinction[c] as f64 * clear_m + tau[c]);
        let sca = |c: usize| [self.mie_scattering[c] as f64 * clear_m, e.ssa[c] as f64 * tau[c]];
        let mut p = MiePhaseTable { source: "clear air and the aerosol of the day", values: self.clear_phase_values() };
        for (v, x) in p.values.iter_mut().zip(&e.phase.values) {
            for c in 0..3 {
                let [a, b] = sca(c);
                v[c] = ((a * v[c] as f64 + b * x[c] as f64) / (a + b)) as f32;
            }
        }
        // The band factor grows with the slope of the spectrum, 0 for a grey aerosol.
        let slope = |x: [f64; 3]| (x[2] / x[0]).ln();
        let own = slope(self.mie_extinction.map(f64::from));
        let k = if own.abs() > 1e-6 { slope(ext) / own } else { 1.0 };
        Aerosol {
            scattering: std::array::from_fn(|c| (sca(c)[0] + sca(c)[1]) as f32 / m as f32),
            extinction: ext.map(|t| (t / m) as f32),
            g: p.asymmetry()[1] as f32,
            phase: Some(p),
            band: self.scattering_band[1].map(|b| 1.0 + (b - 1.0) * k as f32),
            nodes: sum,
            peak_deg: FORWARD_PEAK_DEG + (HAZE_PEAK_DEG - FORWARD_PEAK_DEG) * sca(1)[1] / (sca(1)[0] + sca(1)[1]),
        }
    }

    /// The aerosol phase table the GPU uses: the tabulated function, or Henyey-Greenstein
    /// with `mie_g` sampled at the table's angles.
    pub fn mie_phase_values(&self) -> [[f32; 3]; MIE_PHASE_TABLE_SIZE] {
        match self.active_extra() {
            Some(_) => self.aerosol().phase.map_or_else(|| self.clear_phase_values(), |t| t.values),
            None => self.clear_phase_values(),
        }
    }

    fn clear_phase_values(&self) -> [[f32; 3]; MIE_PHASE_TABLE_SIZE] {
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
        self.aerosol().forward_fraction()
    }
}

impl Aerosol {
    /// [`AtmosphereParams::mie_forward_fraction`].
    pub(crate) fn forward_fraction(&self) -> [f32; 3] {
        let th_max = self.peak_deg.to_radians();
        let n = 2000;
        let mut f = [0.0f64; 3];
        for i in 0..n {
            let th = th_max * (i as f64 + 0.5) / n as f64;
            let p = match &self.phase {
                Some(t) => t.eval(th.cos()),
                None => {
                    let g = self.g as f64;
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

}

impl AtmosphereParams {
    /// The density table both the GPU and the CPU model evaluate: node k at height k km
    /// above the local ground holds [ln Rayleigh density, ln aerosol density, ozone
    /// density, 0], Rayleigh and ozone at altitude k km + `ground_altitude_m`. Linear
    /// interpolation between nodes (piecewise exponential for Rayleigh and aerosol).
    /// From the `density_profile`, or the analytic profiles sampled at the nodes (exact
    /// for the exponentials; the ozone tent's corners are cut where they fall between nodes).
    pub fn density_nodes(&self) -> [[f32; 4]; PROFILE_NODES] {
        self.aerosol().nodes
    }

    fn clear_nodes(&self) -> [[f32; 4]; PROFILE_NODES] {
        let g_km = self.ground_altitude_m as f64 * 1e-3;
        std::array::from_fn(|k| {
            let h = k as f64 * PROFILE_STEP_KM;
            let alt = h + g_km;
            match self.density_profile {
                Some(p) => [p.eval(alt, 0) as f32, p.eval(h, 1) as f32, p.eval(alt, 2) as f32, 0.0],
                None => {
                    let oz = (1.0 - (alt * 1e3 - self.ozone_peak_m as f64).abs() / self.ozone_half_width_m as f64).max(0.0);
                    let ray = -alt * 1e3 / self.rayleigh_scale_height_m as f64;
                    let mie = -h * 1e3 / self.mie_scale_height_m as f64;
                    [ray as f32, mie as f32, oz as f32, 0.0]
                }
            }
        })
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
        if let Some(p) = self.density_profile {
            for v in p.nodes.iter().flatten() {
                eat(v.to_bits());
            }
        }
        if let Some(e) = self.active_extra() {
            for v in [e.aod550, e.angstrom, e.base_m, e.top_m].iter().chain(&e.ssa).chain(e.phase.values.iter().flatten()) {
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
            self.scattering_band[0],
            self.scattering_band[1],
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
    /// Density table ([`AtmosphereParams::density_nodes`]): node k at k km above the ground.
    pub profile: [[f32; 4]; PROFILE_NODES],
    /// Vertical column from the ground to node k ([`column_nodes`]), for the aerial
    /// transmittance march.
    pub column: [[f32; 4]; PROFILE_NODES],
    /// xyz: band factors on Rayleigh and aerosol scattering
    /// ([`AtmosphereParams::scattering_band`]); band_mie.w: cosine of [`Aerosol::peak_deg`].
    pub band_ray: [f32; 4],
    pub band_mie: [f32; 4],
}

impl AtmosphereGpu {
    pub fn new(p: &AtmosphereParams, transmittance_steps: u32, multiscatter_steps: u32) -> Self {
        let air = p.aerosol();
        let km = |a: [f32; 3], w: f32| [a[0] * 1e3, a[1] * 1e3, a[2] * 1e3, w];
        Self {
            rayleigh: km(p.rayleigh_scattering, p.rayleigh_scale_height_m * 1e-3),
            mie_sca: km(air.scattering, p.mie_scale_height_m * 1e-3),
            mie_ext: km(air.extinction, air.g),
            ozone: km(p.ozone_absorption, p.ozone_peak_m * 1e-3),
            misc: {
                let f = air.forward_fraction();
                [f[0], f[1], f[2], p.ozone_half_width_m * 1e-3]
            },
            radii: [
                p.bottom_radius_m * 1e-3,
                (p.top_radius_m() * 1e-3) as f32,
                p.ground_altitude_m * 1e-3,
                0.0,
            ],
            steps: [transmittance_steps, multiscatter_steps, 0, 0],
            profile: air.nodes,
            column: column_nodes(&air.nodes),
            band_ray: { let b = p.scattering_band[0]; [b[0], b[1], b[2], 0.0] },
            band_mie: { let b = air.band; [b[0], b[1], b[2], air.peak_deg.to_radians().cos() as f32] },
        }
    }
}

/// Vertical column (km x relative density) of each component from the ground to node k
/// of a density table, exact for its interpolation (piecewise exponential for x and y,
/// linear for z): [Rayleigh, aerosol, ozone, 0].
pub fn column_nodes(nodes: &[[f32; 4]; PROFILE_NODES]) -> [[f32; 4]; PROFILE_NODES] {
    let mut c = [0.0f64; 3];
    let mut out = [[0.0f32; 4]; PROFILE_NODES];
    for k in 0..PROFILE_NODES {
        out[k] = [c[0] as f32, c[1] as f32, c[2] as f32, 0.0];
        if k + 1 < PROFILE_NODES {
            let (a, b) = (nodes[k], nodes[k + 1]);
            for i in 0..2 {
                let (a0, a1) = (a[i] as f64, b[i] as f64);
                let d = a1 - a0;
                c[i] += if d.abs() < 1e-9 { a0.exp() } else { (a1.exp() - a0.exp()) / d } * PROFILE_STEP_KM;
            }
            c[2] += 0.5 * (a[2] as f64 + b[2] as f64) * PROFILE_STEP_KM;
        }
    }
    out
}
