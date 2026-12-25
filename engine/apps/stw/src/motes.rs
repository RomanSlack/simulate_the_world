//! Seed fluff near the eye (ADR 0302): draws the lattice of `stw_atmosphere::motes`.
//! `STW_MOTES=<tufts per m3>` switches it on (0.015 beside a seeding cottonwood in June).
//! Without it no pass exists.
use crate::glue::COLOR_HDR;
use glam::{DMat4, DVec3};
use stw_atmosphere::motes::{CELL_M, FLUFF, REACH_M, SIDE, axes, lattice, threshold};
use stw_core_coords::CameraState;
use stw_render_core::{ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, vis::VIS_DEPTH};

const NAME: &str = "weather.motes";

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniform {
    vp: [[f32; 4]; 4],
    corner: [f32; 4],
    first: [u32; 4],
    drift: [f32; 4],
    screen: [f32; 4],
    sun: [f32; 4],
    beam: [f32; 4],
    sky: [f32; 4],
}

pub struct Motes {
    limit: u32,
    params: wgpu::Buffer,
    on: std::rc::Rc<std::cell::Cell<bool>>,
}

/// What lights and moves them this frame.
pub struct Air {
    /// Mean wind, east and north (m/s), and its integral since the clock's zero (m).
    pub wind: [f32; 2],
    pub travel_m: [f64; 2],
    pub time_s: f64,
    pub sun: DVec3,
    /// Pre-exposed sun irradiance, and pre-exposed sky light off a white card.
    pub beam: [f32; 3],
    pub sky: [f32; 3],
}

struct Draw {
    pipeline: wgpu::RenderPipeline,
    params: wgpu::Buffer,
    on: std::rc::Rc<std::cell::Cell<bool>>,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Motes {
    pub fn register(gpu: &GpuContext, graph: &mut FrameGraph, module: &wgpu::ShaderModule) -> Result<Option<Self>, String> {
        let Ok(spec) = std::env::var("STW_MOTES") else { return Ok(None) };
        let per_m3: f64 = spec.parse::<f64>().ok().filter(|v| (0. ..=0.015625).contains(v)).ok_or("STW_MOTES=<tufts per m3, 0 to 0.0156>")?;
        let params = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(NAME),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(NAME),
            layout: None,
            vertex: wgpu::VertexState { module, entry_point: Some("vs_motes"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("fs_motes"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let on = std::rc::Rc::new(std::cell::Cell::new(false));
        graph.add_pass(Box::new(Draw { pipeline, params: params.clone(), on: on.clone(), bind: None }));
        Ok(Some(Self { limit: threshold(per_m3), params, on }))
    }

    pub fn set_frame(&self, gpu: &GpuContext, cam: &CameraState, vp: DMat4, air: &Air) {
        self.on.set(self.limit > 0);
        let [east, north, up] = axes();
        let carried = east * air.travel_m[0] + north * air.travel_m[1] - up * FLUFF.fall_m_s * air.time_s;
        let velocity = east * f64::from(air.wind[0]) + north * f64::from(air.wind[1]) - up * FLUFF.fall_m_s;
        let (first, corner) = lattice(cam.pos, carried);
        let v4 = |v: DVec3, w: f64| v.as_vec3().extend(w as f32).to_array();
        let u = Uniform {
            vp: vp.as_mat4().to_cols_array_2d(),
            corner: v4(corner, CELL_M),
            first: [first.x as u32, first.y as u32, first.z as u32, self.limit],
            drift: v4(velocity, air.time_s.rem_euclid(4096.)),
            screen: [
                cam.viewport.x as f32,
                cam.viewport.y as f32,
                cam.near as f32,
                (0.5 * f64::from(cam.viewport.y) / (0.5 * cam.fov_y).tan()) as f32,
            ],
            sun: v4(air.sun, REACH_M),
            beam: [air.beam[0], air.beam[1], air.beam[2], (FLUFF.area_m2 * FLUFF.albedo) as f32],
            sky: [air.sky[0], air.sky[1], air.sky[2], FLUFF.asymmetry as f32],
        };
        gpu.queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&u));
    }
}

impl Pass for Draw {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: NAME,
            kind: PassKind::Raster(RasterTargets { color: &[ColorTarget { id: COLOR_HDR, clear: None }], depth: None }),
            reads: &[VIS_DEPTH],
            writes: &[],
            max_dispatches: 1,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        if !self.on.get() {
            return;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let depth = ctx.resources.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let bind = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(NAME),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.params.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&depth) },
                ],
            });
            self.bind = Some((ctx.generation, bind));
        }
        let mut r = ctx.raster();
        r.set_pipeline(&self.pipeline);
        r.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        r.draw(0..4, 0..(SIDE * SIDE * SIDE) as u32);
    }
}
