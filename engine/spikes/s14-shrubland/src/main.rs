//! Spike S14: sagebrush steppe and Gambel oak scrub from 10 km to one leaf.
//!   s14 lib                         build the plant library and print its statistics
//!   s14 still <target> <dist> <sun> [force] [spp] [scale]   one view to out/
//!   s14 bands [quick]               engine vs brute-force view reference per band, metrics
//!   s14 gonio [quick]               tile goniometer: R, C, T, J per level over the ADR set
//!   s14 bake                        L3 stand material tables from L2 tiles
//!   s14 handoff [quick]             luma step at every switch distance
//!   s14 bench [quick]               GPU timing along the 10 km -> 0.3 m approach

mod gpu;
mod plants;
mod scene;

use gpu::{Gpu, Uni};
use plants::Library;
use scene::{Community, Inst};
use std::path::PathBuf;

pub fn data_dir() -> PathBuf {
    let p = PathBuf::from(std::env::var("STW_DATA").unwrap_or("/data/stw".into())).join("spikes/s14");
    std::fs::create_dir_all(&p).unwrap();
    p
}
pub fn out_dir() -> PathBuf {
    let p = std::env::var("S14_OUT").map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/s14"));
    std::fs::create_dir_all(&p).unwrap();
    p
}

// ---- optics (README "Optics": sources and status) -------------------------------------------
// Linear Rec.709 reflectance (R, G, B) per channel.
pub const RHO_SAGE: [f32; 3] = [0.243, 0.241, 0.173]; // USGS splib07a Sagebrush_IH91-1B band means
pub const TAU_SAGE: [f32; 3] = [0.06, 0.07, 0.03]; // UNVERIFIED estimate (dense hair mat)
pub const RHO_OAK: [f32; 3] = [0.106, 0.158, 0.098]; // splib07a Oak-Leaf-1 band means
pub const TAU_OAK: [f32; 3] = [0.07, 0.12, 0.04]; // UNVERIFIED, typical green broadleaf
pub const RHO_OAK_AUT: [f32; 3] = [0.30, 0.17, 0.06]; // UNVERIFIED, yellow to reddish brown
pub const TAU_OAK_AUT: [f32; 3] = [0.20, 0.10, 0.02]; // UNVERIFIED
pub const RHO_WOOD: [f32; 3] = [0.20, 0.17, 0.14]; // UNVERIFIED grey bark
pub const GND_SAGE: [f32; 3] = [0.24, 0.20, 0.16]; // UNVERIFIED light silt loam with crust
pub const GND_OAK: [f32; 3] = [0.13, 0.10, 0.07]; // UNVERIFIED oak litter
pub const E_SUN: f32 = std::f32::consts::PI; // white horizontal Lambertian at zenith sun -> 1.0
pub const SKY: [f32; 3] = [0.10, 0.12, 0.16]; // uniform sky radiance (diffuse about 14%)

/// Switch distances (m), camera to plant. See README "Chain".
#[derive(Clone, Copy, Debug)]
pub struct Lod {
    pub d01: (f32, f32),
    pub d12: (f32, f32),
    pub d23: (f32, f32),
}
/// Default chain; `S14_LOD="d01a,d01b,d12a,d12b,d23a,d23b"` overrides it for chain experiments
/// (d12 = d23 removes the aggregate-crown level L2).
pub static LOD: std::sync::LazyLock<Lod> = std::sync::LazyLock::new(|| {
    // S14b (e24): L1-L2 moved from 90-140 m to 20-30 m once L2 had Kuusk gap correlation and clump M
    let d = Lod { d01: (6.0, 14.0), d12: (20.0, 30.0), d23: (700.0, 1100.0) };
    match std::env::var("S14_LOD") {
        Ok(s) => {
            let v: Vec<f32> = s.split(',').map(|x| x.trim().parse().unwrap()).collect();
            Lod { d01: (v[0], v[1]), d12: (v[2], v[3]), d23: (v[4], v[5]) }
        }
        Err(_) => d,
    }
});

