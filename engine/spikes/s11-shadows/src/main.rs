//! Spike S11: sun visibility on live, wind-animated geometry. Arm A: two raster cascades with
//! PCSS penumbrae plus contact shadows. Arm B: wgpu ray query with per-frame acceleration-structure
//! maintenance (variants: full res, half res, grass in rest pose, grass via contact shadows).
//! Ground truth: 256 cone rays per pixel against the same acceleration structures.
//! Throwaway code; see README.md.

// Throwaway spike: style lints that would only churn measured code are allowed.
#![allow(clippy::field_reassign_with_default, clippy::approx_constant, clippy::collapsible_if, clippy::type_complexity, clippy::too_many_arguments)]

mod clas;
mod world;

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat4, Vec3};
use wgpu::util::DeviceExt;
use world::*;

const W: u32 = 1920;
const H: u32 = 1080;
const FOV_Y_DEG: f64 = 60.0;
const NEAR: f32 = 0.1;
const SM_RES: u32 = 2048;
const MAX_PAGES: u32 = 800;
const MAX_TILES: u32 = 2048;
const TREE_CAP: u32 = MAX_TILES * PER_TILE as u32;
const CASTER_EXT: f64 = 2000.0; // occluder range toward the sun for the mid segment (both arms)
const NTS: u32 = 12; // timestamps per frame
const RING: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Arm {
    A,
    /// Spec gap-closing option: one cascade over the whole mid range plus longer contact shadows.
    A1,
    /// Timing proxy for cached, scrolling cascades: only casters in the newly exposed band are
    /// drawn (no clear). Not image-correct (no toroidal addressing), so timing only.
    AScroll,
    B,
    BHalf,
    BRest,
    BNoGrass,
}

impl Arm {
    fn parse(s: &str) -> Arm {
        match s {
            "a" => Arm::A,
            "a1" => Arm::A1,
            "a-scroll" => Arm::AScroll,
            "b" => Arm::B,
            "b-half" => Arm::BHalf,
            "b-rest" => Arm::BRest,
            "b-nograss" => Arm::BNoGrass,
            _ => panic!("unknown arm {s}"),
        }
    }
    fn name(&self) -> &'static str {
        match self {
            Arm::A => "a",
            Arm::A1 => "a1",
            Arm::AScroll => "a-scroll",
            Arm::B => "b",
            Arm::BHalf => "b-half",
            Arm::BRest => "b-rest",
            Arm::BNoGrass => "b-nograss",
        }
    }
    fn rt(&self) -> bool {
        !matches!(self, Arm::A | Arm::A1 | Arm::AScroll)
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CascadeU {
    light_vp: [f32; 16],
    info: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct FrameU {
    view_proj: [f32; 16],
    inv_view_proj: [f32; 16],
    cam_scene: [f32; 4],
    cam_fwd: [f32; 4],
    sun: [f32; 4],
    sun_u: [f32; 4],
    sun_v: [f32; 4],
    grass_rel: [f32; 4],
    res: [u32; 4],
    params: [f32; 4],
    cascade: [CascadeU; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct RtParams {
    spp: u32,
    half: u32,
    grass: u32,
    contact: u32,
    raw_w: u32,
    raw_h: u32,
    grass_tmax: f32,
    pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GenParams {
    n_jobs: u32,
    blade_count: u32,
    n_rows: u32,
    pad0: u32,
    grass_cell: [i32; 4],
    grass_info: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CullParams {
    cam_scene: [f32; 4],
    first_view: u32,
    n_views: u32,
    n_slots: u32,
    per_tile: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DrawArgs {
    index_count: u32,
    instance_count: u32,
    first_index: u32,
    base_vertex: i32,
    first_instance: u32,
}

struct Args {
    arm: Arm,
    accuracy: bool,
    quick: bool,
    frames: Vec<u32>,
    out: PathBuf,
    ballast: u32,
    images: bool,
}

fn parse_args() -> Args {
    let mut a = Args {
        arm: Arm::A,
        accuracy: false,
        quick: false,
        frames: Vec::new(),
        out: PathBuf::from("../../out/s11/dev"),
        ballast: 3000,
        images: true,
    };
    let mut it = std::env::args().skip(1);
    let mut explicit: Option<Vec<u32>> = None;
    while let Some(s) = it.next() {
        match s.as_str() {
            "--arm" => a.arm = Arm::parse(&it.next().unwrap()),
            "--accuracy" => a.accuracy = true,
            "--quick" => a.quick = true,
            "--out" => a.out = PathBuf::from(it.next().unwrap()),
            "--ballast" => a.ballast = it.next().unwrap().parse().unwrap(),
            "--no-images" => a.images = false,
            "--probe-clas" => {
                println!("{}", serde_json::to_string_pretty(&clas::probe()).unwrap());
                std::process::exit(0);
            }
            "--frames" => {
                explicit = Some(it.next().unwrap().split(',').map(|x| x.parse().unwrap()).collect());
            }
            _ => panic!("unknown arg {s}"),
        }
    }
    a.frames = if let Some(f) = explicit {
        f
    } else if a.accuracy {
        // Accuracy frames, in consecutive pairs for flicker.
        let base: &[u32] = if a.quick { &[300, 700, 1300] } else { &[150, 300, 450, 599, 700, 900, 1300, 1800, 2299 - 1000] };
        let mut v: Vec<u32> = base.iter().flat_map(|&f| [f, f + 1]).collect();
        v.sort();
        v.dedup();
        v
    } else if a.quick {
        // Contiguous windows (maintenance cost depends on frame-to-frame motion).
        (300..400).chain(650..700).chain(850..900).chain(1300..1450).collect()
    } else {
        (0..total_frames()).collect()
    };
    a
}

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    adapter_info: wgpu::AdapterInfo,
    errors: Arc<Mutex<Vec<String>>>,
}

fn init_gpu() -> Gpu {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::VULKAN,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .expect("no Vulkan adapter");
    let features = wgpu::Features::TIMESTAMP_QUERY
        | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS
        | wgpu::Features::EXPERIMENTAL_RAY_QUERY
        | wgpu::Features::INDIRECT_FIRST_INSTANCE;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("s11"),
        required_features: features,
        required_limits: adapter.limits(),
        // SAFETY: spike code; experimental ray query is what is being measured.
        experimental_features: unsafe { wgpu::ExperimentalFeatures::enabled() },
        ..Default::default()
    }))
    .expect("device");
    let errors = Arc::new(Mutex::new(Vec::new()));
    let sink = errors.clone();
    device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
        let s = format!("{e}");
        eprintln!("wgpu error: {s}");
        sink.lock().unwrap().push(s);
    }));
    Gpu { device, queue, adapter_info: adapter.get_info(), errors }
}

const COMMON: &str = include_str!("shaders/common.wgsl");
const FRAME: &str = include_str!("shaders/frame.wgsl");
// Goes first in its module: the `enable` directive must precede every declaration.
const RT: &str = include_str!("shaders/sun_rt.wgsl");

fn module(d: &wgpu::Device, name: &str, parts: &[&str]) -> wgpu::ShaderModule {
    let src: String = parts.concat();
    d.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(name), source: wgpu::ShaderSource::Wgsl(src.into()) })
}

fn compute(d: &wgpu::Device, m: &wgpu::ShaderModule, entry: &str) -> wgpu::ComputePipeline {
    d.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(entry),
        layout: None,
        module: m,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}

fn buf(d: &wgpu::Device, label: &str, size: u64, usage: wgpu::BufferUsages) -> wgpu::Buffer {
    d.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false })
}

fn bg(d: &wgpu::Device, layout: &wgpu::BindGroupLayout, entries: &[(u32, wgpu::BindingResource)]) -> wgpu::BindGroup {
    let e: Vec<wgpu::BindGroupEntry> =
        entries.iter().map(|(b, r)| wgpu::BindGroupEntry { binding: *b, resource: r.clone() }).collect();
    d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &e })
}

fn mat(m: Mat4) -> [f32; 16] {
    m.to_cols_array()
}

/// Acceleration-structure size from the driver (VK_KHR_acceleration_structure build sizes).
fn blas_bytes(d: &wgpu::Device, vertex_count: u32, index_count: u32, fmt: wgpu::IndexFormat, flags: wgpu::AccelerationStructureFlags) -> (u64, u64) {
    use wgpu_hal::Device as _;
    // SAFETY: size query only, no resources referenced.
    unsafe {
        let hal = d.as_hal::<wgpu_hal::api::Vulkan>().expect("vulkan");
        let entries = wgpu_hal::AccelerationStructureEntries::Triangles(vec![wgpu_hal::AccelerationStructureTriangles::<
            wgpu_hal::vulkan::Buffer,
        > {
            vertex_buffer: None,
            vertex_format: wgpu::VertexFormat::Float32x3,
            first_vertex: 0,
            vertex_count,
            vertex_stride: 12,
            indices: Some(wgpu_hal::AccelerationStructureTriangleIndices { format: fmt, buffer: None, offset: 0, count: index_count }),
            transform: None,
            flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
        }]);
        let s = hal.get_acceleration_structure_build_sizes(&wgpu_hal::GetAccelerationStructureBuildSizesDescriptor { entries: &entries, flags });
        (s.acceleration_structure_size, s.build_scratch_size)
    }
}

fn tlas_bytes(d: &wgpu::Device, count: u32) -> (u64, u64) {
    use wgpu_hal::Device as _;
    // SAFETY: size query only.
    unsafe {
        let hal = d.as_hal::<wgpu_hal::api::Vulkan>().expect("vulkan");
        let entries = wgpu_hal::AccelerationStructureEntries::Instances(wgpu_hal::AccelerationStructureInstances::<wgpu_hal::vulkan::Buffer> {
            buffer: None,
            offset: 0,
            count,
        });
        let s = hal.get_acceleration_structure_build_sizes(&wgpu_hal::GetAccelerationStructureBuildSizesDescriptor {
            entries: &entries,
            flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
        });
        (s.acceleration_structure_size, s.build_scratch_size)
    }
}

/// nvidia-smi sampler: pstate, graphics clock, memory used, every ~100 ms.
struct ClockSampler {
    stop: Arc<std::sync::atomic::AtomicBool>,
    handle: std::thread::JoinHandle<Vec<(String, f64, f64)>>,
}

