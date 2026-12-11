//! Part 2: software rasterizer for tiny triangles (visibility buffer with 64-bit atomics).

pub struct Sw {
    clear_pipe: wgpu::ComputePipeline,
    clear_bg: wgpu::BindGroup,
    raster_pipe: wgpu::ComputePipeline,
    raster_bg: wgpu::BindGroup,
    resolve_pipe: wgpu::RenderPipeline,
    resolve_bg: wgpu::BindGroup,
    pub stats: wgpu::Buffer,
}

const RASTER_WGS: u32 = 16_384; // persistent-ish grid; each workgroup loops over clusters

impl Sw {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        frame_ub: &wgpu::Buffer,
        pool: &wgpu::Buffer,
        sw_inst: &wgpu::Buffer,
        sw_args: &wgpu::Buffer,
        _depth_view: &wgpu::TextureView,
        color_fmt: wgpu::TextureFormat,
        depth_fmt: wgpu::TextureFormat,
    ) -> Self {
        let m = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("swr"),
            source: wgpu::ShaderSource::Wgsl(include_str!("swr.wgsl").into()),
        });
        let vis = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("vis"),
            size: super::W as u64 * super::H as u64 * 8,
            usage: wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let stats = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sw_stats"),
            size: 16,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cp = |entry: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: None,
                module: &m,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let clear_pipe = cp("clear");
        let raster_pipe = cp("raster");
        let bg = |layout: wgpu::BindGroupLayout, entries: &[(u32, &wgpu::Buffer)]| {
            let e: Vec<wgpu::BindGroupEntry> =
                entries.iter().map(|(b, buf)| wgpu::BindGroupEntry { binding: *b, resource: buf.as_entire_binding() }).collect();
            device.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &layout, entries: &e })
        };
        let clear_bg = bg(clear_pipe.get_bind_group_layout(0), &[(6, &vis)]);
        let raster_bg = bg(raster_pipe.get_bind_group_layout(0), &[
            (0, frame_ub),
            (1, pool),
            (2, sw_inst),
            (3, sw_args),
            (4, &vis),
            (5, &stats),
        ]);
        let resolve_pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("resolve"),
            layout: None,
            vertex: wgpu::VertexState { module: &m, entry_point: Some("fs_tri"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_fmt,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &m,
                entry_point: Some("resolve"),
                compilation_options: Default::default(),
                targets: &[Some(color_fmt.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let resolve_bg = bg(resolve_pipe.get_bind_group_layout(0), &[(0, frame_ub), (1, pool), (2, sw_inst), (7, &vis)]);
        Sw { clear_pipe, clear_bg, raster_pipe, raster_bg, resolve_pipe, resolve_bg, stats }
    }

    /// Encodes clear, software raster, and resolve. Timestamps at base, base+2, base+4.
    pub fn encode(&self, enc: &mut wgpu::CommandEncoder, qs: &wgpu::QuerySet, base: u32, color: &wgpu::TextureView, depth: &wgpu::TextureView) {
        let tsw = |b: u32| wgpu::ComputePassTimestampWrites { query_set: qs, beginning_of_pass_write_index: Some(b), end_of_pass_write_index: Some(b + 1) };
        {
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("sw_clear"), timestamp_writes: Some(tsw(base)) });
            cp.set_pipeline(&self.clear_pipe);
            cp.set_bind_group(0, &self.clear_bg, &[]);
            let groups = (super::W * super::H).div_ceil(256);
            cp.dispatch_workgroups(groups.div_ceil(16), 16, 1);
        }
        {
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("sw_raster"), timestamp_writes: Some(tsw(base + 2)) });
            cp.set_pipeline(&self.raster_pipe);
            cp.set_bind_group(0, &self.raster_bg, &[]);
            cp.dispatch_workgroups(RASTER_WGS, 1, 1);
        }
        let mut rp = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sw_resolve"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            }),
            timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                query_set: qs,
                beginning_of_pass_write_index: Some(base + 4),
                end_of_pass_write_index: Some(base + 5),
            }),
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(&self.resolve_pipe);
        rp.set_bind_group(0, &self.resolve_bg, &[]);
        rp.draw(0..3, 0..1);
    }
}
