//! Observer passes on a device. Correctness only, so they run on llvmpipe (CPU Vulkan):
//! no GPU lock needed and identical on every machine with Mesa.

use stw_camera_optics::exposure::{CameraSettings, LENS_Q, METER_K, ISO_SATURATION, hist_bin, metered_luminance};
use stw_camera_optics::eye::EyeState;
use stw_camera_optics::pass::{COLOR_DISPLAY, COLOR_HDR};
use stw_camera_optics::pass::agx_display;
use stw_camera_optics::{CameraObserver, CameraOptics, EyeObserver, Look, Observer, ViewParams, demo};
use stw_render_core::{ContextDesc, FrameGraph, GpuContext};

const W: u32 = 128;
const H: u32 = 72;

fn f16_bits(x: f32) -> u16 {
    // Round-to-nearest conversion for normal, positive values (enough for test scenes).
    let b = x.to_bits();
    let e = ((b >> 23) & 0xff) as i32 - 127 + 15;
    assert!((1..31).contains(&e), "value {x} outside f16 normal range");
    let m = (b >> 13) & 0x3ff;
    let round = (b >> 12) & 1;
    ((e as u32) << 10 | m) as u16 + round as u16
}

/// A frame graph whose `color.hdr` holds a uniform neutral radiance of luminance `l`.
fn uniform_scene(l: f64, pre: f64) -> (GpuContext, FrameGraph, CameraOptics) {
    let gpu = GpuContext::new(&ContextDesc::software()).expect("llvmpipe");
    let mut graph = FrameGraph::new(&gpu, 16);
    let tex = demo::create_color_hdr(&gpu, W, H);
    // Neutral (equal-energy RGB) radiance: luminance = 683 * value.
    let v = f16_bits((l / 683.0 * pre) as f32);
    let one = f16_bits(1.0);
    let texel = [v, v, v, one];
    let data: Vec<u16> = (0..W * H).flat_map(|_| texel).collect();
    gpu.queue.write_texture(
        tex.as_image_copy(),
        bytemuck::cast_slice(&data),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * 8), rows_per_image: Some(H) },
        tex.size(),
    );
    graph.import_texture(COLOR_HDR, tex);
    let optics = CameraOptics::new(&gpu, &mut graph, W, H);
    (gpu, graph, optics)
}

fn view() -> ViewParams {
    ViewParams { forward: [0.0, 1.0, 0.0], right: [1.0, 0.0, 0.0], up: [0.0, 0.0, 1.0], fov_y_deg: 45.0 }
}

fn render(gpu: &GpuContext, graph: &mut FrameGraph, optics: &mut CameraOptics, obs: &Observer, pre: f64, frame: u64) -> Vec<u8> {
    optics.set_frame(gpu, obs, &view(), pre, frame);
    graph.run_frame(gpu).unwrap();
    optics.after_frame();
    graph.finish(gpu);
    let errors = gpu.take_errors();
    assert!(errors.is_empty(), "{errors:?}");
    demo::read_display(gpu, graph.resources().texture(COLOR_DISPLAY))
}

fn srgb_decode(b: u8) -> f64 {
    let x = b as f64 / 255.0;
    if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
}

/// `STW_SKIP_GPU=1` keeps the tests off the GPU; with `STW_SOFTWARE=1` they run on llvmpipe all the same.
fn skip_gpu() -> bool {
    use std::io::Write;
    let on = |k| std::env::var(k).is_ok_and(|v| v == "1");
    let skip = on("STW_SKIP_GPU") && !on("STW_SOFTWARE");
    if skip {
        // Not eprintln: the test harness hides that when a test passes.
        let _ = writeln!(std::io::stderr(), "skipped, not tested: STW_SKIP_GPU=1 ({})", std::thread::current().name().unwrap_or("?"));
    }
    skip
}

