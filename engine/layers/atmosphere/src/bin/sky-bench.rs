//! Sky bench (atmosphere-0004, -0005, -0007): the sky-view LUT, SH9, aerial-perspective
//! and composite passes.
//!
//! sky-bench dome <dir> [--quick]     Scene `sky-dome-slc` through the shipping GPU path:
//!                                    atmosphere.lut + atmosphere.sky, then the shader
//!                                    function sky_radiance(dir) at the reference view grid
//!                                    and on fisheye images. Writes engine_dome.json in the
//!                                    format of tools/reference/compare.py.
//!                                    `tools/gpu-lock --shared`.
//! sky-bench render <dir> [--quick]   Frames from atmosphere.composite (color.hdr read back)
//!                                    for the gallery. `tools/gpu-lock --shared`.
//! sky-bench timing [frames]          GPU ms of atmosphere.sky (with and without the SH9
//!                                    sums, alternating blocks of 100 frames: the SH9 cost)
//!                                    and atmosphere.composite at 1920 x 1080, every pixel
//!                                    sky. A busy pass keeps the GPU at full clock;
//!                                    nvidia-smi is sampled. `tools/gpu-lock` (exclusive).
//! sky-bench dive <path.toml> [--quick] [--render <dir>]
//!                                    pass.atmosphere (atmosphere.sky + atmosphere.composite)
//!                                    over camera poses of a bench path at 1920 x 1080,
//!                                    with a stand-in ground (the atmosphere's sphere, lit by
//!                                    sun_radiance and sky_irradiance) in vis.depth and
//!                                    color.hdr, so aerial perspective runs on every ground
//!                                    pixel. Busy pass, nvidia-smi sampled; `tools/gpu-lock`
//!                                    (exclusive). --render: frames for the gallery instead
//!                                    (`--shared`).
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
use stw_atmosphere::lut_pass::{MULTISCATTER_SIZE, read_lut};
use stw_atmosphere::model::{Luts, Model, build_multiscatter_lut, build_transmittance_lut, sky_radiance};
use stw_atmosphere::params::{MIE_PHASE_TABLE_SIZE, MiePhaseTable};
use stw_atmosphere::sky_pass::{
    COLOR_HDR, COMPOSITE_PASS, CONSUMER_READS, SKY_PASS, SKY_VIEW_STEPS, SharedSkyState, VIS_DEPTH, consumer_bind_group, consumer_layout, probe_sky, spirv,
    standalone_graph,
};
use stw_atmosphere::AtmosphereParams;
use stw_render_core::testing::BusyPass;
use stw_render_core::{
    ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, TimingMode, register_pass,
};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let quick = args.iter().any(|a| a == "--quick");
    match args.get(1).map(String::as_str) {
        Some("dome") => dome(Path::new(args.get(2).expect("dome <dir>")), quick),
        Some("render") => render(Path::new(args.get(2).expect("render <dir>")), quick),
        Some("timing") => timing(args.get(2).and_then(|s| s.parse().ok()).unwrap_or(400)),
        Some("dive") => dive(
            Path::new(args.get(2).expect("dive <path.toml>")),
            quick,
            args.iter().position(|a| a == "--render").map(|i| PathBuf::from(&args[i + 1])),
        ),
        Some("spectral") => spectral(Path::new(&args[2]), Path::new(&args[3]), Path::new(&args[4])),
        Some("cpu-dome") => cpu_dome(Path::new(args.get(2).expect("cpu-dome <dir> [--band]"))),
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
    // STW_SKY_STEPS: samples per sky-view ray (experiments; default SKY_VIEW_STEPS).
    let steps = std::env::var("STW_SKY_STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(SKY_VIEW_STEPS);
    sky.lock().unwrap().steps = steps;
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
        "steps": steps, "vza_deg": vza, "raz_deg": raz, "dome": out, "fisheye_size": n,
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
    // (name, sun elevation, sun azimuth, view azimuth, view pitch, vertical fov, camera height m)
    let shots = [
        ("noon-south", 60.0, 180.0, 180.0, 20.0, 60.0, 1.7),
        ("afternoon-towards-sun", 15.0, 240.0, 240.0, 8.0, 60.0, 1.7),
        ("afternoon-away", 15.0, 240.0, 60.0, 8.0, 60.0, 1.7),
        ("sunset-towards-sun", 2.0, 240.0, 240.0, 8.0, 60.0, 1.7),
        ("sunset-earth-shadow", 2.0, 240.0, 60.0, 8.0, 60.0, 1.7),
        ("civil-twilight-west", -4.0, 240.0, 240.0, 10.0, 60.0, 1.7),
        ("zenith-up", 30.0, 180.0, 180.0, 89.0, 90.0, 1.7),
        // Orbit (atmosphere-0006): the limb from 400 km (horizon 19.8 deg below level), the
        // sun 20 deg up at the nadir, towards and across the sun, and at the terminator.
        ("orbit-400km-limb-sunward", 20.0, 240.0, 240.0, -15.0, 40.0, 400e3),
        ("orbit-400km-limb-across", 20.0, 240.0, 330.0, -15.0, 40.0, 400e3),
        ("orbit-400km-terminator", -8.0, 240.0, 240.0, -15.0, 40.0, 400e3),
        ("orbit-100km-limb-sunward", 20.0, 240.0, 240.0, -6.0, 40.0, 100e3),
    ];
    for (name, el, az, vaz, pitch, fov, height) in shots {
        {
            let mut st = sky.lock().unwrap();
            st.frame.up = site.up;
            st.frame.height_m = height;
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
            "view_azimuth_deg": vaz, "view_pitch_deg": pitch, "fov_y_deg": fov, "height_m": height}));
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
    sky.lock().unwrap().hold = false;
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
    // atmosphere.sky with and without the SH9 sums, in alternating blocks of 100 frames
    // (cancels clock drift): their difference is the SH9 cost (atmosphere-0007).
    let mut sh_on = std::collections::HashMap::new();
    let (mut t_sky, mut t_sky_nosh, mut t_comp, mut t_busy) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut collect = |g: &mut FrameGraph, sh_on: &std::collections::HashMap<u64, bool>| {
        for t in g.drain_timings() {
            let on = sh_on.get(&t.frame_index).copied().unwrap_or(true);
            for (name, ms) in &t.passes {
                match *name {
                    SKY_PASS if on => t_sky.push(*ms),
                    SKY_PASS => t_sky_nosh.push(*ms),
                    COMPOSITE_PASS => t_comp.push(*ms),
                    "bench.busy" => t_busy.push(*ms),
                    _ => {}
                }
            }
        }
    };
    for i in 0..2 * frames {
        let on = (i / 100) % 2 == 0;
        sky.lock().unwrap().sh9 = on;
        set_frame(i);
        let rep = g.run_frame(&gpu).unwrap();
        sh_on.insert(rep.frame_index, on);
        collect(&mut g, &sh_on);
    }
    g.finish(&gpu);
    collect(&mut g, &sh_on);
    let clocks = clocks.stop();
    let errors = gpu.take_errors();
    let sum: Vec<f64> = t_sky.iter().zip(&t_comp).map(|(a, b)| a + b).collect();
    let out = serde_json::json!({
        "metric": "pass.atmosphere (sky + composite)", "size": [w, h], "sky_pixels": "100%",
        "adapter": gpu.adapter_info.name, "driver": gpu.adapter_info.driver_info,
        "frames": t_sky.len(), "frames_without_sh9": t_sky_nosh.len(),
        "sky_ms_p50": pct(&mut t_sky.clone(), 0.5), "sky_ms_p99": pct(&mut t_sky.clone(), 0.99),
        "sky_without_sh9_ms_p50": pct(&mut t_sky_nosh.clone(), 0.5), "sky_without_sh9_ms_p99": pct(&mut t_sky_nosh.clone(), 0.99),
        "sh9_ms_p50": pct(&mut t_sky.clone(), 0.5) - pct(&mut t_sky_nosh.clone(), 0.5),
        "sh9_ms_p99": pct(&mut t_sky, 0.99) - pct(&mut t_sky_nosh, 0.99),
        "composite_ms_p50": pct(&mut t_comp.clone(), 0.5), "composite_ms_p99": pct(&mut t_comp, 0.99),
        "sum_ms_p50": pct(&mut sum.clone(), 0.5), "sum_ms_p99": pct(&mut sum.clone(), 0.99),
        "busy_pass_ms_p50": pct(&mut t_busy, 0.5), "sky_view_steps": SKY_VIEW_STEPS,
        "clocks": clocks, "errors": errors,
    });
    println!("{out}");
}

