//! `shrubs.surface`: one compute pass after the terrain bridge, `lighting.sun` and geology's
//! rock pass (reads `vis.depth`, `app.surface_ldr`, `light.sun_vis`, `light.sky_vis`,
//! `geology.rock` when present, ecology's community field and the lidar cover grid); writes
//! `shrubs.surface` (Rgba16Float, render size): rgb shrub-and-gap radiance in terrain shade
//! units with `light.sun_vis` applied, a the weight the resolve mixes it with over the rest
//! (0 where this layer draws nothing). Method: crate docs (src/lib.rs).

use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, Mat4};
use stw_ecology::{CommunityField, gpu::GpuField};
use stw_procgen_core::LayerSeed;
use stw_procgen_core::noise3::octave_seed3;
use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId, vis::VIS_DEPTH};

use crate::{
    CONCAVITY_SPACING_M, CROWN_CELL_M, CROWN_RESOLVE_PX, EDGE_HALF_WIDTH, GENERATOR_VERSION, GNOISE3_RMS, GAP_RATIO, CANOPY_RATIO, LAYER_ID, NP_WORLD_SEED, OCT_EXPONENT, OCT_W, ShrubCover,
    THICKET_COVER_IN, TOPO_ASPECT, TOPO_CONCAVITY, crown_radius_cells, forms_table,
};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shrubs.spv"));
pub const PASS_NAME: &str = "shrubs.surface";
/// Published output (README "Outputs").
pub const SHRUBS_SURFACE: ResourceId = ResourceId::Shared("shrubs.surface");
pub const SURFACE_LDR: ResourceId = ResourceId::Shared("app.surface_ldr");
pub const LIGHT_SUN_VIS: ResourceId = ResourceId::Transient("light.sun_vis");
pub const LIGHT_SKY_VIS: ResourceId = ResourceId::Transient("light.sky_vis");
pub const GEOLOGY_ROCK: ResourceId = ResourceId::Shared("geology.rock");
pub const GRASS_SURFACE: ResourceId = ResourceId::Shared("grass.surface");
pub const TREES_SURFACE: ResourceId = ResourceId::Shared("trees_broadleaf.surface");
pub const MAX_OCT: usize = 8;
/// Pixels per side of a patch noise tile (shrubs.slang PATCH_TILE).
const PATCH_TILE: u32 = 2;
/// Depth-difference span for the shading normal (px), as the stand and snow-ice.
pub const NORMAL_SPAN_PX: f32 = 2.0;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ShrubFrame {
    inv_view_proj: [[f32; 4]; 4],
    camera: [f32; 4],
    cam_units: [i32; 4],
    cam_frac: [f32; 4],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
    grid: [u32; 4],
    grid2: [u32; 4],
    crown: [f32; 4],
    crown_seed: [u32; 4],
    clump: [f32; 4],
    topo: [f32; 4],
    limits: [f32; 4],
    rock: [f32; 4],
    plant_snow: [f32; 4],
    rock_ends: [[f32; 4]; 9],
    oct: [[u32; 4]; MAX_OCT],
    off: [[u32; 4]; MAX_OCT],
    shelter: [[f32; 4]; 18],
    view_proj: [[f32; 4]; 4],
}

/// Per-frame inputs (the app's per-frame state, as the stand's).
#[derive(Clone, Copy, Debug)]
pub struct ShrubFrameInput {
    /// Interception, wind east/north and thaw (ADR 0047).
    pub plant_snow: [f32; 4],
    /// Filtered wind response (east and north m/s, proposed ADR 0074).
    pub wind_response: [f32; 2],
    /// Local terrain speed grid (ADR 0075).
    pub shelter: [[f32; 4]; 18],
    pub snow_depth_m: f32,
    /// `shrubs.near` draws the crowns close to the camera.
    pub near_leaves: bool,
    pub camera_ecef: DVec3,
    /// Camera-relative clip to position (the resolve's matrix).
    pub inv_view_proj: Mat4,
    /// Vertical field of view / image height (radians per pixel).
    pub px_angle: f64,
    pub sun_dir: DVec3,
    /// Terrain's direct and sky weights (the resolve's `sun_w`, `sky_w`).
    pub sun_w: [f32; 3],
    pub sky_w: [f32; 3],
    pub sun_vis: bool,
    pub sky_vis: bool,
    pub sky_bounce: bool,
}

