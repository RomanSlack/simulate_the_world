//! Standalone pass harness (not the live engine): the real terrain (stw-terrain's
//! GPU-driven path, as apps/stw runs it), the `dive-orbit-to-summit` path (S17's
//! descent), `terrain_micro.detail`, and a minimal resolve that stands in for material
//! resolve: `albedo / pi x (E_sun max(n.l, 0) vis + E_sky (0.6 + 0.4 n.up))` with the
//! S17 seam's measured irradiances. Images from here are labelled "standalone pass
//! harness, not the live engine".
//!
//! ```text
//! terrain-micro-harness MODE [--size WxH] [--path NAME] [--out DIR] ...
//!   info                               path length and D (height above ground) at frames
//!   stills  --frames A,B,...           before (no detail) / after PPMs + JSON, K jitters
//!   pop     --from A --to B [--step S] ADR 0010 Am.1 pop gate on resolved frames (jsonl)
//!   consistency --frames A,B,...       S7 block-mean bias, detail off vs on (jsonl)
//!   timing  --from A --to B            GPU ms of terrain_micro per frame (jsonl)
//!   parity  [--n N]                    GPU probe vs CPU twin of the grain function
//!   cpu-check                          statistics tables vs fresh samples (JSON)
//!   cost    --frames A,B,...           grain evaluations per pixel (debug counters)
//!   lvldump --frames A,B,...           raw material, current vs previous LOD camera
//! ```
//! Every per-frame result is appended to its jsonl as it arrives.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use glam::{DVec3, UVec2};
use stw_celestial::{EarthOrientation, SkyState, Tt};
use stw_core_coords::CameraState as CoreCamera;
use stw_flight_camera::{CameraState, DistanceSource, PathFile, SurfaceQuery, evaluate_path_with};
use stw_planet_shape::{ecef_to_geodetic, normal_from_geodetic};
use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId, vis::VIS_DEPTH};
use stw_terrain::gpu::{Budget, Look, TerrainGpu};
use stw_terrain::{SelectParams, Terrain};
use stw_terrain_micro::ground::{Consts, GEOM_PX, OctCam, Schedule, point_sample};
use stw_terrain_micro::{FrameOpts, GroundRecipe, MATERIAL, MicroFrame, PASS_NAME, SURFACE, TerrainMicro};

const ACCUM: ResourceId = ResourceId::Shared("harness.accum");
/// S17 seam (render-core-0010 README, path end 22:30 UTC): direct sun normal to the beam
/// and sky on horizontal ground, green channel, W m^-2. Grey light (harness only).
const E_SUN: f32 = 127.1;
const E_SKY: f32 = 11.9;
const UTC: (i32, u32, u32, u32, u32, f64) = (2026, 10, 1, 22, 30, 0.0);
/// K = 8 jitter offsets (px) of a resolved frame (ADR 0010 Amendment 1): a rotated 2 x 4 grid.
const JITTER: [[f32; 2]; 8] = [
    [-0.375, -0.125],
    [-0.125, 0.375],
    [0.125, -0.375],
    [0.375, 0.125],
    [-0.4375, 0.3125],
    [-0.0625, -0.4375],
    [0.0625, 0.4375],
    [0.4375, -0.3125],
];

struct TerrainSurface(Arc<Terrain>);

impl SurfaceQuery for TerrainSurface {
    fn distance(&self, p: DVec3) -> Option<(f64, DistanceSource)> {
        let (lat, lon, h) = ecef_to_geodetic(p);
        let ground = self.0.height_at(lat.to_degrees(), lon.to_degrees(), 32).0;
        Some((h - ground, DistanceSource::Terrain))
    }
}

