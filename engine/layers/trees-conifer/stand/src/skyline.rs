//! Trees above the terrain's own edges (ADR 0141): `trees_conifer.crests`, `trees_conifer.crest_stand`,
//! `trees_conifer.skyline` and `trees_conifer.skyline_over`, after the sky, the haze and the
//! clouds and before the temporal filter. Method in `shaders/skyline.slang`. The trees are the
//! stand's own (its uniforms, forms, tree map and community field), so nothing is placed here.

use std::rc::Rc;

use stw_atmosphere::sky_pass::{CONSUMER_READS, consumer_bind_group, consumer_layout};
use stw_render_core::{ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, Resources, vis::VIS_DEPTH};

use stw_ecology::season::{SEASON_CANOPY, SEASON_GROUND};

use crate::pass::{GEOLOGY_ROCK, LIGHT_SKY_VIS, LIGHT_SUN_VIS, SNOW_GROUND, SURFACE_LDR, Shared, Stand, tv};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/skyline.spv"));
pub const PASSES: [&str; 4] = ["trees_conifer.crests", "trees_conifer.skyline", "trees_conifer.skyline_over", "trees_conifer.crest_stand"];
/// Crests kept per screen column (CREST_SLOTS in the shader).
const SLOTS: u32 = 8;

const CRESTS: ResourceId = ResourceId::Shared("trees_conifer.crests");
/// Three texels per column and slot: the stand at each crest.
const STANDS: ResourceId = ResourceId::Shared("trees_conifer.crest_stands");
const SKYLINE: ResourceId = ResourceId::Shared("trees_conifer.skyline");
/// `vis.depth` with the skyline trees in it (R32Float, reversed Z), for passes after them.
pub const FRONT_DEPTH: ResourceId = ResourceId::Shared("trees_conifer.front_depth");
const COLOR_HDR: ResourceId = ResourceId::Shared("color.hdr");
const CLOUD_RADIANCE: ResourceId = ResourceId::Shared("clouds.radiance");
const CLOUD_AUX: ResourceId = ResourceId::Shared("clouds.march_aux");

