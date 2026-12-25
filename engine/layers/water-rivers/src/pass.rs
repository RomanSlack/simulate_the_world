//! `water.rivers` (water-rivers-0004): river pixels over `color.hdr`, a full-screen raster
//! draw and optional instanced ballistic sheets before water-lakes' `water.surface` and `atmosphere.composite`
//! (shaders/rivers.slang). Reads `vis.depth`, `light.sun_vis` and the atmosphere consumer set.
//! Temporary own pass: the same `river_at` module and set-2 buffers ([`RiverBuffers`]) are
//! what `water.surface` will bind when the river branch moves into it (ADR 0033 review notes).

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3};
use stw_render_core::{
    ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets,
    ResourceId, vis::VIS_DEPTH,
};

use crate::Rivers;

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/rivers.spv"));
pub const PROBE_SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/river_probe.spv"));
/// Ground and creek stones as drawn, before any plant.
const GROUND_DEPTH: ResourceId = ResourceId::Shared("terrain.depth");
/// Sun left by stones and plants (the app's surface resolve writes it).
const LOCAL_SUN: ResourceId = ResourceId::Shared("light.local_sun");
pub const PASS_NAME: &str = "water.rivers";
pub const COLOR_HDR: ResourceId = ResourceId::Shared("color.hdr");
pub const LIGHT_SUN_VIS: ResourceId = ResourceId::Transient("light.sun_vis");
/// Body row of rivers in the shared body table (`WaterBody.kind` 5): the last row
/// (water-lakes MAX_BODIES - 1), so lake, pond and marsh ids grow from the bottom.
pub const RIVER_BODY_ROW: u32 = 31;
/// Late-June Big Cottonwood Creek optics (water-rivers-0010, docs/research/creek-surface-optics.md):
/// turbidity median 3.3 NTU (Water Quality Portal, Utah DWQ canyon sites, May and June, n 89)
/// gives Kd 0.68 / 0.43 / 0.84 per m and below-surface rrs 0.012 / 0.023 / 0.009 per sr at
/// 650 / 550 / 450 nm (CDOM, particle scattering and bb / b UNVERIFIED). As engine R, G, B in
/// water-lakes' convention: above-surface Rrs = 0.52 rrs / (1 - 1.7 rrs) (Lee et al. 2002) and
/// k = a + bb = Kd x mu0 (0.87, Kirk 1984).
pub const CREEK_RRS: [f32; 3] = [0.006_37, 0.012_45, 0.004_75];
pub const CREEK_K: [f32; 3] = [0.592, 0.374, 0.731];
pub const N_WATER: f32 = 1.333;
/// Whitewater onset: energy dissipation rate g S U (W/kg) where gas exchange turns
/// bubble-mediated (Ulseth et al. 2019; value UNVERIFIED against the full text).
pub const FOAM_ONSET: f32 = 0.02;

/// `RiverFrame` in shaders/river_surface.slang.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct RiverFrameGpu {
    pub cam_minus_anchor: [f32; 4],
    pub east: [f32; 4],
    pub north: [f32; 4],
    pub grid: [f32; 4],
    pub misc: [f32; 4],
}

impl RiverFrameGpu {
    pub fn new(rivers: &Rivers, camera_ecef: DVec3, time_s: f64) -> Self {
        let (anchor, east, north) = rivers.plane_frame();
        let d = camera_ecef - anchor;
        RiverFrameGpu {
            cam_minus_anchor: [
                d.x as f32,
                d.y as f32,
                d.z as f32,
                time_s.rem_euclid(2048.0) as f32,
            ],
            east: [
                east.x as f32,
                east.y as f32,
                east.z as f32,
                rivers.cell_m as f32,
            ],
            north: [
                north.x as f32,
                north.y as f32,
                north.z as f32,
                rivers.pad_m as f32,
            ],
            grid: [
                rivers.e0 as f32,
                rivers.n0 as f32,
                rivers.cols as f32,
                rivers.rows as f32,
            ],
            misc: [RIVER_BODY_ROW as f32, 0.0, 0.0, 0.0],
        }
    }
}

/// The set-2 resources of `river_surface.slang`: frame uniform, segments, cell grid.
pub struct RiverBuffers {
    pub frame: wgpu::Buffer,
    pub layout: wgpu::BindGroupLayout,
    pub bind: wgpu::BindGroup,
}