// ---- library cache --------------------------------------------------------------------------

fn lib_path() -> PathBuf {
    data_dir().join("library-v1.bin")
}

fn save_lib(l: &Library, p: &PathBuf) {
    let mut o: Vec<u8> = vec![];
    let w32 = |o: &mut Vec<u8>, v: u32| o.extend_from_slice(&v.to_le_bytes());
    let wf = |o: &mut Vec<u8>, v: &[f32]| {
        o.extend_from_slice(&(v.len() as u32).to_le_bytes());
        o.extend_from_slice(bytemuck::cast_slice(v));
    };
    w32(&mut o, l.vars.len() as u32);
    for v in &l.vars {
        w32(&mut o, matches!(v.species, plants::Species::Oak) as u32);
        for k in 0..3 {
            w32(&mut o, v.prims[k].len() as u32);
            o.extend_from_slice(bytemuck::cast_slice(&v.prims[k]));
            w32(&mut o, v.nodes[k].len() as u32);
            o.extend_from_slice(bytemuck::cast_slice(&v.nodes[k]));
        }
        wf(&mut o, &[v.height, v.bmin[0], v.bmin[1], v.bmin[2], v.bmax[0], v.bmax[1], v.bmax[2], v.leaves as f32, v.wood as f32, v.leaf_area as f32, v.ell_c[0], v.ell_c[1], v.ell_c[2], v.ell_a, v.ell_b, v.omega, v.sig]);
        let fit: Vec<f32> = v.fit.iter().flat_map(|f| [f.0, f.1, f.2]).collect();
        wf(&mut o, &fit);
    }
    for op in &l.optics {
        wf(&mut o, &op.gn);
        wf(&mut o, &op.leaf_frac);
        wf(&mut o, &op.s);
    }
    wf(&mut o, &[l.frac[0] as f32, l.frac[1] as f32]);
    std::fs::write(p, o).unwrap();
}

fn load_lib(p: &PathBuf) -> Option<Library> {
    let b = std::fs::read(p).ok()?;
    let mut at = 0usize;
    let r32 = |at: &mut usize| -> u32 {
        let v = u32::from_le_bytes(b[*at..*at + 4].try_into().unwrap());
        *at += 4;
        v
    };
    fn rv<T: bytemuck::Pod>(b: &[u8], at: &mut usize, n: usize) -> Vec<T> {
        let sz = n * std::mem::size_of::<T>();
        let v = bytemuck::pod_collect_to_vec(&b[*at..*at + sz]);
        *at += sz;
        v
    }
    let rf = |at: &mut usize| -> Vec<f32> {
        let n = u32::from_le_bytes(b[*at..*at + 4].try_into().unwrap()) as usize;
        *at += 4;
        rv::<f32>(&b, at, n)
    };
    let nv = r32(&mut at) as usize;
    let mut vars = vec![];
    for _ in 0..nv {
        let oak = r32(&mut at) == 1;
        let mut prims: [Vec<plants::Prim>; 3] = Default::default();
        let mut nodes: [Vec<plants::Node>; 3] = Default::default();
        for k in 0..3 {
            let n = r32(&mut at) as usize;
            prims[k] = rv(&b, &mut at, n);
            let n = r32(&mut at) as usize;
            nodes[k] = rv(&b, &mut at, n);
        }
        let s = rf(&mut at);
        let fit = rf(&mut at);
        vars.push(plants::Variant {
            species: if oak { plants::Species::Oak } else { plants::Species::Sage },
            height: s[0],
            prims,
            nodes,
            bmin: [s[1], s[2], s[3]],
            bmax: [s[4], s[5], s[6]],
            leaves: s[7] as usize,
            wood: s[8] as usize,
            leaf_area: s[9] as f64,
            ell_c: [s[10], s[11], s[12]],
            ell_a: s[13],
            ell_b: s[14],
            omega: s[15],
            sig: s[16],
            fit: fit.chunks(3).map(|c| (c[0], c[1], c[2])).collect(),
        });
    }
    let mut ops = vec![];
    for _ in 0..2 {
        let gn = rf(&mut at);
        let leaf_frac = rf(&mut at);
        let s = rf(&mut at);
        ops.push(plants::Optics { gn, leaf_frac, s });
    }
    let fr = rf(&mut at);
    let o1 = ops.pop().unwrap();
    let o0 = ops.pop().unwrap();
    Some(Library { vars, optics: [o0, o1], frac: [fr[0] as f64, fr[1] as f64] })
}

