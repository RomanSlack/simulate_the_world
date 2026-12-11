//! Spike S13: a Wasatch subalpine meadow from 10 km to one blade.
//!
//! Representations (one generator, src/common.wgsl):
//!   E0  explicit blades; all blades near, hash-pruned and widened farther (Cook et al. 2007)
//!   E1  canopy-layer material: runtime SAILH-type integral over structure tables measured from E0
//!   REF brute-force ray casting through every blade at true width, many samples per pixel
//!
//! Modes (outputs under $S13_OUT, default /data/stw/out/s13b):
//!   structure                       measure structure tables from the blades (gap, LAD, normals, recollision, hotspot)
//!   still <D> [--sun a|b] [--eye]   one engine frame at path distance D (m)
//!   ladder [--quick]                engine vs reference at 10 km .. 0.1 m, both suns, both observers
//!   bench [--quick] [--tag t]       GPU timings along the 10 km -> 0.1 m approach (run under tools/gpu-lock)
//!   pop [--quick]                   S7 pop metric and E0/E1 handoff step along the path
//!   shimmer                         frame-to-frame change vs a supersampled engine reference
//!   wind                            gust response of E0 vs E1 vs reference at the handoff distance
//! Options: --wmin px (1.0) --l0 m (0.12) --l1 m (0.25) --res WxH
use glam::DVec3;
use std::io::Write;
use std::path::PathBuf;

// ---- layout mirrors common.wgsl ---------------------------------------------------------
const NT: usize = 12;
const NF: usize = 12;
const ND: usize = 5;
const NB: usize = 5;
/// canopy layers of E1 and the structure tables (S13: 8; build with S13_NL=16 for the s13b layer experiment)
const NL: usize = match option_env!("S13_NL") {
    Some(v) if v.len() == 2 && v.as_bytes()[0] == b'1' && v.as_bytes()[1] == b'6' => 16,
    _ => 8,
};
const NNB: usize = 64;
const NSZ: usize = 6;
const T_K: usize = 0;
const T_LAD: usize = T_K + ND * NB * NT * NF;
const T_LAI: usize = T_LAD + NB * NL;
const T_NRM: usize = T_LAI + ND;
const T_REC: usize = T_NRM + NB * NL * NNB;
const T_MISC: usize = T_REC + ND * NB;
const T_VSKY: usize = T_MISC + 8;
const T_VF: usize = T_VSKY + ND * NB * (NL + 1); // sky irradiance on a face with normal z = -1 + k/4, per height: [ND][NB][NL+1][9]
const T_VL: usize = T_VF + ND * NB * (NL + 1) * 9; // sky irradiance on the leaves of a layer, both faces averaged: [ND][NB][NL]
const T_SUNC: usize = T_VL + ND * NB * NL; // sunlit-fraction correction [NSZ][NL] (measured)
const T_SIZE: usize = T_SUNC + NSZ * NL;
const _: () = assert!(NL != 8 || (T_LAD == 3600 && T_NRM == 3645 && T_VF == 6463 && T_SUNC == 8688 && T_SIZE == 8736));
const HTOP: f64 = 0.42;
const THMAX: f64 = 1.53589;
const PA1: u32 = 0x2C1B3C6D;
const PA2: u32 = 0x297A2D39;
const CAPS0: [u32; 5] = [4194304, 2097152, 1048576, 262144, 1048576];
/// bucket capacities; S13_CAPDIV shrinks them for software Vulkan smoke runs (lavapipe binds at most 128 MiB)
fn caps() -> [u32; 5] {
    let d: u32 = std::env::var("S13_CAPDIV").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    // the shadow-caster bucket is kept large (up to 180k casters at 0.5 m under an 18 deg sun); dividing it
    // too drops casters and lets light through
    let mut c = CAPS0;
    for (i, x) in c.iter_mut().enumerate() {
        *x /= if i == 4 { d.min(2) } else { d };
    }
    c
}
/// segments per blade strip by bucket (bucket 0: S13_NS0, default 1)
/// shadow-map resolution (s13b experiment: S13_SMRES, default 4096 as in S13)
fn smres() -> u32 {
    std::env::var("S13_SMRES").ok().and_then(|s| s.parse().ok()).unwrap_or(4096)
}
fn nseg() -> [u32; 5] {
    let n0: u32 = std::env::var("S13_NS0").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let n4: u32 = std::env::var("S13_NS4").ok().and_then(|s| s.parse().ok()).unwrap_or(7);
    [n0, 3, 7, 15, n4]
}
const F_E0: u32 = 1;
const F_E1: u32 = 2;
const F_SM: u32 = 4;
const F_ONLY0: u32 = 8;
const F_ONLY1: u32 = 16;
const F_NOHOT: u32 = 32;
// species: weight, width (m), length (m), tint; mirrors common.wgsl
const SPECIES: [(f64, f64, f64, [f64; 3]); 5] = [
    (0.30, 0.0060, 0.18, [1.10, 1.08, 0.95]),
    (0.25, 0.0035, 0.15, [1.00, 1.00, 1.12]),
    (0.15, 0.0015, 0.16, [1.15, 1.05, 1.35]),
    (0.15, 0.0020, 0.18, [1.05, 1.00, 0.90]),
    (0.15, 0.0040, 0.22, [0.92, 1.00, 0.92]),
];
const RHO0: [f64; 3] = [0.040, 0.095, 0.038];
const TAU0: [f64; 3] = [0.045, 0.120, 0.020];
const SOIL: [f32; 3] = [0.11, 0.09, 0.07];

fn out_dir() -> PathBuf {
    let p = std::env::var("S13_OUT").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from("/data/stw/out/s13b"));
    std::fs::create_dir_all(&p).unwrap();
    p
}
fn modinv(a: u32) -> u32 {
    let mut x = a;
    for _ in 0..5 {
        x = x.wrapping_mul(2u32.wrapping_sub(a.wrapping_mul(x)));
    }
    x
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uni {
    cam: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    fwd: [f32; 4],
    lodcam: [f32; 4],
    sun: [f32; 4],
    esun: [f32; 4],
    skyz: [f32; 4],
    skyh: [f32; 4],
    esky: [f32; 4],
    rho: [f32; 4],
    tau: [f32; 4],
    soil: [f32; 4],
    res: [f32; 4],
    lod: [f32; 4],
    ctl: [u32; 4],
    wind: [f32; 4],
    ovr: [f32; 4],
    smc: [f32; 4],
    sml: [f32; 4],
    smu: [f32; 4],
    crop: [u32; 4],
    lvl: [[i32; 4]; 7],
}

// ---- scene ---------------------------------------------------------------------------------
#[derive(Clone)]
struct Scene {
    name: &'static str,
    sun: DVec3,
    esun: [f64; 3],
    skyz: [f64; 3],
    skyh: [f64; 3],
    esky: [f64; 3],
    exposure: f64,
}
const HEADING_DEG: f64 = 20.0; // approach heading (from north, clockwise); x = east, y = north
fn dir_from(az_deg: f64, el_deg: f64) -> DVec3 {
    let (a, e) = (az_deg.to_radians(), el_deg.to_radians());
    DVec3::new(e.cos() * a.sin(), e.cos() * a.cos(), e.sin())
}
fn sky_rad(sc: &Scene, d: DVec3) -> [f64; 3] {
    let z = d.z.max(0.0).sqrt();
    [0, 1, 2].map(|c| sc.skyh[c] + (sc.skyz[c] - sc.skyh[c]) * z)
}
fn scene(which: &str) -> Scene {
    let mut s = match which {
        // late-June morning: sun 45 deg high in the east-south-east, side-front light
        "a" => Scene { name: "a", sun: dir_from(110.0, 45.0), esun: [3.0, 2.9, 2.7], skyz: [0.10, 0.17, 0.33], skyh: [0.25, 0.30, 0.38], esky: [0.0; 3], exposure: 4.0 },
        // sun 18 deg high directly behind the approach: the antisolar point (hotspot) sits at the view centre far out
        _ => Scene { name: "b", sun: dir_from(HEADING_DEG + 180.0, 18.0), esun: [2.2, 1.95, 1.6], skyz: [0.09, 0.15, 0.30], skyh: [0.24, 0.27, 0.33], esky: [0.0; 3], exposure: 5.0 },
    };
    let mut e = [0.0; 3];
    let n = 200;
    for i in 0..n {
        for j in 0..2 * n {
            let th = (i as f64 + 0.5) / n as f64 * std::f64::consts::FRAC_PI_2;
            let ph = (j as f64 + 0.5) / (2 * n) as f64 * std::f64::consts::TAU;
            let d = DVec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos());
            let l = sky_rad(&s, d);
            let dw = th.sin() * (std::f64::consts::FRAC_PI_2 / n as f64) * (std::f64::consts::TAU / (2 * n) as f64);
            for c in 0..3 {
                e[c] += l[c] * th.cos() * dw;
            }
        }
    }
    s.esky = e;
    s
}
/// scene with diagnostic switches: --nosun (sky light only), --nosky (sun only; the sky stays black)
fn scene_args(a: &Args, which: &str) -> Scene {
    let mut s = scene(which);
    if a.has("--nosun") {
        s.esun = [0.0; 3];
    }
    if a.has("--nosky") {
        s.skyz = [0.0; 3];
        s.skyh = [0.0; 3];
        s.esky = [1e-6; 3];
    }
    s
}
fn mean_optics() -> ([f64; 3], [f64; 3]) {
    let (mut r, mut t, mut wsum) = ([0.0; 3], [0.0; 3], 0.0);
    for (w, wd, ln, tint) in SPECIES {
        let a = w * wd * ln;
        wsum += a;
        for c in 0..3 {
            r[c] += a * RHO0[c] * tint[c];
            t[c] += a * TAU0[c] * tint[c];
        }
    }
    (r.map(|x| x / wsum), t.map(|x| x / wsum))
}
fn mean_width() -> f64 {
    SPECIES.iter().map(|s| s.0 * s.1).sum()
}

// ---- camera ---------------------------------------------------------------------------------
#[derive(Clone, Copy)]
struct Cam {
    pos: DVec3,
    fwd: DVec3,
    right: DVec3,
    up: DVec3,
    fov_deg: f64,
}
fn look(pos: DVec3, target: DVec3, fov_deg: f64) -> Cam {
    let fwd = (target - pos).normalize();
    let right = fwd.cross(DVec3::Z).normalize();
    let up = right.cross(fwd);
    Cam { pos, fwd, right, up, fov_deg }
}
#[derive(Clone, Copy)]
struct Hero {
    root: DVec3,
    q1: [f64; 2],
    q2: [f64; 2],
    eu: [f64; 2],
    id: u32,
}
impl Hero {
    fn point(&self, s: f64) -> DVec3 {
        let qu = s * 2.0 * self.q1[0] + s * s * (self.q2[0] - 2.0 * self.q1[0]);
        let qz = s * 2.0 * self.q1[1] + s * s * (self.q2[1] - 2.0 * self.q1[1]);
        self.root + DVec3::new(self.eu[0] * qu, self.eu[1] * qu, qz)
    }
    fn normal(&self, s: f64) -> DVec3 {
        let du = 2.0 * self.q1[0] + 2.0 * s * (self.q2[0] - 2.0 * self.q1[0]);
        let dz = 2.0 * self.q1[1] + 2.0 * s * (self.q2[1] - 2.0 * self.q1[1]);
        let t = DVec3::new(self.eu[0] * du, self.eu[1] * du, dz);
        let side = DVec3::new(-self.eu[1], self.eu[0], 0.0);
        t.cross(side).normalize()
    }
}
const EL_FAR: f64 = 18.0;
/// Camera at distance d (m) from the hero blade's point at s = 0.7.
fn path_cam(d: f64, hero: &Hero, fov: f64) -> Cam {
    let tgt = hero.point(0.7);
    let far = -dir_from(HEADING_DEG, -EL_FAR); // from target back to the camera
    let mut n = hero.normal(0.7);
    if n.dot(far) < 0.0 {
        n = -n;
    }
    let near = (n + DVec3::new(0.0, 0.0, 0.7)).normalize();
    let x = ((3.0f64.ln() - d.ln()) / (3.0f64.ln() - 0.3f64.ln())).clamp(0.0, 1.0);
    let w = x * x * (3.0 - 2.0 * x);
    let dir = (far * (1.0 - w) + near * w).normalize();
    look(tgt + dir * d, tgt, fov)
}
pub const BANDS: [(f64, f64, &str); 6] = [
    (10000.0, 2000.0, "10 km-2 km"),
    (2000.0, 300.0, "2 km-300 m"),
    (300.0, 50.0, "300-50 m"),
    (50.0, 5.0, "50-5 m"),
    (5.0, 0.5, "5-0.5 m"),
    (0.5, 0.1, "0.5-0.1 m"),
];
fn band_of(d: f64) -> usize {
    BANDS.iter().position(|b| d <= b.0 && d > b.1).unwrap_or(5)
}

