//! GPU tests: device creation, timer, frame graph, visibility buffer.
//! They need a Vulkan device (the reference GPU; llvmpipe for the software test).

use stw_render_core::testing::BusyPass;
use stw_render_core::{
    ContextDesc, FrameGraph, GpuContext, GuardMode, REQUIRED_FEATURES, ResourceId, register_pass, scene, vis,
};

const A: ResourceId = ResourceId::Shared("test.a");
const B: ResourceId = ResourceId::Shared("test.b");
const C: ResourceId = ResourceId::Shared("test.c");

#[test]
fn headless_reference_device_has_required_features() {
    let gpu = GpuContext::headless().expect("reference device");
    assert!(gpu.features.contains(REQUIRED_FEATURES));
    assert!(gpu.has_timestamps());
    eprintln!("adapter: {} ({:?}) driver {}", gpu.adapter_info.name, gpu.adapter_info.device_type, gpu.adapter_info.driver_info);
}

#[test]
fn headless_software_device() {
    let gpu = GpuContext::new(&ContextDesc::software()).expect("software adapter (llvmpipe)");
    assert_eq!(gpu.adapter_info.device_type, wgpu::DeviceType::Cpu, "{:?}", gpu.adapter_info);
    eprintln!("software adapter: {}; reference features missing: {:?}", gpu.adapter_info.name, REQUIRED_FEATURES - gpu.features);
    // A frame runs and delivers timings (GPU fields NaN if the adapter has no timestamps).
    let mut g = FrameGraph::new(&gpu, 8);
    BusyPass::import_buffer(&mut g, &gpu, A, 1024);
    register_pass(&mut g, Box::new(BusyPass::new(&gpu, "test.sw", A, &[], &[A], 1024, 16)));
    g.run_frame(&gpu).unwrap();
    g.finish(&gpu);
    assert_eq!(g.drain_timings().len(), 1);
    assert!(gpu.take_errors().is_empty());
}

fn three_pass_graph(gpu: &GpuContext, iterations: u32) -> FrameGraph {
    let mut g = FrameGraph::new(gpu, 8);
    for id in [A, B, C] {
        BusyPass::import_buffer(&mut g, gpu, id, 1 << 20);
    }
    register_pass(&mut g, Box::new(BusyPass::new(gpu, "test.p1", A, &[], &[A], 1 << 20, iterations)));
    register_pass(&mut g, Box::new(BusyPass::new(gpu, "test.p2", B, &[A], &[B], 1 << 20, iterations)));
    register_pass(&mut g, Box::new(BusyPass::new(gpu, "test.p3", C, &[B], &[C], 1 << 20, iterations)));
    g
}