/// terrain.depth -> vis.depth (terrain's targets have no TEXTURE_BINDING; same glue as
/// apps/stw `app.terrain_bridge`).
struct Bridge;
impl Pass for Bridge {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "harness.bridge", kind: PassKind::Copy, reads: &[stw_terrain::gpu::DEPTH], writes: &[VIS_DEPTH], max_dispatches: 0 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let r = ctx.resources;
        let (s, d) = (r.texture(stw_terrain::gpu::DEPTH), r.texture(VIS_DEPTH));
        let size = s.size();
        ctx.encoder().copy_texture_to_texture(s.as_image_copy(), d.as_image_copy(), size);
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct ResolveParams {
    sun: [f32; 4],    // ECEF direction to the sun, w = E_sun
    up: [f32; 4],     // ECEF up at the camera, w = E_sky
    albedo: [f32; 4], // base albedo rgb, w = weight of this render in the accumulation
    misc: [u32; 4],   // width, height, clear (1 = overwrite), 0
}

const RESOLVE_SRC: &str = r#"
struct P { sun: vec4f, up: vec4f, albedo: vec4f, misc: vec4u };
@group(0) @binding(0) var<uniform> p: P;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var surf: texture_2d<f32>;
@group(0) @binding(3) var mat: texture_2d<f32>;
@group(0) @binding(4) var<storage, read_write> acc: array<vec4f>;
@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) g: vec3u) {
    if (g.x >= p.misc.x || g.y >= p.misc.y) { return; }
    let px = vec2i(g.xy);
    let i = g.y * p.misc.x + g.x;
    var c = vec3f(0.0);
    if (textureLoad(depth, px, 0) > 0.0) {
        let s = textureLoad(surf, px, 0);
        let m = textureLoad(mat, px, 0);
        let n = normalize(s.xyz);
        let vis = select(m.w, 1.0, m.w < 0.0);
        let e = p.sun.w * max(dot(n, p.sun.xyz), 0.0) * vis + p.up.w * (0.6 + 0.4 * dot(n, p.up.xyz));
        c = p.albedo.rgb * m.rgb / 3.14159265 * e;
    }
    var a = vec4f(c * p.albedo.w, 1.0);
    if (p.misc.z == 0u) { a = acc[i] + vec4f(c * p.albedo.w, 0.0); }
    acc[i] = a;
}
"#;

/// The harness's stand-in for material resolve, accumulating K jittered renders.
struct Resolve {
    pipeline: wgpu::ComputePipeline,
    params: wgpu::Buffer,
    bind: Option<(u64, wgpu::BindGroup)>,
    size: (u32, u32),
}

impl Pass for Resolve {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "harness.resolve", kind: PassKind::Compute, reads: &[VIS_DEPTH, SURFACE, MATERIAL, ACCUM], writes: &[ACCUM], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let tv = |binding, id| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(r.view(id)) };
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("harness.resolve"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.params.as_entire_binding() },
                    tv(1, VIS_DEPTH),
                    tv(2, SURFACE),
                    tv(3, MATERIAL),
                    wgpu::BindGroupEntry { binding: 4, resource: r.binding(ACCUM) },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(self.size.0.div_ceil(8), self.size.1.div_ceil(8), 1);
    }
}

