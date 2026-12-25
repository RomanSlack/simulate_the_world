//! The app's own passes: glue between layers whose contracts do not meet yet, the
//! placeholder slots of layers that are not in the engine, and present plus overlay.
//! Everything here is a stand-in with a named replacement (see README "Placeholders").

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use stw_render_core::vis::VIS_DEPTH;
use stw_render_core::{ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId};

use crate::overlay::{COLS, ROWS, font_words};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/app.spv"));

/// render-core contract: linear Rec.709 radiance times `pre_exposure`, `Rgba16Float`.
pub const COLOR_HDR: ResourceId = ResourceId::Shared("color.hdr");
/// camera-optics output: sRGB-encoded bytes in `Rgba8Unorm`.
pub const COLOR_DISPLAY: ResourceId = stw_camera_optics::pass::COLOR_DISPLAY;
/// Copy of `terrain.color` that can be sampled (terrain creates its target without
/// `TEXTURE_BINDING`).
pub const SURFACE_LDR: ResourceId = ResourceId::Shared("app.surface_ldr");
/// lighting-gi's sun visibility (lighting-gi-0004), read by the resolve.
pub const LIGHT_SUN_VIS: ResourceId = stw_lighting_gi::resources::LIGHT_SUN_VIS;
pub const OVERLAY_TEXT: ResourceId = ResourceId::Shared("app.overlay_text");

pub fn texture(gpu: &GpuContext, label: &str, w: u32, h: u32, format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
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
}

fn depth_view(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() })
}

