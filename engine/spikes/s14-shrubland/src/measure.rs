//! Measurements: tile goniometer (R, C, T, J per level), L3 bake, band views vs brute force,
//! handoff steps and pops, GPU timing.

use crate::cmds::{have_material, load_material, mat_path};
use crate::*;
use serde_json::json;

fn ortho(wv: [f32; 3], half: f32, n: u32) -> Cam {
    let fwd = plants::mul(wv, -1.0);
    let t = if fwd[2].abs() > 0.99 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let right = plants::nrm(plants::cross(fwd, t));
    let up = plants::cross(right, fwd);
    // S14b: the ground footprint of an ortho view is 2 half / cos(view zenith) long; S14 kept
    // `half` fixed, so at 85 to 89 deg the view ran off the plant window onto bare ground (L3
    // was baked too bright at grazing). Shrink the view so the footprint stays 2 half square,
    // and start the rays high enough to clear the canopy slab.
    let half = half * wv[2].clamp(0.02, 1.0);
    let l = 14.0 / wv[2].max(0.002);
    Cam { pos: plants::mul(wv, l), fwd, right, up, w: n, h: n, focal: half }
}
fn ortho_uni(cam: &Cam, sun: [f32; 3], es: f32, sky: [f32; 3], force: u32, com: Community, aux: bool) -> Uni {
    let mut u = base_uni(cam, sun, force, 4, com, false, true);
    u.cam_fwd[3] = 1.0;
    u.sun[3] = es;
    u.sky = [sky[0], sky[1], sky[2], 0.0];
    u.mode[3] = aux as u32;
    u
}
fn dir(zen_deg: f32, az_deg: f32) -> [f32; 3] {
    let (z, a) = (zen_deg.to_radians(), az_deg.to_radians());
    [z.sin() * a.cos(), z.sin() * a.sin(), z.cos()]
}
fn mean4(v: &[[f32; 4]]) -> [f64; 4] {
    let mut m = [0.0f64; 4];
    for p in v {
        for k in 0..4 {
            m[k] += p[k] as f64;
        }
    }
    m.map(|x| x / v.len() as f64)
}
/// `key=value` command-line option.
fn opt<'a>(a: &[&'a str], k: &str) -> Option<&'a str> {
    a.iter().find_map(|s| s.strip_prefix(k).and_then(|r| r.strip_prefix('=')))
}
/// Results are written per chunk (each chunk is its own short GPU-lock hold): replace the rows
/// of a JSON array file that match `row` on `keys`, then append `row`.
fn upsert(p: &std::path::Path, keys: &[&str], row: serde_json::Value) {
    let mut v: Vec<serde_json::Value> = std::fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    v.retain(|r| !keys.iter().all(|k| r[*k] == row[*k]));
    v.push(row);
    std::fs::write(p, serde_json::to_string_pretty(&v).unwrap()).unwrap();
}
fn lum3(c: [f64; 3]) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Tile windows: (community, ortho half-size, window radius).
fn tiles(quick: bool) -> Vec<(&'static str, Community, f32, f32)> {
    if quick {
        vec![("sage", Community::SageOnly, 12.0, 160.0), ("oak", Community::OakOnly(3.0), 6.0, 120.0)]
    } else {
        vec![("sage", Community::SageOnly, 24.0, 300.0), ("oak", Community::OakOnly(3.0), 12.0, 220.0)]
    }
}
fn tile_inst(lib: &Library, com: Community, r: f32, frac: f32) -> Vec<Inst> {
    let pls = scene::placement_seed();
    let r64 = r as f64;
    let inst = scene::gen_region(lib, &pls, com, -r64, -r64, r64, r64, &move |x, y| x * x + y * y < r64 * r64);
    inst.into_iter().filter(|it| stw_procgen_core::rand01(it.rank) < frac).collect()
}

