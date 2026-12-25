//! `water.surface` (lake rows): one full-screen raster draw over `color.hdr` after the
//! material resolve and before `atmosphere.composite`, blended by the pixel's water
//! fraction (shaders/lakes.slang). Reads `vis.depth`, `light.sun_vis` and the
//! atmosphere's consumer set (sun and sky radiance).

use std::rc::Rc;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3};
use stw_render_core::{ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, vis::VIS_DEPTH};

use crate::mirror::{self, Anchor};
use crate::wave_pass::{WAVES_RANGE_M, WaveGpu, WavesPass};
use crate::waves::{Spectrum, WaveField, WaveInput, WaveTime};
use crate::{LakeBody, Region};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/lakes.spv"));
/// The shared pass name (ocean spec "Outputs"); this crate draws its lake rows.
pub const PASS_NAME: &str = "water.surface";
pub const COLOR_HDR: ResourceId = ResourceId::Shared("color.hdr");
pub const LIGHT_SUN_VIS: ResourceId = ResourceId::Transient("light.sun_vis");
/// Body rows on the GPU (ids 0..MAX_BODIES; row 0 is the ocean's, unused here).
pub const MAX_BODIES: usize = 32;
/// Shore distance unit in the GPU coverage texture's second channel (m per step).
pub const GPU_SHORE_UNIT_M: f32 = 50.0;

fn shore_unit(r: &Region) -> f32 {
    if r.shore_unit_m < crate::SHORE_UNIT_M { r.shore_unit_m as f32 } else { GPU_SHORE_UNIT_M }
}
/// Footprints (m) over which the per-pixel shoreline hands over to the coverage pyramid:
/// terrain's data under the lakes is Copernicus at about 19 m (v4 level 19).
pub const FINE_FOOTPRINT_M: [f32; 2] = [20.0, 80.0];
/// Noise anchor of the gust field (planet-fixed): the Great Salt Lake's centre.
pub const ANCHOR_LATLON: (f64, f64) = (41.0, -112.5);
/// Gust modulation of the slope variance (zero-mean, relative). Unmeasured first cut;
/// README Decision 3 (gust patches); `wind` will supply the field.
pub const GUST_AMPLITUDE: f32 = 0.6;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct LakeFrame {
    sky_ratio: [f32; 4],
    water_sky: [[f32; 4]; 256],
    inv_view_proj: [[f32; 4]; 4],
    view_proj: [[f32; 4]; 4],
    cam: [f32; 4],
    up_c: [f32; 4],
    anchor_rel: [f32; 4],
    anchor_e: [f32; 4],
    anchor_n: [f32; 4],
    region: [f32; 4],
    region_size: [f32; 4],
    local_grid: [f32; 4],
    grid: [f32; 4],
    grid_size: [f32; 4],
    wind: [f32; 4],
    fine: [f32; 4],
    sun: [f32; 4],
    /// Explicit waves (water-lakes-0005 step B): (active body id or 0, 0, 0, 0).
    waves: [f32; 4],
    /// Camera minus the active body's wave anchor (m, ECEF axes).
    wave_rel: [f32; 4],
    wave_e: [f32; 4],
    wave_n: [f32; 4],
    /// Tile lengths of the cascades (m).
    wave_tile: [f32; 4],
    /// Slope variance of each cascade along and across the wind: (c0 up, c0 cross, c1 up,
    /// c1 cross), (c2 up, c2 cross, 0, 0).
    wave_var0: [f32; 4],
    wave_var1: [f32; 4],
    long_var: [f32; 4],
    ridge_proj: [[f32; 4]; 4],
    ridge: [f32; 4],
    inlet: [[f32; 4]; 5],
    inlet_flow: [[f32; 4]; 5],
    rain: [f32; 4],
    rain_origin: [f32; 4],
    /// Off-screen mirror (src/mirror.rs): camera minus its anchor (ECEF axes, m), 1 when built;
    /// east and north at the anchor.
    mirror_rel: [f32; 4],
    mirror_e: [f32; 4],
    mirror_n: [f32; 4],
    wind_field: stw_wind::FieldRows,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct LakeGpu {
    level: [f32; 4],
    rrs: [f32; 4],
    k: [f32; 4],
    bed: [f32; 4],
    /// (east, north m/s: the 10 m wind vector, toward), surfactant 0..1, slope variance factor
    wind: [f32; 4],
    ice: [f32; 4],
}

/// Local surface water entering a receiving body (ADR 0049).
#[derive(Clone, Copy, Debug)]
pub struct Inflow {
    pub position: DVec3,
    pub body: u8,
    /// Cubic metres per second.
    pub discharge: f32,
    pub fines_g_l: f32,
    /// Downstream east/north and channel width in metres. Zero for sheet runoff.
    pub dir: [f32; 2],
    pub width: f32,
}

/// Per-frame inputs.
#[derive(Clone, Copy, Debug)]
pub struct LakeFrameInput<'a> {
    pub water_sky: Option<[[f32; 4]; 256]>,
    pub sky_ratio: [f32; 3],
    pub entrances: &'a [Inflow],
    pub inflow: Option<Inflow>,
    /// Strength, seconds from onset, inverse tile width and padding.
    pub rain: [f32; 4],
    /// Camera minus event origin in ECEF metres and tile opacity.
    pub rain_origin: [f32; 4],
    pub camera_ecef: DVec3,
    /// Camera-relative view-projection.
    pub view_proj: DMat4,
    /// Vertical field of view / image height (radians per pixel).
    pub px_angle: f64,
    pub sun_dir: DVec3,
    /// Apply `light.sun_vis`.
    pub sun_vis: bool,
    pub pre_exposure: f64,
    /// World month (1..=12): the level's seasonal anomaly.
    pub month: u32,
    /// Seconds of world time (waves and gusts move with it; reduced mod 2,048 s here).
    pub time_s: f64,
    /// World UTC hour of day (fractional): picks the hour in the wind climatology.
    pub utc_hour: f64,
    /// Rows of the shared wind field (ADR 0100): gusts over the body's mean wind.
    pub wind_field: stw_wind::FieldRows,
    /// Share of snow on the land around: the mirrored terrain stores bare ground.
    pub snow: f32,
}

/// Visible-area ramp rule for `lakes.slang` (generated by `tools/vis_quadrature.py`): the
/// 4-node Gauss rule for max(z* - z, 0) phi(z), per z* step (33, -6 to 10), 4 nodes then 4 weights.
#[rustfmt::skip]
const VIS_RULE: [[f32; 4]; 66] = [
    [-7.481519, -6.81044, -6.37471, -6.110338],
    [0.002245, 0.093772, 0.494664, 0.409319],
    [-7.070485, -6.363497, -5.900774, -5.618316],
    [0.002386, 0.096462, 0.496682, 0.404469],
    [-6.668758, -5.922933, -5.430301, -5.127425],
    [0.00256, 0.099691, 0.499015, 0.398733],
    [-6.277536, -5.489776, -4.963946, -4.637904],
    [0.002777, 0.103597, 0.501712, 0.391915],
    [-5.898154, -5.065236, -4.502518, -4.150054],
    [0.003049, 0.108358, 0.504822, 0.38377],
    [-5.532086, -4.650737, -4.047018, -3.664267],
    [0.003397, 0.114208, 0.508393, 0.374002],
    [-5.18093, -4.247941, -3.598692, -3.181053],
    [0.003846, 0.121448, 0.512454, 0.362251],
    [-4.846394, -3.858765, -3.159092, -2.701088],
    [0.004434, 0.130465, 0.516998, 0.348103],
    [-4.530248, -3.485392, -2.730144, -2.225275],
    [0.005211, 0.141745, 0.521946, 0.331097],
    [-4.234273, -3.130259, -2.314233, -1.754841],
    [0.006249, 0.155874, 0.527097, 0.31078],
    [-3.960181, -2.796002, -1.914271, -1.291465],
    [0.007641, 0.173507, 0.532054, 0.286798],
    [-3.709528, -2.485369, -1.53375, -0.837478],
    [0.009503, 0.195274, 0.53616, 0.259064],
    [-3.483611, -2.201068, -1.176735, -0.396121],
    [0.011959, 0.221578, 0.538465, 0.227998],
    [-3.28337, -1.945575, -0.847735, 0.028103],
    [0.015112, 0.252279, 0.537844, 0.194765],
    [-3.109305, -1.720896, -0.55141, 0.429046],
    [0.018981, 0.286342, 0.533328, 0.161349],
    [-2.961401, -1.528323, -0.292064, 0.798669],
    [0.023432, 0.321672, 0.524639, 0.130257],
    [-2.839075, -1.368205, -0.072941, 1.127343],
    [0.028148, 0.355419, 0.512622, 0.103812],
    [-2.741076, -1.239719, 0.104592, 1.405399],
    [0.032676, 0.384775, 0.499176, 0.083373],
    [-2.665345, -1.140633, 0.241807, 1.626305],
    [0.036574, 0.407881, 0.48653, 0.069014],
    [-2.608861, -1.06715, 0.343039, 1.790342],
    [0.039573, 0.424333, 0.47631, 0.059783],
    [-2.567748, -1.014137, 0.415218, 1.905665],
    [0.041656, 0.435048, 0.469026, 0.05427],
    [-2.537857, -0.976027, 0.466268, 1.984927],
    [0.043002, 0.441617, 0.46426, 0.051121],
    [-2.515588, -0.947988, 0.503143, 2.040204],
    [0.043849, 0.445579, 0.461246, 0.049326],
    [-2.498356, -0.926563, 0.530802, 2.080227],
    [0.044391, 0.448026, 0.459316, 0.048267],
    [-2.484521, -0.90957, 0.552362, 2.11043],
    [0.044752, 0.449607, 0.458034, 0.047607],
    [-2.473084, -0.89568, 0.569709, 2.134045],
    [0.045002, 0.450676, 0.457149, 0.047173],
    [-2.463418, -0.884061, 0.584013, 2.15304],
    [0.045182, 0.451427, 0.456516, 0.046875],
    [-2.455111, -0.874169, 0.596037, 2.168668],
    [0.045315, 0.451972, 0.45605, 0.046663],
    [-2.447875, -0.865627, 0.606303, 2.181761],
    [0.045415, 0.452378, 0.455699, 0.046508],
    [-2.441503, -0.858165, 0.61518, 2.192898],
    [0.045493, 0.452686, 0.45543, 0.046391],
    [-2.435843, -0.851582, 0.622938, 2.202492],
    [0.045553, 0.452926, 0.455219, 0.046302],
    [-2.430774, -0.845727, 0.629782, 2.210847],
    [0.045602, 0.453114, 0.455051, 0.046232],
    [-2.426207, -0.840483, 0.635865, 2.21819],
    [0.045641, 0.453265, 0.454917, 0.046177],
];