// A 64 m cell includes a 32 m apron for distant pixels. Precede each short
// list by 8 row and 8 column masks. Their intersection culls to 8 m. This
// is an upload-time index only. Keep the original list and order for far
// queries, crowded cells and the independent coverage probe.
fn near_lists(rivers: &Rivers) -> (Vec<u32>, Vec<u32>) {
    let mut starts = Vec::with_capacity(rivers.cell_start.len());
    let mut items = Vec::with_capacity(rivers.cell_items.len() * 3);
    let step = 8.0 / rivers.cell_m;
    for (k, span) in rivers.cell_start.windows(2).enumerate() {
        starts.push(items.len() as u32);
        let ids = &rivers.cell_items[span[0] as usize..span[1] as usize];
        if ids.is_empty() {
            continue;
        }
        let mut masks = [0u32; 16];
        if ids.len() <= 32 {
            let x0 = rivers.e0 + (k % rivers.cols) as f64 * rivers.cell_m;
            let y0 = rivers.n0 + (k / rivers.cols) as f64 * rivers.cell_m;
            // A 0.5 m footprint reaches at most sqrt(2)/4 m past the
            // capsule. Preserve the second nearest up to 0.15 more radii
            // away as well. Leave 5 cm for f32 projection and indexing.
            let min_r = ids.iter().map(|&i| rivers.segments[i as usize].half_width()).fold(f32::MAX, f32::min);
            let scale = 1.15 + std::f64::consts::FRAC_1_SQRT_2 * 0.5 / min_r as f64;
            for (bit, &id) in ids.iter().enumerate() {
                let seg = rivers.segments[id as usize];
                let [x, y, u, v] = seg.a.map(f64::from);
                let pad = seg.half_width() as f64 * scale + 0.05;
                let range = |a: f64, b: f64, origin: f64| {
                    let lo = ((a.min(b) - pad - origin) * step).floor().clamp(0.0, 8.0) as usize;
                    let hi = ((a.max(b) + pad - origin) * step).ceil().clamp(0.0, 8.0) as usize;
                    lo..hi
                };
                for col in range(x, u, x0) {
                    masks[col] |= 1 << bit;
                }
                for row in range(y, v, y0) {
                    masks[8 + row] |= 1 << bit;
                }
            }
        }
        items.extend(masks);
        items.extend_from_slice(ids);
    }
    starts.push(items.len() as u32);
    (starts, items)
}

// Integrate downstream travel time once on upload. The v2 bake stores
// downstream-ordered chains. A change of section velocity should stretch
// advected material, not reset the animation at each reach boundary.
// Pack fixed point seconds in the spare bits above the three-bit bed code.
// This leaves the bake, probe inputs and segment bandwidth unchanged.
fn transport(segments: &[crate::SegmentGpu]) -> Vec<crate::SegmentGpu> {
    let mut elapsed = 0.0f64;
    let mut chainage = 0.0f64;
    segments.iter().copied().map(|mut seg| {
        let [x, y, u, v] = seg.a.map(f64::from);
        let len = (u - x).hypot(v - y);
        let along = f64::from(seg.d[0]);
        let speed = f64::from(seg.c[0]).max(0.05);
        if along == 0.0 || (along - chainage).abs() > 0.05 {
            elapsed = along / speed;
        }
        let ticks = ((elapsed * 4096.0).round() as u32) & 0x7f_ffff;
        seg.d[1] = f32::from_bits((ticks << 3) | (seg.d[1].to_bits() & 7));
        elapsed += len / speed;
        chainage = along + len;
        seg
    }).collect()
}

