//! GPU tests: frame order through render-core's graph, Rust vs Slang sample sequences,
//! and `lighting.determinism` (HistoryFree stub frame hash across runs and processes).
//! They need a Vulkan device (the reference GPU). Run under `tools/gpu-lock --shared`.

use std::rc::Rc;

use stw_lighting_gi::resources::*;
use stw_lighting_gi::samples::{self, pass_id};
use stw_lighting_gi::{
    BodyLight, LightFrame, Lighting, LightingDesc, LightingMode, add_lighting, constant_sky_sh9, spirv,
};
use stw_render_core::vis::{self, VIS_BUFFER, VIS_DEPTH, VIS_MATERIAL_ID};
use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId, scene};

const W: u32 = 64;
const H: u32 = 48;
const WORLD_SEED: u64 = 20_261_210;
const FRAME: u32 = 1000;
const PROBE_OUT: ResourceId = ResourceId::Shared("test.probe");

/// A pass that records nothing; only its declarations matter (ordering tests).
struct Decl(PassDesc);
impl Pass for Decl {
    fn desc(&self) -> PassDesc {
        self.0
    }
    fn record(&mut self, _ctx: &mut PassContext) {}
}

fn copy_decl(name: &'static str, reads: &'static [ResourceId], writes: &'static [ResourceId]) -> Box<dyn Pass> {
    Box::new(Decl(PassDesc { name, kind: PassKind::Copy, reads, writes, max_dispatches: 1 }))
}

/// Opaque material resolve as ADR 0011 allows it: light inputs and visibility in, color out.
fn material_stub() -> Box<dyn Pass> {
    copy_decl(
        "materials.resolve_stub",
        &[VIS_BUFFER, VIS_DEPTH, VIS_MATERIAL_ID, LIGHT_KEY, LIGHT_SUN_VIS, LIGHT_SKY_VIS, LIGHT_RESOLVED_SCALE, LIGHT_ENV],
        &[COLOR_HDR],
    )
}

/// water.surface: composites over the opaque frame using `light.reflection`.
fn water_stub() -> Box<dyn Pass> {
    copy_decl("water.surface_stub", &[LIGHT_REFLECTION, VIS_DEPTH, COLOR_HDR], &[COLOR_HDR])
}

fn import_color_hdr(g: &mut FrameGraph, gpu: &GpuContext) {
    g.import_texture(
        COLOR_HDR,
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("color.hdr"),
            size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        }),
    );
}

fn desc() -> LightingDesc {
    LightingDesc {
        width: W,
        height: H,
        mode: LightingMode::HistoryFree { spp: 64 },
        world_seed: WORLD_SEED,
        horizon_pages: 1,
        sky_sh9: {
            let mut sh = constant_sky_sh9([3.0, 5.0, 9.0]);
            sh[2] = [1.0, 1.5, 2.0]; // brighter towards +z, so sky irradiance depends on the normal
            sh
        },
        sun: None,
    }
}

fn frame() -> LightFrame {
    LightFrame {
        key: BodyLight { dir: [0.0, 0.6, 0.8], angular_radius: 0.004_65, rgb: [1000.0, 950.0, 900.0] },
        key_is_moon: false,
        second: None,
        frame_index: FRAME,
    }
}