impl ClockSampler {
    fn start() -> Self {
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = stop.clone();
        let handle = std::thread::spawn(move || {
            let mut v = Vec::new();
            while !flag.load(std::sync::atomic::Ordering::Relaxed) {
                if let Ok(o) = std::process::Command::new("nvidia-smi")
                    .args(["--query-gpu=pstate,clocks.gr,memory.used", "--format=csv,noheader,nounits"])
                    .output()
                {
                    let s = String::from_utf8_lossy(&o.stdout);
                    let f: Vec<&str> = s.trim().split(", ").collect();
                    if f.len() == 3 {
                        v.push((f[0].to_string(), f[1].parse().unwrap_or(0.0), f[2].parse().unwrap_or(0.0)));
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            v
        });
        ClockSampler { stop, handle }
    }
    fn finish(self) -> Vec<(String, f64, f64)> {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        self.handle.join().unwrap()
    }
}

fn process_vram_mib() -> Option<f64> {
    let o = std::process::Command::new("nvidia-smi")
        .args(["--query-compute-apps=pid,used_memory", "--format=csv,noheader,nounits"])
        .output()
        .ok()?;
    let me = std::process::id().to_string();
    String::from_utf8_lossy(&o.stdout).lines().find_map(|l| {
        let f: Vec<&str> = l.split(", ").collect();
        (f.len() == 2 && f[0].trim() == me).then(|| f[1].trim().parse().ok()).flatten()
    })
}

struct Cascades {
    u: [CascadeU; 2],
    planes: [[[f32; 4]; 6]; 2],
    enabled: [bool; 2],
    far_max: f64,
    /// Snapped centre in sun space (absolute u, v) and half-size, per cascade.
    cu: [f64; 2],
    cv: [f64; 2],
    r: [f64; 2],
}

/// Cascade fit (spec Decision 1): view depths [near, 16 d] and [16 d, min(512 d, 10 km)];
/// bounding sphere of each frustum slice, centre snapped to the texel grid in scene space.
fn fit_cascades(cam: &Camera, fwd: DVec3, right: DVec3, up: DVec3, sun: DVec3, single: bool, d_fixed: Option<f64>) -> Cascades {
    let d = d_fixed.unwrap_or(cam.agl()).max(1.7);
    let f1 = (512.0 * d).min(10_000.0);
    let f0 = if single { f1 } else { (16.0 * d).min(10_000.0) };
    let ranges = [(NEAR as f64, f0), (f0, f1)];
    let tan_y = (FOV_Y_DEG.to_radians() * 0.5).tan();
    let tan_x = tan_y * W as f64 / H as f64;
    let su = DVec3::Z.cross(sun).normalize();
    let sv = sun.cross(su);
    let mut out = Cascades { u: [CascadeU::zeroed(); 2], planes: [[[0.0; 4]; 6]; 2], enabled: [false; 2], far_max: f0, cu: [0.0; 2], cv: [0.0; 2], r: [0.0; 2] };
    for (ci, &(n0, n1)) in ranges.iter().enumerate() {
        if n1 <= n0 * 1.001 {
            continue;
        }
        out.enabled[ci] = true;
        out.far_max = n1;
        let mut corners = Vec::new();
        for z in [n0, n1] {
            for sx in [-1.0, 1.0] {
                for sy in [-1.0, 1.0] {
                    corners.push(fwd * z + right * (sx * tan_x * z) + up * (sy * tan_y * z));
                }
            }
        }
        let c: DVec3 = corners.iter().copied().sum::<DVec3>() / 8.0;
        let r = corners.iter().map(|p| p.distance(c)).fold(0.0, f64::max);
        let r = (r * 1.01).ceil();
        let texel = 2.0 * r / SM_RES as f64;
        let cs = cam.pos + c;
        let (cu, cv) = (cs.dot(su), cs.dot(sv));
        let cs = cs + su * ((cu / texel).round() * texel - cu) + sv * ((cv / texel).round() * texel - cv);
        let cr = cs - cam.pos;
        out.cu[ci] = cs.dot(su);
        out.cv[ci] = cs.dot(sv);
        out.r[ci] = r;
        let (wmin, wmax) = (-r, r + CASTER_EXT);
        let range = wmax - wmin;
        // Rows of the camera-relative -> light clip matrix.
        let rows = [
            [su.x / r, su.y / r, su.z / r, -cr.dot(su) / r],
            [sv.x / r, sv.y / r, sv.z / r, -cr.dot(sv) / r],
            [-sun.x / range, -sun.y / range, -sun.z / range, (wmax + cr.dot(sun)) / range],
            [0.0, 0.0, 0.0, 1.0],
        ];
        let m = Mat4::from_cols_array_2d(&[
            [rows[0][0] as f32, rows[1][0] as f32, rows[2][0] as f32, rows[3][0] as f32],
            [rows[0][1] as f32, rows[1][1] as f32, rows[2][1] as f32, rows[3][1] as f32],
            [rows[0][2] as f32, rows[1][2] as f32, rows[2][2] as f32, rows[3][2] as f32],
            [rows[0][3] as f32, rows[1][3] as f32, rows[2][3] as f32, rows[3][3] as f32],
        ]);
        out.u[ci] = CascadeU { light_vp: mat(m), info: [texel as f32, range as f32, n1 as f32, 1.0] };
        let pl = |n: DVec3, dd: f64| [n.x as f32, n.y as f32, n.z as f32, dd as f32];
        out.planes[ci] = [
            pl(-su, cr.dot(su) + r),
            pl(su, -cr.dot(su) + r),
            pl(-sv, cr.dot(sv) + r),
            pl(sv, -cr.dot(sv) + r),
            pl(-sun, cr.dot(sun) + wmax),
            pl(sun, -cr.dot(sun) - wmin),
        ];
    }
    out
}

fn camera_planes(fwd: DVec3, right: DVec3, up: DVec3) -> [[f32; 4]; 6] {
    let tan_y = (FOV_Y_DEG.to_radians() * 0.5).tan();
    let tan_x = tan_y * W as f64 / H as f64;
    let pl = |n: DVec3, d: f64| {
        let n = n.normalize();
        [n.x as f32, n.y as f32, n.z as f32, d as f32]
    };
    [
        pl(fwd * tan_x + right, 0.0),
        pl(fwd * tan_x - right, 0.0),
        pl(fwd * tan_y + up, 0.0),
        pl(fwd * tan_y - up, 0.0),
        pl(fwd, -(NEAR as f64)),
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn aabb_visible(planes: &[[f32; 4]; 6], lo: DVec3, hi: DVec3) -> bool {
    planes.iter().all(|p| {
        let n = DVec3::new(p[0] as f64, p[1] as f64, p[2] as f64);
        let v = DVec3::new(if n.x > 0.0 { hi.x } else { lo.x }, if n.y > 0.0 { hi.y } else { lo.y }, if n.z > 0.0 { hi.z } else { lo.z });
        n.dot(v) + p[3] as f64 >= 0.0
    })
}

struct Page {
    slot: u32,
    zlo: f64,
    zhi: f64,
}

struct Tile {
    slot: u32,
    lod: u32,
    center_z: f64,
}

#[derive(Default, Clone)]
struct FrameStats {
    scroll_full: bool,
    frame: u32,
    segment: &'static str,
    agl: f64,
    cpu_frame_ms: f64,
    cpu_gen_ms: f64,
    cpu_a_ms: f64,
    cpu_b_blas_ms: f64,
    cpu_b_tlas_ms: f64,
    new_pages: u32,
    pages: u32,
    tiles: u32,
    trees: u32,
    blades: u32,
    blas_built: u32,
    blas_tris_built: u64,
    tlas_rebuilt: bool,
    tlas_instances: u32,
    trees_lod: [u32; 3],
    pages_c: [u32; 2],
    gpu: Vec<f64>,
}

fn main() {
    let args = parse_args();
    std::fs::create_dir_all(&args.out).unwrap();
    let gpu = init_gpu();
    let d = &gpu.device;
    let q = &gpu.queue;
    eprintln!("adapter: {} driver {} arm {} frames {} accuracy {}", gpu.adapter_info.name, gpu.adapter_info.driver_info, args.arm.name(), args.frames.len(), args.accuracy);
    use wgpu::BufferUsages as BU;

    // ------------------------------------------------------------ static geometry
    let page_idx = world::page_indices();
    let page_ib = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("page ib"),
        contents: bytemuck::cast_slice(&page_idx),
        usage: BU::INDEX | BU::BLAS_INPUT,
    });
    let page_pool = buf(d, "page pool", MAX_PAGES as u64 * PAGE_VERTS as u64 * 12, BU::VERTEX | BU::STORAGE | BU::BLAS_INPUT);
    let protos = world::tree_prototypes();
    let mut proto_v: Vec<[f32; 3]> = Vec::new();
    let mut proto_i: Vec<u32> = Vec::new();
    let mut proto_ranges = Vec::new(); // (first_index, index_count, base_vertex, vertex_count)
    for (v, i) in &protos {
        proto_ranges.push((proto_i.len() as u32, i.len() as u32, proto_v.len() as i32, v.len() as u32));
        proto_i.extend_from_slice(i);
        proto_v.extend_from_slice(v);
    }
    eprintln!("tree prototypes: triangles {:?}", protos.iter().map(|p| p.1.len() / 3).collect::<Vec<_>>());
    let proto_vb = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("proto vb"),
        contents: bytemuck::cast_slice(&proto_v),
        usage: BU::VERTEX | BU::BLAS_INPUT,
    });
    let proto_ib = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("proto ib"),
        contents: bytemuck::cast_slice(&proto_i),
        usage: BU::INDEX | BU::BLAS_INPUT,
    });
    let max_blades = world::max_blades();
    let grass_idx = world::grass_indices(max_blades);
    let grass_ib = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("grass ib"),
        contents: bytemuck::cast_slice(&grass_idx),
        usage: BU::INDEX | BU::BLAS_INPUT,
    });
    drop(grass_idx);
    let grass_vb = buf(d, "grass vb", max_blades as u64 * 7 * 12, BU::VERTEX | BU::STORAGE | BU::BLAS_INPUT);
    let grass_vb_rest = buf(d, "grass vb rest", max_blades as u64 * 7 * 12, BU::VERTEX | BU::STORAGE | BU::BLAS_INPUT);
    eprintln!("max grass blades {max_blades} ({} M triangles)", max_blades as f64 * 5.0 / 1e6);

    // ------------------------------------------------------------ per-frame buffers
    let frame_ub = buf(d, "frame", std::mem::size_of::<FrameU>() as u64, BU::UNIFORM | BU::COPY_DST);
    let page_rel = buf(d, "page rel", MAX_PAGES as u64 * 16, BU::STORAGE | BU::COPY_DST);
    let trees_buf = buf(d, "trees", TREE_CAP as u64 * 32, BU::STORAGE | BU::COPY_DST);
    let tile_lod_buf = buf(d, "tile lod", MAX_TILES as u64 * 4, BU::STORAGE | BU::COPY_DST);
    let lists = buf(d, "tree lists", 9 * TREE_CAP as u64 * 4, BU::STORAGE);
    let tree_args = buf(d, "tree args", 9 * 20, BU::STORAGE | BU::INDIRECT | BU::COPY_DST | BU::COPY_SRC);
    let page_args = buf(d, "page args", 3 * MAX_PAGES as u64 * 20, BU::INDIRECT | BU::COPY_DST);
    let cull_p = [
        buf(d, "cull cam", 32, BU::UNIFORM | BU::COPY_DST),
        buf(d, "cull casc", 32, BU::UNIFORM | BU::COPY_DST),
    ];
    let cull_views = buf(d, "cull views", 3 * 96, BU::UNIFORM | BU::COPY_DST);
    let light_ub = [buf(d, "light0", 64, BU::UNIFORM | BU::COPY_DST), buf(d, "light1", 64, BU::UNIFORM | BU::COPY_DST)];
    let gen_ub = buf(d, "gen", std::mem::size_of::<GenParams>() as u64, BU::UNIFORM | BU::COPY_DST);
    let gen_ub_rest = buf(d, "gen rest", std::mem::size_of::<GenParams>() as u64, BU::UNIFORM | BU::COPY_DST);
    let jobs_buf = buf(d, "jobs", MAX_PAGES as u64 * 16, BU::STORAGE | BU::COPY_DST);
    let rows_buf = buf(d, "rows", 4096 * 16, BU::STORAGE | BU::COPY_DST);
    let busy_buf = buf(d, "busy", 4096, BU::STORAGE);
    let busy_ub = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("busy it"),
        contents: bytemuck::cast_slice(&[args.ballast, 0u32, 0, 0]),
        usage: BU::UNIFORM,
    });
    let npx = (W * H) as u64;
    let out_a = buf(d, "out a", npx * 4, BU::STORAGE | BU::COPY_SRC);

    let tex = |label: &str, w: u32, h: u32, format: wgpu::TextureFormat, usage: wgpu::TextureUsages| {
        d.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    use wgpu::TextureUsages as TU;
    let depth = tex("depth", W, H, wgpu::TextureFormat::Depth32Float, TU::RENDER_ATTACHMENT | TU::TEXTURE_BINDING | TU::COPY_SRC);
    let normal = tex("normal", W, H, wgpu::TextureFormat::Rgb10a2Unorm, TU::RENDER_ATTACHMENT | TU::TEXTURE_BINDING | TU::COPY_SRC);
    let sm = [
        tex("sm0", SM_RES, SM_RES, wgpu::TextureFormat::Depth32Float, TU::RENDER_ATTACHMENT | TU::TEXTURE_BINDING | TU::COPY_SRC),
        tex("sm1", SM_RES, SM_RES, wgpu::TextureFormat::Depth32Float, TU::RENDER_ATTACHMENT | TU::TEXTURE_BINDING),
    ];
    let depth_v = depth.create_view(&Default::default());
    let normal_v = normal.create_view(&Default::default());
    let sm_v = [sm[0].create_view(&Default::default()), sm[1].create_view(&Default::default())];
    let cmp_sampler = d.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("cmp"),
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        compare: Some(wgpu::CompareFunction::LessEqual),
        ..Default::default()
    });

    // ------------------------------------------------------------ pipelines
    let gen_m = module(d, "gen", &[COMMON, include_str!("shaders/gen.wgsl")]);
    let gen_pages_p = compute(d, &gen_m, "gen_pages");
    let gen_grass_p = compute(d, &gen_m, "gen_grass");
    let cull_m = module(d, "cull", &[include_str!("shaders/cull.wgsl")]);
    let cull_pl = compute(d, &cull_m, "cull");
    let busy_m = module(d, "busy", &[include_str!("shaders/busy.wgsl")]);
    let busy_p = compute(d, &busy_m, "busy");
    let eval_m = module(d, "eval_a", &[COMMON, FRAME, include_str!("shaders/sun_raster.wgsl")]);
    let eval_p = compute(d, &eval_m, "eval_a");
    let rt_m = module(d, "rt", &[RT, COMMON, FRAME]);
    let trace_p = compute(d, &rt_m, "trace");
    let filter_p = compute(d, &rt_m, "filter_v");

    let raster_m = module(d, "raster", &[COMMON, FRAME, include_str!("shaders/raster.wgsl")]);
    let entry = |binding: u32, visibility: wgpu::ShaderStages, ty: wgpu::BindingType| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
    let uni = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None };
    let sto = wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None };
    let vf = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
    let r_bgl0 = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("raster0"),
        entries: &[entry(0, vf, uni), entry(1, wgpu::ShaderStages::VERTEX, sto), entry(2, wgpu::ShaderStages::VERTEX, sto), entry(3, wgpu::ShaderStages::VERTEX, sto)],
    });
    let r_bgl1 = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("raster1"), entries: &[entry(0, wgpu::ShaderStages::VERTEX, uni)] });
    let r_layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("raster"),
        bind_group_layouts: &[Some(&r_bgl0), Some(&r_bgl1)],
        immediate_size: 0,
    });
    let vlayout = [Some(wgpu::VertexBufferLayout {
        array_stride: 12,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 }],
    })];
    let gbuf_pipe = |vs: &str| {
        d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(vs),
            layout: Some(&r_layout),
            vertex: wgpu::VertexState { module: &raster_m, entry_point: Some(vs), compilation_options: Default::default(), buffers: &vlayout },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &raster_m,
                entry_point: Some("fs_gbuf"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::TextureFormat::Rgb10a2Unorm.into())],
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let g_terrain = gbuf_pipe("vs_terrain");
    let g_tree = gbuf_pipe("vs_tree");
    let g_grass = gbuf_pipe("vs_grass");
    let shadow_pipe = |vs: &str| {
        d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(vs),
            layout: Some(&r_layout),
            vertex: wgpu::VertexState { module: &raster_m, entry_point: Some(vs), compilation_options: Default::default(), buffers: &vlayout },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState { constant: 0, slope_scale: 1.5, clamp: 0.0 },
            }),
            multisample: Default::default(),
            fragment: None,
            multiview_mask: None,
            cache: None,
        })
    };
    let s_terrain = shadow_pipe("vs_shadow_terrain");
    let s_tree = shadow_pipe("vs_shadow_tree");

    // ------------------------------------------------------------ bind groups
    let r_bg0 = bg(d, &r_bgl0, &[(0, frame_ub.as_entire_binding()), (1, page_rel.as_entire_binding()), (2, trees_buf.as_entire_binding()), (3, lists.as_entire_binding())]);
    let r_bg1 = [bg(d, &r_bgl1, &[(0, light_ub[0].as_entire_binding())]), bg(d, &r_bgl1, &[(0, light_ub[1].as_entire_binding())])];
    let gen_pages_bg = bg(d, &gen_pages_p.get_bind_group_layout(0), &[(1, jobs_buf.as_entire_binding()), (2, page_pool.as_entire_binding())]);
    let gen_grass_bg = bg(d, &gen_grass_p.get_bind_group_layout(0), &[(0, gen_ub.as_entire_binding()), (3, rows_buf.as_entire_binding()), (4, grass_vb.as_entire_binding())]);
    let gen_grass_rest_bg =
        bg(d, &gen_grass_p.get_bind_group_layout(0), &[(0, gen_ub_rest.as_entire_binding()), (3, rows_buf.as_entire_binding()), (4, grass_vb_rest.as_entire_binding())]);
    let cull_bg = [0, 1].map(|i| {
        bg(d, &cull_pl.get_bind_group_layout(0), &[
            (0, cull_p[i].as_entire_binding()),
            (1, cull_views.as_entire_binding()),
            (2, trees_buf.as_entire_binding()),
            (3, tile_lod_buf.as_entire_binding()),
            (4, tree_args.as_entire_binding()),
            (5, lists.as_entire_binding()),
        ])
    });
    let busy_bg = bg(d, &busy_p.get_bind_group_layout(0), &[(0, busy_buf.as_entire_binding()), (1, busy_ub.as_entire_binding())]);
    let eval_bg = bg(d, &eval_p.get_bind_group_layout(0), &[
        (0, frame_ub.as_entire_binding()),
        (1, wgpu::BindingResource::TextureView(&depth_v)),
        (2, wgpu::BindingResource::TextureView(&normal_v)),
        (3, wgpu::BindingResource::TextureView(&sm_v[0])),
        (4, wgpu::BindingResource::TextureView(&sm_v[1])),
        (5, wgpu::BindingResource::Sampler(&cmp_sampler)),
        (6, out_a.as_entire_binding()),
    ]);

    // ------------------------------------------------------------ acceleration structures
    let rt_needed = args.arm.rt() || args.accuracy;
    let blas_flags = wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE;
    let page_size_desc = wgpu::BlasTriangleGeometrySizeDescriptor {
        vertex_format: wgpu::VertexFormat::Float32x3,
        vertex_count: PAGE_VERTS,
        index_format: Some(wgpu::IndexFormat::Uint16),
        index_count: Some(page_idx.len() as u32),
        flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
    };
    let mk_blas = |label: &str, size: &wgpu::BlasTriangleGeometrySizeDescriptor, flags| {
        d.create_blas(
            &wgpu::CreateBlasDescriptor { label: Some(label), flags, update_mode: wgpu::AccelerationStructureUpdateMode::Build },
            wgpu::BlasGeometrySizeDescriptors::Triangles { descriptors: vec![size.clone()] },
        )
    };
    let page_blas: Vec<wgpu::Blas> = if rt_needed { (0..MAX_PAGES).map(|_| mk_blas("page", &page_size_desc, blas_flags)).collect() } else { Vec::new() };
    let proto_sizes: Vec<wgpu::BlasTriangleGeometrySizeDescriptor> = proto_ranges
        .iter()
        .map(|r| wgpu::BlasTriangleGeometrySizeDescriptor {
            vertex_format: wgpu::VertexFormat::Float32x3,
            vertex_count: r.3,
            index_format: Some(wgpu::IndexFormat::Uint32),
            index_count: Some(r.1),
            flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
        })
        .collect();
    let proto_blas: Vec<wgpu::Blas> = proto_sizes.iter().map(|s| mk_blas("proto", s, blas_flags)).collect();
    let grass_size = wgpu::BlasTriangleGeometrySizeDescriptor {
        vertex_format: wgpu::VertexFormat::Float32x3,
        vertex_count: max_blades * 7,
        index_format: Some(wgpu::IndexFormat::Uint32),
        index_count: Some(max_blades * 15),
        flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
    };
    let grass_flags = wgpu::AccelerationStructureFlags::PREFER_FAST_BUILD;
    let grass_blas = if rt_needed { Some(mk_blas("grass", &grass_size, grass_flags)) } else { None };
    let grass_blas_rest = if rt_needed { Some(mk_blas("grass rest", &grass_size, grass_flags)) } else { None };
    let tlas_max = MAX_PAGES + TREE_CAP;
    let mut tlas_s = d.create_tlas(&wgpu::CreateTlasDescriptor {
        label: Some("static tlas"),
        max_instances: if rt_needed { tlas_max } else { 1 },
        flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
        update_mode: wgpu::AccelerationStructureUpdateMode::Build,
    });
    let mk_small_tlas = |label: &str| {
        d.create_tlas(&wgpu::CreateTlasDescriptor {
            label: Some(label),
            max_instances: 1,
            flags: wgpu::AccelerationStructureFlags::PREFER_FAST_TRACE,
            update_mode: wgpu::AccelerationStructureUpdateMode::Build,
        })
    };
    let mut tlas_g = mk_small_tlas("grass tlas");
    let mut tlas_g_rest = mk_small_tlas("grass tlas rest");
    // Memory accounting from the driver.
    let (page_as, page_scratch) = blas_bytes(d, PAGE_VERTS, page_idx.len() as u32, wgpu::IndexFormat::Uint16, blas_flags);
    let (grass_as, grass_scratch) = blas_bytes(d, max_blades * 7, max_blades * 15, wgpu::IndexFormat::Uint32, grass_flags);
    let proto_as: Vec<u64> = proto_ranges.iter().map(|r| blas_bytes(d, r.3, r.1, wgpu::IndexFormat::Uint32, blas_flags).0).collect();
    let (tlas_as, tlas_scratch) = tlas_bytes(d, tlas_max);
    // Alternative to per-tree instances: trees of a tile baked into one BLAS. Driver size for a
    // tile of 160 trees at each LOD, as bytes per tree.
    let baked_per_tree: Vec<f64> = proto_ranges
        .iter()
        .map(|r| blas_bytes(d, r.3 * 160, r.1 * 160, wgpu::IndexFormat::Uint32, blas_flags).0 as f64 / 160.0)
        .collect();
    let mem = serde_json::json!({
        "page_blas_bytes": page_as, "page_blas_scratch": page_scratch, "page_tris": PAGE_TRIS,
        "page_bytes_per_tri": page_as as f64 / PAGE_TRIS as f64,
        "grass_blas_bytes_max": grass_as, "grass_scratch": grass_scratch, "grass_tris_max": max_blades as u64 * 5,
        "grass_bytes_per_tri": grass_as as f64 / (max_blades as f64 * 5.0),
        "proto_blas_bytes": proto_as, "tlas_bytes": tlas_as, "tlas_scratch": tlas_scratch, "tlas_instances_max": tlas_max,
        "tlas_instance_buffer_bytes": tlas_max as u64 * 64,
        "tile_baked_bytes_per_tree": baked_per_tree,
    });
    eprintln!("AS memory: {mem}");

    // Dummy BLAS for empty grass TLASes, and prototype BLAS builds (once).
    let dummy_v = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("dummy"),
        contents: bytemuck::cast_slice(&[[0.0f32, 0.0, -1.0e6], [1.0, 0.0, -1.0e6], [0.0, 1.0, -1.0e6]]),
        usage: BU::BLAS_INPUT,
    });
    let dummy_size = wgpu::BlasTriangleGeometrySizeDescriptor {
        vertex_format: wgpu::VertexFormat::Float32x3,
        vertex_count: 3,
        index_format: None,
        index_count: None,
        flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
    };
    let dummy_blas = mk_blas("dummy", &dummy_size, blas_flags);
    {
        let mut enc = d.create_command_encoder(&Default::default());
        let mut entries = vec![wgpu::BlasBuildEntry {
            blas: &dummy_blas,
            geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                size: &dummy_size,
                vertex_buffer: &dummy_v,
                first_vertex: 0,
                vertex_stride: 12,
                index_buffer: None,
                first_index: None,
                transform_buffer: None,
                transform_buffer_offset: None,
            }]),
        }];
        for (i, b) in proto_blas.iter().enumerate() {
            entries.push(wgpu::BlasBuildEntry {
                blas: b,
                geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                    size: &proto_sizes[i],
                    vertex_buffer: &proto_vb,
                    first_vertex: proto_ranges[i].2 as u32,
                    vertex_stride: 12,
                    index_buffer: Some(&proto_ib),
                    first_index: Some(proto_ranges[i].0),
                    transform_buffer: None,
                    transform_buffer_offset: None,
                }]),
            });
        }
        tlas_g[0] = Some(wgpu::TlasInstance::new(&dummy_blas, [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0], 0, 0xff, 0, wgpu::AccelerationStructureInstanceFlags::empty()));
        tlas_g_rest[0] = Some(wgpu::TlasInstance::new(&dummy_blas, [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0], 0, 0xff, 0, wgpu::AccelerationStructureInstanceFlags::empty()));
        tlas_s[0] = Some(wgpu::TlasInstance::new(&dummy_blas, [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0], 0, 0xff, 0, wgpu::AccelerationStructureInstanceFlags::empty()));
        enc.build_acceleration_structures(entries.iter(), [&tlas_g, &tlas_g_rest, &tlas_s]);
        q.submit([enc.finish()]);
    }
    if rt_needed {
        tlas_s[0] = None;
    }

    // RT variants: (name, half, grass source, contact, spp)
    #[derive(Clone, Copy, PartialEq)]
    enum GrassSrc {
        Posed,
        Rest,
        Off,
    }
    struct Variant {
        name: &'static str,
        half: bool,
        grass: GrassSrc,
        contact: bool,
        spp: u32,
        params: wgpu::Buffer,
        raw: wgpu::Buffer,
        out: wgpu::Buffer,
    }
    let variant_specs: Vec<(&'static str, bool, GrassSrc, bool, u32)> = if args.accuracy {
        vec![
            ("b", false, GrassSrc::Posed, false, 1),
            ("b-half", true, GrassSrc::Posed, false, 1),
            ("b-rest", false, GrassSrc::Rest, false, 1),
            ("b-nograss", false, GrassSrc::Off, true, 1),
            ("gt", false, GrassSrc::Posed, false, 256),
        ]
    } else {
        match args.arm {
            Arm::A | Arm::A1 | Arm::AScroll => vec![],
            Arm::B => vec![("b", false, GrassSrc::Posed, false, 1)],
            Arm::BHalf => vec![("b-half", true, GrassSrc::Posed, false, 1)],
            Arm::BRest => vec![("b-rest", false, GrassSrc::Rest, false, 1)],
            Arm::BNoGrass => vec![("b-nograss", false, GrassSrc::Off, true, 1)],
        }
    };
    let variants: Vec<Variant> = variant_specs
        .iter()
        .map(|&(name, half, grass, contact, spp)| {
            let (rw, rh) = if half { (W.div_ceil(2), H.div_ceil(2)) } else { (W, H) };
            Variant {
                name,
                half,
                grass,
                contact,
                spp,
                params: buf(d, name, 32, BU::UNIFORM | BU::COPY_DST),
                raw: buf(d, name, rw as u64 * rh as u64 * 8, BU::STORAGE | BU::COPY_SRC),
                out: buf(d, name, npx * 4, BU::STORAGE | BU::COPY_SRC),
            }
        })
        .collect();
    let needs_rest = variants.iter().any(|v| v.grass == GrassSrc::Rest);
    let needs_posed_grass_as = variants.iter().any(|v| v.grass == GrassSrc::Posed);

    // ------------------------------------------------------------ timestamps
    let qs = d.create_query_set(&wgpu::QuerySetDescriptor { label: Some("ts"), ty: wgpu::QueryType::Timestamp, count: NTS * RING as u32 });
    let ts_resolve = buf(d, "ts resolve", 256 * RING as u64, BU::QUERY_RESOLVE | BU::COPY_SRC);
    let ts_read: Vec<wgpu::Buffer> = (0..RING).map(|_| buf(d, "ts read", 8 * NTS as u64, BU::MAP_READ | BU::COPY_DST)).collect();
    let ts_period = q.get_timestamp_period() as f64 * 1e-6; // ms per tick

    // ------------------------------------------------------------ residency state
    let mut pages: BTreeMap<PageKey, Page> = BTreeMap::new();
    let mut free_pages: Vec<u32> = (0..MAX_PAGES).rev().collect();
    let mut tiles: BTreeMap<TileKey, Tile> = BTreeMap::new();
    let mut free_tiles: Vec<u32> = (0..MAX_TILES).rev().collect();
    let mut tile_trees_n: Vec<u32> = vec![0; MAX_TILES as usize];
    let mut tile_trees_data: Vec<Vec<[f32; 8]>> = vec![Vec::new(); MAX_TILES as usize];
    let mut rest_key: Option<(i64, i64, u32)> = None;
    let mut rest_blades = 0u32;
    let sun = sun_dir();
    let su = DVec3::Z.cross(sun).normalize();
    let sv = sun.cross(su);
    let tan_sun = (0.265f64.to_radians()).tan();

    let mut stats_out = std::fs::File::create(args.out.join(format!("frames-{}.jsonl", if args.accuracy { "accuracy" } else { args.arm.name() }))).unwrap();
    let mut acc_out = if args.accuracy { Some(std::fs::File::create(args.out.join("accuracy.jsonl")).unwrap()) } else { None };
    let mut pending: Vec<Option<FrameStats>> = (0..RING).map(|_| None).collect();
    let mut all_stats: Vec<FrameStats> = Vec::new();
    let sampler = ClockSampler::start();
    // Keep-warm thread: while the main thread is busy on the CPU (arm B's per-frame TLAS
    // serialization takes 100+ ms), the GPU would drop to P5/P8 and inflate every timestamp.
    // Small ballast submissions between frames keep it at full clock. They never land inside a
    // frame's command buffer, so the in-frame timestamp spans are unaffected.
    let warm_stop = Arc::new(std::sync::atomic::AtomicBool::new(args.accuracy || !args.arm.rt()));
    eprintln!("keep-warm thread: {}", if args.accuracy || !args.arm.rt() { "off" } else { "on" });
    let warm = {
        let (wd, wq, wp, wb, stop) = (d.clone(), q.clone(), busy_p.clone(), busy_bg.clone(), warm_stop.clone());
        std::thread::spawn(move || {
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                let mut e = wd.create_command_encoder(&Default::default());
                {
                    let mut p = e.begin_compute_pass(&Default::default());
                    p.set_pipeline(&wp);
                    p.set_bind_group(0, &wb, &[]);
                    p.dispatch_workgroups(2048, 1, 1);
                }
                wq.submit([e.finish()]);
                let _ = wd.poll(wgpu::PollType::wait_indefinitely());
            }
        })
    };
    let mut vram_peak: f64 = 0.0;
    let mut prev_acc: Option<(u32, Vec<f32>, Vec<Vec<f32>>, Vec<bool>)> = None;
    let t_run = Instant::now();

    let mut scroll_dq = 0.0f64;
    let mut scroll_prev: Option<([f64; 2], [f64; 2], [f64; 2])> = None;
    for (fi, &f) in args.frames.iter().enumerate() {
        let t_frame = Instant::now();
        let cam = camera(f);
        let agl = cam.agl();
        let mut st = FrameStats { frame: f, segment: cam.segment, agl, ..Default::default() };
        let fwd = cam.forward();
        let right = fwd.cross(DVec3::Z).normalize();
        let up = right.cross(fwd);

        // ---------------- residency (generation work, shared by both arms)
        let t_gen = Instant::now();
        let want: BTreeSet<PageKey> = desired_pages(cam.pos, agl).into_iter().collect();
        let gone: Vec<PageKey> = pages.keys().filter(|k| !want.contains(k)).copied().collect();
        let mut removed_page_slots = Vec::new();
        for k in gone {
            let p = pages.remove(&k).unwrap();
            free_pages.push(p.slot);
            removed_page_slots.push(p.slot);
        }
        let mut jobs: Vec<[i32; 4]> = Vec::new();
        let mut new_page_slots = Vec::new();
        for k in &want {
            if pages.contains_key(k) {
                continue;
            }
            let slot = free_pages.pop().expect("page pool full");
            let (ox, oy) = k.origin_units();
            jobs.push([ox as i32, oy as i32, k.level, slot as i32]);
            let s = k.size_m();
            let (x0, y0) = k.origin_m();
            let hc = height(x0 + 0.5 * s, y0 + 0.5 * s);
            pages.insert(*k, Page { slot, zlo: hc - 0.6 * s - 40.0, zhi: hc + 0.6 * s + 40.0 });
            new_page_slots.push(slot);
        }
        st.new_pages = jobs.len() as u32;
        st.pages = pages.len() as u32;
        if !jobs.is_empty() {
            q.write_buffer(&jobs_buf, 0, bytemuck::cast_slice(&jobs));
        }
        let mut rel = vec![[0.0f32; 4]; MAX_PAGES as usize];
        for (k, p) in &pages {
            let (x0, y0) = k.origin_m();
            rel[p.slot as usize] = [(x0 - cam.pos.x) as f32, (y0 - cam.pos.y) as f32, (-cam.pos.z) as f32, 0.0];
        }
        q.write_buffer(&page_rel, 0, bytemuck::cast_slice(&rel));
        // Tree tiles.
        let want_t: BTreeSet<TileKey> = desired_tiles(cam.pos).into_iter().collect();
        let gone_t: Vec<TileKey> = tiles.keys().filter(|k| !want_t.contains(k)).copied().collect();
        let mut tiles_changed: Vec<u32> = Vec::new();
        for k in gone_t {
            let t = tiles.remove(&k).unwrap();
            free_tiles.push(t.slot);
            tile_trees_n[t.slot as usize] = 0;
            tile_trees_data[t.slot as usize].clear();
            q.write_buffer(&trees_buf, t.slot as u64 * PER_TILE as u64 * 32, bytemuck::cast_slice(&vec![[0.0f32; 8]; PER_TILE]));
            tiles_changed.push(t.slot);
        }
        for k in &want_t {
            if tiles.contains_key(k) {
                continue;
            }
            let slot = free_tiles.pop().expect("tile pool full");
            let (data, n) = tile_trees(*k);
            q.write_buffer(&trees_buf, slot as u64 * PER_TILE as u64 * 32, bytemuck::cast_slice(&data));
            let (cx, cy) = k.center();
            tiles.insert(*k, Tile { slot, lod: 99, center_z: height(cx, cy) });
            tile_trees_n[slot as usize] = n;
            tile_trees_data[slot as usize] = data;
        }
        let mut lod_arr = vec![3u32; MAX_TILES as usize];
        st.trees = 0;
        for (k, t) in tiles.iter_mut() {
            let l = tile_lod(*k, cam.pos, t.center_z);
            if l != t.lod {
                t.lod = l;
                tiles_changed.push(t.slot);
            }
            lod_arr[t.slot as usize] = l;
            if l < 3 {
                st.trees += tile_trees_n[t.slot as usize];
                st.trees_lod[l as usize] += tile_trees_n[t.slot as usize];
            }
        }
        st.tiles = tiles.len() as u32;
        q.write_buffer(&tile_lod_buf, 0, bytemuck::cast_slice(&lod_arr));
        // Grass disc (only when the camera is within 20 m of the ground).
        let grass_r = if agl < GRASS_RANGE { (GRASS_RANGE * GRASS_RANGE - agl * agl).sqrt() } else { 0.0 };
        let (rows, blades) = grass_rows(grass_r);
        st.blades = blades;
        let gcx = (cam.pos.x / BLADE_CELL_M).floor() as i64;
        let gcy = (cam.pos.y / BLADE_CELL_M).floor() as i64;
        let g_origin = DVec3::new(gcx as f64 * BLADE_CELL_M, gcy as f64 * BLADE_CELL_M, height(cam.pos.x, cam.pos.y));
        if blades > 0 {
            q.write_buffer(&rows_buf, 0, bytemuck::cast_slice(&rows));
        }
        let gp = GenParams {
            n_jobs: jobs.len() as u32,
            blade_count: blades,
            n_rows: rows.len() as u32,
            pad0: 0,
            grass_cell: [gcx as i32, gcy as i32, 0, 0],
            grass_info: [g_origin.z as f32, cam.time_s as f32, 0.0, 0.0],
        };
        q.write_buffer(&gen_ub, 0, bytemuck::bytes_of(&gp));
        // Rest-pose grass is regenerated only when the disc changes.
        let rest_now = (gcx, gcy, blades);
        let rest_regen = needs_rest && blades > 0 && rest_key != Some(rest_now);
        if rest_regen {
            let mut g2 = gp;
            g2.grass_info[1] = 0.0;
            q.write_buffer(&gen_ub_rest, 0, bytemuck::bytes_of(&g2));
            rest_key = Some(rest_now);
            rest_blades = blades;
        }
        st.cpu_gen_ms = t_gen.elapsed().as_secs_f64() * 1e3;

        // ---------------- frame uniforms
        let view = Mat4::look_to_rh(Vec3::ZERO, fwd.as_vec3(), Vec3::Z);
        let proj = Mat4::perspective_infinite_reverse_rh(FOV_Y_DEG.to_radians() as f32, W as f32 / H as f32, NEAR);
        let vp = proj * view;
        let t_a = Instant::now();
        // a-scroll: cascade extents from AGL quantized to powers of two with hysteresis, so they
        // change rarely; a change (or the first frame) forces a full redraw.
        let d_fixed = if args.arm == Arm::AScroll {
            let a = cam.agl().max(1.7);
            if !(scroll_dq > 0.0 && a <= scroll_dq && a > scroll_dq * 0.4) {
                scroll_dq = 2f64.powf(a.log2().ceil());
            }
            Some(scroll_dq)
        } else {
            None
        };
        let mut casc = fit_cascades(&cam, fwd, right, up, sun, args.arm == Arm::A1, d_fixed);
        let mut scroll_full = true;
        if args.arm == Arm::AScroll {
            if let Some((pu, pv, pr)) = scroll_prev {
                let same: bool = (0..2).all(|ci| pr[ci] == casc.r[ci]);
                if same {
                    scroll_full = false;
                    for ci in 0..2 {
                        if !casc.enabled[ci] {
                            continue;
                        }
                        let du = casc.cu[ci] - pu[ci];
                        let dv = casc.cv[ci] - pv[ci];
                        let texel = 2.0 * casc.r[ci] / SM_RES as f64;
                        // Band with the area of the exposed L-shape, at the leading u edge.
                        let w = du.abs() + dv.abs() + texel;
                        let cru = casc.cu[ci] - cam.pos.dot(su);
                        let r = casc.r[ci];
                        if du >= 0.0 {
                            casc.planes[ci][1] = [su.x as f32, su.y as f32, su.z as f32, (-(cru + r - w)) as f32];
                        } else {
                            casc.planes[ci][0] = [-su.x as f32, -su.y as f32, -su.z as f32, (cru - r + w) as f32];
                        }
                    }
                }
            }
            scroll_prev = Some((casc.cu, casc.cv, casc.r));
            st.scroll_full = scroll_full;
        }
        let a_cpu_fit = t_a.elapsed().as_secs_f64() * 1e3;
        let fu = FrameU {
            view_proj: mat(vp),
            inv_view_proj: mat(vp.inverse()),
            cam_scene: [cam.pos.x as f32, cam.pos.y as f32, cam.pos.z as f32, NEAR],
            cam_fwd: [fwd.x as f32, fwd.y as f32, fwd.z as f32, 0.0],
            sun: [sun.x as f32, sun.y as f32, sun.z as f32, tan_sun as f32],
            sun_u: [su.x as f32, su.y as f32, su.z as f32, CASTER_EXT as f32],
            sun_v: [sv.x as f32, sv.y as f32, sv.z as f32, if args.arm == Arm::A1 { 8.0 } else { 2.0 }],
            grass_rel: [(g_origin.x - cam.pos.x) as f32, (g_origin.y - cam.pos.y) as f32, (g_origin.z - cam.pos.z) as f32, cam.time_s as f32],
            res: [W, H, f, if args.arm == Arm::A1 { 160 } else { 40 }],
            params: [(FOV_Y_DEG.to_radians() / H as f64) as f32, 0.002, 1.5e-4, casc.far_max as f32],
            cascade: casc.u,
        };
        q.write_buffer(&frame_ub, 0, bytemuck::bytes_of(&fu));
        // Main-view page list and tree cull views.
        let cam_planes = camera_planes(fwd, right, up);
        let page_box = |k: &PageKey, p: &Page| {
            let (x0, y0) = k.origin_m();
            let s = k.size_m();
            (DVec3::new(x0, y0, p.zlo) - cam.pos, DVec3::new(x0 + s, y0 + s, p.zhi) - cam.pos)
        };
        let mk_args = |slot: u32| DrawArgs { index_count: page_idx.len() as u32, instance_count: 1, first_index: 0, base_vertex: (slot * PAGE_VERTS) as i32, first_instance: slot };
        let main_list: Vec<DrawArgs> =
            pages.iter().filter(|(k, p)| { let (lo, hi) = page_box(k, p); aabb_visible(&cam_planes, lo, hi) }).map(|(_, p)| mk_args(p.slot)).collect();
        q.write_buffer(&page_args, 0, bytemuck::cast_slice(&main_list));
        let mut views = [[[0.0f32; 4]; 6]; 3];
        views[0] = cam_planes;
        views[1] = casc.planes[0];
        views[2] = casc.planes[1];
        q.write_buffer(&cull_views, 0, bytemuck::cast_slice(&views));
        let cs = [cam.pos.x as f32, cam.pos.y as f32, cam.pos.z as f32, 0.0];
        q.write_buffer(&cull_p[0], 0, bytemuck::bytes_of(&CullParams { cam_scene: cs, first_view: 0, n_views: 1, n_slots: TREE_CAP, per_tile: PER_TILE as u32 }));
        let mut targs = [DrawArgs { index_count: 0, instance_count: 0, first_index: 0, base_vertex: 0, first_instance: 0 }; 9];
        for v in 0..3 {
            for l in 0..3 {
                let r = proto_ranges[l];
                targs[v * 3 + l] = DrawArgs { index_count: r.1, instance_count: 0, first_index: r.0, base_vertex: r.2, first_instance: ((v * 3 + l) as u32) * TREE_CAP };
            }
        }
        q.write_buffer(&tree_args, 0, bytemuck::cast_slice(&targs));

        // Arm A CPU: cascade page culling, args, light uniforms.
        let run_a = !args.arm.rt() || args.accuracy;
        let mut casc_counts = [0u32; 2];
        if run_a {
            let t_a = Instant::now();
            for ci in 0..2 {
                if !casc.enabled[ci] {
                    continue;
                }
                let list: Vec<DrawArgs> = pages
                    .iter()
                    .filter(|(k, p)| { let (lo, hi) = page_box(k, p); aabb_visible(&casc.planes[ci], lo, hi) })
                    .map(|(_, p)| mk_args(p.slot))
                    .collect();
                casc_counts[ci] = list.len() as u32;
                q.write_buffer(&page_args, (ci as u64 + 1) * MAX_PAGES as u64 * 20, bytemuck::cast_slice(&list));
                q.write_buffer(&light_ub[ci], 0, bytemuck::cast_slice(&casc.u[ci].light_vp));
            }
            q.write_buffer(&cull_p[1], 0, bytemuck::bytes_of(&CullParams { cam_scene: cs, first_view: 1, n_views: 2, n_slots: TREE_CAP, per_tile: PER_TILE as u32 }));
            st.cpu_a_ms = a_cpu_fit + t_a.elapsed().as_secs_f64() * 1e3;
        }
        st.pages_c = casc_counts;

        // ---------------- encode
        let mut enc = d.create_command_encoder(&Default::default());
        let ring = fi % RING;
        let qb = ring as u32 * NTS;
        let ts = |enc: &mut wgpu::CommandEncoder, i: u32| enc.write_timestamp(&qs, qb + i);
        ts(&mut enc, 0);
        {
            let mut p = enc.begin_compute_pass(&Default::default());
            p.set_pipeline(&busy_p);
            p.set_bind_group(0, &busy_bg, &[]);
            p.dispatch_workgroups(4096, 1, 1);
        }
        ts(&mut enc, 1);
        {
            let mut p = enc.begin_compute_pass(&Default::default());
            if !jobs.is_empty() {
                p.set_pipeline(&gen_pages_p);
                p.set_bind_group(0, &gen_pages_bg, &[]);
                p.dispatch_workgroups(jobs.len() as u32, 1, 1);
            }
            if blades > 0 {
                p.set_pipeline(&gen_grass_p);
                p.set_bind_group(0, &gen_grass_bg, &[]);
                p.dispatch_workgroups(blades.div_ceil(256), 1, 1);
                if rest_regen {
                    p.set_bind_group(0, &gen_grass_rest_bg, &[]);
                    p.dispatch_workgroups(blades.div_ceil(256), 1, 1);
                }
            }
            p.set_pipeline(&cull_pl);
            p.set_bind_group(0, &cull_bg[0], &[]);
            p.dispatch_workgroups(TREE_CAP.div_ceil(256), 1, 1);
        }
        ts(&mut enc, 2);
        {
            let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("gbuffer"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &normal_v,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.5, g: 0.5, b: 1.0, a: 0.0 }), store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth_v,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            p.set_bind_group(0, &r_bg0, &[]);
            p.set_bind_group(1, &r_bg1[0], &[]);
            p.set_pipeline(&g_terrain);
            p.set_vertex_buffer(0, page_pool.slice(..));
            p.set_index_buffer(page_ib.slice(..), wgpu::IndexFormat::Uint16);
            p.multi_draw_indexed_indirect(&page_args, 0, main_list.len() as u32);
            p.set_pipeline(&g_tree);
            p.set_vertex_buffer(0, proto_vb.slice(..));
            p.set_index_buffer(proto_ib.slice(..), wgpu::IndexFormat::Uint32);
            for l in 0..3u64 {
                p.draw_indexed_indirect(&tree_args, l * 20);
            }
            if blades > 0 {
                p.set_pipeline(&g_grass);
                p.set_vertex_buffer(0, grass_vb.slice(..));
                p.set_index_buffer(grass_ib.slice(..), wgpu::IndexFormat::Uint32);
                p.draw_indexed(0..blades * 15, 0, 0..1);
            }
        }
        ts(&mut enc, 3);

        // ---------------- arm A
        if run_a {
            {
                let mut p = enc.begin_compute_pass(&Default::default());
                p.set_pipeline(&cull_pl);
                p.set_bind_group(0, &cull_bg[1], &[]);
                p.dispatch_workgroups(TREE_CAP.div_ceil(256), 1, 1);
            }
            ts(&mut enc, 4);
            for ci in 0..2usize {
                {
                    let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("cascade"),
                        color_attachments: &[],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &sm_v[ci],
                            depth_ops: Some(wgpu::Operations { load: if scroll_full { wgpu::LoadOp::Clear(1.0) } else { wgpu::LoadOp::Load }, store: wgpu::StoreOp::Store }),
                            stencil_ops: None,
                        }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    if casc.enabled[ci] {
                        p.set_bind_group(0, &r_bg0, &[]);
                        p.set_bind_group(1, &r_bg1[ci], &[]);
                        p.set_pipeline(&s_terrain);
                        p.set_vertex_buffer(0, page_pool.slice(..));
                        p.set_index_buffer(page_ib.slice(..), wgpu::IndexFormat::Uint16);
                        p.multi_draw_indexed_indirect(&page_args, (ci as u64 + 1) * MAX_PAGES as u64 * 20, casc_counts[ci]);
                        p.set_pipeline(&s_tree);
                        p.set_vertex_buffer(0, proto_vb.slice(..));
                        p.set_index_buffer(proto_ib.slice(..), wgpu::IndexFormat::Uint32);
                        for l in 0..3u64 {
                            p.draw_indexed_indirect(&tree_args, ((ci as u64 + 1) * 3 + l) * 20);
                        }
                    }
                }
                ts(&mut enc, 5 + ci as u32);
            }
            {
                let mut p = enc.begin_compute_pass(&Default::default());
                p.set_pipeline(&eval_p);
                p.set_bind_group(0, &eval_bg, &[]);
                p.dispatch_workgroups(W.div_ceil(8), H.div_ceil(8), 1);
            }
        } else {
            for i in 4..7 {
                ts(&mut enc, i);
            }
        }
        ts(&mut enc, 7);

        // ---------------- arm B: maintenance, trace, filter
        if rt_needed {
            let t_b = Instant::now();
            let grass_posed_build = needs_posed_grass_as && blades > 0;
            let gsize = wgpu::BlasTriangleGeometrySizeDescriptor {
                vertex_format: wgpu::VertexFormat::Float32x3,
                vertex_count: blades.max(1) * 7,
                index_format: Some(wgpu::IndexFormat::Uint32),
                index_count: Some(blades.max(1) * 15),
                flags: wgpu::AccelerationStructureGeometryFlags::OPAQUE,
            };
            let rsize = wgpu::BlasTriangleGeometrySizeDescriptor {
                vertex_count: rest_blades.max(1) * 7,
                index_count: Some(rest_blades.max(1) * 15),
                ..gsize.clone()
            };
            let mut entries: Vec<wgpu::BlasBuildEntry> = Vec::new();
            for &slot in &new_page_slots {
                entries.push(wgpu::BlasBuildEntry {
                    blas: &page_blas[slot as usize],
                    geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                        size: &page_size_desc,
                        vertex_buffer: &page_pool,
                        first_vertex: slot * PAGE_VERTS,
                        vertex_stride: 12,
                        index_buffer: Some(&page_ib),
                        first_index: Some(0),
                        transform_buffer: None,
                        transform_buffer_offset: None,
                    }]),
                });
            }
            st.blas_tris_built = new_page_slots.len() as u64 * PAGE_TRIS as u64;
            if grass_posed_build {
                entries.push(wgpu::BlasBuildEntry {
                    blas: grass_blas.as_ref().unwrap(),
                    geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                        size: &gsize,
                        vertex_buffer: &grass_vb,
                        first_vertex: 0,
                        vertex_stride: 12,
                        index_buffer: Some(&grass_ib),
                        first_index: Some(0),
                        transform_buffer: None,
                        transform_buffer_offset: None,
                    }]),
                });
                st.blas_tris_built += blades as u64 * 5;
            }
            if rest_regen {
                entries.push(wgpu::BlasBuildEntry {
                    blas: grass_blas_rest.as_ref().unwrap(),
                    geometry: wgpu::BlasGeometries::TriangleGeometries(vec![wgpu::BlasTriangleGeometry {
                        size: &rsize,
                        vertex_buffer: &grass_vb_rest,
                        first_vertex: 0,
                        vertex_stride: 12,
                        index_buffer: Some(&grass_ib),
                        first_index: Some(0),
                        transform_buffer: None,
                        transform_buffer_offset: None,
                    }]),
                });
                st.blas_tris_built += rest_blades as u64 * 5;
            }
            st.blas_built = entries.len() as u32;
            if !entries.is_empty() {
                enc.build_acceleration_structures(entries.iter(), std::iter::empty::<&wgpu::Tlas>());
            }
            drop(entries);
            st.cpu_b_blas_ms = t_b.elapsed().as_secs_f64() * 1e3;
            ts(&mut enc, 8);
            // TLAS updates: static (only when pages, tiles or tile LODs changed) and grass (per frame).
            let t_t = Instant::now();
            let static_changed = !new_page_slots.is_empty() || !removed_page_slots.is_empty() || !tiles_changed.is_empty() || fi == 0;
            let mut tl: Vec<&wgpu::Tlas> = Vec::new();
            if static_changed {
                for &s in &removed_page_slots {
                    tlas_s[s as usize] = None;
                }
                for (k, p) in &pages {
                    if new_page_slots.contains(&p.slot) || fi == 0 {
                        let (x0, y0) = k.origin_m();
                        tlas_s[p.slot as usize] =
                            Some(wgpu::TlasInstance::new(&page_blas[p.slot as usize], [1.0, 0.0, 0.0, x0 as f32, 0.0, 1.0, 0.0, y0 as f32, 0.0, 0.0, 1.0, 0.0], 0, 0xff, 0, wgpu::AccelerationStructureInstanceFlags::empty()));
                    }
                }
                let mut changed: Vec<u32> = tiles_changed.clone();
                changed.sort();
                changed.dedup();
                for slot in changed {
                    let lod = lod_arr[slot as usize];
                    let data = &tile_trees_data[slot as usize];
                    for i in 0..PER_TILE {
                        let idx = (MAX_PAGES + slot * PER_TILE as u32) as usize + i;
                        let t = data.get(i).copied().unwrap_or([0.0; 8]);
                        tlas_s[idx] = if lod < 3 && t[3] > 0.0 {
                            let (c, s, h) = (t[4] * t[3], t[5] * t[3], t[3]);
                            Some(wgpu::TlasInstance::new(&proto_blas[lod as usize], [c, -s, 0.0, t[0], s, c, 0.0, t[1], 0.0, 0.0, h, t[2]], 0, 0xff, 0, wgpu::AccelerationStructureInstanceFlags::empty()))
                        } else {
                            None
                        };
                    }
                }
                tl.push(&tlas_s);
                st.tlas_rebuilt = true;
            }
            st.tlas_instances = st.pages + st.trees;
            let gt = [g_origin.x as f32, g_origin.y as f32, g_origin.z as f32];
            if grass_posed_build {
                tlas_g[0] = Some(wgpu::TlasInstance::new(grass_blas.as_ref().unwrap(), [1.0, 0.0, 0.0, gt[0], 0.0, 1.0, 0.0, gt[1], 0.0, 0.0, 1.0, gt[2]], 0, 0xff, 0, wgpu::AccelerationStructureInstanceFlags::empty()));
                tl.push(&tlas_g);
            }
            if rest_regen {
                tlas_g_rest[0] = Some(wgpu::TlasInstance::new(grass_blas_rest.as_ref().unwrap(), [1.0, 0.0, 0.0, gt[0], 0.0, 1.0, 0.0, gt[1], 0.0, 0.0, 1.0, gt[2]], 0, 0xff, 0, wgpu::AccelerationStructureInstanceFlags::empty()));
                tl.push(&tlas_g_rest);
            }
            if !tl.is_empty() {
                enc.build_acceleration_structures(std::iter::empty(), tl.into_iter());
            }
            st.cpu_b_tlas_ms = t_t.elapsed().as_secs_f64() * 1e3;
            ts(&mut enc, 9);
            // Trace and filter per variant (one variant in timing runs).
            for (vi, v) in variants.iter().enumerate() {
                let (rw, rh) = if v.half { (W.div_ceil(2), H.div_ceil(2)) } else { (W, H) };
                let grass_on = match v.grass {
                    GrassSrc::Posed => blades > 0,
                    GrassSrc::Rest => rest_blades > 0 && blades > 0,
                    GrassSrc::Off => false,
                };
                let rp = RtParams { spp: v.spp, half: v.half as u32, grass: grass_on as u32, contact: v.contact as u32, raw_w: rw, raw_h: rh, grass_tmax: 5.0, pad: 0 };
                q.write_buffer(&v.params, 0, bytemuck::bytes_of(&rp));
                let gtl = if v.grass == GrassSrc::Rest { &tlas_g_rest } else { &tlas_g };
                let tbg = bg(d, &trace_p.get_bind_group_layout(0), &[
                    (0, frame_ub.as_entire_binding()),
                    (1, wgpu::BindingResource::TextureView(&depth_v)),
                    (2, wgpu::BindingResource::TextureView(&normal_v)),
                    (3, tlas_s.as_binding()),
                    (4, gtl.as_binding()),
                    (5, v.raw.as_entire_binding()),
                    (6, v.params.as_entire_binding()),
                ]);
                {
                    let mut p = enc.begin_compute_pass(&Default::default());
                    p.set_pipeline(&trace_p);
                    p.set_bind_group(0, &tbg, &[]);
                    p.dispatch_workgroups(rw.div_ceil(8), rh.div_ceil(8), 1);
                }
                if vi == 0 {
                    ts(&mut enc, 10);
                }
                if v.spp == 1 {
                    let fbg = bg(d, &filter_p.get_bind_group_layout(0), &[
                        (0, frame_ub.as_entire_binding()),
                        (1, wgpu::BindingResource::TextureView(&depth_v)),
                        (2, wgpu::BindingResource::TextureView(&normal_v)),
                        (5, v.raw.as_entire_binding()),
                        (6, v.params.as_entire_binding()),
                        (7, v.out.as_entire_binding()),
                    ]);
                    let mut p = enc.begin_compute_pass(&Default::default());
                    p.set_pipeline(&filter_p);
                    p.set_bind_group(0, &fbg, &[]);
                    p.dispatch_workgroups(W.div_ceil(8), H.div_ceil(8), 1);
                }
                if vi == 0 {
                    ts(&mut enc, 11);
                }
            }
            if variants.is_empty() {
                ts(&mut enc, 10);
                ts(&mut enc, 11);
            }
        } else {
            for i in 8..12 {
                ts(&mut enc, i);
            }
        }
        enc.resolve_query_set(&qs, qb..qb + NTS, &ts_resolve, ring as u64 * 256);
        enc.copy_buffer_to_buffer(&ts_resolve, ring as u64 * 256, &ts_read[ring], 0, 8 * NTS as u64);

        // Accuracy readbacks.
        let mut sm_dump: Option<wgpu::Buffer> = None;
        let mut args_dump: Option<wgpu::Buffer> = None;
        let acc_bufs = if args.accuracy {
            let mut list: Vec<(&str, &wgpu::Buffer, u64)> = vec![(if args.arm == Arm::A1 { "a1" } else { "a" }, &out_a, npx * 4)];
            for v in &variants {
                if v.spp == 1 {
                    list.push((v.name, &v.out, npx * 4));
                } else {
                    list.push((v.name, &v.raw, npx * 8));
                }
            }
            let rbs: Vec<(String, wgpu::Buffer, u64)> = list
                .iter()
                .map(|(n, b, s)| {
                    let rb = buf(d, "rb", *s, BU::MAP_READ | BU::COPY_DST);
                    enc.copy_buffer_to_buffer(b, 0, &rb, 0, *s);
                    (n.to_string(), rb, *s)
                })
                .collect();
            let dep = buf(d, "rb depth", npx * 4, BU::MAP_READ | BU::COPY_DST);
            let nor = buf(d, "rb normal", npx * 4, BU::MAP_READ | BU::COPY_DST);
            for (t, b) in [(&depth, &dep), (&normal, &nor)] {
                enc.copy_texture_to_buffer(
                    wgpu::TexelCopyTextureInfo { texture: t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                    wgpu::TexelCopyBufferInfo { buffer: b, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * 4), rows_per_image: Some(H) } },
                    wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
                );
            }
            // Debug: S11_DUMP_SM=1 writes cascade 0 depth as a PNG per accuracy frame.
            if std::env::var_os("S11_DUMP_SM").is_some() {
                let smb = buf(d, "rb sm", SM_RES as u64 * SM_RES as u64 * 4, BU::MAP_READ | BU::COPY_DST);
                enc.copy_texture_to_buffer(
                    wgpu::TexelCopyTextureInfo { texture: &sm[0], mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                    wgpu::TexelCopyBufferInfo { buffer: &smb, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(SM_RES * 4), rows_per_image: Some(SM_RES) } },
                    wgpu::Extent3d { width: SM_RES, height: SM_RES, depth_or_array_layers: 1 },
                );
                let ab = buf(d, "rb args", 9 * 20, BU::MAP_READ | BU::COPY_DST);
                enc.copy_buffer_to_buffer(&tree_args, 0, &ab, 0, 9 * 20);
                sm_dump = Some(smb);
                args_dump = Some(ab);
            }
            Some((rbs, dep, nor))
        } else {
            None
        };
        let t_sub = Instant::now();
        q.submit([enc.finish()]);
        let _ = t_sub;
        ts_read[ring].slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        st.cpu_frame_ms = t_frame.elapsed().as_secs_f64() * 1e3;
        pending[ring] = Some(st);

        // Collect the frame RING-1 frames back (waits only on that frame).
        let collect = |slot: usize, pending: &mut Vec<Option<FrameStats>>, out: &mut Vec<FrameStats>, file: &mut std::fs::File| {
            if let Some(mut s) = pending[slot].take() {
                let _ = d.poll(wgpu::PollType::wait_indefinitely());
                let data = ts_read[slot].slice(..).get_mapped_range().expect("map").to_vec();
                ts_read[slot].unmap();
                let t: &[u64] = bytemuck::cast_slice(&data);
                s.gpu = (1..NTS as usize).map(|i| (t[i].wrapping_sub(t[i - 1])) as f64 * ts_period).collect();
                let j = serde_json::json!({
                    "frame": s.frame, "segment": s.segment, "agl": s.agl,
                    "cpu_frame_ms": s.cpu_frame_ms, "cpu_gen_ms": s.cpu_gen_ms, "cpu_a_ms": s.cpu_a_ms,
                    "cpu_b_blas_ms": s.cpu_b_blas_ms, "cpu_b_tlas_ms": s.cpu_b_tlas_ms,
                    "scroll_full": s.scroll_full, "new_pages": s.new_pages, "pages": s.pages, "tiles": s.tiles, "trees": s.trees, "blades": s.blades,
                    "blas_built": s.blas_built, "blas_tris_built": s.blas_tris_built, "tlas_rebuilt": s.tlas_rebuilt, "tlas_instances": s.tlas_instances,
                    "pages_c": s.pages_c,
                    "gpu": {"ballast": s.gpu[0], "gen": s.gpu[1], "gbuffer": s.gpu[2], "a_cull": s.gpu[3], "a_c0": s.gpu[4], "a_c1": s.gpu[5], "a_eval": s.gpu[6],
                            "b_blas": s.gpu[7], "b_tlas": s.gpu[8], "b_trace": s.gpu[9], "b_filter": s.gpu[10]},
                });
                writeln!(file, "{j}").unwrap();
                out.push(s);
            }
        };
        if let Some(ab) = args_dump.take() {
            ab.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            let _ = d.poll(wgpu::PollType::wait_indefinitely());
            let a: Vec<u32> = bytemuck::cast_slice(&ab.slice(..).get_mapped_range().expect("map")).to_vec();
            eprintln!("tree instance counts (view x lod): {:?}", a.chunks(5).map(|c| c[1]).collect::<Vec<_>>());
        }
        if let Some(smb) = sm_dump.take() {
            smb.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            let _ = d.poll(wgpu::PollType::wait_indefinitely());
            let z: Vec<f32> = bytemuck::cast_slice(&smb.slice(..).get_mapped_range().expect("map")).to_vec();
            std::fs::write(args.out.join(format!("f{f:04}-sm0.f32")), bytemuck::cast_slice::<f32, u8>(&z)).unwrap();
            let lo = z.iter().copied().fold(1.0f32, f32::min);
            let img = image::GrayImage::from_fn(SM_RES, SM_RES, |x, y| {
                let v = z[(y * SM_RES + x) as usize];
                image::Luma([if v >= 1.0 { 255 } else { (((v - lo) / (1.0 - lo).max(1e-6)).sqrt() * 250.0) as u8 }])
            });
            image::imageops::resize(&img, 1024, 1024, image::imageops::FilterType::Triangle).save(args.out.join(format!("f{f:04}-sm0.png"))).unwrap();
        }
        if let Some((rbs, dep, nor)) = acc_bufs {
            // Accuracy frames are blocking.
            for (_, b, _) in &rbs {
                b.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            }
            dep.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            nor.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
            let _ = d.poll(wgpu::PollType::wait_indefinitely());
            let depth_px: Vec<f32> = bytemuck::cast_slice(&dep.slice(..).get_mapped_range().expect("map")).to_vec();
            let nor_px: Vec<u32> = bytemuck::cast_slice(&nor.slice(..).get_mapped_range().expect("map")).to_vec();
            let mut names = Vec::new();
            let mut vals: Vec<Vec<f32>> = Vec::new();
            let mut gt: Vec<f32> = Vec::new();
            for (n, b, _) in &rbs {
                let raw: Vec<f32> = bytemuck::cast_slice(&b.slice(..).get_mapped_range().expect("map")).to_vec();
                if n == "gt" {
                    gt = raw.chunks(2).map(|c| c[0]).collect();
                } else {
                    names.push(n.clone());
                    vals.push(raw);
                }
            }
            let recv: Vec<bool> = depth_px.iter().map(|&z| z > 0.0).collect();
            // Receivers beyond the mid segment (vd > far_max) are 1 in every arm and in the reference.
            let nrecv = recv.iter().filter(|&&r| r).count().max(1) as f64;
            let mut rec = serde_json::json!({"frame": f, "segment": cam.segment, "agl": agl, "receivers": nrecv,
                "pen_frac": gt.iter().zip(&recv).filter(|(v, r)| **r && **v > 0.05 && **v < 0.95).count() as f64 / nrecv,
                "shadow_frac": gt.iter().zip(&recv).filter(|(v, r)| **r && **v <= 0.05).count() as f64 / nrecv,
                "mean_v_gt": gt.iter().zip(&recv).filter(|(_, r)| **r).map(|(v, _)| *v as f64).sum::<f64>() / nrecv});
            for (n, v) in names.iter().zip(&vals) {
                let (mut bad, mut abs, mut bad_pen, mut npen, mut bad_out) = (0usize, 0.0f64, 0usize, 0usize, 0usize);
                for i in 0..v.len() {
                    if !recv[i] {
                        continue;
                    }
                    let e = (v[i] - gt[i]).abs();
                    abs += e as f64;
                    let pen = gt[i] > 0.05 && gt[i] < 0.95;
                    if pen {
                        npen += 1;
                    }
                    if e > 0.1 {
                        bad += 1;
                        if pen {
                            bad_pen += 1;
                        } else {
                            bad_out += 1;
                        }
                    }
                }
                // Footprint-level error: the reference is one receiver point per pixel, so it aliases
                // sub-pixel foliage and penalizes any spatial filter. Compare 4 x 4 block means over
                // receivers (blocks with at least 8 receivers) as well.
                let (mut bb, mut nb) = (0usize, 0usize);
                for by in 0..(H / 4) as usize {
                    for bx in 0..(W / 4) as usize {
                        let (mut sv, mut sg, mut k) = (0.0f64, 0.0f64, 0usize);
                        for y in 0..4 {
                            for x in 0..4 {
                                let i = (by * 4 + y) * W as usize + bx * 4 + x;
                                if recv[i] {
                                    sv += v[i] as f64;
                                    sg += gt[i] as f64;
                                    k += 1;
                                }
                            }
                        }
                        if k >= 8 {
                            nb += 1;
                            if ((sv - sg) / k as f64).abs() > 0.1 {
                                bb += 1;
                            }
                        }
                    }
                }
                rec[n.as_str()] = serde_json::json!({
                    "sun_vis_err": bad as f64 / nrecv, "mae": abs / nrecv,
                    "sun_vis_err_4x4": bb as f64 / nb.max(1) as f64,
                    "mean_v": v.iter().zip(&recv).filter(|(_, r)| **r).map(|(x, _)| *x as f64).sum::<f64>() / nrecv,
                    "err_in_penumbra": bad_pen as f64 / npen.max(1) as f64, "err_outside_penumbra": bad_out as f64 / (nrecv - npen as f64).max(1.0),
                });
            }
            if let Some((pf, pgt, pvals, precv)) = &prev_acc {
                if *pf + 1 == f {
                    let flick = |a: &[f32], b: &[f32]| -> f64 {
                        let mut s = 0.0;
                        let mut n = 0usize;
                        for i in 0..a.len() {
                            if recv[i] && precv[i] {
                                s += (a[i] - b[i]).abs() as f64;
                                n += 1;
                            }
                        }
                        s / n.max(1) as f64
                    };
                    let g = flick(&gt, pgt);
                    rec["gt_temporal_mad"] = serde_json::json!(g);
                    for (k, n) in names.iter().enumerate() {
                        rec[n.as_str()]["flicker"] = serde_json::json!(flick(&vals[k], &pvals[k]) - g);
                    }
                }
            }
            writeln!(acc_out.as_mut().unwrap(), "{rec}").unwrap();
            eprintln!("acc {rec}");
            if args.images {
                save_images(&args.out, f, &depth_px, &nor_px, &names, &vals, &gt, sun);
            }
            prev_acc = Some((f, gt, vals, recv));
            for (_, b, _) in &rbs {
                b.unmap();
            }
            dep.unmap();
            nor.unmap();
            // Drain every pending timing slot (we just waited for the GPU anyway).
            for s in 0..RING {
                collect(s, &mut pending, &mut all_stats, &mut stats_out);
            }
        } else {
            let old = (fi + 1) % RING;
            collect(old, &mut pending, &mut all_stats, &mut stats_out);
        }
        if fi % 100 == 0 {
            if let Some(m) = process_vram_mib() {
                vram_peak = vram_peak.max(m);
            }
            eprintln!("frame {f} ({}) agl {agl:.1} pages {} trees {} blades {} t {:.1}s", cam.segment, st_pages(&pages), all_stats.last().map(|s| s.trees).unwrap_or(0), blades, t_run.elapsed().as_secs_f64());
        }
    }
    let _ = d.poll(wgpu::PollType::wait_indefinitely());
    for s in 0..RING {
        if let Some(mut st) = pending[s].take() {
            let data = ts_read[s].slice(..).get_mapped_range().expect("map").to_vec();
            ts_read[s].unmap();
            let t: &[u64] = bytemuck::cast_slice(&data);
            st.gpu = (1..NTS as usize).map(|i| (t[i].wrapping_sub(t[i - 1])) as f64 * ts_period).collect();
            all_stats.push(st);
        }
    }
    warm_stop.store(true, std::sync::atomic::Ordering::Relaxed);
    warm.join().unwrap();
    let clocks = sampler.finish();
    if let Some(m) = process_vram_mib() {
        vram_peak = vram_peak.max(m);
    }
    let errs = gpu.errors.lock().unwrap().clone();
    summarize(&args, &all_stats, &clocks, vram_peak, mem, &errs, &gpu.adapter_info);
}