fn fullscreen_pipeline(gpu: &GpuContext, m: &wgpu::ShaderModule, label: &str, fs: &str, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: None,
        vertex: wgpu::VertexState { module: m, entry_point: Some("fs_vs"), compilation_options: Default::default(), buffers: &[] },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: Default::default(),
        fragment: Some(wgpu::FragmentState {
            module: m,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn uniform(gpu: &GpuContext, label: &str, size: u64) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Creates and imports the app's shared resources at render size.
pub fn import_resources(graph: &mut FrameGraph, gpu: &GpuContext, w: u32, h: u32) {
    use wgpu::TextureUsages as U;
    // render-core's `vis::create_resources` makes `vis.depth` without COPY_DST; the bridge
    // copies terrain's depth into it, so the app imports its own (same name and format).
    graph.import_texture(VIS_DEPTH, texture(gpu, "vis.depth", w, h, wgpu::TextureFormat::Depth32Float, U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC | U::COPY_DST));
    stw_render_core::taau::import_motion(graph, gpu, w, h);
    // COPY_DST: `render.taau` copies its resolved frame back into it.
    graph.import_texture(COLOR_HDR, texture(gpu, "color.hdr", w, h, wgpu::TextureFormat::Rgba16Float, U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC | U::COPY_DST));
    // RENDER_ATTACHMENT: grass (grass-0002) draws over it after the bridge.
    graph.import_texture(SURFACE_LDR, texture(gpu, "app.surface_ldr", w, h, stw_terrain::gpu::COLOR_FORMAT, U::TEXTURE_BINDING | U::COPY_DST | U::RENDER_ATTACHMENT));
    let buf = |label: &str, size: u64, usage| gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
    graph.import_buffer(OVERLAY_TEXT, buf("app.overlay_text", (COLS * ROWS * 4) as u64, wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST));
}

// ------------------------------------------------------------------ terrain bridge

/// Lets the shared frame use terrain's own targets instead of copies of them: `vis.depth`
/// becomes `terrain.depth`, and with `color` also `app.surface_ldr` becomes `terrain.color`.
/// Call before any pass builds a bind group. The order is safe because every pass that writes
/// the `terrain.*` name runs before `app.terrain_bridge` (which reads it), and every other pass
/// that touches the shared name runs after it. Wrong as soon as a pass after the bridge reads the
/// `terrain.*` name and expects it without what was drawn since (rivers and wetland do for the depth,
/// materials for the colour under grass): the caller decides. `STW_BRIDGE_ALIAS=0`: copies.
pub fn alias_terrain_targets(graph: &mut FrameGraph, depth: bool, color: bool) {
    if std::env::var("STW_BRIDGE_ALIAS").as_deref() == Ok("0") {
        return;
    }
    for (on, from, to) in [(depth, stw_terrain::gpu::DEPTH, VIS_DEPTH), (color, stw_terrain::gpu::COLOR, SURFACE_LDR)] {
        if on {
            let t = graph.resources().texture(from).clone();
            graph.import_texture(to, t);
        }
    }
}

/// `app.terrain_bridge` (copy): `terrain.depth` to `vis.depth` and `terrain.color` to
/// `app.surface_ldr`, unless [`alias_terrain_targets`] made them one texture. Exists because terrain's forward pass writes its own targets
/// instead of render-core's visibility buffer (terrain README, "Rendering"). Goes away
/// when terrain draws through `vis.buffer` (contract request in the app README).
pub struct TerrainBridge;

impl Pass for TerrainBridge {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "app.terrain_bridge",
            kind: PassKind::Copy,
            reads: &[stw_terrain::gpu::COLOR, stw_terrain::gpu::DEPTH],
            writes: &[VIS_DEPTH, SURFACE_LDR, stw_render_core::taau::MOTION],
            max_dispatches: 0,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let r = ctx.resources;
        let (src_c, src_d) = (r.texture(stw_terrain::gpu::COLOR), r.texture(stw_terrain::gpu::DEPTH));
        let (dst_c, dst_d) = (r.texture(SURFACE_LDR), r.texture(VIS_DEPTH));
        let size = src_c.size();
        let enc = ctx.encoder();
        for (src, dst) in [(src_c, dst_c), (src_d, dst_d)] {
            if src != dst {
                enc.copy_texture_to_texture(src.as_image_copy(), dst.as_image_copy(), size);
            }
        }
        // The terrain stands still; plants drawn after it write their own motion.
        enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("vis.motion clear"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: r.view(stw_render_core::taau::MOTION),
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    }
}

// ------------------------------------------------------------------ surface resolve

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ResolveParams {
    /// rgb: radiance per unit of terrain's shaded value, times `pre_exposure`
    /// (`engine::Lighting::scale`); w: 1 applies `light.sun_vis`, 0 ignores it.
    pub scale: [f32; 4],
    /// Camera-relative clip to position (`vis.depth` to the depth-derivative normal).
    pub inv_view_proj: [[f32; 4]; 4],
    /// xyz: unit direction to the sun terrain shades with.
    pub sun: [f32; 4],
    /// rgb: terrain's direct-sun weight per channel (`sun_intensity x tint`).
    pub sun_w: [f32; 4],
    /// rgb: terrain's sky weight per channel (`Look::sky`).
    pub sky_w: [f32; 4],
    /// xyz: camera position (ECEF, f32): a pixel's local up is its geocentric direction
    /// (within 0.2 deg of geodetic; it only enters a weight).
    pub camera: [f32; 4],
    pub substrate: [f32; 4],
    /// x: 1 applies `terrain_micro.surface` and `terrain_micro.material` (`--micro`);
    /// y: 1 applies `materials.albedo` and `materials.normal` (`--materials`).
    pub micro: [f32; 4],
    /// x: 1 mixes `snow_ice.surface` over terrain's shade (`--snow`, snow-ice-0001).
    pub snow: [f32; 4],
    /// x: 1 shades `trees_broadleaf.surface` where a tree was drawn (`--trees`);
    /// y: 1 reads `grass.surface` (`--grass`).
    pub trees: [f32; 4],
    /// x: 1 unmixes terrain's albedo into rock and the rest with `geology.rock` (`--rock`,
    /// geology-0001); y: 1 shows the rock cover (debug).
    pub rock: [f32; 4],
    /// Per lithology id: the rock albedo end member (linear rgb), w 1 where measured.
    pub rock_rgb: [[f32; 4]; 9],
    /// atmosphere-0017: x step (m) of `sun_h`, y the camera's height above the atmosphere's
    /// ground (m), z 1 scales terrain's and rock's direct sun by `sun_h` at the pixel's height,
    /// w the camera's geocentric distance (m, f32). The pixel's height is y plus its distance
    /// from the centre minus w: relative, because the atmosphere's sphere (the nadir's Gaussian
    /// radius) is not the ellipsoid, km apart at 40 N.
    pub sun_h_info: [f32; 4],
    /// Direct sun at heights 0, step, 2 step, ... above the ground over the sun at the
    /// ground (rgb ratio per channel; `stw_atmosphere::sun_by_height`).
    pub sun_h: [[f32; 4]; SUN_H_N],
    pub block_local: [f32; 4],
    pub block_sun: [[f32; 4]; 4],
    pub tree_sun: [[f32; 4]; 4],
    pub tree_far: [[f32; 4]; 4],
    /// The trees' fine sun map (ADR 0135).
    pub tree_near: [[f32; 4]; 4],
    pub sky_lobe: [[f32; 4]; 9],
    pub sky_rest: [f32; 4],
    pub roots: [[f32; 4]; 16],
    pub woodland: stw_grass::Woodland,
    pub duff: [f32; 4],
    pub runoff: [f32; 4],
    pub runoff_e: [f32; 4],
    pub runoff_n: [f32; 4],
    pub rain: [f32; 4],
    pub shower: [f32; 4],
    pub alpine: crate::alpine::Frame,
}

/// Entries of `ResolveParams::sun_h` (0 to 3.75 km in 250 m steps).
pub const SUN_H_N: usize = 16;
pub const SUN_H_STEP_M: f64 = 250.0;

/// `app.surface_resolve` (raster into `color.hdr`): the material-resolve placeholder.
/// Turns terrain's 8-bit Lambert shade (sun plus sky light, set up per frame by
/// `engine::Lighting`) into radiance: albedo / pi x (E_sun cos + E_sky), with the direct
/// sun part times `light.sun_vis`. Terrain's shade is `S n.l + K f(n)` per channel; the
/// resolve recomputes both weights from the depth-derivative normal and scales the shade
/// by `(S n.l v + K f) / (S n.l + K f)`, so v = 1 leaves it exact whatever the normal and
/// v = 0 keeps the sky part. Sky pixels are written black; `atmosphere.composite` fills
/// them and applies aerial perspective.
///
/// With `--micro` (terrain-micro-0003) it also reads the ground detail: where
/// `terrain_micro.material.a >= 0` the albedo is terrain's (shade over its own weights)
/// times the ground's albedo ratio, shaded with the ground's normal, and the direct sun
/// is times the ground's sun factor. Without it, 1 x 1 stand-ins are bound instead.
///
/// With `--grass` it reads `grass.surface` (see `stw_grass`): the blade-covered fraction of a
/// pixel keeps grass's own shade with light.sun_vis on its direct share (no ground detail, no
/// depth-derivative normal), and ground detail applies only to the ground the canopy leaves
/// uncovered.
pub struct SurfaceResolve {
    alpine: wgpu::TextureView,
    runoff: wgpu::TextureView,
    substrate: wgpu::TextureView,
    substrate_sampler: wgpu::Sampler,
    /// Array view for the far tree shadow while there are no trees.
    no_far: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    pub params: wgpu::Buffer,
    bind: Option<(u64, wgpu::BindGroup)>,
    /// None: the micro textures come from the graph.
    stand_in: Option<wgpu::TextureView>,
    micro: bool,
    /// `--snow`: `snow_ice.surface` comes from the graph (else the 1 x 1 stand-in).
    snow: bool,
    /// None: the materials textures come from the graph (`--materials`).
    mat_stand_in: Option<wgpu::TextureView>,
    /// `--trees`: `trees_broadleaf.surface` comes from the graph (else the stand-in).
    trees: bool,
    /// `--grass`: `grass.surface` comes from the graph (else the stand-in).
    grass: bool,
    /// `--forest`: `trees_conifer.stand` comes from the graph (else the stand-in).
    forest: bool,
    /// `--rock`: `geology.rock` comes from the graph (else the stand-in: no rock).
    rock: bool,
    /// `--shrubs`: `shrubs.surface` comes from the graph (else the stand-in).
    shrubs: bool,
    /// `season.ground` comes from the graph (else the stand-in).
    season: bool,
    reads: &'static [ResourceId],
}

impl SurfaceResolve {
    #[allow(clippy::too_many_arguments)]
    pub fn new(gpu: &GpuContext, m: &wgpu::ShaderModule, runoff: Option<&wgpu::Texture>, alpine: wgpu::TextureView, micro: bool, snow: bool, materials: bool, trees: bool, grass: bool, forest: bool, rock: bool, shrubs: bool, season: bool) -> Self {
        let stand_in = (!micro || !snow || !trees || !grass || !forest || !rock || !shrubs || !season).then(|| {
            texture(gpu, "app.surface_resolve.stand_in", 1, 1, wgpu::TextureFormat::Rgba16Float, wgpu::TextureUsages::TEXTURE_BINDING).create_view(&Default::default())
        });
        let mat_stand_in = (!materials).then(|| {
            texture(gpu, "app.surface_resolve.no_materials", 1, 1, wgpu::TextureFormat::Rgba16Float, wgpu::TextureUsages::TEXTURE_BINDING).create_view(&Default::default())
        });
        use wgpu::util::DeviceExt;
        let (width, height, levels, data) = if let Some(path) = std::env::var_os("STW_OLYMPUS_SUBSTRATE").or_else(|| std::env::var_os("STW_SUNDIAL")) {
            let data = std::fs::read(path).expect("Study substrate grid");
            assert_eq!(data.len(), (0..4).map(|i| 4 * (3000usize >> i) * (2000usize >> i)).sum::<usize>());
            (3000, 2000, 4, data)
        } else {
            (1, 1, 1, vec![0; 4])
        };
        let substrate = gpu.device.create_texture_with_data(
            &gpu.queue,
            &wgpu::TextureDescriptor {
                label: Some("Study substrate grid"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: levels,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &data,
        );
        Self {
            alpine,
            runoff: runoff.unwrap_or(&substrate).create_view(&Default::default()),
            substrate: substrate.create_view(&Default::default()),
            no_far: substrate.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() }),
            substrate_sampler: gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                min_filter: wgpu::FilterMode::Linear,
                mag_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            pipeline: fullscreen_pipeline(gpu, m, "app.surface_resolve", "resolve_fs", wgpu::TextureFormat::Rgba16Float),
            params: uniform(gpu, "app.surface_resolve.params", std::mem::size_of::<ResolveParams>() as u64),
            bind: None,
            stand_in,
            snow,
            micro,
            mat_stand_in,
            reads: resolve_reads(micro, snow, materials, trees, grass, forest, rock, shrubs, season),
            trees,
            grass,
            forest,
            rock,
            shrubs,
            season,
        }
    }
}

/// The resolve's graph reads for a flag set (built once per engine; `PassDesc` wants 'static).
#[allow(clippy::too_many_arguments)]
fn resolve_reads(micro: bool, snow: bool, materials: bool, trees: bool, grass: bool, forest: bool, rock: bool, shrubs: bool, season: bool) -> &'static [ResourceId] {
    let mut v = vec![SURFACE_LDR, VIS_DEPTH, LIGHT_SUN_VIS, stw_lighting_gi::resources::LIGHT_SKY_VIS, stw_terrain::gpu::NORMAL];
    if micro {
        v.extend([stw_terrain_micro::SURFACE, stw_terrain_micro::MATERIAL]);
    }
    if snow {
        v.extend([stw_snow_ice::SURFACE, stw_snow_ice::GROUND]);
    }
    if materials {
        v.extend([stw_materials::ALBEDO, stw_materials::NORMAL]);
    }
    if crate::blocks::enabled() { v.extend([crate::blocks::SUN_DEPTH, crate::blocks::STONE]); }
    if trees {
        v.push(stw_trees_broadleaf::SURFACE);
        if stw_trees_broadleaf::pass::tree_shadows() {
            v.push(stw_trees_broadleaf::pass::SUN_DEPTH);
            v.push(stw_trees_broadleaf::pass::SUN_NEAR);
            v.push(stw_trees_broadleaf::far_shadow::FAR_SHADOW);
        }
    }
    if grass {
        v.push(stw_grass::GRASS_SURFACE);
    }
    if forest {
        v.push(stw_trees_conifer_stand::FOREST_SURFACE);
    }
    if shrubs {
        v.push(stw_shrubs::SHRUBS_SURFACE);
    }
    if season {
        v.push(stw_ecology::season::SEASON_GROUND);
    }
    if rock {
        v.extend([stw_geology::ROCK, stw_geology::ROCK_ALBEDO, stw_geology::ROCK_NORMAL]);
        if !crate::blocks::enabled() && std::env::var("STW_TALUS").as_deref() != Ok("0") { v.push(stw_terrain_micro::TALUS_SUN); }
    }
    Box::leak(v.into_boxed_slice())
}

const RESOLVE_TARGET: &[ColorTarget] = &[ColorTarget { id: COLOR_HDR, clear: Some(wgpu::Color::BLACK) }];

impl Pass for SurfaceResolve {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "app.surface_resolve",
            kind: PassKind::Raster(RasterTargets { color: RESOLVE_TARGET, depth: None }),
            reads: self.reads,
            writes: &[],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let dv = depth_view(r.texture(VIS_DEPTH));
            let (ms, mm) = match (self.micro, &self.stand_in) {
                (false, Some(v)) => (v, v),
                _ => (r.view(stw_terrain_micro::SURFACE), r.view(stw_terrain_micro::MATERIAL)),
            };
            let (sn, sg) = match (self.snow, &self.stand_in) {
                (false, Some(v)) => (v, v),
                _ => (r.view(stw_snow_ice::SURFACE), r.view(stw_snow_ice::GROUND)),
            };
            let (ma, mn) = match &self.mat_stand_in {
                Some(v) => (v, v),
                None => (r.view(stw_materials::ALBEDO), r.view(stw_materials::NORMAL)),
            };
            let tr = match (self.trees, &self.stand_in) {
                (false, Some(v)) => v,
                _ => r.view(stw_trees_broadleaf::SURFACE),
            };
            let gr = match (self.grass, &self.stand_in) {
                (false, Some(v)) => v,
                _ => r.view(stw_grass::GRASS_SURFACE),
            };
            let fo = match (self.forest, &self.stand_in) {
                (false, Some(v)) => v,
                _ => r.view(stw_trees_conifer_stand::FOREST_SURFACE),
            };
            let sh = match (self.shrubs, &self.stand_in) {
                (false, Some(v)) => v,
                _ => r.view(stw_shrubs::SHRUBS_SURFACE),
            };
            let se = match (self.season, &self.stand_in) {
                (false, Some(v)) => v,
                _ => r.view(stw_ecology::season::SEASON_GROUND),
            };
            let (rk, ra, rn) = match (self.rock, &self.stand_in) {
                (false, Some(v)) => (v, v, v),
                _ => (r.view(stw_geology::ROCK), r.view(stw_geology::ROCK_ALBEDO), r.view(stw_geology::ROCK_NORMAL)),
            };
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("app.surface_resolve"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.params.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(r.view(SURFACE_LDR)) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&dv) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(r.view(LIGHT_SUN_VIS)) },
                    wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(ms) },
                    wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(mm) },
                    wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(sn) },
                    wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(ma) },
                    wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(mn) },
                    wgpu::BindGroupEntry { binding: 13, resource: wgpu::BindingResource::TextureView(tr) },
                    wgpu::BindGroupEntry { binding: 14, resource: wgpu::BindingResource::TextureView(gr) },
                    wgpu::BindGroupEntry { binding: 15, resource: wgpu::BindingResource::TextureView(fo) },
                    wgpu::BindGroupEntry {
                        binding: 20,
                        resource: wgpu::BindingResource::TextureView(r.view(stw_lighting_gi::resources::LIGHT_SKY_VIS)),
                    },
                    wgpu::BindGroupEntry { binding: 21, resource: wgpu::BindingResource::TextureView(r.view(stw_terrain::gpu::NORMAL)) },
                    wgpu::BindGroupEntry { binding: 25, resource: wgpu::BindingResource::TextureView(sg) },
                    wgpu::BindGroupEntry { binding: 22, resource: wgpu::BindingResource::TextureView(rk) },
                    wgpu::BindGroupEntry { binding: 23, resource: wgpu::BindingResource::TextureView(ra) },
                    wgpu::BindGroupEntry { binding: 24, resource: wgpu::BindingResource::TextureView(rn) },
                    wgpu::BindGroupEntry { binding: 26, resource: wgpu::BindingResource::TextureView(sh) },
                    wgpu::BindGroupEntry { binding: 40, resource: wgpu::BindingResource::TextureView(se) },
                    wgpu::BindGroupEntry { binding: 38, resource: wgpu::BindingResource::TextureView(&self.alpine) },
                    wgpu::BindGroupEntry { binding: 34, resource: wgpu::BindingResource::TextureView(&self.runoff) },
                    wgpu::BindGroupEntry { binding: 27, resource: wgpu::BindingResource::TextureView(&self.substrate) },
                    wgpu::BindGroupEntry { binding: 33, resource: wgpu::BindingResource::TextureView(
                        if self.reads.contains(&crate::blocks::STONE) { r.view(crate::blocks::STONE) } else { tr }
                    ) },
                    wgpu::BindGroupEntry { binding: 32, resource: wgpu::BindingResource::TextureView(
                        if self.reads.contains(&crate::blocks::SUN_DEPTH) { r.view(crate::blocks::SUN_DEPTH) }
                        else if self.reads.contains(&stw_terrain_micro::TALUS_SUN) { r.view(stw_terrain_micro::TALUS_SUN) } else { &dv }
                    ) },
                    wgpu::BindGroupEntry { binding: 29, resource: wgpu::BindingResource::TextureView(
                        if self.reads.contains(&stw_trees_broadleaf::pass::SUN_DEPTH) { r.view(stw_trees_broadleaf::pass::SUN_DEPTH) } else { &dv }
                    ) },
                    wgpu::BindGroupEntry { binding: 36, resource: wgpu::BindingResource::TextureView(
                        if self.reads.contains(&stw_trees_broadleaf::pass::SUN_NEAR) { r.view(stw_trees_broadleaf::pass::SUN_NEAR) } else { &dv }
                    ) },
                    wgpu::BindGroupEntry { binding: 28, resource: wgpu::BindingResource::Sampler(&self.substrate_sampler) },
                    wgpu::BindGroupEntry { binding: 35, resource: wgpu::BindingResource::TextureView(
                        if self.reads.contains(&stw_trees_broadleaf::far_shadow::FAR_SHADOW) { r.view(stw_trees_broadleaf::far_shadow::FAR_SHADOW) } else { &self.no_far }
                    ) },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let mut e = ctx.raster();
        e.set_pipeline(&self.pipeline);
        e.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        e.draw(0..3, 0..1);
    }
}