impl RiverBuffers {
    pub fn new(gpu: &GpuContext, rivers: &Rivers, visibility: wgpu::ShaderStages) -> Self {
        use wgpu::util::DeviceExt;
        let dev = &gpu.device;
        let storage = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("water_rivers.set2"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                storage(1),
                storage(2),
                storage(3),
            ],
        });
        let frame = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water_rivers.frame"),
            size: std::mem::size_of::<RiverFrameGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mk = |label, data: &[u8]| {
            dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: data,
                usage: wgpu::BufferUsages::STORAGE,
            })
        };
        let segments = mk(
            "water_rivers.segments",
            bytemuck::cast_slice(&transport(&rivers.segments)),
        );
        let (starts, indices) = near_lists(rivers);
        let start = mk(
            "water_rivers.cell_start",
            bytemuck::cast_slice(&starts),
        );
        let items = mk(
            "water_rivers.cell_items",
            bytemuck::cast_slice(&indices),
        );
        let bind = dev.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("water_rivers.set2"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: frame.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: segments.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: start.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: items.as_entire_binding(),
                },
            ],
        });
        RiverBuffers {
            frame,
            layout,
            bind,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct PassFrameGpu {
    sky_ratio: [f32; 4],
    sky_below: [f32; 4],
    water_sky: [[f32; 4]; 256],
    inv_view_proj: [[f32; 4]; 4],
    cam: [f32; 4],
    sun: [f32; 4],
    misc: [f32; 4],
    rrs: [f32; 4],
    k: [f32; 4],
    up_c: [f32; 4],
    cam_h: [f32; 4],
    obstacles: [f32; 4],
    view_proj: [[f32; 4]; 4],
    sheet: [f32; 4],
    inlet: [f32; 4],
    air_velocity: [f32; 4],
}

/// Per-frame inputs.
#[derive(Clone, Copy, Debug)]
pub struct RiverFrameInput {
    /// Shared ECEF wind in metres per second.
    pub air_velocity: DVec3,
    pub water_sky: Option<[[f32; 4]; 256]>,
    pub sky_ratio: [f32; 3],
    /// Skylight on level ground from the air and cloud between the eye and the ground
    /// (W/m^2), which `sky_radiance` at the eye does not hold.
    pub sky_below: [f32; 3],
    /// Runoff centroid (ECEF), discharge (L/s), suspended load (g/s).
    pub inlet: Option<(DVec3, f32, f32)>,
    pub camera_ecef: DVec3,
    /// Camera-relative view-projection.
    pub view_proj: DMat4,
    /// Vertical field of view / image height (radians per pixel).
    pub px_angle: f64,
    pub sun_dir: DVec3,
    pub sun_vis: bool,
    pub pre_exposure: f64,
    /// Seconds of world time (reduced mod 2,048 s).
    pub time_s: f64,
}

struct Shared {
    origin: Option<DVec3>,
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    atmo_layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    river: RiverBuffers,
    stones: Option<ResourceId>,
    scene: Option<ResourceId>,
    wake: wgpu::Texture,
    wake_transform: Cell<[f32; 4]>,
    falls: RefCell<Vec<crate::falls::Fall>>,
    plume: wgpu::Buffer,
    fall_pipeline: wgpu::RenderPipeline,
    fall_instances: wgpu::Buffer,
    fall_count: Cell<u32>,
    far_count: Cell<u32>,
    sheet_count: Cell<u32>,
}

pub struct RiversPass {
    shared: Rc<Shared>,
    reads: &'static [ResourceId],
    bind: Option<(u64, wgpu::BindGroup, wgpu::BindGroup)>,
}

/// The handle the app keeps.
pub struct RiversGpu {
    shared: Rc<Shared>,
    /// Shared with consumers of the CPU contract (grass-0003: wetted-channel mask).
    pub rivers: Arc<Rivers>,
}

impl RiversGpu {
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, rivers: Rivers) -> Result<Self, String> {
        Self::new_with_stones(gpu, graph, rivers, None)
    }

    /// The optional material texture must identify explicit stones with positive alpha
    /// and share the visibility depth. These use the physical waterline, without a
    /// tolerance for the mismatch between lidar and the smoothed channel model.
    pub fn new_with_stones(
        gpu: &GpuContext,
        graph: &mut FrameGraph,
        rivers: Rivers,
        stones: Option<ResourceId>,
    ) -> Result<Self, String> {
        Self::new_with_scene(gpu, graph, rivers, stones, None)
    }

    /// Optional pre-water HDR scene, with the same camera and exposure.
    pub fn new_with_scene(
        gpu: &GpuContext,
        graph: &mut FrameGraph,
        rivers: Rivers,
        stones: Option<ResourceId>,
        scene: Option<ResourceId>,
    ) -> Result<Self, String> {
        Self::new_with_profile(gpu, graph, rivers, stones, scene, None)
    }

    /// Optional ellipsoidal elevation in metres at latitude and longitude in degrees.
    pub fn new_with_profile(
        gpu: &GpuContext,
        graph: &mut FrameGraph,
        rivers: Rivers,
        stones: Option<ResourceId>,
        scene: Option<ResourceId>,
        ground: Option<&dyn Fn(f64, f64) -> f64>,
    ) -> Result<Self, String> {
        let dev = &gpu.device;
        let vis = wgpu::ShaderStages::FRAGMENT;
        let tex = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: vis,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(PASS_NAME),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                tex(1), // vis.depth (depth-only view read as float)
                tex(2), // light.sun_vis
                tex(3), // optional stone material
                tex(6), // local free surface
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: vis,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                tex(5), // optional dry bank radiance
                tex(10), // light.local_sun: shade of stones and plants
                tex(8), // terrain.depth: ground and stones without the plants
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: vis,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let atmo_layout = stw_atmosphere::sky_pass::consumer_layout(dev);
        let river = RiverBuffers::new(gpu, &rivers, vis);
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(PASS_NAME),
            bind_group_layouts: &[Some(&layout), Some(&atmo_layout), Some(&river.layout)],
            ..Default::default()
        });
        let module = gpu.shader_module(PASS_NAME, SPIRV);
        let make_pipeline = |vs, fs, buffers: &[Option<wgpu::VertexBufferLayout<'_>>]| dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(PASS_NAME),
            layout: Some(&pl),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some(vs),
                compilation_options: Default::default(),
                buffers,
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(fs),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    // Premultiplied: water radiance added, the surface below (the bed)
                    // attenuated by 1 - a; alpha (rod channel, ADR 0013) kept.
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::Zero,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let pipeline = make_pipeline("vs_full", "fs_rivers", &[]);
        let stride = std::mem::size_of::<crate::falls::Instance>() as u64;
        let fall_pipeline = make_pipeline("vs_fall", "fs_fall", &[Some(wgpu::VertexBufferLayout {
            array_stride: stride,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4,
                4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4,
                8 => Float32x4, 9 => Float32x4, 10 => Float32x4, 11 => Float32x4],
        })]);
        let (falls, sources) = crate::falls::build(&rivers, ground);
        use wgpu::util::DeviceExt;
        let plume = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("water.rivers.entrainment"),
            contents: bytemuck::cast_slice(&sources),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let fall_instances = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water.rivers.falls"),
            size: falls.len().max(1) as u64 * stride,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let uniforms = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water_rivers.pass_frame"),
            size: std::mem::size_of::<PassFrameGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let side = if stones.is_some() { crate::obstacles::SIDE } else { 1 };
        let wake = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("water.rivers.wakes"),
            size: wgpu::Extent3d { width: side, height: side, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let origin = crate::surface::register(gpu, graph, &rivers, &uniforms, &wake, &module, &sources);
        let shared = Rc::new(Shared {
            origin,
            wake,
            wake_transform: Cell::new([0.0; 4]),
            falls: RefCell::new(falls),
            plume,
            fall_pipeline,
            fall_instances,
            fall_count: Cell::new(0),
            far_count: Cell::new(0),
            sheet_count: Cell::new(0),
            pipeline,
            layout,
            atmo_layout,
            uniforms,
            river,
            stones,
            scene,
        });
        let mut reads = vec![VIS_DEPTH, LIGHT_SUN_VIS];
        reads.extend(origin.map(|_| crate::surface::MAP));
        reads.extend(stones);
        reads.extend(stones.iter().flat_map(|_| [GROUND_DEPTH, LOCAL_SUN]));
        reads.extend(scene);
        reads.extend_from_slice(stw_atmosphere::sky_pass::CONSUMER_READS);
        graph.add_pass(Box::new(RiversPass {
            shared: shared.clone(),
            reads: Box::leak(reads.into_boxed_slice()),
            bind: None,
        }));
        Ok(RiversGpu { shared, rivers: Arc::new(rivers) })
    }

    /// Refresh when the channel stone working set changes. Inputs are
    /// absolute ECEF centres and long-axis radii in metres.
    /// `wakes` is `Rivers::wakes` of the same stones (slow: build it on a worker).
    pub fn set_obstacles(&self, gpu: &GpuContext, stones: &[(DVec3, f32)], wakes: &crate::Wakes) {
        if self.shared.stones.is_none() {
            return;
        }
        for fall in self.shared.falls.borrow_mut().iter_mut() {
            fall.contacts(stones);
        }
        let (map, transform) = wakes;
        self.shared.wake_transform.set(*transform);
        if !map.is_empty() {
            let wake = &self.shared.wake;
            gpu.queue.write_texture(
                wake.as_image_copy(),
                bytemuck::cast_slice(map),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(wake.width() * 4),
                    rows_per_image: Some(wake.height()),
                },
                wake.size(),
            );
        }
    }

    pub fn set_frame(&self, gpu: &GpuContext, f: &RiverFrameInput) {
        let debug: f32 = std::env::var("STW_RIVERS_DEBUG")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0);
        // water-rivers-0009: grazing footprint mode (STW_RIVERS_ANISO: 0 isotropic, default 1 elliptic)
        let aniso: f32 = std::env::var("STW_RIVERS_ANISO")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1.0);
        let c = f.camera_ecef;
        let (lat, lon, hc) = stw_planet_shape::ecef_to_geodetic(c);
        let up = stw_planet_shape::normal_from_geodetic(lat, lon);
        let rn = 6_378_137.0 / (1.0 - 0.006_694_379_990_14 * lat.sin().powi(2)).sqrt();
        let u = PassFrameGpu {
            sky_ratio: [f.sky_ratio[0], f.sky_ratio[1], f.sky_ratio[2], f.water_sky.is_some() as u32 as f32],
            sky_below: [f.sky_below[0], f.sky_below[1], f.sky_below[2], 0.0],
            water_sky: f.water_sky.unwrap_or([[0.; 4]; 256]),
            inv_view_proj: f.view_proj.inverse().as_mat4().to_cols_array_2d(),
            cam: [c.x as f32, c.y as f32, c.z as f32, f.pre_exposure as f32],
            sun: [
                f.sun_dir.x as f32,
                f.sun_dir.y as f32,
                f.sun_dir.z as f32,
                f.sun_vis as u32 as f32,
            ],
            misc: [
                f.px_angle as f32,
                f.time_s.rem_euclid(2048.0) as f32,
                debug,
                if aniso == 1.0 && !self.rivers.natural.course.is_empty() { 2.0 } else { aniso },
            ],
            rrs: [CREEK_RRS[0], CREEK_RRS[1], CREEK_RRS[2], N_WATER],
            k: [CREEK_K[0], CREEK_K[1], CREEK_K[2], FOAM_ONSET],
            up_c: [up.x as f32, up.y as f32, up.z as f32, (rn + hc) as f32],
            inlet: f.inlet.map_or([0.; 4], |(p, flow, load)| {
                let (e, n) = self.rivers.plane(p);
                [e as f32, n as f32, flow, load]
            }),
            sheet: self.shared.origin.map_or([0.; 4], |o| (o - c).as_vec3().extend(1.).to_array()),
            air_velocity: f.air_velocity.as_vec3().extend(0.).to_array(),
            obstacles: self.shared.wake_transform.get(),
            view_proj: f.view_proj.as_mat4().to_cols_array_2d(),
            cam_h: [hc as f32, self.shared.stones.is_some() as u32 as f32, self.shared.scene.is_some() as u32 as f32, 0.0],
        };
        gpu.queue
            .write_buffer(&self.shared.uniforms, 0, bytemuck::bytes_of(&u));
        // A resolved drop keeps its airborne sheet beyond the particle range.
        let mut visible = Vec::new();
        if debug == 0.0 || debug == 3.0 {
            let r = |i| f.view_proj.row(i);
            let planes = [r(3) + r(0), r(3) - r(0), r(3) + r(1), r(3) - r(1)]
                .map(|p| p / p.truncate().length());
            for fall in self.shared.falls.borrow().iter() {
                let delta = fall.lip - c;
                let d2 = delta.length_squared();
                if let Some(data) = fall.visible(delta, f.px_angle, &planes) {
                    visible.push((d2, data));
                }
            }
        }
        self.shared.fall_count.set(visible.len() as u32);
        if !visible.is_empty() {
            visible.sort_by(|a, b| b.0.total_cmp(&a.0));
            // Keep back-to-front order. Beyond the fade only submit the sheet and impact.
            let far = visible.partition_point(|v| v.0 >= 65.0 * 65.0);
            self.shared.far_count.set(far as u32);
            let sheets = visible.partition_point(|v| v.0 >= 180.0 * 180.0);
            self.shared.sheet_count.set(sheets as u32);
            let instances: Vec<_> = visible.into_iter().map(|(_, data)| data).collect();
            gpu.queue.write_buffer(&self.shared.fall_instances, 0, bytemuck::cast_slice(&instances));
        }
        let rf = RiverFrameGpu::new(&self.rivers, c, f.time_s);
        gpu.queue
            .write_buffer(&self.shared.river.frame, 0, bytemuck::bytes_of(&rf));
    }
}