struct Shared {
    pipeline: wgpu::ComputePipeline,
    patch_pipeline: wgpu::ComputePipeline,
    patches: wgpu::TextureView,
    uniforms: wgpu::Buffer,
    forms: wgpu::Buffer,
    cover: wgpu::Buffer,
    eco: Vec<wgpu::Buffer>,
    rock: Option<[[f32; 4]; 9]>,
    reads: &'static [ResourceId],
    rock_stand_in: wgpu::TextureView,
    width: u32,
    height: u32,
}

pub struct Shrubs {
    shared: Rc<Shared>,
    octaves: Vec<(u32, f32, stw_procgen_core::noise3::OctaveSeed3)>,
    crown_seed: [u32; 3],
    grid: [u32; 4],
    grid_nj: u32,
    /// `STW_SHRUBS_DEBUG`: 1 cell share s, 2 patch membership, 3 canopy share of the pixel,
    /// 4 solved gap reflectance, 5 crown pixels (white) and shadowed gap (red).
    debug: u32,
}

fn storage(gpu: &GpuContext, label: &str, data: &[u8]) -> wgpu::Buffer {
    let b = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (data.len() as u64).max(16).next_multiple_of(4),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&b, 0, data);
    b
}

/// Octave seeds and crown lattice seed (shared with CPU twins).
pub fn seeds() -> (Vec<(u32, f32, stw_procgen_core::noise3::OctaveSeed3)>, [u32; 3]) {
    let ls = LayerSeed::new(NP_WORLD_SEED, LAYER_ID, GENERATOR_VERSION, 3);
    let octaves = OCT_W.map(|w| (w, 2f32.powf((w as f32 - 8.0) * OCT_EXPONENT), octave_seed3(&ls, w, 0))).collect();
    (octaves, octave_seed3(&ls, CROWN_CELL_M.log2() as u32 + 8, 1).s)
}

