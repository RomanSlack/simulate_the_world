//! Spike S10: natural ground (soil, gravel, rocks, crust, litter) from measured
//! soil data, 10 m to 1 mm, one compute ray-march pass. See README.md.
//! Throwaway code.
//!
//! Usage: s10-ground-surface <mode> --site talus|oak|fan [options]
//!   render       one image: --dist D --elev E --spp N --lod L --tail M --flags F --out FILE
//!   descent      10 m -> 1 mm: --frames N --reps R [--quick] [--video] [--contact] --tag NAME
//!   calib        measure per-octave cover, mean albedo and K factors -> out/s10/calib_<site>.json
//!   consistency  1 spp vs supersampled finer-LOD reference along the descent, per tail mode
//!   probe        heights on a grid: --spacing S --n N --foot F --out FILE (f32 little endian)
//!   views        realism views (near, close) for scoring
//! Common: --w W --h H --tail 0|1|2|3 (cut, avg, ndf, full) --flags N --c0 --c1 --seed

use glam::DVec3;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::Write;
use std::path::PathBuf;

/// Vertical field of view (deg); `--fov` overrides (S17 matches the Dive app's 60).
fn fov_y_deg() -> f64 {
    static F: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *F.get_or_init(|| Args::parse().f("fov", 40.0))
}
const OUT: &str = "../../out/s10";

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, Default)]
struct Globals {
    cam_pos: [f32; 4],
    cam_right: [f32; 4],
    cam_up: [f32; 4],
    cam_fwd: [f32; 4],
    sun: [f32; 4],
    sky: [f32; 4],
    res: [f32; 4],
    lod: [f32; 4],
    iflags: [u32; 4],
    imode: [u32; 4],
    matrix: [f32; 4],
    probe: [f32; 4],
    bake: [f32; 4],
    bdim: [u32; 4],
    boff: [[u32; 4]; 4],
    bldim: [[u32; 4]; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, Default)]
