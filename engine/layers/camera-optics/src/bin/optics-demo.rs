//! camera-optics demo and bench.
//!
//! ```text
//! optics-demo pairs --out DIR    camera vs eye at 8 moments, 1920x1080 PPMs + pairs.jsonl
//! optics-demo adapt --out DIR    dark-adaptation curves (CPU) as CSV
//! optics-demo bench [--frames N] [--ballast ITER]   GPU ms per pass (run under tools/gpu-lock)
//! ```

use std::io::Write;
use std::path::PathBuf;

use stw_camera_optics::demo::{self, DemoSkyPass, Moment};
use stw_camera_optics::exposure::{ExposureProgram, metered_luminance};
use stw_camera_optics::eye::{EyeState, acuity_cpd, ferwerda_scales, rod_share};
use stw_camera_optics::pass::COLOR_DISPLAY;
use stw_camera_optics::{CameraObserver, CameraOptics, EyeObserver, Observer};
use stw_render_core::testing::BusyPass;
use stw_render_core::{FrameGraph, GpuContext, ResourceId};

const W: u32 = 1920;
const H: u32 = 1080;

struct Rig {
    gpu: GpuContext,
    graph: FrameGraph,
    optics: CameraOptics,
    demo_params: std::sync::Arc<wgpu::Buffer>,
    frame: u64,
}

impl Rig {
    fn new(ballast: Option<u32>) -> Self {
        // STW_SOFTWARE=1: llvmpipe (correctness only, no GPU lock needed, never for timings).
        let gpu = if std::env::var_os("STW_SOFTWARE").is_some() {
            GpuContext::new(&stw_render_core::ContextDesc::software()).expect("llvmpipe")
        } else {
            GpuContext::headless().expect("GPU")
        };
        let mut graph = FrameGraph::new(&gpu, 16);
        graph.import_texture(stw_camera_optics::pass::COLOR_HDR, demo::create_color_hdr(&gpu, W, H));
        if let Some(iter) = ballast {
            // Keeps the GPU at full clock between light frames (S8's heater, render-core's ballast).
            const B: ResourceId = ResourceId::Shared("bench.ballast");
            BusyPass::import_buffer(&mut graph, &gpu, B, 1 << 20);
            graph.add_pass(Box::new(BusyPass::new(&gpu, "bench.ballast", B, &[], &[B], 1 << 20, iter)));
        }
        let (sky, demo_params) = DemoSkyPass::new(&gpu, W, H);
        graph.add_pass(Box::new(sky));
        let optics = CameraOptics::new(&gpu, &mut graph, W, H);
        Self { gpu, graph, optics, demo_params, frame: 0 }
    }

    fn run(&mut self, m: &Moment, obs: &Observer) {
        let view = demo::demo_view(m);
        let pre = obs.pre_exposure();
        DemoSkyPass::write(&self.gpu, &self.demo_params, m, &view, pre, W, H);
        self.optics.set_frame(&self.gpu, obs, &view, pre, self.frame);
        self.graph.run_frame(&self.gpu).expect("frame");
        self.optics.after_frame();
        self.frame += 1;
    }
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1).cloned())
}

fn write_ppm(path: &PathBuf, rgba: &[u8]) {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    write!(f, "P6\n{W} {H}\n255\n").unwrap();
    for px in rgba.chunks(4) {
        f.write_all(&px[..3]).unwrap();
    }
}

fn pairs(out: PathBuf) {
    std::fs::create_dir_all(&out).unwrap();
    let mut rig = Rig::new(None);
    let mut log = std::fs::File::create(out.join("pairs.jsonl")).unwrap();
    for (i, m) in demo::moments().iter().enumerate() {
        // Meter the scene once (the histogram is in absolute units, any exposure works).
        let guess = Observer::Eye(EyeObserver::new(EyeState::steady(m.ground_lux * 0.05)));
        rig.run(m, &guess);
        let (_, hist) = rig.optics.read_histogram_blocking(&rig.gpu).expect("histogram");
        let errors = rig.gpu.take_errors();
        assert!(errors.is_empty(), "wgpu errors: {errors:?}");
        let metered = metered_luminance(&hist, 0.05, 0.95).unwrap();

        let settings = ExposureProgram::handheld().settings_for(metered);
        let cam = Observer::Camera(CameraObserver::new(settings));
        let mut eye = EyeObserver::new(EyeState::steady(metered));
        eye.glare = demo::glare_sources(m);
        let la = eye.state.adapt_luminance();
        let (m_scale, m_rod) = ferwerda_scales(eye.display.adapt_luminance(), la);
        let eye = Observer::Eye(eye);

        for (name, obs) in [("camera", &cam), ("eye", &eye)] {
            rig.run(m, obs);
            rig.graph.finish(&rig.gpu);
            let _ = rig.optics.poll_histogram(&rig.gpu);
            let px = demo::read_display(&rig.gpu, rig.graph.resources().texture(COLOR_DISPLAY));
            write_ppm(&out.join(format!("{i}-{name}.ppm")), &px);
        }
        let line = format!(
            "{{\"i\":{i},\"label\":\"{}\",\"metered_cd_m2\":{metered:.4e},\"f_number\":{},\"shutter_s\":{:.6},\"iso\":{:.0},\"ev100\":{:.2},\"eye_adapt_cd_m2\":{la:.4e},\"m_cone\":{m_scale:.4e},\"m_rod\":{m_rod:.4e},\"rod_share_at_adapt\":{:.3},\"acuity_cpd\":{:.2}}}\n",
            m.label,
            settings.f_number,
            settings.shutter_s,
            settings.iso,
            settings.ev100(),
            rod_share(la),
            acuity_cpd(la)
        );
        print!("{line}");
        log.write_all(line.as_bytes()).unwrap();
    }
}