pub struct Dirs {
    pub list: Vec<(f32, f32, f32, String)>, // sun zenith, view zenith, rel azimuth, tag
}
pub fn adr_dirs(quick: bool) -> Dirs {
    let mut list = vec![];
    let suns: &[f32] = if quick { &[40.0, 60.0] } else { &[20.0, 40.0, 60.0, 75.0] };
    let views: &[f32] = if quick { &[0.0, 30.0, 60.0, 85.0] } else { &[0.0, 30.0, 60.0, 75.0, 85.0] };
    for &s in suns {
        for &v in views {
            for az in [0.0, 90.0, 180.0] {
                if v == 0.0 && az > 0.0 {
                    continue;
                }
                list.push((s, v, az, "grid".to_string()));
            }
        }
        // hotspot ring in the principal plane: view zenith = sun zenith + offset
        let ring: &[f32] = if quick { &[0.0, 1.0, 2.0, 4.0, 8.0] } else { &[-4.0, -2.0, -1.0, 0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0, 10.0] };
        for &o in ring {
            let v = s + o;
            if v > 88.0 {
                continue;
            }
            list.push((s, v, 0.0, format!("ring{o}")));
        }
    }
    Dirs { list }
}

/// R (BRF rgb), C, J for one direction; T(sun) = 1 - C at the ring-0 direction.
fn gonio_dir(gpu: &Gpu, com: Community, half: f32, n: u32, spp: u32, force: u32, s: f32, v: f32, az: f32) -> ([f64; 3], f64, f64) {
    let sun = dir(s, 0.0);
    let wv = dir(v, az);
    let cam = ortho(wv, half, n);
    let u = ortho_uni(&cam, sun, E_SUN, [0.0; 3], force, com, true);
    let (img, aux) = gpu.render(&u, spp, spp.min(8));
    let m = mean4(&img);
    let a = mean4(&aux);
    let k = std::f64::consts::PI / (E_SUN as f64 * sun[2] as f64);
    ([m[0] * k, m[1] * k, m[2] * k], 1.0 - a[0], a[1])
}

pub fn cmd_gonio(a: &[&str]) {
    let quick = a.contains(&"quick");
    let lib = library();
    let mut gpu = Gpu::new(&lib);
    load_material(&gpu);
    let dirs = adr_dirs(quick);
    let (n, spp) = if a.contains(&"smoke") { (8u32, 1u32) } else if quick { (48u32, 8u32) } else { (96, 16) };
    let mut levels: Vec<u32> = if have_material() { vec![0, 1, 2, 3] } else { vec![0, 1, 2] };
    if let Some(l) = opt(a, "level") {
        levels = vec![l.parse().unwrap()];
    }
    let p = out_dir().join(if quick { "gonio-quick.json" } else { "gonio.json" });
    let mut out: serde_json::Map<String, serde_json::Value> = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    for (name, com, half, rad) in tiles(quick) {
        if opt(a, "only").is_some_and(|o| o != name) {
            continue;
        }
        let inst = tile_inst(&lib, com, rad, 1.0);
        eprintln!("gonio {name}: {} plants in window", inst.len());
        load_scene(&mut gpu, &lib, &inst);
        let mut per_level = out.get(name).and_then(|v| v.as_object().cloned()).unwrap_or_default();
        for &lv in &levels {
            let t0 = std::time::Instant::now();
            let rows: Vec<serde_json::Value> = dirs
                .list
                .iter()
                .map(|(s, v, az, tag)| {
                    let (r, c, j) = gonio_dir(&gpu, com, half, n, spp, lv, *s, *v, *az);
                    json!({"sun": s, "view": v, "az": az, "tag": tag, "R": r, "R_luma": lum3(r), "C": c, "J": j})
                })
                .collect();
            eprintln!("  level {lv}: {} directions in {:.1} s", rows.len(), t0.elapsed().as_secs_f64());
            per_level.insert(format!("L{lv}"), json!(rows));
        }
        out.insert(name.to_string(), json!(per_level));
    }
    std::fs::write(&p, serde_json::to_string_pretty(&json!(out)).unwrap()).unwrap();
    println!("{}", p.display());
}

pub const TH_BINS: [f32; gpu::NTH] = [0.0, 20.0, 35.0, 50.0, 60.0, 70.0, 78.0, 85.0, 89.0];
pub const XI_BINS: [f32; 12] = [0.0, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 60.0, 90.0, 130.0, 180.0];

/// Relative azimuth (deg) that gives phase angle xi for zeniths ts, tv (clamped to feasible).
fn az_for(ts: f32, tv: f32, xi: f32) -> f32 {
    let (a, b) = (ts.to_radians(), tv.to_radians());
    let den = a.sin() * b.sin();
    if den < 1e-6 {
        return 0.0;
    }
    let c = ((xi.to_radians().cos() - a.cos() * b.cos()) / den).clamp(-1.0, 1.0);
    c.acos().to_degrees()
}