struct Oct {
    a: [f32; 4],
    b: [f32; 4],
    c: [f32; 4],
    alb: [f32; 4],
    ksun: [f32; 4],
    kx: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SiteBuf {
    lith: [[f32; 4]; 4],
    lithx: [[f32; 4]; 4],
    leaf: [[f32; 4]; 4],
    terr: [[f32; 4]; 12],
    misc: [f32; 4],
    oct: [Oct; 24],
}

// ------------------------------------------------------------------ args ----
struct Args {
    mode: String,
    kv: HashMap<String, String>,
    flags: Vec<String>,
}
impl Args {
    fn parse() -> Args {
        let a: Vec<String> = std::env::args().skip(1).collect();
        let mode = a.first().cloned().unwrap_or_else(|| "render".into());
        let mut kv = HashMap::new();
        let mut flags = Vec::new();
        let mut i = 1;
        while i < a.len() {
            let k = a[i].trim_start_matches("--").to_string();
            if i + 1 < a.len() && !a[i + 1].starts_with("--") {
                kv.insert(k, a[i + 1].clone());
                i += 2;
            } else {
                flags.push(k);
                i += 1;
            }
        }
        Args { mode, kv, flags }
    }
    fn f(&self, k: &str, d: f64) -> f64 {
        self.kv.get(k).map(|v| v.parse().unwrap()).unwrap_or(d)
    }
    fn u(&self, k: &str, d: u32) -> u32 {
        self.kv.get(k).map(|v| v.parse().unwrap()).unwrap_or(d)
    }
    fn s(&self, k: &str, d: &str) -> String {
        self.kv.get(k).cloned().unwrap_or_else(|| d.to_string())
    }
    fn has(&self, k: &str) -> bool {
        self.flags.iter().any(|f| f == k)
    }
}

// ------------------------------------------------------------------ site ----
struct Site {
    name: String,
    buf: SiteBuf,
    n_oct: u32,
    n_terr: u32,
    slope_tan: f64,
    matrix: [f32; 3],
    exposure: f32,
    sun_dir: DVec3,
    sun_irr: f32,
    sky_irr: f32,
    fbm_amp: f32,
    kinds: Vec<String>,
    target_y: f64,
}

/// Threshold on 0.6 v1 + 0.4 v2 (two smoothstep value noises) giving areal cover c,
/// from the empirical distribution of that sum (deterministic LCG samples).
fn mask_threshold(c: f64) -> f64 {
    if c <= 0.0 {
        return -1.0;
    }
    let mut x: u64 = 0x2545F4914F6CDD1D;
    let mut u = || {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (x >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut v = Vec::with_capacity(100_000);
    for _ in 0..100_000 {
        let mut vn = || {
            let (a, b, cc, d) = (u(), u(), u(), u());
            let (fx, fy) = (u(), u());
            let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
            let top = a + (b - a) * sx;
            let bot = cc + (d - cc) * sx;
            top + (bot - top) * sy
        };
        v.push(0.6 * vn() + 0.4 * vn());
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((c * v.len() as f64) as usize).min(v.len() - 1)]
}

/// Mean sand-grain albedo: 80% quartz/feldspar, 20% lithic, with a humus/clay
/// coating that pulls the grain toward the horizon colour (SAND_COAT).
const SAND_COAT: f64 = 0.0; // 0.7 scored inside noise twice (s01, s11), so off
fn sand_alb(target: [f32; 3]) -> [f64; 3] {
    let mineral = [0.8 * 0.42 + 0.2 * 0.10, 0.8 * 0.38 + 0.2 * 0.09, 0.8 * 0.32 + 0.2 * 0.08];
    std::array::from_fn(|c| mineral[c] * (1.0 - SAND_COAT) + target[c] as f64 * SAND_COAT)
}

fn v3(v: &Value) -> [f32; 3] {
    [v[0].as_f64().unwrap() as f32, v[1].as_f64().unwrap() as f32, v[2].as_f64().unwrap() as f32]
}

fn load_site(name: &str, calib: bool) -> Site {
    let txt = std::fs::read_to_string("sites.json").expect("sites.json (run py/derive_sites.py)");
    let all: Value = serde_json::from_str(&txt).unwrap();
    let s = &all["sites"][name];
    assert!(!s.is_null(), "unknown site {name}");
    let mut buf: SiteBuf = bytemuck::Zeroable::zeroed();
    // lithology
    let lith = s["lith"].as_array().unwrap();
    let mut cum = 0.0;
    for (i, l) in lith.iter().enumerate().take(4) {
        cum += l["p"].as_f64().unwrap();
        let c = v3(&l["rgb"]);
        buf.lith[i] = [c[0], c[1], c[2], cum as f32];
        buf.lithx[i] = [l["speckle"].as_f64().unwrap_or(0.0) as f32, 0.0, 0.0, 0.0];
    }
    let n_lith = lith.len().min(4);
    // rock surface weathering: saturation and value factors on the fresh Munsell colour
    let envf = |k: &str, d: f64| std::env::var(k).ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(d);
    buf.lithx[1][1] = envf("S10_ROCK_SAT", 0.5) as f32;
    buf.lithx[1][2] = envf("S10_ROCK_VAL", 0.8) as f32;
    buf.lithx[1][3] = envf("S10_ROCK_VAR", 0.36) as f32;
    // horizon colour for coated sand grains (shader reads lithx[0].yzw)
    let tg = v3(&s["matrix"]["rgb"]);
    buf.lithx[0][1] = tg[0];
    buf.lithx[0][2] = tg[1];
    buf.lithx[0][3] = tg[2];
    let leaf_default = [[0.12f32, 0.075, 0.04], [0.20, 0.14, 0.08], [0.06, 0.04, 0.025], [0.27, 0.21, 0.13]];
    for i in 0..4 {
        let c = if s["litter"].is_null() { leaf_default[i] } else { v3(&s["litter"]["leaf_rgb"][i]) };
        buf.leaf[i] = [c[0], c[1], c[2], 0.0];
    }
    // terrain octaves from research 05 (band [L, 2L) -> noise lattice period about 1.4 L)
    let rms = s["terrain_rms"].as_object().unwrap();
    let mut bands: Vec<(f64, f64)> = rms.iter().map(|(k, v)| (k.parse::<f64>().unwrap(), v.as_f64().unwrap())).collect();
    bands.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let beta = s["beta_1_4"].as_f64().unwrap();
    let ratio = 2f64.powf(-(beta - 2.0) / 2.0); // RMS ratio per octave
    let r1 = bands.last().unwrap().1;
    bands.push((0.5, r1 * ratio));
    const NOISE_RMS: f64 = 0.22; // RMS of gnoise with unit gradients (checked with the probe spectrum)
    let mut nt = 0;
    // S17: --terr-max L drops terrain octaves with band period above L m (f32 height precision at mm range)
    let terr_max = Args::parse().f("terr-max", 1e9);
    for (l, r) in &bands {
        if nt < 12 && *l <= terr_max {
            buf.terr[nt] = [(*l * 1.41) as f32, (*r / NOISE_RMS) as f32, 0.0, 0.0];
            nt += 1;
        }
    }
    // matrix albedo solved so the fine-earth composite equals the OSD Munsell colour
    let target = v3(&s["matrix"]["rgb"]);
    let octs = s["octaves"].as_array().unwrap();
    let mut kinds = Vec::new();
    let mut ab = [(1.0f64, 0.0f64); 3];
    for o in octs.iter().rev() {
        let k = o["kind"].as_str().unwrap();
        let f = o["f"].as_f64().unwrap();
        if k == "sand" {
            let alb = sand_alb(target);
            for c in 0..3 {
                ab[c] = ((1.0 - f) * ab[c].0, (1.0 - f) * ab[c].1 + f * alb[c]);
            }
        } else if k == "crumb" {
            for c in 0..3 {
                ab[c] = ((1.0 - f) * ab[c].0 + f, (1.0 - f) * ab[c].1);
            }
        }
    }
    let matrix: [f32; 3] = std::array::from_fn(|c| (((target[c] as f64) - ab[c].1) / ab[c].0).max(0.005) as f32);
    let mean_lith: [f32; 3] = std::array::from_fn(|c| {
        let mut prev = 0.0;
        let mut m = 0.0;
        for i in 0..n_lith {
            let l = buf.lith[i];
            let y = 0.2126 * l[0] + 0.7152 * l[1] + 0.0722 * l[2];
            let wc = (y + (l[c] - y) * buf.lithx[1][1]) * buf.lithx[1][2];
            m += wc * (buf.lith[i][3] - prev);
            prev = buf.lith[i][3];
        }
        m
    });
    let mean_leaf: [f32; 3] = std::array::from_fn(|c| (0..4).map(|i| buf.leaf[i][c]).sum::<f32>() / 4.0);
    let n = octs.len().min(24);
    for (i, o) in octs.iter().enumerate().take(n) {
        let d = o["d"].as_f64().unwrap();
        let kind = o["kind"].as_str().unwrap();
        kinds.push(kind.to_string());
        let kid = match kind {
            "rock" => 0,
            "sand" => 1,
            "leaf" => 2,
            "crust" => 3,
            "twig" => 4,
            _ => 5,
        };
        let f = o["f"].as_f64().unwrap().min(0.95);
        let e0 = o["elong"][0].as_f64().unwrap();
        let e1 = o["elong"][1].as_f64().unwrap();
        let em = 0.5 * (e0 + e1);
        let area = match kid {
            2 => 0.668 * em * 0.85,
            4 => em,
            _ => std::f64::consts::FRAC_PI_4 * em * 0.9,
        } * 0.541
            * d
            * d;
        let cell = d;
        let per_cell = -(1.0 - f).ln() / area * cell * cell;
        let slots = (per_cell / 0.95).ceil().clamp(1.0, 4.0);
        let occ = (per_cell / slots).min(1.0);
        let h_ratio = o["h_ratio"].as_f64().unwrap();
        let alb = match kid {
            0 => mean_lith,
            1 => sand_alb(target).map(|x| x as f32),
            2 => mean_leaf,
            3 => [0.028, 0.027, 0.020],
            4 => [0.085, 0.07, 0.055],
            _ => matrix,
        };
        buf.oct[i] = Oct {
            a: [d as f32, cell as f32, occ as f32, f as f32],
            b: [h_ratio as f32, o["angular"].as_f64().unwrap() as f32, o["pe"].as_f64().unwrap() as f32, kid as f32],
            c: [e0 as f32, e1 as f32, o["bury"][0].as_f64().unwrap() as f32, o["bury"][1].as_f64().unwrap() as f32],
            alb: [alb[0], alb[1], alb[2], slots as f32],
            ksun: [1.0; 4],
            kx: [1.0, mask_threshold(o["mask"].as_f64().unwrap_or(0.0)) as f32, (h_ratio * d * 1.4) as f32, 1.0],
        };
    }
    // suffix max of grain heights: early out in height() needs max over finer octaves
    let mut m = 0.0f32;
    for i in (0..n).rev() {
        m = m.max(buf.oct[i].kx[2]);
        buf.oct[i].kx[2] = m;
    }
    let hmax_all = if n > 0 { buf.oct[0].kx[2] } else { 0.0 };
    buf.misc = [s["lichen"].as_f64().unwrap_or(0.0) as f32, n_lith as f32, 0.0, hmax_all];
    let sun = &s["sun"];
    // S16b: S10_SUN="elev,azim" (deg) puts the sun where the fly-in has it
    let (mut el0, mut az0) = (sun["elev_deg"].as_f64().unwrap(), sun["azim_deg"].as_f64().unwrap());
    if let Ok(v) = std::env::var("S10_SUN") {
        let p: Vec<f64> = v.split(',').map(|x| x.trim().parse().unwrap()).collect();
        (el0, az0) = (p[0], p[1]);
    }
    // S17: --sun-el / --sun-az (deg, azimuth from north clockwise) override both
    let args = Args::parse();
    let el = args.f("sun-el", el0).to_radians();
    let az = args.f("sun-az", az0).to_radians();
    let sun_dir = DVec3::new(az.sin() * el.cos(), az.cos() * el.cos(), el.sin());
    let slope_tan = s["slope_deg"].as_f64().unwrap().to_radians().tan();
    // fBm-only alternative: amplitude at 0.25 m continuing research 05 beta(1-4 m)
    let fbm_amp = (r1 * ratio * ratio / NOISE_RMS) as f32;
    let sun_irr = sun["sun_irr"].as_f64().unwrap() as f32;
    let sky_irr = sun["sky_irr"].as_f64().unwrap() as f32;
    // exposure: mid grey for the Munsell matrix luminance under sun on the slope plus sky
    let np = DVec3::new(-slope_tan, 0.0, 1.0).normalize();
    let y = 0.2126 * target[0] + 0.7152 * target[1] + 0.0722 * target[2];
    let e_tot = sun_irr * (np.dot(sun_dir).max(0.1) as f32) + sky_irr;
    let exposure = 0.16 / (y.max(0.03) * e_tot);
    let mut site = Site {
        name: name.to_string(),
        buf,
        n_oct: n as u32,
        n_terr: nt as u32,
        slope_tan,
        matrix,
        exposure,
        sun_dir,
        sun_irr,
        sky_irr,
        fbm_amp,
        kinds,
        target_y: 0.0,
    };
    site.buf.misc[3] = hmax_all;
    // fBm alternative per-octave ratio lives in misc.w only in fbm mode (set at draw time)
    if calib {
        let path = format!("{OUT}/calib_{name}.json");
        if let Ok(t) = std::fs::read_to_string(&path) {
            let c: Value = serde_json::from_str(&t).unwrap();
            for (i, o) in c["octaves"].as_array().unwrap().iter().enumerate().take(n) {
                let oc = &mut site.buf.oct[i];
                oc.a[3] = o["f_eff"].as_f64().unwrap() as f32;
                let a = v3(&o["alb"]);
                oc.alb[0] = a[0];
                oc.alb[1] = a[1];
                oc.alb[2] = a[2];
                for k in 0..4 {
                    oc.ksun[k] = o["k_sun"][k].as_f64().unwrap() as f32;
                }
                oc.kx[0] = o["k_sky"].as_f64().unwrap() as f32;
                oc.kx[3] = o["k_ndf"].as_f64().unwrap() as f32;
            }
            eprintln!("loaded {path}");
        } else {
            eprintln!("no calibration at {path}: K = 1");
        }
    }
    site
}

// ------------------------------------------------------------------- GPU ----
struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    w: u32,
    h: u32,
    ts_period: f64,
    img_pipe: wgpu::ComputePipeline,
    /// S10b: the S10 renderer (options 0) for supersampled references (spp > 1)
    img_pipe_ref: wgpu::ComputePipeline,
    probe_pipe: wgpu::ComputePipeline,
    split_pipes: Vec<wgpu::ComputePipeline>,
    mip_bgs: Vec<wgpu::BindGroup>,
    stats_buf: wgpu::Buffer,
    stats_read: wgpu::Buffer,
    bg: wgpu::BindGroup,
    gbuf: wgpu::Buffer,
    sbuf: wgpu::Buffer,
    out_tex: wgpu::Texture,
    probe_buf: wgpu::Buffer,
    probe_read: wgpu::Buffer,
    px_read: wgpu::Buffer,
    qs: wgpu::QuerySet,
    ts_resolve: wgpu::Buffer,
    ts_read: wgpu::Buffer,
    heat: wgpu::ComputePipeline,
    heat_bg: wgpu::BindGroup,
    heat_ub: wgpu::Buffer,
    heat_iters: std::cell::Cell<u32>,
    heat_ms: f64,
    max_reps: u32,
    adapter: String,
}

const HEAT_WGSL: &str = r#"
@group(0) @binding(0) var<storage, read_write> b: array<f32>;
@group(0) @binding(1) var<uniform> it: vec4<u32>;
@compute @workgroup_size(256)
fn heat(@builtin(global_invocation_id) id: vec3<u32>) {
    var x = b[id.x];
    for (var i = 0u; i < it.x; i++) { x = sin(fma(x, 1.0001, 0.0001)); }
    b[id.x] = x;
}
"#;

const PROBE_MAX: u64 = 2048 * 2048;
/// S10b profiling: shade() split into these passes, each timed separately.
/// S10b speed options kept by measurement (see README and experiments.jsonl).
const OPT_DEFAULT: u32 = 0;
/// The option set of this run (--opt), fixed for the process: the shader gets it as
/// a pipeline constant. Globals.imode[2] must carry the same value.
fn run_opt() -> u32 {
    static O: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *O.get_or_init(|| Args::parse().u("opt", OPT_DEFAULT))
}
const SPLIT_PASSES: [&str; 9] = ["k_cone", "k_march", "k_surf", "k_shadow", "k_ao", "k_final", "k_bake", "k_bake_mip", "k_shade"];
const OPT_FUSED: u32 = 8192;
const OPT_BAKE: u32 = 128;
const MAX_LEVELS: usize = 16;
const NO_LVL: u32 = u32::MAX;
/// Bake grid of this run: (s px per texel, margin M in texels); --bake-s, --margin (px).
fn run_bake() -> (u32, u32) {
    static B: std::sync::OnceLock<(u32, u32)> = std::sync::OnceLock::new();
    *B.get_or_init(|| {
        let a = Args::parse();
        let s = a.u("bake-s", 1).max(1);
        (s, a.u("margin", 128).div_ceil(s))
    })
}
/// Bake texture size and pyramid (dims, offsets) for a w x h frame.
fn bake_layout(w: u32, h: u32) -> (u32, u32, Vec<(u32, u32)>, Vec<u32>, u64) {
    let (s, m) = run_bake();
    let bw = w.div_ceil(s) + 2 * m;
    let bh = h.div_ceil(s) + 2 * m;
    let mut dims = vec![(bw - 1, bh - 1)];
    while *dims.last().unwrap() != (1, 1) {
        let (x, y) = *dims.last().unwrap();
        dims.push((x.div_ceil(2), y.div_ceil(2)));
    }
    assert!(dims.len() <= MAX_LEVELS);
    let mut offs = Vec::new();
    let mut o = (bw * bh) as u64;
    for d in &dims {
        offs.push(o as u32);
        o += (d.0 * d.1) as u64;
    }
    (bw, bh, dims, offs, o)
}
const OPT_SPLIT: u32 = 8; // keep equal to the shader constants
const OPT_CONE: u32 = 16;

impl Gpu {
    fn new(w: u32, h: u32, max_reps: u32) -> Gpu {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::VULKAN,
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            // S16b: S16B_SOFTWARE=1 runs on llvmpipe (no GPU, no lock) when the pod GPU queue is blocked
            force_fallback_adapter: std::env::var_os("S16B_SOFTWARE").is_some(),
            apply_limit_buckets: false,
        }))
        .expect("no Vulkan adapter");
        let info = adapter.get_info();
        eprintln!("adapter: {} ({:?}, driver {})", info.name, info.backend, info.driver_info);
        let mut limits = wgpu::Limits::default();
        // S10b: the split passes keep 64 B per pixel (132 MB at 1080p): ask for what that needs
        let need = (PROBE_MAX * 16).max(w as u64 * h as u64 * 64);
        limits.max_storage_buffer_binding_size = need.min(adapter.limits().max_storage_buffer_binding_size);
        limits.max_buffer_size = need.min(adapter.limits().max_buffer_size);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("s10"),
            required_features: wgpu::Features::TIMESTAMP_QUERY,
            required_limits: limits,
            ..Default::default()
        }))
        .expect("device");
        let ts_period = queue.get_timestamp_period() as f64;
        let sm = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ground"),
            source: wgpu::ShaderSource::Wgsl(include_str!("ground.wgsl").into()),
        });
        let cs = wgpu::ShaderStages::COMPUTE;
        let buf_entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: cs,
            ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                buf_entry(0, wgpu::BufferBindingType::Uniform),
                buf_entry(1, wgpu::BufferBindingType::Storage { read_only: true }),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: cs,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba8Unorm,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                buf_entry(3, wgpu::BufferBindingType::Storage { read_only: false }),
                buf_entry(4, wgpu::BufferBindingType::Storage { read_only: false }),
                buf_entry(5, wgpu::BufferBindingType::Storage { read_only: false }),
                buf_entry(6, wgpu::BufferBindingType::Storage { read_only: false }),
                buf_entry(7, wgpu::BufferBindingType::Storage { read_only: false }),
                buf_entry(8, wgpu::BufferBindingType::Storage { read_only: false }),
            ],
        });
        let bgl1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[buf_entry(0, wgpu::BufferBindingType::Uniform)] });
        let pl_mip = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl), Some(&bgl1)], ..Default::default() });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl)], ..Default::default() });
        let mk = |ep: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(ep),
                layout: Some(if ep == "k_bake_mip" { &pl_mip } else { &pl }),
                module: &sm,
                entry_point: Some(ep),
                compilation_options: wgpu::PipelineCompilationOptions { constants: &[("OPTS", run_opt() as f64)], ..Default::default() },
                cache: None,
            })
        };
        let img_pipe = mk("main_img");
        let img_pipe_ref = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("main_img_ref"),
            layout: Some(&pl),
            module: &sm,
            entry_point: Some("main_img"),
            compilation_options: wgpu::PipelineCompilationOptions { constants: &[("OPTS", 0.0)], ..Default::default() },
            cache: None,
        });
        let probe_pipe = mk("main_probe");
        let split_pipes: Vec<_> = SPLIT_PASSES.iter().map(|ep| mk(ep)).collect();
        let gbuf_px = device.create_buffer(&wgpu::BufferDescriptor { label: Some("gb"), size: (w as u64) * (h as u64) * 64, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        let stats_buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("stats"), size: (w as u64) * (h as u64) * 16, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let bake_buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("bake"), size: bake_layout(w, h).4 * 4, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        let (bw0, bh0, _, _, _) = bake_layout(w, h);
        let btop_buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("btop"), size: (bw0 as u64) * (bh0 as u64) * 16, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        let mip_bgs: Vec<wgpu::BindGroup> = (0..MAX_LEVELS as u32)
            .map(|k| {
                let ub = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16, usage: wgpu::BufferUsages::UNIFORM, mapped_at_creation: true });
                ub.slice(..).get_mapped_range_mut().unwrap().copy_from_slice(bytemuck::cast_slice(&[k, 0u32, 0, 0]));
                ub.unmap();
                device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &bgl1, entries: &[wgpu::BindGroupEntry { binding: 0, resource: ub.as_entire_binding() }] })
            })
            .collect();
        let tcone_buf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("tcone"), size: (w.div_ceil(4) as u64) * (h.div_ceil(4) as u64) * 4, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        let stats_read = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (w as u64) * (h as u64) * 16, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let gbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sbuf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("site"),
            size: std::mem::size_of::<SiteBuf>() as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let out_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("out"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let probe_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe"),
            size: PROBE_MAX * 16,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let probe_read = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: PROBE_MAX * 16,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let view = out_tex.create_view(&Default::default());
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: gbuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: sbuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&view) },
                wgpu::BindGroupEntry { binding: 3, resource: probe_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: gbuf_px.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 5, resource: stats_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 6, resource: tcone_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 7, resource: bake_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 8, resource: btop_buf.as_entire_binding() },
            ],
        });
        let px_read = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (w * 4 * h) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let nq = 2 * max_reps.max(SPLIT_PASSES.len() as u32 + MAX_LEVELS as u32) + 2;
        let qs = device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: nq });
        let ts_resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 8 * nq as u64,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let ts_read = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 8 * nq as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let heat_sm = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("heat"), source: wgpu::ShaderSource::Wgsl(HEAT_WGSL.into()) });
        let heat = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("heat"),
            layout: None,
            module: &heat_sm,
            entry_point: Some("heat"),
            compilation_options: Default::default(),
            cache: None,
        });
        let heat_buf = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 65536 * 4, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        let heat_ub = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let heat_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &heat.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: heat_buf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: heat_ub.as_entire_binding() },
            ],
        });
        Gpu {
            device,
            queue,
            w,
            h,
            ts_period,
            img_pipe,
            img_pipe_ref,
            probe_pipe,
            split_pipes,
            mip_bgs,
            stats_buf,
            stats_read,
            bg,
            gbuf,
            sbuf,
            out_tex,
            probe_buf,
            probe_read,
            px_read,
            qs,
            ts_resolve,
            ts_read,
            heat,
            heat_bg,
            heat_ub,
            heat_iters: std::cell::Cell::new(2000),
            heat_ms: 0.0,
            max_reps,
            adapter: format!("{} driver {}", info.name, info.driver_info),
        }
    }

    fn set_site(&self, s: &Site) {
        self.queue.write_buffer(&self.sbuf, 0, bytemuck::bytes_of(&s.buf));
    }

    /// Dispatch the image `reps` times (timed), return per-rep ms and the image.
    fn render(&self, g: &Globals, reps: u32, capture: bool) -> (Vec<f64>, Option<Vec<u8>>) {
        self.queue.write_buffer(&self.gbuf, 0, bytemuck::bytes_of(g));
        let reps = reps.clamp(1, self.max_reps);
        let nq = 2 * self.max_reps.max(SPLIT_PASSES.len() as u32 + MAX_LEVELS as u32) + 2;
        let hq = nq - 2;
        let split = (g.imode[2] & OPT_SPLIT) != 0 && g.iflags[3] <= 1 && g.iflags[2] & (64 | 128) == 0;
        self.queue.write_buffer(&self.heat_ub, 0, bytemuck::cast_slice(&[self.heat_iters.get(), 0, 0, 0]));
        let mut enc = self.device.create_command_encoder(&Default::default());
        if self.heat_ms > 0.0 {
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("heat"),
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites { query_set: &self.qs, beginning_of_pass_write_index: Some(hq), end_of_pass_write_index: Some(hq + 1) }),
            });
            cp.set_pipeline(&self.heat);
            cp.set_bind_group(0, &self.heat_bg, &[]);
            cp.dispatch_workgroups(256, 1, 1);
        }
        for r in 0..reps {
            if split {
                // S10b: the frame as split passes, timed from the first pass start to the last pass end
                let ps = self.passes(g.imode[2]);
                for (j, &(k, wx, wy, lvl)) in ps.iter().enumerate() {
                    let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some(SPLIT_PASSES[k]),
                        // (a pass with neither index must not carry timestamp writes)
                        timestamp_writes: (j == 0 || j == ps.len() - 1).then_some(wgpu::ComputePassTimestampWrites {
                            query_set: &self.qs,
                            beginning_of_pass_write_index: (j == 0).then_some(2 * r),
                            end_of_pass_write_index: (j == ps.len() - 1).then_some(2 * r + 1),
                        }),
                    });
                    cp.set_pipeline(&self.split_pipes[k]);
                    cp.set_bind_group(0, &self.bg, &[]);
                    if lvl != NO_LVL {
                        cp.set_bind_group(1, &self.mip_bgs[lvl as usize], &[]);
                    }
                    cp.dispatch_workgroups(wx, wy, 1);
                }
                continue;
            }
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("ground"),
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites { query_set: &self.qs, beginning_of_pass_write_index: Some(2 * r), end_of_pass_write_index: Some(2 * r + 1) }),
            });
            cp.set_pipeline(if g.iflags[3] > 1 { &self.img_pipe_ref } else { &self.img_pipe });
            cp.set_bind_group(0, &self.bg, &[]);
            cp.dispatch_workgroups(self.w.div_ceil(8), self.h.div_ceil(8), 1);
        }
        enc.resolve_query_set(&self.qs, 0..nq, &self.ts_resolve, 0);
        enc.copy_buffer_to_buffer(&self.ts_resolve, 0, &self.ts_read, 0, 8 * nq as u64);
        if capture {
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo { texture: &self.out_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyBufferInfo { buffer: &self.px_read, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.w * 4), rows_per_image: None } },
                wgpu::Extent3d { width: self.w, height: self.h, depth_or_array_layers: 1 },
            );
        }
        self.queue.submit([enc.finish()]);
        self.ts_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        if capture {
            self.px_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        }
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let ticks: Vec<u64> = bytemuck::cast_slice::<u8, u64>(&self.ts_read.slice(..).get_mapped_range().unwrap()).to_vec();
        self.ts_read.unmap();
        let ms = |a: u64, b: u64| b.saturating_sub(a) as f64 * self.ts_period / 1e6;
        if self.heat_ms > 0.0 {
            let hm = ms(ticks[hq as usize], ticks[hq as usize + 1]).max(0.01);
            let k = (self.heat_ms / hm).clamp(0.5, 2.0);
            self.heat_iters.set(((self.heat_iters.get() as f64 * k) as u32).clamp(16, 400_000));
        }
        let times = (0..reps as usize).map(|r| ms(ticks[2 * r], ticks[2 * r + 1])).collect();
        let img = capture.then(|| {
            let d = self.px_read.slice(..).get_mapped_range().unwrap().to_vec();
            self.px_read.unmap();
            d
        });
        (times, img)
    }

    /// S10b split frame: (pipeline index, workgroups x, y) per pass for options `opt`.
    fn passes(&self, opt: u32) -> Vec<(usize, u32, u32, u32)> {
        let mut v = Vec::new();
        // (the bake replaces the cone march: k_march ignores tcone under OPT_BAKE)
        if opt & OPT_CONE != 0 && opt & OPT_BAKE == 0 {
            v.push((0, self.w.div_ceil(4).div_ceil(8), self.h.div_ceil(4).div_ceil(8), NO_LVL));
        }
        if opt & OPT_BAKE != 0 {
            let (bw, bh, dims, _, _) = bake_layout(self.w, self.h);
            v.push((6, bw.div_ceil(8), bh.div_ceil(8), NO_LVL));
            for (k, d) in dims.iter().enumerate() {
                v.push((7, d.0.div_ceil(8), d.1.div_ceil(8), k as u32));
            }
        }
        let ks: &[usize] = if opt & OPT_FUSED != 0 { &[1, 8] } else { &[1, 2, 3, 4, 5] };
        for &k in ks {
            v.push((k, self.w.div_ceil(8), self.h.div_ceil(8), NO_LVL));
        }
        v
    }

    /// S10b profiling: one frame as the split passes, per-pass GPU ms; optional
    /// per-pixel counters (height evals, octave evals for march and surface)
    /// averaged over all pixels, and the image.
    fn render_split(&self, g: &Globals, want_stats: bool, capture: bool) -> (Vec<f64>, Option<[f64; 5]>, Option<Vec<u8>>) {
        self.queue.write_buffer(&self.gbuf, 0, bytemuck::bytes_of(g));
        let ps = self.passes(g.imode[2]);
        let np = ps.len() as u32;
        let nq = 2 * self.max_reps.max(SPLIT_PASSES.len() as u32 + MAX_LEVELS as u32) + 2;
        let hq = nq - 2;
        self.queue.write_buffer(&self.heat_ub, 0, bytemuck::cast_slice(&[self.heat_iters.get(), 0, 0, 0]));
        let mut enc = self.device.create_command_encoder(&Default::default());
        if self.heat_ms > 0.0 {
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("heat"),
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites { query_set: &self.qs, beginning_of_pass_write_index: Some(hq), end_of_pass_write_index: Some(hq + 1) }),
            });
            cp.set_pipeline(&self.heat);
            cp.set_bind_group(0, &self.heat_bg, &[]);
            cp.dispatch_workgroups(256, 1, 1);
        }
        for (j, &(k, wx, wy, lvl)) in ps.iter().enumerate() {
            let j = j as u32;
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some(SPLIT_PASSES[k]),
                timestamp_writes: Some(wgpu::ComputePassTimestampWrites { query_set: &self.qs, beginning_of_pass_write_index: Some(2 * j), end_of_pass_write_index: Some(2 * j + 1) }),
            });
            cp.set_pipeline(&self.split_pipes[k]);
            cp.set_bind_group(0, &self.bg, &[]);
            if lvl != NO_LVL {
                cp.set_bind_group(1, &self.mip_bgs[lvl as usize], &[]);
            }
            cp.dispatch_workgroups(wx, wy, 1);
        }
        enc.resolve_query_set(&self.qs, 0..nq, &self.ts_resolve, 0);
        enc.copy_buffer_to_buffer(&self.ts_resolve, 0, &self.ts_read, 0, 8 * nq as u64);
        let cnt = (self.w as u64) * (self.h as u64);
        if want_stats {
            enc.copy_buffer_to_buffer(&self.stats_buf, 0, &self.stats_read, 0, cnt * 16);
        }
        if capture {
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo { texture: &self.out_tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyBufferInfo { buffer: &self.px_read, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(self.w * 4), rows_per_image: None } },
                wgpu::Extent3d { width: self.w, height: self.h, depth_or_array_layers: 1 },
            );
        }
        self.queue.submit([enc.finish()]);
        self.ts_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        if want_stats {
            self.stats_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        }
        if capture {
            self.px_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        }
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let ticks: Vec<u64> = bytemuck::cast_slice::<u8, u64>(&self.ts_read.slice(..).get_mapped_range().unwrap()).to_vec();
        self.ts_read.unmap();
        let ms = |a: u64, b: u64| b.saturating_sub(a) as f64 * self.ts_period / 1e6;
        if self.heat_ms > 0.0 {
            let hm = ms(ticks[hq as usize], ticks[hq as usize + 1]).max(0.01);
            let k = (self.heat_ms / hm).clamp(0.5, 2.0);
            self.heat_iters.set(((self.heat_iters.get() as f64 * k) as u32).clamp(16, 400_000));
        }
        let mut times = vec![0.0; SPLIT_PASSES.len()];
        for (j, &(k, _, _, _)) in ps.iter().enumerate() {
            times[k] += ms(ticks[2 * j], ticks[2 * j + 1]);
        }
        let _ = np;
        let st = want_stats.then(|| {
            let mut acc = [0.0f64; 4];
            let mut mx0 = 0.0f64;
            {
                let m = self.stats_read.slice(..).get_mapped_range().unwrap();
                for px in bytemuck::cast_slice::<u8, [f32; 4]>(&m) {
                    for c in 0..4 {
                        acc[c] += px[c] as f64;
                    }
                    mx0 = mx0.max(px[0] as f64);
                }
            }
            self.stats_read.unmap();
            let a = acc.map(|x| x / cnt as f64);
            [a[0], a[1], a[2], a[3], mx0]
        });
        let img = capture.then(|| {
            let d = self.px_read.slice(..).get_mapped_range().unwrap().to_vec();
            self.px_read.unmap();
            d
        });
        (times, st, img)
    }

    /// Linear float render (imode.w = 1): mean rgb over hit pixels, hit fraction.
    /// S10b: linear float image (alpha 0 = sky), w x h.
    fn render_linear_img(&self, g: &Globals) -> Vec<[f32; 4]> {
        let mut gl = *g;
        gl.imode[3] = 1;
        self.render(&gl, 1, false);
        let cnt = (self.w * self.h) as u64;
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&self.probe_buf, 0, &self.probe_read, 0, cnt * 16);
        self.queue.submit([enc.finish()]);
        self.probe_read.slice(..cnt * 16).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let v = bytemuck::cast_slice::<u8, [f32; 4]>(&self.probe_read.slice(..cnt * 16).get_mapped_range().unwrap()).to_vec();
        self.probe_read.unmap();
        v
    }

    fn render_linear(&self, g: &Globals) -> ([f64; 3], f64) {
        let mut gl = *g;
        gl.imode[3] = 1;
        self.render(&gl, 1, false);
        let cnt = (self.w * self.h) as u64;
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&self.probe_buf, 0, &self.probe_read, 0, cnt * 16);
        self.queue.submit([enc.finish()]);
        self.probe_read.slice(..cnt * 16).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let (mut s, mut n) = ([0.0f64; 3], 0.0f64);
        {
            let m = self.probe_read.slice(..cnt * 16).get_mapped_range().unwrap();
            for px in bytemuck::cast_slice::<u8, [f32; 4]>(&m) {
                if px[3] > 0.5 {
                    for c in 0..3 {
                        s[c] += px[c] as f64;
                    }
                    n += 1.0;
                }
            }
        }
        self.probe_read.unmap();
        (s.map(|x| x / n.max(1.0)), n / cnt as f64)
    }

    fn probe(&self, g: &Globals, n: u32) -> Vec<[f32; 4]> {
        let cnt = (n as u64) * (n as u64);
        assert!(cnt <= PROBE_MAX);
        self.queue.write_buffer(&self.gbuf, 0, bytemuck::bytes_of(g));
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut cp = enc.begin_compute_pass(&Default::default());
            cp.set_pipeline(&self.probe_pipe);
            cp.set_bind_group(0, &self.bg, &[]);
            cp.dispatch_workgroups((cnt as u32).div_ceil(64), 1, 1);
        }
        enc.copy_buffer_to_buffer(&self.probe_buf, 0, &self.probe_read, 0, cnt * 16);
        self.queue.submit([enc.finish()]);
        self.probe_read.slice(..cnt * 16).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let v = bytemuck::cast_slice::<u8, [f32; 4]>(&self.probe_read.slice(..cnt * 16).get_mapped_range().unwrap()).to_vec();
        self.probe_read.unmap();
        v
    }
}