// ------------------------------------------------------------------ sky SH9 readback

const FREE: u8 = 0;
const COPIED: u8 = 1;
const MAPPING: u8 = 2;
const READY: u8 = 3;

/// Three mapped copies of `atmosphere.sky_sh9` (9 x vec4, W m^-2 sr^-1 without
/// `pre_exposure`), read 1 to 3 frames late without waiting, like camera-optics'
/// histogram. The app needs the sky irradiance on the CPU because terrain's forward
/// shade takes its sky light as a `Look` constant (contract request 2).
pub struct Sh9Ring {
    /// Buffer, state and the frame its copy was recorded in.
    bufs: Vec<(wgpu::Buffer, Arc<AtomicU8>, Cell<u64>)>,
    pending: Cell<Option<usize>>,
}

impl Sh9Ring {
    pub fn new(gpu: &GpuContext) -> Rc<Self> {
        let bufs = (0..3)
            .map(|_| {
                let b = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("app.sky_sh9_readback"),
                    size: stw_atmosphere::sky_pass::SKY_SH9_BYTES,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                (b, Arc::new(AtomicU8::new(FREE)), Cell::new(0))
            })
            .collect();
        Rc::new(Self { bufs, pending: Cell::new(None) })
    }

    /// Call after `run_frame`: maps the copy recorded this frame.
    pub fn after_frame(&self) {
        if let Some(k) = self.pending.take() {
            let (buf, state, _) = &self.bufs[k];
            state.store(MAPPING, Ordering::SeqCst);
            let st = state.clone();
            buf.slice(..).map_async(wgpu::MapMode::Read, move |r| st.store(if r.is_ok() { READY } else { FREE }, Ordering::SeqCst));
        }
    }