pub fn cmd_bake(a: &[&str]) {
    let quick = a.contains(&"quick");
    let lib = library();
    let mut gpu = Gpu::new(&lib);
    let (n, spp) = if a.contains(&"smoke") { (8u32, 1u32) } else if quick { (32u32, 4u32) } else { (64, 16) };
    // chunked: only=<community> frac=<k> update the existing table in place
    let mut m: Vec<f32> = std::fs::read(mat_path())
        .ok()
        .filter(|b| b.len() == gpu::MAT_LEN * 4)
        .map(|b| bytemuck::cast_slice(&b).to_vec())
        .unwrap_or_else(|| vec![0f32; gpu::MAT_LEN]);
    let per = gpu::MAT_PER;
    // source level of the stand material: 0 = brute-force geometry (default since e03), 2 = aggregate crowns
    let src: u32 = opt(a, "src").map(|s| s.parse().unwrap()).unwrap_or(0);
    let skyoff = 2 * 5 * per;
    let t0 = std::time::Instant::now();
    for (ci, (name, com, half, rad)) in tiles(quick).into_iter().enumerate() {
        let gnd = if ci == 0 { GND_SAGE } else { GND_OAK };
        if opt(a, "only").is_some_and(|o| o != name) {
            continue;
        }
        for k in 0..5usize {
            if k > 0 && opt(a, "frac").is_some_and(|f| f.parse::<usize>().unwrap() != k) {
                continue;
            }
            let frac = k as f32 / 4.0;
            let cb = ci * 5 + k;
            if k == 0 {
                // bare ground: Lambertian, exact
                for e in 0..per {
                    for c in 0..3 {
                        m[(cb * per + e) * 3 + c] = gnd[c];
                    }
                }
                for iv in 0..gpu::NTH {
                    for c in 0..3 {
                        m[(skyoff + cb * gpu::NTH + iv) * 3 + c] = gnd[c];
                    }
                }
                continue;
            }
            let inst = tile_inst(&lib, com, rad, frac);
            load_scene(&mut gpu, &lib, &inst);
            let mut cache: std::collections::HashMap<(usize, usize, i32), [f64; 3]> = Default::default();
            for (is, &ts) in TH_BINS.iter().enumerate() {
                for (iv, &tv) in TH_BINS.iter().enumerate() {
                    for (ix, &xi) in XI_BINS.iter().enumerate() {
                        let az = az_for(ts, tv, xi);
                        let key = (is, iv, (az * 10.0).round() as i32);
                        let r = *cache.entry(key).or_insert_with(|| gonio_dir(&gpu, com, half, n, spp, src, ts, tv, az).0);
                        let e = (is * gpu::NTH + iv) * 12 + ix;
                        for c in 0..3 {
                            m[(cb * per + e) * 3 + c] = r[c] as f32;
                        }
                    }
                }
                // sky-only response per view zenith (sun off, unit white sky)
            }
            for (iv, &tv) in TH_BINS.iter().enumerate() {
                let cam = ortho(dir(tv, 30.0), half, n);
                let u = ortho_uni(&cam, dir(40.0, 0.0), 0.0, [1.0; 3], src, com, false);
                let (img, _) = gpu.render(&u, spp, spp.min(8));
                let mm = mean4(&img);
                for c in 0..3 {
                    m[(skyoff + cb * gpu::NTH + iv) * 3 + c] = mm[c] as f32;
                }
            }
            eprintln!("bake {name} frac {frac}: {} plants, {} unique directions, {:.0} s", inst.len(), cache.len(), t0.elapsed().as_secs_f64());
        }
    }
    std::fs::write(mat_path(), bytemuck::cast_slice(&m)).unwrap();
    println!("{}", mat_path().display());
}

/// Ground-distance regions of a view, named by the level active there.
fn regions() -> Vec<(&'static str, f32, f32)> {
    vec![
        ("L0", 0.0, LOD.d01.0),
        ("L0-L1 morph", LOD.d01.0, LOD.d01.1),
        ("L1", LOD.d01.1, LOD.d12.0),
        ("L1-L2 hash", LOD.d12.0, LOD.d12.1),
        ("L2", LOD.d12.1, LOD.d23.0),
        ("L2-L3 hash", LOD.d23.0, LOD.d23.1),
        ("L3", LOD.d23.1, f32::INFINITY),
    ]
}