fn pos(order: &[&str], name: &str) -> usize {
    order.iter().position(|n| *n == name).unwrap_or_else(|| panic!("{name} missing from {order:?}"))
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
fn frame_order_light_inputs_before_materials_reflect_before_water() {
    if skip_gpu() {
        return;
    }
    let gpu = GpuContext::headless().expect("reference device");
    let mut g = FrameGraph::new(&gpu, 32);
    import_color_hdr(&mut g, &gpu);
    // Adversarial registration order: consumers first. Only declarations may decide.
    g.add_pass(water_stub());
    g.add_pass(material_stub());
    let _lighting = add_lighting(&mut g, &gpu, &desc());
    vis::add_visibility(&mut g, &gpu, W, H);
    let order = g.execution_order(&gpu).expect("no cycle with the ADR 0011 declarations");
    eprintln!("order: {order:?}");
    let resolve = pos(&order, "render.vis_resolve");
    let material = pos(&order, "materials.resolve_stub");
    for p in ["lighting.sun", "lighting.sky"] {
        assert!(resolve < pos(&order, p), "{p} must follow the visibility buffer: {order:?}");
    }
    for p in ["lighting.horizon", "lighting.sun", "lighting.sky", "lighting.env"] {
        assert!(pos(&order, p) < material, "{p} must precede material resolve: {order:?}");
    }
    let reflect = pos(&order, "lighting.reflect");
    assert!(material < reflect && reflect < pos(&order, "water.surface_stub"), "{order:?}");
    assert!(pos(&order, "lighting.horizon") < pos(&order, "lighting.sun"));
}

#[test]
fn read_only_reflect_is_a_cycle_in_render_core_v0() {
    // The declarations lighting.reflect should have: it only reads the opaque color.
    // Render-core's three-phase rule puts readers of color.hdr after its read-writers
    // (water.surface), but water needs light.reflection: a cycle. ADR 0011 asks for an
    // explicit ordering edge; until then lighting.reflect declares color.hdr read-write.
    if skip_gpu() {
        return;
    }
    let gpu = GpuContext::headless().expect("reference device");
    let mut g = FrameGraph::new(&gpu, 8);
    g.add_pass(material_stub());
    g.add_pass(copy_decl("lighting.reflect_read_only", &[VIS_DEPTH, COLOR_HDR, LIGHT_ENV], &[LIGHT_REFLECTION]));
    g.add_pass(water_stub());
    let err = g.execution_order(&gpu).unwrap_err();
    assert!(err.contains("cycle"), "{err}");
}

/// Test-only material stand-in running `shaders/test_probe.slang`.
struct Probe {
    lighting: Rc<Lighting>,
    pipeline: wgpu::ComputePipeline,
    params: wgpu::Buffer,
    bind: Option<(u64, wgpu::BindGroup, wgpu::BindGroup)>,
}

impl Probe {
    fn new(gpu: &GpuContext, lighting: Rc<Lighting>) -> Self {
        let m = gpu.shader_module("test_probe", spirv::TEST_PROBE);
        let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("test_probe"),
            layout: None,
            module: &m,
            entry_point: Some("probe_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let params = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("probe params"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue.write_buffer(&params, 0, bytemuck::cast_slice(&[W, H, FRAME, pass_id::TEST]));
        Self { lighting, pipeline, params, bind: None }
    }
}

impl Pass for Probe {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "materials.test_probe",
            kind: PassKind::Compute,
            reads: &[
                LIGHT_KEY,
                LIGHT_SUN_VIS,
                LIGHT_SKY_VIS,
                LIGHT_RESOLVED_SCALE,
                LIGHT_ENV,
                LIGHT_REFLECTION,
                LIGHTING_BLUE_NOISE,
            ],
            writes: &[PROBE_OUT],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let g0 = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("probe g0"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ctx.resources.buffer(PROBE_OUT).as_entire_binding() },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: ctx.resources.buffer(LIGHTING_BLUE_NOISE).as_entire_binding(),
                    },
                    wgpu::BindGroupEntry { binding: 2, resource: self.params.as_entire_binding() },
                ],
            });
            let g1 = self.lighting.bind_group(ctx.gpu, ctx.resources, &self.pipeline.get_bind_group_layout(1));
            self.bind = Some((ctx.generation, g0, g1));
        }
        let (_, g0, g1) = self.bind.as_ref().unwrap();
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, g0, &[]);
        c.set_bind_group(1, g1, &[]);
        c.dispatch_workgroups(W.div_ceil(8), H.div_ceil(8), 1);
    }
}

/// Runs one HistoryFree stub frame and returns the probe output (16 words per pixel).
fn run_probe_frame(gpu: &GpuContext) -> Vec<u32> {
    let mut g = FrameGraph::new(gpu, 32);
    vis::add_visibility(&mut g, gpu, W, H);
    let (set, view_proj) = scene::fixed_clusters(7, 64, W, H);
    vis::upload_clusters(&mut g, gpu, &set);
    vis::write_uniforms(&g, gpu, view_proj, W, H, FRAME);
    import_color_hdr(&mut g, gpu);
    let lighting = Rc::new(add_lighting(&mut g, gpu, &desc()));
    lighting.write_frame(&g, gpu, &frame());
    g.add_pass(Box::new(material_stub_with_probe_order()));
    g.import_buffer(
        PROBE_OUT,
        gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.probe"),
            size: (W * H * 16 * 4) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        }),
    );
    g.add_pass(Box::new(Probe::new(gpu, lighting.clone())));
    g.run_frame(gpu).expect("frame");
    g.finish(gpu);
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "wgpu errors: {errs:?}");
    read_buffer(gpu, g.resources().buffer(PROBE_OUT))
}