struct Harness {
    gpu: GpuContext,
    w: u32,
    h: u32,
    terrain: Arc<Terrain>,
    surface: TerrainSurface,
    path: PathFile,
    gt: FrameGraph,
    tg: TerrainGpu,
    gm: FrameGraph,
    micro: TerrainMicro,
    resolve_params: wgpu::Buffer,
    sky: SkyState,
    sel: SelectParams,
    readback: wgpu::Buffer,
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn to_core(cs: &CameraState, w: u32, h: u32) -> CoreCamera {
    CoreCamera { pos: cs.position, rot: cs.orientation, fov_y: cs.fov_y_rad as f64, viewport: UVec2::new(w, h), near: cs.near_m, cell: [0; 3], in_cell: DVec3::ZERO }
}

impl Harness {
    fn new(w: u32, h: u32, path_name: &str) -> Self {
        let t0 = Instant::now();
        let terrain = Arc::new(Terrain::open_default().expect("terrain pages ($STW_DATA/derived/terrain/v1)"));
        eprintln!("terrain pages loaded in {:.1} s", t0.elapsed().as_secs_f64());
        let gpu = GpuContext::headless().expect("gpu");
        eprintln!("gpu: {} ({:?})", gpu.adapter_info.name, gpu.adapter_info.backend);
        let file = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../bench/paths")).join(format!("{path_name}.path.toml"));
        let text = std::fs::read_to_string(&file).expect("path file");
        let path = PathFile::parse_with_planet(&text, stw_flight_camera::planet::by_name("wgs84").unwrap()).expect("parse path");

        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST;
        let depth = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("vis.depth"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        // graph T: terrain (GPU-driven selection, generation, forward draw) and the bridge
        let mut gt = FrameGraph::new(&gpu, 16);
        gt.import_texture(VIS_DEPTH, depth.clone());
        let mut tg = TerrainGpu::new_gpu_driven(&gpu, &mut gt, w, h, 16_384, 131_072, [0.0; 3]);
        tg.pin_coarse(&gpu, &gt, &terrain.store, 9);
        for p in ["terrain.page_bounds", "terrain.select", "terrain.sel_readback", "terrain.generate", "terrain.draw_forward"] {
            gt.set_timing_group(p, "terrain");
        }
        gt.add_pass(Box::new(Bridge));
        gt.compile(&gpu).expect("graph T");

        // graph M: terrain_micro.detail and the resolve (run K times per terrain frame)
        let mut gm = FrameGraph::new(&gpu, 8);
        gm.import_texture(VIS_DEPTH, depth);
        gm.import_texture(stw_terrain::gpu::NORMAL, gt.resources().texture(stw_terrain::gpu::NORMAL).clone());
        gm.import_buffer(
            ACCUM,
            gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("harness.accum"),
                size: w as u64 * h as u64 * 16,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
        );
        let tb = Instant::now();
        let micro = TerrainMicro::new(&gpu, &mut gm, w, h, GroundRecipe::talus_broads_fork(), None);
        eprintln!("statistics tables ({} samples x {} levels) in {:.1} s", micro.tables.samples, micro.tables.levels.len(), tb.elapsed().as_secs_f64());
        gm.set_timing_group(PASS_NAME, "terrain_micro");
        let module = gpu.device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("harness.resolve"), source: wgpu::ShaderSource::Wgsl(RESOLVE_SRC.into()) });
        let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("harness.resolve"),
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let resolve_params = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("harness.resolve.params"),
            size: std::mem::size_of::<ResolveParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gm.add_pass(Box::new(Resolve { pipeline, params: resolve_params.clone(), bind: None, size: (w, h) }));
        gm.compile(&gpu).expect("graph M");
        let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("harness.readback"),
            size: w as u64 * h as u64 * 16,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (y, mo, d, hh, mi, s) = UTC;
        let t = Tt::from_utc(y, mo, d, hh, mi, s);
        let sky = SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).expect("sun");
        Harness {
            gpu,
            w,
            h,
            surface: TerrainSurface(terrain.clone()),
            terrain,
            path,
            gt,
            tg,
            gm,
            micro,
            resolve_params,
            sky,
            sel: SelectParams { target_px: 4.0, ..Default::default() },
            readback,
        }
    }

    fn camera(&self, frame: u64) -> CameraState {
        evaluate_path_with(&self.path, frame, &self.surface)
    }

    /// Runs the terrain graph `n` times at camera `cs` (residency settles over frames).
    fn terrain(&mut self, cs: &CameraState, n: u32) {
        let cam = to_core(cs, self.w, self.h);
        let look = Look {
            sun: self.sky.sun_dir_from(cam.pos),
            sun_intensity: 1.0,
            sky: [0.3; 3],
            ambient: 1.0,
            haze_sigma0: 0.0,
            haze_scale_h: 8_000.0,
            clear: [0.0; 3],
            debug_levels: false,
        };
        for _ in 0..n {
            self.tg.prepare_gpu(&self.gpu, &self.gt, &self.terrain, &cam, &look, Budget { page_uploads: Some(256), generations: None }, &self.sel);
            self.gt.run_frame(&self.gpu).expect("terrain frame");
            self.tg.end_frame();
        }
    }

    /// One micro + resolve render, accumulated with weight `wt` (clear: overwrite).
    fn micro(&mut self, cs: &CameraState, opts: &FrameOpts, base_albedo: [f64; 3], wt: f32, clear: bool) {
        let cam = to_core(cs, self.w, self.h);
        let sun = self.sky.sun_dir_from(cam.pos);
        self.micro.set_frame(&self.gpu, &cam, sun, opts);
        let (lat, lon, _) = ecef_to_geodetic(cam.pos);
        let up = normal_from_geodetic(lat, lon);
        let p = ResolveParams {
            sun: [sun.x as f32, sun.y as f32, sun.z as f32, E_SUN],
            up: [up.x as f32, up.y as f32, up.z as f32, E_SKY],
            albedo: [base_albedo[0] as f32, base_albedo[1] as f32, base_albedo[2] as f32, wt],
            misc: [self.w, self.h, clear as u32, 0],
        };
        self.gpu.queue.write_buffer(&self.resolve_params, 0, bytemuck::bytes_of(&p));
        self.gm.run_frame(&self.gpu).expect("micro frame");
    }

    /// Resolved frame: mean of the K jittered renders, read back (linear rgb).
    fn resolved(&mut self, cs: &CameraState, opts: FrameOpts, k: usize) -> Vec<[f32; 4]> {
        let base = self.micro.tables.far_albedo;
        for (i, j) in JITTER.iter().take(k).enumerate() {
            let o = FrameOpts { jitter: *j, ..opts };
            self.micro(cs, &o, base, 1.0 / k as f32, i == 0);
        }
        self.read_accum()
    }

    fn read_accum(&mut self) -> Vec<[f32; 4]> {
        let size = self.w as u64 * self.h as u64 * 16;
        let mut enc = self.gpu.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(self.gm.resources().buffer(ACCUM), 0, &self.readback, 0, size);
        self.gpu.queue.submit([enc.finish()]);
        self.readback.slice(..).map_async(wgpu::MapMode::Read, |_| ());
        let _ = self.gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let v: Vec<[f32; 4]> = bytemuck::cast_slice(&self.readback.slice(..).get_mapped_range().expect("mapped")).to_vec();
        self.readback.unmap();
        for e in self.gpu.take_errors() {
            eprintln!("wgpu error: {e}");
        }
        v
    }

    /// A texture of graph M (Rgba16Float) read back as f32.
    fn read_texture(&mut self, id: stw_render_core::ResourceId) -> Vec<[f32; 4]> {
        let (w, h) = (self.w, self.h);
        let mut enc = self.gpu.device.create_command_encoder(&Default::default());
        let tex = self.gm.resources().texture(id);
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &self.readback, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 8), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        self.gpu.queue.submit([enc.finish()]);
        self.readback.slice(..).map_async(wgpu::MapMode::Read, |_| ());
        let _ = self.gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let v: Vec<[u16; 4]> = bytemuck::cast_slice(&self.readback.slice(..(w as u64 * h as u64 * 8)).get_mapped_range().expect("mapped")).to_vec();
        self.readback.unmap();
        v.iter().map(|c| c.map(f16_to_f32)).collect()
    }

    /// GPU timings that arrived: (graph, frame index of that graph, group or pass, ms).
    fn drain(&mut self) -> Vec<(char, u64, String, f64)> {
        let mut out = Vec::new();
        for (c, g) in [('t', &mut self.gt), ('m', &mut self.gm)] {
            for t in g.drain_timings() {
                for (n, ms) in t.passes {
                    out.push((c, t.frame_index, n.to_string(), ms));
                }
            }
        }
        out
    }
}