#[derive(Clone, Copy)]
struct Opts {
    wmin: f64,
    l0: f64,
    l1: f64,
    flags: u32,
    ovr: [f32; 2],
    opt: u32,
}
impl Default for Opts {
    fn default() -> Self {
        Opts { wmin: 1.0, l0: 0.12, l1: 0.25, flags: F_E0 | F_E1 | F_SM, ovr: [-1.0, -1.0], opt: 0 }
    }
}

fn v4(v: DVec3, w: f64) -> [f32; 4] {
    [v.x as f32, v.y as f32, v.z as f32, w as f32]
}
fn a4(v: [f64; 3], w: f64) -> [f32; 4] {
    [v[0] as f32, v[1] as f32, v[2] as f32, w as f32]
}
fn make_uni(sc: &Scene, cam: &Cam, lodcam: DVec3, t: f64, w: u32, h: u32, o: &Opts) -> Uni {
    let tanh = (cam.fov_deg.to_radians() * 0.5).tan();
    let ppr = h as f64 * 0.5 / tanh;
    let d0 = mean_width() * ppr / o.wmin;
    let (rho, tau) = mean_optics();
    let mut lvl = [[0i32; 4]; 7];
    let rmax_e0 = o.l1 * ppr;
    let mut flags = o.flags;
    for k in 0..7usize {
        let sk = 0.125 * (1u32 << k) as f64;
        let r = if k < 6 { (1.3 * d0 * (2u32 << k) as f64).min(rmax_e0) } else { rmax_e0 } + 0.3;
        if lodcam.z - HTOP > r || flags & F_E0 == 0 {
            continue;
        }
        // s13b: an odd grid centred on the camera's cell (a superset of S13's cells; the blade set is decided
        // per slot, so it is unchanged) lets --opt 256 enumerate cells in rings, nearest first
        let hc = (r / sk).ceil() as i32;
        let bx = (lodcam.x / sk).floor() as i32 - hc;
        let by = (lodcam.y / sk).floor() as i32 - hc;
        let g = 2 * hc + 1;
        lvl[k] = [bx, by, g, 1];
    }
    if lvl.iter().all(|l| l[3] == 0) {
        flags &= !F_E0;
    }
    // near-field shadow map: on while the camera is low
    let ch = cam.pos.z;
    let smw = 1.0 - ((ch - 2.5) / 1.5).clamp(0.0, 1.0);
    let mut fh = DVec3::new(cam.fwd.x, cam.fwd.y, 0.0);
    if fh.length() < 1e-6 {
        fh = DVec3::X;
    }
    let dist_t = (ch / (-cam.fwd.z).max(0.05)).min(1.5);
    let smc = DVec3::new(cam.pos.x, cam.pos.y, 0.0) + fh.normalize() * dist_t;
    let s = sc.sun;
    let lr = DVec3::Z.cross(s).normalize();
    let lu = s.cross(lr);
    if smw <= 0.0 {
        flags &= !F_SM;
    }
    Uni {
        cam: v4(cam.pos, t),
        right: v4(cam.right, 0.0),
        up: v4(cam.up, 0.0),
        fwd: v4(cam.fwd, tanh),
        lodcam: v4(lodcam, ppr),
        sun: v4(s, 0.00465),
        esun: a4(sc.esun, 0.0),
        skyz: a4(sc.skyz, 0.0),
        skyh: a4(sc.skyh, 0.0),
        esky: a4(sc.esky, 0.0),
        rho: a4(rho, 0.0),
        tau: a4(tau, 0.0),
        soil: [SOIL[0], SOIL[1], SOIL[2], sc.exposure as f32],
        res: [w as f32, h as f32, 1.0 / w as f32, 1.0 / h as f32],
        lod: [d0 as f32, o.l0 as f32, o.l1 as f32, 1.0],
        ctl: [flags, 0, 1, o.opt],
        wind: [1.0, 0.0, 4.0, 0.04],
        ovr: [o.ovr[0], o.ovr[1], 0.0, 0.0],
        smc: v4(smc, 3.0),
        sml: v4(lr, smw),
        smu: v4(lu, 0.0),
        crop: [0, 0, w, h],
        lvl,
    }
}

// ---- GPU -------------------------------------------------------------------------------------
const SWR_MARK: &str = "// ---------------------------------------------------------------- compute rasterizer for bucket 0 (O_SWR)";
fn shader(device: &wgpu::Device, name: &str, body: &str) -> wgpu::ShaderModule {
    let body = if !SWR_OK.with(|c| c.get()) { body.split(SWR_MARK).next().unwrap() } else { body };
    // subgroup emit (s13b --opt 128): strip it when the adapter has no subgroups
    let sg = SG_OK.with(|c| c.get()) && body.contains("//SG_BEGIN");
    let body = if body.contains("//SG_BEGIN") && !sg {
        let (a, rest) = body.split_once("//SG_BEGIN").unwrap();
        let (_, b) = rest.split_once("//SG_END").unwrap();
        format!("{a}fn emit_sg(b: u32, r: Rec) {{ emit(b, r); }}\n{b}")
    } else {
        body.to_string()
    };
    let body = body.as_str();
    let enable = ""; // naga 31 gates subgroup builtins on the device feature and rejects `enable subgroups;`
    let src = format!(
        "{}const SMRES: u32 = {}u;\nconst NLAY: u32 = {}u;\nconst NS0: u32 = {}u;\nconst NS4: u32 = {}u;\nconst PA1I: u32 = {}u;\nconst PA2I: u32 = {}u;\nconst CAP0: u32 = {}u;\nconst CAP1: u32 = {}u;\nconst CAP2: u32 = {}u;\nconst CAP3: u32 = {}u;\nconst CAP4: u32 = {}u;\n{}\n{}",
        enable,
        smres(),
        NL,
        nseg()[0],
        nseg()[4],
        modinv(PA1),
        modinv(PA2),
        caps()[0],
        caps()[1],
        caps()[2],
        caps()[3],
        caps()[4],
        include_str!("common.wgsl"),
        body
    );
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let m = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(name), source: wgpu::ShaderSource::Wgsl(src.into()) });
    if let Some(e) = pollster::block_on(scope.pop()) {
        for msg in pollster::block_on(m.get_compilation_info()).messages {
            eprintln!("shader {name}: {:?} at {:?}: {}", msg.message_type, msg.location, msg.message);
        }
        panic!("shader {name}: {e}");
    }
    m
}
fn bgl_entry(binding: u32, vis: wgpu::ShaderStages, ty: wgpu::BindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry { binding, visibility: vis, ty, count: None }
}
fn buf_ty(read_only: bool) -> wgpu::BindingType {
    wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only }, has_dynamic_offset: false, min_binding_size: None }
}
fn uni_ty() -> wgpu::BindingType {
    wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }
}
fn be(binding: u32, resource: wgpu::BindingResource<'_>) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource }
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    ts_period: f64,
    /// SHADER_INT64 + SHADER_INT64_ATOMIC_MIN_MAX present: the compute rasterizer (--opt 64) is available
    swr: bool,
}
fn gpu() -> Gpu {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..wgpu::InstanceDescriptor::new_without_display_handle() });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .expect("no Vulkan adapter");
    let info = adapter.get_info();
    eprintln!("adapter: {} ({:?}, driver {})", info.name, info.backend, info.driver_info);
    let swf = wgpu::Features::SHADER_INT64 | wgpu::Features::SHADER_INT64_ATOMIC_MIN_MAX;
    let swr = adapter.features().contains(swf);
    let sg = adapter.features().contains(wgpu::Features::SUBGROUP);
    let mut feats = wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
    if swr {
        feats |= swf;
    }
    if sg {
        feats |= wgpu::Features::SUBGROUP;
    }
    SG_OK.with(|c| c.set(sg));
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("s13"),
        required_features: feats,
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .expect("device");
    let ts_period = queue.get_timestamp_period() as f64;
    SWR_OK.with(|c| c.set(swr));
    Gpu { device, queue, ts_period, swr }
}
impl Gpu {
    fn buffer(&self, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false })
    }
    fn wait(&self) {
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
    }
    fn read(&self, src: &wgpu::Buffer, size: u64) -> Vec<u8> {
        let rb = self.buffer(size, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(src, 0, &rb, 0, size);
        self.queue.submit([enc.finish()]);
        rb.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.wait();
        let v = rb.slice(..).get_mapped_range().unwrap().to_vec();
        rb.unmap();
        v
    }
}

