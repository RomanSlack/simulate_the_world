//! GPU tests for `lighting.sun` (lighting-gi-0004). Run under `tools/gpu-lock --shared`.

use glam::DVec3;
use stw_lighting_gi::LightingMode;
use stw_lighting_gi::horizon::encode_angle;
use stw_lighting_gi::resources::LIGHT_SKY_VIS;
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

/// Channel `c` of `light.sky_vis` of the last frame, as bytes.
fn read_sky_vis(gpu: &GpuContext, rig: &Rig, c: u32) -> Vec<u8> {
    let row = (W * 4).next_multiple_of(256);
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("sky_vis readback"),
        size: u64::from(row * H),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        rig.graph.resources().texture(LIGHT_SKY_VIS).as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buf,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(H) },
        },
        wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
    );
    gpu.queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let bytes = buf.slice(..).get_mapped_range().expect("mapped").to_vec();
    (0..H).flat_map(|y| (0..W).map(move |x| (y * row + x * 4 + c) as usize)).map(|i| bytes[i]).collect()
}

/// x of `light.sky_vis` is the cosine-weighted sky a level receiver sees over the terrain: cos^2 of
/// a horizon at one elevation all round, on every pixel whichever way its surface faces.
#[test]
fn level_sky_follows_the_horizon_and_not_the_pixels_normal() {
    let gpu = GpuContext::headless().expect("reference device");
    let scene = sc::gnomon();
    let cand: Vec<u32> = (0..scene.set.headers.len() as u32).collect();
    let mut rig = Rig::new(&gpu, &scene, W, H, LightingMode::HistoryFree { spp: 64 }, SunDesc::default(), true, 1);
    let page = [flat_page()];
    for horizon_deg in [0.0f64, 30.0, 60.0] {
        let e = u32::from(encode_angle(horizon_deg.to_radians()));
        rig.write_horizon_page(&gpu, 0, &vec![e | e << 16; 64 * 64 * 8]);
        rig.frame(&gpu, &RigFrame { horizon: &page, ..gnomon_frame(&cand, None, 0) });
        let (_, scale) = rig.read(&gpu);
        let want = (255.0 * horizon_deg.to_radians().cos().powi(2)).round() as u8;
        let hit: Vec<u8> = read_sky_vis(&gpu, &rig, 0).iter().zip(&scale).filter(|(_, s)| **s > 0.0).map(|(x, _)| *x).collect();
        assert!(hit.len() > 1000);
        let off = hit.iter().filter(|x| x.abs_diff(want) > 2).count();
        assert_eq!(off, 0, "horizon {horizon_deg}: want {want}, {off} of {} differ, first {}", hit.len(), hit[0]);
    }
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
}

fn flat_page() -> HorizonPageDesc {
    HorizonPageDesc {
        origin: DVec3::new(-3200.0, 0.0, -3200.0),
        axis_u: DVec3::X,
        axis_v: DVec3::Z,
        up: DVec3::Y,
        north: DVec3::NEG_Z,
        texel_m: 100.0,
        side: 64,
        slot: 0,
        curvature: 0.0,
        page: None,
        fade: 1.0,
        near_from_coarser: false,
    }
}

/// Trees take the light bounced off the ground around them times `light.sky_vis` y: none of it
/// is there in a mountain's shadow, and a cloud's shadow scales it.
#[test]
fn no_bounce_from_ground_in_terrain_shadow() {
    let gpu = GpuContext::headless().expect("reference device");
    let scene = sc::gnomon();
    let cand: Vec<u32> = (0..scene.set.headers.len() as u32).collect();
    let mut rig = Rig::new(&gpu, &scene, W, H, LightingMode::HistoryFree { spp: 64 }, SunDesc::default(), true, 1);
    let page = [flat_page()];
    let tex = stw_lighting_gi::sun::cloud_map(&gpu, 4, &[0.5; 16]);
    rig.lighting.set_cloud_map(&mut rig.graph, tex);
    let cloud = CloudMapping { centre: DVec3::ZERO, axis_u: DVec3::X, axis_v: DVec3::Z, half_m: 1.0e5 };
    // Horizon elevation all round, against a sun at 30 degrees under a half transparent cloud.
    for (horizon_deg, want) in [(0.0f64, 128u8), (60.0, 0)] {
        let e = u32::from(encode_angle(horizon_deg.to_radians()));
        rig.write_horizon_page(&gpu, 0, &vec![e | e << 16; 64 * 64 * 8]);
        rig.frame(&gpu, &RigFrame { horizon: &page, ..gnomon_frame(&cand, Some(cloud), 0) });
        let (_, scale) = rig.read(&gpu);
        let y = read_sky_vis(&gpu, &rig, 1);
        let ground: Vec<u8> = y.iter().zip(&scale).filter(|(_, s)| **s > 0.0).map(|(y, _)| *y).collect();
        assert!(ground.len() > 1000);
        let off = ground.iter().filter(|y| y.abs_diff(want) > 1).count();
        assert_eq!(off, 0, "horizon {horizon_deg}: want {want}, {off} of {} differ, first {}", ground.len(), ground[0]);
    }
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
}
