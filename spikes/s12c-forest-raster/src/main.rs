//! Spike S12: a conifer forest from 16 km to 0.3 m.
//!   s12 lib                                   grow trees, G0/G1/G2 + BVHs, voxel mips, phase table (cached)
//!   s12 ref  <tag> [opts]                     brute-force path-traced reference (G0 everywhere)
//!   s12 eng  <tag> [opts]                     engine LOD render
//!   s12 bake                                  far-field stand table from the volume level (tile renders)
//!   s12 bench <tag> [opts]                    timed approach 16 km -> 0.3 m (run under tools/gpu-lock)
//!   s12 pop  <tag> [opts]                     handoff steps and popping along the approach
//! opts: --dist m  --sun side60|low20|hot40  --obs cam|eye  --spp n  --frames n  --level l
//!       --c px  --fstart m  --fwidth m  --res WxH  --nof  --mipbias b  --step f

mod forest;
mod gpu;
mod ctest;
mod growth;
mod kfit;
mod sfit;

use gpu::{Gpu, Uni};
use std::path::PathBuf;

pub fn data_dir() -> PathBuf {
    let p = PathBuf::from(std::env::var("STW_DATA").unwrap_or("/data/stw".into())).join(std::env::var("S12B_DIR").unwrap_or("spikes/s12b".into()));
    std::fs::create_dir_all(p.join("img")).unwrap();
    p
}

fn lib_path() -> PathBuf {
    // v2: wood share by projected area; v3: S5c growth; v4: wood share of first hits (e12)
    data_dir().join("library-v4.bin")
}

pub fn library() -> forest::Library {
    if let Some(l) = forest::Library::load(&lib_path()) {
        return l;
    }
    let t0 = std::time::Instant::now();
    let mut l = forest::Library::load(&data_dir().join("library-v3.bin")).unwrap_or_else(forest::build_library);
    for i in 0..l.variants.len() {
        sfit::visible_wood(&l.variants[i], &mut l.vols[i]);
    }
    eprintln!("library built in {:.1} s", t0.elapsed().as_secs_f64());
    l.save(&lib_path());
    l
}

fn cmd_lib() {
    let l = library();
    let mut tot = [0usize; 3];
    let mut area = 0.0;
    for (i, v) in l.variants.iter().enumerate() {
        let vol = &l.vols[i];
        let nz = vol.data[0].iter().filter(|d| d[0] + d[1] + d[2] > 0.0).count();
        println!(
            "variant {i}: h {:.2} m  box x {:.2}..{:.2} y {:.2}..{:.2}  needles {}  wood {}  needle area {:.1} m2  prims G0/G1/G2 {}/{}/{}  bvh nodes {}  vox {:?} nonempty {}",
            v.height, v.bmin[0], v.bmax[0], v.bmin[1], v.bmax[1], v.needles, v.wood, v.needle_area, v.prims[0].len(), v.prims[1].len(), v.prims[2].len(), v.nodes[0].len(), vol.dims[0], nz
        );
        for k in 0..3 {
            tot[k] += v.prims[k].len();
        }
        area += v.needle_area;
    }
    let lai = area / l.variants.len() as f64 * forest::SURVIVAL as f64 / (forest::CELL as f64 * forest::CELL as f64);
    println!("total prims G0/G1/G2: {:?}  grow {:.1} s  stand LAI (one-sided needle area / ground) {:.2}", tot, l.grow_secs, lai);
    for iv in [0usize, 8, 16, 24, 31] {
        let p = l.phase[forest::PH_L * iv];
        println!("mu_v {:+.2}: G_needle {:.3}", (iv as f64 + 0.5) / 32.0 * 2.0 - 1.0, p[3]);
    }
}

// ------------------------------------------------------------------ scene

pub const PITCH_DEG: f64 = -40.0;
pub const LADDER: [f64; 7] = [16000.0, 4000.0, 1000.0, 200.0, 30.0, 3.0, 0.3];
pub const SUN_E: [f32; 3] = [3.0, 2.91, 2.76];
pub const SKY_L: [f32; 3] = [0.10, 0.13, 0.20];

fn view_dir() -> [f64; 3] {
    let p = PITCH_DEG.to_radians();
    [p.cos(), 0.0, p.sin()]
}

pub fn sun_dir(name: &str) -> [f64; 3] {
    let (el, az): (f64, f64) = match name {
        "side60" => (60.0, 90.0),
        "low20" => (20.0, 135.0),
        "hot40" => (40.0, 180.0),
        _ => panic!("sun {name}"),
    };
    let (e, a) = (el.to_radians(), az.to_radians());
    [e.cos() * a.cos(), e.cos() * a.sin(), e.sin()]
}

/// CPU closest hit through G0 near the origin (target search only).
fn cpu_trace(lib: &forest::Library, o: [f32; 3], d: [f32; 3]) -> Option<(f32, u32)> {
    let mut best: Option<(f32, u32)> = None;
    for j in -8..8 {
        for i in -8..8 {
            let t = forest::inst(i, j, lib.variants.len() as u32);
            if !t.exists {
                continue;
            }
            let (c, s) = (t.rot.cos(), t.rot.sin());
            let q = [o[0] - t.pos[0], o[1] - t.pos[1]];
            let lo = [(c * q[0] + s * q[1]) / t.scale, (-s * q[0] + c * q[1]) / t.scale, o[2] / t.scale];
            let ld = [(c * d[0] + s * d[1]) / t.scale, (-s * d[0] + c * d[1]) / t.scale, d[2] / t.scale];
            let v = &lib.variants[t.variant as usize];
            let mut stack = vec![0usize];
            while let Some(ni) = stack.pop() {
                let n = v.nodes[0][ni];
                // slab test
                let mut t0 = 0.0f32;
                let mut t1 = best.map(|b| b.0).unwrap_or(1e30);
                for k in 0..3 {
                    let inv = 1.0 / ld[k];
                    let (a, b) = ((n.min[k] - lo[k]) * inv, (n.max[k] - lo[k]) * inv);
                    t0 = t0.max(a.min(b));
                    t1 = t1.min(a.max(b));
                }
                if t0 > t1 {
                    continue;
                }
                if n.n > 0 {
                    for p in &v.prims[0][n.a as usize..(n.a + n.n) as usize] {
                        let tm = best.map(|b| b.0).unwrap_or(1e30);
                        if let Some(th) = forest::hit_prim(p, lo, ld, 1e-5, tm) {
                            best = Some((th, p.kind));
                        }
                    }
                } else {
                    stack.push(n.a as usize);
                    stack.push(n.a as usize + 1);
                }
            }
        }
    }
    best
}