impl Stand {
    /// Adds the passes. Register after the clouds' composite and before the temporal filter.
    /// `clouds`: the cloud passes run.
    pub fn add_skyline(&self, gpu: &GpuContext, graph: &mut FrameGraph, clouds: bool) {
        let dev = &gpu.device;
        let sh = &self.shared;
        let module = gpu.shader_module("trees_conifer_skyline", SPIRV);
        use wgpu::TextureFormat as F;
        use wgpu::TextureUsages as U;
        for (id, height, format, usage) in [
            (CRESTS, sh.height + SLOTS, F::R32Uint, U::STORAGE_BINDING),
            (STANDS, 3 * SLOTS, F::Rgba16Float, U::STORAGE_BINDING),
            (SKYLINE, sh.height, F::Rgba16Float, U::STORAGE_BINDING),
            (FRONT_DEPTH, sh.height, F::R32Float, U::RENDER_ATTACHMENT),
        ] {
            graph.import_texture(id, dev.create_texture(&wgpu::TextureDescriptor {
                label: Some(id.name()),
                size: wgpu::Extent3d { width: sh.width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: usage | U::TEXTURE_BINDING | U::COPY_SRC,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }));
        }
        let compute = |entry: &str, layout: Option<&wgpu::PipelineLayout>| {
            dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout,
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        // The atmosphere's set needs its own explicit layout, so all three sets get one.
        // A binding added to stand.slang has to be added here and in SkylinePass::record too, or the
        // pipeline fails at start. Bindings 30 to 36 are skyline.slang's own.
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::COMPUTE, ty, count: None };
        let tex = |binding, sample_type| {
            entry(binding, wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false })
        };
        let buffer = |binding, ty| entry(binding, wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None });
        let read = wgpu::BufferBindingType::Storage { read_only: true };
        let mut set0 = vec![buffer(0, wgpu::BufferBindingType::Uniform), buffer(4, read), buffer(7, read), tex(31, wgpu::TextureSampleType::Uint)];
        set0.extend([1, 2, 3, 6, 8, 9, 10, 11, 32, 33, 34, 36].map(|b| tex(b, wgpu::TextureSampleType::Float { filterable: false })));
        set0.push(entry(5, wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: F::Rgba16Float, view_dimension: wgpu::TextureViewDimension::D2 }));
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(PASSES[1]), entries });
        let sets = [layout(&set0), layout(&[buffer(0, read), buffer(1, read), buffer(2, read)]), consumer_layout(dev)];
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(PASSES[1]), bind_group_layouts: &[Some(&sets[0]), Some(&sets[1]), Some(&sets[2])], ..Default::default() });

        let target = |format, blend| Some(wgpu::ColorTargetState { format, blend, write_mask: wgpu::ColorWrites::ALL });
        let over = wgpu::BlendState {
            color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
            alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
        };
        let draw = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(PASSES[2]),
            layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: Some("skyline_vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("skyline_fs"),
                compilation_options: Default::default(),
                targets: &[target(F::Rgba16Float, Some(over)), target(F::R32Float, None)],
            }),
            multiview_mask: None,
            cache: None,
        });
        let mut reads = vec![VIS_DEPTH, SURFACE_LDR, LIGHT_SUN_VIS, LIGHT_SKY_VIS, SEASON_CANOPY, SEASON_GROUND, CRESTS];
        reads.extend(self.instances.then_some(TREE_INSTANCES));
        reads.extend(sh.rock.map(|_| GEOLOGY_ROCK));
        reads.extend(sh.snow.then_some(SNOW_GROUND));
        reads.extend(clouds.then_some([CLOUD_RADIANCE, CLOUD_AUX]).into_iter().flatten());
        reads.extend(CONSUMER_READS);
        let crests = CrestPass { shared: sh.clone(), pipeline: compute("crest_main", None), trees: self.instances, bind: None };
        let mut skyline_reads = reads.clone();
        skyline_reads.push(STANDS);
        let pass = |entry: &str, of_crests, reads: Vec<ResourceId>| SkylinePass {
            shared: sh.clone(),
            pipeline: compute(entry, Some(&pl)),
            sets: sets.clone(),
            of_crests,
            instances: self.instances,
            reads: Box::leak(reads.into_boxed_slice()),
            clouds,
            bind: None,
        };
        let stands = pass("crest_stand", true, reads);
        let trees = pass("skyline_main", false, skyline_reads);
        graph.add_pass(Box::new(crests));
        graph.add_pass(Box::new(stands));
        graph.add_pass(Box::new(trees));
        graph.add_pass(Box::new(OverPass { pipeline: draw, bind: None }));
        for p in PASSES {
            graph.set_timing_group(p, "trees_conifer_skyline");
        }
    }
}

fn depth_view(r: &Resources) -> wgpu::TextureView {
    r.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() })
}

struct CrestPass {
    shared: Rc<Shared>,
    pipeline: wgpu::ComputePipeline,
    /// `trees_broadleaf.surface` is in the graph.
    trees: bool,
    bind: Option<(u64, wgpu::BindGroup)>,
}

const TREE_INSTANCES: ResourceId = stw_trees_broadleaf::pass::SURFACE;

impl Pass for CrestPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASSES[0], kind: PassKind::Compute, reads: if self.trees { &[VIS_DEPTH, TREE_INSTANCES] } else { &[VIS_DEPTH] }, writes: &[CRESTS], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASSES[0]),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: sh.uniforms.as_entire_binding() },
                    tv(1, &depth_view(r)),
                    tv(30, r.view(CRESTS)),
                    tv(32, if self.trees { r.view(TREE_INSTANCES) } else { &sh.rock_stand_in }),
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(sh.width.div_ceil(16), 1, 1);
    }
}