fn f16_to_f32(h: u16) -> f32 {
    let s = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let e = ((h >> 10) & 31) as i32;
    let m = (h & 1023) as f32;
    s * match e {
        0 => m * 2f32.powi(-24),
        31 => f32::INFINITY,
        _ => (1.0 + m / 1024.0) * 2f32.powi(e - 15),
    }
}

fn luma(c: &[f32; 4]) -> f64 {
    0.2126 * c[0] as f64 + 0.7152 * c[1] as f64 + 0.0722 * c[2] as f64
}

fn srgb(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.0031308 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
}

/// Exposure that puts the median ground luminance at 0.18 (sky pixels are 0).
fn exposure(img: &[[f32; 4]]) -> f64 {
    let mut l: Vec<f64> = img.iter().map(luma).filter(|&y| y > 0.0).collect();
    if l.is_empty() {
        return 1.0;
    }
    l.sort_by(|a, b| a.total_cmp(b));
    0.18 / l[l.len() / 2].max(1e-9)
}

/// 8-bit display luma.
fn y8(c: &[f32; 4], e: f64) -> f64 {
    255.0 * srgb(luma(c) * e)
}

fn write_ppm(path: &PathBuf, img: &[[f32; 4]], w: u32, h: u32, e: f64) {
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    write!(f, "P6\n{w} {h}\n255\n").unwrap();
    for c in img {
        let b = [0, 1, 2].map(|i| (255.0 * srgb(c[i] as f64 * e)).round() as u8);
        f.write_all(&b).unwrap();
    }
}

fn jsonl(path: &PathBuf) -> std::fs::File {
    std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap()
}

fn frames_arg(args: &[String]) -> Vec<u64> {
    arg(args, "--frames").map(|s| s.split(',').map(|x| x.trim().parse().unwrap()).collect()).unwrap_or_default()
}