impl Shrubs {
    /// Uploads the community field's state pages, the forms table and the cover grid,
    /// imports `shrubs.surface` and adds the pass. `rock_ends`: geology's end members when
    /// `geology.rock` is in the graph (shrubs then cover the non-rock part only). `hiders`:
    /// which of [`TREES_SURFACE`] and [`GRASS_SURFACE`] are in the graph (the pixels they cover
    /// are skipped).
    #[allow(clippy::too_many_arguments)]
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32, field: &CommunityField, cover: &ShrubCover, rock_ends: Option<[[f32; 4]; 9]>, hiders: &[ResourceId]) -> Self {
        let dev = &gpu.device;
        let module = gpu.shader_module("shrubs", SPIRV);
        let mk = |entry: &str| {
            dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(PASS_NAME),
                layout: None,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let (pipeline, patch_pipeline) = (mk("shrubs_main"), mk("shrubs_patch"));
        let patches = dev
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("shrubs.surface.patches"),
                size: wgpu::Extent3d { width: width.div_ceil(PATCH_TILE), height: height.div_ceil(PATCH_TILE), depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default());
        let uniforms = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shrubs.surface.frame"),
            size: std::mem::size_of::<ShrubFrame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let forms = storage(gpu, "shrubs.surface.forms", bytemuck::cast_slice(&forms_table()));
        let cov = storage(gpu, "shrubs.surface.cover", bytemuck::cast_slice(&cover.texels));
        let g = GpuField::build(&CommunityField { state: field.state.clone(), cover: Default::default(), cover_table: field.cover_table.clone() });
        let eco = [&g.tables, &g.slots, &g.state, &g.cover, &g.cover_table]
            .iter()
            .enumerate()
            .map(|(i, v)| storage(gpu, &format!("shrubs.surface.eco{i}"), bytemuck::cast_slice(v)))
            .collect();
        let out = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some(SHRUBS_SURFACE.name()),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        graph.import_texture(SHRUBS_SURFACE, out);
        let stand_in = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("shrubs.surface.rock_stand_in"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let rock_stand_in = stand_in.create_view(&Default::default());
        let mut reads = vec![VIS_DEPTH, SURFACE_LDR, LIGHT_SUN_VIS, LIGHT_SKY_VIS];
        reads.extend(rock_ends.map(|_| GEOLOGY_ROCK));
        reads.extend(hiders);
        let reads = &*reads.leak(); // once per engine
        let shared = Rc::new(Shared { pipeline, patch_pipeline, patches, uniforms, forms, cover: cov, eco, rock: rock_ends, reads, rock_stand_in, width, height });
        graph.add_pass(Box::new(ShrubsPass { shared: shared.clone(), bind: None }));
        let (octaves, crown_seed) = seeds();
        let debug = std::env::var("STW_SHRUBS_DEBUG").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
        Shrubs { shared, octaves, crown_seed, grid: [cover.face, cover.ci0, cover.cj0, cover.ni], grid_nj: cover.nj, debug }
    }

    pub fn set_frame(&mut self, gpu: &GpuContext, f: &ShrubFrameInput) {
        let mut u = ShrubFrame::zeroed();
        u.plant_snow = f.plant_snow;
        u.shelter = f.shelter;
        u.rock[2..4].copy_from_slice(&f.wind_response);
        u.rock[1] = f.snow_depth_m;
        u.inv_view_proj = f.inv_view_proj.to_cols_array_2d();
        u.view_proj = f.inv_view_proj.as_dmat4().inverse().as_mat4().to_cols_array_2d();
        let c = f.camera_ecef;
        u.camera = [c.x as f32, c.y as f32, c.z as f32, f.px_angle as f32];
        let units = c * 256.0;
        let fl = units.floor();
        u.cam_units = [fl.x as i32, fl.y as i32, fl.z as i32, 0];
        let fr = units - fl;
        u.cam_frac = [fr.x as f32, fr.y as f32, fr.z as f32, self.octaves.len().min(MAX_OCT) as f32];
        u.sun = [f.sun_dir.x as f32, f.sun_dir.y as f32, f.sun_dir.z as f32, f.sun_vis as u32 as f32];
        u.sun_w = [f.sun_w[0], f.sun_w[1], f.sun_w[2], NORMAL_SPAN_PX];
        u.sky_w = [f.sky_w[0], f.sky_w[1], f.sky_w[2], if f.sky_vis { if f.sky_bounce { 2.0 } else { 1.0 } } else { 0.0 }];
        u.grid = self.grid;
        // z: the canopy's directional term on (`STW_SHRUBS_DIR=0` off, A/B)
        u.grid2 = [self.grid_nj, self.debug, (std::env::var("STW_SHRUBS_DIR").as_deref() != Ok("0")) as u32, f.near_leaves as u32];
        let px = std::env::var("STW_SHRUBS_CROWN_PX").ok().and_then(|v| {
            let x: Vec<f32> = v.split(',').filter_map(|t| t.parse().ok()).collect();
            (x.len() == 2).then(|| [x[0], x[1]])
        });
        let px = px.unwrap_or(CROWN_RESOLVE_PX);
        u.crown = [CROWN_CELL_M, (CROWN_CELL_M * 256.0).log2().floor(), px[0], px[1]];
        u.crown_seed = [self.crown_seed[0], self.crown_seed[1], self.crown_seed[2], 0];
        let env = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f32>().ok());
        u.clump = [EDGE_HALF_WIDTH, 1.0 / GNOISE3_RMS, THICKET_COVER_IN, crown_radius_cells(THICKET_COVER_IN)];
        u.topo = [env("STW_SHRUBS_CONC").unwrap_or(TOPO_CONCAVITY), env("STW_SHRUBS_ASPECT").unwrap_or(TOPO_ASPECT), CONCAVITY_SPACING_M, env("STW_SHRUBS_OFF").unwrap_or(0.0)];
        u.limits = [GAP_RATIO[0], GAP_RATIO[1], CANOPY_RATIO[0], CANOPY_RATIO[1]];
        if let Some(e) = self.shared.rock {
            u.rock_ends = e;
            u.rock[0] = 1.0;
        }
        for (i, (w, amp, sd)) in self.octaves.iter().take(MAX_OCT).enumerate() {
            u.oct[i] = [sd.s[0], sd.s[1], sd.s[2], *w];
            u.off[i] = [sd.off.0[0], sd.off.0[1], sd.off.0[2], amp.to_bits()];
        }
        gpu.queue.write_buffer(&self.shared.uniforms, 0, bytemuck::bytes_of(&u));
    }
}