/// Target: the first needle hit along the view direction through a point above the origin.
pub fn target(lib: &forest::Library) -> [f64; 3] {
    let d = view_dir();
    for k in 0..40 {
        let off = k as f64 * 0.37;
        let p0 = [off, 0.4 * off, 7.0];
        let o = [p0[0] - d[0] * 60.0, p0[1] - d[1] * 60.0, p0[2] - d[2] * 60.0];
        if let Some((t, kind)) = cpu_trace(lib, [o[0] as f32, o[1] as f32, o[2] as f32], [d[0] as f32, d[1] as f32, d[2] as f32]) {
            let p = [o[0] + d[0] * t as f64, o[1] + d[1] * t as f64, o[2] + d[2] * t as f64];
            if kind == 0 && p[2] > 6.0 {
                return p;
            }
        }
    }
    panic!("no target");
}

#[derive(Clone)]
pub struct Opts {
    pub dist: f64,
    pub sun: String,
    pub obs: String,
    pub spp: u32,
    pub frames: u32,
    pub level: f32,
    pub c: f32,
    pub fstart: f32,
    pub fwidth: f32,
    pub res: Option<(u32, u32)>,
    pub nof: bool,
    pub mipbias: f32,
    pub step: f32,
    pub lod_dist: Option<f64>,
    pub seed: u32,
    pub direct: bool,
    pub lod_h: Option<u32>,
    pub noshadow: bool,
    pub nocontact: bool,
    pub nocal: bool,
    pub xflags: u32,
    pub latlas: bool,
    pub fade: f32,
    pub awiden: bool,
    pub skip: bool,
    pub gsky: bool,
}

impl Opts {
    fn parse(a: &[String]) -> Opts {
        let mut o = Opts { dist: 200.0, sun: "side60".into(), obs: "cam".into(), spp: 64, frames: 1, level: -1.0, c: 1.0, fstart: 2500.0, fwidth: 1500.0, res: None, nof: false, mipbias: 0.0, step: 0.6, lod_dist: None, seed: 0, direct: false, lod_h: None, noshadow: false, nocontact: false, nocal: false, xflags: 0, latlas: false, fade: 0.0, awiden: false, skip: false, gsky: false };
        let mut i = 0;
        while i < a.len() {
            let v = a.get(i + 1).cloned().unwrap_or_default();
            match a[i].as_str() {
                "--dist" => o.dist = v.parse().unwrap(),
                "--sun" => o.sun = v,
                "--obs" => o.obs = v,
                "--spp" => o.spp = v.parse().unwrap(),
                "--frames" => o.frames = v.parse().unwrap(),
                "--level" => o.level = v.parse().unwrap(),
                "--c" => o.c = v.parse().unwrap(),
                "--fstart" => o.fstart = v.parse().unwrap(),
                "--fwidth" => o.fwidth = v.parse().unwrap(),
                "--mipbias" => o.mipbias = v.parse().unwrap(),
                "--step" => o.step = v.parse().unwrap(),
                "--lod-dist" => o.lod_dist = Some(v.parse().unwrap()),
                "--lod-h" => o.lod_h = Some(v.parse().unwrap()),
                "--seed" => o.seed = v.parse().unwrap(),
                "--xflags" => o.xflags = v.parse().unwrap(),
                "--fade" => o.fade = v.parse().unwrap(),
                "--res" => {
                    let (w, h) = v.split_once('x').unwrap();
                    o.res = Some((w.parse().unwrap(), h.parse().unwrap()));
                }
                "--nof" => {
                    o.nof = true;
                    i += 1;
                    continue;
                }
                "--direct" => {
                    o.direct = true;
                    i += 1;
                    continue;
                }
                "--nocontact" => {
                    o.nocontact = true;
                    i += 1;
                    continue;
                }
                "--nocal" => {
                    o.nocal = true;
                    i += 1;
                    continue;
                }
                "--gcone" => {
                    o.xflags |= 32768;
                    i += 1;
                    continue;
                }
                "--gsky" => {
                    o.gsky = true;
                    i += 1;
                    continue;
                }
                "--skip" => {
                    o.skip = true;
                    i += 1;
                    continue;
                }
                "--awiden" => {
                    o.awiden = true;
                    i += 1;
                    continue;
                }
                "--latlas" => {
                    o.latlas = true;
                    i += 1;
                    continue;
                }
                "--igrid" => {
                    o.xflags |= 1 << 17;
                    i += 1;
                    continue;
                }
                "--ktex" => {
                    o.xflags |= 1 << 18;
                    i += 1;
                    continue;
                }
                "--mjit" => {
                    o.xflags |= 1 << 19;
                    i += 1;
                    continue;
                }
                "--cone1" => {
                    o.xflags |= 1 << 24;
                    i += 1;
                    continue;
                }
                "--r2d" => {
                    o.xflags |= 1 << 25;
                    i += 1;
                    continue;
                }
                "--rnear" => {
                    o.xflags |= 1 << 26;
                    i += 1;
                    continue;
                }
                "--rauto" => {
                    o.xflags |= 1 << 27;
                    i += 1;
                    continue;
                }
                "--tshadow" => {
                    o.xflags |= 1 << 29;
                    i += 1;
                    continue;
                }
                "--trt" => {
                    o.xflags |= 1 << 23;
                    i += 1;
                    continue;
                }
                "--nbl" => {
                    o.xflags |= 1 << 21;
                    i += 1;
                    continue;
                }
                "--raster" => {
                    o.xflags |= 1 << 20;
                    i += 1;
                    continue;
                }
                "--noshadow" => {
                    o.noshadow = true;
                    i += 1;
                    continue;
                }
                x => panic!("unknown option {x}"),
            }
            i += 2;
        }
        o
    }
    pub fn res(&self) -> (u32, u32) {
        self.res.unwrap_or(if self.obs == "eye" { (960, 540) } else { (1920, 1080) })
    }
    pub fn vfov_deg(&self) -> f64 {
        if self.obs == "eye" { 9.0 } else { 60.0 }
    }
}

