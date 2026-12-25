//! GPU pass `celestial.sky` (celestial-0007): the Sun and Moon discs, the stars and the
//! Milky Way drawn into the sky pixels of `color.hdr`.
//!
//! Each sky object is drawn as top-of-atmosphere radiance times the atmosphere's
//! transmittance along the apparent (refracted) direction, times `pre_exposure`, added
//! (blend one + one) after `atmosphere.composite`. `atmosphere.composite` multiplies sky
//! pixels by 0 and writes the sky, so this pass must come after it (same phase on
//! `color.hdr`: register it after the composite) and must apply the transmittance
//! itself, through the atmosphere's published LUT functions. The spec's earlier plan
//! (celestial first, the composite attenuating) would need the composite to multiply
//! sky pixels by the transmittance instead of 0 (spec open question 3, answered here
//! without an atmosphere change).
//!
//! The atmosphere's descriptor set comes in through [`AtmosphereLink`] (layout, reads,
//! bind group builder), because `stw-atmosphere` depends on this crate and the reverse
//! dependency would be a cycle.
//!
//! What is drawn when (the budget rule of the spec): the two disc quads every frame;
//! the stars that, all in one pixel at full transmittance, would reach
//! `VISIBILITY_FRACTION` of display white. They are stored brightest first, so that is a
//! shorter draw: 15 of 45,585 at noon with a 40 degree lens (`STW_STAR_CUT=0` draws all of
//! them as soon as one reaches it). The Milky Way (one full-screen draw including airglow)
//! follows the same rule for its brightest texel or glow estimate.
//!
//! Data: the `research` profile (Hipparcos and Tycho-2 points, Gaia DR3 Milky Way, all
//! CC BY-NC 3.0 IGO) loads from `$STW_DATA/derived/celestial/`, never from git. The
//! `open` profile has no star source yet (`celestial-0010`): [`SkyData::none`] draws
//! the discs and airglow.

use std::path::Path;
use std::sync::{Arc, Mutex};

use glam::{DMat4, DVec3, DVec4};
use stw_planet_shape::{ecef_to_geodetic, normal_from_geodetic};
use stw_render_core::{ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, Resources};

use crate::stars::{CatalogStar, healpix_nest, star_irradiance_rec709};
use crate::{SkyState, refraction, solar};

/// Pass name; equals its line in `bench/budgets.toml`.
pub const SKY_PASS: &str = "celestial.sky";
/// GPU budget of the pass (layer README, Budgets).
pub const BUDGET_MS: f64 = 0.08;

pub const COLOR_HDR: ResourceId = ResourceId::Shared("color.hdr");
pub const VIS_DEPTH: ResourceId = ResourceId::Shared("vis.depth");
/// `CelestialGpu`, written by the CPU every frame (queue write before submit).
pub const UNIFORMS: ResourceId = ResourceId::Shared("celestial.uniforms");
/// 32 B per star: ICRS unit vector at the epoch (xyz, f32), irradiance rgb (f32).
pub const STARS: ResourceId = ResourceId::Shared("celestial.stars");
/// Cube 6 x 512^2 `Rgb9e5Ufloat`, ICRS, Milky Way radiance x `MILKY_WAY_SCALE`.
pub const MILKY_WAY: ResourceId = ResourceId::Shared("celestial.milky_way");

/// Display white in `color.hdr` units: camera-optics puts the adaptation level at
/// 0.0625 (its `pre_exposure` definition) and maps it to mid grey 0.18.
pub const DISPLAY_WHITE_HDR: f64 = 0.0625 / 0.18;
/// Stars and the Milky Way are skipped when their brightest pixel stays under this
/// fraction of display white (task celestial-0007).
pub const VISIBILITY_FRACTION: f64 = 1e-4;

// Quiet-night zenith emission before extinction, excluding the catalogue.
const AIRGLOW: f64 = 0.000115 / 683.0;
/// Star splat: Gaussian sigma in pixels (pixel-integrated, 7 x 7 footprint).
pub const STAR_SIGMA_PX: f32 = 0.6;
/// Cube face size of the Milky Way map (10.5 arcmin per texel at the face centre;
/// the HEALPix source is 13.7 arcmin).
pub const MILKY_WAY_FACE: u32 = 512;
/// Storage scale of the Milky Way cube (radiance ~1e-7 to 1e-5 W m^-2 sr^-1 lands
/// near 1 in RGB9E5).
pub const MILKY_WAY_SCALE: f64 = 1_048_576.0;
/// Output clamp, under the f16 maximum (65,504).
pub const OUTPUT_CLAMP: f32 = 65_000.0;
/// Re-propagate stars when the time moves by more than a year (proper motion of the
/// fastest star, Barnard's, is 10.4 arcsec per year).
pub const STAR_EPOCH_TOLERANCE_DAYS: f64 = 365.25;

/// Moon B-V (Allen's Astrophysical Quantities, 4th ed., 2000).
pub const MOON_BV: f64 = 0.92;
/// Mean Earth-Moon distance used by the magnitude law (m).
pub const MOON_MEAN_DISTANCE_M: f64 = 384_400e3;