fn st_pages(p: &BTreeMap<PageKey, Page>) -> usize {
    p.len()
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let i = ((p / 100.0) * (v.len() - 1) as f64).round() as usize;
    v[i]
}

fn summarize(args: &Args, stats: &[FrameStats], clocks: &[(String, f64, f64)], vram_peak: f64, mem: serde_json::Value, errs: &[String], info: &wgpu::AdapterInfo) {
    let p0 = clocks.iter().filter(|c| c.0 == "P0").count();
    let mut clk: Vec<f64> = clocks.iter().map(|c| c.1).collect();
    let load = std::fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let mut segs = serde_json::Map::new();
    for seg in ["landing", "grass-sun", "grass-away", "stress"] {
        let s: Vec<&FrameStats> = stats.iter().filter(|s| s.segment == seg).collect();
        if s.is_empty() {
            continue;
        }
        let col = |f: &dyn Fn(&FrameStats) -> f64| -> serde_json::Value {
            let mut v: Vec<f64> = s.iter().map(|x| f(x)).collect();
            serde_json::json!({"p50": pct(&mut v, 50.0), "p99": pct(&mut v, 99.0), "max": pct(&mut v, 100.0)})
        };
        let a_total = |x: &FrameStats| x.gpu[3] + x.gpu[4] + x.gpu[5] + x.gpu[6];
        let b_total = |x: &FrameStats| x.gpu[7] + x.gpu[8] + x.gpu[9] + x.gpu[10];
        segs.insert(
            seg.to_string(),
            serde_json::json!({
                "frames": s.len(),
                "gpu_sun_total": if !args.arm.rt() { col(&a_total) } else { col(&b_total) },
                "a_cull": col(&|x| x.gpu[3]), "a_c0": col(&|x| x.gpu[4]), "a_c1": col(&|x| x.gpu[5]), "a_eval": col(&|x| x.gpu[6]),
                "b_blas": col(&|x| x.gpu[7]), "b_tlas": col(&|x| x.gpu[8]), "b_trace": col(&|x| x.gpu[9]), "b_filter": col(&|x| x.gpu[10]),
                "gbuffer": col(&|x| x.gpu[2]), "gen": col(&|x| x.gpu[1]), "ballast": col(&|x| x.gpu[0]),
                "cpu_sun": if !args.arm.rt() { col(&|x| x.cpu_a_ms) } else { col(&|x| x.cpu_b_blas_ms + x.cpu_b_tlas_ms) },
                "cpu_b_tlas": col(&|x| x.cpu_b_tlas_ms), "cpu_b_blas": col(&|x| x.cpu_b_blas_ms),
                "cpu_frame": col(&|x| x.cpu_frame_ms), "cpu_gen": col(&|x| x.cpu_gen_ms),
                "tlas_rebuild_frac": s.iter().filter(|x| x.tlas_rebuilt).count() as f64 / s.len() as f64,
                "blas_tris_built": col(&|x| x.blas_tris_built as f64), "new_pages": col(&|x| x.new_pages as f64),
                "pages": col(&|x| x.pages as f64), "trees": col(&|x| x.trees as f64), "blades": col(&|x| x.blades as f64),
                "tlas_instances": col(&|x| x.tlas_instances as f64),
                "scroll_full_frames": s.iter().filter(|x| x.scroll_full).count(),
                "trees_lod0": col(&|x| x.trees_lod[0] as f64), "trees_lod1": col(&|x| x.trees_lod[1] as f64), "trees_lod2": col(&|x| x.trees_lod[2] as f64),
                "as_bytes_resident_mb": col(&|x| {
                    let m = &mem;
                    let page = m["page_blas_bytes"].as_f64().unwrap();
                    let grass = if x.blades > 0 && args.arm != Arm::BNoGrass { m["grass_blas_bytes_max"].as_f64().unwrap() * x.blades as f64 / (m["grass_tris_max"].as_f64().unwrap() / 5.0) } else { 0.0 };
                    let protos: f64 = m["proto_blas_bytes"].as_array().unwrap().iter().map(|v| v.as_f64().unwrap()).sum();
                    (x.pages as f64 * page + grass + protos + m["tlas_bytes"].as_f64().unwrap() + m["tlas_instance_buffer_bytes"].as_f64().unwrap()) / 1048576.0
                }),
                "as_bytes_tile_baked_trees_mb": col(&|x| {
                    let b = mem["tile_baked_bytes_per_tree"].as_array().unwrap();
                    (0..3).map(|l| x.trees_lod[l] as f64 * b[l].as_f64().unwrap()).sum::<f64>() / 1048576.0
                }), "pages_c0": col(&|x| x.pages_c[0] as f64), "pages_c1": col(&|x| x.pages_c[1] as f64),
            }),
        );
    }
    let sum = serde_json::json!({
        "arm": if args.accuracy { "accuracy" } else { args.arm.name() }, "quick": args.quick, "frames": stats.len(),
        "adapter": info.name, "driver": info.driver_info,
        "clock": {"samples": clocks.len(), "p0_samples": p0, "gr_mhz_p50": pct(&mut clk.clone(), 50.0), "gr_mhz_min": pct(&mut clk, 0.0)},
        "loadavg_end": load.trim(), "vram_process_peak_mib": vram_peak, "as_memory": mem, "wgpu_errors": errs.len(), "first_errors": errs.iter().take(5).collect::<Vec<_>>(),
        "segments": segs,
    });
    let name = if args.accuracy { "summary-accuracy.json".to_string() } else { format!("summary-{}.json", args.arm.name()) };
    std::fs::write(args.out.join(name), serde_json::to_string_pretty(&sum).unwrap()).unwrap();
    println!("{}", serde_json::to_string_pretty(&sum).unwrap());
}