/// Physics: the camera puts a metered neutral at q K / 78 = 10.4% of saturation, which
/// the standard response maps to 18% display. Metered luminance comes back from the GPU
/// histogram in absolute units. Metric `optics.exposure_err`.
#[test]
fn camera_exposure_is_absolute() {
    if skip_gpu() {
        return;
    }
    let l = 2000.0; // cd/m^2, a sunlit meadow
    let settings = CameraSettings { f_number: 8.0, shutter_s: 8.0 * 8.0 * METER_K / (l * 100.0), iso: 100.0 };
    let mut cam = CameraObserver::new(settings);
    cam.vignetting = false;
    let obs = Observer::Camera(cam);
    let pre = obs.pre_exposure();
    let (gpu, mut graph, mut optics) = uniform_scene(l, pre);
    let px = render(&gpu, &mut graph, &mut optics, &obs, pre, 0);

    let (_, hist) = optics.read_histogram_blocking(&gpu).expect("histogram");
    assert_eq!(hist[hist_bin(l)], W * H, "all pixels in the bin of {l} cd/m^2");
    let metered = metered_luminance(&hist, 0.05, 0.95).unwrap();
    assert!((metered.log2() - l.log2()).abs() < 0.25, "metered {metered}");

    // Mean of the green channel, linearised (noise averages out over 9,216 pixels).
    let g: f64 = px.chunks(4).map(|p| srgb_decode(p[1])).sum::<f64>() / (W * H) as f64;
    let frac = LENS_Q * METER_K / ISO_SATURATION;
    let expect = (1.0 - (-1.4 * frac).exp()) / (1.0 - (-1.4f64).exp());
    println!("display linear {g:.4}, expected {expect:.4} (sensor {frac:.4} of saturation)");
    assert!((g - expect).abs() / expect < 0.02, "display {g} vs {expect}");
}

/// Cinematic look (camera-optics-0014): the metered level is AgX's middle grey, so a
/// metered neutral lands on the CPU mirror's value (dither and noise average out); the
/// dithered bytes are still a pure function of (pixel, frame, seed).
#[test]
fn camera_look_matches_cpu_agx() {
    if skip_gpu() {
        return;
    }
    let l = 2000.0;
    let settings = CameraSettings { f_number: 8.0, shutter_s: 8.0 * 8.0 * METER_K / (l * 100.0), iso: 100.0 };
    for look in [Look::AGX, Look::CINEMATIC] {
        let mut cam = CameraObserver::new(settings);
        cam.vignetting = false;
        cam.look = Some(look);
        let obs = Observer::Camera(cam);
        let pre = obs.pre_exposure();
        let (gpu, mut graph, mut optics) = uniform_scene(l, pre);
        let a = render(&gpu, &mut graph, &mut optics, &obs, pre, 3);
        let b = render(&gpu, &mut graph, &mut optics, &obs, pre, 3);
        assert_eq!(a, b, "same frame index must give identical bytes");
        let g: f64 = a.chunks(4).map(|p| srgb_decode(p[1])).sum::<f64>() / (W * H) as f64;
        let frac = (LENS_Q * METER_K / ISO_SATURATION) as f32;
        let expect = agx_display([frac * 0.18 / 0.104; 3], &look)[1] as f64;
        println!("look {look:?}: display linear {g:.4}, CPU AgX {expect:.4}");
        assert!((g - expect).abs() / expect < 0.02, "display {g} vs {expect}");
    }
}

/// Determinism: noise is a pure function of (pixel, frame index, seed).
#[test]
fn camera_noise_is_deterministic() {
    if skip_gpu() {
        return;
    }
    let l = 0.5; // dim: ISO 12,800 noise is visible
    let settings = CameraSettings { f_number: 4.0, shutter_s: 1.0 / 30.0, iso: 12_800.0 };
    let obs = Observer::Camera(CameraObserver::new(settings));
    let pre = obs.pre_exposure();
    let (gpu, mut graph, mut optics) = uniform_scene(l, pre);
    let a = render(&gpu, &mut graph, &mut optics, &obs, pre, 7);
    let b = render(&gpu, &mut graph, &mut optics, &obs, pre, 7);
    let c = render(&gpu, &mut graph, &mut optics, &obs, pre, 8);
    assert_eq!(a, b, "same frame index must give identical bytes");
    assert_ne!(a, c, "noise must change between frames");
}