pub fn library() -> Library {
    if let Some(l) = load_lib(&lib_path()) {
        return l;
    }
    let t0 = std::time::Instant::now();
    let l = plants::build_library();
    eprintln!("library built in {:.1} s", t0.elapsed().as_secs_f64());
    save_lib(&l, &lib_path());
    l
}

// ---- views ----------------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub struct Cam {
    pub pos: [f32; 3],
    pub fwd: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub w: u32,
    pub h: u32,
    pub focal: f32,
}

pub const ELEV_DEG: f32 = 35.0;
pub const CAM_AZ_DEG: f32 = 225.0; // camera sits south-west of the target
pub const VFOV_DEG: f32 = 60.0; // 935 px/rad at 1080 lines (research 07)

pub fn look(target: [f32; 3], dist: f32, w: u32, h: u32) -> Cam {
    let (el, az) = (ELEV_DEG.to_radians(), CAM_AZ_DEG.to_radians());
    let dir = [el.cos() * az.cos(), el.cos() * az.sin(), el.sin()];
    let pos = plants::add(target, plants::mul(dir, dist));
    let fwd = plants::mul(dir, -1.0);
    let right = plants::nrm(plants::cross(fwd, [0.0, 0.0, 1.0]));
    let up = plants::cross(right, fwd);
    Cam { pos, fwd, right, up, w, h, focal: 0.5 * h as f32 / (0.5 * VFOV_DEG.to_radians()).tan() }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sun {
    Side,
    Hot,
}
pub fn sun_dir(s: Sun) -> [f32; 3] {
    match s {
        Sun::Side => {
            let (zen, az) = (40f32.to_radians(), (CAM_AZ_DEG + 90.0).to_radians());
            [zen.sin() * az.cos(), zen.sin() * az.sin(), zen.cos()]
        }
        Sun::Hot => {
            let (el, az) = (ELEV_DEG.to_radians(), CAM_AZ_DEG.to_radians());
            [el.cos() * az.cos(), el.cos() * az.sin(), el.sin()]
        }
    }
}

/// S14b aggregate-crown options (`S14_L2`, comma list): `kuusk` = sun and view paths
/// correlated through each crown (hotspot), `m` = clump correction M on single scattering,
/// `mb` = M also on the medium bounce. `S14_L2=none` is the S14 medium. Default: all on.
pub fn l2_flags() -> u32 {
    let s = std::env::var("S14_L2").unwrap_or("kuusk,m,mb".into());
    let mut f = 0;
    for (k, b) in [("kuusk", 1), ("m", 2), ("mb", 4), ("mbup", 12)] {
        if s.split(',').any(|x| x.trim() == k) {
            f |= b;
        }
    }
    f
}

pub fn base_uni(cam: &Cam, sun: [f32; 3], force: u32, maxv: u32, com: Community, autumn: bool, material: bool) -> Uni {
    let pls = scene::placement_seed();
    let (ro, to) = if autumn { (RHO_OAK_AUT, TAU_OAK_AUT) } else { (RHO_OAK, TAU_OAK) };
    let v4 = |a: [f32; 3], w: f32| [a[0], a[1], a[2], w];
    Uni {
        cam_pos: v4(cam.pos, cam.focal),
        cam_fwd: v4(cam.fwd, 0.0),
        cam_right: v4(cam.right, 0.0),
        cam_up: v4(cam.up, 0.0),
        sun: v4(sun, E_SUN),
        sky: v4(SKY, 0.0),
        res: [cam.w, cam.h, 1, 0],
        // S14_MAXV overrides the path length (1 = single scattering only; S14b diagnosis)
        mode: [force, std::env::var("S14_MAXV").ok().and_then(|v| v.parse().ok()).unwrap_or(maxv), match com { Community::Mixed => 0, Community::SageOnly => 1, Community::OakOnly(_) => 2 }, 0],
        lod: [LOD.d01.0, LOD.d01.1, LOD.d12.0, LOD.d12.1],
        lod2: [LOD.d23.0, LOD.d23.1, 0.0, if material { 1.0 } else { 0.0 }],
        grid: [0.0; 4],
        gridn: [1, 1, 0, l2_flags()],
        pls: pls.state,
        base: [scene::BASE24.0 / 64, scene::BASE24.1 / 64, scene::q24(scene::P_CLONE), scene::FACE as u32],
        rho_s: v4(RHO_SAGE, 0.0),
        tau_s: v4(TAU_SAGE, 0.0),
        rho_o: v4(ro, 0.0),
        tau_o: v4(to, 0.0),
        rho_w: v4(RHO_WOOD, 0.0),
        gnd_s: v4(GND_SAGE, 0.0),
        gnd_o: v4(GND_OAK, 0.0),
        lodc: v4(cam.pos, 0.0),
    }
}

fn corner_dirs(cam: &Cam) -> [[f32; 3]; 4] {
    let (hw, hh) = (0.5 * cam.w as f32, 0.5 * cam.h as f32);
    let d = |x: f32, y: f32| plants::nrm(plants::add(plants::add(plants::mul(cam.fwd, cam.focal), plants::mul(cam.right, x)), plants::mul(cam.up, y)));
    [d(-hw, hh), d(hw, hh), d(hw, -hh), d(-hw, -hh)]
}

/// Plants needed by a view: inside the frustum (8 m margin for cast shadows) and within rmax.
pub fn view_instances(lib: &Library, cam: &Cam, rmax: f32, com: Community) -> Vec<Inst> {
    let cd = corner_dirs(cam);
    let mut planes = vec![];
    for i in 0..4 {
        let mut n = plants::nrm(plants::cross(cd[i], cd[(i + 1) % 4]));
        if plants::dot(n, cam.fwd) < 0.0 {
            n = plants::mul(n, -1.0);
        }
        planes.push(n);
    }
    // ground footprint AABB of the frustum, clipped to rmax around the camera
    let (cx, cy) = (cam.pos[0] as f64, cam.pos[1] as f64);
    let r = rmax as f64;
    let mut lo = [cx - r, cy - r];
    let mut hi = [cx + r, cy + r];
    let mut flo = [f64::MAX; 2];
    let mut fhi = [f64::MIN; 2];
    let mut allhit = true;
    for d in cd {
        for z in [0.0f32, 6.0] {
            if d[2] < -1e-4 && cam.pos[2] > z {
                let t = (z - cam.pos[2]) / d[2];
                let p = [cam.pos[0] + d[0] * t, cam.pos[1] + d[1] * t];
                for k in 0..2 {
                    flo[k] = flo[k].min(p[k] as f64);
                    fhi[k] = fhi[k].max(p[k] as f64);
                }
            } else if z == 0.0 {
                allhit = false;
            }
        }
    }
    for k in 0..2 {
        flo[k] = flo[k].min(cam.pos[k] as f64);
        fhi[k] = fhi[k].max(cam.pos[k] as f64);
    }
    if allhit {
        for k in 0..2 {
            lo[k] = lo[k].max(flo[k] - 10.0);
            hi[k] = hi[k].min(fhi[k] + 10.0);
        }
    }
    let campos = cam.pos;
    let keep = move |x: f64, y: f64| {
        let p = [x as f32 - campos[0], y as f32 - campos[1], -campos[2]];
        if (p[0] * p[0] + p[1] * p[1]).sqrt() > rmax {
            return false;
        }
        for n in &planes {
            // test the plant base and a point 3 m up (tall oaks seen near the frame bottom)
            if plants::dot(*n, p) < -8.0 && plants::dot(*n, [p[0], p[1], p[2] + 3.0]) < -8.0 {
                return false;
            }
        }
        true
    };
    let pls = scene::placement_seed();
    scene::gen_region(lib, &pls, com, lo[0], lo[1], hi[0], hi[1], &keep)
}

pub fn load_scene(gpu: &mut Gpu, lib: &Library, inst: &[Inst]) {
    let grid = scene::build_grid(lib, inst, 2.0);
    gpu.set_scene(lib, inst, &grid);
}

/// The target plant of a community: the sagebrush nearest the origin outside any clone, or the
/// centre of the oak clone nearest the origin.
pub fn target(lib: &Library, which: &str) -> [f32; 3] {
    let pls = scene::placement_seed();
    match which {
        "oak" => {
            let cc = scene::CloneCache::new(&pls, -200.0, -200.0, 200.0, 200.0);
            let mut best: Option<scene::Clone> = None;
            for c in cc.cells.iter().flatten() {
                if best.is_none_or(|b| c.x * c.x + c.y * c.y < b.x * b.x + b.y * b.y) {
                    best = Some(*c);
                }
            }
            let c = best.unwrap();
            // a point on the clone margin facing the camera, at 75% of the clone height
            let az = CAM_AZ_DEG.to_radians();
            [c.x + az.cos() * c.r * 0.95, c.y + az.sin() * c.r * 0.95, 0.75 * c.h]
        }
        _ => {
            let inst = scene::gen_region(lib, &pls, Community::Mixed, -20.0, -20.0, 20.0, 20.0, &|_, _| true);
            let mut best: Option<Inst> = None;
            for it in inst.iter().filter(|it| it.var < plants::NVAR as u32) {
                let d = it.pos[0] * it.pos[0] + it.pos[1] * it.pos[1];
                if best.is_none_or(|b| d < b.pos[0] * b.pos[0] + b.pos[1] * b.pos[1]) {
                    best = Some(*it);
                }
            }
            let b = best.unwrap();
            // a point on the crown envelope facing the camera
            let v = &lib.vars[b.var as usize];
            let (c, s) = (b.yaw.cos(), b.yaw.sin());
            let cx = b.pos[0] + b.scale * (c * v.ell_c[0] - s * v.ell_c[1]);
            let cy = b.pos[1] + b.scale * (s * v.ell_c[0] + c * v.ell_c[1]);
            let az = CAM_AZ_DEG.to_radians();
            let r = 0.85 * v.ell_a * b.scale;
            [cx + az.cos() * r, cy + az.sin() * r, b.scale * (v.ell_c[2] + 0.3 * v.ell_b)]
        }
    }
}

// ---- images and metrics ---------------------------------------------------------------------

pub fn srgb8(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    let s = if x <= 0.0031308 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0).round()
}

