//! GPU tests for `lighting.sun` (lighting-gi-0004). Run under `tools/gpu-lock --shared`.

use glam::DVec3;
use stw_lighting_gi::LightingMode;
use stw_lighting_gi::sun::{CloudMapping, SunDebugTerm, SunDesc};
use stw_lighting_gi::sun_scenes::{self as sc, Rig, RigFrame};
use stw_render_core::GpuContext;

const W: u32 = 640;
const H: u32 = 360;
const SUN_R: f64 = 0.004_625;

fn gnomon_frame<'a>(cand: &'a [u32], cloud: Option<CloudMapping>, frame: u32) -> RigFrame<'a> {
    let el = 30f64.to_radians();
    let z_tip = 0.5 + 10.0 / el.tan();
    let eye = DVec3::new(5.0, 10.0, z_tip + 15.0);
    RigFrame {
        camera: eye,
        view: sc::look_at(eye, DVec3::new(0.0, 0.0, z_tip - 3.0)),
        sun: sc::sun_from_minus_z(30.0),
        angular_radius: SUN_R,
        agl: eye.y,
        candidates: cand,
        horizon: &[],
        cloud,
        debug: SunDebugTerm::Combined,
        frame,
    }
}

fn hash(v: &[f32]) -> u64 {
    v.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, x| (h ^ x.to_bits() as u64).wrapping_mul(0x100_0000_01b3))
}

fn run_once(gpu: &GpuContext, scene: &sc::Scene, frame: u32) -> (Vec<f32>, Vec<f32>) {
    let cand: Vec<u32> = (0..scene.set.headers.len() as u32).collect();
    let mut rig = Rig::new(gpu, scene, W, H, LightingMode::HistoryFree { spp: 64 }, SunDesc::default(), true, 1);
    rig.frame(gpu, &gnomon_frame(&cand, None, frame));
    rig.read(gpu)
}

/// `STW_SKIP_GPU=1` keeps the tests off the GPU.
fn skip_gpu() -> bool {
    use std::io::Write;
    let skip = std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1");
    if skip {
        // Not eprintln: the test harness hides that when a test passes.
        let _ = writeln!(std::io::stderr(), "skipped, not tested: STW_SKIP_GPU=1 ({})", std::thread::current().name().unwrap_or("?"));
    }
    skip
}

#[test]
fn history_free_sun_hash_is_identical_across_runs() {
    if skip_gpu() {
        return;
    }
    let gpu = GpuContext::headless().expect("reference device");
    let scene = sc::gnomon();
    let (a, sa) = run_once(&gpu, &scene, 7);
    let (b, sb) = run_once(&gpu, &scene, 7);
    // HistoryFree ignores the frame index: a different frame gives the same image.
    let (c, _) = run_once(&gpu, &scene, 1234);
    assert_eq!(hash(&a), hash(&b));
    assert_eq!(hash(&sa), hash(&sb));
    assert_eq!(hash(&a), hash(&c));
    // The pole casts a shadow: some pixels are dark, most ground is lit.
    let dark = a.iter().filter(|v| **v < 0.1).count();
    let lit = a.iter().filter(|v| **v > 0.9).count();
    assert!(dark > 200 && lit > a.len() / 2, "dark {dark} lit {lit}");
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
}

#[test]
fn cloud_term_multiplies() {
    if skip_gpu() {
        return;
    }
    let gpu = GpuContext::headless().expect("reference device");
    let scene = sc::gnomon();
    let cand: Vec<u32> = (0..scene.set.headers.len() as u32).collect();
    let mut rig = Rig::new(&gpu, &scene, W, H, LightingMode::HistoryFree { spp: 64 }, SunDesc::default(), true, 1);
    rig.frame(&gpu, &gnomon_frame(&cand, None, 0));
    let (clear, scale) = rig.read(&gpu);
    // A uniform cloud transmittance of 0.5 over the whole view.
    let tex = stw_lighting_gi::sun::cloud_map(&gpu, 4, &[0.5; 16]);
    rig.lighting.set_cloud_map(&mut rig.graph, tex);
    let cloud = CloudMapping { centre: DVec3::ZERO, axis_u: DVec3::X, axis_v: DVec3::Z, half_m: 1.0e5 };
    rig.frame(&gpu, &gnomon_frame(&cand, Some(cloud), 0));
    let (cloudy, _) = rig.read(&gpu);
    let mut checked = 0;
    for ((a, b), s) in clear.iter().zip(&cloudy).zip(&scale) {
        // Sky pixels (resolved scale 0) keep V = 1.
        if *a > 0.5 && *s > 0.0 {
            assert!((b - 0.5 * a).abs() < 2e-3, "clear {a} cloudy {b}");
            checked += 1;
        }
    }
    assert!(checked > 1000);
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
}