#[derive(Clone, Copy)]
struct Ridge {
    camera: DVec3,
    forward: DVec3,
    sun: DVec3,
    proj: DMat4,
    exposure: f64,
    time: f64,
}

struct Shared {
    ridge: Option<wgpu::Texture>,
    capture: std::cell::Cell<Option<Ridge>>,
    last: std::cell::Cell<Option<Ridge>>,
    scene: bool,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    atmo_layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    bodies: wgpu::Buffer,
    body_tex: wgpu::TextureView,
    cov_tex: wgpu::TextureView,
    grid_tex: wgpu::TextureView,
    sampler: wgpu::Sampler,
    waves: Rc<WaveGpu>,
    repeat: wgpu::Sampler,
    fetch_tex: wgpu::Texture,
    fetch_view: wgpu::TextureView,
    /// Per-term dump (`STW_LAKES_TERMS=WxH,DIR`): 2 x float4 per pixel, or 32 bytes when off.
    terms: wgpu::Buffer,
    vis_rule: wgpu::Buffer,
    mirror: wgpu::Texture,
    mirror_view: wgpu::TextureView,
    skyline: wgpu::Texture,
    skyline_view: wgpu::TextureView,
    lean: bool,
    /// A lake's bounding sphere meets this frame's frustum.
    in_view: std::cell::Cell<bool>,
    /// Another pass reads the scene copy.
    lent: std::cell::Cell<bool>,
    shore: wgpu::Texture,
    shore_view: wgpu::TextureView,
}

const SCENE: ResourceId = ResourceId::Transient("water_lakes.before_surface");

/// Copies `color.hdr` for the passes that look through or into water. Left out when no lake is
/// in the frustum and no other pass borrowed the copy (`Lakes::dry_scene`).
struct LakeScene(Rc<Shared>);
impl Pass for LakeScene {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "water_lakes.scene", kind: PassKind::Copy, reads: &[COLOR_HDR], writes: &[COLOR_HDR, SCENE], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        if !self.0.in_view.get() && !self.0.lent.get() {
            return;
        }
        let res = ctx.resources;
        let src = res.texture(COLOR_HDR);
        ctx.encoder().copy_texture_to_texture(src.as_image_copy(), res.texture(SCENE).as_image_copy(), src.size());
    }
}

// Save the distant environment only after the sky has been drawn. The
// dry surface snapshot contains unlit background pixels at sky directions.
struct RidgeCapture(Rc<Shared>);
impl Pass for RidgeCapture {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "water_lakes.environment", kind: PassKind::Copy, reads: &[COLOR_HDR], writes: &[COLOR_HDR], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        if let (Some(view), Some(ridge)) = (self.0.capture.take(), &self.0.ridge) {
            let src = ctx.resources.texture(COLOR_HDR);
            ctx.encoder().copy_texture_to_texture(src.as_image_copy(), ridge.as_image_copy(), src.size());
            self.0.last.set(Some(view));
        }
    }
}

pub struct LakesPass {
    cloud: Option<ResourceId>,
    shared: Rc<Shared>,
    reads: &'static [ResourceId],
    bind: Option<(u64, wgpu::BindGroup, wgpu::BindGroup)>,
}

/// A body's wave anchor and texel centres, (lat, lon) in radians.
type BodyPoints = ((f64, f64), Vec<(f64, f64)>);
/// The active body's field: key (body, month, tenth of an hour), field, per-cascade slope
/// variance (along, across the wind).
type ActiveField = ((u32, u32, i64), WaveField, [[f64; 2]; 5]);
/// A field built on a worker thread: the active field plus its GPU mode table and the
/// build time (ms).
type BuiltField = (ActiveField, Vec<[u32; 4]>, f64);
/// Body-table key of a fetch map being built and the channel its mip chain arrives on.
type FetchPending = ((u32, i64), std::sync::mpsc::Receiver<Vec<(usize, usize, Vec<u8>)>>);
/// Key of a field being built and the channel its result arrives on.
type PendingField = ((u32, u32, i64), std::sync::mpsc::Receiver<BuiltField>);

/// Anchor and sun of a mirror being built and the channel its texels arrive on.
type MirrorPending = ((Anchor, DVec3), std::sync::mpsc::Receiver<(Vec<u16>, Vec<f32>)>);

/// The handle the app keeps (per-frame inputs).
pub struct Lakes {
    shared: Rc<Shared>,
    pub region: Arc<Region>,
    cov_mips: u32,
    fetch_med: Vec<[f32; crate::FETCH_DIRS]>,
    /// (month, tenth of an hour) the body table was last written for.
    rows_key: std::cell::Cell<(u32, i64)>,
    /// Per body: wave anchor (lat, lon, rad) and up to 4,096 texel centres (lat, lon, rad)
    /// for the nearest-body search.
    body_pts: Vec<BodyPoints>,
    /// Sphere round each body, for the frustum test.
    bounds: Vec<(DVec3, f64)>,
    /// The active body's field and its key (body, month, tenth of an hour).
    field: std::cell::RefCell<Option<ActiveField>>,
    /// Field being built on a worker thread (key, result channel). The render thread keeps
    /// drawing the current field until the new one arrives (no frame waits on a rebuild).
    pending: std::cell::RefCell<Option<PendingField>>,
    /// Frames seen (for the `STW_LAKES_WAVES_REBUILD=N` test hook).
    frames: std::cell::Cell<u64>,
    /// Body id per half-resolution fetch texel (shared with the fetch-map worker).
    body_half: Arc<Vec<u8>>,
    /// Per-pixel fetch map being built on a worker thread for a body-table key.
    fetch_pending: std::cell::RefCell<Option<FetchPending>>,
    /// Per-term radiance dump (debug, `STW_LAKES_TERMS`).
    terms_dump: std::cell::RefCell<Option<TermsDump>>,
    /// Terrain behind the off-screen mirror (`set_terrain`), its anchor and sun, and the one
    /// being built.
    terrain: Option<Arc<stw_terrain::Terrain>>,
    mirror: std::cell::Cell<Option<(Anchor, DVec3)>>,
    mirror_pending: std::cell::RefCell<Option<MirrorPending>>,
    mirror_started: std::cell::Cell<bool>,
}

/// Per-term radiance dump for the lod-pair diagnosis (`STW_LAKES_TERMS=WxH,DIR`, W x H the
/// render size): every frame the lakes pass writes, per pixel, the glint, sky reflection and
/// upwelling radiance (linear, before exposure, channel mean, after the visible-area weight)
/// and (alpha, weight, resolved slope variance, view cosine); this reads them back (a
/// blocking map, debug only), averages over frames and rewrites `DIR/terms_WxH.f32`
/// (8 f32 per pixel, means over frames the pixel was water) and `DIR/terms_WxH.n` (u32
/// frame counts) every 30 frames.
struct TermsDump {
    w: usize,
    h: usize,
    dir: std::path::PathBuf,
    readback: Option<wgpu::Buffer>,
    sum: Vec<[f64; 8]>,
    n: Vec<u32>,
    tag: u32,
}

impl TermsDump {
    fn from_env() -> Option<TermsDump> {
        let v = std::env::var("STW_LAKES_TERMS").ok()?;
        let (size, dir) = v.split_once(',')?;
        let (w, h) = size.split_once('x')?;
        let (w, h): (usize, usize) = (w.parse().ok()?, h.parse().ok()?);
        Some(TermsDump { w, h, dir: dir.into(), readback: None, sum: vec![[0.0; 8]; w * h], n: vec![0; w * h], tag: 0 })
    }

    /// Reads back the previous frame's terms (tagged `self.tag`), accumulates, and returns
    /// the tag for this frame.
    fn step(&mut self, gpu: &GpuContext, src: &wgpu::Buffer) -> u32 {
        let size = (self.w * self.h * 32) as u64;
        if self.tag > 0 {
            let rb = self.readback.get_or_insert_with(|| {
                gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("water_lakes.terms.readback"), size, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false })
            });
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            enc.copy_buffer_to_buffer(src, 0, rb, 0, size);
            gpu.queue.submit([enc.finish()]);
            let slice = rb.slice(..);
            slice.map_async(wgpu::MapMode::Read, |_| {});
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            {
                let data = slice.get_mapped_range().expect("terms map");
                let v: &[f32] = bytemuck::cast_slice(&data);
                for i in 0..self.w * self.h {
                    let t = &v[i * 8..i * 8 + 8];
                    if t[3] as u32 == self.tag && t[4] > 0.999 {
                        let s = &mut self.sum[i];
                        for k in 0..8 {
                            s[k] += t[k] as f64;
                        }
                        self.n[i] += 1;
                    }
                }
            }
            rb.unmap();
            if self.tag.is_multiple_of(30) {
                let _ = std::fs::create_dir_all(&self.dir);
                let means: Vec<f32> = self.sum.iter().zip(&self.n).flat_map(|(s, &n)| s.map(|x| if n > 0 { (x / n as f64) as f32 } else { 0.0 })).collect();
                let _ = std::fs::write(self.dir.join(format!("terms_{}x{}.f32", self.w, self.h)), bytemuck::cast_slice(&means));
                let _ = std::fs::write(self.dir.join(format!("terms_{}x{}.n", self.w, self.h)), bytemuck::cast_slice(&self.n));
            }
        }
        self.tag += 1;
        self.tag
    }
}