    /// The newest coefficients that have arrived (rgb per coefficient), if any.
    pub fn poll(&self, gpu: &GpuContext) -> Option<[[f32; 3]; 9]> {
        let _ = gpu.device.poll(wgpu::PollType::Poll);
        let ready: Vec<_> = self.bufs.iter().filter(|b| b.1.load(Ordering::SeqCst) == READY).collect();
        let newest = newest(ready.iter().map(|b| b.2.get()));
        let mut out = None;
        for (k, (buf, state, _)) in ready.into_iter().enumerate() {
            if Some(k) == newest {
                let v: Vec<[f32; 4]> = bytemuck::cast_slice(&buf.slice(..).get_mapped_range().expect("mapped")).to_vec();
                out = Some(std::array::from_fn(|i| [v[i][0], v[i][1], v[i][2]]));
            }
            buf.unmap();
            state.store(FREE, Ordering::SeqCst);
        }
        out
    }
}

/// Index of the latest frame.
fn newest(frames: impl Iterator<Item = u64>) -> Option<usize> {
    frames.enumerate().max_by_key(|&(_, f)| f).map(|(k, _)| k)
}

/// `app.sky_sh9_readback` (copy): `atmosphere.sky_sh9` into a free ring buffer.
pub struct Sh9Readback(pub Rc<Sh9Ring>);