/// Default options; `STW_MICRO_STEPS`, `_SIL`, `_BISECT`, `_GEOM_PX`, `_SHADOWS=0`, `_TRACE=0` override them (experiments).
fn opts0() -> FrameOpts {
    let mut o = FrameOpts::default();
    if let Some(s) = std::env::var("STW_MICRO_STEPS").ok().and_then(|s| s.parse().ok()) {
        o.max_steps = s;
    }
    if let Some(s) = std::env::var("STW_MICRO_SIL").ok().and_then(|s| s.parse().ok()) {
        o.silhouette = s;
    }
    if let Some(s) = std::env::var("STW_MICRO_BISECT").ok().and_then(|s| s.parse().ok()) {
        o.bisect_px = s;
    }
    if let Some(s) = std::env::var("STW_MICRO_GEOM_PX").ok().and_then(|s| s.parse().ok()) {
        o.geom_px = s;
    }
    if std::env::var("STW_MICRO_TRACE").as_deref() == Ok("0") {
        o.trace = false;
    }
    if let Some(s) = std::env::var("STW_MICRO_SHSTEP").ok().and_then(|s| s.parse().ok()) {
        o.shadow_step = s;
    }
    if let Some(s) = std::env::var("STW_MICRO_SOFTK").ok().and_then(|s| s.parse().ok()) {
        o.soft_k = s;
    }
    if let Some(s) = std::env::var("STW_MICRO_INC").ok().and_then(|s| s.parse().ok()) {
        o.inc_floor = s;
    }
    if let Ok(v) = std::env::var("STW_MICRO_SHQ") {
        o.shadow_quarter = v == "1";
    }
    if let Some(s) = std::env::var("STW_MICRO_SHN").ok().and_then(|s| s.parse().ok()) {
        o.shadow_steps = s;
    }
    if let Some(s) = std::env::var("STW_MICRO_SHPX").ok().and_then(|s| s.parse().ok()) {
        o.shadow_px = s;
    }
    if std::env::var("STW_MICRO_SHADOWS").as_deref() == Ok("0") {
        o.shadows = false;
    }
    o
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).cloned().unwrap_or_else(|| "info".into());
    let (w, h) = arg(&args, "--size").map_or((1920, 1080), |s| {
        let v: Vec<u32> = s.split('x').map(|x| x.parse().unwrap()).collect();
        (v[0], v[1])
    });
    let out = PathBuf::from(arg(&args, "--out").unwrap_or_else(|| "out/terrain-micro".into()));
    std::fs::create_dir_all(&out).unwrap();
    let k: usize = arg(&args, "--k").map_or(8, |s| s.parse().unwrap());
    let tag = arg(&args, "--tag").unwrap_or_else(|| "run".into());
    let warm: u32 = arg(&args, "--warm").map_or(40, |s| s.parse().unwrap());

    if mode == "parity" {
        parity(arg(&args, "--n").map_or(20_000, |s| s.parse().unwrap()), &out);
        return;
    }
    if mode == "cpu-check" {
        cpu_check(arg(&args, "--n").map_or(4096, |s| s.parse().unwrap()));
        return;
    }

    let mut hz = Harness::new(w, h, &arg(&args, "--path").unwrap_or_else(|| "dive-orbit-to-summit".into()));
    let n_frames = hz.path.frame_count();
    match mode.as_str() {
        "info" => {
            eprintln!("path frames: {n_frames}");
            let list = frames_arg(&args);
            for f in list {
                let cs = hz.camera(f);
                println!("frame {f}: D {:.4} m, near {:.5} m", cs.d_raw_m, cs.near_m);
            }
        }
        "stills" => {
            for f in frames_arg(&args) {
                let cs = hz.camera(f);
                hz.terrain(&cs, warm);
                let before = hz.resolved(&cs, FrameOpts { detail: false, ..opts0() }, k);
                let after = hz.resolved(&cs, opts0(), k);
                let e = exposure(&before);
                write_ppm(&out.join(format!("{tag}-{f}-before.ppm")), &before, w, h, e);
                write_ppm(&out.join(format!("{tag}-{f}-after.ppm")), &after, w, h, e);
                let line = serde_json::json!({"frame": f, "d_m": cs.d_raw_m, "near_m": cs.near_m, "exposure": e, "k": k, "w": w, "h": h});
                writeln!(jsonl(&out.join(format!("{tag}-stills.jsonl"))), "{line}").unwrap();
                eprintln!("{line}");
            }
        }
        "consistency" => {
            for f in frames_arg(&args) {
                let cs = hz.camera(f);
                hz.terrain(&cs, warm);
                let before = hz.resolved(&cs, FrameOpts { detail: false, ..opts0() }, k);
                let after = hz.resolved(&cs, opts0(), k);
                let after_ns = hz.resolved(&cs, FrameOpts { shadows: false, ..opts0() }, k);
                let e = exposure(&before);
                let a = block_bias(&before, &after, w, h, e);
                let b = block_bias(&before, &after_ns, w, h, e);
                let line = serde_json::json!({"frame": f, "d_m": cs.d_raw_m, "exposure": e, "blocks": a.0, "mean_bias": a.1, "mean_abs_bias": a.2, "worst_bias": a.3, "p95_abs": a.4,
                    "no_shadow": {"mean_bias": b.1, "mean_abs_bias": b.2, "worst_bias": b.3, "p95_abs": b.4}});
                writeln!(jsonl(&out.join(format!("{tag}-consistency.jsonl"))), "{line}").unwrap();
                eprintln!("{line}");
            }
        }
        "pop" => {
            let from: u64 = arg(&args, "--from").unwrap().parse().unwrap();
            let to: u64 = arg(&args, "--to").map_or(n_frames, |s| s.parse().unwrap());
            let step: u64 = arg(&args, "--step").map_or(1, |s| s.parse().unwrap());
            let mut f = from.max(1);
            let mut first = true;
            while f < to {
                let cs = hz.camera(f);
                let prev = hz.camera(f - 1);
                hz.terrain(&cs, if first { warm } else { 2 });
                first = false;
                let a = hz.resolved(&cs, opts0(), k);
                let b = hz.resolved(&cs, FrameOpts { lod_camera: Some(prev.position), ..opts0() }, k);
                let e = exposure(&a);
                if std::env::var_os("STW_MICRO_POPDUMP").is_some() {
                    write_ppm(&out.join(format!("{tag}-{f}-popA.ppm")), &a, w, h, e);
                    write_ppm(&out.join(format!("{tag}-{f}-popB.ppm")), &b, w, h, e);
                }
                let (mut over, mut maxd, mut ground) = (0usize, 0.0f64, 0usize);
                for (pa, pb) in a.iter().zip(&b) {
                    if luma(pa) > 0.0 {
                        ground += 1;
                    }
                    let d = (y8(pa, e) - y8(pb, e)).abs();
                    maxd = maxd.max(d);
                    if d > 2.0 {
                        over += 1;
                    }
                }
                let line = serde_json::json!({"frame": f, "d_m": cs.d_raw_m, "pop_frac": over as f64 / a.len() as f64, "pixels_over": over, "max_levels": maxd, "ground_frac": ground as f64 / a.len() as f64, "k": k, "exposure": e});
                writeln!(jsonl(&out.join(format!("{tag}-pop.jsonl"))), "{line}").unwrap();
                eprintln!("{line}");
                f += step;
            }
        }
        "lvldump" => {
            // debug: the material in count mode (march, bisect, shadow, oS + 0.01 g) and
            // normal, with the frame's LOD camera and the previous frame's, as raw f32
            for f in frames_arg(&args) {
                let cs = hz.camera(f);
                let prev = hz.camera(f - 1);
                hz.terrain(&cs, warm);
                let base = hz.micro.tables.far_albedo;
                for (name, lod) in [("cur", None), ("prev", Some(prev.position))] {
                    for (kind, count) in [("mat", true), ("out", false)] {
                        hz.micro(&cs, &FrameOpts { count, lod_camera: lod, ..opts0() }, base, 1.0, true);
                        let m = hz.read_texture(MATERIAL);
                        std::fs::write(out.join(format!("{tag}-{f}-{name}-{kind}.f32")), bytemuck::cast_slice(&m)).unwrap();
                    }
                }
            }
        }
        "cost" => {
            // grain-function evaluations per pixel (debug counters), by view distance
            for f in frames_arg(&args) {
                let cs = hz.camera(f);
                hz.terrain(&cs, warm);
                let base = hz.micro.tables.far_albedo;
                hz.micro(&cs, &FrameOpts { count: true, ..opts0() }, base, 1.0, true);
                let m = hz.read_texture(MATERIAL);
                let (mut sum, mut n) = ([0.0f64; 4], 0usize);
                for c in &m {
                    if c[3] >= 0.0 && *c != [1.0; 4] {
                        for i in 0..4 {
                            sum[i] += c[i] as f64;
                        }
                        n += 1;
                    }
                }
                let mean = sum.map(|v| v / n.max(1) as f64);
                let pct = |i: usize, p: f64| {
                    let mut v: Vec<f32> = m.iter().map(|c| c[i]).collect();
                    v.sort_by(|a, b| a.total_cmp(b));
                    v[((v.len() - 1) as f64 * p) as usize]
                };
                let line = serde_json::json!({"frame": f, "d_m": cs.d_raw_m, "pixels": n, "mean_march": mean[0], "mean_bisect": mean[1], "mean_shadow": mean[2], "mean_geom_octaves": mean[3],
                    "p90_march": pct(0, 0.9), "p99_march": pct(0, 0.99), "p90_shadow": pct(2, 0.9)});
                writeln!(jsonl(&out.join(format!("{tag}-cost.jsonl"))), "{line}").unwrap();
                println!("{line}");
            }
        }
        "timing" => {
            let from: u64 = arg(&args, "--from").unwrap().parse().unwrap();
            let to: u64 = arg(&args, "--to").map_or(n_frames, |s| s.parse().unwrap());
            let cs0 = hz.camera(from);
            hz.terrain(&cs0, warm);
            hz.gt.finish(&hz.gpu);
            let _ = hz.drain();
            let base = hz.micro.tables.far_albedo;
            // graph M runs once per path frame from here: its frame index i is path frame m0 + i
            let mut ds: Vec<f64> = Vec::new();
            let mut file = jsonl(&out.join(format!("{tag}-timing.jsonl")));
            let t_start = Instant::now();
            let write = |hz: &mut Harness, ds: &[f64], file: &mut std::fs::File| {
                for (g, fi, name, ms) in hz.drain() {
                    if g == 'm' && name == "terrain_micro" {
                        let d = ds.get(fi as usize).copied().unwrap_or(f64::NAN);
                        let _ = writeln!(file, "{}", serde_json::json!({"frame": from + fi, "d_m": d, "ms": ms}));
                    } else if g == 't' && name == "terrain" {
                        let _ = writeln!(file, "{}", serde_json::json!({"terrain_ms": ms}));
                    }
                }
            };
            for f in from..to {
                let cs = hz.camera(f);
                ds.push(cs.d_raw_m);
                hz.terrain(&cs, 1);
                hz.micro(&cs, &opts0(), base, 1.0, true);
                if f % 50 == 0 {
                    write(&mut hz, &ds, &mut file);
                }
            }
            hz.gm.finish(&hz.gpu);
            hz.gt.finish(&hz.gpu);
            write(&mut hz, &ds, &mut file);
            eprintln!("timing: frames {from}..{to} in {:.1} s", t_start.elapsed().as_secs_f64());
        }
        _ => panic!("unknown mode {mode}"),
    }
    hz.gm.finish(&hz.gpu);
    hz.gt.finish(&hz.gpu);
}