/// Dominant-body mip chain: each parent texel takes the most frequent non-zero id of its
/// children (so a coarse pixel finds the body its coverage belongs to).
pub fn body_mips(w: usize, h: usize, base: &[u8]) -> Vec<(usize, usize, Vec<u8>)> {
    let mut out = vec![(w, h, base.to_vec())];
    while out.last().is_some_and(|(w, h, _)| *w > 1 || *h > 1) {
        let (pw, ph, p) = out.last().unwrap();
        let (pw, ph) = (*pw, *ph);
        let (nw, nh) = ((pw / 2).max(1), (ph / 2).max(1));
        let mut v = vec![0u8; nw * nh];
        for j in 0..nh {
            for i in 0..nw {
                let mut ids = [0u8; 9];
                let mut cnt = [0u8; 9];
                let mut n = 0;
                let yr = (2 * j).min(ph - 1)..if j + 1 == nh { ph } else { (2 * j + 2).min(ph) };
                for y in yr {
                    let xr = (2 * i).min(pw - 1)..if i + 1 == nw { pw } else { (2 * i + 2).min(pw) };
                    for x in xr {
                        let id = p[y * pw + x];
                        if id == 0 {
                            continue;
                        }
                        match ids[..n].iter().position(|&a| a == id) {
                            Some(k) => cnt[k] += 1,
                            None => {
                                ids[n] = id;
                                cnt[n] = 1;
                                n += 1;
                            }
                        }
                    }
                }
                if n > 0 {
                    let best = (0..n).max_by_key(|&k| (cnt[k], std::cmp::Reverse(ids[k]))).unwrap();
                    v[j * nw + i] = ids[best];
                }
            }
        }
        out.push((nw, nh, v));
    }
    out
}

/// Area-mean mip chain of interleaved u8 channels (same rule as `stw-snow-ice`): parent
/// = rounded mean of its children, odd edges folding in the third child, so every
/// source texel counts once and coverage aggregates exactly up to rounding.
pub fn mean_mips(w: usize, h: usize, ch: usize, base: &[u8]) -> Vec<(usize, usize, Vec<u8>)> {
    let mut out = vec![(w, h, base.to_vec())];
    while out.last().is_some_and(|(w, h, _)| *w > 1 || *h > 1) {
        let (pw, ph, p) = out.last().unwrap();
        let (pw, ph) = (*pw, *ph);
        let (nw, nh) = ((pw / 2).max(1), (ph / 2).max(1));
        let span = |i: usize, n: usize, pn: usize| {
            let lo = (2 * i).min(pn - 1);
            let hi = if i + 1 == n { pn } else { (2 * i + 2).min(pn) };
            lo..hi
        };
        let mut v = vec![0u8; nw * nh * ch];
        for j in 0..nh {
            for i in 0..nw {
                for c in 0..ch {
                    let (mut s, mut n) = (0u32, 0u32);
                    for y in span(j, nh, ph) {
                        for x in span(i, nw, pw) {
                            s += p[(y * pw + x) * ch + c] as u32;
                            n += 1;
                        }
                    }
                    v[(j * nw + i) * ch + c] = ((s + n / 2) / n) as u8;
                }
            }
        }
        out.push((nw, nh, v));
    }
    out
}

fn upload(gpu: &GpuContext, label: &str, format: wgpu::TextureFormat, bpp: usize, levels: &[(usize, usize, Vec<u8>)]) -> wgpu::TextureView {
    let t = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: levels[0].0 as u32, height: levels[0].1 as u32, depth_or_array_layers: 1 },
        mip_level_count: levels.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    write_levels_bpp(gpu, &t, bpp, levels);
    t.create_view(&Default::default())
}

/// Writes a mip chain of a 1-byte-per-texel texture.
fn write_levels(gpu: &GpuContext, t: &wgpu::Texture, levels: &[(usize, usize, Vec<u8>)]) {
    write_levels_bpp(gpu, t, 1, levels);
}

fn write_levels_bpp(gpu: &GpuContext, t: &wgpu::Texture, bpp: usize, levels: &[(usize, usize, Vec<u8>)]) {
    for (mip, (w, h, data)) in levels.iter().enumerate() {
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: t, mip_level: mip as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some((w * bpp) as u32), rows_per_image: Some(*h as u32) },
            wgpu::Extent3d { width: *w as u32, height: *h as u32, depth_or_array_layers: 1 },
        );
    }
}

/// Bottom albedo per IOP set (lakebed_class pages do not exist yet): oolitic sand for
/// the Great Salt Lake (bright, about 0.3; UNVERIFIED), silt for Utah Lake, rock for tarns.
fn bottom_albedo(set: &str) -> [f32; 3] {
    match set {
        s if s.starts_with("gsl") => [0.32, 0.30, 0.26],
        s if s.starts_with("utah") => [0.14, 0.13, 0.11],
        _ => [0.12, 0.12, 0.11],
    }
}

// water-build casts from the odd corner of each 2x2 cell. Body IDs extend
// onto dry land for shoreline shading, so test the fetch sample itself.
fn fetch_body(r: &Region, i: usize) -> u8 {
    let x = 2 * (i % r.fetch_cols) + 1;
    let y = 2 * (i / r.fetch_cols) + 1;
    r.body[y * r.cols + x]
}

/// Median fetch (m) per body and fetch direction (wind blowing toward azimuth 22.5 deg x d),
/// over the body's half-resolution fetch texels: the fetch the body's slope variance uses.
fn fetch_medians(r: &Region) -> Vec<[f32; crate::FETCH_DIRS]> {
    let mut per: Vec<Vec<[u16; crate::FETCH_DIRS]>> = vec![Vec::new(); MAX_BODIES];
    for y in 0..r.fetch_rows {
        for x in 0..r.fetch_cols {
            let id = fetch_body(r, y * r.fetch_cols + x) as usize;
            if id == 0 || id >= MAX_BODIES {
                continue;
            }
            let base = (y * r.fetch_cols + x) * crate::FETCH_DIRS;
            let mut f = [0u16; crate::FETCH_DIRS];
            f.copy_from_slice(&r.fetch[base..base + crate::FETCH_DIRS]);
            if f.iter().any(|&v| v != 0) {
                per[id].push(f);
            }
        }
    }
    per.into_iter()
        .map(|mut v| {
            let mut out = [0.0f32; crate::FETCH_DIRS];
            if v.is_empty() {
                return out;
            }
            for (d, o) in out.iter_mut().enumerate() {
                let mid = v.len() / 2;
                v.select_nth_unstable_by_key(mid, |f| f[d]);
                *o = v[mid][d] as f32 * crate::FETCH_UNIT_M as f32;
            }
            out
        })
        .collect()
}

/// Per-pixel fetch (water-lakes-0005 step C): at each half-resolution fetch texel, the
/// fetch-limited slope variance factor for that texel's effective fetch along its body's
/// wind, over the median of that factor over the body's texels (so the median texel keeps
/// the body table's factor), as R8Unorm x 2 with area-mean mips. 1 off water.
/// `winds[id]` = (wind blowing toward, rad clockwise from north; speed).
///
/// Effective fetch (Saville et al. 1962, the Shore Protection Manual method): the
/// cos^2-weighted mean of the fetch over directions within 45 deg of the wind, here 5 rays
/// 22.5 deg apart, each linear between the two nearest of the 16 stored directions. Waves
/// at a point are fed from a spread of directions, so a single dry speck upwind does not
/// cast a sharp calm lane: with one ray, every speck in the bed raster drew a straight lane
/// tens of km long across the Great Salt Lake (step C review). The factor comes from a
/// 64-step log table per body (4 m to 400 km). The factor is then smoothed over the water
/// (`smooth_water`, sigma 3 texels, about 540 m), which removes the remaining lanes.
fn fetch_ratio_map(fetch: &[u16], body_half: &[u8], cols: usize, rows: usize, winds: &[Option<(f64, f64)>]) -> Vec<(usize, usize, Vec<u8>)> {
    const STEPS: usize = 64;
    const SPREAD: [(f64, f64); 5] = [(-2.0, 0.5), (-1.0, 0.853_553), (0.0, 1.0), (1.0, 0.853_553), (2.0, 0.5)]; // (offset in 22.5 deg, cos^2)
    let (x0, x1) = (4.0f64.ln(), 4.0e5f64.ln());
    let tables: Vec<Option<(f64, Vec<f64>)>> = winds
        .iter()
        .map(|w| w.map(|(dir, sp)| (dir, (0..=STEPS).map(|i| crate::wind::fetch_factor(sp, (x0 + (x1 - x0) * i as f64 / STEPS as f64).exp())).collect())))
        .collect();
    let wsum: f64 = SPREAD.iter().map(|s| s.1).sum();
    let mut factor = vec![f32::NAN; cols * rows];
    for (i, o) in factor.iter_mut().enumerate() {
        let Some(Some((dir, tab))) = tables.get(body_half[i] as usize) else { continue };
        let base = i * crate::FETCH_DIRS;
        if fetch[base..base + crate::FETCH_DIRS].iter().all(|&f| f == 0) {
            continue;
        }
        let d = dir.rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * crate::FETCH_DIRS as f64;
        let mut f = 0.0;
        for (off, w) in SPREAD {
            let dd = (d + off).rem_euclid(crate::FETCH_DIRS as f64);
            let (i0, t) = (dd.floor() as usize % crate::FETCH_DIRS, dd.fract());
            f += w * (fetch[base + i0] as f64 * (1.0 - t) + fetch[base + (i0 + 1) % crate::FETCH_DIRS] as f64 * t);
        }
        let f = f / wsum * crate::FETCH_UNIT_M;
        let u = ((f.max(4.0).ln() - x0) / (x1 - x0) * STEPS as f64).clamp(0.0, STEPS as f64);
        let k = (u as usize).min(STEPS - 1);
        *o = (tab[k] + (tab[k + 1] - tab[k]) * (u - k as f64)) as f32;
    }
    let factor = smooth_water(&factor, cols, rows, 3.0);
    let mut med = vec![1.0f32; winds.len()];
    for (id, m) in med.iter_mut().enumerate() {
        let mut v: Vec<f32> = (0..cols * rows).filter(|&i| body_half[i] as usize == id && !factor[i].is_nan()).map(|i| factor[i]).collect();
        if !v.is_empty() {
            let mid = v.len() / 2;
            *m = *v.select_nth_unstable_by(mid, f32::total_cmp).1;
        }
    }
    let out: Vec<u8> = (0..cols * rows)
        .map(|i| if factor[i].is_nan() { 128 } else { (factor[i] / med[body_half[i] as usize].max(1e-6) * 127.5).round().clamp(0.0, 255.0) as u8 })
        .collect();
    mean_mips(cols, rows, 1, &out)
}