/// The eye at night: rods take over. A neutral scene at moonlit level shows in the
/// scotopic (bluish) tint and stays visible on the display.
#[test]
fn eye_loses_colour_at_night() {
    if skip_gpu() {
        return;
    }
    let l = 2e-3;
    let obs = Observer::Eye(EyeObserver::new(EyeState::steady(l)));
    let pre = obs.pre_exposure();
    let (gpu, mut graph, mut optics) = uniform_scene(l, pre);
    let px = render(&gpu, &mut graph, &mut optics, &obs, pre, 0);
    let p = &px[((H / 2 * W + W / 2) * 4) as usize..][..3];
    let (r, g, b) = (srgb_decode(p[0]), srgb_decode(p[1]), srgb_decode(p[2]));
    println!("neutral scene at {l} cd/m^2 shows as linear ({r:.4}, {g:.4}, {b:.4})");
    assert!(b > r, "scotopic tint is bluish");
    assert!(g > 0.001, "moonlit scene must stay visible, got {g}");
}

/// Disc flux lives only on the GPU. A blocked source cannot contribute
/// glare, and the extra counters must never leak into the histogram.
#[test]
fn lunar_veil_tracks_visible_flux() {
    if skip_gpu() {
        return;
    }
    let pre = 64.0;
    // One frame index throughout: the display dither is then the same in every render.
    let (gpu, mut graph, mut optics) = uniform_scene(0.02, pre);
    let obs = Observer::Eye(EyeObserver::new(EyeState::steady(0.02)));
    let base = render(&gpu, &mut graph, &mut optics, &obs, pre, 0);
    let moon = Some((view().forward, 0.27_f64.to_radians()));
    optics.moon = moon;
    let blocked = render(&gpu, &mut graph, &mut optics, &obs, pre, 0);
    assert_eq!(base, blocked);

    // Two by two central pixels, ~0.14 lx in total at 45 degrees vertical FOV.
    let v = f16_bits(265.0 * pre as f32 / 683.0);
    let mut target = graph.resources().texture(COLOR_HDR).as_image_copy();
    target.origin = wgpu::Origin3d { x: W / 2 - 1, y: H / 2 - 1, z: 0 };
    gpu.queue.write_texture(
        target,
        bytemuck::cast_slice(&[[v, v, v, f16_bits(1.0)]; 4]),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(16), rows_per_image: Some(2) },
        wgpu::Extent3d { width: 2, height: 2, depth_or_array_layers: 1 },
    );
    let visible = render(&gpu, &mut graph, &mut optics, &obs, pre, 0);
    let (_, hist) = optics.read_histogram_blocking(&gpu).expect("histogram");
    assert_eq!(hist.iter().sum::<u32>(), W * H);
    optics.moon = None;
    let direct = render(&gpu, &mut graph, &mut optics, &obs, pre, 0);
    let uplift = |dx: u32| {
        let i = (((H / 2) * W + W / 2 + dx) * 4 + 1) as usize;
        i32::from(visible[i]) - i32::from(direct[i])
    };
    assert!(uplift(3) > uplift(8) && uplift(8) > 0);
}

/// The eye adds no noise, so 8-bit rounding would band a smooth night sky: levels closer than one
/// code must still give different means.
#[test]
fn eye_display_is_dithered() {
    if skip_gpu() {
        return;
    }
    let obs = Observer::Eye(EyeObserver::new(EyeState::steady(0.01)));
    let pre = obs.pre_exposure();
    let means: Vec<f64> = (0..5)
        .map(|i| {
            let (gpu, mut graph, mut optics) = uniform_scene(0.003 * (1.0 + 0.004 * i as f64), pre);
            let px = render(&gpu, &mut graph, &mut optics, &obs, pre, 0);
            px.chunks(4).map(|p| p[1] as f64).sum::<f64>() / (W * H) as f64
        })
        .collect();
    println!("mean green byte: {means:.3?}");
    assert!(means[4] - means[0] < 1.0, "the ramp spans less than one code: {means:?}");
    assert!(means.windows(2).all(|w| w[1] > w[0] + 0.02), "{means:?}");
}