/// S7 block means: 16 x 16 px blocks with ground in every pixel, bias of `b` against
/// `a` in 8-bit display luma levels: (blocks, mean bias, mean |bias|, worst |bias| signed, p95 |bias|).
fn block_bias(a: &[[f32; 4]], b: &[[f32; 4]], w: u32, h: u32, e: f64) -> (usize, f64, f64, f64, f64) {
    let mut v = Vec::new();
    for by in 0..h / 16 {
        for bx in 0..w / 16 {
            let (mut sa, mut sb, mut ok) = (0.0, 0.0, true);
            for y in 0..16 {
                for x in 0..16 {
                    let i = ((by * 16 + y) * w + bx * 16 + x) as usize;
                    if luma(&a[i]) <= 0.0 {
                        ok = false;
                    }
                    sa += luma(&a[i]);
                    sb += luma(&b[i]);
                }
            }
            if ok {
                v.push(255.0 * (srgb(sb / 256.0 * e) - srgb(sa / 256.0 * e)));
            }
        }
    }
    if v.is_empty() {
        return (0, f64::NAN, f64::NAN, f64::NAN, f64::NAN);
    }
    let n = v.len() as f64;
    let mean = v.iter().sum::<f64>() / n;
    let mabs = v.iter().map(|x| x.abs()).sum::<f64>() / n;
    let worst = v.iter().cloned().fold(0.0f64, |m, x| if x.abs() > m.abs() { x } else { m });
    let mut s: Vec<f64> = v.iter().map(|x| x.abs()).collect();
    s.sort_by(|a, b| a.total_cmp(b));
    (v.len(), mean, mabs, worst, s[((s.len() - 1) as f64 * 0.95) as usize])
}