/// Gaussian blur (sigma in texels) over the water texels only (NaN elsewhere), separable and
/// normalized by the water weight, so shore texels average only water. With the 5-ray
/// spreading it leaves a 1-texel dry speck's lane at about 3% of its single-ray contrast,
/// while bands a few km wide (the calm water off an upwind shore) keep their shape.
fn smooth_water(f: &[f32], cols: usize, rows: usize, sigma: f64) -> Vec<f32> {
    let r = (3.0 * sigma).ceil() as isize;
    let k: Vec<f32> = (-r..=r).map(|i| (-(i * i) as f64 / (2.0 * sigma * sigma)).exp() as f32).collect();
    let pass = |src: &[f32], horizontal: bool| -> Vec<f32> {
        let mut out = vec![f32::NAN; cols * rows];
        for y in 0..rows {
            for x in 0..cols {
                if src[y * cols + x].is_nan() && f[y * cols + x].is_nan() {
                    continue;
                }
                let (mut s, mut w) = (0.0f32, 0.0f32);
                for (j, &kw) in k.iter().enumerate() {
                    let o = j as isize - r;
                    let (xx, yy) = if horizontal { (x as isize + o, y as isize) } else { (x as isize, y as isize + o) };
                    if xx < 0 || yy < 0 || xx >= cols as isize || yy >= rows as isize {
                        continue;
                    }
                    let v = src[yy as usize * cols + xx as usize];
                    if !v.is_nan() {
                        s += kw * v;
                        w += kw;
                    }
                }
                if w > 0.0 {
                    out[y * cols + x] = s / w;
                }
            }
        }
        out
    };
    let h = pass(f, true);
    let v = pass(&h, false);
    // Keep only water texels.
    v.iter().zip(f).map(|(&a, &b)| if b.is_nan() { f32::NAN } else { a }).collect()
}

/// Inputs of `fetch_ratio_map` for the body table's winds at a world hour.
/// `STW_LAKES_FETCH_PX=0` turns the map off (ratio 1: the body's median fetch everywhere).
fn fetch_winds(bodies: &[LakeBody], utc_hour: f64) -> Vec<Option<(f64, f64)>> {
    let mut w = vec![None; MAX_BODIES];
    if std::env::var("STW_LAKES_FETCH_PX").is_ok_and(|v| v == "0") {
        return w;
    }
    for b in bodies {
        let [e, n] = wind_vector(b, utc_hour).map(|v| v as f32 as f64);
        if let Some(slot) = w.get_mut(b.id as usize) {
            *slot = Some((e.atan2(n), e.hypot(n)));
        }
    }
    w
}

/// Climatology or STW_LAKES_WIND="E,N" (m/s). Only the body table and a new
/// wave field need the two spectrum integrations in body_wind.
fn wind_vector(b: &LakeBody, utc_hour: f64) -> [f64; 2] {
    let ov: Vec<f64> = std::env::var("STW_LAKES_WIND").ok().map_or(vec![], |v| v.split(',').filter_map(|x| x.parse().ok()).collect());
    let (e, n) = if ov.len() == 2 {
        (ov[0], ov[1])
    } else {
        let (sp, to) = crate::wind::june_wind(crate::wind::lake_key(b), utc_hour);
        let sp = sp * crate::wind::shelter(crate::wind::lake_key(b));
        (sp * to.sin(), sp * to.cos())
    };
    [e, n]
}

fn body_wind([e, n]: [f64; 2], fetch: &[f32; crate::FETCH_DIRS]) -> [f32; 4] {
    let envf = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f64>().ok());
    let sp = e.hypot(n);
    let d = (e.atan2(n).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * crate::FETCH_DIRS as f64).round() as usize % crate::FETCH_DIRS;
    let factor = crate::wind::fetch_factor(sp, fetch[d].max(1.0) as f64) * crate::wind::calm(sp) * envf("STW_LAKES_MSS_SCALE").unwrap_or(1.0);
    [e as f32, n as f32, envf("STW_LAKES_SURFACTANT").unwrap_or(0.0) as f32, factor as f32]
}

// Manual freshwater comparison, independent of the land snow field.
// Progress is a morphological control, not an observed freeze date.
fn ice_state(raw: &str) -> Result<[f32; 4], String> {
    let bad = "STW_LAKES_ICE expects progress (0..1), ice metres, snow metres".to_string();
    let mut fields = raw.split(',').map(|v| v.trim().parse::<f32>().ok().filter(|x| x.is_finite()));
    let (Some(Some(stage)), Some(Some(ice)), Some(Some(snow)), None) =
        (fields.next(), fields.next(), fields.next(), fields.next())
    else {
        return Err(bad);
    };
    if !(0.0..=1.0).contains(&stage) || ice < 0.0 || snow < 0.0 {
        return Err(bad);
    }
    Ok([stage, ice, snow, 0.0])
}

fn body_rows(bodies: &[LakeBody], month: u32, utc_hour: f64, fetch: &[[f32; crate::FETCH_DIRS]]) -> Result<Vec<LakeGpu>, String> {
    let ice = std::env::var("STW_LAKES_ICE").ok().map(|v| ice_state(&v)).transpose()?.unwrap_or_default();
    let mut rows = vec![LakeGpu::zeroed(); MAX_BODIES];
    for b in bodies {
        let (rrs, k) = crate::band_optics(&b.iop_set)?;
        let alb = bottom_albedo(&b.iop_set);
        let anom = b.monthly_anomaly_m[(month.clamp(1, 12) - 1) as usize] as f32;
        let row = rows.get_mut(b.id as usize).ok_or(format!("body id {} >= {MAX_BODIES}", b.id))?;
        *row = LakeGpu {
            level: [b.level_m as f32, anom, b.grid.is_some() as u32 as f32, b.kind.code() as f32],
            rrs: [rrs[0], rrs[1], rrs[2], b.n_water],
            k: [k[0], k[1], k[2], b.max_depth_m],
            bed: [b.bed_slope, alb[0], alb[1], alb[2]],
            wind: body_wind(wind_vector(b, utc_hour), &fetch[b.id as usize]),
            ice: if matches!(b.kind, crate::WaterKind::FreshLake | crate::WaterKind::Pond) { ice } else { [0.0; 4] },
        };
    }
    Ok(rows)
}