pub fn to_rgb8(img: &[[f32; 4]]) -> Vec<u8> {
    img.iter().flat_map(|p| [srgb8(p[0]) as u8, srgb8(p[1]) as u8, srgb8(p[2]) as u8]).collect()
}

pub fn luma8(img: &[[f32; 4]]) -> Vec<f32> {
    img.iter().map(|p| 0.2126 * srgb8(p[0]) + 0.7152 * srgb8(p[1]) + 0.0722 * srgb8(p[2])).collect()
}

pub fn save_png(path: &PathBuf, w: u32, h: u32, img: &[[f32; 4]]) {
    image::save_buffer(path, &to_rgb8(img), w, h, image::ExtendedColorType::Rgb8).unwrap();
}

/// Block means (b x b) of a luma image, only blocks whose pixels all pass `mask`.
pub fn blocks(l: &[f32], w: u32, h: u32, b: u32, mask: &dyn Fn(u32, u32) -> bool) -> Vec<(u32, u32, f32)> {
    let mut out = vec![];
    for by in 0..h / b {
        for bx in 0..w / b {
            let mut s = 0.0f64;
            let mut ok = true;
            for y in by * b..(by + 1) * b {
                for x in bx * b..(bx + 1) * b {
                    if !mask(x, y) {
                        ok = false;
                    }
                    s += l[(y * w + x) as usize] as f64;
                }
            }
            if ok {
                out.push((bx, by, (s / (b * b) as f64) as f32));
            }
        }
    }
    out
}

