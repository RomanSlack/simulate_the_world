//! Sky bench (atmosphere-0004): the sky-view LUT and composite passes.
//!
//! sky-bench dome <dir> [--quick]     Scene `sky-dome-slc` through the shipping GPU path:
//!                                    atmosphere.lut + atmosphere.sky, then the shader
//!                                    function sky_radiance(dir) at the reference view grid
//!                                    and on fisheye images. Writes engine_dome.json in the
//!                                    format of tools/reference/compare.py.
//!                                    `tools/gpu-lock --shared`.
//! sky-bench render <dir> [--quick]   Frames from atmosphere.composite (color.hdr read back)
//!                                    for the gallery. `tools/gpu-lock --shared`.
//! sky-bench timing [frames]          GPU ms of atmosphere.sky and atmosphere.composite at
//!                                    1920 x 1080, every pixel sky (the composite's worst
//!                                    case). A busy pass keeps the GPU at full clock;
//!                                    nvidia-smi is sampled. `tools/gpu-lock` (exclusive).
//! sky-bench spectral <params.json> <phase.json> <out.json>
//!                                    CPU only: the same model run at 81 wavelengths
//!                                    (parameters from derive_params.py, phase tables from
//!                                    opac_phase.py) and at the engine's 3, to separate the
//!                                    RGB error from the model error (spec open question 2).
//!
//! Output: one JSON object per line on stdout; files in <dir>.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use glam::{DMat4, DVec3};
use rayon::prelude::*;
use stw_atmosphere::lut_pass::read_lut;
use stw_atmosphere::model::{Luts, Model, build_multiscatter_lut, build_transmittance_lut, dot, sky_radiance};
use stw_atmosphere::params::{MIE_PHASE_TABLE_SIZE, MiePhaseTable};
use stw_atmosphere::sky_pass::{COLOR_HDR, COMPOSITE_PASS, SKY_PASS, SKY_VIEW_STEPS, probe_sky, standalone_graph};
use stw_atmosphere::AtmosphereParams;
use stw_render_core::testing::BusyPass;
use stw_render_core::{FrameGraph, GpuContext, ResourceId, TimingMode, register_pass};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let quick = args.iter().any(|a| a == "--quick");
    match args.get(1).map(String::as_str) {
        Some("dome") => dome(Path::new(args.get(2).expect("dome <dir>")), quick),
        Some("render") => render(Path::new(args.get(2).expect("render <dir>")), quick),
        Some("timing") => timing(args.get(2).and_then(|s| s.parse().ok()).unwrap_or(400)),
        Some("spectral") => spectral(Path::new(&args[2]), Path::new(&args[3]), Path::new(&args[4])),
        Some("cpu-dome") => cpu_dome(Path::new(args.get(2).expect("cpu-dome <dir>"))),
        Some("second-order") => second_order(args.get(2).and_then(|s| s.parse().ok()).unwrap_or(8192)),
        _ => eprintln!("usage: sky-bench dome <dir> [--quick] | render <dir> [--quick] | timing [frames] | spectral <params> <phase> <out>"),
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The reference GPU, or llvmpipe with `STW_SOFTWARE=1` (correctness runs that need no
/// GPU lock; timings from it mean nothing).
fn context() -> GpuContext {
    if std::env::var("STW_SOFTWARE").is_ok_and(|v| v == "1") {
        GpuContext::new(&stw_render_core::ContextDesc::software()).expect("llvmpipe")
    } else {
        GpuContext::headless().expect("GPU")
    }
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

// ---------------------------------------------------------------- scene geometry

/// The sky-dome-slc observer: Salt Lake Valley floor, 40.70 N, 111.96 W, 1 m above the
/// ground of `natural_present_slc`. The world frame is ECEF-oriented (camera-relative),
/// so the up vector is not an axis: this exercises the pass's basis code.
struct Site {
    up: DVec3,
    east: DVec3,
    north: DVec3,
}

impl Site {
    fn slc() -> Self {
        let (lat, lon) = (40.70f64.to_radians(), (-111.96f64).to_radians());
        Self {
            up: DVec3::new(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin()),
            east: DVec3::new(-lon.sin(), lon.cos(), 0.0),
            north: DVec3::new(-lat.sin() * lon.cos(), -lat.sin() * lon.sin(), lat.cos()),
        }
    }

    /// Direction at elevation `el` and azimuth `az` (degrees, clockwise from north).
    fn dir(&self, el: f64, az: f64) -> DVec3 {
        let (e, a) = (el.to_radians(), az.to_radians());
        (self.east * a.sin() + self.north * a.cos()) * e.cos() + self.up * e.sin()
    }
}

/// Sun azimuth used for the dome (any; the sky is symmetric about the sun's vertical).
const SUN_AZ: f64 = 137.0;

/// Camera-relative view-projection looking along `fwd` with `up`, reversed-Z infinite.
fn view_proj(fwd: DVec3, up: DVec3, fov_y_deg: f64, aspect: f64) -> DMat4 {
    DMat4::perspective_infinite_reverse_rh(fov_y_deg.to_radians(), aspect, 0.1) * DMat4::look_to_rh(DVec3::ZERO, fwd, up)
}

// ---------------------------------------------------------------- dome

fn dome(dir: &Path, quick: bool) {
    std::fs::create_dir_all(dir).unwrap();
    let gpu = context();
    let refdir = repo_root().join("bench/refs/public/atmosphere");
    let dome_ref = load_json(&refdir.join("sky_dome_slc.json"));
    let meta = &dome_ref["meta"];
    // The reference's own Kurucz solar spectrum, so solar-spectrum differences (TSIS-1 vs
    // Kurucz, about 1%) stay out of the atmosphere metric.
    let sun_rgb = f64s(&meta["solar_toa_rgb_w_m2"]);
    let vza = f64s(&meta["vza_deg"]);
    let raz = f64s(&meta["raz_deg"]);
    let p = AtmosphereParams::natural_present_slc();
    let (mut g, sky) = standalone_graph(&gpu, p, 64, 64);
    let site = Site::slc();
    let n = if quick { 96 } else { 384 };
    let mut out = serde_json::Map::new();
    for &e in &[-4.0, 2.0, 5.0, 15.0, 30.0, 60.0] {
        {
            let mut st = sky.lock().unwrap();
            st.frame.up = site.up;
            st.frame.height_m = 1.0;
            st.frame.sun_dir = site.dir(e, SUN_AZ);
            st.frame.solar_irradiance = [sun_rgb[0], sun_rgb[1], sun_rgb[2]];
            // Twilight values need a larger scale to stay in f16's normal range.
            st.frame.pre_exposure = if e < 0.0 { 1.0 } else { 0.01 };
        }
        g.run_frame(&gpu).unwrap();
        g.finish(&gpu);
        let mut dirs = Vec::new();
        for &z in &vza {
            for &a in &raz {
                let d = site.dir(90.0 - z, SUN_AZ + a);
                dirs.push([d.x as f32, d.y as f32, d.z as f32, 0.0]);
            }
        }
        // Fisheye (equidistant, zenith at the centre, sun to the right), for the gallery.
        let mut fish = Vec::new();
        for y in 0..n {
            for x in 0..n {
                let (u, v) = ((x as f64 + 0.5) / n as f64 * 2.0 - 1.0, 1.0 - (y as f64 + 0.5) / n as f64 * 2.0);
                let rr = (u * u + v * v).sqrt().min(1.0);
                let d = site.dir(90.0 - (rr * 90.0).min(89.9), SUN_AZ + v.atan2(u).to_degrees());
                fish.push([d.x as f32, d.y as f32, d.z as f32, 0.0]);
            }
        }
        let k = dirs.len();
        dirs.extend(fish);
        let l = probe_sky(&gpu, &g, &sky, &dirs);
        let grid: Vec<Vec<[f32; 3]>> = (0..vza.len())
            .map(|i| (0..raz.len()).map(|j| { let v = l[i * raz.len() + j]; [v[0], v[1], v[2]] }).collect())
            .collect();
        let mut img = vec![0f32; n * n * 3];
        for (i, v) in l[k..].iter().enumerate() {
            let (x, y) = (i % n, i / n);
            let (u, w) = ((x as f64 + 0.5) / n as f64 * 2.0 - 1.0, 1.0 - (y as f64 + 0.5) / n as f64 * 2.0);
            if u * u + w * w <= 1.0 {
                img[i * 3..i * 3 + 3].copy_from_slice(&v[..3]);
            }
        }
        write_f32(&dir.join(format!("dome_e{e:+03}.f32")), &img);
        out.insert(format!("{e}"), serde_json::json!({"rgb": grid}));
    }
    let errors = gpu.take_errors();
    assert!(errors.is_empty(), "{errors:?}");
    std::fs::write(dir.join("engine_dome.json"), serde_json::json!({
        "path": "GPU: atmosphere.lut + atmosphere.sky (sky-view LUT 192x108x2) + sky_radiance(dir)",
        "steps": SKY_VIEW_STEPS, "vza_deg": vza, "raz_deg": raz, "dome": out, "fisheye_size": n,
        "adapter": gpu.adapter_info.name,
    }).to_string()).unwrap();
    println!("{}", serde_json::json!({"dome": dir.display().to_string(), "quick": quick}));
}

// ---------------------------------------------------------------- render

fn render(dir: &Path, quick: bool) {
    std::fs::create_dir_all(dir).unwrap();
    let gpu = context();
    let (w, h) = if quick { (480, 270) } else { (1920, 1080) };
    let p = AtmosphereParams::natural_present_slc();
    let (mut g, sky) = standalone_graph(&gpu, p, w, h);
    let site = Site::slc();
    // Top-of-atmosphere solar irradiance from celestial (TSIS-1), 1 au.
    let sun = stw_celestial::solar::sun_disc().irradiance_1au;
    let mut frames = Vec::new();
    // (name, sun elevation, sun azimuth, view azimuth, view pitch, vertical fov)
    let shots = [
        ("noon-south", 60.0, 180.0, 180.0, 20.0, 60.0),
        ("afternoon-towards-sun", 15.0, 240.0, 240.0, 8.0, 60.0),
        ("afternoon-away", 15.0, 240.0, 60.0, 8.0, 60.0),
        ("sunset-towards-sun", 2.0, 240.0, 240.0, 8.0, 60.0),
        ("sunset-earth-shadow", 2.0, 240.0, 60.0, 8.0, 60.0),
        ("civil-twilight-west", -4.0, 240.0, 240.0, 10.0, 60.0),
        ("zenith-up", 30.0, 180.0, 180.0, 89.0, 90.0),
    ];
    for (name, el, az, vaz, pitch, fov) in shots {
        {
            let mut st = sky.lock().unwrap();
            st.frame.up = site.up;
            st.frame.height_m = 1.7;
            st.frame.sun_dir = site.dir(el, az);
            st.frame.solar_irradiance = sun;
            st.frame.pre_exposure = 1.0;
            let fwd = site.dir(pitch, vaz);
            st.frame.view_proj = view_proj(fwd, site.up, fov, w as f64 / h as f64);
            st.frame.width = w;
            st.frame.height = h;
        }
        g.run_frame(&gpu).unwrap();
        g.finish(&gpu);
        let img = read_lut(&gpu, g.resources().texture(COLOR_HDR));
        let data: Vec<f32> = img.data.iter().flat_map(|v| [v[0], v[1], v[2]]).collect();
        write_f32(&dir.join(format!("{name}.f32")), &data);
        frames.push(serde_json::json!({"name": name, "sun_elevation_deg": el, "sun_azimuth_deg": az,
            "view_azimuth_deg": vaz, "view_pitch_deg": pitch, "fov_y_deg": fov}));
    }
    let errors = gpu.take_errors();
    assert!(errors.is_empty(), "{errors:?}");
    std::fs::write(dir.join("frames.json"), serde_json::json!({"size": [w, h], "frames": frames,
        "solar_irradiance_rgb_w_m2": sun, "units": "W m-2 sr-1 per Rec.709 channel (pre_exposure 1)"}).to_string()).unwrap();
    println!("{}", serde_json::json!({"render": dir.display().to_string(), "size": [w, h]}));
}

// ---------------------------------------------------------------- timing

struct Clocks {
    stop: Arc<AtomicBool>,
    handle: std::thread::JoinHandle<Vec<(String, f64, f64)>>,
}

impl Clocks {
    fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let handle = std::thread::spawn(move || {
            let mut v = Vec::new();
            while !flag.load(Ordering::Relaxed) {
                if let Ok(o) = std::process::Command::new("nvidia-smi")
                    .args(["--query-gpu=pstate,clocks.gr,utilization.gpu", "--format=csv,noheader,nounits"])
                    .output()
                {
                    let s = String::from_utf8_lossy(&o.stdout);
                    let mut it = s.trim().split(',').map(str::trim);
                    if let (Some(ps), Some(mhz), Some(util)) = (it.next(), it.next(), it.next()) {
                        v.push((ps.to_string(), mhz.parse().unwrap_or(0.0), util.parse().unwrap_or(0.0)));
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
        let util = v.iter().map(|s| s.2).sum::<f64>() / v.len().max(1) as f64;
        serde_json::json!({
            "samples": v.len(), "p0_fraction": p0 as f64 / v.len().max(1) as f64,
            "mhz_min": mhz.first(), "mhz_median": mhz.get(mhz.len() / 2), "mhz_max": mhz.last(),
            "utilization_mean_pct": util,
        })
    }
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn timing(frames: usize) {
    let gpu = context();
    let (w, h) = (1920, 1080);
    let p = AtmosphereParams::natural_present_slc();
    let (mut g, sky) = standalone_graph(&gpu, p, w, h);
    const BUSY: ResourceId = ResourceId::Shared("bench.busy");
    BusyPass::import_buffer(&mut g, &gpu, BUSY, 1 << 20);
    // About 1 to 2 ms of ALU work per frame keeps the GPU in P0 between the timed passes.
    register_pass(&mut g, Box::new(BusyPass::new(&gpu, "bench.busy", BUSY, &[], &[BUSY], 1 << 20, 2048)));
    g.timing = TimingMode::PerPass;
    let site = Site::slc();
    let set_frame = |i: usize| {
        let mut st = sky.lock().unwrap();
        st.frame.up = site.up;
        st.frame.height_m = 1.7;
        // The sun moves a little every frame, as it would: the sky-view LUT is per frame anyway.
        st.frame.sun_dir = site.dir(15.0 + (i % 100) as f64 * 0.01, 240.0);
        st.frame.solar_irradiance = [1.5, 1.6, 1.7];
        st.frame.pre_exposure = 0.05;
        st.frame.view_proj = view_proj(site.dir(10.0, 200.0), site.up, 60.0, w as f64 / h as f64);
        st.frame.width = w;
        st.frame.height = h;
    };
    // Untimed warm-up: pipelines, clocks. 300 frames (about 1 s) left the GPU at
    // 1,440 MHz on 2026-12-11; boost takes several seconds of load.
    let warm = std::time::Instant::now();
    let mut i = 0;
    while i < 300 || warm.elapsed().as_secs_f64() < 8.0 {
        set_frame(i);
        g.run_frame(&gpu).unwrap();
        i += 1;
    }
    g.finish(&gpu);
    g.drain_timings();
    let clocks = Clocks::start();
    let (mut t_sky, mut t_comp, mut t_busy) = (Vec::new(), Vec::new(), Vec::new());
    let mut collect = |g: &mut FrameGraph| {
        for t in g.drain_timings() {
            for (name, ms) in &t.passes {
                match *name {
                    SKY_PASS => t_sky.push(*ms),
                    COMPOSITE_PASS => t_comp.push(*ms),
                    "bench.busy" => t_busy.push(*ms),
                    _ => {}
                }
            }
        }
    };
    for i in 0..frames {
        set_frame(i);
        g.run_frame(&gpu).unwrap();
        collect(&mut g);
    }
    g.finish(&gpu);
    collect(&mut g);
    let clocks = clocks.stop();
    let errors = gpu.take_errors();
    let sum: Vec<f64> = t_sky.iter().zip(&t_comp).map(|(a, b)| a + b).collect();
    let out = serde_json::json!({
        "metric": "pass.atmosphere (sky + composite)", "size": [w, h], "sky_pixels": "100%",
        "adapter": gpu.adapter_info.name, "driver": gpu.adapter_info.driver_info,
        "frames": t_sky.len(),
        "sky_ms_p50": pct(&mut t_sky.clone(), 0.5), "sky_ms_p99": pct(&mut t_sky, 0.99),
        "composite_ms_p50": pct(&mut t_comp.clone(), 0.5), "composite_ms_p99": pct(&mut t_comp, 0.99),
        "sum_ms_p50": pct(&mut sum.clone(), 0.5), "sum_ms_p99": pct(&mut sum.clone(), 0.99),
        "busy_pass_ms_p50": pct(&mut t_busy, 0.5), "sky_view_steps": SKY_VIEW_STEPS,
        "clocks": clocks, "errors": errors,
    });
    println!("{out}");
}

// ---------------------------------------------------------------- CPU dome

/// CPU reference path (no GPU): CPU LUTs and the f64 ray march, 128 steps, with the
/// aerosol phase factored out (`parts`), so any phase function can be applied afterwards.
fn cpu_dome(dir: &Path) {
    use stw_atmosphere::model::sky_radiance_parts;
    std::fs::create_dir_all(dir).unwrap();
    let refm = load_json(&repo_root().join("bench/refs/public/atmosphere/sky_dome_slc.json"));
    let sun_rgb = f64s(&refm["meta"]["solar_toa_rgb_w_m2"]);
    let vza = f64s(&refm["meta"]["vza_deg"]);
    let raz = f64s(&refm["meta"]["raz_deg"]);
    let p = AtmosphereParams::natural_present_slc();
    let m = Model::new(&p);
    if stw_atmosphere::model::diag_dm("sun") > 0.0 {
        stw_atmosphere::model::DM_TRANS.with(|c| c.set(true));
    }
    let t = build_transmittance_lut(&p, 512, 128, 500);
    stw_atmosphere::model::DM_TRANS.with(|c| c.set(false));
    // Diagnostics (atmosphere-0009): STW_MS_W / STW_MS_H / STW_MS_DIRS / STW_MS_STEPS
    // override the multiple-scattering LUT size, directions per side and ray samples.
    let env = |k: &str, d: usize| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let mut ms = build_multiscatter_lut(&p, &t, env("STW_MS_W", 32), env("STW_MS_H", 32), env("STW_MS_DIRS", 8), env("STW_MS_STEPS", 20));
    // Diagnostic: STW_NO_MS=1 drops multiple scattering (single scattering and ground only).
    let no_ms = std::env::var("STW_NO_MS").is_ok_and(|v| v == "1");
    if no_ms {
        ms.data.iter_mut().for_each(|v| *v = [0.0; 4]);
    }
    let luts = Luts { transmittance: t, multiscatter: ms };
    let obs = [0.0, 0.0, m.bottom + 1.0];
    let mut out = serde_json::Map::new();
    for e in [-4.0f64, 2.0, 5.0, 15.0, 30.0, 60.0] {
        let er = e.to_radians();
        let sun = [er.cos(), 0.0, er.sin()];
        let (mut rgb, mut rest, mut mie) = (Vec::new(), Vec::new(), Vec::new());
        for &z in &vza {
            let (mut r0, mut r1, mut r2) = (Vec::new(), Vec::new(), Vec::new());
            for &a in &raz {
                let (zr, ar) = (z.to_radians(), a.to_radians());
                let v = [zr.sin() * ar.cos(), zr.sin() * ar.sin(), zr.cos()];
                let pt = sky_radiance_parts(&m, &luts, obs, v, sun, 128);
                let l = pt.radiance(m.mie_phase(v[0] * sun[0] + v[2] * sun[2]));
                r0.push([0, 1, 2].map(|c| l[c] * sun_rgb[c]));
                r1.push([0, 1, 2].map(|c| pt.rest[c] * sun_rgb[c]));
                r2.push([0, 1, 2].map(|c| pt.mie[c] * sun_rgb[c]));
            }
            rgb.push(r0);
            rest.push(r1);
            mie.push(r2);
        }
        // Direct beam towards the sun, for compare.py's ground irradiance.
        let t_lut = luts.sun_transmittance(&m, obs[2], sun[2]);
        let t_cpu = stw_atmosphere::transmittance(obs, sun, &p);
        out.insert(format!("{e}"), serde_json::json!({"rgb": rgb, "parts": {"rest": rest, "mie_without_phase": mie},
            "direct_transmittance_lut": t_lut, "direct_transmittance_cpu": t_cpu}));
    }
    std::fs::write(dir.join("engine_dome.json"), serde_json::json!({
        "path": "CPU: CPU LUTs (512x128 Simpson 500, MS 32x32) + f64 ray march 128 steps",
        "vza_deg": vza, "raz_deg": raz, "dome": out,
    }).to_string()).unwrap();
    println!("{}", serde_json::json!({"cpu_dome": dir.display().to_string()}));
}

// ---------------------------------------------------------------- spectral (CPU)

/// Phase table entries (1/sr) from P11 on a regular theta grid normalised to 2 over mu.
fn table_from(theta_deg: &[f64], p11: &[f64]) -> &'static MiePhaseTable {
    let values = std::array::from_fn(|i| {
        let th = 180.0 * (i as f64 / (MIE_PHASE_TABLE_SIZE - 1) as f64).powi(2);
        let k = theta_deg.partition_point(|&t| t <= th).clamp(1, theta_deg.len() - 1);
        let f = (th - theta_deg[k - 1]) / (theta_deg[k] - theta_deg[k - 1]);
        let lp = p11[k - 1].ln() * (1.0 - f) + p11[k].ln() * f;
        [(lp.exp() / (4.0 * std::f64::consts::PI)) as f32; 3]
    });
    Box::leak(Box::new(MiePhaseTable { source: "spectral experiment", values }))
}

/// Radiance per unit irradiance, [elevation][view zenith][relative azimuth].
type SkyGrid = Vec<Vec<Vec<[f64; 3]>>>;

fn sky_grid(p: &AtmosphereParams, elevs: &[f64], vza: &[f64], raz: &[f64]) -> SkyGrid {
    let m = Model::new(p);
    let t = build_transmittance_lut(p, 512, 128, 500);
    let ms = build_multiscatter_lut(p, &t, 32, 32, 8, 20);
    let luts = Luts { transmittance: t, multiscatter: ms };
    let obs = [0.0, 0.0, m.bottom + 1.0];
    elevs
        .iter()
        .map(|&e| {
            let er = e.to_radians();
            let sun = [er.cos(), 0.0, er.sin()];
            vza.iter()
                .map(|&z| {
                    raz.iter()
                        .map(|&a| {
                            let (zr, ar) = (z.to_radians(), a.to_radians());
                            sky_radiance(&m, &luts, obs, [zr.sin() * ar.cos(), zr.sin() * ar.sin(), zr.cos()], sun, 128)
                        })
                        .collect()
                })
                .collect()
        })
        .collect()
}

fn spectral(params: &Path, phase: &Path, out: &Path) {
    let d = load_json(params);
    let ph = load_json(phase);
    let wl = f64s(&d["wavelengths_nm"]);
    let refm = load_json(&repo_root().join("bench/refs/public/atmosphere/sky_dome_slc.json"));
    let vza = f64s(&refm["meta"]["vza_deg"]);
    let raz = f64s(&refm["meta"]["raz_deg"]);
    let elevs = [-4.0, 2.0, 5.0, 15.0, 30.0, 60.0];
    let theta = f64s(&ph["theta_deg"]);
    let col = |k: &str| f64s(&d[k]);
    let (ray, mext, msca, oz) = (
        col("rayleigh_scattering_sea_level_per_m"),
        col("mie_extinction_ground_per_m"),
        col("mie_scattering_ground_per_m"),
        col("ozone_absorption_peak_per_m"),
    );
    let base = AtmosphereParams::natural_present_slc();
    let chunks: Vec<Vec<usize>> = (0..wl.len()).step_by(3).map(|i| (0..3).map(|c| (i + c).min(wl.len() - 1)).collect()).collect();
    let results: Vec<(Vec<usize>, SkyGrid)> = chunks
        .par_iter()
        .map(|idx| {
            let pick = |v: &[f64]| [v[idx[0]] as f32, v[idx[1]] as f32, v[idx[2]] as f32];
            let tabs: Vec<&MiePhaseTable> =
                idx.iter().map(|&i| table_from(&theta, &f64s(&ph["p11_integral_mu_2"][format!("{}", wl[i])]))).collect();
            let values = std::array::from_fn(|k| [tabs[0].values[k][0], tabs[1].values[k][0], tabs[2].values[k][0]]);
            let table: &'static MiePhaseTable = Box::leak(Box::new(MiePhaseTable { source: "spectral experiment", values }));
            let p = AtmosphereParams {
                rayleigh_scattering: pick(&ray),
                rayleigh_scale_height_m: d["rayleigh_scale_height_m"].as_f64().unwrap() as f32,
                mie_scattering: pick(&msca),
                mie_extinction: pick(&mext),
                mie_scale_height_m: d["mie_scale_height_m"].as_f64().unwrap() as f32,
                ozone_absorption: pick(&oz),
                mie_phase_table: Some(table),
                ..base
            };
            (idx.clone(), sky_grid(&p, &elevs, &vza, &raz))
        })
        .collect();
    // [elev][vza][raz][wl]
    let mut spec = vec![vec![vec![vec![0.0; wl.len()]; raz.len()]; vza.len()]; elevs.len()];
    for (idx, g) in &results {
        for (e, ge) in g.iter().enumerate() {
            for (i, gi) in ge.iter().enumerate() {
                for (j, v) in gi.iter().enumerate() {
                    for c in 0..3 {
                        spec[e][i][j][idx[c]] = v[c];
                    }
                }
            }
        }
    }
    // The engine's 3 wavelengths through the same CPU LUTs, with the 630/550/445 tables
    // made the same way from the 0.5 deg phase file.
    let tabs: Vec<&MiePhaseTable> =
        ["630", "550", "445"].iter().map(|k| table_from(&theta, &f64s(&ph["p11_integral_mu_2"][*k]))).collect();
    let values = std::array::from_fn(|k| [tabs[0].values[k][0], tabs[1].values[k][0], tabs[2].values[k][0]]);
    let table: &'static MiePhaseTable = Box::leak(Box::new(MiePhaseTable { source: "rgb3", values }));
    let rgb3 = sky_grid(&AtmosphereParams { mie_phase_table: Some(table), ..base }, &elevs, &vza, &raz);
    std::fs::write(out, serde_json::json!({
        "wavelengths_nm": wl, "elevations_deg": elevs, "vza_deg": vza, "raz_deg": raz,
        "units": "radiance per unit TOA spectral irradiance (1/sr)",
        "spectral": spec, "rgb3_per_unit_irradiance": rgb3,
    }).to_string()).unwrap();
    println!("{}", serde_json::json!({"spectral": out.display().to_string(), "wavelengths": wl.len()}));
}

// ---------------------------------------------------------------- second order (CPU)

/// Diagnostic (atmosphere-0009): brute-force second-order scattering along a few view
/// rays of the dome, with the real phase functions at both scatterings, against
/// Hillaire's isotropic treatment (iso phase at both) and the mixed cases. Prints, per
/// view ray, the view-ray integrals of each second-order source and of the engine's
/// single and multiple scattering. `n_dirs` Fibonacci directions per point.
fn second_order(n_dirs: usize) {
    let p = AtmosphereParams::natural_present_slc();
    let m = Model::new(&p);
    let t = build_transmittance_lut(&p, 512, 128, 500);
    let ms = build_multiscatter_lut(&p, &t, 512, 128, 8, 20);
    let luts = Luts { transmittance: t, multiscatter: ms };
    let obs = [0.0, 0.0, m.bottom + 1.0];
    let golden = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    let dirs: Vec<[f64; 3]> = (0..n_dirs)
        .map(|i| {
            let z = 1.0 - 2.0 * (i as f64 + 0.5) / n_dirs as f64;
            let rr = (1.0 - z * z).max(0.0).sqrt();
            let ph = golden * i as f64;
            [rr * ph.cos(), rr * ph.sin(), z]
        })
        .collect();
    let d_omega = 4.0 * std::f64::consts::PI / n_dirs as f64;
    let iso = 1.0 / (4.0 * std::f64::consts::PI);
    // First-order radiance arriving at `x` from direction `w` (looking along w): sunlight
    // scattered once on the ray, real phase and isotropic phase, plus the sunlit ground.
    let l1 = |x: [f64; 3], w: [f64; 3], sun: [f64; 3]| -> ([f64; 3], [f64; 3]) {
        let r = dot(x, x).sqrt();
        let mu = dot(x, w) / r;
        let ground = m.distance_to_ground(r, mu);
        let t_max = ground.unwrap_or_else(|| m.distance_to_top(r, mu));
        let n = 24usize;
        let c = dot(w, sun);
        let (pr, pm) = (stw_atmosphere::model::rayleigh_phase(c), m.mie_phase(c));
        let (mut lt, mut li, mut thr) = ([0.0; 3], [0.0; 3], [1.0; 3]);
        let mut t_prev = 0.0;
        for s in 0..n {
            let t1 = t_max * ((s as f64 + 1.0) / n as f64).powi(2);
            let dt = t1 - t_prev;
            let tt = t_prev + 0.5 * dt;
            t_prev = t1;
            let q = [x[0] + w[0] * tt, x[1] + w[1] * tt, x[2] + w[2] * tt];
            let rq = dot(q, q).sqrt();
            let med = m.medium(rq - m.bottom);
            let ts = luts.sun_transmittance(&m, rq, dot(q, sun) / rq);
            for k in 0..3 {
                let st = (-med.extinction[k] * dt).exp();
                let wgt = thr[k] * (1.0 - st) / med.extinction[k].max(1e-12) * ts[k];
                lt[k] += wgt * (med.sca_ray[k] * pr + med.sca_mie[k] * pm[k]);
                li[k] += wgt * (med.sca_ray[k] + med.sca_mie[k]) * iso;
                thr[k] *= st;
            }
        }
        if let Some(dg) = ground {
            let q = [x[0] + w[0] * dg, x[1] + w[1] * dg, x[2] + w[2] * dg];
            let mu_sg = dot(q, sun) / dot(q, q).sqrt();
            let ts = luts.sun_transmittance(&m, m.bottom, mu_sg);
            for k in 0..3 {
                let g = thr[k] * ts[k] * mu_sg.max(0.0) * m.albedo[k] / std::f64::consts::PI;
                lt[k] += g;
                li[k] += g;
            }
        }
        (lt, li)
    };
    let luma = |v: [f64; 3]| 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
    for e in [-4.0f64, 2.0, 5.0, 30.0] {
        let er = e.to_radians();
        let sun = [er.cos(), 0.0, er.sin()];
        for (vz, az) in [(0.0, 0.0), (45.0, 0.0), (45.0, 180.0), (75.0, 0.0), (75.0, 90.0), (75.0, 180.0), (85.0, 0.0), (85.0, 90.0), (85.0, 180.0), (89.5, 90.0)] {
            let (zr, ar) = (f64::to_radians(vz), f64::to_radians(az));
            let v = [zr.sin() * ar.cos(), zr.sin() * ar.sin(), zr.cos()];
            let r0 = obs[2];
            let mu0 = v[2];
            let t_max = m.distance_to_ground(r0, mu0).unwrap_or_else(|| m.distance_to_top(r0, mu0));
            let n = 32usize;
            // Per view-ray sample: weight (transmittance * (1 - st) / ext), and sources.
            let samples: Vec<[f64; 18]> = (0..n)
                .into_par_iter()
                .map(|s| {
                    let f0 = s as f64 / n as f64;
                    let f1 = (s as f64 + 1.0) / n as f64;
                    let (ta, tb) = (t_max * f0 * f0, t_max * f1 * f1);
                    let tt = 0.5 * (ta + tb);
                    let x = [obs[0] + v[0] * tt, obs[1] + v[1] * tt, obs[2] + v[2] * tt];
                    let rx = dot(x, x).sqrt();
                    let med = m.medium(rx - m.bottom);
                    let (mut j_true, mut j_mixed, mut j_iso, mut c1) = ([0.0; 3], [0.0; 3], [0.0; 3], [[0.0; 3]; 3]);
                    let mut norm_m = [0.0; 3];
                    let mut norm_r = 0.0;
                    for w in &dirs {
                        let (lt, li) = l1(x, *w, sun);
                        let c = dot(*w, v);
                        let pr = stw_atmosphere::model::rayleigh_phase(c);
                        let pm = m.mie_phase(c);
                        norm_r += pr * d_omega;
                        for k in 0..3 {
                            norm_m[k] += pm[k] * d_omega;
                            j_true[k] += lt[k] * (med.sca_ray[k] * pr + med.sca_mie[k] * pm[k]) * d_omega;
                            j_mixed[k] += lt[k] * iso * d_omega;
                            j_iso[k] += li[k] * iso * d_omega;
                            for a in 0..3 {
                                c1[k][a] += 3.0 * iso * lt[k] * w[a] * d_omega;
                            }
                        }
                    }
                    let mut o = [0.0; 18];
                    for k in 0..3 {
                        let sca = med.sca_ray[k] + med.sca_mie[k];
                        o[k] = j_true[k] / 1.0; // un-normalised quadrature (norm reported)
                        o[3 + k] = j_mixed[k] * sca;
                        o[6 + k] = j_iso[k] * sca;
                        // Dipole model: sigma_s c0 + sigma_M g c1.v (g per channel from the table).
                        let g = [0.676, 0.685, 0.698][k];
                        o[9 + k] = j_mixed[k] * sca + med.sca_mie[k] * g * dot(c1[k], v);
                        let msl = luts.multiscatter(&m, rx, dot(x, sun) / rx);
                        o[12 + k] = msl[k] * sca;
                        o[15 + k] = norm_m[k];
                    }
                    let _ = norm_r;
                    o
                })
                .collect();
            // View-ray integration (same weights for all sources).
            let mut acc = [0.0f64; 15];
            let mut thr = [1.0; 3];
            for s in 0..n {
                let f0 = s as f64 / n as f64;
                let f1 = (s as f64 + 1.0) / n as f64;
                let (ta, tb) = (t_max * f0 * f0, t_max * f1 * f1);
                let dt = tb - ta;
                let tt = 0.5 * (ta + tb);
                let x = [obs[0] + v[0] * tt, obs[1] + v[1] * tt, obs[2] + v[2] * tt];
                let med = m.medium(dot(x, x).sqrt() - m.bottom);
                for k in 0..3 {
                    let st = (-med.extinction[k] * dt).exp();
                    let wgt = thr[k] * (1.0 - st) / med.extinction[k].max(1e-12);
                    for q in 0..5 {
                        acc[q * 3 + k] += wgt * samples[s][q * 3 + k];
                    }
                    thr[k] *= st;
                }
            }
            let ss = stw_atmosphere::model::sky_radiance(&m, &Luts { transmittance: luts.transmittance.clone(), multiscatter: Lut2zero() }, obs, v, sun, 128);
            let get = |q: usize| luma([acc[q * 3], acc[q * 3 + 1], acc[q * 3 + 2]]);
            let (j2t, j2m, j2i, j2d, msl) = (get(0), get(1), get(2), get(3), get(4));
            let norm = samples.iter().map(|o| o[16]).sum::<f64>() / n as f64;
            println!("{}", serde_json::json!({"sun": e, "vza": vz, "raz": az, "ss": luma(ss), "j2_true": j2t, "j2_mixed": j2m,
                "j2_iso": j2i, "j2_dipole": j2d, "ms_engine": msl, "true_over_iso": j2t / j2i, "mixed_over_iso": j2m / j2i,
                "dipole_over_iso": j2d / j2i, "ms_engine_over_j2iso": msl / j2i, "mie_phase_quadrature_norm_g": norm}));
        }
    }
}

#[allow(non_snake_case)]
fn Lut2zero() -> stw_atmosphere::model::Lut2 {
    stw_atmosphere::model::Lut2 { width: 1, height: 1, data: vec![[0.0; 4]] }
}