impl Lakes {
    /// Uploads the region (body ids with dominant-body mips, coverage and shore distance
    /// with area-mean mips, the level grid, the body table) and adds the pass.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, region: Region) -> Result<Self, String> {
        let lakes = Self::prepare(gpu, graph, region)?;
        lakes.register_surface(graph, None);
        Ok(lakes)
    }

    /// Set up waves and the pre-water scene. An app sharing the dry
    /// scene with channels registers them before register_surface.
    pub fn prepare(gpu: &GpuContext, graph: &mut FrameGraph, region: Region) -> Result<Self, String> {
        let dev = &gpu.device;
        let vis = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let tex = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: vis,
            ty: wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        use wgpu::TextureSampleType as T;
        let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(PASS_NAME),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: vis,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                tex(1, T::Float { filterable: false }), // vis.depth (depth-only view read as float, as celestial does)
                tex(2, T::Float { filterable: false }),
                tex(3, T::Uint),
                tex(4, T::Float { filterable: true }),
                tex(13, T::Float { filterable: true }),
                tex(14, T::Float { filterable: true }),
                tex(15, T::Float { filterable: true }),
                wgpu::BindGroupLayoutEntry {
                    binding: 16,
                    visibility: vis,
                    ty: wgpu::BindingType::Texture { sample_type: T::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 5, visibility: vis, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                tex(6, T::Float { filterable: false }),
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: vis,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: vis,
                    ty: wgpu::BindingType::Texture { sample_type: T::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 9, visibility: vis, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                tex(10, T::Float { filterable: true }),
                tex(17, T::Float { filterable: true }),
                tex(21, T::Float { filterable: true }),
                wgpu::BindGroupLayoutEntry {
                    binding: 12,
                    visibility: vis,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 11,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
            ],
        });
        let atmo_layout = stw_atmosphere::sky_pass::consumer_layout(dev);
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(PASS_NAME), bind_group_layouts: &[Some(&layout), Some(&atmo_layout)], ..Default::default() });
        let module = gpu.shader_module(PASS_NAME, SPIRV);
        let pipeline = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(PASS_NAME),
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_lakes"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    // Water over the resolved surface by its fraction; alpha (rod channel,
                    // ADR 0013) kept.
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
                        alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniforms = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water_lakes.frame"),
            size: std::mem::size_of::<LakeFrame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bodies = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water.body_table (lakes)"),
            size: (MAX_BODIES * std::mem::size_of::<LakeGpu>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let fetch_med = fetch_medians(&region);
        let initial = body_rows(&region.bodies, region.month, 18.0, &fetch_med)?;
        for b in &region.bodies {
            let w = initial[b.id as usize].wind;
            eprintln!("stw: lake {} wind at 18 UTC {:.1} m/s ({}), slope variance factor {:.3}", b.name, w[0].hypot(w[1]), crate::wind::lake_key(b), w[3]);
        }
        gpu.queue.write_buffer(&bodies, 0, bytemuck::cast_slice(&initial));
        let (w, h) = (region.cols, region.rows);
        let body_tex = upload(gpu, "water_lakes.body", wgpu::TextureFormat::R8Uint, 1, &body_mips(w, h, &region.body));
        let rg: Vec<u8> = region
            .coverage
            .iter()
            .zip(&region.shore)
            .flat_map(|(&c, &s)| {
                let d = (-(s as f32) * region.shore_unit_m as f32).max(0.0);
                [c, (d / shore_unit(&region)).round().min(255.0) as u8]
            })
            .collect();
        let cov_levels = mean_mips(w, h, 2, &rg);
        let cov_mips = cov_levels.len() as u32;
        let cov_tex = upload(gpu, "water_lakes.coverage", wgpu::TextureFormat::Rg8Unorm, 2, &cov_levels);
        let grid = region.bodies.iter().find_map(|b| b.grid.clone());
        let (gw, gh, gdata) = match &grid {
            Some(g) => (g.cols, g.rows, g.h.iter().map(|&x| x as f32).collect::<Vec<f32>>()),
            None => (1, 1, vec![0.0]),
        };
        let grid_tex = upload(gpu, "water_lakes.level_grid", wgpu::TextureFormat::R32Float, 4, &[(gw, gh, bytemuck::cast_slice(&gdata).to_vec())]);
        let sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("water_lakes.linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let repeat = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("water_lakes.repeat"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let waves = Rc::new(WaveGpu::new(gpu));
        graph.add_pass(Box::new(WavesPass { gpu: waves.clone() }));
        let body_pts = body_points(&region);
        // Per-pixel fetch map: body id per half-resolution texel, the map for the hour-18
        // winds now (load time), rebuilt on a worker thread when the body table's wind changes.
        let (fc, fr) = (region.fetch_cols, region.fetch_rows);
        let body_half: Arc<Vec<u8>> = Arc::new((0..fc * fr).map(|i| fetch_body(&region, i)).collect());
        let fetch_levels = fetch_ratio_map(&region.fetch, &body_half, fc, fr, &fetch_winds(&region.bodies, 18.0));
        let fetch_tex = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("water_lakes.fetch_ratio"),
            size: wgpu::Extent3d { width: fc as u32, height: fr as u32, depth_or_array_layers: 1 },
            mip_level_count: fetch_levels.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        write_levels(gpu, &fetch_tex, &fetch_levels);
        let fetch_view = fetch_tex.create_view(&Default::default());
        let terms_cfg = TermsDump::from_env();
        let terms = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water_lakes.terms"),
            size: terms_cfg.as_ref().map_or(32, |t| (t.w * t.h * 32) as u64),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let vis_rule = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("water_lakes.vis_rule"), size: std::mem::size_of_val(&VIS_RULE) as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        gpu.queue.write_buffer(&vis_rule, 0, bytemuck::cast_slice(&VIS_RULE));
        // Reflections of the scene (ADR 0099): on unless STW_LAKES_SCENE=0.
        let scene = std::env::var("STW_LAKES_SCENE").map_or(true, |v| v != "0");
        let mirror = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("water_lakes.mirror"),
            size: wgpu::Extent3d { width: mirror::COLS as u32, height: mirror::ROWS as u32, depth_or_array_layers: 2 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let shore = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("water_lakes.shore"),
            size: wgpu::Extent3d { width: mirror::SHORE_N as u32, height: mirror::SHORE_N as u32, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let shore_view = shore.create_view(&Default::default());
        let skyline = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("water_lakes.skyline"),
            size: wgpu::Extent3d { width: mirror::COLS as u32, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let skyline_view = skyline.create_view(&Default::default());
        // STW_LAKES_LEAN=0 draws the older, longer lookups of the same reflection (A/B).
        let lean = std::env::var("STW_LAKES_LEAN").as_deref() != Ok("0");
        let mirror_view = mirror.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let ridge = scene.then(|| {
            let hdr = graph.resources().texture(COLOR_HDR);
            dev.create_texture(&wgpu::TextureDescriptor {
                label: Some("water_lakes.ridge"), size: hdr.size(), format: hdr.format(),
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2, view_formats: &[], texture_binding_view_dimension: None,
            })
        });
        let shared = Rc::new(Shared { ridge, capture: Default::default(), last: Default::default(), scene, pipeline, layout, atmo_layout, uniforms, bodies, body_tex, cov_tex, grid_tex, sampler, waves, repeat, fetch_tex, fetch_view, terms, vis_rule, mirror, mirror_view, skyline, skyline_view, lean, in_view: std::cell::Cell::new(true), lent: Default::default(), shore, shore_view });
        if scene {
            let hdr = graph.resources().texture(COLOR_HDR);
            let desc = stw_render_core::TransientDesc::Texture {
                size: hdr.size(), format: hdr.format(),
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            };
            graph.declare_transient(SCENE, desc);
            graph.add_pass(Box::new(LakeScene(shared.clone())));
        }
        let bounds = region.bodies.iter().filter_map(|b| body_bounds(&region, b)).collect();
        Ok(Lakes { shared, bounds, region: Arc::new(region), cov_mips, fetch_med, rows_key: std::cell::Cell::new((0, -1)), body_pts, field: std::cell::RefCell::new(None), pending: std::cell::RefCell::new(None), frames: std::cell::Cell::new(0), body_half, fetch_pending: std::cell::RefCell::new(None), terms_dump: std::cell::RefCell::new(terms_cfg), terrain: None, mirror: Default::default(), mirror_pending: Default::default(), mirror_started: Default::default() })
    }

    /// The terrain lakes mirror where the screen does not show it (src/mirror.rs).
    pub fn set_terrain(&mut self, t: Arc<stw_terrain::Terrain>) {
        self.terrain = Some(t);
    }

    /// Pre-water HDR color with the same projection and depth as the terrain. Asking for it
    /// keeps the copy in every frame, lakes in view or not.
    pub fn dry_scene(&self) -> Option<ResourceId> {
        self.shared.lent.set(true);
        self.shared.scene.then_some(SCENE)
    }

    /// Call after the atmosphere, celestial and cloud composite passes.
    pub fn register_environment(&self, graph: &mut FrameGraph) {
        if self.shared.scene { graph.add_pass(Box::new(RidgeCapture(self.shared.clone()))); }
    }

    pub fn register_surface(&self, graph: &mut FrameGraph, cloud: Option<ResourceId>) {
        let mut reads = vec![VIS_DEPTH, LIGHT_SUN_VIS];
        if self.shared.scene {
            reads.push(SCENE);
        }
        reads.extend(cloud);
        reads.extend_from_slice(stw_atmosphere::sky_pass::CONSUMER_READS);
        graph.add_pass(Box::new(LakesPass { cloud, shared: self.shared.clone(), reads: Box::leak(reads.into_boxed_slice()), bind: None }));
    }

    /// Per-frame uniforms (and the body table when the month changes the anomaly).
    pub fn set_frame(&self, gpu: &GpuContext, f: &LakeFrameInput<'_>) {
        let r = &self.region;
        let mut u = LakeFrame::zeroed();
        u.view_proj = f.view_proj.as_mat4().to_cols_array_2d();
        u.inv_view_proj = f.view_proj.inverse().as_mat4().to_cols_array_2d();
        let c = f.camera_ecef;
        self.shared.in_view.set(self.bounds.iter().any(|&b| sphere_in_view(&f.view_proj, c, b)));
        u.rain = f.rain;
        u.rain_origin = f.rain_origin;
        u.wind_field = f.wind_field;
        u.sky_ratio = [f.sky_ratio[0], f.sky_ratio[1], f.sky_ratio[2], f.water_sky.is_some() as u32 as f32];
        if let Some(grid) = f.water_sky { u.water_sky = grid; }
        // Keep four mapped channels and one transient event. Fade against
        // the fifth distance so changing rank cannot pop a source in.
        let mut near = [(100.0_f64, None); 5];
        for &s in f.entrances {
            let d = s.position.distance(c) / f64::from(s.width.max(2.0));
            let i = near.partition_point(|v| v.0 <= d);
            if i < 5 {
                near[i..].rotate_right(1);
                near[i] = (d, Some(s));
            }
        }
        let mapped = near[..4].iter().filter_map(|&(d, s)| {
            let mut s = s?;
            s.discharge *= ((near[4].0 - d) / 15.0).clamp(0., 1.) as f32;
            Some(s)
        });
        for (i, source) in f.inflow.into_iter().chain(mapped).enumerate() {
            u.inlet[i] = (source.position - c).as_vec3().extend(source.body as f32).to_array();
            let axis = if source.width == 0. { [source.fines_g_l, 0.] } else { source.dir };
            u.inlet_flow[i] = [source.discharge, axis[0], axis[1], source.width];
        }
        let (lat, lon, hc) = stw_planet_shape::ecef_to_geodetic(c);
        let up = stw_planet_shape::normal_from_geodetic(lat, lon);
        // A downward tilt can remove the entire reflected ridge from the live view.
        // Keep the higher view for distant directions only, in its own exposure.
        if self.shared.scene {
            let forward = (f.view_proj.inverse() * glam::DVec4::new(0., 0., 1., 1.)).truncate().normalize();
            let now = Ridge { camera: c, forward, sun: f.sun_dir, proj: f.view_proj, exposure: f.pre_exposure, time: f.time_s };
            let prior = self.shared.last.get();
            let old = prior.unwrap_or(now);
            let age = (old.time - now.time).abs();
            let travel = old.camera.distance(c);
            let quality = (1.0 - age / 30.0).min(1.0 - travel / 40.0).min(1.0 - old.sun.distance(now.sun) / 0.02);
            if prior.is_none() || quality <= 0.0 || old.forward.dot(forward) < 0.5 || forward.dot(up) >= old.forward.dot(up) - 0.001 {
                self.shared.capture.set(Some(now));
            }
            u.ridge_proj = old.proj.as_mat4().to_cols_array_2d();
            let confidence = if prior.is_some() { (quality * 2.0).clamp(0.0, 1.0) } else { 0.0 };
            u.ridge = [old.exposure as f32, confidence as f32, self.shared.lean as u32 as f32, 0.];
        }
        // Radius of curvature: prime vertical N at the camera's latitude (WGS84).
        let e2 = 0.006_694_379_990_14;
        let rn = 6_378_137.0 / (1.0 - e2 * lat.sin().powi(2)).sqrt();
        u.cam = [c.x as f32, c.y as f32, c.z as f32, hc as f32];
        u.up_c = [up.x as f32, up.y as f32, up.z as f32, (rn + hc) as f32];
        let (alat, alon) = (ANCHOR_LATLON.0.to_radians(), ANCHOR_LATLON.1.to_radians());
        let anchor = stw_planet_shape::geodetic_to_ecef(alat, alon, 0.0);
        let ae = DVec3::new(-alon.sin(), alon.cos(), 0.0);
        let au = stw_planet_shape::normal_from_geodetic(alat, alon);
        let an = au.cross(ae);
        let d = c - anchor;
        u.anchor_rel = [d.x as f32, d.y as f32, d.z as f32, f.time_s.rem_euclid(2048.0) as f32];
        u.anchor_e = [ae.x as f32, ae.y as f32, ae.z as f32, f.pre_exposure as f32];
        u.anchor_n = [an.x as f32, an.y as f32, an.z as f32, f.px_angle as f32];
        let texel_m = (r.step_deg * 111_195.0) as f32;
        u.region = [r.north as f32, r.west as f32, (1.0 / r.step_deg) as f32, texel_m];
        u.region_size = [r.cols as f32, r.rows as f32, self.cov_mips as f32, shore_unit(r)];
        // Subtract the map origin in f64. At 2 m spacing absolute ECEF
        // and degree rounding otherwise move the shore by a whole cell.
        if r.shore_unit_m < crate::SHORE_UNIT_M {
            let rm = rn * (1.0 - e2) / (1.0 - e2 * lat.sin().powi(2));
            let scale = r.step_deg.to_radians().recip();
            u.local_grid = [
                ((lon.to_degrees() - r.west) / r.step_deg) as f32,
                ((r.north - lat.to_degrees()) / r.step_deg) as f32,
                (scale / ((rn + hc) * lat.cos())) as f32,
                (scale / (rm + hc)) as f32,
            ];
        }
        if let Some(g) = r.bodies.iter().find_map(|b| b.grid.as_ref()) {
            u.grid = [g.north as f32, g.west as f32, (1.0 / g.step_deg) as f32, g.cols as f32];
            u.grid_size = [g.rows as f32, 0.0, 0.0, 0.0];
        }
        u.wind = [0.0, 0.0, 0.0, GUST_AMPLITUDE]; // per-body wind lives in the body table
        // Debug views: STW_LAKES_DEBUG=1 water fraction in magenta; =2 the water painted as a
        // Lambertian surface of reflectance pi x STW_LAKES_REF="R,G,B[,scale]" (Rrs, 1/sr)
        // under the same irradiance, for scoring the render against satellite colour
        // (tools/colour_render.py); =3, 4, 5 the glint, sky reflection or upwelling term
        // alone (lod-pair diagnosis).
        let debug: f32 = std::env::var("STW_LAKES_DEBUG").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let refv: Vec<f32> = std::env::var("STW_LAKES_REF").ok().map_or(vec![], |v| v.split(',').filter_map(|x| x.parse().ok()).collect());
        let scale = refv.get(3).copied().unwrap_or(1.0);
        u.fine = [FINE_FOOTPRINT_M[0], FINE_FOOTPRINT_M[1], debug, self.shared.scene as u32 as f32];
        if refv.len() >= 3 {
            u.grid_size[1..4].copy_from_slice(&[refv[0] * scale, refv[1] * scale, refv[2] * scale]);
        }
        let s = f.sun_dir;
        u.sun = [s.x as f32, s.y as f32, s.z as f32, f.sun_vis as u32 as f32];
        self.set_waves(gpu, f, lat, lon, &mut u);
        self.set_mirror(gpu, f, &mut u);
        if let Some(t) = self.terms_dump.borrow_mut().as_mut() {
            u.wave_var1[2] = t.w as f32;
            u.wave_var1[3] = t.step(gpu, &self.shared.terms) as f32;
        }
        gpu.queue.write_buffer(&self.shared.uniforms, 0, bytemuck::bytes_of(&u));
        // Body table: level anomaly for the world month (the coverage raster stays the
        // build's) and wind for the world hour, rewritten every 6 minutes of world time.
        let key = (f.month, (f.utc_hour.rem_euclid(24.0) * 10.0).floor() as i64);
        if key != self.rows_key.get() {
            if let Ok(rows) = body_rows(&r.bodies, f.month, f.utc_hour, &self.fetch_med) {
                gpu.queue.write_buffer(&self.shared.bodies, 0, bytemuck::cast_slice(&rows));
            }
            self.rows_key.set(key);
            // The per-pixel fetch map for the new winds, off the render thread (about 1.8 M
            // texels); the previous map stays until it arrives.
            let winds = fetch_winds(&r.bodies, f.utc_hour);
            let (fetch, body_half, fc, fr) = (r.fetch.clone(), self.body_half.clone(), r.fetch_cols, r.fetch_rows);
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(fetch_ratio_map(&fetch, &body_half, fc, fr, &winds));
            });
            *self.fetch_pending.borrow_mut() = Some((key, rx));
        }
        let mut fp = self.fetch_pending.borrow_mut();
        if let Some((_, rx)) = fp.as_ref()
            && let Ok(levels) = rx.try_recv()
        {
            write_levels(gpu, &self.shared.fetch_tex, &levels);
            *fp = None;
        }
    }
}

impl Lakes {
    /// Water point whose surroundings the mirror holds: of the points 6 m to 6 km ahead of
    /// the camera, snapped to planet-fixed grids (at most a quarter of the distance), the first in a
    /// body with the bed under its level. A function of the pose alone.
    fn mirror_anchor(&self, t: &stw_terrain::Terrain, f: &LakeFrameInput) -> Option<Anchor> {
        let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(f.camera_ecef);
        let up = stw_planet_shape::normal_from_geodetic(lat, lon);
        let east = DVec3::new(-lon.sin(), lon.cos(), 0.0);
        let north = up.cross(east);
        let fwd = (f.view_proj.inverse() * glam::DVec4::new(0., 0., 1., 1.)).truncate();
        let h = glam::DVec2::new(fwd.dot(east), fwd.dot(north)).normalize_or(glam::DVec2::Y);
        let k = 6_371_000.0;
        (0..32).find_map(|i| {
            let d = 6.0 * 1.25f64.powi(i);
            let cell = (d * 0.25).log2().floor().exp2() / k;
            let (la, lo) = (((lat + h.y * d / k) / cell).round() * cell, ((lon + h.x * d / (k * lat.cos())) / cell).round() * cell);
            let r = &self.region;
            let (y, x) = ((r.north - la.to_degrees()) / r.step_deg, (lo.to_degrees() - r.west) / r.step_deg);
            if !(y >= 0.0 && x >= 0.0 && y < r.rows as f64 && x < r.cols as f64) {
                return None;
            }
            let id = r.body[y as usize * r.cols + x as usize];
            let body = r.bodies.iter().find(|b| b.id == id)?;
            let a = Anchor { lat: la, lon: lo, level: body.level_m + body.monthly_anomaly_m[(f.month.clamp(1, 12) - 1) as usize] };
            let level = a.level;
            (t.height_at(a.lat.to_degrees(), a.lon.to_degrees(), 19).0 < level - 0.02).then_some(a)
        })
    }

    /// Rebuild the off-screen mirror on a worker when its water point or the sun moves; keep
    /// drawing the old one (parallax-corrected) until the new one arrives.
    fn set_mirror(&self, gpu: &GpuContext, f: &LakeFrameInput, u: &mut LakeFrame) {
        let Some(t) = self.terrain.as_ref().filter(|_| self.shared.scene) else { return };
        let first = !self.mirror_started.replace(true);
        let mut pending = self.mirror_pending.borrow_mut();
        if let Some((key, rx)) = pending.as_ref()
            && let Ok((texels, shore)) = rx.try_recv()
        {
            let bpr = mirror::COLS as u32 * 8;
            gpu.queue.write_texture(
                self.shared.mirror.as_image_copy(),
                bytemuck::cast_slice(&texels),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(mirror::ROWS as u32) },
                self.shared.mirror.size(),
            );
            gpu.queue.write_texture(
                self.shared.skyline.as_image_copy(),
                bytemuck::cast_slice(&mirror::skyline(&texels)),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: Some(1) },
                self.shared.skyline.size(),
            );
            let half: Vec<u16> = shore.iter().map(|&x| mirror::half(x)).collect();
            gpu.queue.write_texture(
                self.shared.shore.as_image_copy(),
                bytemuck::cast_slice(&half),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(mirror::SHORE_N as u32 * 2), rows_per_image: Some(mirror::SHORE_N as u32) },
                self.shared.shore.size(),
            );
            self.mirror.set(Some(*key));
            *pending = None;
        }
        if pending.is_none()
            && let Some(a) = self.mirror_anchor(t, f)
            && self.mirror.get().is_none_or(|(b, s)| a != b || s.distance(f.sun_dir) > 0.02)
        {
            let (t, sun) = (t.clone(), f.sun_dir);
            let (tx, rx) = std::sync::mpsc::channel();
            let build = move || {
                let up = stw_planet_shape::normal_from_geodetic(a.lat, a.lon);
                let east = DVec3::new(-a.lon.sin(), a.lon.cos(), 0.0);
                let _ = tx.send((mirror::build(&t, &a, [sun.dot(east), sun.dot(up.cross(east)), sun.dot(up)]), mirror::shore(&t, &a)));
            };
            // At start-up in place, so a still never depends on how busy the machine is.
            if first { build() } else { std::thread::spawn(build); }
            *pending = Some(((a, sun), rx));
        }
        if let Some((a, _)) = self.mirror.get() {
            let up = stw_planet_shape::normal_from_geodetic(a.lat, a.lon);
            let e = DVec3::new(-a.lon.sin(), a.lon.cos(), 0.0);
            let d = f.camera_ecef - stw_planet_shape::geodetic_to_ecef(a.lat, a.lon, a.level);
            u.mirror_rel = d.as_vec3().extend(1.0).to_array();
            u.mirror_e = e.as_vec3().extend((1.0 / (mirror::SHORE_N as f64 * mirror::SHORE_CELL_M)) as f32).to_array();
            u.mirror_n = up.cross(e).as_vec3().extend(f.snow).to_array();
        }
    }

    /// Explicit waves: picks the nearest body within `WAVES_RANGE_M` (none when
    /// `STW_LAKES_WAVES=0` or the wind is under 1 m/s), rebuilds its field when the body or
    /// the body table's wind changes, and writes the wave uniforms. The wave time is the
    /// world time in integer microseconds reduced mod 2,048 s (`WaveTime`).
    fn set_waves(&self, gpu: &GpuContext, f: &LakeFrameInput, lat: f64, lon: f64, u: &mut LakeFrame) {
        let wg = &self.shared.waves;
        let on = std::env::var("STW_LAKES_WAVES").map_or(true, |v| v != "0");
        let (_, _, hc) = stw_planet_shape::ecef_to_geodetic(f.camera_ecef);
        let mut best = (f64::INFINITY, 0usize);
        for (i, (_, pts)) in self.body_pts.iter().enumerate() {
            for &(plat, plon) in pts {
                let dn = (plat - lat) * 6_371_000.0;
                let de = (plon - lon) * 6_371_000.0 * lat.cos();
                let d2 = dn * dn + de * de;
                if d2 < best.0 {
                    best = (d2, i);
                }
            }
        }
        let body = &self.region.bodies[best.1];
        let level = body.level_m;
        let dist = (best.0 + (hc - level).powi(2)).sqrt();
        // Test hook: STW_LAKES_WAVES_REBUILD=N forces a rebuild every N frames (measures the
        // frame time through rebuilds).
        let frame = self.frames.get();
        self.frames.set(frame + 1);
        let epoch = std::env::var("STW_LAKES_WAVES_REBUILD").ok().and_then(|v| v.parse::<u64>().ok()).filter(|&n| n > 0).map_or(0, |n| frame / n);
        let key = (body.id as u32, f.month, (f.utc_hour.rem_euclid(24.0) * 10.0).floor() as i64 + 1000 * epoch as i64);
        let vector = wind_vector(body, f.utc_hour);
        let [e, n] = vector.map(|v| v as f32 as f64);
        let sp = e.hypot(n);
        if !on || dist > WAVES_RANGE_M || sp < 0.5 {
            wg.active.set(0);
            return;
        }
        // Rebuild off the render thread: start a worker when the wanted field differs from
        // both the current and the pending one; swap it in when it arrives.
        let mut cache = self.field.borrow_mut();
        let mut pending = self.pending.borrow_mut();
        let have = cache.as_ref().map(|c| c.0);
        if have != Some(key) && pending.as_ref().map(|p| p.0) != Some(key) {
            let fetch = self.fetch_med[body.id as usize];
            let (name, bid, depth) = (body.name.clone(), body.id as u32, body.max_depth_m as f64);
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let t0 = std::time::Instant::now();
                let wind = body_wind(vector, &fetch);
                let d = (e.atan2(n).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * crate::FETCH_DIRS as f64).round() as usize % crate::FETCH_DIRS;
                let mut sp_fit = Spectrum::fit(WaveInput { u10: sp, wind_dir: n.atan2(e), fetch_m: fetch[d].max(10.0) as f64, depth_m: depth, body: bid });
                let tot = stw_ocean::brdf::slope_variance_total([wind[0], wind[1]], wind[2]);
                sp_fit.set_budget([tot[0] as f64 * wind[3] as f64, tot[1] as f64 * wind[3] as f64]);
                let field = WaveField::new(sp_fit);
                let var = [field.sampled_slope_var(0), field.sampled_slope_var(1), field.sampled_slope_var(2), field.lowpass_slope_var(0, 20), field.lowpass_slope_var(0, 8)];
                let modes = field.gpu_modes();
                let ms = t0.elapsed().as_secs_f64() * 1e3;
                eprintln!(
                    "stw: waves for {name} at {sp:.1} m/s, fetch {:.0} m, tiles {:.1} / {:.2} / {:.3} m, resolved slope variance {:.4} of {:.4}, built in {ms:.0} ms (worker thread)",
                    fetch[d],
                    field.cascades[0].l,
                    field.cascades[1].l,
                    field.cascades[2].l,
                    var[..3].iter().map(|v| v[0] + v[1]).sum::<f64>(),
                    (tot[0] + tot[1]) as f64 * wind[3] as f64
                );
                let _ = tx.send(((key, field, var), modes, ms));
            });
            *pending = Some((key, rx));
        }
        if let Some((_, rx)) = pending.as_ref()
            && let Ok((af, modes, _)) = rx.try_recv()
        {
            wg.upload_modes(gpu, &modes);
            *cache = Some(af);
            *pending = None;
        }
        // Draw the current field only while it belongs to this body (an older hour of the
        // same body is fine until its replacement arrives).
        if cache.as_ref().is_none_or(|c| c.0.0 != body.id as u32) {
            wg.active.set(0);
            return;
        }
        let (_, field, var) = cache.as_ref().unwrap();
        let ticks = (f.time_s * 1e6).round() as i64;
        wg.set_frame(gpu, field, WaveTime::from_ticks(ticks));
        wg.active.set(body.id as u32);
        let ((alat, alon), _) = self.body_pts[best.1];
        let anchor = stw_planet_shape::geodetic_to_ecef(alat, alon, level);
        let ae = DVec3::new(-alon.sin(), alon.cos(), 0.0);
        let an = stw_planet_shape::normal_from_geodetic(alat, alon).cross(ae);
        let r = f.camera_ecef - anchor;
        u.waves = [body.id as f32, 0.0, 0.0, 0.0];
        u.wave_rel = [r.x as f32, r.y as f32, r.z as f32, 0.0];
        u.wave_e = [ae.x as f32, ae.y as f32, ae.z as f32, 0.0];
        u.wave_n = [an.x as f32, an.y as f32, an.z as f32, 0.0];
        let l = |c: usize| field.cascades[c].l as f32;
        u.wave_tile = [l(0), l(1), l(2), 0.0];
        u.wave_var0 = [var[0][0] as f32, var[0][1] as f32, var[1][0] as f32, var[1][1] as f32];
        u.long_var = [var[3][0] as f32, var[3][1] as f32, var[4][0] as f32, var[4][1] as f32];
        u.wave_var1 = [var[2][0] as f32, var[2][1] as f32, 0.0, 0.0];
    }
}