pub fn ground_dist(cam: &Cam, x: u32, y: u32) -> f32 {
    let sx = x as f32 + 0.5 - 0.5 * cam.w as f32;
    let sy = 0.5 * cam.h as f32 - (y as f32 + 0.5);
    let d = plants::nrm(plants::add(plants::add(plants::mul(cam.fwd, cam.focal), plants::mul(cam.right, sx)), plants::mul(cam.up, sy)));
    if d[2] >= -1e-6 {
        return f32::INFINITY;
    }
    let t = -cam.pos[2] / d[2];
    t
}

pub fn pct(v: &mut [f32], q: f32) -> f32 {
    if v.is_empty() {
        return f32::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f32 * q).round() as usize]
}

/// Compare two luma images on 16 px (scaled) blocks: (signed mean diff, mean |diff|, p95 |diff|,
/// contrast ratio, n blocks).
pub fn compare(a: &[f32], r: &[f32], w: u32, h: u32, b: u32, mask: &dyn Fn(u32, u32) -> bool) -> serde_json::Value {
    let ba = blocks(a, w, h, b, mask);
    let br = blocks(r, w, h, b, mask);
    if ba.is_empty() {
        return serde_json::json!({"n": 0});
    }
    let d: Vec<f32> = ba.iter().zip(&br).map(|(x, y)| x.2 - y.2).collect();
    let mean = d.iter().sum::<f32>() / d.len() as f32;
    let mut ad: Vec<f32> = d.iter().map(|x| x.abs()).collect();
    let mabs = ad.iter().sum::<f32>() / ad.len() as f32;
    let p95 = pct(&mut ad, 0.95);
    let sd = |v: &[(u32, u32, f32)]| {
        let m = v.iter().map(|x| x.2).sum::<f32>() / v.len() as f32;
        (v.iter().map(|x| (x.2 - m).powi(2)).sum::<f32>() / v.len() as f32).sqrt()
    };
    // contrast at the next coarser footprint: 2x2 blocks of blocks
    let ma = ba.iter().map(|x| x.2).sum::<f32>() / ba.len() as f32;
    let mr = br.iter().map(|x| x.2).sum::<f32>() / br.len() as f32;
    serde_json::json!({
        "n": d.len(), "mean_diff": mean, "mean_abs": mabs, "p95_abs": p95,
        "contrast_ratio": sd(&ba) / sd(&br).max(1e-6), "luma_engine": ma, "luma_ref": mr,
    })
}

mod cmds;
mod corr;
mod measure;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let a: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    match a.get(1).copied() {
        Some("lib") => cmds::cmd_lib(),
        Some("still") => cmds::cmd_still(&a[2..]),
        Some("bands") => cmds::cmd_bands(&a[2..]),
        Some("gonio") => cmds::cmd_gonio(&a[2..]),
        Some("bake") => cmds::cmd_bake(&a[2..]),
        Some("handoff") => cmds::cmd_handoff(&a[2..]),
        Some("bench") => cmds::cmd_bench(&a[2..]),
        Some("corr") => corr::cmd_corr(&a[2..]),
        Some("mtab") => corr::cmd_mtab(&a[2..]),
        _ => eprintln!("usage: s14 lib | still | bands | gonio | bake | handoff | bench"),
    }
}