/// S12c: camera height (m above the ground) from which --rauto uses compute raster visibility
const RAUTO_Z: f64 = 20.0;
pub fn make_uni(g: &Gpu, tgt: [f64; 3], o: &Opts) -> Uni {
    let d = view_dir();
    let cam = [tgt[0] - d[0] * o.dist, tgt[1] - d[1] * o.dist, tgt[2] - d[2] * o.dist];
    let ld = o.lod_dist.unwrap_or(o.dist);
    let lcam = [tgt[0] - d[0] * ld, tgt[1] - d[1] * ld, tgt[2] - d[2] * ld];
    let right = [0.0, -1.0, 0.0]; // d x z for d in the xz plane, looking +x
    let (w, h) = (g.w, g.h);
    let thf = (o.vfov_deg().to_radians() * 0.5).tan();
    // LOD pixel angle: of the rendered image, or of --lod-h rows (render below 1080p, select LOD for 1080p)
    let pix = 2.0 * thf / o.lod_h.unwrap_or(h) as f64;
    let s = sun_dir(&o.sun);
    let sun_r: f64 = 0.2666f64.to_radians();
    let mut u = g.base_uni();
    let f = |v: [f64; 3], w: f64| [v[0] as f32, v[1] as f32, v[2] as f32, w as f32];
    u.cam_pos = f(cam, pix);
    u.cam_fwd = f(d, thf);
    u.cam_right = f(right, w as f64 / h as f64);
    let upv = [right[1] * d[2] - right[2] * d[1], right[2] * d[0] - right[0] * d[2], right[0] * d[1] - right[1] * d[0]];
    u.cam_up = f(upv, 0.0);
    u.lod_pos = f(lcam, o.c as f64);
    u.sun = f(s, sun_r.cos());
    u.sun_e = [SUN_E[0], SUN_E[1], SUN_E[2], sun_r as f32];
    u.sky = [SKY_L[0], SKY_L[1], SKY_L[2], 0.0];
    u.lodp = [o.level, o.fstart, o.fwidth, o.mipbias];
    u.misc[2] = (if o.nof { 1 } else { 0 }) | (if o.direct { 8 } else { 0 }) | (if o.noshadow { 16 } else { 0 }) | (if o.nocontact { 32 } else { 0 }) | (if o.nocal { 64 } else { 0 }) | (if o.latlas { 2048 } else { 0 }) | (if o.awiden { 4096 } else { 0 }) | (if o.skip { 8192 } else { 0 }) | (if o.gsky { 16384 } else { 0 }) | o.xflags;
    if cam[2] >= (o.fstart + o.fwidth) as f64 && o.fstart > 0.0 {
        // S12c: every ground hit is at least the camera height away, so the whole frame is stand
        // material F: no per-frame pre-pass (instance grid, raster) is needed (fixed-cost cap, ADR 0017)
        u.misc[2] &= !((1 << 17) | (1 << 27));
        if u.misc[2] & 2048 != 0 && !o.nof {
            u.misc[2] |= 1 << 28; // F-only kernel (eng2's register footprint costs F pixels 2x, c05)
        }
    }
    if u.misc[2] & (1 << 27) != 0 && cam[2] > RAUTO_Z {
        // S12c --rauto: compute raster primary visibility (with the 2D footprint test) when the camera
        // is above the canopy (c03c: faster from 1 km to 30 m); per-pixel BVH trace inside the stand
        // (c03c/c04a: raster loses there, big prims)
        u.misc[2] |= (1 << 20) | (1 << 25);
    }
    u.misc2[1] = o.step;
    u.misc2[3] = 0.0014; // needle width (S5b species table)
    u.atlas[3] = o.fade; // S12b fade window (eng2 only; 0 = abrupt as S12)
    let _ = o.seed;
    u
}

fn srgb(x: f32) -> u8 {
    let x = x.clamp(0.0, 1.0);
    let y = if x <= 0.0031308 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
    (y * 255.0 + 0.5) as u8
}

pub fn save(tag: &str, w: u32, h: u32, px: &[f32], meta: serde_json::Value) {
    let dir = data_dir().join("img");
    let mut b = Vec::with_capacity(8 + px.len() * 4);
    b.extend(w.to_le_bytes());
    b.extend(h.to_le_bytes());
    b.extend(bytemuck::cast_slice(px));
    std::fs::write(dir.join(format!("{tag}.f32")), b).unwrap();
    std::fs::write(dir.join(format!("{tag}.json")), meta.to_string()).unwrap();
    let k = 7.0;
    let mut img = image::RgbImage::new(w, h);
    for (i, p) in img.pixels_mut().enumerate() {
        let q = &px[i * 8..i * 8 + 8];
        *p = image::Rgb([srgb(q[0] * k), srgb(q[1] * k), srgb(q[2] * k)]);
    }
    img.save(dir.join(format!("{tag}.png"))).unwrap();
}

fn cmd_render(reference: bool, tag: &str, a: &[String]) {
    let o = Opts::parse(a);
    let lib = library();
    let tgt = target(&lib);
    let (w, h) = o.res();
    let mut g = Gpu::new(&lib, w, h);
    let mut o = o;
    // the bake also carries the V calibration, so load it even with --nof
    if !reference && !load_ftab(&mut g) && !o.nof {
        eprintln!("no far-field table: F off, V uncalibrated");
        o.nof = true;
    }
    let u = make_uni(&g, tgt, &o);
    if o.latlas {
        eprintln!("light atlas baked in {:.2} s", g.bake_light(&u, 1));
    }
    let t0 = std::time::Instant::now();
    let n = if reference { o.spp } else { o.frames };
    let first = o.seed * 100_000;
    if first > 0 {
        // offset sample index: clear explicitly then accumulate
        g.run(reference, &u, 0, 0);
    }
    let mut done = 0;
    while done < n {
        let b = (n - done).min(16);
        g.run(reference, &u, first + done, b);
        done += b;
        if reference && t0.elapsed().as_secs() > 5 {
            eprint!("\r{tag}: {done}/{n} spp, {:.0} s", t0.elapsed().as_secs_f64());
        }
    }
    let secs = t0.elapsed().as_secs_f64();
    let px = g.readback();
    eprintln!("\n{tag}: {} {}x{} n={} in {:.1} s, target {:?}", if reference { "ref" } else { "eng" }, w, h, n, secs, tgt);
    if !reference && o.xflags & (1 << 20) != 0 {
        eprintln!("{tag}: raster trees/segs/wgs/big {:?}", g.raster_stats());
    }
    let meta = serde_json::json!({
        "tag": tag, "reference": reference, "dist": o.dist, "sun": o.sun, "obs": o.obs, "w": w, "h": h,
        "samples": n, "seconds": secs, "level": o.level, "c": o.c, "fstart": o.fstart, "fwidth": o.fwidth,
        "nof": o.nof, "direct": o.direct, "mipbias": o.mipbias, "step": o.step, "lod_dist": o.lod_dist, "lod_h": o.lod_h, "seed": o.seed,
        "target": tgt, "vfov": o.vfov_deg(), "pitch": PITCH_DEG,
    });
    save(tag, w, h, &px, meta);
}