/// Sphere (ECEF centre, radius m) round every texel of a body at its level. The ends of each
/// row are enough: the farthest texel is one of them.
fn body_bounds(r: &Region, b: &LakeBody) -> Option<(DVec3, f64)> {
    let at = |x: usize, y: usize| stw_planet_shape::geodetic_to_ecef((r.north - (y as f64 + 0.5) * r.step_deg).to_radians(), (r.west + (x as f64 + 0.5) * r.step_deg).to_radians(), b.level_m);
    let ends: Vec<DVec3> = r
        .body
        .chunks_exact(r.cols)
        .enumerate()
        .filter_map(|(y, row)| Some([at(row.iter().position(|&i| i == b.id)?, y), at(row.iter().rposition(|&i| i == b.id)?, y)]))
        .flatten()
        .collect();
    let c = ends.iter().sum::<DVec3>() / ends.len() as f64;
    (!ends.is_empty()).then(|| (c, ends.iter().map(|p| p.distance(c)).fold(0.0, f64::max)))
}

/// Can a pixel show the body in this sphere? Padded by 300 m for the bed's depth, the level's
/// seasons and the texels' own size, and by 1% of the distance for the coarse far mips.
fn sphere_in_view(view_proj: &DMat4, camera: DVec3, (centre, radius): (DVec3, f64)) -> bool {
    let d = centre - camera;
    let reach = radius + 300.0 + 0.01 * d.length();
    let r = |i| view_proj.row(i);
    [r(3) + r(0), r(3) - r(0), r(3) + r(1), r(3) - r(1)].iter().all(|p| p.dot(d.extend(1.0)) >= -reach * p.truncate().length())
}