pub mod spirv {
    pub const SKY: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/celestial_sky.spv"));
}

// ---------------------------------------------------------------- inputs

/// The atmosphere's consumer descriptor set, handed in by whoever builds the graph:
/// `stw_atmosphere::sky_pass::{consumer_layout(&gpu.device), CONSUMER_READS,
/// consumer_bind_group}`.
pub struct AtmosphereLink {
    pub layout: wgpu::BindGroupLayout,
    pub reads: &'static [ResourceId],
    pub bind_group: fn(&GpuContext, &Resources, &wgpu::BindGroupLayout) -> wgpu::BindGroup,
}

/// Star points and the Milky Way map of one build profile.
pub struct SkyData {
    pub profile: String,
    pub stars: Vec<CatalogStar>,
    /// HEALPix order 8, nested, ICRS: radiance per Rec.709 channel (W m^-2 sr^-1) of all
    /// starlight fainter than the point cut. Empty without a catalogue.
    pub milky_way_hpx8: Vec<[f32; 3]>,
}

impl SkyData {
    /// Discs only (the `open` build until celestial-0010 finds an open star source).
    pub fn none() -> Self {
        Self { profile: "none".into(), stars: Vec::new(), milky_way_hpx8: Vec::new() }
    }

    /// `stars_v8_<profile>.bin` and `milky_way_hpx8_<profile>.f32` from `dir`
    /// (normally `$STW_DATA/derived/celestial`).
    pub fn load(dir: &Path, profile: &str) -> Result<Self, String> {
        let sp = dir.join(format!("stars_v8_{profile}.bin"));
        let stars = crate::stars::parse_catalog(&std::fs::read(&sp).map_err(|e| format!("{}: {e}", sp.display()))?)?;
        let mp = dir.join(format!("milky_way_hpx8_{profile}.f32"));
        let raw = std::fs::read(&mp).map_err(|e| format!("{}: {e}", mp.display()))?;
        let n = 12usize << 16;
        if raw.len() != n * 12 {
            return Err(format!("{}: {} bytes, expected {}", mp.display(), raw.len(), n * 12));
        }
        let f = |i: usize| f32::from_le_bytes(raw[i * 4..i * 4 + 4].try_into().unwrap());
        let milky_way_hpx8 = (0..n).map(|p| [f(3 * p), f(3 * p + 1), f(3 * p + 2)]).collect();
        Ok(Self { profile: profile.into(), stars, milky_way_hpx8 })
    }

    /// `$STW_DATA/derived/celestial` (default `/data/stw/...`).
    pub fn default_dir() -> std::path::PathBuf {
        std::path::PathBuf::from(std::env::var("STW_DATA").unwrap_or_else(|_| "/data/stw".into())).join("derived/celestial")
    }
}

/// Per-frame input, set by the app (like the atmosphere's `SkyFrameInput`).
#[derive(Clone, Copy, Debug)]
pub struct CelestialFrame {
    /// Sun, Moon and Earth orientation at the frame's time; `None` draws nothing.
    pub sky: Option<SkyState>,
    /// Integration interval in seconds. None keeps photometry probes steady.
    pub integration_s: Option<f64>,
    /// Camera position (ECEF metres).
    pub camera_ecef: DVec3,
    /// Camera-relative view-projection (rotation only, reversed-Z infinite), as given to
    /// the atmosphere.
    pub view_proj: DMat4,
    /// `color.hdr` = radiance x `pre_exposure`.
    pub pre_exposure: f64,
    pub width: u32,
    pub height: u32,
}

impl Default for CelestialFrame {
    fn default() -> Self {
        Self { sky: None, integration_s: None, camera_ecef: DVec3::X * 6.4e6, view_proj: DMat4::IDENTITY, pre_exposure: 1.0, width: 1920, height: 1080 }
    }
}

/// What the pass drew in its last recorded frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    pub discs: bool,
    pub milky_way: bool,
    pub stars: bool,
    /// Stars submitted to the vertex shader.
    pub star_count: u32,
}

#[derive(Debug, Default)]
pub struct CelestialState {
    pub frame: CelestialFrame,
    pub drawn: Drawn,
}

pub type SharedCelestialState = Arc<Mutex<CelestialState>>;

// ---------------------------------------------------------------- uniforms

/// GPU layout of `CelestialGpu` in `shaders/celestial_sky.slang`.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct CelestialGpu {
    pub inv_view_proj: [[f32; 4]; 4],
    pub view_proj: [[f32; 4]; 4],
    pub icrs_rows: [[f32; 4]; 3],
    pub aberration: [f32; 4],
    pub up: [f32; 4],
    pub forward: [f32; 4],
    pub pix: [f32; 4],
    pub sun: [f32; 4],
    pub sun_poly: [[f32; 4]; 6],
    pub moon: [f32; 4],
    pub moon_sun: [f32; 4],
    pub moon_k: [f32; 4],
    pub misc: [f32; 4],
    pub counts: [u32; 4],
    pub phase: [f32; 4],
    pub amplitude: [f32; 4],
}