impl Pass for RiversPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: PASS_NAME,
            kind: PassKind::Raster(RasterTargets {
                color: &[ColorTarget {
                    id: COLOR_HDR,
                    clear: None,
                }],
                depth: None,
            }),
            reads: self.reads,
            writes: &[],
            max_dispatches: 1,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        let res = ctx.resources;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let tv = wgpu::BindingResource::TextureView;
            let depth = res
                .texture(VIS_DEPTH)
                .create_view(&wgpu::TextureViewDescriptor {
                    aspect: wgpu::TextureAspect::DepthOnly,
                    ..Default::default()
                });
            // The stones are drawn into the terrain's depth, so the two come together. Without
            // them every pixel counts as ground.
            let ground = res
                .texture(if sh.stones.is_some() { GROUND_DEPTH } else { VIS_DEPTH })
                .create_view(&wgpu::TextureViewDescriptor {
                    aspect: wgpu::TextureAspect::DepthOnly,
                    ..Default::default()
                });
            let wake = sh.wake.create_view(&Default::default());
            let own = ctx
                .gpu
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(PASS_NAME),
                    layout: &sh.layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: sh.uniforms.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 7,
                            resource: sh.plume.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: tv(&depth),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: tv(res.view(LIGHT_SUN_VIS)),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: tv(res.view(sh.stones.unwrap_or(LIGHT_SUN_VIS))),
                        },
                        wgpu::BindGroupEntry {
                            binding: 6,
                            resource: tv(res.view(sh.origin.map_or(LIGHT_SUN_VIS, |_| crate::surface::MAP))),
                        },
                        wgpu::BindGroupEntry {
                            binding: 5,
                            resource: tv(res.view(sh.scene.unwrap_or(LIGHT_SUN_VIS))),
                        },
                        wgpu::BindGroupEntry {
                            binding: 4,
                            resource: tv(&wake),
                        },
                        wgpu::BindGroupEntry {
                            binding: 10,
                            resource: tv(res.view(if sh.stones.is_some() { LOCAL_SUN } else { LIGHT_SUN_VIS })),
                        },
                        wgpu::BindGroupEntry {
                            binding: 8,
                            resource: tv(&ground),
                        },
                    ],
                });
            let atmo = stw_atmosphere::sky_pass::consumer_bind_group(ctx.gpu, res, &sh.atmo_layout);
            self.bind = Some((ctx.generation, own, atmo));
        }
        let (_, own, atmo) = self.bind.as_ref().unwrap();
        let mut r = ctx.raster();
        r.set_pipeline(&sh.pipeline);
        r.set_bind_group(0, own, &[]);
        r.set_bind_group(1, atmo, &[]);
        r.set_bind_group(2, &sh.river.bind, &[]);
        r.draw(0..3, 0..1);
        if sh.fall_count.get() != 0 {
            r.set_pipeline(&sh.fall_pipeline);
            r.set_vertex_buffer(0, sh.fall_instances.slice(..));
            let far = sh.far_count.get();
            let sheets = sh.sheet_count.get();
            if sheets > 0 {
                r.draw(0..crate::falls::SHEET_VERTICES, 0..sheets);
            }
            if far > sheets {
                r.draw(0..crate::falls::FAR_VERTICES, sheets..far);
            }
            if far < sh.fall_count.get() {
                r.draw(0..crate::falls::VERTICES, far..sh.fall_count.get());
            }
        }
    }
}