// ---------------------------------------------------------------- dive

/// Stand-in scene for `dive`: the atmosphere's ground sphere as one full-screen pass
/// (shaders/bench_ground.slang) writing vis.depth and color.hdr.
struct BenchGround {
    pipeline: wgpu::RenderPipeline,
    own_layout: wgpu::BindGroupLayout,
    atmo_layout: wgpu::BindGroupLayout,
    ubo: wgpu::Buffer,
    sky: SharedSkyState,
    bind: Option<(u64, wgpu::BindGroup, wgpu::BindGroup)>,
}

const GROUND_COLOR: &[ColorTarget] = &[ColorTarget { id: COLOR_HDR, clear: Some(wgpu::Color::BLACK) }];

impl BenchGround {
    fn new(gpu: &GpuContext, sky: SharedSkyState) -> Self {
        let dev = &gpu.device;
        let module = gpu.shader_module("bench.ground", spirv::BENCH_GROUND);
        let own_layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bench.ground"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let atmo_layout = consumer_layout(dev);
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bench.ground"),
            bind_group_layouts: &[Some(&own_layout), Some(&atmo_layout)],
            ..Default::default()
        });
        let pipeline = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bench.ground"),
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("ground_vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Always),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("ground_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let ubo = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("bench.ground"),
            size: 80,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self { pipeline, own_layout, atmo_layout, ubo, sky, bind: None }
    }
}