/// Pixel size in tangent units (x, y) of a camera-relative view-projection: the pixel
/// solid angle at off-axis angle theta is x y cos^3 theta.
pub fn pixel_tangent_size(view_proj: &DMat4, width: u32, height: u32) -> (f64, f64) {
    let p00 = view_proj.row(0).truncate().length();
    let p11 = view_proj.row(1).truncate().length();
    (2.0 / (width as f64 * p00), 2.0 / (height as f64 * p11))
}

/// Camera forward (unit) of a camera-relative view-projection.
pub fn camera_forward(view_proj: &DMat4) -> DVec3 {
    // Clip w = -z_view = dot(row 3, p): the forward axis is row 3's spatial part.
    view_proj.row(3).truncate().normalize()
}

/// Lommel-Seeliger disc-integrated phase function, 1 at full Moon (Hapke 2012,
/// "Theory of Reflectance and Emittance Spectroscopy", 2nd ed., eq. 10.31 with the
/// constant albedo factor dropped).
pub fn lommel_seeliger_phase(alpha: f64) -> f64 {
    if alpha < 1e-6 {
        return 1.0;
    }
    let h = 0.5 * alpha;
    (1.0 - h.sin() * h.tan() * (1.0 / (0.25 * alpha).tan()).ln()).max(0.0)
}

/// Interim Moon photometry until celestial-0006 (ROLO-checked, albedo maps): V at mean
/// distances from Allen 2000 (-12.73 + 0.026 a + 4e-9 a^4, phase angle a in degrees,
/// valid to about 150 deg), scaled by the actual Moon-observer and Sun-Moon distances,
/// coloured as a B-V 0.92 source. Irradiance at `p` per Rec.709 channel (W m^-2).
pub fn moon_irradiance_interim(sky: &SkyState, p: DVec3) -> [f64; 3] {
    let a = sky.moon_phase(p).0.to_degrees().min(150.0);
    let d_obs = (sky.moon.pos_ecef - p).length();
    let d_sun = (sky.sun.pos_ecef - sky.moon.pos_ecef).length();
    let v = -12.73 + 0.026 * a + 4e-9 * a.powi(4) + 5.0 * (d_obs / MOON_MEAN_DISTANCE_M * d_sun / crate::AU_M).log10();
    star_irradiance_rec709(v, MOON_BV)
}

/// Largest Rec.709 channel of a star's irradiance (W m^-2).
fn star_peak(s: &CatalogStar) -> f64 {
    s.irradiance_rec709().into_iter().fold(0.0, f64::max)
}

/// How many of the stars reach the budget rule's threshold; `peaks` falls.
pub fn stars_visible(peaks: &[f64], pre_exposure: f64, pixel_omega: f64) -> u32 {
    peaks.partition_point(|&e| points_visible(e, pre_exposure, pixel_omega)) as u32
}

/// Draw decisions of the budget rule (module docs). `pixel_omega`: solid angle of a
/// pixel at the image centre.
pub fn points_visible(max_irradiance: f64, pre_exposure: f64, pixel_omega: f64) -> bool {
    max_irradiance * pre_exposure / pixel_omega >= VISIBILITY_FRACTION * DISPLAY_WHITE_HDR
}

pub fn milky_way_visible(max_radiance: f64, pre_exposure: f64) -> bool {
    max_radiance * pre_exposure >= VISIBILITY_FRACTION * DISPLAY_WHITE_HDR
}

// Narrow temporal bands with independent phase per catalogue index.
// A Gaussian time filter rolls off fluctuations above the exposure rate.
fn scintillation(us: i64, duration: Option<f64>, height_m: f64) -> ([f32; 4], [f32; 4]) {
    let Some(dt) = duration else { return ([0.; 4], [0.; 4]) };
    let column = (1. - height_m.max(0.) / 16_000.).max(0.);
    let frequencies = [1.37, 3.71, 6.13, 10.97];
    let phase = frequencies.map(|f| ((us as f64 * 1e-6 * f).rem_euclid(1.) * std::f64::consts::TAU) as f32);
    let amplitude = frequencies.map(|f| (column * (-6. * (f * dt).powi(2)).exp()) as f32);
    (phase, amplitude)
}