/// S12c: many engine renders in one process (library loaded once, light atlas rebaked per sun):
///   ladder <prefix> --suns side60,low20 --dists 200,30 [--obs cam] [opts]   (tags <prefix>-<obs>-<sun>-<dist>,
/// 960x540 with LOD for 1080p and 64 jittered frames unless --res / --frames / --lod-h say otherwise; existing tags skipped)
fn cmd_ladder(prefix: &str, a: &[String]) {
    let mut suns = vec!["side60".to_string(), "low20".into(), "hot40".into()];
    let mut dists: Vec<String> = LADDER.iter().map(|d| format!("{d}")).collect();
    let mut rest: Vec<String> = Vec::new();
    let mut i = 0;
    while i < a.len() {
        match a[i].as_str() {
            "--suns" => { suns = a[i + 1].split(',').map(|x| x.to_string()).collect(); i += 2; }
            "--dists" => { dists = a[i + 1].split(',').map(|x| x.to_string()).collect(); i += 2; }
            _ => { rest.push(a[i].clone()); i += 1; }
        }
    }
    let mut o = Opts::parse(&rest);
    if o.res.is_none() { o.res = Some((960, 540)); }
    if o.frames == 1 { o.frames = 64; }
    if o.lod_h.is_none() && o.obs == "cam" { o.lod_h = Some(1080); }
    let lib = library();
    let tgt = target(&lib);
    let (w, h) = o.res();
    let mut g = Gpu::new(&lib, w, h);
    if !load_ftab(&mut g) && !o.nof {
        eprintln!("no far-field table: F off, V uncalibrated");
        o.nof = true;
    }
    for sun in &suns {
        let todo: Vec<&String> = dists.iter().filter(|d| !data_dir().join("img").join(format!("{prefix}-{}-{sun}-{d}.f32", o.obs)).exists()).collect();
        if todo.is_empty() { continue; }
        let mut os = o.clone();
        os.sun = sun.clone();
        if os.latlas {
            eprintln!("light atlas ({sun}) baked in {:.2} s", g.bake_light(&make_uni(&g, tgt, &os), 1));
        }
        for d in todo {
            let tag = format!("{prefix}-{}-{sun}-{d}", o.obs);
            os.dist = d.parse().unwrap();
            let u = make_uni(&g, tgt, &os);
            let t0 = std::time::Instant::now();
            let mut done = 0;
            while done < os.frames {
                let b = (os.frames - done).min(16);
                g.run(false, &u, done, b);
                done += b;
            }
            let secs = t0.elapsed().as_secs_f64();
            let px = g.readback();
            eprintln!("{tag}: eng {w}x{h} n={} in {secs:.1} s", os.frames);
            let meta = serde_json::json!({
                "tag": tag, "reference": false, "dist": os.dist, "sun": os.sun, "obs": os.obs, "w": w, "h": h,
                "samples": os.frames, "seconds": secs, "level": os.level, "c": os.c, "fstart": os.fstart, "fwidth": os.fwidth,
                "nof": os.nof, "mipbias": os.mipbias, "step": os.step, "lod_h": os.lod_h, "args": rest,
                "target": tgt, "vfov": os.vfov_deg(), "pitch": PITCH_DEG,
            });
            save(&tag, w, h, &px, meta);
        }
    }
}

// ------------------------------------------------------------------ far-field bake

pub const F_NS: u32 = 8; // mu_s bins
pub const F_NV: u32 = 8; // mu_v bins
pub const F_NP: u32 = 9; // dphi bins

fn ftab_path() -> PathBuf {
    // v3: F from 5 cm G0 tiles + V calibration per mip; v5: stable twig intersection (S12).
    // S12b: S12B_FTAB=ftab-b2.bin is the same bake rendered by eng2 (light atlas)
    data_dir().join(std::env::var("S12B_FTAB").unwrap_or("ftab-v5.bin".into()))
}