/// Per body (in `region.bodies` order): the wave anchor (centroid of its texels) and up to
/// 4,096 texel centres, all (lat, lon) in radians.
fn body_points(r: &Region) -> Vec<BodyPoints> {
    r.bodies
        .iter()
        .map(|b| {
            let texels: Vec<(usize, usize)> = (0..r.rows).flat_map(|y| (0..r.cols).map(move |x| (x, y))).filter(|&(x, y)| r.body[y * r.cols + x] == b.id).collect();
            let ll = |&(x, y): &(usize, usize)| ((r.north - (y as f64 + 0.5) * r.step_deg).to_radians(), (r.west + (x as f64 + 0.5) * r.step_deg).to_radians());
            let n = texels.len().max(1) as f64;
            let c = texels.iter().map(ll).fold((0.0, 0.0), |a, p| (a.0 + p.0 / n, a.1 + p.1 / n));
            let stride = texels.len().div_ceil(4096).max(1);
            (c, texels.iter().step_by(stride).map(ll).collect())
        })
        .collect()
}

impl Pass for LakesPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS_NAME, kind: PassKind::Raster(RasterTargets { color: &[ColorTarget { id: COLOR_HDR, clear: None }], depth: None }), reads: self.reads, writes: &[], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if !sh.in_view.get() {
            return;
        }
        let res = ctx.resources;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let tv = wgpu::BindingResource::TextureView;
            let depth = res.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let ridge = sh.ridge.as_ref().map(|t| t.create_view(&Default::default()));
            let own = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_NAME),
                layout: &sh.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: sh.uniforms.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: tv(&depth) },
                    wgpu::BindGroupEntry { binding: 2, resource: tv(res.view(LIGHT_SUN_VIS)) },
                    wgpu::BindGroupEntry { binding: 3, resource: tv(&sh.body_tex) },
                    wgpu::BindGroupEntry { binding: 4, resource: tv(&sh.cov_tex) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&sh.sampler) },
                    wgpu::BindGroupEntry { binding: 6, resource: tv(&sh.grid_tex) },
                    wgpu::BindGroupEntry { binding: 7, resource: sh.bodies.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 8, resource: tv(&sh.waves.slopes) },
                    wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::Sampler(&sh.repeat) },
                    wgpu::BindGroupEntry { binding: 10, resource: tv(&sh.fetch_view) },
                    wgpu::BindGroupEntry { binding: 11, resource: sh.terms.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 15, resource: tv(self.cloud.map_or(&sh.cov_tex, |id| res.view(id))) },
                    wgpu::BindGroupEntry { binding: 14, resource: tv(ridge.as_ref().unwrap_or(&sh.cov_tex)) },
                    wgpu::BindGroupEntry { binding: 13, resource: tv(if sh.scene { res.view(SCENE) } else { &sh.cov_tex }) },
                    wgpu::BindGroupEntry { binding: 16, resource: tv(&sh.mirror_view) },
                    wgpu::BindGroupEntry { binding: 17, resource: tv(&sh.shore_view) },
                    wgpu::BindGroupEntry { binding: 21, resource: tv(&sh.skyline_view) },
                    wgpu::BindGroupEntry { binding: 12, resource: sh.vis_rule.as_entire_binding() },
                ],
            });
            let atmo = stw_atmosphere::sky_pass::consumer_bind_group(ctx.gpu, res, &sh.atmo_layout);
            self.bind = Some((ctx.generation, own, atmo));
        }
        let (_, own, atmo) = self.bind.as_ref().unwrap();
        let mut r = ctx.raster();
        r.set_pipeline(&sh.pipeline);
        r.set_bind_group(0, own, &[]);
        r.set_bind_group(1, atmo, &[]);
        r.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `land_share` in lakes.slang against the integral it stands for (exact Fresnel, visible
    /// facet area, normal slopes). A low island far out over rough water must nearly vanish.
    #[test]
    fn land_share_matches_the_facet_integral() {
        let cdf = |x: f64| 1.0 / (1.0 + (-1.5976 * x - 0.07056 * x * x * x).exp());
        let pdf = |x: f64| 0.398_942_28 * (-0.5 * x * x).exp();
        let closed = |al: f64, e0: f64, s: f64, es: f64| {
            let m = e0.max(-0.5 * s) - 3.0 * s * s;
            let (a0, a1) = (-m / s, (es - m) / s);
            (s * (pdf(a0) - pdf(a1)) + (m + al) * (cdf(a1) - cdf(a0))) / (s * pdf(a0) + (m + al) * (1.0 - cdf(a0)))
        };
        let fresnel = |g: f64| {
            let (n, c) = (1.34f64, g.min(1.5).sin());
            let t = (1.0 - (1.0 - c * c) / (n * n)).sqrt();
            0.5 * (((c - n * t) / (c + n * t)).powi(2) + ((n * c - t) / (n * c + t)).powi(2))
        };
        for al in [0.01, 0.04, 0.1] {
            for es in [0.012, 0.05, 0.15] {
                for sg in [0.03, 0.08, 0.15] {
                    let (mut land, mut all) = (0.0, 0.0);
                    for i in -6000..=6000 {
                        let z = f64::from(i) * 1e-3 * sg;
                        let (g, e) = (al + z, al + 2.0 * z);
                        if g > 0.0 && e > 0.0 {
                            let w = g.min(1.5).sin() * fresnel(g) * (-0.5 * (z / sg).powi(2)).exp();
                            all += w;
                            land += if e < es { w } else { 0.0 };
                        }
                    }
                    let c = closed(al, al, 2.0 * sg, es);
                    assert!((c - land / all).abs() < 0.01, "alpha {al} skyline {es} slope {sg}: {c} for {}", land / all);
                }
            }
        }
        assert!(closed(0.04, 0.04, 0.16, 0.012) < 0.03);
    }

    #[test]
    fn freeze_controls_are_finite_and_nonnegative() {
        assert_eq!(ice_state("0,0,0").unwrap(), [0.0; 4]);
        assert_eq!(ice_state(".53,0.11,.002").unwrap(), [0.53_f32, 0.11, 0.002, 0.0]);
        for bad in ["", "1,1", "0.1,-1,0", "1,1,-0.1", "1.1,0,0", "0,NaN,0", "1,1,0,0"] {
            assert!(ice_state(bad).is_err());
        }
    }

    #[test]
    fn one_wet_fetch_sample_survives_the_dry_shore_padding() {
        let mut body = vec![3; 12];
        body[0] = 0;
        let mut fetch = vec![0; 3 * crate::FETCH_DIRS];
        fetch[..crate::FETCH_DIRS].fill(18);
        let r = Region {
            north: 41.0, west: -112.0, step_deg: 1.0 / 1200.0, rows: 2, cols: 6, month: 6,
            body, coverage: vec![], shore_unit_m: crate::SHORE_UNIT_M, shore: vec![], fetch: Arc::new(fetch), fetch_rows: 1, fetch_cols: 3, bodies: vec![],
        };
        assert_eq!(fetch_medians(&r)[3], [72.0; crate::FETCH_DIRS]);
    }

    /// The per-pixel fetch map over the June region (skipped without `$STW_DATA`): per body
    /// the median ratio is about 1 (the body factor is the median fetch's) and the spread is
    /// printed. Run with `--nocapture` for the table.
    #[test]
    fn fetch_ratio_median_is_one() {
        let data = std::env::var_os("STW_DATA").map(std::path::PathBuf::from).unwrap_or_else(|| "/data/stw".into());
        let Ok(r) = Region::open(&data.join("derived/water-lakes/v1/m06")) else { return };
        let med = fetch_medians(&r);
        let (fc, fr) = (r.fetch_cols, r.fetch_rows);
        let body_half: Vec<u8> = (0..fc * fr).map(|i| fetch_body(&r, i)).collect();
        for hour in [12.0, 18.0, 23.0] {
            let winds = fetch_winds(&r.bodies, hour);
            let rows = body_rows(&r.bodies, r.month, hour, &med).unwrap();
            for (i, w) in winds.iter().enumerate() {
                if let Some(pair) = w {
                    let [e, n, _, _] = rows[i].wind.map(f64::from);
                    assert_eq!(*pair, (e.atan2(n), e.hypot(n)));
                }
            }
            let map = fetch_ratio_map(&r.fetch, &body_half, fc, fr, &winds);
            if let Some(dir) = std::env::var_os("STW_DUMP_FETCH") {
                std::fs::write(std::path::Path::new(&dir).join(format!("fetch_ratio_{hour}_{fc}x{fr}.u8")), &map[0].2).unwrap();
            }
            for b in &r.bodies {
                let mut v: Vec<f64> = (0..fc * fr).filter(|&i| body_half[i] == b.id && map[0].2[i] != 128).map(|i| map[0].2[i] as f64 / 127.5).collect();
                if v.len() < 100 {
                    continue;
                }
                v.sort_by(f64::total_cmp);
                let q = |p: f64| v[((v.len() - 1) as f64 * p) as usize];
                println!("{hour:>4} {:<24} n {:>7}  p5 {:.3}  p50 {:.3}  p95 {:.3}", b.name, v.len(), q(0.05), q(0.5), q(0.95));
                assert!((q(0.5) - 1.0).abs() < 0.02, "{}: median ratio {}", b.name, q(0.5));
            }
        }
    }

    /// f32 twin of the latitude in `fs_lakes`: within a metre from the salt lake to the tarns.
    /// No water texel may project into the frame of a view that leaves the lakes out. Turns the
    /// camera through 24 headings and 3 pitches at the swarm's places, and prints how many views
    /// hold no lake (skipped without `$STW_DATA`).
    #[test]
    fn a_view_without_lakes_has_no_water_texel() {
        let Ok(r) = Region::open(&crate::default_dir().join("m06")) else { return };
        let bounds: Vec<_> = r.bodies.iter().filter_map(|b| body_bounds(&r, b)).collect();
        let points = body_points(&r);
        for (name, lat, lon, h) in [("owner", 40.701_214, -111.858_794, 1330.0), ("olympus-air", 40.6560, -111.7900, 2600.0), ("blanche-golden", 40.6560, -111.7710, 3250.0), ("shore", 40.60610, -111.69310, 2688.0)] {
            let (la, lo) = (f64::to_radians(lat), f64::to_radians(lon));
            let c = stw_planet_shape::geodetic_to_ecef(la, lo, h);
            let up = stw_planet_shape::normal_from_geodetic(la, lo);
            let east = DVec3::new(-lo.sin(), lo.cos(), 0.0);
            let north = up.cross(east);
            let (mut open, mut all) = (0, 0);
            for heading in (0..360).step_by(15) {
                for pitch in [-20.0f64, 0.0, 20.0] {
                    let ((sh, ch), (sp, cp)) = (f64::from(heading).to_radians().sin_cos(), pitch.to_radians().sin_cos());
                    let fwd = (east * sh + north * ch) * cp + up * sp;
                    let vp = DMat4::perspective_infinite_reverse_rh(45f64.to_radians(), 16.0 / 9.0, 0.1) * DMat4::look_to_rh(DVec3::ZERO, fwd, up);
                    all += 1;
                    if bounds.iter().any(|&b| sphere_in_view(&vp, c, b)) {
                        continue;
                    }
                    open += 1;
                    for (b, (_, pts)) in r.bodies.iter().zip(&points) {
                        for &(pa, po) in pts {
                            let q = vp * (stw_planet_shape::geodetic_to_ecef(pa, po, b.level_m) - c).extend(1.0);
                            assert!(!(q.w > 0.0 && q.x.abs() < q.w && q.y.abs() < q.w), "{name} {heading} {pitch}: {} is on screen", b.name);
                        }
                    }
                }
            }
            println!("{name}: {open} of {all} views hold no lake");
        }
    }

    #[test]
    fn shader_latitude_holds_at_height() {
        for (lat, h) in [(41.0f64, 1262.0), (40.2, 1350.0), (40.606, 2720.0), (5.0, 4000.0), (70.0, 2000.0)] {
            let p = stw_planet_shape::geodetic_to_ecef(lat.to_radians(), -1.95, h).as_vec3();
            let (r, rxy) = (p.length(), p.truncate().length());
            let s = p.z / r;
            let h_ell = r - 6_378_137.0 * (1.0 - 0.003_352_81 * s * s);
            let got = p.z.atan2(rxy * (0.993_305_6 + 0.006_694_38 * h_ell / 6_387_000.0));
            let north_m = (f64::from(got) - lat.to_radians()) * 6.36e6;
            assert!(north_m.abs() < 1.0, "{lat} deg, {h} m: {north_m:.2} m north");
        }
    }
}