impl Pass for Sh9Readback {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "app.sky_sh9_readback",
            kind: PassKind::Copy,
            reads: &[stw_atmosphere::sky_pass::SKY_SH9],
            writes: &[],
            max_dispatches: 0,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let Some(k) = self.0.bufs.iter().position(|(_, s, _)| s.load(Ordering::SeqCst) == FREE) else { return };
        let (buf, state, frame) = &self.0.bufs[k];
        frame.set(ctx.frame_index);
        let src = ctx.resources.buffer(stw_atmosphere::sky_pass::SKY_SH9);
        ctx.encoder().copy_buffer_to_buffer(src, 0, buf, 0, stw_atmosphere::sky_pass::SKY_SH9_BYTES);
        state.store(COPIED, Ordering::SeqCst);
        self.0.pending.set(Some(k));
    }
}

// ------------------------------------------------------------------ placeholders

/// A layer that The Dive needs but that has no pass in the engine yet.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub name: &'static str,
    /// Layers that will fill the slot.
    pub owners: &'static str,
    /// GPU ms line (source in `source`).
    pub budget_ms: f64,
    pub source: &'static str,
    /// What exists today and where it lives.
    pub status: &'static str,
    reads: &'static [ResourceId],
    writes: &'static [ResourceId],
}

/// Placeholder slots in frame-anatomy order (ARCHITECTURE.md section 6, ADR 0011).
/// Declared resources place them where the real passes will sit.
pub const SLOTS: &[Slot] = &[
    Slot {
        name: "vegetation.envelope",
        owners: "ecology trees-conifer grass shrubs flowers",
        budget_ms: 3.0,
        source: "ADR 0017 (3.9 below 1 km with the clouds split)",
        status: "spikes S12 S13 S14 only",
        reads: &[],
        writes: &[VIS_DEPTH],
    },
    Slot {
        name: "terrain_micro.raster",
        owners: "terrain-micro (M0)",
        budget_ms: 0.1,
        source: "ADR 0017 rocks and other geometry",
        status: "not specced; S10 ground spike",
        reads: &[],
        writes: &[VIS_DEPTH],
    },
    Slot {
        name: "water.surface",
        owners: "water-lakes ocean",
        budget_ms: 0.4,
        source: "ADR 0017 frame plan",
        status: "ocean-0005 open",
        reads: &[LIGHT_SUN_VIS, VIS_DEPTH, COLOR_HDR],
        writes: &[COLOR_HDR],
    },
    Slot {
        name: "clouds.march",
        owners: "clouds",
        budget_ms: 1.5,
        source: "ARCHITECTURE 6 (0.6 below 1 km proposed)",
        status: "clouds-0006 merged: --clouds (over budget, off by default)",
        reads: &[VIS_DEPTH, COLOR_HDR],
        writes: &[COLOR_HDR],
    },
    Slot {
        name: "render.taau",
        owners: "render-core",
        budget_ms: 0.3,
        source: "render-core README (post 0.7)",
        status: "render-core-0012: --taa on fills it (on for the live --stand profile)",
        reads: &[COLOR_HDR],
        writes: &[COLOR_HDR],
    },
];