// ---------------------------------------------------------------- camera ----
#[derive(Clone, Copy)]
struct Cam {
    target: DVec3,
    pos: DVec3,
    fwd: DVec3,
    up: DVec3,
    dist: f64,
    elev: f64,
}

/// Camera at distance d from the target, elevation `elev` (deg) above the
/// slope plane, horizontal azimuth `az` (deg, from north, clockwise).
fn cam_at(site: &Site, target: DVec3, d: f64, elev: f64, az: f64) -> Cam {
    let np = DVec3::new(-site.slope_tan, 0.0, 1.0).normalize();
    let a = az.to_radians();
    let hz = DVec3::new(a.sin(), a.cos(), 0.0);
    let t = (hz - np * hz.dot(np)).normalize();
    let e = elev.to_radians();
    let dir = (t * e.cos() + np * e.sin()).normalize();
    let pos = target + dir * d;
    let fwd = -dir;
    let up = (np - fwd * np.dot(fwd)).normalize();
    Cam { target, pos, fwd, up, dist: d, elev: e }
}

fn pix_angle(h: u32) -> f64 {
    2.0 * (fov_y_deg().to_radians() * 0.5).tan() / h as f64
}

struct Opts {
    tail: u32,
    flags: u32,
    spp: u32,
    lod: f64,
    c0: f64,
    c1: f64,
    seed: u32,
    shadow_steps: u32,
    linear: bool,
    solo: u32,
    /// S10b speed options (bitmask, shader OPT_* constants)
    opt: u32,
}