pub fn cmd_bands(a: &[&str]) {
    let quick = a.contains(&"quick");
    let only_sun: Option<Sun> = if a.contains(&"side") { Some(Sun::Side) } else if a.contains(&"hot") { Some(Sun::Hot) } else { None };
    let targets: Vec<&str> = if a.contains(&"oak") { vec!["oak"] } else if a.contains(&"sage") { vec!["sage"] } else { vec!["sage", "oak"] };
    let lib = library();
    let mut gpu = Gpu::new(&lib);
    load_material(&gpu);
    let smoke = a.contains(&"smoke");
    let scale = if smoke { 0.0625 } else if quick { 0.25 } else { 0.5 };
    let (w, h) = ((1920.0 * scale) as u32, (1080.0 * scale) as u32);
    let blk = (16.0 * scale) as u32;
    // spp per (scaled) pixel: a 16 x 16 full-res block gets blk^2 * spp samples
    let (spp_e, spp_r) = if smoke { (1u32, 2u32) } else if quick { (16u32, 64u32) } else { (32, 128) };
    let dists: Vec<f32> = match opt(a, "dist") {
        Some(d) => vec![d.parse().unwrap()],
        None => vec![0.3, 5.0, 50.0, 300.0, 2000.0, 10000.0],
    };
    let od = out_dir().join("bands");
    std::fs::create_dir_all(&od).unwrap();
    for which in targets {
        let tg = target(&lib, which);
        for sun in [Sun::Side, Sun::Hot] {
            if only_sun.is_some_and(|s| s != sun) {
                continue;
            }
            for &d in &dists {
                let cam = look(tg, d, w, h);
                let t0 = std::time::Instant::now();
                let inst = view_instances(&lib, &cam, if d >= 2000.0 { LOD.d23.1 * 1.05 } else { 2500.0 }, Community::Mixed);
                load_scene(&mut gpu, &lib, &inst);
                let u = base_uni(&cam, sun_dir(sun), 9, 4, Community::Mixed, false, have_material());
                let (eng, _) = gpu.render(&u, spp_e, 4);
                let tag = format!("{which}-{d}-{sun:?}");
                save_png(&od.join(format!("{tag}-engine.png")), w, h, &eng);
                let mut row = json!({"target": which, "dist": d, "sun": format!("{sun:?}"), "plants": inst.len()});
                if d <= 300.0 {
                    let ur = base_uni(&cam, sun_dir(sun), 0, 4, Community::Mixed, false, false);
                    let (rf, _) = gpu.render(&ur, spp_r, 4);
                    save_png(&od.join(format!("{tag}-ref.png")), w, h, &rf);
                    let (le, lr) = (luma8(&eng), luma8(&rf));
                    let all = compare(&le, &lr, w, h, blk, &|_, _| true);
                    let mut reg = serde_json::Map::new();
                    for (name, d0, d1) in regions() {
                        let c = compare(&le, &lr, w, h, blk, &|x, y| {
                            let g = ground_dist(&cam, x, y);
                            g >= d0 && g < d1
                        });
                        reg.insert(name.to_string(), c);
                    }
                    row["all"] = all;
                    row["regions"] = json!(reg);
                    // raw f32 images for later analysis
                    let raw: Vec<f32> = eng.iter().chain(rf.iter()).flat_map(|p| [p[0], p[1], p[2]]).collect();
                    std::fs::write(od.join(format!("{tag}.f32")), bytemuck::cast_slice(&raw)).unwrap();
                }
                eprintln!("{tag}: {} plants, {:.1} s  {}", inst.len(), t0.elapsed().as_secs_f64(), row.get("all").map(|v| v.to_string()).unwrap_or_default());
                let p = out_dir().join(if quick { "bands-quick.json" } else { "bands.json" });
                upsert(&p, &["target", "dist", "sun"], row);
            }
        }
    }
}