impl CelestialGpu {
    /// Uniforms for `f` (whose `sky` must be set) with `star_count` stars.
    pub fn new(f: &CelestialFrame, sky: &SkyState, star_count: u32) -> Self {
        let v4 = |v: DVec3, w: f64| [v.x as f32, v.y as f32, v.z as f32, w as f32];
        let cam = f.camera_ecef;
        let (lat, lon, h) = ecef_to_geodetic(cam);
        let up = normal_from_geodetic(lat, lon);
        let (sx, sy) = pixel_tangent_size(&f.view_proj, f.width, f.height);
        let m = sky.icrs_to_ecef;
        let rows = [m.row(0), m.row(1), m.row(2)].map(|r| v4(r, 0.0));
        let disc = solar::sun_disc();
        let mut sun_poly = [[0f32; 4]; 6];
        for (k, c) in sun_poly.iter_mut().enumerate() {
            *c = [disc.radiance_coeffs[0][k] as f32, disc.radiance_coeffs[1][k] as f32, disc.radiance_coeffs[2][k] as f32, 0.0];
        }
        // Moon: Lommel-Seeliger shape scaled so that its disc integral is the interim
        // irradiance: integral of mu0 / (mu0 + mu) over the disc = 0.5 Omega Phi_LS(alpha).
        let r_moon = sky.moon_angular_radius(cam);
        let omega_moon = std::f64::consts::TAU * (1.0 - r_moon.cos());
        let alpha = sky.moon_phase(cam).0.min(170f64.to_radians());
        let e_moon = moon_irradiance_interim(sky, cam);
        let k = 1.0 / (0.5 * omega_moon * lommel_seeliger_phase(alpha).max(1e-6));
        let (phase, amplitude) = scintillation(sky.t.0, f.integration_s, h);
        let moon_sun = (sky.sun.pos_ecef - sky.moon.pos_ecef).normalize();
        Self {
            inv_view_proj: f.view_proj.inverse().as_mat4().to_cols_array_2d(),
            view_proj: f.view_proj.as_mat4().to_cols_array_2d(),
            icrs_rows: rows,
            aberration: v4(sky.aberration_at(cam), STAR_SIGMA_PX as f64),
            up: v4(up, refraction::standard_scale(h)),
            forward: v4(camera_forward(&f.view_proj), 0.0),
            pix: [sx as f32, sy as f32, f.width as f32, f.height as f32],
            sun: v4(sky.sun_dir_from(cam), sky.sun_angular_radius(cam)),
            sun_poly,
            moon: v4(sky.moon_dir_from(cam), r_moon),
            moon_sun: v4(moon_sun, 0.0),
            moon_k: [(e_moon[0] * k) as f32, (e_moon[1] * k) as f32, (e_moon[2] * k) as f32, 0.0],
            misc: [f.pre_exposure as f32, (1.0 / MILKY_WAY_SCALE) as f32, OUTPUT_CLAMP, AIRGLOW as f32],
            counts: [star_count, 0, 0, 0],
            phase,
            amplitude,
        }
    }
}

// ---------------------------------------------------------------- data products

/// One star in `celestial.stars`. `dir.w` is its index in the catalogue (phase of the twinkle).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct StarGpu {
    pub dir: [f32; 4],
    pub rgb: [f32; 4],
}

/// Stars (catalogue index, star) propagated to `epoch_jd` (TT) for `celestial.stars`.
pub fn star_records(stars: &[(u32, CatalogStar)], epoch_jd: f64) -> Vec<StarGpu> {
    stars
        .iter()
        .map(|(index, s)| {
            let d = s.dir_at(epoch_jd);
            let e = s.irradiance_rec709();
            StarGpu { dir: [d.x as f32, d.y as f32, d.z as f32, *index as f32], rgb: [e[0] as f32, e[1] as f32, e[2] as f32, 0.0] }
        })
        .collect()
}

/// Packs linear RGB into `Rgb9e5Ufloat` (EXT_texture_shared_exponent, round to nearest).
pub fn rgb9e5(c: [f32; 3]) -> u32 {
    const N: i32 = 9;
    const B: i32 = 15;
    let max = (511.0 / 512.0) * 65_536.0f32;
    let [r, g, b] = c.map(|x| if x.is_finite() { x.clamp(0.0, max) } else { 0.0 });
    let m = r.max(g).max(b);
    let mut e = (m.log2().floor() as i32).max(-B - 1) + 1 + B;
    let mut denom = 2f32.powi(e - B - N);
    if (m / denom + 0.5).floor() as i32 == 1 << N {
        e += 1;
        denom *= 2.0;
    }
    let q = |x: f32| ((x / denom + 0.5).floor() as u32).min(511);
    q(r) | q(g) << 9 | q(b) << 18 | (e as u32) << 27
}

/// Inverse of [`rgb9e5`].
pub fn rgb9e5_decode(p: u32) -> [f32; 3] {
    let s = 2f32.powi((p >> 27) as i32 - 15 - 9);
    [(p & 511) as f32 * s, (p >> 9 & 511) as f32 * s, (p >> 18 & 511) as f32 * s]
}

/// Direction (unnormalised) of cube face `face` at face coordinates s, t in [-1, 1]
/// (t down), in the Vulkan cube-map convention (spec table "Cube map face selection").
pub fn cube_dir(face: u32, s: f64, t: f64) -> DVec3 {
    match face {
        0 => DVec3::new(1.0, -t, -s),
        1 => DVec3::new(-1.0, -t, s),
        2 => DVec3::new(s, 1.0, t),
        3 => DVec3::new(s, -1.0, -t),
        4 => DVec3::new(s, -t, 1.0),
        _ => DVec3::new(-s, -t, -1.0),
    }
}