/// The opaque material stub, so lighting.reflect has its real neighbours in the frame.
fn material_stub_with_probe_order() -> Decl {
    Decl(PassDesc {
        name: "materials.resolve_stub",
        kind: PassKind::Copy,
        reads: &[LIGHT_KEY, LIGHT_SUN_VIS, LIGHT_SKY_VIS, LIGHT_RESOLVED_SCALE, LIGHT_ENV],
        writes: &[COLOR_HDR],
        max_dispatches: 1,
    })
}

fn read_buffer(gpu: &GpuContext, src: &wgpu::Buffer) -> Vec<u32> {
    let size = src.size();
    let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("probe readback"),
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_buffer_to_buffer(src, 0, &dst, 0, size);
    gpu.queue.submit([enc.finish()]);
    dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map probe readback"));
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let out = bytemuck::cast_slice::<u8, u32>(&dst.slice(..).get_mapped_range().expect("mapped")).to_vec();
    dst.unmap();
    out
}

/// FNV-1a 64 over the words' little-endian bytes.
fn fnv1a(words: &[u32]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in words.iter().flat_map(|w| w.to_le_bytes()) {
        h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

#[test]
fn slang_samples_match_rust_and_inputs_reach_materials() {
    if skip_gpu() {
        return;
    }
    let gpu = GpuContext::headless().expect("reference device");
    let out = run_probe_frame(&gpu);
    let ls = samples::layer_seed(WORLD_SEED);
    let ranks = samples::blue_noise_ranks();
    let f = |w: u32| f32::from_bits(w);
    for y in 0..H {
        for x in 0..W {
            let o = ((y * W + x) * 16) as usize;
            let want = samples::seed4(&ls, [x, y], FRAME, pass_id::TEST, 0);
            assert_eq!(&out[o..o + 4], &want, "seed4 at ({x}, {y})");
            let bn = samples::blue_noise(&ranks, &ls, [x, y], FRAME, pass_id::TEST);
            assert_eq!(out[o + 4], bn.to_bits(), "blue noise at ({x}, {y})");
            // Stub inputs: sun visibility 1 (radiance passes through, within f16 of the
            // stored visibility), resolved scale 0, no reflection, sky irradiance > 0.
            assert!((f(out[o + 5]) - 1000.0).abs() < 1e-3, "key radiance {}", f(out[o + 5]));
            assert_eq!(f(out[o + 15]), 0.0);
            assert_eq!(f(out[o + 14]), 0.0);
            assert!(f(out[o + 8]) > 0.0 && f(out[o + 11]) > 0.0);
        }
    }
    // Distinct normals give distinct sky irradiance (the module evaluates the SH, not a constant).
    let e: std::collections::BTreeSet<u32> = (0..(W * H) as usize).map(|p| out[p * 16 + 8]).collect();
    assert!(e.len() > 100, "{} distinct irradiance values", e.len());
}

const CHILD_ENV: &str = "STW_LIGHTING_HASH_CHILD";

/// Prints the stub frame hash when run as the child of the determinism test; a no-op
/// otherwise.
#[test]
fn determinism_child_hash() {
    if std::env::var_os(CHILD_ENV).is_none() {
        return;
    }
    if skip_gpu() {
        return;
    }
    let gpu = GpuContext::headless().expect("reference device");
    println!("LIGHTING_HASH={:016x}", fnv1a(&run_probe_frame(&gpu)));
}

#[test]
fn determinism_history_free_hash_across_runs_and_processes() {
    if skip_gpu() {
        return;
    }
    let gpu = GpuContext::headless().expect("reference device");
    let a = fnv1a(&run_probe_frame(&gpu));
    let b = fnv1a(&run_probe_frame(&gpu));
    assert_eq!(a, b, "two runs in one process");
    let exe = std::env::current_exe().unwrap();
    let child = std::process::Command::new(exe)
        .args(["determinism_child_hash", "--exact", "--nocapture", "--test-threads", "1"])
        .env(CHILD_ENV, "1")
        .output()
        .expect("spawn child test process");
    let stdout = String::from_utf8_lossy(&child.stdout);
    assert!(child.status.success(), "child failed:\n{stdout}\n{}", String::from_utf8_lossy(&child.stderr));
    let c = stdout
        .lines()
        // The harness may print "test determinism_child_hash ... " on the same line.
        .find_map(|l| l.split("LIGHTING_HASH=").nth(1))
        .map(|h| u64::from_str_radix(&h[..16], 16).unwrap())
        .unwrap_or_else(|| panic!("no hash in child output:\n{stdout}"));
    eprintln!("lighting.determinism stub frame hash {a:016x} (in-process x2, child process)");
    assert_eq!(a, c, "process restart");
}