/// Timing group of every placeholder (they are empty; the group measures their overhead).
pub const PLACEHOLDER_GROUP: &str = "placeholders";

pub struct Placeholder(pub &'static Slot);

impl Pass for Placeholder {
    fn desc(&self) -> PassDesc {
        PassDesc { name: self.0.name, kind: PassKind::Compute, reads: self.0.reads, writes: self.0.writes, max_dispatches: 0 }
    }
    fn record(&mut self, _ctx: &mut PassContext) {}
}

// ------------------------------------------------------------------ present + overlay

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct PresentParams {
    /// (source w, h, destination w, h)
    pub dims: [u32; 4],
    /// (text columns, rows, overlay pixel scale, 1 if the target encodes sRGB itself)
    pub text: [u32; 4],
}

/// Where `app.present` draws this frame (the swapchain image, or an offscreen target).
pub type PresentTarget = Rc<RefCell<Option<(wgpu::TextureView, u32, u32)>>>;

/// `app.present` (copy kind, so it can open its own render pass on a target that is
/// not a graph resource; importing the swapchain image every frame would bump the
/// graph generation and rebuild every bind group): `color.display` scaled to the
/// target, plus the overlay text.
pub struct Present {
    pipeline: wgpu::RenderPipeline,
    params: wgpu::Buffer,
    font: wgpu::Buffer,
    pub target: PresentTarget,
    srgb: bool,
    src: (u32, u32),
    bind: Option<(u64, wgpu::BindGroup)>,
    pub overlay: Rc<Cell<bool>>,
}

impl Present {
    pub fn new(gpu: &GpuContext, m: &wgpu::ShaderModule, format: wgpu::TextureFormat, src: (u32, u32)) -> Self {
        use wgpu::util::DeviceExt;
        let font = gpu.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("app.font"),
            contents: bytemuck::cast_slice(&font_words()),
            usage: wgpu::BufferUsages::STORAGE,
        });
        Self {
            pipeline: fullscreen_pipeline(gpu, m, "app.present", "present_fs", format),
            params: uniform(gpu, "app.present.params", std::mem::size_of::<PresentParams>() as u64),
            font,
            target: Rc::new(RefCell::new(None)),
            srgb: format.remove_srgb_suffix() != format,
            src,
            bind: None,
            overlay: Rc::new(Cell::new(true)),
        }
    }
}

impl Pass for Present {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "app.present", kind: PassKind::Copy, reads: &[COLOR_DISPLAY, OVERLAY_TEXT], writes: &[], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let Some((view, w, h)) = self.target.borrow_mut().take() else { return };
        let scale = if self.overlay.get() { (h / 540).max(1) } else { 0 };
        let p = PresentParams { dims: [self.src.0, self.src.1, w, h], text: [COLS as u32, ROWS as u32, scale, self.srgb as u32] };
        ctx.gpu.queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&p));
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("app.present"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 3, resource: self.params.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(r.view(COLOR_DISPLAY)) },
                    wgpu::BindGroupEntry { binding: 5, resource: r.binding(OVERLAY_TEXT) },
                    wgpu::BindGroupEntry { binding: 6, resource: self.font.as_entire_binding() },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let bg = &self.bind.as_ref().unwrap().1;
        let mut pass = ctx.encoder().begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("app.present"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, bg, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_newest_readback_wins_whatever_its_buffer() {
        // buffers are reused in any order: buffer 0 can hold a later frame than 1 and 2
        assert_eq!(super::newest([12, 10, 11].into_iter()), Some(0));
        assert_eq!(super::newest([].into_iter()), None);
    }
}
