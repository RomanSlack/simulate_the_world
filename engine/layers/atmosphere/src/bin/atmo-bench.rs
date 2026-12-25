//! Atmosphere bench (atmosphere-0003).
//!
//! atmo-bench timing [frames]      GPU ms of pass `atmosphere.lut`, recomputed and skipped.
//!                                 Run through `tools/gpu-lock` (exclusive). A busy companion
//!                                 pass keeps the GPU at full clock; nvidia-smi is sampled.
//! atmo-bench dump <dir> [--quick] Engine radiance for the reference comparison and renders:
//!                                 LUTs from the GPU pass, sky by the CPU LUT ray march.
//!                                 GPU use is correctness only: `tools/gpu-lock --shared`.
//!
//! Output: one JSON object per line on stdout; dump files in <dir>.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use stw_atmosphere::lut_pass::{self, LutPass, MULTISCATTER_LUT, TRANSMITTANCE_LUT, import_luts, read_lut, read_multiscatter, shared_state};
use stw_atmosphere::model::{Luts, Model, dot, sky_radiance, sky_radiance_parts};
use stw_atmosphere::AtmosphereParams;
use stw_render_core::testing::BusyPass;
use stw_render_core::{FrameGraph, GpuContext, ResourceId, register_pass};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("timing") => timing(args.get(2).and_then(|s| s.parse().ok()).unwrap_or(400)),
        Some("lutexp") => lutexp(),
        Some("dump") => dump(Path::new(args.get(2).expect("dump <dir>")), args.iter().any(|a| a == "--quick")),
        _ => eprintln!("usage: atmo-bench timing [frames] | dump <dir> [--quick]"),
    }
}

// ---------------------------------------------------------------- timing

struct Clocks {
    stop: Arc<AtomicBool>,
    handle: std::thread::JoinHandle<Vec<(String, f64)>>,
}