/// Far-field stand material and volume-level radiance calibration, from orthographic tile
/// renders (two 38.4 m tiles at 5 cm pixels, 768 x 768, one sample per pixel) for every
/// (mu_s, mu_v, dphi) bin:
/// - F table: tile mean radiance of G0 (every needle, contact shadows) per unit sun irradiance
///   (BRF / pi) and view coverage; sun off with a uniform sky gives the white-sky factor per mu_v.
/// - V calibration per mip m: the volume level is rendered at the same pixels with the
///   footprint of mip m (pixel S0 2^m for mip choice and cone radius); both images are box
///   filtered to S0 2^m pixels and the calibration is G0 / V crown radiance over coarse pixels
///   fully covered in both (R per footprint, ADR 0010 rule 9: fitted against the finer level on
///   rendered output), on the first tile. Per direction for the sun term, per mu_v for the sky term.
/// Structure and optics only: the sun direction and sky radiance stay runtime inputs (rule 4).
fn cmd_bake(a: &[String]) {
    let o = Opts::parse(&a.iter().enumerate().filter(|(i, x)| *x != "--merge" && *x != "--row" && (*i == 0 || a[*i - 1] != "--row")).map(|(_, x)| x.clone()).collect::<Vec<_>>());
    let lib = library();
    let n: u32 = std::env::var("S12_BAKE_N").ok().and_then(|s| s.parse().ok()).unwrap_or(768);
    let g = Gpu::new(&lib, n, n);
    let half = 0.5 * n as f64 * forest::S0 as f64;
    let t0 = std::time::Instant::now();
    let bake2 = std::env::var("S12B_FTAB").is_ok();
    // S12b: the light atlas depends on the sun direction, so it is baked once per direction
    let light_for = |mus: f64, dphi: f64| {
        if bake2 {
            let ss = (1.0 - mus * mus).max(0.0).sqrt();
            let mut u = g.base_uni();
            u.sun = [(ss * dphi.cos()) as f32, (ss * dphi.sin()) as f32, mus as f32, 0.2666f64.to_radians().cos() as f32];
            u.sun_e = [1.0, 1.0, 1.0, 0.2666f32.to_radians()];
            g.bake_light(&u, 1);
        }
    };
    let nt = (F_NS * F_NV * F_NP) as usize;
    let nm = forest::NMIP;
    let mut tab = vec![[1f32; 4]; (1 + nm) * nt]; // F, then V calibration per mip
    let mut ws = vec![[1f32; 4]; F_NV as usize * (1 + nm)]; // white-sky factor, then sky calibration per mip
    // per-pixel (rgb, coverage) of both tiles; `fp` = footprint used for LOD and cones
    let render = |mus: f64, muv: f64, dphi: f64, sun_on: bool, level: f32, fp: f64, tiles: usize| -> Vec<[f32; 4]> {
        let mut px_all = Vec::with_capacity(tiles * (n * n) as usize);
        for off in [[0.0, 0.0], [117.3, -71.9]].iter().take(tiles) {
            let sv = (1.0 - muv * muv).max(0.0).sqrt();
            let d = [-sv, 0.0, -muv]; // camera looks along d; view direction v = -d has azimuth 0
            let ss = (1.0 - mus * mus).max(0.0).sqrt();
            let sun = [ss * dphi.cos(), ss * dphi.sin(), mus];
            // camera 10 m above the tile centre (16 m, over the canopy) along the view ray (orthographic, so only f32
            // precision depends on it; 3000 m darkened G0 by 25% through self-shadowing)
            let dist: f64 = std::env::var("S12_BAKE_DIST").ok().and_then(|s| s.parse().ok()).unwrap_or(10.0 / muv);
            let ctr = [off[0], off[1], 6.0];
            let cam = [ctr[0] - d[0] * dist, ctr[1] - d[1] * dist, ctr[2] - d[2] * dist];
            let mut right = [d[1], -d[0], 0.0]; // d x z
            let rl = (right[0] * right[0] + right[1] * right[1]).sqrt();
            if rl < 1e-6 {
                right = [0.0, -1.0, 0.0];
            } else {
                right = [right[0] / rl, right[1] / rl, 0.0];
            }
            let up = [right[1] * d[2] - right[2] * d[1], right[2] * d[0] - right[0] * d[2], right[0] * d[1] - right[1] * d[0]];
            let f = |v: [f64; 3], x: f64| [v[0] as f32, v[1] as f32, v[2] as f32, x as f32];
            let mut u = g.base_uni();
            u.cam_pos = f(cam, fp / dist);
            u.cam_fwd = f(d, 0.0);
            u.cam_right = f(right, 1.0);
            u.cam_up = f(up, half);
            u.lod_pos = f(cam, 1.0);
            u.sun = f(sun, 0.2666f64.to_radians().cos());
            u.sun_e = if sun_on { [1.0, 1.0, 1.0, 0.2666f32.to_radians()] } else { [0.0, 0.0, 0.0, 0.2666f32.to_radians()] };
            u.sky = if sun_on { [0.0; 4] } else { [1.0, 1.0, 1.0, 0.0] };
            u.lodp = [level, 1e9, 1.0, o.mipbias];
            // F off, V uncalibrated. S12b: the V tiles use eng2 (light atlas, skip, ground sky mean), the G0
            // tiles stay on the S12 path (per-pixel cones), the reference F and the V calibration are fitted
            // to (b10: G0 lit by the atlas carried the atlas's low-sun bias into F, -13 to -16%)
            u.misc[2] = 1 | 64 | if bake2 && level > 0.5 { 2048 | 8192 | 16384 } else { 0 };
            u.misc2[1] = o.step;
            u.misc2[3] = 0.0014;
            g.run(false, &u, 0, 1);
            for p in g.readback().chunks(8) {
                px_all.push([p[0], p[1], p[2], p[4]]);
            }
        }
        px_all
    };
    // box filter by `f` per tile: (rgb, coverage) per coarse pixel
    let down = |px: &[[f32; 4]], f: usize| -> Vec<[f32; 4]> {
        let nn = n as usize;
        let m = nn / f;
        let nt = px.len() / (nn * nn);
        let mut out = vec![[0f32; 4]; nt * m * m];
        for t in 0..nt {
            for y in 0..nn {
                for x in 0..nn {
                    let p = px[t * nn * nn + y * nn + x];
                    let o = &mut out[t * m * m + (y / f) * m + x / f];
                    for c in 0..4 {
                        o[c] += p[c] / (f * f) as f32;
                    }
                }
            }
        }
        out
    };
    let mean = |px: &[[f32; 4]]| -> [f64; 4] {
        let mut a = [0f64; 4];
        for p in px {
            for c in 0..4 {
                a[c] += p[c] as f64 / px.len() as f64;
            }
        }
        a
    };
    // G0 / V crown radiance over coarse pixels covered > 0.99 in both; None if too few
    let ratio = |a: &[[f32; 4]], b: &[[f32; 4]]| -> Option<[f32; 4]> {
        let (mut sa, mut sb, mut k) = ([0f64; 3], [0f64; 3], 0usize);
        for (x, y) in a.iter().zip(b) {
            if x[3] > 0.99 && y[3] > 0.99 {
                for c in 0..3 {
                    sa[c] += x[c] as f64;
                    sb[c] += y[c] as f64;
                }
                k += 1;
            }
        }
        if k < 32 || sb.iter().any(|&v| v <= 0.0) {
            return None;
        }
        Some([(sa[0] / sb[0]) as f32, (sa[1] / sb[1]) as f32, (sa[2] / sb[2]) as f32, k as f32])
    };
    // calibration per mip for one direction; a mip without enough covered pixels takes the finer one
    let cal = |mus: f64, muv: f64, dphi: f64, sun_on: bool, g0: &[[f32; 4]]| -> Vec<[f32; 4]> {
        let mut out: Vec<[f32; 4]> = Vec::new();
        for m in 0..nm {
            let f = 1usize << m;
            let fp = forest::S0 as f64 * f as f64;
            let v = render(mus, muv, dphi, sun_on, 3.0, fp, 1);
            let r = ratio(&down(&g0[..v.len()], f), &down(&v, f)).unwrap_or_else(|| out.last().map(|l| [l[0], l[1], l[2], 0.0]).unwrap_or([1.0, 1.0, 1.0, 0.0]));
            out.push(r);
        }
        out
    };
    let s0 = forest::S0 as f64;
    let mut log = String::new();
    if std::env::var("S12_BAKE_TEST").is_ok() {
        // one direction: tile means and crown ratio (debug for bake precision and masks)
        let g0 = render(0.8125, 0.6875, 1.5708, true, 0.0, s0, 1);
        let v = render(0.8125, 0.6875, 1.5708, true, 3.0, s0, 1);
        println!("bake test n {n}: G0 mean {:?} V mean {:?} crown ratio {:?}", mean(&g0), mean(&v), ratio(&g0, &v));
        return;
    }
    let rows_dir = data_dir().join(match std::env::var("S12B_FTAB") { Ok(f) => format!("bake-rows-{}", f.trim_end_matches(".bin")), Err(_) => "bake-rows-v5".into() });
    std::fs::create_dir_all(&rows_dir).unwrap();
    // --row 3 or --row 1,2,3: only these view-zenith rows (one short GPU-lock hold per call)
    let only: Option<Vec<u32>> = a.iter().position(|x| x == "--row").map(|i| a[i + 1].split(",").map(|v| v.parse().unwrap()).collect());
    if a.iter().any(|x| x == "--merge") {
        // row file = full (tab, ws) arrays in which only that row's entries were written
        for iv in 0..F_NV {
            let Ok(b) = std::fs::read(rows_dir.join(format!("row-{iv}.bin"))) else {
                eprintln!("bake --merge: row {iv} missing");
                return;
            };
            let rt: Vec<[f32; 4]> = bytemuck::pod_collect_to_vec(&b[..tab.len() * 16]);
            let rw: Vec<[f32; 4]> = bytemuck::pod_collect_to_vec(&b[tab.len() * 16..]);
            for (i, v) in rt.iter().enumerate() {
                if (i % nt) as u32 / F_NS % F_NV == iv {
                    tab[i] = *v;
                }
            }
            for (i, v) in rw.iter().enumerate() {
                if i as u32 % F_NV == iv {
                    ws[i] = *v;
                }
            }
            log.push_str(&std::fs::read_to_string(rows_dir.join(format!("row-{iv}.jsonl"))).unwrap_or_default());
        }
        std::fs::write(data_dir().join("bake.jsonl"), &log).unwrap();
        let mut b = Vec::new();
        b.extend(bytemuck::cast_slice(&tab));
        b.extend(bytemuck::cast_slice(&ws));
        std::fs::write(ftab_path(), b).unwrap();
        eprintln!("bake merged {} rows", F_NV);
        return;
    }
    for iv in 0..F_NV {
        if only.as_ref().is_some_and(|r| !r.contains(&iv)) {
            continue;
        }
        log.clear();
        let muv = (iv as f64 + 0.5) / F_NV as f64;
        light_for(0.5, 0.0);
        let g0 = render(0.5, muv, 0.0, false, 0.0, s0, 2);
        let s = mean(&g0);
        ws[iv as usize] = [s[0] as f32, s[1] as f32, s[2] as f32, 0.0];
        let c = cal(0.5, muv, 0.0, false, &g0);
        for m in 0..nm {
            ws[F_NV as usize * (1 + m) + iv as usize] = c[m];
        }
        log.push_str(&format!("{}\n", serde_json::json!({"sky": true, "mu_v": muv, "white_sky": &ws[iv as usize][..3], "C_G0": s[3], "V_cal": c})));
        for is in 0..F_NS {
            let mus = (is as f64 + 0.5) / F_NS as f64;
            for ip in 0..F_NP {
                let dphi = ip as f64 / (F_NP - 1) as f64 * std::f64::consts::PI;
                light_for(mus, dphi);
                let g0 = render(mus, muv, dphi, true, 0.0, s0, 2);
                let r = mean(&g0);
                let i = (is + F_NS * (iv + F_NV * ip)) as usize;
                tab[i] = [(r[0] / mus) as f32, (r[1] / mus) as f32, (r[2] / mus) as f32, r[3] as f32];
                let c = cal(mus, muv, dphi, true, &g0);
                for m in 0..nm {
                    tab[(1 + m) * nt + i] = c[m];
                }
                log.push_str(&format!("{}\n", serde_json::json!({"mu_s": mus, "mu_v": muv, "dphi": dphi, "brf_pi": &tab[i][..3], "C_G0": r[3], "V_cal": c})));
            }
        }
        eprintln!("bake mu_v {muv:.3}: white-sky {:?}  sky cal per mip {:?}  {:.0} s", ws[iv as usize], (0..nm).map(|m| ws[F_NV as usize * (1 + m) + iv as usize]).collect::<Vec<_>>(), t0.elapsed().as_secs_f64());
        let mut b = Vec::new();
        b.extend(bytemuck::cast_slice(&tab));
        b.extend(bytemuck::cast_slice(&ws));
        std::fs::write(rows_dir.join(format!("row-{iv}.bin")), b).unwrap();
        std::fs::write(rows_dir.join(format!("row-{iv}.jsonl")), &log).unwrap();
    }
    if only.is_some() {
        return;
    }
    let mut b = Vec::new();
    b.extend(bytemuck::cast_slice(&tab));
    b.extend(bytemuck::cast_slice(&ws));
    std::fs::write(ftab_path(), b).unwrap();
    eprintln!("baked in {:.1} s", t0.elapsed().as_secs_f64());
}