/// The Milky Way cube (6 faces x `n`^2 texels, RGB9E5 of radiance x `MILKY_WAY_SCALE`),
/// each texel the mean of 2 x 2 nearest HEALPix lookups. One thread per face: 6.3 million
/// lookups held up every start.
pub fn milky_way_cube(hpx8: &[[f32; 3]], n: u32) -> Vec<u32> {
    let face = |face| {
        let mut out = Vec::with_capacity((n * n) as usize);
        for j in 0..n {
            for i in 0..n {
                let mut acc = [0f64; 3];
                for sj in 0..2 {
                    for si in 0..2 {
                        let s = 2.0 * (i as f64 + 0.25 + 0.5 * si as f64) / n as f64 - 1.0;
                        let t = 2.0 * (j as f64 + 0.25 + 0.5 * sj as f64) / n as f64 - 1.0;
                        let p = hpx8[healpix_nest(8, cube_dir(face, s, t).normalize()) as usize];
                        for c in 0..3 {
                            acc[c] += p[c] as f64;
                        }
                    }
                }
                out.push(rgb9e5(acc.map(|a| (a * 0.25 * MILKY_WAY_SCALE) as f32)));
            }
        }
        out
    };
    std::thread::scope(|s| {
        let faces: Vec<_> = (0..6).map(|f| s.spawn(move || face(f))).collect();
        faces.into_iter().flat_map(|h| h.join().expect("Milky Way face")).collect()
    })
}

// ---------------------------------------------------------------- the pass

/// Imports `celestial.uniforms`, `celestial.stars` and `celestial.milky_way` and
/// registers `celestial.sky`. `color.hdr` and `vis.depth` must exist in the graph.
/// Register after `atmosphere.composite` (see module docs).
pub fn add_sky_pass(graph: &mut FrameGraph, gpu: &GpuContext, data: &SkyData, atmo: AtmosphereLink) -> SharedCelestialState {
    let dev = &gpu.device;
    graph.import_buffer(
        UNIFORMS,
        dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some(UNIFORMS.name()),
            size: std::mem::size_of::<CelestialGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
    );
    graph.import_buffer(
        STARS,
        dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some(STARS.name()),
            size: (data.stars.len().max(1) * std::mem::size_of::<StarGpu>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }),
    );
    let face = if data.milky_way_hpx8.is_empty() { 1 } else { MILKY_WAY_FACE };
    let cube = dev.create_texture(&wgpu::TextureDescriptor {
        label: Some(MILKY_WAY.name()),
        size: wgpu::Extent3d { width: face, height: face, depth_or_array_layers: 6 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgb9e5Ufloat,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: Some(wgpu::TextureViewDimension::Cube),
    });
    let texels = if data.milky_way_hpx8.is_empty() { vec![0u32; 6] } else { milky_way_cube(&data.milky_way_hpx8, face) };
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &cube, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        bytemuck::cast_slice(&texels),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(face * 4), rows_per_image: Some(face) },
        wgpu::Extent3d { width: face, height: face, depth_or_array_layers: 6 },
    );
    graph.import_texture(MILKY_WAY, cube);
    let state: SharedCelestialState = Arc::new(Mutex::new(CelestialState::default()));
    let pass = SkyPass::new(gpu, state.clone(), data, atmo);
    stw_render_core::register_pass(graph, Box::new(pass));
    state
}

struct SkyPass {
    state: SharedCelestialState,
    /// (catalogue index, star), brightest first, and their [`star_peak`].
    stars: Vec<(u32, CatalogStar)>,
    star_peaks: Vec<f64>,
    /// `STW_STAR_CUT`: draw only the stars the exposure can show.
    star_cut: bool,
    star_epoch_jd: Option<f64>,
    /// Brightest Milky Way texel (W m^-2 sr^-1).
    milky_way_max: f64,
    reads: &'static [ResourceId],
    own_layout: wgpu::BindGroupLayout,
    atmo: AtmosphereLink,
    sampler: wgpu::Sampler,
    discs: wgpu::RenderPipeline,
    milky_way: wgpu::RenderPipeline,
    points: wgpu::RenderPipeline,
    bind: Option<(u64, wgpu::BindGroup, wgpu::BindGroup)>,
}

const COLOR: &[ColorTarget] = &[ColorTarget { id: COLOR_HDR, clear: None }];