/// GPU probe vs the CPU twin at random camera-relative points, footprints and camera
/// lattice offsets (the S2 parity check: continuous values within tolerance, grain
/// identity equal away from height ties).
fn parity(n: usize, out: &std::path::Path) {
    let gpu = GpuContext::headless().expect("gpu");
    let mut graph = FrameGraph::new(&gpu, 4);
    let tables = stw_terrain_micro::Tables::build(&Consts::new(&GroundRecipe::talus_broads_fork()), 64);
    let micro = TerrainMicro::new(&gpu, &mut graph, 8, 8, GroundRecipe::talus_broads_fork(), Some(tables));
    let k = micro.consts.clone();
    // camera 3.1 km east and 2.7 km north of the region anchor
    let cam_xy = [3_141.592_653, 2_718.281_828];
    let cams: Vec<OctCam> = k.oct.iter().map(|o| OctCam::new(cam_xy, o.cell as f64)).collect();
    let seed = 0x1234_5678;
    let f = MicroFrame::for_probe(&k, seed, &cams);
    let mut x: u64 = 7;
    let mut u = || {
        x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (x >> 11) as f64 / 9_007_199_254_740_992.0
    };
    let pts: Vec<[f32; 4]> = (0..n)
        .map(|_| {
            // log-uniform distance 1 mm to 100 m, footprint = 1 mrad x distance, a quarter at full weight
            let dist = 10f64.powf(-3.0 + 5.0 * u());
            let ang = u() * std::f64::consts::TAU;
            let foot = if u() < 0.25 { -1.0 } else { dist * 1e-3 };
            [(dist * ang.cos()) as f32, (dist * ang.sin()) as f32, foot as f32, 0.0]
        })
        .collect();
    let g = micro.probe(&gpu, &f, &pts);
    let (mut max_dh, mut id_mismatch, mut top_mismatch, mut max_da, mut sum_dh) = (0.0f64, 0usize, 0usize, 0.0f64, 0.0f64);
    let mut worst = serde_json::Value::Null;
    for (p, r) in pts.iter().zip(&g) {
        let w = if p[2] <= 0.0 { vec![1.0; k.oct.len()] } else { Schedule::new(&k).geom_weights(p[2] as f64) };
        let s = point_sample(&k, seed, &cams, &w, [p[0] as f64, p[1] as f64]);
        let dh = (s.h - r[0][0] as f64).abs();
        sum_dh += dh;
        if dh > max_dh {
            max_dh = dh;
            worst = serde_json::json!({"p": p, "cpu_h": s.h, "gpu_h": r[0][0]});
        }
        let top = s.top.map_or(-1, |t| t.0 as i32);
        if top != r[0][1] as i32 {
            top_mismatch += 1;
        } else if let Some((_, gr)) = s.top
            && gr.id != r[0][2].to_bits()
        {
            id_mismatch += 1;
        }
        if top == r[0][1] as i32 {
            for (a, b) in s.albedo.iter().zip(r[1]) {
                max_da = max_da.max((a - b as f64).abs());
            }
        }
    }
    let line = serde_json::json!({"points": n, "max_abs_dh_m": max_dh, "mean_abs_dh_m": sum_dh / n as f64, "top_octave_mismatch": top_mismatch,
        "grain_id_mismatch": id_mismatch, "max_abs_albedo_diff_same_top": max_da, "worst": worst, "gpu": gpu.adapter_info.name});
    writeln!(jsonl(&out.join("parity.jsonl")), "{line}").unwrap();
    println!("{line}");
}