fn globals(site: &Site, gpu: &Gpu, cam: &Cam, o: &Opts) -> Globals {
    let th = (fov_y_deg().to_radians() * 0.5).tan();
    let aspect = gpu.w as f64 / gpu.h as f64;
    let right = cam.fwd.cross(cam.up).normalize();
    let fbm = (o.flags & 512) != 0;
    let mut g = Globals {
        cam_pos: [cam.pos.x as f32, cam.pos.y as f32, cam.pos.z as f32, pix_angle(gpu.h) as f32],
        cam_right: [right.x as f32, right.y as f32, right.z as f32, (th * aspect) as f32],
        cam_up: [cam.up.x as f32, cam.up.y as f32, cam.up.z as f32, th as f32],
        cam_fwd: [cam.fwd.x as f32, cam.fwd.y as f32, cam.fwd.z as f32, o.lod as f32],
        sun: [site.sun_dir.x as f32, site.sun_dir.y as f32, site.sun_dir.z as f32, site.sun_irr],
        sky: [site.exposure, site.slope_tan as f32, site.n_terr as f32, site.sky_irr],
        res: [gpu.w as f32, gpu.h as f32, 1.0 / gpu.w as f32, 1.0 / gpu.h as f32],
        lod: [o.c0 as f32, o.c1 as f32, cam.elev as f32, o.shadow_steps as f32],
        iflags: [site.n_oct, o.seed, o.flags, o.spp],
        imode: [o.tail, o.solo, o.opt, if o.linear { 1 } else { 0 }],
        matrix: [site.matrix[0], site.matrix[1], site.matrix[2], if fbm { site.fbm_amp } else { 0.0 }],
        probe: [0.0, 0.0, std::env::var("S10_TVAR").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0), std::env::var("S10_AO").ok().and_then(|v| v.parse().ok()).unwrap_or(0.6)],
        ..Default::default()
    };
    if fbm {
        g.iflags[0] = 0;
    }
    // S10b bake: reference plane through the camera target, parallel to the slope
    let (s, m) = run_bake();
    let (bw, bh, dims, offs, _) = bake_layout(gpu.w, gpu.h);
    g.bake = [site.slope_tan as f32, (cam.target.z - site.slope_tan * cam.target.x) as f32, m as f32, s as f32];
    // margin warp ratio q (--bake-q, 1 = uniform texels), carried as f32 bits
    g.bdim = [bw, bh, dims.len() as u32, (Args::parse().f("bake-q", 1.0) as f32).to_bits()];
    for (k, (d, o)) in dims.iter().zip(offs.iter()).enumerate() {
        g.boff[k / 4][k % 4] = *o;
        g.bldim[k / 4][k % 4] = d.0 | (d.1 << 16);
    }
    g
}