pub fn load_ftab(g: &mut Gpu) -> bool {
    let Ok(b) = std::fs::read(ftab_path()) else { return false };
    let k = 1 + forest::NMIP;
    let n = k * (F_NS * F_NV * F_NP) as usize;
    if b.len() != (n + k * F_NV as usize) * 16 {
        return false;
    }
    let tab: Vec<[f32; 4]> = bytemuck::pod_collect_to_vec(&b[..n * 16]);
    let ws: Vec<[f32; 4]> = bytemuck::pod_collect_to_vec(&b[n * 16..]);
    g.set_ftab([F_NS, F_NV, k as u32 * F_NP], &tab, &ws);
    true
}

// ------------------------------------------------------------------ approach path: timing and popping

fn approach(n: usize) -> Vec<f64> {
    (0..n).map(|k| 16000.0 * (0.3f64 / 16000.0).powf(k as f64 / (n - 1) as f64)).collect()
}

fn pct(v: &[f64], p: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    s[((s.len() - 1) as f64 * p).round() as usize]
}

fn band_of(d: f64) -> usize {
    let mut best = 0;
    for (i, l) in LADDER.iter().enumerate() {
        if (d.ln() - l.ln()).abs() < (d.ln() - LADDER[best].ln()).abs() {
            best = i;
        }
    }
    best
}

fn cmd_bench(tag: &str, a: &[String]) {
    let quick = a.iter().any(|x| x == "--quick");
    let a: Vec<String> = a.iter().filter(|x| *x != "--quick").cloned().collect();
    let o = Opts::parse(&a);
    let lib = library();
    let tgt = target(&lib);
    let (w, h) = o.res();
    let mut g = Gpu::new(&lib, w, h);
    let has_f = load_ftab(&mut g);
    let nf = if quick { 140 } else { 700 };
    let path = approach(nf);
    let mut ou = o.clone();
    if !has_f {
        ou.nof = true;
    }
    if ou.latlas {
        eprintln!("light atlas baked in {:.2} s", g.bake_light(&make_uni(&g, tgt, &ou), 1));
    }
    // warm-up (untimed): 2 s of heater + frames
    let t0 = std::time::Instant::now();
    while t0.elapsed().as_secs_f64() < 2.0 {
        ou.dist = path[0];
        g.timed_frame(&make_uni(&g, tgt, &ou), true);
    }
    let mut rows = Vec::new();
    let mut csv = String::from("frame,dist,band,gpu_ms,heat_ms,wall_ms,epoch_ms\n");
    let reps = if quick { 1 } else { 2 };
    for rep in 0..reps {
        for (k, d) in path.iter().enumerate() {
            ou.dist = *d;
            let tw = std::time::Instant::now();
            let (ms, hm) = g.timed_frame(&make_uni(&g, tgt, &ou), true);
            let wall = tw.elapsed().as_secs_f64() * 1e3;
            let b = band_of(*d);
            rows.push((b, ms));
            let ep = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() * 1e3;
            csv.push_str(&format!("{},{:.4},{},{:.4},{:.3},{:.3},{:.1}\n", rep * nf + k, d, b, ms, hm, wall, ep));
        }
    }
    std::fs::write(data_dir().join(format!("bench-{tag}.csv")), csv).unwrap();
    let all: Vec<f64> = rows.iter().map(|r| r.1).collect();
    println!("{tag} all: p50 {:.3} p99 {:.3} max {:.3} ms  ({} frames, F {})", pct(&all, 0.5), pct(&all, 0.99), pct(&all, 1.0), all.len(), has_f);
    for (bi, l) in LADDER.iter().enumerate() {
        let v: Vec<f64> = rows.iter().filter(|r| r.0 == bi).map(|r| r.1).collect();
        if !v.is_empty() {
            println!("{tag} band {:>7} m: p50 {:.3} p99 {:.3} ms ({} frames)", l, pct(&v, 0.5), pct(&v, 0.99), v.len());
        }
    }
}