fn tv(binding: u32, v: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) }
}

struct ShrubsPass {
    shared: Rc<Shared>,
    bind: Option<(u64, wgpu::BindGroup, wgpu::BindGroup, wgpu::BindGroup)>,
}

impl Pass for ShrubsPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS_NAME, kind: PassKind::Compute, reads: self.shared.reads, writes: &[SHRUBS_SURFACE], max_dispatches: 2 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let depth = r.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let bg0 = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_NAME),
                layout: &sh.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: sh.uniforms.as_entire_binding() },
                    tv(1, &depth),
                    tv(2, r.view(SURFACE_LDR)),
                    tv(3, r.view(LIGHT_SUN_VIS)),
                    wgpu::BindGroupEntry { binding: 4, resource: sh.forms.as_entire_binding() },
                    tv(5, r.view(SHRUBS_SURFACE)),
                    tv(6, r.view(LIGHT_SKY_VIS)),
                    wgpu::BindGroupEntry { binding: 7, resource: sh.cover.as_entire_binding() },
                    tv(8, if sh.rock.is_some() { r.view(GEOLOGY_ROCK) } else { &sh.rock_stand_in }),
                    tv(9, if sh.reads.contains(&GRASS_SURFACE) { r.view(GRASS_SURFACE) } else { &sh.rock_stand_in }), // zeros: no grass
                    tv(11, &sh.patches),
                    tv(12, if sh.reads.contains(&TREES_SURFACE) { r.view(TREES_SURFACE) } else { &sh.rock_stand_in }), // zeros: no trees
                ],
            });
            let bgp = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("shrubs.surface.patches"),
                layout: &sh.patch_pipeline.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: sh.uniforms.as_entire_binding() }, tv(1, &depth), tv(10, &sh.patches)],
            });
            // Bindings ecology.slang declares but this kernel never reads are stripped from the
            // derived layout, so only the ones present are bound (as the stand).
            let layout1 = sh.pipeline.get_bind_group_layout(1);
            let entries: Vec<_> = [0u32, 1, 2].iter().map(|&b| wgpu::BindGroupEntry { binding: b, resource: sh.eco[b as usize].as_entire_binding() }).collect();
            let bg1 = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("shrubs.surface.eco"), layout: &layout1, entries: &entries });
            self.bind = Some((ctx.generation, bg0, bg1, bgp));
        }
        let mut c = ctx.compute();
        let b = self.bind.as_ref().unwrap();
        c.set_pipeline(&sh.patch_pipeline);
        c.set_bind_group(0, &b.3, &[]);
        c.dispatch_workgroups(sh.width.div_ceil(8 * PATCH_TILE), sh.height.div_ceil(8 * PATCH_TILE), 1);
        c.set_pipeline(&sh.pipeline);
        c.set_bind_group(0, &b.1, &[]);
        c.set_bind_group(1, &b.2, &[]);
        c.dispatch_workgroups(sh.width.div_ceil(8), sh.height.div_ceil(8), 1);
    }
}