/// An idle pass is left out of the frame, unless it clears a target.
#[test]
fn idle_passes_are_left_out() {
    use stw_render_core::{DepthTarget, Pass, PassContext, PassDesc, PassKind, RasterTargets};
    use std::{cell::Cell, rc::Rc};
    struct Idle(&'static str, Option<f32>, Rc<Cell<u32>>);
    impl Pass for Idle {
        fn desc(&self) -> PassDesc {
            let depth = Some(DepthTarget { id: vis::VIS_DEPTH, clear: self.1 });
            PassDesc { name: self.0, kind: PassKind::Raster(RasterTargets { color: &[], depth }), reads: &[], writes: &[], max_dispatches: 0 }
        }
        fn record(&mut self, _: &mut PassContext) {
            self.2.set(self.2.get() + 1);
        }
        fn idle(&self) -> bool {
            true
        }
    }
    let gpu = GpuContext::headless().unwrap();
    let mut g = FrameGraph::new(&gpu, 8);
    vis::create_resources(&mut g, &gpu, 64, 64);
    let (clears, loads) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
    g.add_pass(Box::new(Idle("test.clears", Some(0.0), clears.clone())));
    g.add_pass(Box::new(Idle("test.loads", None, loads.clone())));
    g.run_frame(&gpu).unwrap();
    assert_eq!((clears.get(), loads.get()), (1, 0));
    g.skip_idle = false;
    g.run_frame(&gpu).unwrap();
    assert_eq!((clears.get(), loads.get()), (2, 1));
    assert_eq!(gpu.take_errors(), Vec::<String>::new());
}

/// A pass that looks up a resource it does not declare is reported: the graph cannot order it.
#[test]
fn undeclared_resources_are_reported() {
    use stw_render_core::{Pass, PassContext, PassDesc, PassKind};
    struct Peek;
    impl Pass for Peek {
        fn desc(&self) -> PassDesc {
            PassDesc { name: "test.peek", kind: PassKind::Copy, reads: &[A], writes: &[], max_dispatches: 0 }
        }
        fn record(&mut self, ctx: &mut PassContext) {
            let _ = (ctx.resources.buffer(A), ctx.resources.buffer(B), ctx.resources.buffer(B));
        }
    }
    let gpu = GpuContext::headless().unwrap();
    let mut g = FrameGraph::new(&gpu, 8);
    BusyPass::import_buffer(&mut g, &gpu, A, 64);
    BusyPass::import_buffer(&mut g, &gpu, B, 64);
    let _ = g.resources().buffer(B); // outside a pass: no business of the graph's
    g.add_pass(Box::new(Peek));
    assert_eq!(g.run_frame(&gpu).unwrap().undeclared, [("test.peek", B)]);
}

#[test]
fn timings_arrive_late_and_cover_the_frame() {
    let gpu = GpuContext::headless().unwrap();
    let mut g = three_pass_graph(&gpu, 256);
    let mut got = Vec::new();
    for _ in 0..20 {
        g.run_frame(&gpu).unwrap();
        got.extend(g.drain_timings());
    }
    g.finish(&gpu);
    got.extend(g.drain_timings());
    assert_eq!(got.len() as u64 + g.dropped_timings(), 20);
    assert!(got.windows(2).all(|w| w[0].frame_index < w[1].frame_index), "timings must arrive in frame order");
    for (k, t) in got.iter().enumerate() {
        assert_eq!(t.passes.iter().map(|p| p.0).collect::<Vec<_>>(), ["test.p1", "test.p2", "test.p3"]);
        assert!(t.gpu_ms_total > 0.0);
        let cov = t.timer_coverage();
        // Sanity only; the 95-100% acceptance number is measured by the bench under gpu-lock.
        assert!(cov > 0.5 && cov <= 1.0 + 1e-9, "frame {k}: coverage {cov}");
        assert_eq!(t.dispatches, 3);
    }
    assert!(gpu.take_errors().is_empty());
}

#[test]
fn timing_groups_share_one_span_and_per_pass_mode_times_everything() {
    use stw_render_core::TimingMode;
    let gpu = GpuContext::headless().unwrap();
    let mut g = three_pass_graph(&gpu, 256);
    g.set_timing_group("test.p1", "test.group");
    g.set_timing_group("test.p2", "test.group");
    let run = |g: &mut FrameGraph| {
        for _ in 0..4 {
            g.run_frame(&gpu).unwrap();
        }
        g.finish(&gpu);
        g.drain_timings()
    };
    let grouped = run(&mut g);
    assert_eq!(g.timing, TimingMode::Groups, "groups are the default");
    for t in &grouped {
        assert_eq!(t.passes.iter().map(|p| p.0).collect::<Vec<_>>(), ["test.group", "test.p3"]);
        let cov = t.timer_coverage();
        assert!(cov > 0.5 && cov <= 1.0 + 1e-9, "coverage {cov}");
    }
    g.timing = TimingMode::PerPass;
    for t in run(&mut g) {
        assert_eq!(t.passes.iter().map(|p| p.0).collect::<Vec<_>>(), ["test.p1", "test.p2", "test.p3"]);
    }
    assert_eq!(gpu.take_errors(), Vec::<String>::new());
}

#[test]
fn dispatch_guard_reports_in_report_mode() {
    let gpu = GpuContext::headless().unwrap();
    let mut g = FrameGraph::new(&gpu, 8);
    g.guard = GuardMode::Report;
    BusyPass::import_buffer(&mut g, &gpu, A, 256);
    let mut p = BusyPass::new(&gpu, "test.greedy", A, &[], &[A], 256, 1);
    p.dispatches = 9;
    register_pass(&mut g, Box::new(p));
    let r = g.run_frame(&gpu).unwrap();
    assert_eq!(r.guard_violations, vec![("test.greedy", 9)]);
    assert_eq!(r.dispatches, 9);
}

#[test]
#[should_panic(expected = "over its max_dispatches")]
fn dispatch_guard_panics_in_panic_mode() {
    let gpu = GpuContext::headless().unwrap();
    let mut g = FrameGraph::new(&gpu, 8);
    g.guard = GuardMode::Panic; // the debug default
    BusyPass::import_buffer(&mut g, &gpu, A, 256);
    let mut p = BusyPass::new(&gpu, "test.greedy", A, &[], &[A], 256, 1);
    p.dispatches = 9;
    register_pass(&mut g, Box::new(p));
    let _ = g.run_frame(&gpu);
}

#[test]
fn guard_default_depends_on_build() {
    let gpu = GpuContext::headless().unwrap();
    let g = FrameGraph::new(&gpu, 8);
    let expected = if cfg!(debug_assertions) { GuardMode::Panic } else { GuardMode::Report };
    assert_eq!(g.guard, expected);
}

#[test]
fn transients_with_disjoint_lifetimes_alias() {
    const T1: ResourceId = ResourceId::Transient("test.t1");
    const T2: ResourceId = ResourceId::Transient("test.t2");
    const T3: ResourceId = ResourceId::Transient("test.t3");
    let gpu = GpuContext::headless().unwrap();
    let mut g = FrameGraph::new(&gpu, 8);
    BusyPass::import_buffer(&mut g, &gpu, A, 4096);
    g.declare_transient(T1, BusyPass::buffer_desc(1024));
    g.declare_transient(T2, BusyPass::buffer_desc(4096));
    g.declare_transient(T3, BusyPass::buffer_desc(512));
    // Chain: t1 lives in passes 0-1, t3 in passes 1-2 (overlaps t1), t2 in passes 2-3.
    register_pass(&mut g, Box::new(BusyPass::new(&gpu, "test.w1", T1, &[], &[T1], 1024, 1)));
    register_pass(&mut g, Box::new(BusyPass::new(&gpu, "test.w3", T3, &[T1], &[T3], 512, 1)));
    register_pass(&mut g, Box::new(BusyPass::new(&gpu, "test.w2", T2, &[T3], &[T2], 4096, 1)));
    register_pass(&mut g, Box::new(BusyPass::new(&gpu, "test.out", A, &[T2], &[A], 4096, 1)));
    g.run_frame(&gpu).unwrap();
    g.finish(&gpu);
    let r = g.resources();
    assert_eq!(r.pool_slot(T1), r.pool_slot(T2), "t1 and t2 never live at the same time");
    assert_ne!(r.pool_slot(T1), r.pool_slot(T3));
    // The shared allocation is large enough for both, and t2's binding is its declared size.
    assert!(r.buffer(T1).size() >= 4096 * 4);
    assert_eq!(gpu.take_errors(), Vec::<String>::new());
}

#[test]
fn execution_order_follows_dependencies_not_registration() {
    let gpu = GpuContext::headless().unwrap();
    let mut g = FrameGraph::new(&gpu, 8);
    for id in [A, B, C] {
        BusyPass::import_buffer(&mut g, &gpu, id, 256);
    }
    // Registered consumer first.
    register_pass(&mut g, Box::new(BusyPass::new(&gpu, "test.reads_b", C, &[B], &[C], 256, 1)));
    register_pass(&mut g, Box::new(BusyPass::new(&gpu, "test.reads_a", B, &[A], &[B], 256, 1)));
    register_pass(&mut g, Box::new(BusyPass::new(&gpu, "test.writes_a", A, &[], &[A], 256, 1)));
    assert_eq!(g.execution_order(&gpu).unwrap(), ["test.writes_a", "test.reads_a", "test.reads_b"]);
}

/// Small version of the bench check (the bench runs the full 10 k cluster scene at 1080p).
#[test]
fn visibility_buffer_matches_cpu_reference_and_is_deterministic() {
    let (w, h) = (480, 270);
    let gpu = GpuContext::headless().unwrap();
    let (set, view_proj) = scene::fixed_clusters(7, 400, w, h);
    let mut g = FrameGraph::new(&gpu, 8);
    vis::add_visibility(&mut g, &gpu, w, h);
    vis::upload_clusters(&mut g, &gpu, &set);
    vis::write_uniforms(&g, &gpu, view_proj, w, h, 0);
    assert_eq!(g.execution_order(&gpu).unwrap(), ["render.vis_clear", "render.vis_raster_hw", "render.vis_resolve"]);
    g.run_frame(&gpu).unwrap();
    let first = vis::read_vis_buffer(&mut g, &gpu);
    g.run_frame(&gpu).unwrap();
    let second = vis::read_vis_buffer(&mut g, &gpu);
    assert_eq!(vis::hash(&first), vis::hash(&second), "same frame twice must give the same visibility buffer");
    let (reference, st) = vis::cpu_reference(&set, view_proj, w, h);
    assert_eq!(st.clipped, 0);
    let c = vis::compare(&first, &reference, w, h);
    eprintln!("{c:?} frac {:.5}", c.mismatch_frac());
    assert!(c.covered > (w * h / 2) as u64, "scene should cover most of the screen");
    assert!(c.mismatch_frac() <= 0.001, "{c:?}");
    assert_eq!(gpu.take_errors(), Vec::<String>::new());
}

/// Culled (frustum + two-pass Hi-Z) and brute-force renders of the fixed-clusters scene
/// (high depth complexity) must give the same visibility buffer, with and without history.
#[test]
fn culling_has_no_false_negatives_on_fixed_clusters() {
    use stw_render_core::cull::{self, CullMode};
    let (w, h) = (480, 270);
    let gpu = GpuContext::headless().unwrap();
    let (set, view_proj) = scene::fixed_clusters(7, 2000, w, h);
    let mut g = FrameGraph::new(&gpu, 16);
    let n = set.headers.len() as u32;
    let mut c = cull::add_culled_visibility(&mut g, &gpu, w, h, n);
    vis::upload_clusters(&mut g, &gpu, &set);
    assert_eq!(
        g.execution_order(&gpu).unwrap(),
        [
            "render.vis_clear",
            "render.cull_reset",
            "render.cull_main",
            "render.vis_raster_hw",
            "render.cull_hzb",
            "render.cull_post",
            "render.vis_raster_hw_post",
            "render.vis_resolve"
        ]
    );
    let all: Vec<u32> = (0..n).collect();
    c.set_candidates(&g, &gpu, &all);
    let delta = glam::Vec3::ZERO;
    c.set_camera(&g, &gpu, view_proj, delta, CullMode::DrawAll, 0);
    g.run_frame(&gpu).unwrap();
    let brute = vis::read_vis_buffer(&mut g, &gpu);
    let s0 = c.read_stats(&mut g, &gpu);
    assert_eq!(s0.drawn_main, n);
    // The brute-force culled path matches the CPU reference like the unculled path.
    let (reference, _) = vis::cpu_reference(&set, view_proj, w, h);
    assert!(vis::compare(&brute, &reference, w, h).mismatch_frac() <= 0.001);

    c.reset_history();
    let mut stats = Vec::new();
    for frame in 1..4 {
        c.set_camera(&g, &gpu, view_proj, delta, CullMode::FrustumOcclusion, frame);
        g.run_frame(&gpu).unwrap();
        let culled = vis::read_vis_buffer(&mut g, &gpu);
        let s = c.read_stats(&mut g, &gpu);
        let diff = brute.iter().zip(&culled).filter(|(a, b)| a != b).count();
        eprintln!("frame {frame}: {s:?}, false negatives {diff} px");
        assert_eq!(diff, 0, "frame {frame}");
        assert_eq!(s.overflow, 0);
        stats.push(s);
    }
    // No history on the first frame: nothing goes to the post pass. Later frames cull
    // most of the depth complexity in the main pass.
    assert_eq!(stats[0].drawn_post + stats[0].occluded, 0);
    assert!(stats[2].occluded > n / 4, "{:?}", stats[2]);
    assert_eq!(gpu.take_errors(), Vec::<String>::new());
}

/// Depth ladder (render-core-0007), small version of the bench run: no wrong-order
/// pixels at any decade with the near plane at 5%, and the conventional-depth fault
/// injection with the near plane at 1e-6 of the distance is caught.
#[test]
fn depth_ladder_orders_every_decade_and_detects_the_fault() {
    use stw_render_core::ladder::{self, LadderConfig};
    let gpu = GpuContext::headless().unwrap();
    let (w, h) = (320, 180);
    let ok = ladder::run(&gpu, &LadderConfig::default(), w, h);
    assert_eq!(ok.len(), 13);
    for r in &ok {
        assert!(r.compared_px > 1000, "{r:?}");
        assert_eq!((r.wrong_order_px, r.missing_px), (0, 0), "{r:?}");
    }
    let fault = LadderConfig { near_fraction: Some(1e-6), conventional_depth: true, ..Default::default() };
    let bad = ladder::run(&gpu, &fault, w, h);
    let errors: u64 = bad.iter().map(|r| r.wrong_order_px).sum();
    eprintln!("conventional depth, near 1e-6 d: {errors} wrong-order px over {} decades", bad.len());
    assert!(bad.iter().all(|r| r.wrong_order_px > 0), "{bad:?}");
}

/// `color.hdr` holds radiance x pre_exposure: when the exposure doubles between two frames of a
/// still image the history has to follow, or the picture lags the exposure.
#[test]
fn taau_history_follows_the_exposure() {
    use stw_render_core::taau::{Taau, TaauParams};
    use wgpu::TextureUsages as U;
    const N: u32 = 32; // 256-byte rows
    const COLOR: ResourceId = ResourceId::Shared("test.color");
    let gpu = GpuContext::headless().unwrap();
    let size = wgpu::Extent3d { width: N, height: N, depth_or_array_layers: 1 };
    let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(N * 8), rows_per_image: None };
    let run = |ratio: f32, clip: f32| -> f32 {
        let mut g = FrameGraph::new(&gpu, 8);
        vis::create_resources(&mut g, &gpu, N, N); // vis.depth stays 0: sky
        stw_render_core::taau::import_motion(&mut g, &gpu, N, N);
        g.import_texture(
            COLOR,
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: U::COPY_DST | U::COPY_SRC | U::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }),
        );
        let taau = Taau::new(&gpu, COLOR, N, N);
        let params = taau.params.clone();
        register_pass(&mut g, Box::new(taau));
        let vp = glam::DMat4::perspective_infinite_reverse_rh(1.0, 1.0, 0.1);
        let (v, iv) = (vp.as_mat4().to_cols_array_2d(), vp.inverse().as_mat4().to_cols_array_2d());
        // Mean output after a frame showing a noisy image with levels `lo` and `hi` (f16 bits).
        let mut frame = |lo: u16, hi: u16, reset: f32, ratio: f32| -> f32 {
            let tp = TaauParams {
                inv_vp: iv,
                vp: v,
                vp_jit: v,
                inv_vp_jit: iv,
                vp_prev: v,
                delta: [0.0; 4],
                params: [0.1, reset, N as f32, N as f32],
                tune: [clip, 8.0, 0.0, ratio],
                rest: [0.0; 4],
            };
            gpu.queue.write_buffer(&params, 0, bytemuck::bytes_of(&tp));
            let px: Vec<[u16; 4]> = (0..N * N).map(|i| if i.wrapping_mul(2_654_435_761) >> 31 == 0 { [lo; 4] } else { [hi; 4] }).collect();
            let image = g.resources().texture(COLOR).clone();
            gpu.queue.write_texture(image.as_image_copy(), bytemuck::cast_slice(&px), layout, size);
            g.run_frame(&gpu).unwrap();
            g.finish(&gpu);
            let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: (N * N * 8) as u64,
                usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            enc.copy_texture_to_buffer(image.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &dst, layout }, size);
            gpu.queue.submit([enc.finish()]);
            dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            let out: Vec<[u16; 4]> = bytemuck::cast_slice(&dst.slice(..).get_mapped_range().unwrap()).to_vec();
            // f16 to f32 for the positive normal values this image holds
            let f = |h: u16| 2f32.powi((h >> 10) as i32 - 15) * (1.0 + (h & 1023) as f32 / 1024.0);
            out.iter().map(|p| f(p[1])).sum::<f32>() / out.len() as f32
        };
        let first = frame(0x3000, 0x3800, 1.0, 1.0); // 0.125 and 0.5
        frame(0x3400, 0x3c00, 0.0, ratio) / first // both doubled
    };
    eprintln!("mean after the exposure doubles: {:.3} with the ratio, {:.3} without (clip 1.25 sigma: {:.3})", run(2.0, 100.0), run(1.0, 100.0), run(1.0, 1.25));
    assert!((run(2.0, 100.0) - 2.0).abs() < 0.01);
}