/// Popping (S7 method): each approach frame rendered with its own LOD and with the previous
/// frame's LOD (same camera); pop = |dY'| in 8-bit sRGB levels at fixed exposure k.
fn cmd_pop(tag: &str, a: &[String]) {
    let mut k = 7.0f64;
    let mut nf = 730usize;
    let mut range: Option<(usize, usize)> = None;
    let mut pspp = 1u32; // S12b: jittered frames averaged per image (resolved image; 1 = S12)
    let mut rest = Vec::new();
    let mut i = 0;
    while i < a.len() {
        match a[i].as_str() {
            "--k" => {
                k = a[i + 1].parse().unwrap();
                i += 2;
            }
            "--range" => {
                range = Some((a[i + 1].parse().unwrap(), a[i + 2].parse().unwrap()));
                i += 3;
            }
            "--n" => {
                nf = a[i + 1].parse().unwrap();
                i += 2;
            }
            "--pspp" => {
                pspp = a[i + 1].parse().unwrap();
                i += 2;
            }
            _ => {
                rest.push(a[i].clone());
                i += 1;
            }
        }
    }
    let o = Opts::parse(&rest);
    let lib = library();
    let tgt = target(&lib);
    let (w, h) = o.res();
    let mut g = Gpu::new(&lib, w, h);
    let has_f = load_ftab(&mut g);
    let path = approach(nf);
    let luma = |px: &[f32]| -> Vec<f32> {
        px.chunks(8)
            .map(|p| {
                let y = (0.2126729 * p[0] + 0.7151522 * p[1] + 0.072175 * p[2]) as f64 * k;
                srgb(y as f32) as f32
            })
            .collect()
    };
    let mut ou = o.clone();
    if !has_f {
        ou.nof = true;
    }
    if ou.latlas {
        eprintln!("light atlas baked in {:.2} s", g.bake_light(&make_uni(&g, tgt, &ou), 1));
    }
    let mut prev: Option<Vec<f32>> = None;
    let mut csv = String::from("frame,dist,pop_mean,pop_frac2,motion_mean\n");
    let mut fr = Vec::new();
    let (fa, fb) = range.unwrap_or((0, path.len()));
    for (f, d) in path.iter().enumerate() {
        if f + 1 < fa || f >= fb {
            continue;
        }
        ou.dist = *d;
        ou.lod_dist = None;
        let render = |g: &Gpu, u: &Uni| {
            if pspp <= 1 {
                g.run(false, u, 0, 1);
            } else {
                g.run(false, u, 0, 0);
                g.run(false, u, 1, pspp);
            }
        };
        render(&g, &make_uni(&g, tgt, &ou));
        let cur = luma(&g.readback());
        if f > 0 && f >= fa {
            ou.lod_dist = Some(path[f - 1]);
            render(&g, &make_uni(&g, tgt, &ou));
            let old = luma(&g.readback());
            let n = cur.len() as f64;
            let pm: f64 = cur.iter().zip(&old).map(|(a, b)| (a - b).abs() as f64).sum::<f64>() / n;
            let p2 = cur.iter().zip(&old).filter(|(a, b)| (*a - *b).abs() > 2.0).count() as f64 / n;
            let mm: f64 = cur.iter().zip(prev.as_ref().unwrap()).map(|(a, b)| (a - b).abs() as f64).sum::<f64>() / n;
            csv.push_str(&format!("{f},{d:.4},{pm:.5},{p2:.6},{mm:.4}\n"));
            fr.push(p2);
        }
        prev = Some(cur);
        if f % 50 == 0 {
            eprintln!("pop {f}/{nf} d {d:.2}");
        }
    }
    let name = match range {
        Some((x, y)) => format!("pop-{tag}-{x}-{y}.csv"),
        None => format!("pop-{tag}.csv"),
    };
    std::fs::write(data_dir().join(name), csv).unwrap();
    println!("{tag}: pixels with pop > 2 levels: p99 over frames {:.2e}, max {:.2e}, mean {:.2e}", pct(&fr, 0.99), pct(&fr, 1.0), fr.iter().sum::<f64>() / fr.len() as f64);
}


/// S12b per-band pass profile: at each ladder distance, median GPU ms of N timed frames with one
/// pass switched off at a time (the difference to "all" is that pass's cost, approximately).
fn cmd_prof(tag: &str, a: &[String]) {
    let n: usize = std::env::var("S12_PROF_N").ok().and_then(|s| s.parse().ok()).unwrap_or(6);
    let dists: Vec<f64> = std::env::var("S12_PROF_D").ok().map(|s| s.split(',').map(|x| x.parse().unwrap()).collect()).unwrap_or(LADDER.to_vec());
    let cfgsel: Option<Vec<String>> = std::env::var("S12_PROF_CFG").ok().map(|s| s.split(',').map(|x| x.to_string()).collect());
    let o = Opts::parse(a);
    let lib = library();
    let tgt = target(&lib);
    let (w, h) = o.res();
    let mut g = Gpu::new(&lib, w, h);
    let has_f = load_ftab(&mut g);
    let mut ou = o.clone();
    if !has_f {
        ou.nof = true;
    }
    // config name, extra flags (16 = no sun cone, 128 = no sky cones, 256 = no volume march, 512 = no geometry, 1024 = no contact ray)
    let cfgs: Vec<(&str, u32)> = vec![("all", 0), ("nosky", 128), ("nosun", 16), ("nocones", 144), ("noctrace", 1024), ("novol", 256), ("nogeom", 512)];
    let cfgs: Vec<(&str, u32)> = cfgs.into_iter().filter(|c| cfgsel.as_ref().map(|s| s.iter().any(|x| x == c.0)).unwrap_or(true)).collect();
    if ou.latlas {
        eprintln!("light atlas baked in {:.2} s", g.bake_light(&make_uni(&g, tgt, &ou), 1));
    }
    let t0 = std::time::Instant::now();
    while t0.elapsed().as_secs_f64() < 3.0 {
        ou.dist = dists[0];
        g.timed_frame(&make_uni(&g, tgt, &ou), true);
    }
    let mut out = Vec::new();
    for d in &dists {
        let mut line = format!("{tag} d {d:>7}:");
        let mut row = serde_json::Map::new();
        for (name, fl) in cfgs.iter() {
            ou.dist = *d;
            ou.xflags = o.xflags | fl;
            let mut v: Vec<f64> = (0..n + 1).map(|_| g.timed_frame(&make_uni(&g, tgt, &ou), true).0).collect();
            v.remove(0);
            let m = pct(&v, 0.5);
            line.push_str(&format!(" {name} {m:.3}"));
            if ou.xflags & (1 << 20) != 0 {
                line.push_str(&format!(" [raster trees/segs/wgs/big {:?}]", g.raster_stats()));
            }
            row.insert(name.to_string(), serde_json::json!(m));
        }
        println!("{line}");
        out.push(serde_json::json!({"dist": d, "ms_median": row}));
    }
    let rec = serde_json::json!({"tag": tag, "res": [w, h], "n": n, "args": a, "rows": out});
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(data_dir().join("prof.jsonl")).unwrap();
    writeln!(f, "{}", rec).unwrap();
}


