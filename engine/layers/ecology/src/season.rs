//! `season.surface` (proposed ADR 0130): autumn per pixel, once, for every plant layer and the
//! terrain under them (`shaders/season_surface.slang`). Runs after geology and before shrubs.
//! Outputs, both Rgba16Float at render size:
//! - [`SEASON_CANOPY`]: rgb colour of the turned share of the broadleaf canopy, a share still green.
//! - [`SEASON_GROUND`]: rgb factor on terrain's summer albedo, a plant group and days since its
//!   turn (`autumn_pack` in `shaders/autumn.slang`).
//!
//! Both are neutral outside [`crate::phenology::AUTUMN`].

use std::cell::Cell;
use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat4};
use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId, vis::VIS_DEPTH};

use crate::phenology::{AUTUMN, community_kinds};
use crate::{CommunityField, gpu::GpuField, table::communities};

const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/season_surface.spv"));
pub const PASS_NAME: &str = "season.surface";
pub const SEASON_CANOPY: ResourceId = ResourceId::Shared("season.canopy");
pub const SEASON_GROUND: ResourceId = ResourceId::Shared("season.ground");
const SURFACE_LDR: ResourceId = ResourceId::Shared("app.surface_ldr");
/// Finest community level uploaded: 38 m cells, the scale the turn day varies at.
const TOP_LEVEL: u8 = 18;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Frame {
    inv_view_proj: [[f32; 4]; 4],
    camera: [f32; 4],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
    seed: [u32; 4],
}

/// Per-frame inputs.
#[derive(Clone, Copy, Debug)]
pub struct SeasonFrameInput {
    pub camera_ecef: DVec3,
    pub inv_view_proj: Mat4,
    /// Vertical field of view / image height (radians per pixel).
    pub px_angle: f64,
    pub sun_dir: DVec3,
    /// Terrain's direct and sky weights.
    pub sun_w: [f32; 3],
    pub sky_w: [f32; 3],
    /// Day of year of the world date.
    pub doy: u32,
}

struct Shared {
    pipeline: wgpu::ComputePipeline,
    uniforms: wgpu::Buffer,
    communities: wgpu::Buffer,
    eco: Vec<wgpu::Buffer>,
    width: u32,
    height: u32,
    /// Not autumn: both outputs are constant, so one dispatch fills them until autumn or a rebuild.
    neutral: Cell<bool>,
}

pub struct Season(Rc<Shared>);

fn storage(gpu: &GpuContext, label: &str, data: &[u8]) -> wgpu::Buffer {
    let b = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (data.len() as u64).max(16),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&b, 0, data);
    b
}

/// Two rows per community id, one spare all-zero pair at the end for water and no data.
fn community_table() -> Vec<[f32; 4]> {
    let mut v: Vec<[f32; 4]> = communities()
        .iter()
        .flat_map(|c| {
            let w = community_kinds(c.id);
            [[w[0], w[1], w[2], w[3]], [w[4], w[5], w[6], 0.0]]
        })
        .collect();
    v.extend([[0.0; 4]; 2]);
    v
}

impl Season {
    /// Uploads the coarse community levels, imports both outputs and adds the pass.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32, field: &CommunityField) -> Self {
        let dev = &gpu.device;
        let module = gpu.shader_module("season", SPIRV);
        let pipeline = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(PASS_NAME),
            layout: None,
            module: &module,
            entry_point: Some("season_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let uniforms = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("season.surface.frame"),
            size: std::mem::size_of::<Frame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let state = field.state.iter().filter(|(l, _)| **l <= TOP_LEVEL).map(|(l, s)| (*l, s.clone())).collect();
        let g = GpuField::build(&CommunityField { state, cover: Default::default(), cover_table: Vec::new() });
        let eco = [&g.tables, &g.slots, &g.state]
            .iter()
            .enumerate()
            .map(|(i, v)| storage(gpu, &format!("season.surface.eco{i}"), bytemuck::cast_slice(v)))
            .collect();
        for id in [SEASON_CANOPY, SEASON_GROUND] {
            let t = dev.create_texture(&wgpu::TextureDescriptor {
                label: Some(id.name()),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            graph.import_texture(id, t);
        }
        let shared = Rc::new(Shared { pipeline, uniforms, communities: storage(gpu, "season.surface.communities", bytemuck::cast_slice(&community_table())), eco, width, height, neutral: Cell::new(true) });
        graph.add_pass(Box::new(SeasonPass { shared: shared.clone(), bind: None, filled: false }));
        Season(shared)
    }

    pub fn set_frame(&self, gpu: &GpuContext, f: &SeasonFrameInput) {
        let v3 = |v: [f32; 3], w: f32| [v[0], v[1], v[2], w];
        // Outside autumn a day long before any turn: every output is 1.
        let doy = if AUTUMN.contains(&f.doy) { f.doy as f32 } else { 0.0 };
        let u = Frame {
            inv_view_proj: f.inv_view_proj.to_cols_array_2d(),
            camera: v3(f.camera_ecef.as_vec3().to_array(), f.px_angle as f32),
            sun: v3(f.sun_dir.as_vec3().to_array(), doy),
            sun_w: v3(f.sun_w, 0.0),
            sky_w: v3(f.sky_w, 0.0),
            seed: [0x4155_5455, 0x4d4e_0130, 0x5745_4153, communities().len() as u32],
        };
        gpu.queue.write_buffer(&self.0.uniforms, 0, bytemuck::bytes_of(&u));
        self.0.neutral.set(doy == 0.0);
    }
}

struct SeasonPass {
    shared: Rc<Shared>,
    bind: Option<(u64, wgpu::BindGroup, wgpu::BindGroup)>,
    /// The outputs hold the constants of a day outside autumn.
    filled: bool,
}

impl Pass for SeasonPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS_NAME, kind: PassKind::Compute, reads: &[VIS_DEPTH, SURFACE_LDR], writes: &[SEASON_CANOPY, SEASON_GROUND], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let depth = r.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let tv = |binding, v| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) };
            let bg0 = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_NAME),
                layout: &sh.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: sh.uniforms.as_entire_binding() },
                    tv(1, &depth),
                    tv(2, r.view(SURFACE_LDR)),
                    wgpu::BindGroupEntry { binding: 3, resource: sh.communities.as_entire_binding() },
                    tv(4, r.view(SEASON_CANOPY)),
                    tv(5, r.view(SEASON_GROUND)),
                ],
            });
            let entries: Vec<_> = sh.eco.iter().enumerate().map(|(b, e)| wgpu::BindGroupEntry { binding: b as u32, resource: e.as_entire_binding() }).collect();
            let bg1 = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("season.surface.eco"), layout: &sh.pipeline.get_bind_group_layout(1), entries: &entries });
            self.bind = Some((ctx.generation, bg0, bg1));
            self.filled = false;
        }
        if self.filled && sh.neutral.get() {
            return;
        }
        self.filled = sh.neutral.get();
        let mut c = ctx.compute();
        c.set_pipeline(&sh.pipeline);
        let b = self.bind.as_ref().unwrap();
        c.set_bind_group(0, &b.1, &[]);
        c.set_bind_group(1, &b.2, &[]);
        c.dispatch_workgroups(sh.width.div_ceil(8), sh.height.div_ceil(8), 1);
    }
}