fn adapt(out: PathBuf) {
    std::fs::create_dir_all(&out).unwrap();
    let mut f = std::fs::File::create(out.join("dark_adaptation.csv")).unwrap();
    writeln!(f, "pre_cd_m2,t_min,adapt_log,cone_limit_log,rod_limit_log").unwrap();
    for pre in [5000.0, 300.0, 30.0] {
        let mut e = EyeState::steady(pre);
        for s in 0..=2400 {
            if s % 10 == 0 {
                writeln!(f, "{pre},{:.3},{:.4},{:.4},{:.4}", s as f64 / 60.0, e.adapt_log, e.cone_limit_log, e.rod_limit_log).unwrap();
            }
            e.step(1.7e-4, 1.0);
        }
    }
}

fn bench(frames: usize, ballast: u32) {
    let mut rig = Rig::new(Some(ballast));
    let moments = demo::moments();
    let sun = &moments[0];
    let night = &moments[6];
    let mut eye_day = EyeObserver::new(EyeState::steady(5000.0));
    eye_day.glare = demo::glare_sources(sun);
    let mut eye_night = EyeObserver::new(EyeState::steady(4e-3));
    eye_night.glare = demo::glare_sources(night);
    let program = ExposureProgram::handheld();
    let cases: Vec<(&str, &Moment, Observer)> = vec![
        ("camera_day", sun, Observer::Camera(CameraObserver::new(program.settings_for(5000.0)))),
        ("eye_day_glare", sun, Observer::Eye(eye_day)),
        ("eye_night_acuity_blur", night, Observer::Eye(eye_night)),
    ];
    for (name, m, obs) in &cases {
        for _ in 0..60 {
            rig.run(m, obs); // warm-up
        }
        rig.graph.finish(&rig.gpu);
        let _ = rig.graph.drain_timings();
        for _ in 0..frames {
            rig.run(m, obs);
            let _ = rig.optics.poll_histogram(&rig.gpu);
        }
        rig.graph.finish(&rig.gpu);
        let t = rig.graph.drain_timings();
        let mut per: std::collections::BTreeMap<&str, Vec<f64>> = Default::default();
        for ft in &t {
            let mut optics_sum = 0.0;
            for (p, ms) in &ft.passes {
                per.entry(p).or_default().push(*ms);
                if p.starts_with("camera_optics.") {
                    optics_sum += ms;
                }
            }
            per.entry("camera_optics (sum)").or_default().push(optics_sum);
            per.entry("frame total").or_default().push(ft.gpu_ms_total);
        }
        println!("{name}: {} frames", t.len());
        for (p, mut v) in per {
            v.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let q = |f: f64| v[((v.len() - 1) as f64 * f).round() as usize];
            println!("  {p:<32} p50 {:.4} ms  p99 {:.4} ms  max {:.4} ms", q(0.5), q(0.99), q(1.0));
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = PathBuf::from(arg(&args, "--out").unwrap_or_else(|| "out/camera-optics".into()));
    match args.get(1).map(|s| s.as_str()) {
        Some("pairs") => pairs(out),
        Some("adapt") => adapt(out),
        Some("bench") => bench(
            arg(&args, "--frames").and_then(|s| s.parse().ok()).unwrap_or(600),
            arg(&args, "--ballast").and_then(|s| s.parse().ok()).unwrap_or(3000),
        ),
        _ => eprintln!("usage: optics-demo pairs|adapt|bench [--out DIR] [--frames N] [--ballast ITER]"),
    }
}
