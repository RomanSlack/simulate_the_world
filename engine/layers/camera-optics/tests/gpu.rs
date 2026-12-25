//! Observer passes on a device. Correctness only, so they run on llvmpipe (CPU Vulkan):
//! no GPU lock needed and identical on every machine with Mesa.

use stw_camera_optics::exposure::{CameraSettings, LENS_Q, METER_K, ISO_SATURATION, hist_bin, metered_luminance};
use stw_camera_optics::eye::EyeState;
use stw_camera_optics::pass::{COLOR_DISPLAY, COLOR_HDR};
use stw_camera_optics::pass::agx_display;
use stw_camera_optics::{CameraObserver, CameraOptics, CameraResponse, EyeObserver, Look, Observer, ViewParams, demo};
use stw_render_core::taau::{MOTION, Taau, TaauParams, import_motion};
use stw_render_core::vis::VIS_DEPTH;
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

/// Speckled gradient over ten stops with a few glints: every bin, curve knot and channel moves.
fn write_scene(gpu: &GpuContext, tex: &wgpu::Texture, scale: f64, frame: u32) {
    let data: Vec<u16> = (0..W * H)
        .flat_map(|i| {
            let (x, y) = (i % W, i / W);
            let h = (x.wrapping_mul(0x9e37_79b1) ^ y.wrapping_mul(0x85eb_ca77) ^ frame.wrapping_mul(0xc2b2_ae3d)).wrapping_mul(0x2c1b_3c6d);
            let stops = f64::from(x) / f64::from(W) * 10.0 - 6.0 + f64::from(h >> 24) / 256.0 + if h & 0x3ff == 0 { 6.0 } else { 0.0 };
            let l = scale * stops.exp2();
            [l * 1.2, l, l * f64::from(y + 20) / f64::from(H), 1.0].map(|v| f16_bits(v as f32))
        })
        .collect();
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * 8), rows_per_image: Some(H) };
    gpu.queue.write_texture(tex.as_image_copy(), bytemuck::cast_slice(&data), layout, tex.size());
}

/// `direct` (one pass) against meter, observe, blur_h and finish: the same histogram, and the same
/// bytes up to the rounding of the two half-float copies it leaves out.
#[test]
fn direct_pass_equals_the_separate_passes() {
    if skip_gpu() {
        return;
    }
    let l = 2000.0;
    let settings = CameraSettings { f_number: 8.0, shutter_s: 8.0 * 8.0 * METER_K / (l * 100.0), iso: 100.0 };
    let cam = CameraObserver::new(settings);
    let moon = Some((view().forward, 0.27_f64.to_radians()));
    let mut cases = vec![("camera with the moon", Observer::Camera(cam), moon), ("eye by day", Observer::Eye(EyeObserver::new(EyeState::steady(l))), None)];
    for response in [CameraResponse::StandIn, CameraResponse::DorfDigitalMedian, CameraResponse::PhoneHdrPlus, CameraResponse::CameraMedian] {
        cases.push(("camera", Observer::Camera(CameraObserver { response, ..cam }), None));
    }
    cases.push(("cinematic", Observer::Camera(CameraObserver { look: Some(Look::CINEMATIC), lens_vignetting: Some([-0.25, 0.0, 0.0]), ..cam }), None));
    for (name, obs, moon) in cases {
        let pre = obs.pre_exposure();
        let (gpu, mut graph, mut optics) = uniform_scene(l, pre);
        write_scene(&gpu, graph.resources().texture(COLOR_HDR), l / 683.0 * pre, 0);
        optics.moon = moon;
        let mut shot = |direct| {
            optics.direct = direct;
            let px = render(&gpu, &mut graph, &mut optics, &obs, pre, 5);
            (px, optics.read_histogram_blocking(&gpu).expect("histogram").1)
        };
        let ((a, ha), (b, hb)) = (shot(false), shot(true));
        assert_eq!(ha, hb, "{name}: histogram");
        assert_eq!(ha.iter().sum::<u32>(), W * H);
        let worst = a.iter().zip(&b).map(|(x, y)| x.abs_diff(*y)).max().unwrap();
        let share = a.iter().zip(&b).filter(|(x, y)| x != y).count() as f64 / a.len() as f64;
        println!("{name}: largest difference {worst}, {:.2}% of bytes differ", share * 100.0);
        assert!(worst <= 1 && share < 0.05, "{name}: {worst} levels, {share} of bytes");
    }
}

/// Reading the TAA's own result gives the bytes of the copy back into `color.hdr`, frame by frame
/// in motion, also when the copy comes and goes (snowfall starts and ends).
#[test]
fn resolved_frame_equals_the_copy_back() {
    if skip_gpu() {
        return;
    }
    let cam = CameraObserver::new(CameraSettings { f_number: 8.0, shutter_s: 0.004, iso: 100.0 });
    let run = |copy: fn(u32) -> bool| -> Vec<Vec<u8>> {
        let (gpu, mut graph, mut optics) = uniform_scene(2000.0, 1e-3);
        graph.import_texture(
            VIS_DEPTH,
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("test.depth"),
                size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }),
        );
        import_motion(&mut graph, &gpu, W, H);
        let taau = Taau::new(&gpu, COLOR_HDR, W, H);
        let (params, output) = (taau.params.clone(), taau.output.clone());
        graph.add_pass(Box::new(taau));
        optics.read_resolved(output.clone());
        (0..10u32)
            .map(|f| {
                write_scene(&gpu, graph.resources().texture(COLOR_HDR), 0.06, f / 3);
                let mut enc = gpu.device.create_command_encoder(&Default::default());
                enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: graph.resources().view(MOTION),
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: graph.resources().view(VIS_DEPTH),
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.02), store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                gpu.queue.submit([enc.finish()]);
                // identity view, infinite reversed depth with near 0.1: a wall 5 m away that slides 1.7 px a frame
                let vp = [[1.0f32, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 0.0, -1.0], [0.0, 0.0, 0.1, 0.0]];
                let inv = [[1.0f32, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 0.0, 10.0], [0.0, 0.0, -1.0, 0.0]];
                let p = TaauParams {
                    inv_vp: inv,
                    vp,
                    vp_jit: vp,
                    inv_vp_jit: inv,
                    vp_prev: vp,
                    delta: [1.7 * 2.0 * 5.0 / W as f32, 0.0, 0.0, 0.4],
                    params: [0.1, if f == 0 { 1.0 } else { 0.0 }, W as f32, H as f32],
                    tune: [1.0, 24.0, 1.0, 1.0],
                    rest: [0.0, 1.0, 0.0, 0.0],
                };
                gpu.queue.write_buffer(&params, 0, bytemuck::bytes_of(&p));
                output.set_copy_back(copy(f));
                render(&gpu, &mut graph, &mut optics, &Observer::Camera(cam), 1e-3, u64::from(f))
            })
            .collect()
    };
    let copied = run(|_| true);
    assert_ne!(copied[1], copied[4], "the wall moves");
    assert!(copied == run(|_| false), "never copied");
    assert!(copied == run(|f| f % 4 > 1), "copied on some frames");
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