impl SkyPass {
    fn new(gpu: &GpuContext, state: SharedCelestialState, data: &SkyData, atmo: AtmosphereLink) -> Self {
        let dev = &gpu.device;
        let vis = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let tex = |binding, view_dimension, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: vis,
            ty: wgpu::BindingType::Texture { sample_type, view_dimension, multisampled: false },
            count: None,
        };
        let own_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(SKY_PASS),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: vis,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: vis,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                tex(2, wgpu::TextureViewDimension::Cube, wgpu::TextureSampleType::Float { filterable: true }),
                wgpu::BindGroupLayoutEntry { binding: 3, visibility: vis, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                tex(4, wgpu::TextureViewDimension::D2, wgpu::TextureSampleType::Float { filterable: false }),
            ],
        });
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(SKY_PASS),
            bind_group_layouts: &[Some(&own_layout), Some(&atmo.layout)],
            ..Default::default()
        });
        let module = gpu.shader_module(SKY_PASS, spirv::SKY);
        let pipeline = |vs: &str, fs: &str| {
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&pl),
                vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[] },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: wgpu::TextureFormat::Rgba16Float,
                        // Added to what the atmosphere wrote; alpha (reserved for the rod
                        // channel, ADR 0013) is kept.
                        blend: Some(wgpu::BlendState {
                            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
                            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let discs = pipeline("disc_vs", "disc_fs");
        let milky_way = pipeline("sky_vs", "milky_way_fs");
        let points = pipeline("star_vs", "star_fs");
        let mut reads = vec![UNIFORMS, STARS, MILKY_WAY, VIS_DEPTH];
        reads.extend_from_slice(atmo.reads);
        let mut stars: Vec<_> = (0u32..).zip(data.stars.iter().cloned()).collect();
        stars.sort_by_cached_key(|(_, s)| std::cmp::Reverse((star_peak(s) * 1e30) as u128));
        let star_peaks = stars.iter().map(|(_, s)| star_peak(s)).collect();
        let milky_way_max = data.milky_way_hpx8.iter().map(|p| p.iter().fold(0f32, |a, &b| a.max(b)) as f64).fold(0.0, f64::max);
        Self {
            state,
            stars,
            star_peaks,
            star_cut: std::env::var("STW_STAR_CUT").as_deref() != Ok("0"),
            star_epoch_jd: None,
            milky_way_max,
            reads: Box::leak(reads.into_boxed_slice()),
            own_layout,
            atmo,
            sampler: dev.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("celestial.milky_way"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            discs,
            milky_way,
            points,
            bind: None,
        }
    }
}

impl Pass for SkyPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: SKY_PASS, kind: PassKind::Raster(RasterTargets { color: COLOR, depth: None }), reads: self.reads, writes: &[], max_dispatches: 3 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let frame = self.state.lock().unwrap().frame;
        let Some(sky) = frame.sky else {
            self.state.lock().unwrap().drawn = Drawn::default();
            return;
        };
        let res = ctx.resources;
        let jd = sky.t.jd_tt();
        if !self.stars.is_empty() && self.star_epoch_jd.is_none_or(|e| (e - jd).abs() > STAR_EPOCH_TOLERANCE_DAYS) {
            ctx.gpu.queue.write_buffer(res.buffer(STARS), 0, bytemuck::cast_slice(&star_records(&self.stars, jd)));
            self.star_epoch_jd = Some(jd);
        }
        let u = CelestialGpu::new(&frame, &sky, self.stars.len() as u32);
        ctx.gpu.queue.write_buffer(res.buffer(UNIFORMS), 0, bytemuck::bytes_of(&u));
        let omega = (u.pix[0] * u.pix[1]) as f64;
        let mut star_count = stars_visible(&self.star_peaks, frame.pre_exposure, omega);
        if star_count > 0 && !self.star_cut {
            star_count = self.stars.len() as u32;
        }
        let drawn = Drawn {
            discs: true,
            milky_way: milky_way_visible(self.milky_way_max.max(6.0 * AIRGLOW), frame.pre_exposure),
            stars: star_count > 0,
            star_count,
        };
        self.state.lock().unwrap().drawn = drawn;

        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let tv = wgpu::BindingResource::TextureView;
            let cube = res.texture(MILKY_WAY).create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::Cube), ..Default::default() });
            let depth = res.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let own = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(SKY_PASS),
                layout: &self.own_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: res.buffer(UNIFORMS).as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: res.buffer(STARS).as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 2, resource: tv(&cube) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    wgpu::BindGroupEntry { binding: 4, resource: tv(&depth) },
                ],
            });
            let atmo = (self.atmo.bind_group)(ctx.gpu, res, &self.atmo.layout);
            self.bind = Some((ctx.generation, own, atmo));
        }
        let (_, own, atmo) = self.bind.as_ref().unwrap();
        let mut r = ctx.raster();
        r.set_bind_group(0, own, &[]);
        r.set_bind_group(1, atmo, &[]);
        r.set_pipeline(&self.discs);
        r.draw(0..6, 0..2);
        if drawn.milky_way {
            r.set_pipeline(&self.milky_way);
            r.draw(0..3, 0..1);
        }
        if drawn.stars {
            r.set_pipeline(&self.points);
            r.draw(0..6, 0..star_count);
        }
    }
}

/// Exact solid angle (sr) of pixel (i, j) for a pinhole camera with tangent pixel size
/// (sx, sy) and principal point at the image centre (bench and tests).
pub fn pixel_solid_angle(i: u32, j: u32, width: u32, height: u32, sx: f64, sy: f64) -> f64 {
    // Solid angle of the rectangle [x0, x1] x [y0, y1] on the plane at distance 1:
    // sum of atan(x y / sqrt(1 + x^2 + y^2)) over the corners with signs.
    let f = |x: f64, y: f64| (x * y / (1.0 + x * x + y * y).sqrt()).atan();
    let x0 = (i as f64 - 0.5 * width as f64) * sx;
    let y0 = (j as f64 - 0.5 * height as f64) * sy;
    let (x1, y1) = (x0 + sx, y0 + sy);
    f(x1, y1) - f(x0, y1) - f(x1, y0) + f(x0, y0)
}