/// `crest_stand` (`of_crests`) or `skyline_main`: the same bindings, another output.
struct SkylinePass {
    shared: Rc<Shared>,
    of_crests: bool,
    pipeline: wgpu::ComputePipeline,
    sets: [wgpu::BindGroupLayout; 3],
    reads: &'static [ResourceId],
    clouds: bool,
    instances: bool,
    /// Set 0 per tree map buffer, then sets 1 and 2.
    bind: Option<(u64, [wgpu::BindGroup; 4])>,
}

impl Pass for SkylinePass {
    fn desc(&self) -> PassDesc {
        let (name, writes): (_, &[ResourceId]) = if self.of_crests { (PASSES[3], &[STANDS]) } else { (PASSES[1], &[SKYLINE]) };
        PassDesc { name, kind: PassKind::Compute, reads: self.reads, writes, max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let depth = depth_view(r);
            let dev = &ctx.gpu.device;
            let or_empty = |on: bool, id| if on { r.view(id) } else { &sh.rock_stand_in };
            let [a, b] = [0, 1].map(|k| dev.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASSES[1]),
                layout: &self.sets[0],
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: sh.uniforms.as_entire_binding() },
                    tv(1, &depth),
                    tv(2, r.view(SURFACE_LDR)),
                    tv(3, r.view(LIGHT_SUN_VIS)),
                    wgpu::BindGroupEntry { binding: 4, resource: sh.forms.as_entire_binding() },
                    tv(5, r.view(if self.of_crests { STANDS } else { SKYLINE })),
                    tv(6, r.view(LIGHT_SKY_VIS)),
                    wgpu::BindGroupEntry { binding: 7, resource: sh.trees[k].as_entire_binding() },
                    tv(8, or_empty(sh.rock.is_some(), GEOLOGY_ROCK)),
                    tv(9, or_empty(sh.snow, SNOW_GROUND)),
                    tv(10, r.view(SEASON_CANOPY)),
                    tv(11, r.view(SEASON_GROUND)),
                    tv(31, r.view(CRESTS)),
                    tv(32, or_empty(self.instances, TREE_INSTANCES)),
                    tv(33, or_empty(self.clouds, CLOUD_RADIANCE)),
                    tv(34, or_empty(self.clouds, CLOUD_AUX)),
                    tv(36, or_empty(!self.of_crests, STANDS)),
                ],
            }));
            let eco: Vec<_> = (0..3).map(|b| wgpu::BindGroupEntry { binding: b, resource: sh.eco[b as usize].as_entire_binding() }).collect();
            let c = dev.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(PASSES[1]), layout: &self.sets[1], entries: &eco });
            self.bind = Some((ctx.generation, [a, b, c, consumer_bind_group(ctx.gpu, r, &self.sets[2])]));
        }
        let b = &self.bind.as_ref().unwrap().1;
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, &b[sh.front.get()], &[]);
        c.set_bind_group(1, &b[2], &[]);
        c.set_bind_group(2, &b[3], &[]);
        c.dispatch_workgroups(sh.width.div_ceil(8), if self.of_crests { SLOTS.div_ceil(8) } else { sh.height.div_ceil(8) }, 1);
    }
}

struct OverPass {
    pipeline: wgpu::RenderPipeline,
    bind: Option<(u64, wgpu::BindGroup)>,
}

const OVER_TARGETS: &[ColorTarget] = &[ColorTarget { id: COLOR_HDR, clear: None }, ColorTarget { id: FRONT_DEPTH, clear: Some(wgpu::Color::TRANSPARENT) }];

impl Pass for OverPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASSES[2], kind: PassKind::Raster(RasterTargets { color: OVER_TARGETS, depth: None }), reads: &[SKYLINE, CRESTS, VIS_DEPTH], writes: &[], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASSES[2]),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[tv(1, &depth_view(r)), tv(31, r.view(CRESTS)), tv(35, r.view(SKYLINE))],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let mut r = ctx.raster();
        r.set_pipeline(&self.pipeline);
        r.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        r.draw(0..3, 0..1);
    }
}
