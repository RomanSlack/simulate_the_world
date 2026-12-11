use crate::*;

pub fn cmd_lib() {
    let l = library();
    let mut tot = [0usize; 3];
    for (i, v) in l.vars.iter().enumerate() {
        let rad = [v.bmin[0].abs(), v.bmin[1].abs(), v.bmax[0].abs(), v.bmax[1].abs()].iter().cloned().fold(0.0f32, f32::max) * std::f32::consts::SQRT_2;
        let reach = (v.ell_c[0].powi(2) + v.ell_c[1].powi(2)).sqrt() + v.ell_a;
        println!("        grid radius {rad:.2} m, ellipsoid reach {reach:.2} m, ellipsoid z {:.2}..{:.2}{}", v.ell_c[2] - v.ell_b, v.ell_c[2] + v.ell_b, if reach > rad { "  ELLIPSOID OUTSIDE GRID RADIUS" } else { "" });
        println!(
            "var {i:2} {:?}: h {:.2} m  box {:.2}..{:.2}  leaves {:6}  wood {:4}  leaf area {:.2} m2  prims L0/L1 {}/{}  ell a {:.2} b {:.2} c.z {:.2}  Omega {:.3} sig {:.2}/m",
            v.species, v.height, v.bmin[0], v.bmax[0], v.leaves, v.wood, v.leaf_area, v.prims[0].len(), v.prims[2].len(), v.ell_a, v.ell_b, v.ell_c[2], v.omega, v.sig
        );
        let f: Vec<String> = v.fit.iter().map(|f| format!("{:.0}:{:.3}/{:.3}", f.0, f.1, f.2)).collect();
        println!("        A_eff L1/L2 by view zenith: {}", f.join(" "));
        for k in 0..3 {
            tot[k] += v.prims[k].len();
        }
    }
    println!("total prims L0/L0m/L1: {tot:?}  outline area fractions sage {:.3} oak {:.3}", l.frac[0], l.frac[1]);
    for (s, o) in l.optics.iter().enumerate() {
        let g: Vec<String> = (0..plants::NMU).step_by(3).map(|i| format!("{:+.2}:{:.3}", plants::mu_of(i), o.gn[i])).collect();
        println!("species {s} Gn(mu): {}  leaf fraction at mu=+0.03: {:.3}", g.join(" "), o.leaf_frac[plants::NMU / 2]);
    }
    // realized sagebrush cover and densities on a 100 x 100 m sage-only and oak-only tile
    let pls = scene::placement_seed();
    for (name, com) in [("sage", Community::SageOnly), ("oak 3 m clone", Community::OakOnly(3.0))] {
        let inst = scene::gen_region(&l, &pls, com, 0.0, 0.0, 100.0, 100.0, &|_, _| true);
        // cover by rasterizing crown ellipses (L2 envelope) at 5 cm
        let n = 2000usize;
        let mut cov = vec![false; n * n];
        for it in &inst {
            let v = &l.vars[it.var as usize];
            let a = v.ell_a * it.scale;
            let (c, s) = (it.yaw.cos(), it.yaw.sin());
            let cx = it.pos[0] + c * v.ell_c[0] * it.scale - s * v.ell_c[1] * it.scale;
            let cy = it.pos[1] + s * v.ell_c[0] * it.scale + c * v.ell_c[1] * it.scale;
            let (i0, i1) = (((cx - a) / 0.05).floor().max(0.0) as usize, (((cx + a) / 0.05).ceil() as usize).min(n - 1));
            let (j0, j1) = (((cy - a) / 0.05).floor().max(0.0) as usize, (((cy + a) / 0.05).ceil() as usize).min(n - 1));
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let (x, y) = ((i as f32 + 0.5) * 0.05 - cx, (j as f32 + 0.5) * 0.05 - cy);
                    if x * x + y * y <= a * a {
                        cov[j * n + i] = true;
                    }
                }
            }
        }
        let c = cov.iter().filter(|&&b| b).count() as f64 / (n * n) as f64;
        let lai: f64 = inst.iter().map(|it| l.vars[it.var as usize].leaf_area * (it.scale as f64).powi(2)).sum::<f64>() / 1e4;
        println!("{name}: {} plants/ha, crown-envelope cover {:.1}%, LAI {:.2}", inst.len(), c * 100.0, lai);
    }
    let t = target(&l, "sage");
    let to = target(&l, "oak");
    println!("targets: sage {t:?}  oak clone {to:?}");
}

fn parse_sun(s: &str) -> Sun {
    if s == "hot" { Sun::Hot } else { Sun::Side }
}

pub fn cmd_still(a: &[&str]) {
    let which = a.first().copied().unwrap_or("sage");
    let dist: f32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(5.0);
    let sun = parse_sun(a.get(2).copied().unwrap_or("side"));
    let force: u32 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(9);
    let spp: u32 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(16);
    let scale: f32 = a.get(5).and_then(|s| s.parse().ok()).unwrap_or(0.5);
    let autumn = a.contains(&"autumn");
    let lib = library();
    let mut gpu = Gpu::new(&lib);
    load_material(&gpu);
    let (w, h) = ((1920.0 * scale) as u32, (1080.0 * scale) as u32);
    let tg = target(&lib, which);
    let cam = look(tg, dist, w, h);
    let rmax = if force == 9 { LOD.d23.1 * 1.05 } else { 2500.0 };
    let t0 = std::time::Instant::now();
    let inst = view_instances(&lib, &cam, rmax, Community::Mixed);
    load_scene(&mut gpu, &lib, &inst);
    eprintln!("{} instances, scene {:.1} s", inst.len(), t0.elapsed().as_secs_f64());
    let t1 = std::time::Instant::now();
    let u = base_uni(&cam, sun_dir(sun), force, 4, Community::Mixed, autumn, have_material());
    let (img, _) = gpu.render(&u, spp, 4);
    eprintln!("render {spp} spp {:.1} s", t1.elapsed().as_secs_f64());
    let p = out_dir().join(format!("still-{which}-{dist}-{:?}-f{force}{}.png", sun, if autumn { "-autumn" } else { "" }));
    save_png(&p, w, h, &img);
    println!("{}", p.display());
}

pub fn mat_path() -> PathBuf {
    data_dir().join("material-v2.bin")
}
pub fn have_material() -> bool {
    mat_path().exists()
}
pub fn load_material(gpu: &Gpu) {
    if let Ok(b) = std::fs::read(mat_path()) {
        let m: Vec<f32> = bytemuck::pod_collect_to_vec(&b);
        if m.len() == gpu::MAT_LEN {
            gpu.set_material(&m);
        }
    }
}


pub use crate::measure::{cmd_bake, cmd_bands, cmd_bench, cmd_gonio, cmd_handoff};