/// Independent check of the tables: per level, the means as drawn on a fresh sample set
/// (not the one the tables were built from), and the mean height bias in pixels at the
/// finest footprint of each level.
fn cpu_check(n: usize) {
    let k = Consts::new(&GroundRecipe::talus_broads_fork());
    let sch = Schedule::new(&k);
    let t0 = Instant::now();
    let t = stw_terrain_micro::Tables::build(&k, stw_terrain_micro::pass::TABLE_SAMPLES);
    eprintln!("tables built in {:.1} s; m_all {:.5} m; far albedo {:?}; matrix {:?}", t0.elapsed().as_secs_f64(), t.m_all, t.far_albedo, k.matrix);
    let pts = stw_terrain_micro::tables::sample_points(n, 99);
    let (mut max_a, mut max_sky, mut max_sun, mut max_px) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for (l, tl) in t.levels.iter().enumerate() {
        let f = stw_terrain_micro::tables::level_stats(&k, &sch, 0x5eed, sch.geom_end(l), &pts);
        let da: [f64; 3] = std::array::from_fn(|c| f.mean_albedo[c] / tl.mean_albedo[c] - 1.0);
        let dsky = f.sky / tl.sky - 1.0;
        let dsun: Vec<f64> = (0..stw_terrain_micro::tables::SUN_BINS).map(|i| f.sun[i] / tl.sun[i] - 1.0).collect();
        // finest footprint of level l: the end of group l - 1's cross-fade
        let foot = if l == 0 { f64::NAN } else { sch.groups[l - 1].d / GEOM_PX / sch.groups[l - 1].log2_r.exp2() };
        let px = (t.m_all - tl.mean_h) / foot;
        max_a = max_a.max(da.iter().fold(0.0f64, |m, x| m.max(x.abs())));
        max_sky = max_sky.max(dsky.abs());
        max_sun = max_sun.max(dsun.iter().skip(1).fold(0.0f64, |m, x| m.max(x.abs())));
        if px.is_finite() {
            max_px = max_px.max(px.abs());
        }
        println!(
            "{}",
            serde_json::json!({"level": l, "geom_octaves": sch.geom_end(l), "mean_h": tl.mean_h, "height_bias_px": px, "mean_albedo": tl.mean_albedo, "sky": tl.sky, "sun": tl.sun,
                "e_f": tl.e_f, "k_sky_f": tl.k_sky_f, "k_sun_f": tl.k_sun_f, "fresh_albedo_bias": da, "fresh_sky_bias": dsky, "fresh_sun_bias": dsun})
        );
    }
    println!("{}", serde_json::json!({"max_abs_albedo_bias": max_a, "max_abs_sky_bias": max_sky, "max_abs_sun_bias_above_bin0": max_sun, "max_height_bias_px": max_px, "fresh_samples": n}));
}