fn srgb(x: f32) -> u8 {
    let c = x.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}

fn save_images(out: &std::path::Path, f: u32, depth: &[f32], nor: &[u32], names: &[String], vals: &[Vec<f32>], gt: &[f32], sun: DVec3) {
    let sunf = sun.as_vec3();
    let decode = |p: u32| -> (Vec3, u32) {
        let x = (p & 1023) as f32 / 1023.0;
        let y = ((p >> 10) & 1023) as f32 / 1023.0;
        let z = ((p >> 20) & 1023) as f32 / 1023.0;
        (Vec3::new(x, y, z) * 2.0 - 1.0, p >> 30)
    };
    let shade = |v: &[f32]| -> image::RgbImage {
        let mut img = image::RgbImage::new(W, H);
        for i in 0..(W * H) as usize {
            let px = if depth[i] <= 0.0 {
                [srgb(0.45), srgb(0.62), srgb(0.85)]
            } else {
                let (n, m) = decode(nor[i]);
                let alb = match m {
                    0 => Vec3::new(0.30, 0.27, 0.20),
                    1 => Vec3::new(0.08, 0.16, 0.07),
                    _ => Vec3::new(0.20, 0.32, 0.10),
                };
                let ndl = if m == 0 { n.normalize().dot(sunf).max(0.0) } else { n.normalize().dot(sunf).abs() * 0.8 + 0.1 };
                let c = alb * (0.18 + 1.6 * v[i] * ndl);
                [srgb(c.x), srgb(c.y), srgb(c.z)]
            };
            img.put_pixel(i as u32 % W, i as u32 / W, image::Rgb(px));
        }
        img
    };
    let small = |img: &image::RgbImage| image::imageops::resize(img, W / 2, H / 2, image::imageops::FilterType::Triangle);
    small(&shade(gt)).save(out.join(format!("f{f:04}-gt.jpg"))).unwrap();
    if std::env::var_os("S11_DUMP_SM").is_some() {
        let vimg = |v: &[f32]| image::GrayImage::from_fn(W, H, |x, y| image::Luma([(v[(y * W + x) as usize].clamp(0.0, 1.0) * 255.0) as u8]));
        vimg(gt).save(out.join(format!("f{f:04}-gt-v.png"))).unwrap();
        for (n, v) in names.iter().zip(vals) {
            vimg(v).save(out.join(format!("f{f:04}-{n}-v.png"))).unwrap();
        }
    }
    for (n, v) in names.iter().zip(vals) {
        small(&shade(v)).save(out.join(format!("f{f:04}-{n}.jpg"))).unwrap();
        let mut e = image::RgbImage::new(W, H);
        for i in 0..(W * H) as usize {
            let d = v[i] - gt[i];
            let px = if depth[i] <= 0.0 {
                [40, 40, 40]
            } else if d.abs() <= 0.1 {
                let g = (60.0 + 120.0 * gt[i]) as u8;
                [g, g, g]
            } else if d > 0.0 {
                [255, (255.0 * (1.0 - d)) as u8, 0] // too bright (light leak): orange to red
            } else {
                [0, (255.0 * (1.0 + d)) as u8, 255] // too dark: cyan to blue
            };
            e.put_pixel(i as u32 % W, i as u32 / W, image::Rgb(px));
        }
        small(&e).save(out.join(format!("f{f:04}-{n}-err.png"))).unwrap();
    }
}

#[cfg(test)]
mod shader_tests {
    use super::*;

    fn check(name: &str, parts: &[&str]) {
        let src = parts.concat();
        let m = naga::front::wgsl::parse_str(&src).unwrap_or_else(|e| panic!("{name}: {}", e.emit_to_string(&src)));
        naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&m)
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
    }

    #[test]
    fn all_shaders_parse_and_validate() {
        check("gen", &[COMMON, include_str!("shaders/gen.wgsl")]);
        check("cull", &[include_str!("shaders/cull.wgsl")]);
        check("busy", &[include_str!("shaders/busy.wgsl")]);
        check("eval_a", &[COMMON, FRAME, include_str!("shaders/sun_raster.wgsl")]);
        check("rt", &[RT, COMMON, FRAME]);
        check("raster", &[COMMON, FRAME, include_str!("shaders/raster.wgsl")]);
    }
}