// ---- brute-force tracer and structure kernels ------------------------------------------------
struct Tracer {
    ubuf: wgpu::Buffer,
    tab: wgpu::Buffer,
    acc: wgpu::Buffer,
    outb: wgpu::Buffer,
    bg: wgpu::BindGroup,
    bgl: wgpu::BindGroupLayout,
    pipes: std::collections::HashMap<&'static str, wgpu::ComputePipeline>,
}
const ACC_LEN: u64 = 1 << 20;
const OUTB_LEN: u64 = 1920 * 1080;
impl Tracer {
    fn new(g: &Gpu) -> Tracer {
        let d = &g.device;
        let cs = wgpu::ShaderStages::COMPUTE;
        let bgl = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[bgl_entry(0, cs, uni_ty()), bgl_entry(1, cs, buf_ty(true)), bgl_entry(2, cs, buf_ty(false)), bgl_entry(3, cs, buf_ty(false))],
        });
        let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
        let sm = shader(d, "trace", include_str!("trace.wgsl"));
        let mut pipes = std::collections::HashMap::new();
        for e in ["refr", "kgap", "stats", "recol", "hotj", "sunlit", "pick"] {
            pipes.insert(
                e,
                d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                    label: Some(e),
                    layout: Some(&pl),
                    module: &sm,
                    entry_point: Some(e),
                    compilation_options: Default::default(),
                    cache: None,
                }),
            );
        }
        let st = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC;
        let ubuf = g.buffer(std::mem::size_of::<Uni>() as u64, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST);
        let tab = g.buffer((T_SIZE * 4) as u64, st);
        let acc = g.buffer(ACC_LEN * 4, st);
        let outb = g.buffer(OUTB_LEN * 16, st);
        let bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &bgl,
            entries: &[be(0, ubuf.as_entire_binding()), be(1, tab.as_entire_binding()), be(2, acc.as_entire_binding()), be(3, outb.as_entire_binding())],
        });
        Tracer { ubuf, tab, acc, outb, bg, bgl, pipes }
    }
    fn clear(&self, g: &Gpu) {
        let mut enc = g.device.create_command_encoder(&Default::default());
        enc.clear_buffer(&self.acc, 0, None);
        enc.clear_buffer(&self.outb, 0, None);
        g.queue.submit([enc.finish()]);
    }
    fn dispatch(&self, g: &Gpu, entry: &str, u: &Uni, groups: (u32, u32)) {
        g.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(u));
        let mut enc = g.device.create_command_encoder(&Default::default());
        {
            let mut cp = enc.begin_compute_pass(&Default::default());
            cp.set_pipeline(&self.pipes[entry]);
            cp.set_bind_group(0, &self.bg, &[]);
            cp.dispatch_workgroups(groups.0, groups.1, 1);
        }
        g.queue.submit([enc.finish()]);
        g.wait();
    }
    /// 1D kernel over `threads` threads, split into submits of at most `CHUNK` threads (short submits on a desktop GPU)
    fn run1d(&self, g: &Gpu, entry: &str, u: &Uni, threads: u64, _rounds: u32) {
        const CHUNK: u64 = 1 << 19;
        let mut off = 0u64;
        while off < threads {
            let n = CHUNK.min(threads - off);
            let mut uu = *u;
            uu.crop[0] = off as u32;
            let groups = n.div_ceil(64) as u32;
            self.dispatch(g, entry, &uu, (groups.min(65535), groups.div_ceil(65535)));
            off += n;
        }
    }
    fn acc_u32(&self, g: &Gpu, n: usize) -> Vec<u32> {
        bytemuck::cast_slice(&g.read(&self.acc, (n * 4) as u64)).to_vec()
    }
    fn set_tab(&self, g: &Gpu, t: &[f32]) {
        g.queue.write_buffer(&self.tab, 0, bytemuck::cast_slice(t));
    }
    fn pick(&self, g: &Gpu, sc: &Scene, t: f64, id: u32) -> Hero {
        let cam = look(DVec3::new(0.0, -5.0, 2.0), DVec3::ZERO, 60.0);
        let mut u = make_uni(sc, &cam, cam.pos, t, 64, 64, &Opts::default());
        u.ctl[3] = id;
        self.clear(g);
        self.dispatch(g, "pick", &u, (1, 1));
        let o: Vec<f32> = bytemuck::cast_slice(&g.read(&self.outb, 48)).to_vec();
        Hero {
            root: DVec3::new(o[0] as f64, o[1] as f64, o[2] as f64),
            q1: [o[4] as f64, o[5] as f64],
            q2: [o[6] as f64, o[7] as f64],
            eu: [o[8] as f64, o[9] as f64],
            id: o[11].to_bits(),
        }
    }
    /// Brute-force reference: `scale` full-res pixels per reference pixel, up to `spp` samples per pixel in total.
    /// Resumable: `prev` is an earlier raw accumulation (rgb sum, count per pixel); stops after `budget_s` seconds
    /// so every GPU lock hold stays short. Returns (mean image, w, h, seconds, raw accumulation, samples done).
    /// Accumulate the brute-force reference. Resumable inside a pass (s13b): the budget is checked after every
    /// band of rows; `done` counts completed passes (samples per pixel) and `cur` = (next row, samples of the
    /// pass in progress). Returns (image, w, h, seconds, raw accumulator, done, cursor).
    #[allow(clippy::too_many_arguments)]
    fn reference_acc(&self, g: &Gpu, u0: &Uni, spp: u32, scale: u32, prev: Option<&[f32]>, budget_s: f64, done0: u32, cur0: Option<(u32, u32)>) -> (Vec<f32>, u32, u32, f64, Vec<f32>, u32, Option<(u32, u32)>) {
        let (w, h) = (u0.res[0] as u32 / scale, u0.res[1] as u32 / scale);
        self.clear(g);
        let mut done = done0;
        if let Some(p) = prev {
            g.queue.write_buffer(&self.outb, 0, bytemuck::cast_slice(p));
        }
        let t0 = std::time::Instant::now();
        // start small and grow: one 32 x 480 dispatch of the 50 m view ran past the driver's context-switch
        // timeout on 2026-12-11 (Xid 109) and hung the process with the shared lock held
        let mut band = 4u32.min(h);
        let mut chunk = 1u32;
        let mut cur = cur0;
        let mut out_cur = None;
        'passes: while (done < spp || cur.is_some()) && t0.elapsed().as_secs_f64() < budget_s {
            let (mut y, c) = cur.take().unwrap_or((0, chunk.min(spp - done)));
            let mut slow = 0.0f64;
            while y < h {
                if t0.elapsed().as_secs_f64() >= budget_s {
                    out_cur = Some((y, c));
                    break 'passes;
                }
                let bh = band.min(h - y);
                let mut u = *u0;
                u.lod[3] = scale as f32;
                u.ctl[1] = done * 131 + 17;
                u.ctl[2] = c;
                let ts = std::time::Instant::now();
                self.dispatch_band(g, &u, y, w, bh);
                let dt = ts.elapsed().as_secs_f64();
                slow = slow.max(dt);
                y += bh;
                if dt > 0.2 && band > 1 {
                    band /= 2;
                } else if dt < 0.05 && band < 32 && chunk == 1 {
                    band *= 2;
                }
            }
            done += c;
            // aim for 0.05 to 0.2 s per submit (the GPU also drives the desktop)
            if slow < 0.05 && band >= 32 && chunk < 64 {
                chunk *= 2;
            } else if slow > 0.2 && chunk > 1 {
                chunk /= 2;
            }
        }
        let secs = t0.elapsed().as_secs_f64();
        let raw: Vec<f32> = bytemuck::cast_slice(&g.read(&self.outb, (w * h * 16) as u64)).to_vec();
        let mut img = vec![0f32; (w * h * 3) as usize];
        for i in 0..(w * h) as usize {
            let n = raw[4 * i + 3].max(1.0);
            for c in 0..3 {
                img[3 * i + c] = raw[4 * i + c] / n;
            }
        }
        (img, w, h, secs, raw, done, out_cur)
    }
    fn reference(&self, g: &Gpu, u0: &Uni, spp: u32, scale: u32) -> (Vec<f32>, u32, u32, f64) {
        let (img, w, h, secs, _, _, _) = self.reference_acc(g, u0, spp, scale, None, f64::MAX, 0, None);
        (img, w, h, secs)
    }
    fn dispatch_band(&self, g: &Gpu, u: &Uni, y: u32, w: u32, bh: u32) {
        // refr indexes outb by (gid.y * crop.z + gid.x) within the band: shift with a buffer offset
        let mut uu = *u;
        uu.crop = [0, y, w, bh];
        g.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(&uu));
        let bg = g.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.bgl,
            entries: &[
                be(0, self.ubuf.as_entire_binding()),
                be(1, self.tab.as_entire_binding()),
                be(2, self.acc.as_entire_binding()),
                be(3, wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.outb, offset: (y * w * 16) as u64, size: Some(std::num::NonZeroU64::new((w * bh * 16) as u64).unwrap()) })),
            ],
        });
        let mut enc = g.device.create_command_encoder(&Default::default());
        {
            let mut cp = enc.begin_compute_pass(&Default::default());
            cp.set_pipeline(&self.pipes["refr"]);
            cp.set_bind_group(0, &bg, &[]);
            cp.dispatch_workgroups(w.div_ceil(8), bh.div_ceil(8), 1);
        }
        g.queue.submit([enc.finish()]);
        g.wait();
    }
}