impl Pass for BenchGround {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "bench.ground",
            kind: PassKind::Raster(RasterTargets { color: GROUND_COLOR, depth: Some(DepthTarget { id: VIS_DEPTH, clear: Some(0.0) }) }),
            reads: CONSUMER_READS,
            writes: &[],
            max_dispatches: 1,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let vp = self.sky.lock().unwrap().frame.view_proj.as_mat4().to_cols_array();
        // Grass and soil, about 0.12 (Rec.709 linear).
        let mut u = [0f32; 20];
        u[..16].copy_from_slice(&vp);
        u[16..19].copy_from_slice(&[0.09, 0.12, 0.06]);
        ctx.gpu.queue.write_buffer(&self.ubo, 0, bytemuck::cast_slice(&u));
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let own = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bench.ground"),
                layout: &self.own_layout,
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: self.ubo.as_entire_binding() }],
            });
            let atmo = consumer_bind_group(ctx.gpu, ctx.resources, &self.atmo_layout);
            self.bind = Some((ctx.generation, own, atmo));
        }
        let (_, own, atmo) = self.bind.as_ref().unwrap();
        let mut r = ctx.raster();
        r.set_pipeline(&self.pipeline);
        r.set_bind_group(0, own, &[]);
        r.set_bind_group(1, atmo, &[]);
        r.draw(0..3, 0..1);
    }
}

/// Camera of a path pose, in the atmosphere's frame: height above its ground (the path's
/// sphere less `ground_altitude_m`), up, camera-relative view-projection.
struct DivePose {
    t_s: f64,
    height_m: f64,
    up: DVec3,
    view_proj: DMat4,
}

fn dive_poses(path: &Path, n: usize, ground_alt_m: f64, aspect: f64) -> (String, Vec<DivePose>) {
    let file = stw_flight_camera::PathFile::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let frames = file.frame_count();
    let poses = (0..n)
        .map(|i| {
            // Evenly in time, last frame included.
            let f = ((i as f64 + 0.5) / n as f64 * (frames - 1) as f64).round() as u64;
            let c = stw_flight_camera::evaluate_path(&file, f);
            let view = DMat4::from_quat(c.orientation.inverse());
            let proj = DMat4::perspective_infinite_reverse_rh(c.fov_y_rad as f64, aspect, c.near_m);
            DivePose {
                t_s: f as f64 / 100.0,
                height_m: (c.position.length() - 6_371_000.0 - ground_alt_m).max(1.7),
                up: c.position.normalize(),
                view_proj: proj * view,
            }
        })
        .collect();
    (file.name.clone(), poses)
}