/// Luma step at each switch distance (all plants at level l vs l+1, pixels in the switch
/// annulus), and pop between consecutive frames of a 600-frame approach.
pub fn cmd_handoff(a: &[&str]) {
    let quick = a.contains(&"quick");
    let lib = library();
    let mut gpu = Gpu::new(&lib);
    load_material(&gpu);
    let smoke = a.contains(&"smoke");
    let scale = if smoke { 0.0625 } else if quick { 0.25 } else { 0.5 };
    let (w, h) = ((1920.0 * scale) as u32, (1080.0 * scale) as u32);
    let blk = (16.0 * scale) as u32;
    let spp = if smoke { 1u32 } else if quick { 32u32 } else { 96 };
    let od = out_dir().join("handoff");
    std::fs::create_dir_all(&od).unwrap();
    let pairs = if LOD.d12 == LOD.d23 {
        vec![(0u32, 1u32, LOD.d01), (1, 3, LOD.d23)] // chain without L2
    } else {
        vec![(0u32, 1u32, LOD.d01), (1, 2, LOD.d12), (2, 3, LOD.d23)]
    };
    for which in ["sage", "oak"] {
        if opt(a, "target").is_some_and(|t| t != which) {
            continue;
        }
        let tg = target(&lib, which);
        for sun in [Sun::Side, Sun::Hot] {
            if opt(a, "sun").is_some_and(|t| t != format!("{sun:?}")) {
                continue;
            }
            for &(la, lb, (d0, d1)) in &pairs {
                let dm = (d0 * d1).sqrt();
                let cam = look(tg, dm, w, h);
                let inst = view_instances(&lib, &cam, 2500.0, Community::Mixed);
                load_scene(&mut gpu, &lib, &inst);
                let ua = base_uni(&cam, sun_dir(sun), la, 4, Community::Mixed, false, true);
                let ub = base_uni(&cam, sun_dir(sun), lb, 4, Community::Mixed, false, true);
                let (ia, _) = gpu.render(&ua, spp, 4);
                let (ib, _) = gpu.render(&ub, spp, 4);
                let (lza, lzb) = (luma8(&ia), luma8(&ib));
                let inr = |x: u32, y: u32| {
                    let g = ground_dist(&cam, x, y);
                    g >= d0 && g < d1
                };
                let step = compare(&lzb, &lza, w, h, blk, &inr);
                // pop: auto selection at this frame vs the previous frame's selection
                let ratio = (10000.0f32 / 0.3).powf(1.0 / 600.0);
                let mut up = base_uni(&cam, sun_dir(sun), 9, 4, Community::Mixed, false, true);
                let (i1, _) = gpu.render(&up, spp, 4);
                let prev = look(tg, dm * ratio, w, h);
                up.lodc = [prev.pos[0], prev.pos[1], prev.pos[2], 0.0];
                let (i0, _) = gpu.render(&up, spp, 4);
                // noise floor: same selection, other samples
                let mut un = base_uni(&cam, sun_dir(sun), 9, 4, Community::Mixed, false, true);
                un.res[3] = 1_000_000;
                let (i2, _) = gpu.render(&un, spp, 4);
                let (l0, l1, l2) = (luma8(&i0), luma8(&i1), luma8(&i2));
                let frac = |x: &[f32], y: &[f32]| x.iter().zip(y).filter(|(a, b)| (*a - *b).abs() > 2.0).count() as f64 / x.len() as f64;
                let mut bd: Vec<f32> = blocks(&l1, w, h, blk, &|_, _| true).iter().zip(blocks(&l0, w, h, blk, &|_, _| true).iter()).map(|(a, b)| (a.2 - b.2).abs()).collect();
                let bp99 = pct(&mut bd, 0.99);
                // ADR 0010 Amendment 1 resolved frames: mean of 8 fixed sample sets, primary
                // estimator (no shadow or bounce rays, which decorrelate whole paths when one plant
                // changes level), current vs previous selection; noise floor = other 8 sample sets
                let mut ur = base_uni(&cam, sun_dir(sun), 9, 1, Community::Mixed, false, true);
                ur.mode[3] = 2;
                let (r1, _) = gpu.render(&ur, 8, 8);
                ur.lodc = [prev.pos[0], prev.pos[1], prev.pos[2], 0.0];
                let (r0, _) = gpu.render(&ur, 8, 8);
                let mut urn = base_uni(&cam, sun_dir(sun), 9, 1, Community::Mixed, false, true);
                urn.mode[3] = 2;
                urn.res[3] = 1_000_000;
                let (r2, _) = gpu.render(&urn, 8, 8);
                let (q0, q1, q2) = (luma8(&r0), luma8(&r1), luma8(&r2));
                let row = json!({
                    "target": which, "sun": format!("{sun:?}"), "pair": format!("L{la}-L{lb}"), "dist": dm,
                    "step": step, "pop_frac": frac(&l1, &l0), "noise_floor_frac": frac(&l1, &l2),
                    "pop_block_p99": bp99,
                    "pop_resolved_primary": frac(&q1, &q0), "noise_resolved_primary": frac(&q1, &q2),
                });
                save_png(&od.join(format!("{which}-{sun:?}-L{la}.png")), w, h, &ia);
                save_png(&od.join(format!("{which}-{sun:?}-L{lb}.png")), w, h, &ib);
                eprintln!("{row}");
                let p = out_dir().join(if quick { "handoff-quick.json" } else { "handoff.json" });
                upsert(&p, &["target", "sun", "pair"], row);
            }
        }
    }
}

fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64() * 1e3
}

/// GPU timing along the approach: camera distance 10 km -> 0.3 m, 1920 x 1080, one sample per
/// pixel, three estimators: "primary" (first hit and its shading, no shadow rays: the part a
/// rasterizer would replace), "direct" (plus the sun shadow ray) and "path" (plus one bounce).
pub fn cmd_bench(a: &[&str]) {
    let quick = a.contains(&"quick");
    let tag = a.iter().find(|s| s.starts_with("tag=")).map(|s| s[4..].to_string()).unwrap_or("base".into());
    let lib = library();
    let mut gpu = Gpu::new(&lib);
    load_material(&gpu);
    let (w, h) = (1920u32, 1080u32);
    let smoke = a.contains(&"smoke");
    let nf = if smoke { 4 } else if quick { 20 } else { 60 };
    let reps = if smoke { 1 } else if quick { 3 } else { 5 };
    // chunked: target=, sun=, frames=a..b; rows are appended (bench.sh removes the file first)
    let (f0, f1) = opt(a, "frames")
        .map(|r| {
            let (x, y) = r.split_once("..").unwrap();
            (x.parse::<usize>().unwrap(), y.parse::<usize>().unwrap().min(nf))
        })
        .unwrap_or((0, nf));
    let p = out_dir().join(format!("bench-{tag}.jsonl"));
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&p).unwrap();
    use std::io::Write;
    for which in ["sage", "oak"] {
        if opt(a, "target").is_some_and(|t| t != which) {
            continue;
        }
        let tg = target(&lib, which);
        for sun in [Sun::Side, Sun::Hot] {
            if opt(a, "sun").is_some_and(|t| t != format!("{sun:?}")) {
                continue;
            }
            for i in f0..f1 {
                let d = 10000.0f32 * (0.3f32 / 10000.0).powf(i as f32 / (nf - 1) as f32);
                let cam = look(tg, d, w, h);
                let inst = view_instances(&lib, &cam, LOD.d23.1 * 1.05, Community::Mixed);
                load_scene(&mut gpu, &lib, &inst);
                let bufs = gpu.timing_buffers(w, h);
                // S14_EST=primary (comma list) restricts the estimators (S14b cost runs)
                let ests = std::env::var("S14_EST").unwrap_or("primary,direct,path".into());
                for (est, maxv) in [("primary", 1u32), ("direct", 1u32), ("path", 2u32)] {
                    if !ests.split(',').any(|e| e == est) {
                        continue;
                    }
                    let mut u = base_uni(&cam, sun_dir(sun), 9, maxv, Community::Mixed, false, have_material());
                    if est == "primary" {
                        u.mode[3] = 2; // no shadow rays: primary visibility and shading only
                    }
                    // warm-up: at least 0.5 s of continuous GPU work (heat passes of about 40 ms
                    // plus discarded frames) so the clock is at full speed after the CPU-side
                    // scene load; 3 frames with 4 ms of heat left most frames at 780 MHz (e04).
                    let tw = std::time::Instant::now();
                    while tw.elapsed().as_secs_f64() < 0.5 {
                        gpu.timed(&u, &bufs, 40.0);
                    }
                    for r in 0..reps {
                        let wall = now_ms();
                        let (ms, hm) = gpu.timed(&u, &bufs, 4.0);
                        let row = json!({"target": which, "sun": format!("{sun:?}"), "frame": i, "dist": d, "est": est, "rep": r, "ms": ms, "heat_ms": hm, "wall_ms": wall, "plants": inst.len()});
                        writeln!(f, "{row}").unwrap();
                    }
                }
                if i % 10 == 0 {
                    eprintln!("{which} {sun:?} frame {i}/{nf} d {d:.1} m plants {}", inst.len());
                }
            }
        }
    }
    println!("{}", p.display());
}