/// GPU evaluation of `river_at(...).coverage`, `river_coverage`, `depth_m` and `surface_h`
/// at camera-relative points with a footprint ([xyz, minor, dir.x, dir.y, major, 0]), for
/// the CPU vs GPU check (`rivers-probe`).
pub fn probe(
    gpu: &GpuContext,
    rivers: &Rivers,
    camera_ecef: DVec3,
    points: &[[f32; 8]],
) -> Vec<[f32; 4]> {
    use wgpu::util::DeviceExt;
    let dev = &gpu.device;
    let river = RiverBuffers::new(gpu, rivers, wgpu::ShaderStages::COMPUTE);
    gpu.queue.write_buffer(
        &river.frame,
        0,
        bytemuck::bytes_of(&RiverFrameGpu::new(rivers, camera_ecef, 0.0)),
    );
    let entry = |binding, read_only| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let layout0 = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("river_probe"),
        entries: &[entry(0, true), entry(1, false)],
    });
    let empty = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("river_probe.empty"),
        entries: &[],
    });
    let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("river_probe"),
        bind_group_layouts: &[Some(&layout0), Some(&empty), Some(&river.layout)],
        ..Default::default()
    });
    let module = gpu.shader_module("river_probe", PROBE_SPIRV);
    let pipeline = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("river_probe"),
        layout: Some(&pl),
        module: &module,
        entry_point: Some("probe"),
        compilation_options: Default::default(),
        cache: None,
    });
    let size = (points.len() * 16) as u64;
    let pts = dev.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("probe.points"),
        contents: bytemuck::cast_slice(points),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let out = dev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("probe.out"),
        size,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let read = dev.create_buffer(&wgpu::BufferDescriptor {
        label: Some("probe.read"),
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let b0 = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("river_probe"),
        layout: &layout0,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: pts.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: out.as_entire_binding(),
            },
        ],
    });
    let b1 = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("river_probe.empty"),
        layout: &empty,
        entries: &[],
    });
    let mut enc = dev.create_command_encoder(&Default::default());
    {
        let mut cp = enc.begin_compute_pass(&Default::default());
        cp.set_pipeline(&pipeline);
        cp.set_bind_group(0, &b0, &[]);
        cp.set_bind_group(1, &b1, &[]);
        cp.set_bind_group(2, &river.bind, &[]);
        cp.dispatch_workgroups((points.len() as u32).div_ceil(64), 1, 1);
    }
    enc.copy_buffer_to_buffer(&out, 0, &read, 0, size);
    gpu.queue.submit([enc.finish()]);
    let slice = read.slice(..);
    slice.map_async(wgpu::MapMode::Read, |_| {});
    dev.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    })
    .expect("poll");
    let v: Vec<[f32; 4]> = bytemuck::cast_slice(&slice.get_mapped_range().expect("map")).to_vec();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Twin of `mean_fresnel` in shaders/rivers.slang.
    fn mean_fresnel(cos_v: f64, sigma2: f64) -> f64 {
        let s = sigma2.sqrt();
        let grazing = (1.0 - cos_v).powf(5.0 * (-2.69 * s).exp()) / (1.0 + 22.7 * s.powf(1.5));
        0.0204 + (1.0 - 0.0204) * grazing
    }

    /// Against exact Fresnel averaged over the visible facets. Without R0 the water reflected
    /// nothing of the sky when looked at from above.
    #[test]
    fn mean_fresnel_matches_the_facet_average() {
        let exact = |c: f64| {
            let n = f64::from(N_WATER);
            let g = (n * n - 1.0 + c * c).sqrt();
            0.5 * ((g - c) / (g + c)).powi(2) * (1.0 + ((c * (g + c) - 1.0) / (c * (g - c) + 1.0)).powi(2))
        };
        for sigma2 in [0.001f64, 0.005, 0.02] {
            for deg in [0.0f64, 20.0, 40.0, 60.0, 70.0] {
                let (sv, cv) = deg.to_radians().sin_cos();
                let (mut sum, mut weight) = (0.0, 0.0);
                for i in -40..=40 {
                    for j in -40..=40 {
                        let (x, y) = (f64::from(i) * 0.1, f64::from(j) * 0.1);
                        let (zx, zy) = (x * (0.5 * sigma2).sqrt(), y * (0.5 * sigma2).sqrt());
                        let seen = (cv - zx * sv).max(0.0) * (-0.5 * (x * x + y * y)).exp();
                        sum += seen * exact((cv - zx * sv).max(0.0) / (1.0 + zx * zx + zy * zy).sqrt());
                        weight += seen;
                    }
                }
                let (got, want) = (mean_fresnel(cv, sigma2), sum / weight);
                assert!((got - want).abs() < 0.0025 + 0.1 * want, "sigma2 {sigma2}, {deg} deg: {got} against {want}");
            }
        }
    }

    fn hash3(x: i64, y: i64, s: u32) -> u32 {
        let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ s.wrapping_add(0x9e37_79b9).wrapping_mul(0xcb1a_b31f);
        h ^= h >> 16;
        h = h.wrapping_mul(0x7feb_352d);
        h ^= h >> 15;
        h = h.wrapping_mul(0x846c_a68b);
        h ^ (h >> 16)
    }

    /// Gradient of `gnoise` in shaders/rivers.slang.
    fn gnoise_grad(x: f64, y: f64, s: u32) -> [f64; 2] {
        let (ix, iy) = (x.floor(), y.floor());
        let (fx, fy) = (x - ix, y - iy);
        let q = |f: f64| f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
        let dq = |f: f64| 30.0 * f * f * (f * (f - 2.0) + 1.0);
        let (ux, uy) = (q(fx), q(fy));
        let c: [[f64; 3]; 4] = std::array::from_fn(|k| {
            let (ox, oy) = ((k & 1) as f64, (k >> 1) as f64);
            let a = f64::from(hash3((ix + ox) as i64, (iy + oy) as i64, s) & 0xffff) / 65536.0 * std::f64::consts::TAU;
            [a.cos(), a.sin(), a.cos() * (fx - ox) + a.sin() * (fy - oy)]
        });
        let mix = |i: usize| (c[0][i] * (1.0 - ux) + c[1][i] * ux) * (1.0 - uy) + (c[2][i] * (1.0 - ux) + c[3][i] * ux) * uy;
        let e = c[0][2] - c[1][2] - c[2][2] + c[3][2];
        [mix(0) + dq(fx) * (uy * e + c[1][2] - c[0][2]), mix(1) + dq(fy) * (ux * e + c[2][2] - c[0][2])]
    }

    /// Twin of the short-wave rows of fs_rivers: slopes drawn at footprint `foot` plus the
    /// roughness left must have one variance at every distance. Booking the waves at a third of
    /// what they draw and dropping the rest made distant rapids 4 times too smooth.
    #[test]
    fn slope_variance_survives_the_footprint() {
        let shader = include_str!("../shaders/rivers.slang");
        let at = shader.find("GNOISE_MSS = ").expect("GNOISE_MSS") + "GNOISE_MSS = ".len();
        let mss: f64 = shader[at..].split(';').next().unwrap().parse().unwrap();
        let (ripple, agitation) = (0.96f64, 0.6f64);
        let total = |foot: f64| {
            let (mut drawn, mut booked, mut lost) = (0.0, 0.0, 0.0);
            let mut lam = 0.6;
            for (o, share) in [0.5f64, 0.25, 0.25].into_iter().enumerate() {
                let keep = ((lam / foot - 2.0) * 0.5).clamp(0.0, 1.0);
                let amp = (0.008 * share).sqrt() * ripple;
                let lift = amp * (1.0 + 1.25 * agitation);
                let n = 20_000;
                drawn += (0..n)
                    .map(|i| {
                        let (x, y) = (f64::from(i) * 0.754_877_666 % 900.0, f64::from(i) * 0.569_840_291 % 900.0);
                        let g = gnoise_grad(x, y, 11 + 2 * o as u32);
                        (keep * lift).powi(2) * (g[0] * g[0] + g[1] * g[1])
                    })
                    .sum::<f64>()
                    / f64::from(n);
                booked += 0.25 * amp * amp;
                lost += mss * lift * lift * (1.0 - keep * keep);
                lam *= 0.3;
            }
            drawn + (0.0098 - booked).max(1e-3) + lost
        };
        let near = total(0.001);
        for foot in [0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 5.0] {
            let v = total(foot);
            assert!((v / near - 1.0).abs() < 0.05, "footprint {foot} m: slope variance {v:.4}, near {near:.4}");
        }
    }

    #[test]
    fn transport_integrates_speed_and_preserves_bed_across_wrap() {
        let segment = |start: f32, length: f32, speed: f32| {
            let mut s = crate::SegmentGpu::zeroed();
            s.a = [start, 0.0, start + length, 0.0];
            s.c[0] = speed;
            s.d = [start, f32::from_bits(5), 0.0, 0.0];
            s
        };
        let data = transport(&[
            segment(0.0, 1023.5, 0.5),
            segment(1023.5, 4.0, 2.0),
            segment(1027.5, 5.0, 1.0),
            segment(0.0, 1.0, 0.0),
        ]);
        for (s, expected) in data.iter().zip([0, 2047, 1, 0]) {
            let bits = s.d[1].to_bits();
            assert_eq!(bits & 7, 5);
            assert_eq!(bits >> 3, expected * 4096);
        }
    }
}