fn dive(path: &Path, quick: bool, render_dir: Option<PathBuf>) {
    let gpu = context();
    let rendering = render_dir.is_some();
    let (w, h) = if rendering { (960, 540) } else { (1920, 1080) };
    let p = AtmosphereParams::natural_present_slc();
    let (mut g, sky) = standalone_graph(&gpu, p, w, h);
    sky.lock().unwrap().hold = false; // the cost of a build, not of a kept table
    register_pass(&mut g, Box::new(BenchGround::new(&gpu, sky.clone())));
    let n_poses = if quick || rendering { 8 } else { 24 };
    let (name, poses) = dive_poses(path, n_poses, p.ground_altitude_m as f64, w as f64 / h as f64);
    // Sun 30 deg above the horizon of the path's last pose (the valley), azimuth 135 deg
    // from the local north-ish axis: lit slopes, some forward scattering.
    let end_up = poses.last().unwrap().up;
    let east = DVec3::Z.cross(end_up).normalize();
    let north = end_up.cross(east);
    let (el, az) = (30f64.to_radians(), 135f64.to_radians());
    let sun_dir = (east * az.sin() + north * az.cos()) * el.cos() + end_up * el.sin();
    let sun = stw_celestial::solar::sun_disc().irradiance_1au;
    let set = |pose: &DivePose, pre: f64| {
        let mut st = sky.lock().unwrap();
        st.frame.up = pose.up;
        st.frame.height_m = pose.height_m;
        st.frame.sun_dir = sun_dir;
        st.frame.solar_irradiance = sun;
        st.frame.pre_exposure = pre;
        st.frame.view_proj = pose.view_proj;
        st.frame.width = w;
        st.frame.height = h;
    };
    if let Some(dir) = render_dir {
        std::fs::create_dir_all(&dir).unwrap();
        let mut frames = Vec::new();
        for (i, pose) in poses.iter().enumerate() {
            set(pose, 1.0);
            g.run_frame(&gpu).unwrap();
            g.finish(&gpu);
            let img = read_lut(&gpu, g.resources().texture(COLOR_HDR));
            let data: Vec<f32> = img.data.iter().flat_map(|v| [v[0], v[1], v[2]]).collect();
            write_f32(&dir.join(format!("{name}-{i:02}.f32")), &data);
            frames.push(serde_json::json!({"file": format!("{name}-{i:02}.f32"), "t_s": pose.t_s, "height_m": pose.height_m}));
        }
        let errors = gpu.take_errors();
        assert!(errors.is_empty(), "{errors:?}");
        std::fs::write(dir.join(format!("{name}.json")), serde_json::json!({"size": [w, h], "frames": frames}).to_string()).unwrap();
        println!("{}", serde_json::json!({"render": dir.display().to_string(), "frames": poses.len()}));
        return;
    }
    const BUSY: ResourceId = ResourceId::Shared("bench.busy");
    BusyPass::import_buffer(&mut g, &gpu, BUSY, 1 << 20);
    register_pass(&mut g, Box::new(BusyPass::new(&gpu, "bench.busy", BUSY, &[], &[BUSY], 1 << 20, 2048)));
    g.timing = TimingMode::PerPass;
    let per_pose = if quick { 30 } else { 60 };
    let warm = std::time::Instant::now();
    let mut i = 0;
    while i < 300 || warm.elapsed().as_secs_f64() < if quick { 3.0 } else { 8.0 } {
        set(&poses[i % poses.len()], 0.05);
        g.run_frame(&gpu).unwrap();
        i += 1;
    }
    g.finish(&gpu);
    g.drain_timings();
    let clocks = Clocks::start();
    let mut pose_of = std::collections::HashMap::new();
    // Per pose: atmosphere.* summed per frame, and the parts.
    let mut sums: Vec<Vec<f64>> = vec![Vec::new(); poses.len()];
    let (mut t_sky, mut t_comp, mut t_ground) = (vec![Vec::new(); poses.len()], vec![Vec::new(); poses.len()], Vec::new());
    let mut collect = |g: &mut FrameGraph, pose_of: &std::collections::HashMap<u64, usize>| {
        for t in g.drain_timings() {
            let Some(&k) = pose_of.get(&t.frame_index) else { continue };
            let mut s = 0.0;
            for (name, ms) in &t.passes {
                if name.starts_with("atmosphere.") {
                    s += ms;
                }
                match *name {
                    SKY_PASS => t_sky[k].push(*ms),
                    COMPOSITE_PASS => t_comp[k].push(*ms),
                    "bench.ground" => t_ground.push(*ms),
                    _ => {}
                }
            }
            sums[k].push(s);
        }
    };
    for (k, pose) in poses.iter().enumerate() {
        for _ in 0..per_pose {
            set(pose, 0.05);
            let rep = g.run_frame(&gpu).unwrap();
            pose_of.insert(rep.frame_index, k);
            collect(&mut g, &pose_of);
        }
    }
    g.finish(&gpu);
    collect(&mut g, &pose_of);
    let clocks = clocks.stop();
    let errors = gpu.take_errors();
    let per: Vec<serde_json::Value> = poses
        .iter()
        .enumerate()
        .map(|(k, pose)| {
            serde_json::json!({
                "t_s": pose.t_s, "height_m": pose.height_m.round(),
                "sky_ms_p50": pct(&mut t_sky[k].clone(), 0.5), "composite_ms_p50": pct(&mut t_comp[k].clone(), 0.5),
                "composite_ms_p99": pct(&mut t_comp[k].clone(), 0.99),
                "atmosphere_ms_p50": pct(&mut sums[k].clone(), 0.5), "atmosphere_ms_p99": pct(&mut sums[k].clone(), 0.99),
            })
        })
        .collect();
    let mut all: Vec<f64> = sums.iter().flatten().copied().collect();
    let worst = (0..poses.len()).max_by(|&a, &b| pct(&mut sums[a].clone(), 0.99).total_cmp(&pct(&mut sums[b].clone(), 0.99))).unwrap();
    let out = serde_json::json!({
        "metric": "pass.atmosphere", "path": name, "size": [w, h], "poses": poses.len(), "frames_per_pose": per_pose,
        "adapter": gpu.adapter_info.name, "driver": gpu.adapter_info.driver_info,
        "ap_pixel_steps": sky.lock().unwrap().ap_pixel_steps,
        "atmosphere_ms_p50": pct(&mut all.clone(), 0.5), "atmosphere_ms_p99": pct(&mut all, 0.99),
        "worst_pose": {"t_s": poses[worst].t_s, "height_m": poses[worst].height_m.round(), "atmosphere_ms_p99": pct(&mut sums[worst].clone(), 0.99)},
        "bench_ground_ms_p50": pct(&mut t_ground, 0.5), "per_pose": per, "clocks": clocks, "errors": errors,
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
    // `--band`: band-averaged scattering (atmosphere-0014) on the same atmosphere.
    let band = std::env::args().any(|a| a == "--band");
    let p = AtmosphereParams {
        scattering_band: if band { stw_atmosphere::params::SCATTERING_BAND_KURUCZ_REC709 } else { stw_atmosphere::params::SCATTERING_BAND_NONE },
        ..AtmosphereParams::natural_present_slc()
    };
    let m = Model::new(&p);
    let t = build_transmittance_lut(&p, 512, 128, 500);
    let [mw, mh] = MULTISCATTER_SIZE;
    let (mut ms, mut ms_a) = build_multiscatter_lut(&p, &t, mw as usize, mh as usize, stw_atmosphere::lut_pass::MULTISCATTER_DIRS as usize, stw_atmosphere::lut_pass::MULTISCATTER_STEPS as usize);
    // Diagnostic: STW_NO_MS=1 drops multiple scattering (single scattering and ground only).
    let no_ms = std::env::var("STW_NO_MS").is_ok_and(|v| v == "1");
    if no_ms {
        ms.data.iter_mut().chain(ms_a.data.iter_mut()).for_each(|v| *v = [0.0; 4]);
    }
    let luts = Luts { transmittance: t, multiscatter: ms, multiscatter_albedo: ms_a };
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
        "path": "CPU: CPU LUTs (512x128 Simpson 500, MS 64x32x2) + f64 ray march 128 steps",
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
    let [mw, mh] = MULTISCATTER_SIZE;
    let (ms, ms_a) = build_multiscatter_lut(p, &t, mw as usize, mh as usize, stw_atmosphere::lut_pass::MULTISCATTER_DIRS as usize, stw_atmosphere::lut_pass::MULTISCATTER_STEPS as usize);
    let luts = Luts { transmittance: t, multiscatter: ms, multiscatter_albedo: ms_a };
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
    // The analytic model (single exponentials, ozone tent): the experiment fits those per
    // wavelength (derive_params.py), not the layered profile.
    let base = AtmosphereParams::natural_present_slc_exponential();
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
