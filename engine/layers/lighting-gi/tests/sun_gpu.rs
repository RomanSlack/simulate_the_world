//! GPU tests for `lighting.sun` (lighting-gi-0004). Run under `tools/gpu-lock --shared`.

use glam::DVec3;
use stw_lighting_gi::LightingMode;
use stw_lighting_gi::sun::{CloudMapping, HorizonPageDesc, SunDebugTerm, SunDesc};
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

#[test]
fn history_free_sun_hash_is_identical_across_runs() {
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

/// Three horizon pages lie over each other: the finest and the coarsest leave the sun free, the
/// one between puts the ground in shadow. However they come and go, the ground's sun visibility
/// moves by at most one fade step per frame for each of the two pages that fade.
#[test]
fn nested_pages_that_fade_together_do_not_pop() {
    const FADE: i32 = 30;
    let (w, h) = (96, 64);
    let gpu = GpuContext::headless().expect("reference device");
    let scene = sc::gnomon();
    let cand: Vec<u32> = (0..scene.set.headers.len() as u32).collect();
    let mut rig = Rig::new(&gpu, &scene, w, h, LightingMode::HistoryFree { spp: 64 }, SunDesc::default(), true, 3);
    // Sun at 30 degrees; horizons at 0, 60 and 0 degrees all around.
    for (slot, deg) in [0.0f64, 60.0, 0.0].into_iter().enumerate() {
        let q = ((deg / 180.0 + 0.5) * 65535.0).round() as u32;
        rig.write_horizon_page(&gpu, slot as u32, &vec![q | q << 16; 64 * 64 * 8]);
    }
    let centre = DVec3::new(300.0, 0.0, 300.0);
    let eye = centre + DVec3::new(0.0, 60.0, 40.0);
    let page = |slot: u32, fade: f32| {
        let texel_m = 8.0 * f64::from(1 << slot);
        HorizonPageDesc {
            origin: centre - DVec3::new(32.0, 0.0, 32.0) * texel_m,
            axis_u: DVec3::X,
            axis_v: DVec3::Z,
            up: DVec3::Y,
            north: DVec3::NEG_Z,
            texel_m,
            side: 64,
            slot,
            curvature: 0.0,
            page: None,
            fade,
            near_from_coarser: false,
        }
    };
    let up = |f: i32, born: i32| (f >= born).then(|| ((f - born) as f32 / FADE as f32).min(1.0));
    let down = |f: i32, last: i32| (f - last <= FADE).then(|| (1.0 - (f - last) as f32 / FADE as f32).min(1.0));
    // (name, weight of the finest page, weight of the page between); None: not in the list.
    type Weight<'a> = &'a dyn Fn(i32) -> Option<f32>;
    let paths: [(&str, Weight, Weight); 3] = [
        ("look back: both return", &|f| up(f, 5), &|f| up(f, 5)),
        ("look away: both leave", &|f| down(f, 5), &|f| down(f, 5)),
        ("fly closer: the finer page replaces the other", &|f| up(f, 17), &|f| down(f, 5)),
    ];
    for (name, fine, between) in paths {
        let mut before: Option<Vec<f32>> = None;
        for f in 0..50 {
            let (a, b) = (fine(f), between(f));
            let pages: Vec<HorizonPageDesc> = [a.map(|w| page(0, w)), b.map(|w| page(1, w)), Some(page(2, 1.0))].into_iter().flatten().collect();
            rig.frame(&gpu, &RigFrame {
                camera: eye,
                view: sc::look_at(eye, centre),
                sun: sc::sun_from_minus_z(30.0),
                angular_radius: SUN_R,
                agl: eye.y,
                candidates: &cand,
                horizon: &pages,
                cloud: None,
                debug: SunDebugTerm::Horizon,
                frame: 0,
            });
            let (vis, scale) = rig.read(&gpu);
            assert!(scale.iter().all(|s| *s > 0.0), "the view is all ground");
            let (a, b) = (a.unwrap_or(0.0), b.unwrap_or(0.0));
            let want = a + (1.0 - a) * (1.0 - b);
            let off = vis.iter().map(|v| (v - want).abs()).fold(0.0, f32::max);
            let step = before.iter().flat_map(|p| p.iter().zip(&vis)).map(|(p, v)| (p - v).abs()).fold(0.0, f32::max);
            assert!(step <= 2.0 / FADE as f32 + 2e-3, "{name}, frame {f}: visibility moved by {step} in one frame");
            assert!(off < 5e-3, "{name}, frame {f}: {off} from {want}");
            before = Some(vis);
        }
    }
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
}