fn opts(a: &Args) -> Opts {
    Opts {
        tail: a.u("tail", 3),
        flags: a.u("flags", 0),
        spp: a.u("spp", 1),
        lod: a.f("lod", 1.0),
        c0: a.f("c0", 2.0),
        c1: a.f("c1", 6.0),
        seed: a.u("seed", 0x5eed_0010),
        shadow_steps: a.u("shadow", 24),
        linear: a.has("linear"),
        solo: a.u("solo", 999),
        opt: a.u("opt", OPT_DEFAULT),
    }
}

/// Pick a local top near the origin (so the 1 mm end does not sit in a hole)
/// and return the target point for camera distance d (height at that footprint).
fn find_target(gpu: &Gpu, site: &Site, o: &Opts) -> (f64, f64) {
    let mut g = Globals::default();
    g = Globals { iflags: [site.n_oct, o.seed, o.flags, 1], cam_fwd: [0.0, 0.0, 0.0, 1.0], sky: [1.0, site.slope_tan as f32, site.n_terr as f32, 0.0], lod: [o.c0 as f32, o.c1 as f32, 0.0, 0.0], imode: [3, 999, 0, 0], ..g };
    let n = 256u32;
    let sp = 0.02 / n as f64;
    g.probe = [-0.01, -0.01, sp as f32, n as f32];
    let v = gpu.probe(&g, n);
    // S17: --target-kind KIND keeps only points whose top grain is of that kind (e.g. sand)
    let kind = Args::parse().s("target-kind", "");
    let mut best = (f64::MIN, 0.0, 0.0);
    for (i, p) in v.iter().enumerate() {
        let x = -0.01 + (i as u32 % n) as f64 * sp;
        let y = -0.01 + (i as u32 / n) as f64 * sp;
        let rel = p[0] as f64 - site.slope_tan * x;
        let top = p[1] as usize;
        if !kind.is_empty() && site.kinds.get(top).map(|k| k != &kind).unwrap_or(true) {
            continue;
        }
        if rel > best.0 {
            best = (rel, x, y);
        }
    }
    (best.1, best.2)
}

fn height_at(gpu: &Gpu, site: &Site, o: &Opts, x: f64, y: f64, foot: f64) -> f64 {
    let g = Globals {
        iflags: [site.n_oct, o.seed, o.flags, 1],
        cam_fwd: [0.0, 0.0, 0.0, 1.0],
        sky: [1.0, site.slope_tan as f32, site.n_terr as f32, 0.0],
        lod: [o.c0 as f32, o.c1 as f32, 0.0, 0.0],
        imode: [3, o.solo, 0, 0],
        probe: [x as f32, y as f32, foot as f32, 1.0],
        matrix: [0.0, 0.0, 0.0, if (o.flags & 512) != 0 { site.fbm_amp } else { 0.0 }],
        ..Default::default()
    };
    gpu.probe(&g, 1)[0][0] as f64
}

/// Camera-style auto exposure: mean linear luminance of this view to 0.20.
fn auto_exposure(gpu: &Gpu, g: &Globals) -> f32 {
    let (m, _) = gpu.render_linear(g);
    let l = 0.2126 * m[0] + 0.7152 * m[1] + 0.0722 * m[2];
    (0.20 / l.max(1e-5)) as f32
}

fn save_png(path: &str, w: u32, h: u32, rgba: &[u8]) {
    let mut rgb = Vec::with_capacity((w * h * 3) as usize);
    for px in rgba.chunks(4) {
        rgb.extend_from_slice(&px[..3]);
    }
    image::save_buffer(path, &rgb, w, h, image::ExtendedColorType::Rgb8).unwrap();
}

/// Descent camera at parameter t in [0, 1]: 10 m -> 1 mm, log-uniform.
fn descent_cam(site: &Site, gpu: &Gpu, o: &Opts, tx: f64, ty: f64, t: f64) -> Cam {
    let d = 10.0 * 10f64.powf(-4.0 * t);
    let elev = 35.0 + 33.0 * t;
    let az = 120.0 + 25.0 * t;
    let foot = d * pix_angle(gpu.h);
    let z = height_at(gpu, site, o, tx, ty, foot);
    cam_at(site, DVec3::new(tx, ty, z), d, elev, az)
}