/// Camera-relative view-projection looking along `forward` with `up` (bench, tests).
pub fn look_view_proj(forward: DVec3, up: DVec3, fov_y_deg: f64, aspect: f64) -> DMat4 {
    DMat4::perspective_infinite_reverse_rh(fov_y_deg.to_radians(), aspect, 0.1) * DMat4::look_to_rh(DVec3::ZERO, forward, up)
}

/// Pixel coordinates (x right, y down, pixel centres at i + 0.5) of a camera-relative
/// direction, or None behind the camera (bench, tests).
pub fn project(view_proj: &DMat4, d: DVec3, width: u32, height: u32) -> Option<(f64, f64)> {
    let c = *view_proj * DVec4::new(d.x, d.y, d.z, 0.0);
    (c.w > 0.0).then(|| ((c.x / c.w * 0.5 + 0.5) * width as f64, (0.5 - c.y / c.w * 0.5) * height as f64))
}

/// Apparent (refracted) direction of a true direction `d` seen from `camera_ecef`, as
/// the shader computes it (f64).
pub fn refract_up(d: DVec3, camera_ecef: DVec3) -> DVec3 {
    let (lat, lon, h) = ecef_to_geodetic(camera_ecef);
    let up = normal_from_geodetic(lat, lon);
    let sh = d.dot(up);
    let ch = d.cross(up).length();
    if ch < 1e-12 {
        return d;
    }
    let t = (up - d * sh) / ch;
    let r = refraction::from_true(sh.atan2(ch), refraction::standard_scale(h));
    d * r.cos() + t * r.sin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn star_fluctuations_filter_in_time_and_altitude() {
        let t = 845_000_000_000_000;
        let (p, a) = scintillation(t, Some(0.04), 1300.);
        assert_ne!(p, scintillation(t + 16_667, Some(0.04), 1300.).0);
        assert!(a[0] > a[3] && a[3] > 0.);
        assert_eq!(scintillation(t, None, 0.).1, [0.; 4]);
        assert_eq!(scintillation(t, Some(0.04), 20_000.).1, [0.; 4]);
        assert_eq!(scintillation(t, Some(16.), 0.).1, [0.; 4]);
    }

    /// Noon, dusk and night at 1920 x 1080 and 40 deg: the stars the exposure can show, and
    /// every star left out stays under the threshold.
    #[test]
    fn star_count_follows_the_exposure() {
        let peaks: Vec<f64> = (0..1000).map(|k| star_irradiance_rec709(-1.5 + 0.0095 * k as f64, 0.5).into_iter().fold(0.0, f64::max)).collect();
        let omega = (2.0 * 20f64.to_radians().tan() / 1080.0).powi(2);
        let mut last = 0;
        for l_cd_m2 in [5000.0, 500.0, 50.0] {
            let pre = 0.0625 * 683.0 / l_cd_m2;
            let n = stars_visible(&peaks, pre, omega);
            assert!(peaks[..n as usize].iter().all(|&e| points_visible(e, pre, omega)));
            assert!(!peaks[n as usize..].iter().any(|&e| points_visible(e, pre, omega)));
            assert!(n > last, "{l_cd_m2} cd/m2: {n}");
            last = n;
        }
        assert_eq!(stars_visible(&peaks, 0.0625 * 683.0 / 0.001, omega), 1000);
        assert_eq!(stars_visible(&[], 1.0, omega), 0);
    }

    fn old_cube(hpx8: &[[f32; 3]], n: u32) -> Vec<u32> {
        let mut out = Vec::with_capacity(6 * (n * n) as usize);
        for face in 0..6 {
            for j in 0..n {
                for i in 0..n {
                    let mut acc = [0f64; 3];
                    for sj in 0..2 {
                        for si in 0..2 {
                            let s = 2.0 * (i as f64 + 0.25 + 0.5 * si as f64) / n as f64 - 1.0;
                            let t = 2.0 * (j as f64 + 0.25 + 0.5 * sj as f64) / n as f64 - 1.0;
                            let p = hpx8[healpix_nest(8, cube_dir(face, s, t).normalize()) as usize];
                            for c in 0..3 {
                                acc[c] += p[c] as f64;
                            }
                        }
                    }
                    out.push(rgb9e5(acc.map(|a| (a * 0.25 * MILKY_WAY_SCALE) as f32)));
                }
            }
        }
        out
    }

    #[test]
    #[ignore = "TEMP counts"]
    fn temp_counts() {
        let d = SkyData::load(&SkyData::default_dir(), "research").unwrap();
        let mut p: Vec<f64> = d.stars.iter().map(star_peak).collect();
        p.sort_by(|a, b| b.total_cmp(a));
        for (name, fov) in [("40deg", 40f64), ("60deg", 60.0), ("8deg", 8.0)] {
            let omega = (2.0 * (0.5 * fov).to_radians().tan() / 1080.0).powi(2);
            for l in [8000.0, 5000.0, 2000.0, 500.0, 100.0, 10.0, 1.0, 0.1, 0.01, 0.001] {
                println!("{name} adapt {l} cd/m2: {} of {}", stars_visible(&p, 0.0625 * 683.0 / l, omega), p.len());
            }
        }
        for _ in 0..3 {
            let t = std::time::Instant::now();
            let c = milky_way_cube(&d.milky_way_hpx8, MILKY_WAY_FACE);
            println!("cube {:?} {}", t.elapsed(), c.iter().fold(0u64, |a, &b| a.wrapping_mul(31).wrapping_add(b as u64)));
        }
        for _ in 0..3 {
            let t = std::time::Instant::now();
            let c = old_cube(&d.milky_way_hpx8, MILKY_WAY_FACE);
            println!("old cube {:?} {}", t.elapsed(), c.iter().fold(0u64, |a, &b| a.wrapping_mul(31).wrapping_add(b as u64)));
        }
    }

    #[test]
    fn lommel_seeliger_disc_integral() {
        // Integral over the disc of mu0 / (mu0 + mu) (distant sphere, unit disc area pi)
        // against 0.5 pi Phi_LS(alpha), the normalisation used for the Moon.
        for alpha_deg in [0.0f64, 10.0, 45.0, 90.0, 120.0, 150.0] {
            let a = alpha_deg.to_radians();
            let to_sun = DVec3::new(a.sin(), 0.0, -a.cos());
            let n_grid = 800;
            let mut sum = 0.0;
            for j in 0..n_grid {
                for i in 0..n_grid {
                    let x = 2.0 * (i as f64 + 0.5) / n_grid as f64 - 1.0;
                    let y = 2.0 * (j as f64 + 0.5) / n_grid as f64 - 1.0;
                    let r2 = x * x + y * y;
                    if r2 >= 1.0 {
                        continue;
                    }
                    let mu = (1.0 - r2).sqrt();
                    // Normal of the visible point; the observer is at -z (as in the shader,
                    // n = e rho - c mu with c = +z).
                    let n = DVec3::new(x, y, -mu);
                    let mu0 = n.dot(to_sun);
                    if mu0 > 0.0 {
                        sum += mu0 / (mu0 + mu);
                    }
                }
            }
            let area = sum * (2.0 / n_grid as f64).powi(2);
            let model = 0.5 * std::f64::consts::PI * lommel_seeliger_phase(a);
            assert!((area / model - 1.0).abs() < 2e-3, "alpha {alpha_deg}: {area} vs {model}");
        }
    }

    #[test]
    fn rgb9e5_round_trip() {
        for c in [[1.0f32, 0.5, 0.25], [1e-3, 2e-3, 3e-4], [60_000.0, 1.0, 0.0], [0.0, 0.0, 0.0], [3.7e-5, 1e-6, 2e-5]] {
            let d = rgb9e5_decode(rgb9e5(c));
            let m = c.iter().fold(0f32, |a, &b| a.max(b));
            for k in 0..3 {
                assert!((d[k] - c[k]).abs() <= m / 512.0 + 1e-12, "{c:?} -> {d:?}");
            }
        }
    }

    #[test]
    fn cube_faces_cover_the_sphere_once() {
        // Every face centre maps to its axis, and the face selected by the largest
        // component is the face that produced the direction.
        let axes = [DVec3::X, -DVec3::X, DVec3::Y, -DVec3::Y, DVec3::Z, -DVec3::Z];
        for f in 0..6 {
            assert_eq!(cube_dir(f, 0.0, 0.0), axes[f as usize]);
            for (s, t) in [(0.9, 0.3), (-0.7, 0.8), (0.2, -0.95)] {
                let d = cube_dir(f, s, t);
                let a = d.abs();
                let major = if a.x >= a.y && a.x >= a.z { if d.x > 0.0 { 0 } else { 1 } } else if a.y >= a.z { if d.y > 0.0 { 2 } else { 3 } } else if d.z > 0.0 { 4 } else { 5 };
                assert_eq!(major, f);
            }
        }
    }

    #[test]
    fn pixel_solid_angles_sum_to_the_frustum() {
        let (w, h) = (64u32, 36u32);
        let vp = look_view_proj(DVec3::X, DVec3::Z, 60.0, w as f64 / h as f64);
        let (sx, sy) = pixel_tangent_size(&vp, w, h);
        let total: f64 = (0..h).flat_map(|j| (0..w).map(move |i| (i, j))).map(|(i, j)| pixel_solid_angle(i, j, w, h, sx, sy)).sum();
        // Rectangle with half tangents a, b: 4 atan(a b / sqrt(1 + a^2 + b^2)).
        let (a, b) = (0.5 * w as f64 * sx, 0.5 * h as f64 * sy);
        let exact = 4.0 * (a * b / (1.0 + a * a + b * b).sqrt()).atan();
        assert!((total / exact - 1.0).abs() < 1e-12);
        assert!((b - 30f64.to_radians().tan()).abs() < 1e-12);
        assert!((camera_forward(&vp) - DVec3::X).length() < 1e-12);
    }
}