// ---- structure tables (geometry only) ---------------------------------------------------------
struct Structure {
    tab: Vec<f32>, // static part filled, VSKY zero
    lai1: f64,
    hot_l: f64,
}
fn dens_node(i: usize) -> f64 {
    0.2 + 0.2 * i as f64
}
fn measure_structure(g: &Gpu, tr: &Tracer, quick: bool) -> Structure {
    let sc = scene("a");
    let cam = look(DVec3::new(0.0, -5.0, 2.0), DVec3::ZERO, 60.0);
    let base = make_uni(&sc, &cam, cam.pos, 0.0, 64, 64, &Opts::default());
    let mut tab = vec![0f32; T_SIZE];
    let mut log = serde_json::Map::new();
    let t0 = std::time::Instant::now();
    // 1. leaf area profile, normals, LAI (density 1)
    tr.clear(g);
    tr.run1d(g, "stats", &base, (NB * 8 * 256) as u64, 1);
    let a = tr.acc_u32(g, NB * NL + NB * NL * NNB + NB);
    let patch_area = 8.0 * 4.0;
    let mut lai_b = vec![];
    for b in 0..NB {
        let tot: f64 = (0..NL).map(|i| a[b * NL + i] as f64).sum();
        lai_b.push(tot * 1e-7 / patch_area);
        for i in 0..NL {
            tab[T_LAD + b * NL + i] = (a[b * NL + i] as f64 / tot) as f32;
        }
        for l in 0..NL {
            let o = NB * NL + (b * NL + l) * NNB;
            let nt: f64 = (0..NNB).map(|i| a[o + i] as f64).sum::<f64>().max(1.0);
            for i in 0..NNB {
                tab[T_NRM + (b * NL + l) * NNB + i] = (a[o + i] as f64 / nt) as f32;
            }
        }
    }
    let lai1 = lai_b.iter().sum::<f64>() / NB as f64;
    for i in 0..ND {
        tab[T_LAI + i] = (lai1 * dens_node(i)) as f32;
    }
    eprintln!("stats: LAI at density 1 per bend node {lai_b:.3?}; blades per m^2 {:.0}", a[NB * NL + NB * NL * NNB] as f64 / patch_area);
    log.insert("lai_density1_per_bend".into(), serde_json::json!(lai_b));
    log.insert("blades_per_m2_density1".into(), serde_json::json!(a[NB * NL + NB * NL * NNB] as f64 / patch_area));
    log.insert("lad_fraction".into(), serde_json::json!(tab[T_LAD..T_LAD + NB * NL].to_vec()));
    // 2. directional gap fraction -> K = -cos(theta) ln P / (leaf area above the start height).
    // Rays start at a height h0 chosen per direction so the expected gap is about exp(-1.5): through the
    // whole canopy near nadir, through the top few centimetres at grazing angles (a gap through the whole
    // canopy at 88 deg is below 1e-20 and cannot be counted).
    let nr: u32 = if quick { 256 } else { 2048 };
    let cells = ND * NB * NT * NF;
    let area_above = |ib: usize, lai: f64, z: f64| -> f64 {
        let dz = HTOP / NL as f64;
        (0..NL).map(|i| ((i as f64 * dz + dz - z) / dz).clamp(0.0, 1.0) * tab[T_LAD + ib * NL + i] as f64).sum::<f64>() * lai
    };
    let mut h0 = vec![0f32; cells];
    let mut a0 = vec![0f64; cells];
    for id in 0..ND {
        for ib in 0..NB {
            let lai = lai1 * dens_node(id);
            for it in 0..NT {
                let th = it as f64 * THMAX / (NT - 1) as f64;
                let target = (1.5 * th.cos() / 0.6).min(lai);
                let mut z = 0.0;
                if target < lai {
                    let (mut lo, mut hi) = (0.0, HTOP);
                    for _ in 0..40 {
                        let mid = 0.5 * (lo + hi);
                        if area_above(ib, lai, mid) > target { lo = mid } else { hi = mid }
                    }
                    z = 0.5 * (lo + hi);
                }
                for ip in 0..NF {
                    let c = ((id * NB + ib) * NT + it) * NF + ip;
                    h0[c] = z as f32;
                    a0[c] = area_above(ib, lai, z as f32 as f64);
                }
            }
        }
    }
    let mut tk = tab.clone();
    tk[T_K..T_K + cells].copy_from_slice(&h0);
    tr.set_tab(g, &tk);
    tr.clear(g);
    let mut u = base;
    u.ctl[2] = nr;
    tr.run1d(g, "kgap", &u, cells as u64 * nr as u64, 1);
    let gap = tr.acc_u32(g, cells);
    let mut pmin = 1.0f64;
    for id in 0..ND {
        for ib in 0..NB {
            for it in 0..NT {
                for ip in 0..NF {
                    let c = ((id * NB + ib) * NT + it) * NF + ip;
                    let p = (gap[c] as f64).max(0.5) / nr as f64;
                    pmin = pmin.min(p);
                    let th = it as f64 * THMAX / (NT - 1) as f64;
                    tab[T_K + c] = (-th.cos() * p.ln() / a0[c]) as f32;
                }
            }
        }
    }
    let k_th: Vec<f32> = (0..NT).map(|it| tab[T_K + ((4 * NB + 2) * NT + it) * NF]).collect();
    eprintln!("kgap: K by zenith (density 1, bend 0.3, downwind azimuth) {k_th:.3?}");
    log.insert("kgap_start_height".into(), serde_json::json!(h0));
    let k_nadir: Vec<f32> = (0..ND).map(|id| tab[T_K + (id * NB + 2) * NT * NF]).collect();
    eprintln!("kgap: K at nadir, bend 0.3, per density {k_nadir:.3?}");
    log.insert("gap_counts".into(), serde_json::json!(gap));
    log.insert("gap_rays".into(), serde_json::json!(nr));
    // 3. recollision probability
    let nrr: u32 = if quick { 4096 } else { 32768 };
    tr.clear(g);
    let mut u = base;
    u.ctl[2] = nrr;
    tr.run1d(g, "recol", &u, (ND * NB) as u64 * nrr as u64, 1);
    let r = tr.acc_u32(g, ND * NB * 2);
    for c in 0..ND * NB {
        tab[T_REC + c] = (r[2 * c + 1] as f64 / (r[2 * c] as f64).max(1.0)) as f32;
    }
    eprintln!("recollision p per (density, bend): {:.3?}", &tab[T_REC..T_REC + ND * NB]);
    log.insert("recollision".into(), serde_json::json!(tab[T_REC..T_REC + ND * NB].to_vec()));
    // 4. hotspot: joint gap at the ground near the hotspot, fit the correlation length l
    let nh: u32 = if quick { 16384 } else { 131072 };
    tr.clear(g);
    let mut u = base;
    u.ctl[2] = nh;
    let ths: f64 = 40f64.to_radians();
    u.sun = v4(DVec3::new(ths.sin(), 0.0, ths.cos()), 0.0);
    u.ovr = [0.68, 0.3, 0.0, 0.0];
    tr.run1d(g, "hotj", &u, 32 * nh as u64, 1);
    let hj = tr.acc_u32(g, 128);
    // (angle deg, dso, Ps, Pv, J): 16 offsets in the principal plane, 16 azimuth offsets at the sun's zenith
    let mut meas = vec![];
    for j in 0..32 {
        let n = hj[4 * j] as f64;
        // horizontal separation per unit height of the view and sun rays, split along and across the sun azimuth
        let (ang, dpar, dperp) = if j < 16 {
            let dl = if j == 0 { 0.0 } else { 0.0087266 * 2f64.powf(j as f64 * 0.5 - 1.0) };
            (dl.to_degrees(), ((ths + dl).tan() - ths.tan()).abs(), 0.0)
        } else {
            let dp = (0.0174533 * 2f64.powf((j - 16) as f64 * 0.5)).min(std::f64::consts::PI);
            (dp.to_degrees(), ths.tan() * (1.0 - dp.cos()), ths.tan() * dp.sin().abs())
        };
        meas.push((ang, (dpar, dperp), hj[4 * j + 1] as f64 / n, hj[4 * j + 2] as f64 / n, hj[4 * j + 3] as f64 / n));
    }
    // model (Kuusk/SAILH correlated gaps, two correlation scales: blade width and tussock):
    // ln J = ln Ps + ln Pv + sqrt(ln Ps ln Pv) * sum_i f_i [a exp(-dso h_i / l1) + (1 - a) exp(-dso h_i / l2)]
    // fitted in relative error to the ray-cast joint gaps in both planes; bend 0.3 = node 2
    let f: Vec<f64> = (0..NL).map(|i| tab[T_LAD + 2 * NL + i] as f64).collect();
    // anisotropic: the correlation length across the sun azimuth is r times the length along it
    let model = |p: (f64, f64, f64, f64), d: (f64, f64), ps: f64, pv: f64| -> f64 {
        let dso = (d.0 * d.0 + (d.1 / p.3) * (d.1 / p.3)).sqrt();
        let c: f64 = (0..NL)
            .map(|i| {
                let h = (i as f64 + 0.5) * HTOP / NL as f64;
                f[i] * (p.2 * (-dso * h / p.0).exp() + (1.0 - p.2) * (-dso * h / p.1).exp())
            })
            .sum();
        (ps.ln() + pv.ln() + (ps.ln() * pv.ln()).sqrt() * c).exp()
    };
    let pts: Vec<_> = meas.iter().filter(|m| m.1 .0 + m.1 .1 > 0.0 && m.4 > 0.01).cloned().collect();
    let err = |p: (f64, f64, f64, f64)| -> f64 { pts.iter().map(|&(_, d, ps, pv, j)| ((model(p, d, ps, pv) - j) / j).powi(2)).sum::<f64>() / pts.len() as f64 };
    let mut best = (f64::MAX, (1e-3, 1e-2, 1.0, 1.0));
    for kr in 0..17 {
        let r = 0.25 * 2f64.powf(kr as f64 * 0.25);
        for k1 in 0..60 {
            let l1 = 1e-4 * 1.12f64.powi(k1);
            for k2 in 0..60 {
                let l2 = 1e-4 * 1.12f64.powi(k2);
                if l2 <= l1 {
                    continue;
                }
                for ka in 0..=10 {
                    let p = (l1, l2, ka as f64 / 10.0, r);
                    let e = err(p);
                    if e < best.0 {
                        best = (e, p);
                    }
                }
            }
        }
    }
    // refine around the best point
    for _ in 0..3 {
        let c = best.1;
        for d1 in -4..=4 {
            for d2 in -4..=4 {
                for da in -2..=2 {
                    for dr in -2..=2 {
                        let p = (c.0 * 1.03f64.powi(d1), c.1 * 1.03f64.powi(d2), (c.2 + 0.025 * da as f64).clamp(0.0, 1.0), c.3 * 1.04f64.powi(dr));
                        if p.1 <= p.0 {
                            continue;
                        }
                        let e = err(p);
                        if e < best.0 {
                            best = (e, p);
                        }
                    }
                }
            }
        }
    }
    let mut single = (f64::MAX, 0.0);
    for k in 0..200 {
        let l = 1e-4 * 1.04f64.powi(k);
        let e = err((l, l, 1.0, 1.0));
        if e < single.0 {
            single = (e, l);
        }
    }
    let hp = best.1;
    let hot_l = hp.0;
    tab[T_MISC] = hp.0 as f32;
    tab[T_MISC + 1] = hp.1 as f32;
    tab[T_MISC + 2] = hp.2 as f32;
    tab[T_MISC + 3] = hp.3 as f32;
    eprintln!(
        "hotspot: l1 = {:.2} mm, l2 = {:.1} mm, a = {:.2}, across/along {:.2}: rms rel err {:.1}% (isotropic single scale l = {:.2} mm: {:.1}%)",
        hp.0 * 1e3, hp.1 * 1e3, hp.2, hp.3, 100.0 * best.0.sqrt(), single.1 * 1e3, 100.0 * single.0.sqrt()
    );
    for (k, &(ang, d, ps, pv, j)) in meas.iter().enumerate() {
        let pl = if k < 16 { "zenith " } else { "azimuth" };
        eprintln!("  {pl} offset {ang:7.3} deg (sep {:.4}, {:.4}): Ps {ps:.4} Pv {pv:.4} J {j:.4} indep {:.4} model {:.4}", d.0, d.1, ps * pv, model(hp, d, ps, pv));
    }
    log.insert("hotspot_meas".into(), serde_json::json!(meas.iter().map(|m| [m.0, m.1 .0, m.1 .1, m.2, m.3, m.4, model(hp, m.1, m.2, m.3), model((single.1, single.1, 1.0, 1.0), m.1, m.2, m.3)]).collect::<Vec<_>>()));
    log.insert("hotspot_fit".into(), serde_json::json!({"l1": hp.0, "l2": hp.1, "a": hp.2, "across_over_along": hp.3, "rms_rel": best.0.sqrt(), "single_l": single.1, "single_rms_rel": single.0.sqrt(), "theta_s_deg": 40.0, "density": 0.68, "bend": 0.3}));
    // 5. sunlit fraction of blade surface vs the random-point model (clumping in tussocks)
    let (sc_tab, sc_rows) = measure_sunlit(g, tr, &tab, if quick { 32768 } else { 262144 });
    tab[T_SUNC..T_SUNC + NSZ * NL].copy_from_slice(&sc_tab);
    log.insert("sunlit_meas".into(), serde_json::json!(sc_rows));
    log.insert("lai1".into(), serde_json::json!(lai1));
    log.insert("pmin".into(), serde_json::json!(pmin));
    log.insert("seconds".into(), serde_json::json!(t0.elapsed().as_secs_f64()));
    eprintln!("structure measured in {:.1} s", t0.elapsed().as_secs_f64());
    let od = out_dir();
    std::fs::write(od.join("structure.json"), serde_json::to_string_pretty(&serde_json::Value::Object(log)).unwrap()).unwrap();
    std::fs::write(od.join("structure.bin"), bytemuck::cast_slice(&tab)).unwrap();
    Structure { tab, lai1, hot_l }
}
/// Sunlit fraction of visible blade surface vs the uncorrected model J / P_v, per sun zenith node and
/// layer (averaged over 6 view directions, at density 0.68, bend 0.3). Returns (ratios [NSZ][NL], log rows).
fn measure_sunlit(g: &Gpu, tr: &Tracer, tab: &[f32], n: u32) -> (Vec<f32>, Vec<serde_json::Value>) {
    let sc = scene("a");
    let cam = look(DVec3::new(0.0, -5.0, 2.0), DVec3::ZERO, 60.0);
    let mut u = make_uni(&sc, &cam, cam.pos, 0.0, 64, 64, &Opts::default());
    let mut t = tab.to_vec();
    for x in &mut t[T_SUNC..T_SUNC + NSZ * NL] {
        *x = 1.0;
    }
    tr.set_tab(g, &t);
    u.ctl[2] = n;
    u.ovr = [0.68, 0.3, 0.0, 0.0];
    tr.clear(g);
    tr.run1d(g, "sunlit", &u, 36 * n as u64, 1);
    let r = tr.acc_u32(g, 36 * (NL + 1) * 3);
    let mut out = vec![1f32; NSZ * NL];
    let mut rows = vec![];
    for iz in 0..NSZ {
        let mut line = format!("sunlit vs model, sun zenith {:2}:", [0, 20, 40, 60, 75, 85][iz]);
        for l in 0..=NL {
            let (mut c, mut lit, mut md) = (0f64, 0f64, 0f64);
            for jv in 0..6 {
                let k = ((iz * 6 + jv) * (NL + 1) + l) * 3;
                c += r[k] as f64;
                lit += r[k + 1] as f64;
                md += r[k + 2] as f64 / 1e3;
            }
            if c < 400.0 || md <= 0.0 {
                line += "    -   ";
                continue;
            }
            line += &format!(" {:.3}", lit / md);
            if l < NL {
                out[iz * NL + l] = (lit / md) as f32;
            }
            rows.push({ let zd = [0, 20, 40, 60, 75, 85][iz]; serde_json::json!([zd, l, c, lit / c, md / c]) });
        }
        eprintln!("{line}");
    }
    (out, rows)
}
fn load_structure() -> Structure {
    let raw = std::fs::read(out_dir().join("structure.bin")).expect("run `structure` first");
    let mut tab: Vec<f32> = bytemuck::cast_slice(&raw).to_vec();
    tab.resize(T_SIZE, 0.0); // light-input sections are filled per scene by tab_for
    let lai1 = tab[T_LAI + 4] as f64;
    let hot_l = tab[T_MISC] as f64;
    Structure { tab, lai1, hot_l }
}
/// Runtime light input (not stored in any level): sky visibility at layer boundaries for this sky.
fn tab_for(st: &Structure, sc: &Scene) -> Vec<f32> {
    let mut t = st.tab.clone();
    let kat = |id: usize, ib: usize, th: f64, ph: f64| -> f64 {
        let x = (th / (THMAX / (NT - 1) as f64)).clamp(0.0, (NT - 1) as f64 - 1e-6);
        let i0 = x.floor() as usize;
        let fx = x - i0 as f64;
        let y = (ph / (std::f64::consts::TAU / NF as f64)).rem_euclid(NF as f64);
        let j0 = y.floor() as usize % NF;
        let j1 = (j0 + 1) % NF;
        let fy = y - y.floor();
        let k = |it: usize, ip: usize| st.tab[T_K + ((id * NB + ib) * NT + it) * NF + ip] as f64;
        let a = k(i0, j0) * (1.0 - fy) + k(i0, j1) * fy;
        let b = k((i0 + 1).min(NT - 1), j0) * (1.0 - fy) + k((i0 + 1).min(NT - 1), j1) * fy;
        a * (1.0 - fx) + b * fx
    };
    let lum = |c: [f64; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let esky = lum(sc.esky);
    let (n, m) = (60, 24);
    let mut dirs = vec![];
    for a in 0..n {
        let th = (a as f64 + 0.5) / n as f64 * std::f64::consts::FRAC_PI_2;
        for b in 0..m {
            let ph = (b as f64 + 0.5) / m as f64 * std::f64::consts::TAU;
            let d = DVec3::new(th.sin() * ph.cos(), th.sin() * ph.sin(), th.cos());
            let dw = th.sin() * (std::f64::consts::FRAC_PI_2 / n as f64) * (std::f64::consts::TAU / m as f64);
            dirs.push((th, ph, d, dw, lum(sky_rad(sc, d))));
        }
    }
    // face normals: z = -1 + k/4, 8 azimuths each (blade faces point every way)
    let normals: Vec<Vec<DVec3>> = (0..9)
        .map(|k| {
            let nz = -1.0 + k as f64 / 4.0;
            let r = (1.0 - nz * nz).max(0.0).sqrt();
            (0..8).map(|q| {
                let al = (q as f64 + 0.5) * std::f64::consts::TAU / 8.0;
                DVec3::new(r * al.cos(), r * al.sin(), nz)
            }).collect()
        })
        .collect();
    for id in 0..ND {
        for ib in 0..NB {
            let lai = st.lai1 * dens_node(id);
            let mut ef = [[0f64; 9]; NL + 1];
            for j in 0..=NL {
                let above: f64 = (j..NL).map(|i| st.tab[T_LAD + ib * NL + i] as f64).sum::<f64>() * lai;
                // sky radiance through the gaps above height z_j (wind is +x: world azimuth = azimuth from the wind)
                let g: Vec<f64> = dirs
                    .iter()
                    .map(|&(th, ph, _, dw, l)| l * (-kat(id, ib, th.min(THMAX), ph) * above / th.cos().max(0.035)).exp() * dw)
                    .collect();
                let e: f64 = dirs.iter().zip(&g).map(|(d, gi)| gi * d.2.z).sum();
                t[T_VSKY + (id * NB + ib) * (NL + 1) + j] = (e / esky) as f32;
                for k in 0..9 {
                    let mut s = 0.0;
                    for nrm in &normals[k] {
                        s += dirs.iter().zip(&g).map(|(d, gi)| gi * nrm.dot(d.2).max(0.0)).sum::<f64>();
                    }
                    ef[j][k] = s / 8.0 / esky;
                    t[T_VF + ((id * NB + ib) * (NL + 1) + j) * 9 + k] = ef[j][k] as f32;
                }
            }
            // per layer: both faces of the layer's leaves, averaged over its measured normal distribution
            let efz = |z: f64, nz: f64| -> f64 {
                let x = ((nz + 1.0) * 4.0).clamp(0.0, 8.0 - 1e-9);
                let k0 = x.floor() as usize;
                let f = x - k0 as f64;
                let zz = (z / (HTOP / NL as f64)).clamp(0.0, NL as f64 - 1e-9);
                let j0 = zz.floor() as usize;
                let fz = zz - j0 as f64;
                let at = |j: usize| ef[j][k0] * (1.0 - f) + ef[j][k0 + 1] * f;
                at(j0) * (1.0 - fz) + at(j0 + 1) * fz
            };
            for i in 0..NL {
                let zm = (i as f64 + 0.5) * HTOP / NL as f64;
                let mut v = 0.0;
                for b in 0..NNB {
                    let wt = st.tab[T_NRM + (ib * NL + i) * NNB + b] as f64;
                    let nz = ((b / 8) as f64 + 0.5) * std::f64::consts::PI / 16.0;
                    v += wt * (efz(zm, nz.cos()) + efz(zm, -nz.cos()));
                }
                t[T_VL + (id * NB + ib) * NL + i] = v as f32;
            }
        }
    }
    t
}

// ---- engine ------------------------------------------------------------------------------------
struct Engine {
    w: u32,
    h: u32,
    ubuf: wgpu::Buffer,
    tab: wgpu::Buffer,
    args: wgpu::Buffer,
    args_init: wgpu::Buffer,
    gen_p: wgpu::ComputePipeline,
    gen_bg: wgpu::BindGroup,
    blade: wgpu::RenderPipeline,
    blade_bgs: Vec<wgpu::BindGroup>,
    shadow: wgpu::RenderPipeline,
    shadow_bg: wgpu::BindGroup,
    ground: wgpu::RenderPipeline,
    comp: wgpu::ComputePipeline,
    comp_bg: wgpu::BindGroup,
    glut_p: wgpu::ComputePipeline,
    heat: wgpu::ComputePipeline,
    heat_bg: wgpu::BindGroup,
    msaa_v: wgpu::TextureView,
    resolve_v: wgpu::TextureView,
    depth_v: wgpu::TextureView,
    sm_v: wgpu::TextureView,
    lin: wgpu::Buffer,
    ldr: wgpu::Texture,
    qs: wgpu::QuerySet,
    ts_resolve: wgpu::Buffer,
    ts_read: wgpu::Buffer,
    args_read: wgpu::Buffer,
    lin_read: wgpu::Buffer,
    ldr_read: wgpu::Buffer,
    heat_iters: std::cell::Cell<u32>,
    heat_ms: f64,
    /// compute rasterizer (O_SWR): visibility buffer, raster pipeline and bind group, resolve pipeline and bind group
    swr: Option<(wgpu::Buffer, wgpu::ComputePipeline, wgpu::BindGroup, wgpu::RenderPipeline, wgpu::BindGroup)>,
    spl: Option<(wgpu::Buffer, wgpu::ComputePipeline, wgpu::BindGroup, wgpu::RenderPipeline, wgpu::BindGroup, wgpu::ComputePipeline)>,
}
const MAXREP: u32 = 3;
impl Engine {
    fn new(g: &Gpu, w: u32, h: u32) -> Engine {
        let d = &g.device;
        let cs = wgpu::ShaderStages::COMPUTE;
        let vf = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
        let st = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC;
        let sm = shader(d, "raster", include_str!("raster.wgsl"));
        let ubuf = g.buffer(std::mem::size_of::<Uni>() as u64, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST);
        let tab = g.buffer((T_SIZE * 4) as u64, st);
        let args = g.buffer(80, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC);
        let init: Vec<u32> = (0..5).flat_map(|b| [2 * (nseg()[b] + 1), 0, 0, 0]).collect();
        let args_init = g.buffer(80, wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST);
        g.queue.write_buffer(&args_init, 0, bytemuck::cast_slice(&init));
        let total: u64 = caps().iter().map(|&c| c as u64).sum();
        let recs = g.buffer(total * 48, wgpu::BufferUsages::STORAGE);
        let lay = |entries: &[wgpu::BindGroupLayoutEntry]| {
            let bgl = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries });
            let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
            (bgl, pl)
        };
        let cpipe = |pl: &wgpu::PipelineLayout, e: &str| {
            d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(e), layout: Some(pl), module: &sm, entry_point: Some(e), compilation_options: Default::default(), cache: None })
        };
        // generation
        let (gbgl, gpl) = lay(&[bgl_entry(0, cs, uni_ty()), bgl_entry(1, cs, buf_ty(true)), bgl_entry(2, cs, buf_ty(false)), bgl_entry(3, cs, buf_ty(false))]);
        let gen_p = cpipe(&gpl, "gen");
        let gen_bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &gbgl,
            entries: &[be(0, ubuf.as_entire_binding()), be(1, tab.as_entire_binding()), be(2, args.as_entire_binding()), be(3, recs.as_entire_binding())],
        });
        // textures
        let tex = |label: &str, fmt: wgpu::TextureFormat, size: (u32, u32), samples: u32, usage: wgpu::TextureUsages| {
            d.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format: fmt,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        };
        use wgpu::TextureFormat as F;
        use wgpu::TextureUsages as TU;
        let msaa = tex("msaa", F::Rgba16Float, (w, h), 4, TU::RENDER_ATTACHMENT);
        let resolve = tex("resolve", F::Rgba16Float, (w, h), 1, TU::RENDER_ATTACHMENT | TU::TEXTURE_BINDING);
        let depth = tex("depth", F::Depth32Float, (w, h), 4, TU::RENDER_ATTACHMENT);
        let smt = tex("shadowmap", F::Depth32Float, (smres(), smres()), 1, TU::RENDER_ATTACHMENT | TU::TEXTURE_BINDING);
        let ldr = tex("ldr", F::Rgba8Unorm, (w, h), 1, TU::STORAGE_BINDING | TU::COPY_SRC);
        let v = |t: &wgpu::Texture| t.create_view(&Default::default());
        let (msaa_v, resolve_v, depth_v, sm_v, ldr_v) = (v(&msaa), v(&resolve), v(&depth), v(&smt), v(&ldr));
        let cmp = d.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        // blade + ground pipelines (with shadow map), shadow pipeline (without)
        let tex_depth = wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let (rbgl, rpl) = lay(&[
            bgl_entry(0, vf, uni_ty()),
            bgl_entry(1, vf, buf_ty(true)),
            bgl_entry(10, vf, buf_ty(true)),
            bgl_entry(11, vf, uni_ty()),
            bgl_entry(4, vf, tex_depth),
            bgl_entry(5, vf, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
        ]);
        let (sbgl, spl) = lay(&[bgl_entry(0, vf, uni_ty()), bgl_entry(10, vf, buf_ty(true)), bgl_entry(11, vf, uni_ty())]);
        let mut bkbufs = vec![];
        let mut base = 0u32;
        for b in 0..5 {
            let bb = g.buffer(16, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST);
            g.queue.write_buffer(&bb, 0, bytemuck::cast_slice(&[nseg()[b], caps()[b], base, b as u32]));
            base += caps()[b];
            bkbufs.push(bb);
        }
        let blade_bgs: Vec<_> = (0..4)
            .map(|b| {
                d.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: None,
                    layout: &rbgl,
                    entries: &[
                        be(0, ubuf.as_entire_binding()),
                        be(1, tab.as_entire_binding()),
                        be(10, recs.as_entire_binding()),
                        be(11, bkbufs[b].as_entire_binding()),
                        be(4, wgpu::BindingResource::TextureView(&sm_v)),
                        be(5, wgpu::BindingResource::Sampler(&cmp)),
                    ],
                })
            })
            .collect();
        let shadow_bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &sbgl,
            entries: &[be(0, ubuf.as_entire_binding()), be(10, recs.as_entire_binding()), be(11, bkbufs[4].as_entire_binding())],
        });
        let ms = wgpu::MultisampleState { count: 4, mask: !0, alpha_to_coverage_enabled: false };
        let rp = |vs: &str, fs: &str, topo: wgpu::PrimitiveTopology| {
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&rpl),
                vertex: wgpu::VertexState { module: &sm, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[] },
                primitive: wgpu::PrimitiveState { topology: topo, cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: F::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Greater),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: ms,
                fragment: Some(wgpu::FragmentState { module: &sm, entry_point: Some(fs), compilation_options: Default::default(), targets: &[Some(F::Rgba16Float.into())] }),
                multiview_mask: None,
                cache: None,
            })
        };
        let blade = rp("vs_blade", "fs_blade", wgpu::PrimitiveTopology::TriangleStrip);
        let splat = if g.swr {
            let sb = g.buffer((w * h * 32) as u64, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST);
            let (xbgl, xpl) = lay(&[bgl_entry(0, cs, uni_ty()), bgl_entry(1, cs, buf_ty(true)), bgl_entry(10, cs, buf_ty(true)), bgl_entry(14, cs, buf_ty(true)), bgl_entry(16, cs, buf_ty(false))]);
            let xp = cpipe(&xpl, "spl");
            let xpa = cpipe(&xpl, "spl_a");
            let xbg = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &xbgl,
                entries: &[be(0, ubuf.as_entire_binding()), be(1, tab.as_entire_binding()), be(10, recs.as_entire_binding()), be(14, args.as_entire_binding()), be(16, sb.as_entire_binding())],
            });
            let (vbgl, vpl) = lay(&[bgl_entry(0, vf, uni_ty()), bgl_entry(17, vf, buf_ty(true))]);
            let blend = wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add };
            let vp = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("fs_spl"),
                layout: Some(&vpl),
                vertex: wgpu::VertexState { module: &sm, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: F::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Greater),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: ms,
                fragment: Some(wgpu::FragmentState {
                    module: &sm,
                    entry_point: Some("fs_spl"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format: F::Rgba16Float, blend: Some(wgpu::BlendState { color: blend, alpha: blend }), write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            });
            let vbg = d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &vbgl, entries: &[be(0, ubuf.as_entire_binding()), be(17, sb.as_entire_binding())] });
            Some((sb, xp, xbg, vp, vbg, xpa))
        } else {
            None
        };
        let swr = if g.swr {
            let vis = g.buffer((w * h * 8) as u64, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST);
            let (xbgl, xpl) = lay(&[bgl_entry(0, cs, uni_ty()), bgl_entry(10, cs, buf_ty(true)), bgl_entry(13, cs, buf_ty(false)), bgl_entry(14, cs, buf_ty(true))]);
            let xp = cpipe(&xpl, "swr");
            let xbg = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &xbgl,
                entries: &[be(0, ubuf.as_entire_binding()), be(10, recs.as_entire_binding()), be(13, vis.as_entire_binding()), be(14, args.as_entire_binding())],
            });
            let (vbgl, vpl) = lay(&[
                bgl_entry(0, vf, uni_ty()),
                bgl_entry(1, vf, buf_ty(true)),
                bgl_entry(10, vf, buf_ty(true)),
                bgl_entry(4, vf, tex_depth),
                bgl_entry(5, vf, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison)),
                bgl_entry(15, vf, buf_ty(true)),
            ]);
            let vp = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("fs_swr"),
                layout: Some(&vpl),
                vertex: wgpu::VertexState { module: &sm, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
                primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: F::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Greater),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: ms,
                fragment: Some(wgpu::FragmentState { module: &sm, entry_point: Some("fs_swr"), compilation_options: Default::default(), targets: &[Some(F::Rgba16Float.into())] }),
                multiview_mask: None,
                cache: None,
            });
            let vbg = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &vbgl,
                entries: &[
                    be(0, ubuf.as_entire_binding()),
                    be(1, tab.as_entire_binding()),
                    be(10, recs.as_entire_binding()),
                    be(4, wgpu::BindingResource::TextureView(&sm_v)),
                    be(5, wgpu::BindingResource::Sampler(&cmp)),
                    be(15, vis.as_entire_binding()),
                ],
            });
            Some((vis, xp, xbg, vp, vbg))
        } else {
            None
        };
        let ground = rp("vs_full", "fs_ground", wgpu::PrimitiveTopology::TriangleList);
        let shadow = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow"),
            layout: Some(&spl),
            vertex: wgpu::VertexState { module: &sm, entry_point: Some("vs_shadow"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: F::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState { constant: 2, slope_scale: 1.5, clamp: 0.0 },
            }),
            multisample: Default::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        });
        // composite
        let (cbgl, cpl) = lay(&[
            bgl_entry(0, cs, uni_ty()),
            bgl_entry(1, cs, buf_ty(true)),
            bgl_entry(6, cs, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
            bgl_entry(7, cs, buf_ty(false)),
            bgl_entry(8, cs, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: F::Rgba8Unorm, view_dimension: wgpu::TextureViewDimension::D2 }),
            bgl_entry(12, cs, buf_ty(false)),
        ]);
        let comp = cpipe(&cpl, "composite");
        let glut_p = cpipe(&cpl, "glut_build");
        let glut = g.buffer((2 * NB * NL * 16 * 32 * 16) as u64, wgpu::BufferUsages::STORAGE); // [Gamma, G], [seen-face n_z]
        let lin = g.buffer((w * h * 16) as u64, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
        let comp_bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &cbgl,
            entries: &[
                be(0, ubuf.as_entire_binding()),
                be(1, tab.as_entire_binding()),
                be(6, wgpu::BindingResource::TextureView(&resolve_v)),
                be(7, lin.as_entire_binding()),
                be(8, wgpu::BindingResource::TextureView(&ldr_v)),
                be(12, glut.as_entire_binding()),
            ],
        });
        let (hbgl, hpl) = lay(&[bgl_entry(0, cs, uni_ty()), bgl_entry(9, cs, buf_ty(false))]);
        let heat = cpipe(&hpl, "heat");
        let hbuf = g.buffer(65536 * 4, wgpu::BufferUsages::STORAGE);
        let heat_ubuf = g.buffer(std::mem::size_of::<Uni>() as u64, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST);
        let heat_bg = d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &hbgl, entries: &[be(0, heat_ubuf.as_entire_binding()), be(9, hbuf.as_entire_binding())] });
        // heater uniform lives in its own buffer: ctl.w = iterations
        let nq = 8 * MAXREP + 2;
        let qs = d.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: nq });
        let ts_resolve = g.buffer(8 * nq as u64, wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC);
        let ts_read = g.buffer(8 * nq as u64, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let args_read = g.buffer(80, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let lin_read = g.buffer((w * h * 16) as u64, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let ldr_read = g.buffer(((w * 4).div_ceil(256) * 256 * h) as u64, wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
        let e = Engine {
            w,
            h,
            ubuf,
            tab,
            args,
            args_init,
            gen_p,
            gen_bg,
            blade,
            blade_bgs,
            shadow,
            shadow_bg,
            ground,
            comp,
            comp_bg,
            glut_p,
            heat,
            heat_bg,
            msaa_v,
            resolve_v,
            depth_v,
            sm_v,
            lin,
            ldr,
            qs,
            ts_resolve,
            ts_read,
            args_read,
            lin_read,
            ldr_read,
            heat_iters: std::cell::Cell::new(2000),
            heat_ms: 3.0,
            swr,
            spl: splat,
        };
        HEAT_UBUF.with(|c| *c.borrow_mut() = Some(heat_ubuf));
        e
    }
    fn set_tab(&self, g: &Gpu, t: &[f32]) {
        g.queue.write_buffer(&self.tab, 0, bytemuck::cast_slice(t));
    }
    /// One frame: optional heater, then `reps` x [gen, shadow, main, composite].
    /// Returns per-rep ms [gen, shadow, main, composite, span], blade counts, linear image, ldr image.
    fn frame(&self, g: &Gpu, u: &Uni, reps: u32, heat: bool, capture: bool) -> (Vec<[f64; 5]>, [u32; 5], Option<Vec<f32>>, Option<Vec<u8>>) {
        g.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(u));
        let reps = reps.min(MAXREP);
        let hq = 8 * MAXREP;
        let mut hu = *u;
        hu.ctl[3] = self.heat_iters.get();
        HEAT_UBUF.with(|c| g.queue.write_buffer(c.borrow().as_ref().unwrap(), 0, bytemuck::bytes_of(&hu)));
        let mut enc = g.device.create_command_encoder(&Default::default());
        if heat {
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("heat"),
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites { query_set: &self.qs, beginning_of_pass_write_index: Some(hq), end_of_pass_write_index: Some(hq + 1) }),
            });
            cp.set_pipeline(&self.heat);
            cp.set_bind_group(0, &self.heat_bg, &[]);
            cp.dispatch_workgroups(256, 1, 1);
        }
        let e0 = u.ctl[0] & F_E0 != 0;
        let sm = u.ctl[0] & F_SM != 0;
        let mut groups = 0u32;
        for l in &u.lvl {
            if l[3] != 0 {
                groups += (l[2] * l[2]) as u32;
            }
        }
        let spl = self.spl.as_ref().map(|x| (&x.0, &x.1, &x.2, &x.3, &x.4, Some(&x.5)));
        let swr0 = self.swr.as_ref().map(|x| (&x.0, &x.1, &x.2, &x.3, &x.4, None));
        let swr = if u.ctl[3] & 512 != 0 && e0 { spl } else if u.ctl[3] & 64 != 0 && e0 { swr0 } else { None };
        let spl2 = u.ctl[3] & 512 != 0;
        for r in 0..reps {
            let q = 8 * r;
            enc.copy_buffer_to_buffer(&self.args_init, 0, &self.args, 0, 80);
            if let Some(x) = swr {
                enc.clear_buffer(x.0, 0, None);
            }
            {
                let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("gen"),
                    timestamp_writes: Some(wgpu::ComputePassTimestampWrites { query_set: &self.qs, beginning_of_pass_write_index: Some(q), end_of_pass_write_index: Some(q + 1) }),
                });
                if e0 && groups > 0 {
                    cp.set_pipeline(&self.gen_p);
                    cp.set_bind_group(0, &self.gen_bg, &[]);
                    cp.dispatch_workgroups(groups.min(65535), groups.div_ceil(65535), 1);
                }
                if let Some(x) = swr {
                    if let (true, Some(pa)) = (spl2, x.5) {
                        cp.set_pipeline(pa);
                        cp.set_bind_group(0, x.2, &[]);
                        cp.dispatch_workgroups(4096, 1, 1);
                    }
                    cp.set_pipeline(x.1);
                    cp.set_bind_group(0, x.2, &[]);
                    cp.dispatch_workgroups(4096, 1, 1);
                }
            }
            {
                let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("shadow"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.sm_v,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: Some(wgpu::RenderPassTimestampWrites { query_set: &self.qs, beginning_of_pass_write_index: Some(q + 2), end_of_pass_write_index: Some(q + 3) }),
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                if e0 && sm {
                    rp.set_pipeline(&self.shadow);
                    rp.set_bind_group(0, &self.shadow_bg, &[]);
                    rp.draw_indirect(&self.args, 64);
                }
            }
            {
                let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("main"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.msaa_v,
                        depth_slice: None,
                        resolve_target: Some(&self.resolve_v),
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Discard },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.depth_v,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Discard }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: Some(wgpu::RenderPassTimestampWrites { query_set: &self.qs, beginning_of_pass_write_index: Some(q + 4), end_of_pass_write_index: Some(q + 5) }),
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                if e0 {
                    rp.set_pipeline(&self.ground);
                    rp.set_bind_group(0, &self.blade_bgs[0], &[]);
                    rp.draw(0..3, 0..1);
                    if let Some(x) = swr {
                        rp.set_pipeline(x.3);
                        rp.set_bind_group(0, x.4, &[]);
                        rp.draw(0..3, 0..1);
                    }
                    rp.set_pipeline(&self.blade);
                    for b in (if swr.is_some() { 1 } else { 0 })..4 {
                        rp.set_bind_group(0, &self.blade_bgs[b], &[]);
                        rp.draw_indirect(&self.args, 16 * b as u64);
                    }
                }
            }
            {
                let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("composite"),
                    timestamp_writes: Some(wgpu::ComputePassTimestampWrites { query_set: &self.qs, beginning_of_pass_write_index: Some(q + 6), end_of_pass_write_index: Some(q + 7) }),
                });
                cp.set_bind_group(0, &self.comp_bg, &[]);
                cp.set_pipeline(&self.glut_p);
                cp.dispatch_workgroups(((NB * NL * 16 * 32) as u32).div_ceil(64), 1, 1);
                cp.set_pipeline(&self.comp);
                cp.dispatch_workgroups(self.w.div_ceil(8), self.h.div_ceil(8), 1);
            }
        }
        let nq = 8 * MAXREP + 2;
        enc.resolve_query_set(&self.qs, 0..nq, &self.ts_resolve, 0);
        enc.copy_buffer_to_buffer(&self.ts_resolve, 0, &self.ts_read, 0, 8 * nq as u64);
        enc.copy_buffer_to_buffer(&self.args, 0, &self.args_read, 0, 80);
        if capture {
            enc.copy_buffer_to_buffer(&self.lin, 0, &self.lin_read, 0, (self.w * self.h * 16) as u64);
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo { texture: &self.ldr, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyBufferInfo { buffer: &self.ldr_read, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some((self.w * 4).div_ceil(256) * 256), rows_per_image: None } },
                wgpu::Extent3d { width: self.w, height: self.h, depth_or_array_layers: 1 },
            );
        }
        g.queue.submit([enc.finish()]);
        self.ts_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.args_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        if capture {
            self.lin_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            self.ldr_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        }
        g.wait();
        let ticks: Vec<u64> = bytemuck::cast_slice::<u8, u64>(&self.ts_read.slice(..).get_mapped_range().unwrap()).to_vec();
        self.ts_read.unmap();
        let a: Vec<u32> = bytemuck::cast_slice::<u8, u32>(&self.args_read.slice(..).get_mapped_range().unwrap()).to_vec();
        self.args_read.unmap();
        let counts = [a[1], a[5], a[9], a[13], a[17]];
        let ms = |x: u64, y: u64| y.saturating_sub(x) as f64 * g.ts_period / 1e6;
        if heat && self.heat_ms > 0.0 {
            let hm = ms(ticks[hq as usize], ticks[hq as usize + 1]).max(0.01);
            let k = (self.heat_ms / hm).clamp(0.5, 2.0);
            self.heat_iters.set(((self.heat_iters.get() as f64 * k) as u32).clamp(16, 400_000));
        }
        let times = (0..reps as usize)
            .map(|r| {
                let b = 8 * r;
                [ms(ticks[b], ticks[b + 1]), ms(ticks[b + 2], ticks[b + 3]), ms(ticks[b + 4], ticks[b + 5]), ms(ticks[b + 6], ticks[b + 7]), ms(ticks[b], ticks[b + 7])]
            })
            .collect();
        let (mut lin, mut ldr) = (None, None);
        if capture {
            let raw: Vec<f32> = bytemuck::cast_slice::<u8, f32>(&self.lin_read.slice(..).get_mapped_range().unwrap()).to_vec();
            self.lin_read.unmap();
            lin = Some(raw.chunks(4).flat_map(|c| [c[0], c[1], c[2]]).collect());
            let bpr = ((self.w * 4).div_ceil(256) * 256) as usize;
            let raw = self.ldr_read.slice(..).get_mapped_range().unwrap().to_vec();
            ldr = Some(raw.chunks(bpr).flat_map(|r| r[..self.w as usize * 4].to_vec()).collect());
            self.ldr_read.unmap();
        }
        (times, counts, lin, ldr)
    }
}
thread_local! { static SWR_OK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
thread_local! { static SG_OK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
thread_local! { static HEAT_UBUF: std::cell::RefCell<Option<wgpu::Buffer>> = const { std::cell::RefCell::new(None) }; }

// ---- output helpers -------------------------------------------------------------------------------
fn save_ldr(path: &std::path::Path, rgba: &[u8], w: u32, h: u32) {
    let img = image::RgbaImage::from_raw(w, h, rgba.to_vec()).unwrap();
    image::DynamicImage::ImageRgba8(img).to_rgb8().save(path).unwrap();
}
fn tonemap(lin: &[f32], exposure: f64) -> Vec<u8> {
    let f = |x: f64| -> u8 {
        let x = x * exposure;
        let a = ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0);
        let s = if a <= 0.0031308 { 12.92 * a } else { 1.055 * a.powf(1.0 / 2.4) - 0.055 };
        (s * 255.0 + 0.5) as u8
    };
    lin.chunks(3).flat_map(|c| [f(c[0] as f64), f(c[1] as f64), f(c[2] as f64), 255]).collect()
}
fn save_raw(path: &std::path::Path, lin: &[f32]) {
    std::fs::write(path, bytemuck::cast_slice(lin)).unwrap();
}

struct Args {
    v: Vec<String>,
}
impl Args {
    fn has(&self, f: &str) -> bool {
        self.v.iter().any(|a| a == f)
    }
    fn get<T: std::str::FromStr>(&self, f: &str, d: T) -> T {
        self.v.iter().position(|a| a == f).and_then(|i| self.v.get(i + 1)).and_then(|s| s.parse().ok()).unwrap_or(d)
    }
    fn gets(&self, f: &str, d: &str) -> String {
        self.v.iter().position(|a| a == f).and_then(|i| self.v.get(i + 1)).cloned().unwrap_or(d.to_string())
    }
}
fn opts_from(a: &Args) -> Opts {
    let mut o = Opts::default();
    o.wmin = a.get("--wmin", o.wmin);
    o.l0 = a.get("--l0", o.l0);
    o.l1 = a.get("--l1", o.l1);
    o.opt = a.get("--opt", o.opt);
    if a.has("--nosm") {
        o.flags &= !F_SM;
    }
    if a.has("--nohot") {
        o.flags |= F_NOHOT;
    }
    if a.has("--only0") {
        o.flags |= F_ONLY0;
    }
    if a.has("--only1") {
        o.flags |= F_ONLY1;
    }
    if a.has("--noms") {
        o.flags |= 64;
    }
    o
}
fn res_from(a: &Args, quick: bool) -> (u32, u32) {
    let r = a.gets("--res", if quick { "960x540" } else { "1920x1080" });
    let (x, y) = r.split_once('x').unwrap();
    (x.parse().unwrap(), y.parse().unwrap())
}
const FOV_CAM: f64 = 60.0;
const FOV_EYE: f64 = 18.0; // 1 arcmin per pixel at 1080 rows

pub const LADDER: [f64; 7] = [10000.0, 2000.0, 300.0, 50.0, 5.0, 0.5, 0.1];

fn main() {
    let a = Args { v: std::env::args().skip(1).collect() };
    let mode = a.v.first().cloned().unwrap_or_default();
    let quick = a.has("--quick");
    let g = gpu();
    let tr = Tracer::new(&g);
    if mode == "structure" {
        measure_structure(&g, &tr, quick);
        return;
    }
    let st = load_structure();
    eprintln!("structure: LAI(density 1) {:.3}, hotspot l {:.2} mm", st.lai1, st.hot_l * 1e3);
    let od = out_dir();
    let (w, h) = res_from(&a, quick);
    let o = opts_from(&a);
    let sc = scene_args(&a, &a.gets("--sun", "a"));
    let tabv = tab_for(&st, &sc);
    tr.set_tab(&g, &tabv);
    let hero0 = tr.pick(&g, &sc, 0.0, 0);
    eprintln!("hero blade id {:08x} root ({:.3}, {:.3}) tip height {:.3} m", hero0.id, hero0.root.x, hero0.root.y, hero0.q2[1]);
    let fov = if a.has("--eye") { FOV_EYE } else { FOV_CAM };
    let obs = if a.has("--eye") { "eye" } else { "cam" };
    match mode.as_str() {
        "sunlit" => {
            let n: u32 = a.get("--n", if quick { 32768 } else { 262144 });
            let (_, rows) = measure_sunlit(&g, &tr, &tabv, n);
            std::fs::write(od.join("sunlit.json"), serde_json::to_string(&rows).unwrap()).unwrap();
        }
        "still" => {
            let dist: f64 = a.v.get(1).and_then(|s| s.parse().ok()).unwrap_or(50.0);
            let t: f64 = a.get("--t", 0.0);
            let eng = Engine::new(&g, w, h);
            eng.set_tab(&g, &tabv);
            let hero = tr.pick(&g, &sc, t, hero0.id);
            let cam = path_cam(dist, &hero, fov);
            let u = make_uni(&sc, &cam, cam.pos, t, w, h, &o);
            let (times, counts, lin, ldr) = eng.frame(&g, &u, 2, true, true);
            eprintln!("still D={dist} m: ms {:?} blades {:?}", times.last().unwrap(), counts);
            let tag = a.gets("--tag", &format!("still-{}-{obs}-{dist}", sc.name));
            save_ldr(&od.join(format!("{tag}.png")), &ldr.unwrap(), w, h);
            save_raw(&od.join(format!("{tag}.f32")), &lin.unwrap());
            if a.has("--ref") {
                let spp: u32 = a.get("--spp", 64);
                let scale: u32 = a.get("--scale", 2);
                let (img, rw, rh, secs) = tr.reference(&g, &u, spp, scale);
                eprintln!("reference {rw}x{rh} {spp} spp in {secs:.1} s");
                save_ldr(&od.join(format!("{tag}-ref.png")), &tonemap(&img, sc.exposure), rw, rh);
                save_raw(&od.join(format!("{tag}-ref.f32")), &img);
            }
        }
        "ladder" => ladder(&g, &tr, &st, &a, quick),
        "bench" => bench(&g, &tr, &st, &a, quick),
        "pop" => pop(&g, &tr, &st, &a, quick),
        "shimmer" => shimmer(&g, &tr, &st, &a, quick),
        "wind" => wind(&g, &tr, &st, &a, quick),
        _ => eprintln!("unknown mode; see the header of src/main.rs"),
    }
}

fn meta(path: &std::path::Path, v: serde_json::Value) {
    std::fs::write(path, serde_json::to_string_pretty(&v).unwrap()).unwrap();
}
fn cam_json(c: &Cam, w: u32, h: u32) -> serde_json::Value {
    serde_json::json!({"pos": [c.pos.x, c.pos.y, c.pos.z], "fwd": [c.fwd.x, c.fwd.y, c.fwd.z], "right": [c.right.x, c.right.y, c.right.z], "up": [c.up.x, c.up.y, c.up.z], "fov": c.fov_deg, "w": w, "h": h})
}

/// Engine and brute-force reference at each ladder distance, both suns, both observers.
/// Resumable: engine images are rendered once (or with --eng), the reference accumulates across calls
/// with at most --budget seconds of GPU work per call (keep each gpu-lock hold short; see ladder.sh).
/// Prints "LADDER MORE" if any reference is still below its sample target.
fn ladder(g: &Gpu, tr: &Tracer, st: &Structure, a: &Args, quick: bool) {
    let od = out_dir().join("ladder");
    std::fs::create_dir_all(&od).unwrap();
    let (w, h) = res_from(a, quick);
    let o = opts_from(a);
    let spp: u32 = a.get("--spp", if quick { 16 } else { 128 });
    let scale: u32 = a.get("--scale", 2);
    let budget: f64 = a.get("--budget", 200.0);
    let refmax: f64 = a.get("--refmax", 0.0);
    let suns = a.gets("--suns", "a,b");
    let obsl = a.gets("--obs", "cam,eye");
    let dists: Vec<f64> = a.gets("--dists", "").split(',').filter_map(|s| s.parse().ok()).collect();
    let dists = if dists.is_empty() { LADDER.to_vec() } else { dists };
    let t = 1.0;
    let t_start = std::time::Instant::now();
    let mut eng: Option<Engine> = None;
    let mut more = false;
    for sn in suns.split(',') {
        let sc = scene_args(a, sn);
        let tabv = tab_for(st, &sc);
        tr.set_tab(g, &tabv);
        let hero0 = tr.pick(g, &sc, 0.0, 0);
        let hero = tr.pick(g, &sc, t, hero0.id);
        for ob in obsl.split(',') {
            let fov = if ob == "eye" { FOV_EYE } else { FOV_CAM };
            for &dist in &dists {
                let cam = path_cam(dist, &hero, fov);
                let tag = format!("{sn}-{ob}-{dist}");
                let jp = od.join(format!("{tag}.json"));
                let mut info: serde_json::Map<String, serde_json::Value> =
                    std::fs::read(&jp).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
                if a.has("--eng") || !od.join(format!("{tag}-eng.f32")).exists() {
                    if eng.is_none() {
                        eng = Some(Engine::new(g, w, h));
                    }
                    let e = eng.as_ref().unwrap();
                    e.set_tab(g, &tabv);
                    let mut o0 = o;
                    o0.flags |= F_ONLY0;
                    let mut o1 = o;
                    o1.flags |= F_ONLY1;
                    for (vn, vo) in [("eng", o), ("e0", o0), ("e1", o1)] {
                        let u = make_uni(&sc, &cam, cam.pos, t, w, h, &vo);
                        if vn == "e0" && u.ctl[0] & F_E0 == 0 {
                            continue;
                        }
                        let (times, counts, lin, ldr) = e.frame(g, &u, 1, false, true);
                        save_ldr(&od.join(format!("{tag}-{vn}.png")), &ldr.unwrap(), w, h);
                        save_raw(&od.join(format!("{tag}-{vn}.f32")), &lin.unwrap());
                        info.insert(format!("{vn}_blades"), serde_json::json!(counts));
                        info.insert(format!("{vn}_ms_unlocked"), serde_json::json!(times[0]));
                    }
                }
                let mut u = make_uni(&sc, &cam, cam.pos, t, w, h, &o);
                u.ovr[2] = refmax as f32;
                let sp = if dist >= 1000.0 { spp * 2 } else { spp };
                let ap = od.join(format!("{tag}-refacc.f32"));
                let prev: Option<Vec<f32>> = std::fs::read(&ap).ok().map(|b| bytemuck::cast_slice(&b).to_vec());
                let have = if prev.is_some() { info.get("ref_done").and_then(|v| v.as_u64()).map(|v| v as u32).unwrap_or_else(|| prev.as_ref().unwrap()[3] as u32) } else { 0 };
                let cur: Option<(u32, u32)> = info.get("ref_cursor").and_then(|v| v.as_array()).map(|a| (a[0].as_u64().unwrap() as u32, a[1].as_u64().unwrap() as u32));
                let cur = if prev.is_some() { cur } else { None };
                let left = budget - t_start.elapsed().as_secs_f64();
                if (have < sp || cur.is_some()) && left > 5.0 {
                    let (img, rw, rh, secs, raw, done, cur2) = tr.reference_acc(g, &u, sp, scale, prev.as_deref(), left, have, cur);
                    info.insert("ref_done".into(), serde_json::json!(done));
                    info.insert("ref_cursor".into(), match cur2 { Some((y, c)) => serde_json::json!([y, c]), None => serde_json::Value::Null });
                    std::fs::write(&ap, bytemuck::cast_slice(&raw)).unwrap();
                    save_ldr(&od.join(format!("{tag}-ref.png")), &tonemap(&img, sc.exposure), rw, rh);
                    save_raw(&od.join(format!("{tag}-ref.f32")), &img);
                    let s0 = info.get("ref_seconds").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    info.insert("ref_w".into(), serde_json::json!(rw));
                    info.insert("ref_h".into(), serde_json::json!(rh));
                    info.insert("ref_spp".into(), serde_json::json!(done));
                    info.insert("ref_seconds".into(), serde_json::json!(s0 + secs));
                    eprintln!("ladder {tag}: reference {rw}x{rh} {done}/{sp} spp (+{secs:.1} s)");
                }
                let have = info.get("ref_done").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                if have < sp || info.get("ref_cursor").is_some_and(|v| !v.is_null()) {
                    more = true;
                }
                info.insert("ref_target_spp".into(), serde_json::json!(sp));
                info.insert("cam".into(), cam_json(&cam, w, h));
                info.insert("dist".into(), serde_json::json!(dist));
                info.insert("sun".into(), serde_json::json!([sc.sun.x, sc.sun.y, sc.sun.z]));
                info.insert("esun".into(), serde_json::json!(sc.esun));
                info.insert("esky".into(), serde_json::json!(sc.esky));
                info.insert("exposure".into(), serde_json::json!(sc.exposure));
                info.insert("d0".into(), serde_json::json!(u.lod[0]));
                meta(&jp, serde_json::Value::Object(info));
            }
        }
    }
    println!("{}", if more { "LADDER MORE" } else { "LADDER DONE" });
}

fn path_frames(n: usize) -> Vec<(f64, f64)> {
    // (distance, time): log approach 10 km -> 0.1 m, 60 fps time base
    (0..n).map(|i| (10f64.powf(4.0 - 5.0 * i as f64 / (n - 1) as f64), i as f64 / 60.0)).collect()
}

fn bench(g: &Gpu, tr: &Tracer, st: &Structure, a: &Args, quick: bool) {
    let od = out_dir();
    let (w, h) = res_from(a, quick);
    let o = opts_from(a);
    let sc = scene_args(&a, &a.gets("--sun", "a"));
    let tabv = tab_for(st, &sc);
    tr.set_tab(g, &tabv);
    let eng = Engine::new(g, w, h);
    eng.set_tab(g, &tabv);
    let fov = if a.has("--eye") { FOV_EYE } else { FOV_CAM };
    let n: usize = a.get("--frames", if quick { 300 } else { 1200 });
    let tag = a.gets("--tag", "base");
    let hero0 = tr.pick(g, &sc, 0.0, 0);
    let mut f = std::fs::File::create(od.join(format!("bench-{tag}.jsonl"))).unwrap();
    let t0 = std::time::SystemTime::now();
    // warm-up: at least 4 s of heavy frames (blade band, heater on) so the GPU reaches its full clock before
    // timing starts (S13's 30 light frames, about 0.3 s, left whole runs at 780 MHz under heavy CPU load)
    // then keep warming (up to 30 s) until nvidia-smi reports at least 90% of the maximum graphics clock: runs on
    // 2026-12-11 still sat at 210 to 780 MHz after 4 s of load
    let clk = || -> Option<(f64, f64)> {
        let o = std::process::Command::new("nvidia-smi").args(["--query-gpu=clocks.gr,clocks.max.gr", "--format=csv,noheader,nounits"]).output().ok()?;
        let t = String::from_utf8_lossy(&o.stdout);
        let mut it = t.lines().next()?.split(',').map(|x| x.trim().parse::<f64>().ok());
        Some((it.next()??, it.next()??))
    };
    let tw = std::time::Instant::now();
    let mut tc = 0.0;
    loop {
        let cam = path_cam(50.0, &hero0, fov);
        let u = make_uni(&sc, &cam, cam.pos, 0.0, w, h, &o);
        eng.frame(g, &u, 2, true, false);
        let t = tw.elapsed().as_secs_f64();
        if t >= 4.0 && t - tc >= 0.5 {
            tc = t;
            let c = clk();
            if t >= 30.0 || c.is_none_or(|(c, m)| c >= 0.9 * m.min(2850.0)) {
                eprintln!("warm-up {t:.1} s, clock {:?}", c);
                break;
            }
        }
    }
    for (i, &(dist, t)) in path_frames(n).iter().enumerate() {
        let hero = if dist < 2.0 { tr.pick(g, &sc, t, hero0.id) } else { hero0 };
        let cam = path_cam(dist, &hero, fov);
        let u = make_uni(&sc, &cam, cam.pos, t, w, h, &o);
        let (times, counts, _, _) = eng.frame(g, &u, 2, true, false);
        let best = times.iter().skip(1).fold([f64::MAX; 5], |m, x| [0, 1, 2, 3, 4].map(|k| m[k].min(x[k])));
        let wall = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() * 1e3;
        writeln!(
            f,
            "{}",
            serde_json::json!({"frame": i, "dist": dist, "band": band_of(dist), "wall_ms": wall, "gen": best[0], "shadow": best[1], "main": best[2], "comp": best[3], "total": best[0] + best[1] + best[2] + best[3], "span": best[4], "blades": counts, "flags": u.ctl[0]})
        )
        .unwrap();
        if i % 100 == 0 {
            eprintln!("{tag} frame {i} D {dist:.2} m: {:.3} ms (gen {:.3} sh {:.3} main {:.3} comp {:.3}) blades {:?}", best[0] + best[1] + best[2] + best[3], best[0], best[1], best[2], best[3], counts);
        }
    }
    eprintln!("{tag}: {} frames in {:.1} s", n, t0.elapsed().unwrap().as_secs_f64());
}

/// S7 pop: each path frame rendered with this frame's LOD camera (B) and last frame's (A);
/// pop = |Y'(B) - Y'(A)| on meadow pixels; motion baseline = |Y'(B_prev) - Y'(A)|.
fn pop(g: &Gpu, tr: &Tracer, st: &Structure, a: &Args, quick: bool) {
    let od = out_dir();
    let (w, h) = res_from(a, quick);
    let o = opts_from(a);
    let sc = scene_args(&a, &a.gets("--sun", "a"));
    let tabv = tab_for(st, &sc);
    tr.set_tab(g, &tabv);
    let eng = Engine::new(g, w, h);
    eng.set_tab(g, &tabv);
    let fov = if a.has("--eye") { FOV_EYE } else { FOV_CAM };
    let n: usize = a.get("--frames", if quick { 300 } else { 1200 });
    let tag = a.gets("--tag", if a.has("--eye") { "eye" } else { "cam" });
    let hero0 = tr.pick(g, &sc, 0.0, 0);
    let luma = |rgba: &[u8]| -> Vec<f32> { rgba.chunks(4).map(|c| 0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32).collect() };
    let mut f = std::fs::File::create(od.join(format!("pop-{tag}.jsonl"))).unwrap();
    let mut prev_cam: Option<Cam> = None;
    let mut prev_b: Option<Vec<f32>> = None;
    for (i, &(dist, t)) in path_frames(n).iter().enumerate() {
        let hero = if dist < 2.0 { tr.pick(g, &sc, t, hero0.id) } else { hero0 };
        let cam = path_cam(dist, &hero, fov);
        let ub = make_uni(&sc, &cam, cam.pos, t, w, h, &o);
        let (_, _, _, lb) = eng.frame(g, &ub, 1, false, true);
        let yb = luma(&lb.unwrap());
        if let Some(pc) = prev_cam {
            let ua = make_uni(&sc, &cam, pc.pos, t, w, h, &o);
            let (_, _, _, la) = eng.frame(g, &ua, 1, false, true);
            let ya = luma(&la.unwrap());
            let yp = prev_b.as_ref().unwrap();
            let (mut pop, mut big, mut mot) = (0.0f64, 0usize, 0.0f64);
            for k in 0..yb.len() {
                let d = (yb[k] - ya[k]).abs() as f64;
                pop += d;
                if d > 2.0 {
                    big += 1;
                }
                mot += (yp[k] - ya[k]).abs() as f64;
            }
            let np = yb.len() as f64;
            writeln!(f, "{}", serde_json::json!({"frame": i, "dist": dist, "band": band_of(dist), "pop_mean": pop / np, "pop_gt2_frac": big as f64 / np, "motion_mean": mot / np})).unwrap();
        }
        prev_cam = Some(cam);
        prev_b = Some(yb);
        if i % 100 == 0 {
            eprintln!("pop {tag} frame {i}");
        }
    }
}

/// Temporal stability: 16 frames with a sub-pixel lateral camera drift and frozen time; compare the
/// frame-to-frame luma change of 1-sample frames with that of 16x supersampled frames.
fn shimmer(g: &Gpu, tr: &Tracer, st: &Structure, a: &Args, quick: bool) {
    let od = out_dir();
    let (w, h) = res_from(a, quick);
    let o = opts_from(a);
    let sc = scene_args(&a, &a.gets("--sun", "a"));
    let tabv = tab_for(st, &sc);
    tr.set_tab(g, &tabv);
    let eng = Engine::new(g, w, h);
    eng.set_tab(g, &tabv);
    let fov = if a.has("--eye") { FOV_EYE } else { FOV_CAM };
    let hero = tr.pick(g, &sc, 0.0, 0);
    let mut res = vec![];
    let luma = |rgba: &[u8]| -> Vec<f64> { rgba.chunks(4).map(|c| 0.2126 * c[0] as f64 + 0.7152 * c[1] as f64 + 0.0722 * c[2] as f64).collect() };
    let dl: Vec<f64> = a.gets("--dists", "").split(',').filter_map(|s| s.parse().ok()).collect();
    let dl = if dl.is_empty() { LADDER.to_vec() } else { dl };
    for &dist in &dl {
        let base = path_cam(dist, &hero, fov);
        let px = 2.0 * (fov.to_radians() * 0.5).tan() * dist / h as f64; // one pixel at the target, metres
        let render = |shift: f64, ss: u32| -> Vec<f64> {
            let mut accum = vec![0.0f64; (w * h) as usize];
            for s in 0..ss {
                let jx = if ss > 1 { ((s % 4) as f64 + 0.5) / 4.0 - 0.5 } else { 0.0 };
                let jy = if ss > 1 { ((s / 4) as f64 + 0.5) / 4.0 - 0.5 } else { 0.0 };
                let mut c = base;
                c.pos += base.right * (shift + jx) * px + base.up * jy * px;
                let u = make_uni(&sc, &c, c.pos, 0.0, w, h, &o);
                let (_, _, _, l) = eng.frame(g, &u, 1, false, true);
                for (k, y) in luma(&l.unwrap()).into_iter().enumerate() {
                    accum[k] += y / ss as f64;
                }
            }
            accum
        };
        let (mut d1, mut d16, mut p95v) = (0.0, 0.0, vec![]);
        let mut prev1 = render(0.0, 1);
        let mut prev16 = render(0.0, 16);
        let nf = if quick { 4 } else { 8 };
        for fi in 1..=nf {
            let shift = 0.37 * fi as f64;
            let c1 = render(shift, 1);
            let c16 = render(shift, 16);
            let mut ex = vec![];
            for k in 0..c1.len() {
                let a1 = (c1[k] - prev1[k]).abs();
                let a16 = (c16[k] - prev16[k]).abs();
                d1 += a1;
                d16 += a16;
                ex.push((a1 - a16).max(0.0));
            }
            ex.sort_by(|x, y| x.partial_cmp(y).unwrap());
            p95v.push(ex[ex.len() * 95 / 100]);
            prev1 = c1;
            prev16 = c16;
        }
        let npx = (w * h) as f64 * nf as f64;
        let r = serde_json::json!({"dist": dist, "change_1spp": d1 / npx, "change_16spp": d16 / npx, "excess_mean": (d1 - d16) / npx, "excess_p95": p95v.iter().sum::<f64>() / nf as f64});
        eprintln!("shimmer {r}");
        res.push(r);
    }
    // one file per call; chunked runs (one distance per gpu-lock hold) each write their own
    let dtag = if dl.len() == 1 { format!("-{}", dl[0]) } else { String::new() };
    meta(&od.join(format!("shimmer-{}{}{dtag}.json", sc.name, if a.has("--eye") { "-eye" } else { "" })), serde_json::json!(res));
}

/// Gust response at the E0/E1 handoff: block-mean luma time series of E0-only, E1-only and the reference.
fn wind(g: &Gpu, tr: &Tracer, st: &Structure, a: &Args, quick: bool) {
    let od = out_dir();
    let (w, h) = res_from(a, true);
    let o = opts_from(a);
    let sc = scene_args(&a, &a.gets("--sun", "a"));
    let tabv = tab_for(st, &sc);
    tr.set_tab(g, &tabv);
    let eng = Engine::new(g, w, h);
    eng.set_tab(g, &tabv);
    let hero = tr.pick(g, &sc, 0.0, 0);
    let dist: f64 = a.get("--dist", 120.0);
    let cam = path_cam(dist, &hero, FOV_CAM);
    let nfr: usize = a.get("--frames", if quick { 12 } else { 40 });
    let spp: u32 = a.get("--spp", if quick { 4 } else { 16 });
    let mut out = vec![];
    for fi in 0..nfr {
        let t = fi as f64 * 0.1;
        let mut row = serde_json::Map::new();
        for (vn, fl) in [("e0", F_ONLY0), ("e1", F_ONLY1)] {
            let mut oo = o;
            oo.flags |= fl;
            let u = make_uni(&sc, &cam, cam.pos, t, w, h, &oo);
            let (_, _, lin, _) = eng.frame(g, &u, 1, false, true);
            save_raw(&od.join(format!("wind-{vn}-{fi:03}.f32")), &lin.unwrap());
        }
        let u = make_uni(&sc, &cam, cam.pos, t, w, h, &o);
        let (img, rw, rh, _) = tr.reference(g, &u, spp, 2);
        save_raw(&od.join(format!("wind-ref-{fi:03}.f32")), &img);
        row.insert("t".into(), serde_json::json!(t));
        row.insert("ref_w".into(), serde_json::json!(rw));
        row.insert("ref_h".into(), serde_json::json!(rh));
        out.push(serde_json::Value::Object(row));
        eprintln!("wind frame {fi}");
    }
    meta(&od.join("wind.json"), serde_json::json!({"dist": dist, "w": w, "h": h, "frames": out, "cam": cam_json(&cam, w, h), "exposure": sc.exposure}));
}