impl Clocks {
    fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let handle = std::thread::spawn(move || {
            let mut v = Vec::new();
            while !flag.load(Ordering::Relaxed) {
                if let Ok(o) = std::process::Command::new("nvidia-smi")
                    .args(["--query-gpu=pstate,clocks.gr", "--format=csv,noheader,nounits"])
                    .output()
                {
                    let s = String::from_utf8_lossy(&o.stdout);
                    let mut it = s.trim().split(',').map(str::trim);
                    if let (Some(ps), Some(mhz)) = (it.next(), it.next()) {
                        v.push((ps.to_string(), mhz.parse().unwrap_or(0.0)));
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            v
        });
        Self { stop, handle }
    }

    fn stop(self) -> serde_json::Value {
        self.stop.store(true, Ordering::Relaxed);
        let v = self.handle.join().unwrap();
        let mut mhz: Vec<f64> = v.iter().map(|s| s.1).collect();
        mhz.sort_by(f64::total_cmp);
        let p0 = v.iter().filter(|s| s.0 == "P0").count();
        serde_json::json!({
            "samples": v.len(), "p0_fraction": p0 as f64 / v.len().max(1) as f64,
            "mhz_min": mhz.first(), "mhz_median": mhz.get(mhz.len() / 2), "mhz_max": mhz.last(),
        })
    }
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn timing(frames: usize) {
    let gpu = GpuContext::headless().expect("GPU");
    const BUSY: ResourceId = ResourceId::Shared("bench.busy");
    let mut g = FrameGraph::new(&gpu, 8);
    import_luts(&mut g, &gpu);
    BusyPass::import_buffer(&mut g, &gpu, BUSY, 1 << 20);
    // ~1 to 2 ms of ALU work per frame keeps the GPU in P0 between LUT passes.
    register_pass(&mut g, Box::new(BusyPass::new(&gpu, "bench.busy", BUSY, &[], &[BUSY], 1 << 20, 2048)));
    let st = shared_state(AtmosphereParams::natural_present_slc());
    register_pass(&mut g, Box::new(LutPass::new(&gpu, st.clone())));
    // Warm up: pipelines, clocks.
    for _ in 0..200 {
        st.lock().unwrap().force = true;
        g.run_frame(&gpu).unwrap();
    }
    g.finish(&gpu);
    g.drain_timings();
    let clocks = Clocks::start();
    let mut recompute = Vec::new();
    let mut skipped = Vec::new();
    let mut busy = Vec::new();
    for phase in 0..2 {
        for _ in 0..frames {
            if phase == 0 {
                st.lock().unwrap().force = true;
            }
            g.run_frame(&gpu).unwrap();
            for t in g.drain_timings() {
                for (name, ms) in &t.passes {
                    if *name == lut_pass::PASS_NAME {
                        if t.dispatches >= 3 { recompute.push(*ms) } else { skipped.push(*ms) }
                    } else {
                        busy.push(*ms);
                    }
                }
            }
        }
        g.finish(&gpu);
        for t in g.drain_timings() {
            for (name, ms) in &t.passes {
                if *name == lut_pass::PASS_NAME {
                    if t.dispatches >= 3 { recompute.push(*ms) } else { skipped.push(*ms) }
                }
            }
        }
    }
    let clocks = clocks.stop();
    let errors = gpu.take_errors();
    let out = serde_json::json!({
        "metric": "pass.atmosphere.lut",
        "adapter": gpu.adapter_info.name, "driver": gpu.adapter_info.driver_info,
        "frames_recompute": recompute.len(), "frames_skipped": skipped.len(),
        "recompute_ms_p50": pct(&mut recompute.clone(), 0.5), "recompute_ms_p99": pct(&mut recompute.clone(), 0.99),
        "recompute_ms_max": pct(&mut recompute, 1.0),
        "skipped_ms_p50": pct(&mut skipped.clone(), 0.5), "skipped_ms_p99": pct(&mut skipped, 0.99),
        "busy_pass_ms_p50": pct(&mut busy, 0.5),
        "budget_ms_recompute": lut_pass::BUDGET_MS_RECOMPUTE,
        "transmittance_steps": lut_pass::TRANSMITTANCE_STEPS, "multiscatter_steps": lut_pass::MULTISCATTER_STEPS,
        "clocks": clocks, "errors": errors,
    });
    println!("{out}");
}

// ---------------------------------------------------------------- LUT storage experiment

/// f32 -> nearest f16 -> f32 (round to nearest even), to simulate Rgba16Float storage.
fn round_f16(x: f32) -> f32 {
    let b = x.to_bits();
    let sign = b & 0x8000_0000;
    let a = f32::from_bits(b & 0x7fff_ffff);
    if a >= 65520.0 {
        return f32::from_bits(sign | 0x7f80_0000);
    }
    if a < 6.103_515_6e-5 {
        // Subnormal range: quantum 2^-24.
        let q = (a * 16_777_216.0).round_ties_even() / 16_777_216.0;
        return f32::from_bits(sign | q.to_bits());
    }
    let m = b & 0x7fff_ffff;
    let rounded = (m + 0x0fff + ((m >> 13) & 1)) & !0x1fff;
    f32::from_bits(sign | rounded)
}

/// CPU-only: max/p99 relative error of the transmittance LUT for storage variants
/// (transmittance vs optical depth, f32 vs f16, sizes), exact bilinear weights, over the
/// same 1,000-pair sample as the GPU test plus a 100,000-pair sample.
fn lutexp() {
    use stw_atmosphere::model::{Lut2, build_transmittance_lut};
    for (pname, p) in [("natural_present_slc", AtmosphereParams::natural_present_slc()), ("hillaire2020", AtmosphereParams::hillaire2020())] {
        let m = Model::new(&p);
        let mut rng = 20261210u64;
        let mut next = || {
            rng = rng.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = rng;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
        };
        let mut pairs = Vec::new();
        while pairs.len() < 20_000 {
            let r = m.bottom + next() * (m.top - m.bottom);
            let mu = next() * 2.0 - 1.0;
            if m.distance_to_ground(r, mu).is_none() {
                pairs.push((r, mu, m.transmittance_to_top(r, mu, 10_000)));
            }
        }
        let sizes: Vec<(usize, usize)> = std::env::var("LUT_SIZES").ok().map(|s| s.split(',').map(|wh| { let mut it = wh.split('x').map(|x| x.parse().unwrap()); (it.next().unwrap(), it.next().unwrap()) }).collect()).unwrap_or(vec![(256, 64), (512, 128)]);
        for (w, h) in sizes {
            let base = build_transmittance_lut(&p, w, h, std::env::var("LUT_STEPS").map(|s| s.parse().unwrap()).unwrap_or(2_000));
            let stores: Vec<String> = std::env::var("LUT_STORES").map(|s| s.split(',').map(String::from).collect()).unwrap_or(["T_f32", "T_f16", "tau_f32", "tau_f16", "lntau_f32", "lntau_f16"].map(String::from).to_vec());
            for store in stores.iter().map(String::as_str) {
                let data: Vec<[f32; 4]> = base.data.iter().map(|v| {
                    let mut o = *v;
                    for c in 0..3 {
                        let tau = (v[c] as f64).exp();
                        let x = if store.starts_with("tau") {
                            tau as f32
                        } else if store.starts_with("lntau") {
                            tau.max(1e-12).ln() as f32
                        } else {
                            (-tau).exp() as f32
                        };
                        o[c] = if store.ends_with("f16") { round_f16(x) } else { x };
                    }
                    o
                }).collect();
                let lut = Lut2 { width: w, height: h, data };
                let mut errs = Vec::new();
                let mut errs_floor = Vec::new();
                for &(r, mu, t) in &pairs {
                    let (u, v) = m.transmittance_uv(r, mu, w as f64, h as f64);
                    let s = lut.sample(u, v);
                    for c in 0..3 {
                        let g = if store.starts_with("tau") {
                            (-s[c]).exp()
                        } else if store.starts_with("lntau") {
                            (-(s[c].exp())).exp()
                        } else {
                            s[c]
                        };
                        let e = (g - t[c]).abs() / t[c];
                        errs.push(e);
                        if t[c] >= 1e-3 { errs_floor.push(e); }
                    }
                }
                let n = errs.len();
                println!("{}", serde_json::json!({"params": pname, "size": [w, h], "store": store,
                    "max_rel": pct(&mut errs.clone(), 1.0), "p99_rel": pct(&mut errs, 0.99),
                    "max_rel_T_ge_1e-3": pct(&mut errs_floor.clone(), 1.0), "samples": n}));
            }
        }
    }
}

// ---------------------------------------------------------------- dump

fn gpu_luts(gpu: &GpuContext, p: AtmosphereParams) -> Luts {
    let mut g = FrameGraph::new(gpu, 4);
    import_luts(&mut g, gpu);
    register_pass(&mut g, Box::new(LutPass::new(gpu, shared_state(p))));
    g.run_frame(gpu).unwrap();
    g.finish(gpu);
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
    Luts {
        transmittance: read_lut(gpu, g.resources().texture(TRANSMITTANCE_LUT)),
        multiscatter: read_multiscatter(gpu, g.resources().texture(MULTISCATTER_LUT), 0),
        multiscatter_albedo: read_multiscatter(gpu, g.resources().texture(MULTISCATTER_LUT), 1),
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load_json(p: &Path) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))).unwrap()
}

fn f64s(v: &serde_json::Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}

fn write_f32(path: &Path, data: &[f32]) {
    std::fs::write(path, bytemuck::cast_slice(data)).unwrap();
}

/// Local frame at the observer: up = +z, sun in the x-z plane at azimuth 0.
fn sun_dir(elev_deg: f64) -> [f64; 3] {
    let e = elev_deg.to_radians();
    [e.cos(), 0.0, e.sin()]
}

fn view_dir(vza_deg: f64, raz_deg: f64) -> [f64; 3] {
    let (z, a) = (vza_deg.to_radians(), raz_deg.to_radians());
    [z.sin() * a.cos(), z.sin() * a.sin(), z.cos()]
}

fn dump(dir: &Path, quick: bool) {
    std::fs::create_dir_all(dir).unwrap();
    // STW_SOFTWARE=1: the LUT pass on llvmpipe (same SPIR-V, no GPU lock needed).
    let gpu = if std::env::var("STW_SOFTWARE").is_ok_and(|v| v == "1") {
        GpuContext::new(&stw_render_core::ContextDesc::software()).expect("llvmpipe")
    } else {
        GpuContext::headless().expect("GPU")
    };
    let refdir = repo_root().join("bench/refs/public/atmosphere");
    let dome_ref = load_json(&refdir.join("sky_dome_slc.json"));
    let meta = &dome_ref["meta"];
    let sun_rgb = f64s(&meta["solar_toa_rgb_w_m2"]);
    let vza = f64s(&meta["vza_deg"]);
    let raz = f64s(&meta["raz_deg"]);
    let steps = if quick { 32 } else { 128 };

    // ---- Sky dome from the valley floor.
    let p = AtmosphereParams::natural_present_slc();
    let m = Model::new(&p);
    let luts = gpu_luts(&gpu, p);
    let obs = [0.0, 0.0, m.bottom + 1.0];
    let mut dome = serde_json::Map::new();
    let elevs = [-4.0, 2.0, 5.0, 15.0, 30.0, 60.0];
    for &e in &elevs {
        let sun = sun_dir(e);
        let mut grid = Vec::new();
        let mut parts_rest = Vec::new();
        let mut parts_mie = Vec::new();
        for &z in &vza {
            let mut row = Vec::new();
            let mut row_rest = Vec::new();
            let mut row_mie = Vec::new();
            for &a in &raz {
                let v = view_dir(z, a);
                let pt = sky_radiance_parts(&m, &luts, obs, v, sun, steps);
                let l = pt.radiance(m.mie_phase(dot(v, sun)));
                row.push([l[0] * sun_rgb[0], l[1] * sun_rgb[1], l[2] * sun_rgb[2]]);
                row_rest.push([0, 1, 2].map(|c| pt.rest[c] * sun_rgb[c]));
                row_mie.push([0, 1, 2].map(|c| pt.mie[c] * sun_rgb[c]));
            }
            grid.push(row);
            parts_rest.push(row_rest);
            parts_mie.push(row_mie);
        }
        // Direct-beam transmittance from the observer towards the sun (LUT and exact).
        let mu_s = dot(obs, sun) / dot(obs, obs).sqrt();
        let t_lut = luts.sun_transmittance(&m, dot(obs, obs).sqrt(), mu_s);
        let t_exact = stw_atmosphere::transmittance(obs, sun, &p);
        dome.insert(format!("{e}"), serde_json::json!({
            "rgb": grid, "direct_transmittance_lut": t_lut, "direct_transmittance_cpu": t_exact,
            "parts": {"rest": parts_rest, "mie_without_phase": parts_mie},
        }));
        // Fisheye (equidistant, zenith at the centre, sun to the right), for the gallery.
        let n = if quick { 96 } else { 384 };
        let mut img = vec![0f32; n * n * 3];
        for y in 0..n {
            for x in 0..n {
                let (u, v) = ((x as f64 + 0.5) / n as f64 * 2.0 - 1.0, 1.0 - (y as f64 + 0.5) / n as f64 * 2.0);
                let rr = (u * u + v * v).sqrt();
                if rr > 1.0 {
                    continue;
                }
                let z = rr * 90.0;
                let a = v.atan2(u).to_degrees();
                let l = sky_radiance(&m, &luts, obs, view_dir(z.min(89.9), a), sun, steps / 2);
                for c in 0..3 {
                    img[(y * n + x) * 3 + c] = (l[c] * sun_rgb[c]) as f32;
                }
            }
        }
        write_f32(&dir.join(format!("dome_e{e:+03}.f32")), &img);
    }
    std::fs::write(dir.join("engine_dome.json"), serde_json::json!({
        "params": format!("{p:?}"), "steps": steps, "vza_deg": vza, "raz_deg": raz, "dome": dome,
        "fisheye_size": if quick { 96 } else { 384 },
    }).to_string()).unwrap();

    // ---- Limb from 400 km, sea-level atmosphere (same geometry as the MYSTIC rays).
    let ps = AtmosphereParams::natural_present_sea_level();
    let ms = Model::new(&ps);
    let luts_s = gpu_luts(&gpu, ps);
    let limb_ref = load_json(&refdir.join("limb_400km.json"));
    if limb_ref["limb"].as_array().is_none_or(|a| a.is_empty()) {
        println!("{}", serde_json::json!({"dump": dir.display().to_string(), "limb": "skipped: no reference rays yet"}));
        return;
    }
    let mut cut = Vec::new();
    let mut cam = [0.0; 3];
    let mut sun = [0.0; 3];
    for e in limb_ref["limb"].as_array().unwrap() {
        let g = &e["geometry"];
        cam = f64s(&g["camera_km"]).iter().map(|x| x * 1e3).collect::<Vec<_>>().try_into().unwrap();
        sun = f64s(&g["sun"]).try_into().unwrap();
        let d: [f64; 3] = f64s(&g["dir"]).try_into().unwrap();
        let l = sky_radiance(&ms, &luts_s, cam, d, sun, steps * 2);
        cut.push(serde_json::json!({"tangent_km": e["tangent_km"], "rgb": [l[0] * sun_rgb[0], l[1] * sun_rgb[1], l[2] * sun_rgb[2]]}));
    }
    // Limb image: camera looking at the h = 0 tangent direction, 16:9, 12 deg wide.
    let (w, h) = if quick { (160, 90) } else { (640, 360) };
    let look = {
        let s = ms.bottom / dot(cam, cam).sqrt();
        let nadir = s.asin();
        [nadir.sin(), 0.0, -nadir.cos()]
    };
    let up = {
        let z = [0.0, 0.0, 1.0];
        let k = dot(z, look);
        let v = [z[0] - k * look[0], z[1] - k * look[1], z[2] - k * look[2]];
        let n = dot(v, v).sqrt();
        v.map(|x| x / n)
    };
    let right = [look[1] * up[2] - look[2] * up[1], look[2] * up[0] - look[0] * up[2], look[0] * up[1] - look[1] * up[0]];
    let fov = 12f64.to_radians();
    let tan_h = (fov / 2.0).tan();
    let tan_v = tan_h * h as f64 / w as f64;
    // Centre the frame 1.5 deg above the h = 0 tangent so the band and some disc show.
    let tilt = 1.0f64.to_radians();
    let mut img = vec![0f32; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let sx = ((x as f64 + 0.5) / w as f64 * 2.0 - 1.0) * tan_h;
            let sy = (1.0 - (y as f64 + 0.5) / h as f64 * 2.0) * tan_v + tilt.tan();
            let mut d = [0.0; 3];
            for i in 0..3 {
                d[i] = look[i] + sx * right[i] + sy * up[i];
            }
            let n = dot(d, d).sqrt();
            let d = d.map(|v| v / n);
            let l = sky_radiance(&ms, &luts_s, cam, d, sun, steps);
            for c in 0..3 {
                img[(y * w + x) * 3 + c] = (l[c] * sun_rgb[c]) as f32;
            }
        }
    }
    write_f32(&dir.join("limb.f32"), &img);
    std::fs::write(dir.join("engine_limb.json"), serde_json::json!({
        "cut": cut, "image_size": [w, h], "fov_deg": 12.0, "tilt_deg": 1.0,
    }).to_string()).unwrap();
    println!("{}", serde_json::json!({"dump": dir.display().to_string(), "quick": quick, "steps": steps}));
}