fn smooth01(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// S17 (orbit to rock): cameras matched to the Dive app at the handoff, one per
/// video frame at `--fps`, until the slant distance reaches 1 mm. World heading and
/// pitch (deg, x east, y north, z up). The vertical gap above the mean slope plane
/// starts at `--h0` (the app's D at the first S10 frame) and shrinks at the app's
/// measured rate `--rate0` (decades/s), easing to `--rate1` (the path's own decade
/// per 5 s) over `--ramp` s. Pitch holds through the 1 s dissolve, then eases to `--pitch1`.
fn s17_cams(a: &Args, site: &Site, gpu: &Gpu, o: &Opts, tx: f64, ty: f64) -> Vec<Cam> {
    let fps = a.f("fps", 100.0);
    let (r0, r1, ramp) = (a.f("rate0", 0.146), a.f("rate1", 0.2), a.f("ramp", 3.0));
    let head = a.f("heading", 90.0).to_radians();
    let (p0, p1) = (a.f("pitch0", -20.0), a.f("pitch1", -30.0));
    let np = DVec3::new(-site.slope_tan, 0.0, 1.0).normalize();
    let mut lh = a.f("h0", 2.8).log10();
    let mut t = 0.0;
    let mut cams = Vec::new();
    loop {
        let p = (p0 + (p1 - p0) * smooth01((t - 1.0) / 9.0)).to_radians();
        let fwd = DVec3::new(p.cos() * head.sin(), p.cos() * head.cos(), p.sin());
        // slant distance along the view to the plane z = slope_tan x, from h above it
        let d = 10f64.powf(lh) / (site.slope_tan * fwd.x - fwd.z);
        if d <= 0.001 {
            break;
        }
        let z = height_at(gpu, site, o, tx, ty, d * pix_angle(gpu.h));
        let target = DVec3::new(tx, ty, z);
        let up = (DVec3::Z - fwd * fwd.z).normalize();
        cams.push(Cam { target, pos: target - fwd * d, fwd, up, dist: d, elev: (-fwd.dot(np)).asin() });
        lh -= (r0 + (r1 - r0) * smooth01(t / ramp)) / fps;
        t += 1.0 / fps;
    }
    cams
}

/// Median Rec. 709 luma (8-bit display values) over the central region used to
/// match the app's handoff frame: x 10 to 90%, y 25 to 95% (leaves out the app's
/// sky corner at the top left).
fn region_median_luma(rgb: &[u8], stride: usize, w: u32, h: u32) -> f64 {
    let mut v = Vec::new();
    for y in (h * 25 / 100)..(h * 95 / 100) {
        for x in (w / 10)..(w * 9 / 10) {
            let i = (y as usize * w as usize + x as usize) * stride;
            v.push(0.2126 * rgb[i] as f64 + 0.7152 * rgb[i + 1] as f64 + 0.0722 * rgb[i + 2] as f64);
        }
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

/// S17: exposure so S10's frame `k` has the same median display luma as the app
/// frame in `png` (bisection in log exposure). Returns (exposure, target, reached).
fn match_exposure(gpu: &Gpu, site: &Site, o: &Opts, cam: &Cam, png: &str, auto: f32) -> (f32, f64, f64) {
    let img = image::open(png).expect("match png").to_rgb8();
    assert_eq!((img.width(), img.height()), (gpu.w, gpu.h), "match png size");
    let target = region_median_luma(img.as_raw(), 3, gpu.w, gpu.h);
    let at = |e: f64| {
        let mut g = globals(site, gpu, cam, o);
        g.sky[0] = e as f32;
        let (_, im) = gpu.render(&g, 1, true);
        region_median_luma(&im.unwrap(), 4, gpu.w, gpu.h)
    };
    let (mut lo, mut hi) = ((auto as f64 / 64.0).ln(), (auto as f64 * 64.0).ln());
    for _ in 0..24 {
        let mid = 0.5 * (lo + hi);
        if at(mid.exp()) < target { lo = mid } else { hi = mid }
    }
    let e = (0.5 * (lo + hi)).exp();
    (e as f32, target, at(e))
}

fn luma_blocks(img: &[u8], w: u32, h: u32, b: u32) -> Vec<f64> {
    let (bw, bh) = (w / b, h / b);
    let mut out = vec![0.0; (bw * bh) as usize];
    for y in 0..bh * b {
        for x in 0..bw * b {
            let i = ((y * w + x) * 4) as usize;
            let l = 0.2126 * img[i] as f64 + 0.7152 * img[i + 1] as f64 + 0.0722 * img[i + 2] as f64;
            out[((y / b) * bw + x / b) as usize] += l / (b * b) as f64;
        }
    }
    out
}

fn main() {
    let a = Args::parse();
    let site_name = a.s("site", "talus");
    let quick = a.has("quick");
    let (w, h) = if quick { (a.u("w", 960), a.u("h", 540)) } else { (a.u("w", 1920), a.u("h", 1080)) };
    std::fs::create_dir_all(OUT).unwrap();
    let o = opts(&a);
    match a.mode.as_str() {
        "render" => {
            let site = load_site(&site_name, o.tail >= 2);
            let gpu = Gpu::new(w, h, 2);
            gpu.set_site(&site);
            let (tx, ty) = find_target(&gpu, &site, &o);
            let d = a.f("dist", 2.0);
            let foot = d * pix_angle(h);
            let z = height_at(&gpu, &site, &o, tx, ty, foot);
            let cam = cam_at(&site, DVec3::new(tx, ty, z), d, a.f("elev", 45.0), a.f("az", 120.0));
            let mut g = globals(&site, &gpu, &cam, &o);
            if o.linear {
                let (m, cov) = gpu.render_linear(&g);
                println!("linear mean {m:?} hit {cov:.3}");
                return;
            }
            g.sky[0] = auto_exposure(&gpu, &g);
            let (t, img) = gpu.render(&g, 1, true);
            let out = a.s("out", &format!("{OUT}/render_{site_name}.png"));
            save_png(&out, w, h, &img.unwrap());
            println!("render {site_name} d={d} ms={:.2} -> {out}", t[0]);
        }
        "probe" => {
            let site = load_site(&site_name, false);
            let gpu = Gpu::new(64, 64, 2);
            gpu.set_site(&site);
            let n = a.u("n", 1024);
            let sp = a.f("spacing", 0.01);
            let mut g = Globals { iflags: [site.n_oct, o.seed, o.flags, 1], cam_fwd: [0.0, 0.0, 0.0, a.f("footmul", 1.0) as f32], sky: [1.0, 0.0, site.n_terr as f32, 0.0], lod: [o.c0 as f32, o.c1 as f32, 0.0, 0.0], imode: [3, o.solo, 0, 0], ..Default::default() };
            g.matrix[3] = if (o.flags & 512) != 0 { site.fbm_amp } else { 0.0 };
            if (o.flags & 512) != 0 {
                g.iflags[0] = 0;
            }
            g.probe = [a.f("x0", 0.0) as f32, a.f("y0", 0.0) as f32, sp as f32, n as f32];
            let v = gpu.probe(&g, n);
            let out = a.s("out", &format!("{OUT}/probe_{site_name}.f32"));
            let hs: Vec<f32> = v.iter().map(|p| p[0]).collect();
            std::fs::write(&out, bytemuck::cast_slice(&hs)).unwrap();
            let tops: Vec<f32> = v.iter().map(|p| p[1]).collect();
            std::fs::write(format!("{out}.top"), bytemuck::cast_slice(&tops)).unwrap();
            println!("probe {site_name} n={n} spacing={sp} -> {out}");
        }
        "site" => {
            // no GPU: print the octave table as the renderer sees it
            let s = load_site(&site_name, true);
            println!("{site_name}: matrix {:?} exposure {:.2} terr {} hmax {:.3}", s.matrix, s.exposure, s.n_terr, s.buf.misc[3]);
            for i in 0..s.n_oct as usize {
                let o = &s.buf.oct[i];
                println!("  {:5} d {:9.5} occ {:.3} slots {} f {:.3} hmax {:.4} alb {:?}", s.kinds[i], o.a[0], o.a[2], o.alb[3], o.a[3], o.kx[2], &o.alb[..3]);
            }
        }
        "calib" => calib(&a, &site_name),
        "descent" => descent(&a, &site_name, w, h, quick),
        "s16b" => s16b(&a, &site_name, w, h),
        "consistency" => consistency(&a, &site_name, w, h),
        "views" => views(&a, &site_name, w, h),
        "determinism" => determinism(&a, &site_name),
        "profile" => profile(&a, &site_name, w, h),
        "validate" => {
            // S10b: WGSL parse + validation without a GPU (the GPU queue is often locked)
            let m = naga::front::wgsl::parse_str(include_str!("ground.wgsl")).unwrap_or_else(|e| panic!("{}", e.emit_to_string(include_str!("ground.wgsl"))));
            naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all()).validate(&m).unwrap_or_else(|e| panic!("{}", e.emit_to_string(include_str!("ground.wgsl"))));
            println!("ground.wgsl valid");
        }
        m => panic!("unknown mode {m}"),
    }
}

/// Per-octave calibration: each octave alone (others off), resolved at about
/// 16 px per grain, on flat ground, measured from the very shader that renders
/// it. Gives effective cover, mean albedo, and K = rendered mean radiance /
/// flat-surface prediction (sun and sky separately, and normals-only "ndf").
fn calib(a: &Args, site_name: &str) {
    let site = load_site(site_name, false);
    let (w, h) = (512u32, 512u32);
    let gpu = Gpu::new(w, h, 2);
    gpu.set_site(&site);
    let mut res = Vec::new();
    let elevs = [25.0, 40.0, 60.0, 90.0];
    let px_per_grain = a.f("ppg", 16.0);
    for oi in 0..site.n_oct {
        let d = site.buf.oct[oi as usize].a[0] as f64;
        let mut o = opts(a);
        o.solo = oi;
        o.linear = true;
        o.shadow_steps = 32;
        let base = 16 | 32 | 256; // flat terrain, force w = 1, no micro
        let mut flat = site.clone_flat();
        flat.slope_tan = 0.0;
        gpu.set_site(&flat);
        // distance such that a grain of size d spans px_per_grain pixels at the centre
        let dist = d / px_per_grain / pix_angle(h);
        let meas = |flags: u32, elev: f64, tail: u32| -> [f64; 3] {
            let mut acc = [0.0; 3];
            let offs = [(0.0, 0.0), (37.1 * d, 11.3 * d), (-23.7 * d, 41.9 * d)];
            for (ox, oy) in offs {
                let cam = cam_at(&flat, DVec3::new(ox, oy, 0.0), dist, elev, 120.0);
                let mut oo = Opts { flags: base | flags, tail, ..o };
                oo.solo = oi;
                let mut g = globals(&flat, &gpu, &cam, &oo);
                g.probe[2] = 0.0; // calibrate means: tail variance off
                let (m, _) = gpu.render_linear(&g);
                if std::env::var("S10_DUMP").is_ok() && ox == 0.0 {
                    let mut gd = g;
                    gd.imode[3] = 0;
                    let (_, img) = gpu.render(&gd, 1, true);
                    save_png(&format!("{OUT}/dbg_calib_o{oi}_f{flags}_e{elev}.png"), w, h, &img.unwrap());
                }
                for c in 0..3 {
                    acc[c] += m[c] / offs.len() as f64;
                }
            }
            acc
        };
        // cover (top-down) and albedo (top-down, with matrix black: set via cover pass difference)
        let cover = meas(128, 90.0, 3)[1];
        let alb_all = meas(64, 90.0, 3);
        let m = site.matrix;
        let lum = |c: [f64; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let grain_alb: [f64; 3] = std::array::from_fn(|c| ((alb_all[c] - (1.0 - cover) * m[c] as f64) / cover.max(1e-4)).max(0.0));
        let mut k_sun = [1.0; 4];
        let mut k_ndf = 0.0;
        let np_sun = flat.sun_dir.z;
        for (k, &e) in elevs.iter().enumerate() {
            let albv = meas(64, e, 3);
            let sun = meas(8, e, 3); // sky off
            let sun_ndf = meas(8 | 1 | 2, e, 3);
            let pred = lum(albv) * flat.sun_irr as f64 * np_sun * lum([1.0, 0.97, 0.92]);
            k_sun[k] = lum(sun) / pred.max(1e-6);
            if k == 2 {
                k_ndf = lum(sun_ndf) / pred.max(1e-6);
            }
        }
        let albv = meas(64, 60.0, 3);
        let sky = meas(4, 60.0, 3); // sun off
        let pred_sky = lum(albv) * flat.sky_irr as f64 * lum([0.82, 0.9, 1.0]);
        let k_sky = lum(sky) / pred_sky.max(1e-6);
        println!(
            "calib {site_name} oct {oi} {:5} d={:8.4} mm cover={cover:.3} (target {:.3}) alb=({:.3},{:.3},{:.3}) K_sun={:?} K_sky={k_sky:.3} K_ndf={k_ndf:.3}",
            site.kinds[oi as usize],
            d * 1e3,
            site.buf.oct[oi as usize].a[3],
            grain_alb[0],
            grain_alb[1],
            grain_alb[2],
            k_sun.map(|x| (x * 1000.0).round() / 1000.0)
        );
        res.push(json!({"oct": oi, "kind": site.kinds[oi as usize], "d": d, "f_target": site.buf.oct[oi as usize].a[3], "f_eff": cover, "alb": grain_alb, "k_sun": k_sun, "k_sky": k_sky, "k_ndf": k_ndf}));
        gpu.set_site(&site);
    }
    let out = json!({"site": site_name, "view_elevs_deg": elevs, "px_per_grain": px_per_grain, "octaves": res});
    std::fs::write(format!("{OUT}/calib_{site_name}.json"), serde_json::to_string_pretty(&out).unwrap()).unwrap();
}

impl Site {
    fn clone_flat(&self) -> Site {
        Site {
            name: self.name.clone(),
            buf: self.buf,
            n_oct: self.n_oct,
            n_terr: self.n_terr,
            slope_tan: 0.0,
            matrix: self.matrix,
            exposure: self.exposure,
            sun_dir: self.sun_dir,
            sun_irr: self.sun_irr,
            sky_irr: self.sky_irr,
            fbm_amp: self.fbm_amp,
            kinds: self.kinds.clone(),
            target_y: self.target_y,
        }
    }
}

fn descent(a: &Args, site_name: &str, w: u32, h: u32, quick: bool) {
    let site = load_site(site_name, true);
    let frames = a.u("frames", if quick { 240 } else { 1200 });
    let reps = a.u("reps", if quick { 2 } else { 3 });
    let mut gpu = Gpu::new(w, h, reps.max(2));
    gpu.heat_ms = a.f("heat", 3.0);
    gpu.set_site(&site);
    let o = opts(a);
    let tag = a.s("tag", "base");
    let (tx, ty) = find_target(&gpu, &site, &o);
    let cams: Vec<Cam> = if a.has("s17") {
        s17_cams(a, &site, &gpu, &o, tx, ty)
    } else {
        (0..frames).map(|i| descent_cam(&site, &gpu, &o, tx, ty, i as f64 / (frames - 1) as f64)).collect()
    };
    let frames = cams.len() as u32;
    let video = a.has("video");
    let mut ff = if video {
        let path = format!("{OUT}/descent_{site_name}_{tag}.mp4");
        let (fps, crf) = (a.s("fps", "60"), a.s("crf", "20"));
        Some(
            std::process::Command::new("ffmpeg")
                .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", &fps, "-i", "-", "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", &crf, "-threads", "4", &path])
                .stdin(std::process::Stdio::piped())
                .spawn()
                .expect("ffmpeg"),
        )
    } else {
        None
    };
    let auto = { let g0 = globals(&site, &gpu, &cams[0], &o); auto_exposure(&gpu, &g0) };
    // S17: --expo fixes the exposure; --match-png APP.png solves it so frame
    // --match-frame has the app frame's median display luma
    let expo = if let Some(e) = a.kv.get("expo") {
        e.parse().unwrap()
    } else if let Some(png) = a.kv.get("match-png") {
        let k = (a.u("match-frame", 50) as usize).min(cams.len() - 1);
        let (e, target, got) = match_exposure(&gpu, &site, &o, &cams[k], png, auto);
        println!("s17 exposure match: frame {k} d {:.3} m, app median luma {target:.1}, S10 {got:.1}, exposure {e:.4} vs auto {auto:.4} ({:+.2} stops)", cams[k].dist, (e / auto).log2());
        e
    } else {
        auto
    };
    println!("descent {site_name} {tag}: {frames} frames, d {:.4} -> {:.4} m, exposure {expo:.4} (auto {auto:.4})", cams[0].dist, cams[cams.len() - 1].dist);
    // warm-up: untimed frames at the start pose, at least `warm` seconds (S10b:
    // fast frames need a time-based warm-up for the clocks to settle)
    let tw = std::time::Instant::now();
    let mut nw = 0;
    while nw < 30 || tw.elapsed().as_secs_f64() < a.f("warm", 4.0) {
        let mut g = globals(&site, &gpu, &cams[0], &o);
        g.sky[0] = expo;
        gpu.render(&g, 1, false);
        nw += 1;
    }
    let contact_d = [10.0, 3.0, 1.0, 0.3, 0.1, 0.03, 0.01, 0.003, 0.001];
    let mut contact_done = vec![false; contact_d.len()];
    let start = std::time::Instant::now();
    let mut rows = Vec::new();
    let mut prev: Option<Vec<u8>> = None;
    let fpath = format!("{OUT}/frames_{site_name}_{tag}.jsonl");
    let mut fl = std::fs::File::create(&fpath).unwrap();
    for (i, cam) in cams.iter().enumerate() {
        let mut g = globals(&site, &gpu, cam, &o);
        g.sky[0] = expo;
        let cd = contact_d.iter().position(|&d| (cam.dist / d - 1.0).abs() < 0.02 || (i == frames as usize - 1 && d == 0.001));
        let want_contact = a.has("contact") && cd.map(|k| !contact_done[k]).unwrap_or(false);
        let capture = video || want_contact || a.has("shimmer");
        let (t, img) = gpu.render(&g, reps, capture);
        let ms_t = if t.len() > 1 { t[1..].iter().cloned().fold(0.0, f64::max) } else { t[0] };
        let mut change = -1.0;
        if let Some(img) = &img {
            if let Some(p) = &prev {
                let s: f64 = img.iter().zip(p.iter()).step_by(4).map(|(a, b)| (*a as f64 - *b as f64).abs()).sum();
                change = s / (w * h) as f64;
            }
            if want_contact {
                let k = cd.unwrap();
                contact_done[k] = true;
                save_png(&format!("{OUT}/contact_{site_name}_{tag}_{k}.png"), w, h, img);
            }
            if let Some(f) = ff.as_mut() {
                f.stdin.as_mut().unwrap().write_all(img).unwrap();
            }
        }
        let wall_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() * 1e3;
        let row = json!({"i": i, "dist": cam.dist, "ms": ms_t, "reps_ms": t, "wall_ms": wall_ms, "change": change});
        writeln!(fl, "{row}").unwrap();
        rows.push(ms_t);
        prev = img;
    }
    if let Some(mut f) = ff {
        drop(f.stdin.take());
        f.wait().unwrap();
    }
    let mut s = rows.clone();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pct = |p: f64| s[((p * s.len() as f64).ceil() as usize).clamp(1, s.len()) - 1];
    println!(
        "descent {site_name} {tag} {w}x{h} frames={frames} gpu ms p50 {:.3} p95 {:.3} p99 {:.3} max {:.3}  wall {:.1}s  ({})",
        pct(0.5),
        pct(0.95),
        pct(0.99),
        s[s.len() - 1],
        start.elapsed().as_secs_f64(),
        gpu.adapter
    );
}

/// Consistency (S7-style "render node, render children, downsample, compare"):
/// at each descent distance, 1 spp with LOD at the pixel vs a reference with
/// 4x4 jittered samples and the LOD cutoff 4x finer (each sample's footprint),
/// i.e. the explicit grains a pixel aggregates. Block-mean luma difference in
/// 8-bit sRGB levels.
fn consistency(a: &Args, site_name: &str, w: u32, h: u32) {
    let o0 = opts(a);
    let site = load_site(site_name, o0.tail >= 2);
    let gpu = Gpu::new(w, h, 2);
    gpu.set_site(&site);
    let (tx, ty) = find_target(&gpu, &site, &o0);
    let n = a.u("n", 9);
    let spp = a.u("refspp", 4);
    let refres = a.u("refres", 0);
    let gref = (refres > 1).then(|| {
        let g2 = Gpu::new(w * refres, h * refres, 2);
        g2.set_site(&site);
        g2
    });
    let mut out = Vec::new();
    let tag = a.s("tag", &format!("tail{}", o0.tail));
    for k in 0..n {
        let t = k as f64 / (n - 1) as f64;
        let cam = descent_cam(&site, &gpu, &o0, tx, ty, t);
        let mut g = globals(&site, &gpu, &cam, &o0);
        g.sky[0] = auto_exposure(&gpu, &g);
        let (_, img) = gpu.render(&g, 1, true);
        let img = img.unwrap();
        let rimg = if let Some(gr_gpu) = &gref {
            // S10b --refres K: the same renderer (same options) at K x the resolution,
            // 1 spp, box-averaged in linear radiance, then tonemapped as the shader does
            let kk = gr_gpu.w / w;
            let mut gr = globals(&site, gr_gpu, &cam, &o0);
            gr.sky[0] = g.sky[0];
            let px = gr_gpu.render_linear_img(&gr);
            let sky = [0.5 * gr.sun[3] * 0.25, 0.6 * gr.sun[3] * 0.25, 0.8 * gr.sun[3] * 0.25];
            let mut out = vec![0u8; (w * h * 4) as usize];
            for y in 0..h {
                for x in 0..w {
                    let mut c = [0.0f64; 3];
                    for j in 0..kk {
                        for i in 0..kk {
                            let q = px[((y * kk + j) * gr_gpu.w + x * kk + i) as usize];
                            for ch in 0..3 {
                                c[ch] += if q[3] > 0.5 { q[ch] } else { sky[ch] } as f64 / (kk * kk) as f64;
                            }
                        }
                    }
                    let o = ((y * w + x) * 4) as usize;
                    for ch in 0..3 {
                        let xx = c[ch] * gr.sky[0] as f64;
                        let aa = ((xx * (2.51 * xx + 0.03)) / (xx * (2.43 * xx + 0.59) + 0.14)).clamp(0.0, 1.0);
                        let e = if aa <= 0.0031308 { aa * 12.92 } else { 1.055 * aa.powf(1.0 / 2.4) - 0.055 };
                        out[o + ch] = (e * 255.0).round().clamp(0.0, 255.0) as u8;
                    }
                    out[o + 3] = 255;
                }
            }
            out
        } else {
            let oref = Opts { spp, ..opts(a) };
            let mut gr = globals(&site, &gpu, &cam, &oref);
            gr.sky[0] = g.sky[0];
            let (_, rimg) = gpu.render(&gr, 1, true);
            rimg.unwrap()
        };
        let b1 = luma_blocks(&img, w, h, 16);
        let b2 = luma_blocks(&rimg, w, h, 16);
        let diffs: Vec<f64> = b1.iter().zip(b2.iter()).map(|(x, y)| x - y).collect();
        let mean = diffs.iter().sum::<f64>() / diffs.len() as f64;
        let mut ad: Vec<f64> = diffs.iter().map(|x| x.abs()).collect();
        ad.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let p95 = ad[(0.95 * ad.len() as f64) as usize];
        let ml = b1.iter().sum::<f64>() / b1.len() as f64;
        println!("consistency {site_name} {tag} d={:.4} m  bias {mean:+.2} levels  |block| p95 {p95:.2}  mean luma {ml:.1}", cam.dist);
        if a.has("save") {
            save_png(&format!("{OUT}/cons_{site_name}_{tag}_{k}_a.png"), w, h, &img);
            save_png(&format!("{OUT}/cons_{site_name}_{tag}_{k}_ref.png"), w, h, &rimg);
        }
        out.push(json!({"dist": cam.dist, "bias": mean, "abs_p95": p95, "luma": ml}));
    }
    std::fs::write(format!("{OUT}/consistency_{site_name}_{tag}.json"), serde_json::to_string_pretty(&json!({"site": site_name, "tag": tag, "tail": o0.tail, "refspp": spp, "rows": out})).unwrap()).unwrap();
}

/// Realism views: the framings scored against the reference photos.
fn views(a: &Args, site_name: &str, w: u32, h: u32) {
    let o = opts(a);
    let site = load_site(site_name, o.tail >= 2);
    let gpu = Gpu::new(w, h, 2);
    gpu.set_site(&site);
    let tag = a.s("tag", "base");
    let dir = PathBuf::from(format!("{OUT}/views/{tag}"));
    std::fs::create_dir_all(&dir).unwrap();
    // (name, distance m, elevation deg, azimuth deg, target offset m)
    let vs = [("near", 3.0, 50.0, 120.0, (0.0, 0.0)), ("near2", 2.2, 60.0, 200.0, (3.1, -1.7)), ("close", 0.6, 75.0, 140.0, (-1.3, 2.2)), ("close2", 0.4, 80.0, 60.0, (2.4, 1.9))];
    for (name, d, el, az, off) in vs {
        let foot = d * pix_angle(h);
        let z = height_at(&gpu, &site, &o, off.0, off.1, foot);
        let cam = cam_at(&site, DVec3::new(off.0, off.1, z), d, el, az);
        let mut g = globals(&site, &gpu, &cam, &o);
        g.sky[0] = auto_exposure(&gpu, &g);
        let (_, img) = gpu.render(&g, 1, true);
        save_png(dir.join(format!("{site_name}_{name}.png")).to_str().unwrap(), w, h, &img.unwrap());
    }
    println!("views {site_name} {tag} -> {}", dir.display());
}

/// Determinism: repeat renders byte-identical, and grain identities on a probe
/// grid identical across two dispatches and two seeds differ.
fn determinism(a: &Args, site_name: &str) {
    let site = load_site(site_name, true);
    let gpu = Gpu::new(640, 360, 2);
    gpu.set_site(&site);
    let o = opts(a);
    let (tx, ty) = find_target(&gpu, &site, &o);
    let mut same = 0;
    let n = 5;
    for k in 0..n {
        let cam = descent_cam(&site, &gpu, &o, tx, ty, k as f64 / (n - 1) as f64);
        let g = globals(&site, &gpu, &cam, &o);
        let (_, i1) = gpu.render(&g, 1, true);
        let (_, i2) = gpu.render(&g, 1, true);
        if i1 == i2 {
            same += 1;
        }
    }
    let mut g = Globals { iflags: [site.n_oct, o.seed, 0, 1], cam_fwd: [0.0, 0.0, 0.0, 1.0], sky: [1.0, site.slope_tan as f32, site.n_terr as f32, 0.0], lod: [2.0, 6.0, 0.0, 0.0], imode: [3, 999, 0, 0], ..Default::default() };
    g.probe = [-0.5, -0.5, 0.001, 1024.0];
    let p1 = gpu.probe(&g, 1024);
    let p2 = gpu.probe(&g, 1024);
    let ids_equal = p1.iter().zip(p2.iter()).all(|(a, b)| a[1] == b[1] && a[2].to_bits() == b[2].to_bits());
    println!("determinism {site_name}: repeat renders identical {same}/{n}; grain ids on 1024^2 probe identical: {ids_equal}");
}

/// S10b profiling mode: per-pass GPU ms (split passes) at fixed descent
/// distances, plus per-pixel evaluation counts. Untimed warm-up first (time
/// based), heater pass before each frame, `reps` frames per distance, the
/// median per pass is reported. Also checks the split image equals main_img.
fn profile(a: &Args, site_name: &str, w: u32, h: u32) {
    let site = load_site(site_name, true);
    let reps = a.u("reps", 5);
    let mut gpu = Gpu::new(w, h, 2);
    gpu.heat_ms = a.f("heat", 3.0);
    gpu.set_site(&site);
    let o = opts(a);
    let tag = a.s("tag", "prof");
    let (tx, ty) = find_target(&gpu, &site, &o);
    let dists: Vec<f64> = a.s("dists", "10,3,1,0.3,0.1,0.03,0.01,0.003,0.001").split(',').map(|x| x.parse().unwrap()).collect();
    let cam0 = descent_cam(&site, &gpu, &o, tx, ty, 0.0);
    let expo = auto_exposure(&gpu, &globals(&site, &gpu, &cam0, &o));
    // warm-up: untimed, at least `warm` seconds
    let t0 = std::time::Instant::now();
    let mut g0 = globals(&site, &gpu, &cam0, &o);
    g0.sky[0] = expo;
    while t0.elapsed().as_secs_f64() < a.f("warm", 4.0) {
        gpu.render_split(&g0, false, false);
    }
    // the split passes must reproduce main_img (checked at the first distance)
    let mut gm = g0;
    gm.imode[2] &= !(OPT_SPLIT | OPT_CONE);
    let (_, img_mono) = gpu.render(&gm, 1, true);
    let (_, _, img_split) = gpu.render_split(&g0, false, true);
    let same = img_mono == img_split;
    let ndiff = img_mono.as_ref().unwrap().chunks(4).zip(img_split.as_ref().unwrap().chunks(4)).filter(|(a, b)| a != b).count();
    let frac_diff = ndiff as f64 / (w * h) as f64;
    let mut rows = Vec::new();
    for &d in &dists {
        let t = (-(d / 10.0).log10() / 4.0).clamp(0.0, 1.0);
        let cam = descent_cam(&site, &gpu, &o, tx, ty, t);
        let mut g = globals(&site, &gpu, &cam, &o);
        g.sky[0] = expo;
        let (_, st, _) = gpu.render_split(&g, true, false);
        let st = st.unwrap();
        let mut per: Vec<Vec<f64>> = vec![Vec::new(); SPLIT_PASSES.len()];
        let mut mono = Vec::new();
        for _ in 0..reps {
            let (tm, _, _) = gpu.render_split(&g, false, false);
            for (k, x) in tm.iter().enumerate() {
                per[k].push(*x);
            }
            let (tmono, _) = gpu.render(&g, 1, false);
            mono.push(tmono[0]);
        }
        let med = |v: &mut Vec<f64>| {
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            v[v.len() / 2]
        };
        let pm: Vec<f64> = per.iter_mut().map(med).collect();
        let mm = med(&mut mono);
        let wall_ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() * 1e3;
        println!(
            "profile {site_name} {tag} {w}x{h} d={d:<6} frame {mm:8.3} ms | split {} | sum {:8.3} | per px: march hev {:.1} (max {:.0}) oev {:.3} steps {:.1}, surf oev {:.1}",
            SPLIT_PASSES.iter().zip(pm.iter()).map(|(n, x)| format!("{}={x:.3}", &n[2..])).collect::<Vec<_>>().join(" "),
            pm.iter().sum::<f64>(),
            st[0],
            st[4],
            st[1],
            st[3],
            st[2]
        );
        rows.push(json!({"dist": d, "mono_ms": mm, "pass_ms": SPLIT_PASSES.iter().zip(pm.iter()).map(|(n, x)| (n.to_string(), json!(x))).collect::<serde_json::Map<_, _>>(), "stats": st, "wall_ms": wall_ms}));
    }
    println!("profile {site_name} {tag}: split image identical to main_img: {same} (pixels differing {:.4}%)", frac_diff * 100.0);
    std::fs::write(format!("{OUT}/profile_{site_name}_{tag}.json"), serde_json::to_string_pretty(&json!({"site": site_name, "tag": tag, "w": w, "h": h, "reps": reps, "split_equals_mono": same, "frac_px_differ": frac_diff, "rows": rows, "adapter": gpu.adapter})).unwrap()).unwrap();
}

/// S16b (the Dive below the valley floor): PNG frames along a camera path given on the
/// command line, for the fly-in montage. Distance log-uniform from --d0 to --d1 (m), elevation
/// above the slope and azimuth (camera side, deg) linear from --e0/--az0 to --e1/--az1, over
/// --frames N frames of which --from..--to are written to --dir; skips existing frames.
/// Exposure is fixed for the segment (auto exposure of frame 0, or --expo).
fn s16b(a: &Args, site_name: &str, w: u32, h: u32) {
    let site = load_site(site_name, true);
    let gpu = Gpu::new(w, h, 2);
    gpu.set_site(&site);
    let o = opts(a);
    let (tx, ty) = find_target(&gpu, &site, &o);
    let n = a.u("frames", 120);
    let (d0, d1) = (a.f("d0", 2.0), a.f("d1", 0.01));
    let (e0, e1, az0, az1) = (a.f("e0", 60.0), a.f("e1", 80.0), a.f("az0", 275.0), a.f("az1", 275.0));
    let dir = a.s("dir", &format!("{OUT}/s16b"));
    std::fs::create_dir_all(&dir).unwrap();
    let cam_t = |t: f64| {
        let d = d0 * (d1 / d0).powf(t);
        let foot = d * pix_angle(h);
        let z = height_at(&gpu, &site, &o, tx, ty, foot);
        cam_at(&site, DVec3::new(tx, ty, z), d, e0 + (e1 - e0) * t, az0 + (az1 - az0) * t)
    };
    let expo = if a.kv.contains_key("expo") { a.f("expo", 1.0) as f32 } else { auto_exposure(&gpu, &globals(&site, &gpu, &cam_t(0.0), &o)) };
    let mut times = Vec::new();
    for i in a.u("from", 0)..a.u("to", n).min(n) {
        let path = format!("{dir}/f{i:05}.png");
        if std::path::Path::new(&path).exists() {
            continue;
        }
        let t = if n > 1 { i as f64 / (n - 1) as f64 } else { 0.0 };
        let cam = cam_t(t);
        let mut g = globals(&site, &gpu, &cam, &o);
        g.sky[0] = expo;
        let (tm, img) = gpu.render(&g, 1, true);
        times.push(tm[0]);
        save_png(&path, w, h, &img.unwrap());
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p = |q: f64| if times.is_empty() { 0.0 } else { times[((q * times.len() as f64) as usize).min(times.len() - 1)] };
    println!("s16b {site_name} {w}x{h} frames {} expo {expo} gpu ms p50 {:.3} max {:.3} (1 rep, shared GPU: not a timing run) ({})", times.len(), p(0.5), p(1.0), gpu.adapter);
}