/// S12b stand-level coverage fit: for each view zenith bin, the mean coverage of orthographic G0
/// tiles (5 cm pixels, every needle) is the target; for each mip, a global sigma scale is found by
/// bisection so that a stand of volume trees rendered with that mip's footprint has the same mean
/// coverage (ADR 0010 rule 9, fitted against the finer level; ADR 0012 answer 4: far field compares
/// gap fraction). Coverage only, so lighting is off. Writes kstand-v1.bin (6 mips x 8 bins).
fn cmd_kstand() {
    let lib = library();
    let n: u32 = 512;
    let g = Gpu::new(&lib, n, n);
    let half = 0.5 * n as f64 * forest::S0 as f64;
    let nm = forest::NMIP;
    let mut k = vec![1.0f32; nm * 8];
    let cov = |g: &Gpu, muv: f64, level: f32, fp: f64, kval: f32| -> f64 {
        g.queue.write_buffer(&g.kst_b, 0, bytemuck::cast_slice(&vec![kval; nm * 8]));
        let mut c = 0.0;
        let mut np = 0.0;
        for off in [[0.0, 0.0], [117.3, -71.9], [-203.1, 151.7]] {
            let sv = (1.0 - muv * muv).max(0.0).sqrt();
            let d = [-sv, 0.0, -muv];
            let dist = 10.0 / muv;
            let ctr = [off[0], off[1], 6.0];
            let cam = [ctr[0] - d[0] * dist, ctr[1] - d[1] * dist, ctr[2] - d[2] * dist];
            let right = [0.0, -1.0, 0.0];
            let up = [right[1] * d[2] - right[2] * d[1], right[2] * d[0] - right[0] * d[2], right[0] * d[1] - right[1] * d[0]];
            let f = |v: [f64; 3], x: f64| [v[0] as f32, v[1] as f32, v[2] as f32, x as f32];
            let mut u = g.base_uni();
            u.cam_pos = f(cam, fp / dist);
            u.cam_fwd = f(d, 0.0);
            u.cam_right = f(right, 1.0);
            u.cam_up = f(up, half);
            u.lod_pos = f(cam, 1.0);
            u.sun = f([0.0, 0.0, 1.0], 0.2666f64.to_radians().cos());
            u.sun_e = [1.0, 1.0, 1.0, 0.2666f32.to_radians()];
            u.sky = [0.0; 4];
            u.lodp = [level, 1e9, 1.0, 0.0];
            u.misc[2] = 1 | 64 | 16 | 128 | 1024; // F off, no calibration, no cones, no contact rays
            u.misc2[1] = 0.6;
            u.misc2[3] = 0.0014;
            g.run(false, &u, 0, 1);
            for p in g.readback().chunks(8) {
                c += p[4] as f64;
                np += 1.0;
            }
        }
        c / np
    };
    let mut log = String::new();
    for iv in 0..8 {
        let muv = (iv as f64 + 0.5) / 8.0;
        let c0 = cov(&g, muv, 0.0, forest::S0 as f64, 1.0);
        let mut line = format!("mu_v {muv:.3}: C_G0 {c0:.4}");
        for m in 0..nm {
            let fp = forest::S0 as f64 * (1u32 << m) as f64;
            let c1 = cov(&g, muv, 3.0, fp, 1.0);
            let (mut lo, mut hi) = (0.25f32, 4.0f32);
            for _ in 0..12 {
                let mid = (lo * hi).sqrt();
                if cov(&g, muv, 3.0, fp, mid) < c0 { lo = mid } else { hi = mid }
            }
            let kk = (lo * hi).sqrt();
            k[m * 8 + iv] = kk;
            let cf = cov(&g, muv, 3.0, fp, kk);
            line.push_str(&format!("  m{m}: C_V {c1:.4} k {kk:.3} -> {cf:.4}"));
            log.push_str(&format!("{}\n", serde_json::json!({"mu_v": muv, "mip": m, "C_G0": c0, "C_V": c1, "k": kk, "C_V_fit": cf})));
        }
        println!("{line}");
    }
    std::fs::write(data_dir().join("kstand-v1.jsonl"), log).unwrap();
    std::fs::write(data_dir().join("kstand-v1.bin"), bytemuck::cast_slice(&k)).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let rest = if args.len() > 3 { &args[3..] } else { &[][..] };
    match args.get(1).map(|s| s.as_str()) {
        Some("lib") => cmd_lib(),
        Some("ref") => cmd_render(true, &args[2], rest),
        Some("eng") => cmd_render(false, &args[2], rest),
        Some("ladder") => cmd_ladder(&args[2], rest),
        Some("bake") => cmd_bake(&args[2..]),
        Some("bench") => cmd_bench(&args[2], rest),
        Some("pop") => cmd_pop(&args[2], rest),
        Some("prof") => cmd_prof(&args[2], rest),
        Some("kstand") => cmd_kstand(),
        Some("validate") => {
            // S12c: WGSL parse + validation with every capability (no GPU needed)
            let m = naga::front::wgsl::parse_str(include_str!("forest.wgsl")).unwrap_or_else(|e| panic!("{}", e.emit_to_string(include_str!("forest.wgsl"))));
            let mut v = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all());
            match v.validate(&m) {
                Ok(_) => println!("forest.wgsl: valid"),
                Err(e) => panic!("{}", e.emit_to_string(include_str!("forest.wgsl"))),
            }
        }
        Some("sfit") => { sfit::sfit(&library(), 3, &data_dir().join("sfit-v3.bin")); }
        Some("kfit") => { kfit::kfit(&library(), &data_dir().join("kfit-v3.bin")); }
        Some("ctest") => ctest::run(&library(), args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3), &data_dir().join("ctest.jsonl")),
        _ => eprintln!("usage: s12 lib | ref <tag> [opts] | eng <tag> [opts] | bake | bench <tag> | pop <tag>"),
    }
}
