//! The two shore passes (crate docs). Register [`Shore::new`] right after the terrain bridge and
//! [`Shore::add_ground`] after the surface resolve and before the water passes.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, mpsc};

use bytemuck::{Pod, Zeroable};
use glam::{DMat3, DMat4, DVec3};
use rayon::prelude::*;
use stw_planet_shape::cube::{finest_to_normal, normal_to_key};
use stw_planet_shape::ellipsoid::{WGS84, normal_from_geodetic};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, vis::VIS_DEPTH};

use crate::field::{Kind, PAGE, STEP, ShoreField};
use crate::scatter::{self, Item, Items, MAX_ITEMS};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shore.spv"));
pub const GEOMETRY: &str = "shore.geometry";
pub const GROUND: &str = "shore.ground";
const COLOR_HDR: ResourceId = ResourceId::Shared("color.hdr");
const SUN_VIS: ResourceId = ResourceId::Transient("light.sun_vis");
const G_ALBEDO: ResourceId = ResourceId::Shared("shore.albedo");
const G_NORMAL: ResourceId = ResourceId::Shared("shore.normal");
const G_DEPTH: ResourceId = ResourceId::Shared("shore.depth");
/// Pages along a window side, nodes along it.
const WIN_PAGES: usize = 8;
const N: usize = WIN_PAGES * PAGE;
/// Vertices per item of vs_stone_near, vs_stone_far and vs_blade.
const VERTS: [u32; 3] = [22 * 13 * 6, 9 * 5 * 6, 11 * 4 * 6];
/// Items are chosen again after this much camera movement (m).
const MOVE_M: f64 = 3.0;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct FrameU {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    cam: [f32; 4],
    sun: [f32; 4],
    up: [f32; 4],
    win: [[f32; 4]; 2],
    di: [f32; 4],
    dj: [f32; 4],
    ei: [f32; 4],
    ej: [f32; 4],
    cell: [i32; 4],
    item: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
    sky_ratio: [f32; 4],
}

/// Per-frame inputs.
#[derive(Clone, Copy, Debug)]
pub struct ShoreFrame {
    pub camera_ecef: DVec3,
    /// Camera-relative view-projection.
    pub view_proj: DMat4,
    pub px_angle: f64,
    pub sun_dir: DVec3,
    pub sun_vis: bool,
    pub pre_exposure: f64,
    pub time_s: f64,
    /// Exposed weights of sun and sky in the surface resolve, and the cloudy over the clear sky.
    pub sun_w: [f32; 3],
    pub sky_w: [f32; 3],
    pub sky_ratio: [f32; 3],
    /// Share of the land around under snow: a snowed-in bank is not drawn.
    pub snow: f32,
}

/// First page of each window.
type WinKey = (u8, [(u32, u32); 2]);

struct Built {
    win: WinKey,
    /// Texels of field_a and field_b per window, `None` inside where no water is in it, `None`
    /// outside where the window is the one already on the GPU.
    data: [Option<Option<Texels>>; 2],
    h_ref: f64,
    eye: DVec3,
    items: Items,
}
struct Texels {
    a: Vec<[f32; 4]>,
    b: Vec<[f32; 4]>,
}

struct Shared {
    geo_layout: wgpu::BindGroupLayout,
    shade_layout: wgpu::BindGroupLayout,
    atmo_layout: wgpu::BindGroupLayout,
    mark: wgpu::RenderPipeline,
    draws: [wgpu::RenderPipeline; 3],
    ground: wgpu::RenderPipeline,
    frame: wgpu::Buffer,
    items: wgpu::Buffer,
    field: [wgpu::Texture; 2],
    views: [wgpu::TextureView; 2],
    ranges: Cell<[(u32, u32); 3]>,
    active: Cell<bool>,
}

struct State {
    win: WinKey,
    filled: [bool; 2],
    h_ref: f64,
    eye: DVec3,
}

pub struct Shore {
    shared: Rc<Shared>,
    field: Arc<ShoreField>,
    state: RefCell<Option<State>>,
    pending: RefCell<Option<mpsc::Receiver<Built>>>,
    deterministic: Cell<bool>,
}

const GEO_COLOR: &[ColorTarget] = &[
    ColorTarget { id: G_ALBEDO, clear: Some(wgpu::Color::TRANSPARENT) },
    ColorTarget { id: G_NORMAL, clear: Some(wgpu::Color::TRANSPARENT) },
    ColorTarget { id: G_DEPTH, clear: Some(wgpu::Color::TRANSPARENT) },
];

fn windows(field: &ShoreField, (face, first): WinKey, h_ref: f64, keep: [bool; 2]) -> [Option<Option<Texels>>; 2] {
    std::array::from_fn(|w| (!keep[w]).then(|| {
        let pages: Vec<_> = (0..WIN_PAGES * WIN_PAGES)
            .into_par_iter()
            .map(|k| field.page((w as u8, face, first[w].0 + (k % WIN_PAGES) as u32, first[w].1 + (k / WIN_PAGES) as u32)))
            .collect();
        if pages.iter().all(Option::is_none) {
            return None;
        }
        let mut t = Texels { a: vec![[0.0; 4]; N * N], b: vec![[0.0; 4]; N * N] };
        for (k, p) in pages.iter().enumerate() {
            let Some(p) = p else { continue };
            for (m, n) in p.iter().enumerate() {
                if n.kind == Kind::None {
                    continue;
                }
                let at = (k / WIN_PAGES * PAGE + m / PAGE) * N + k % WIN_PAGES * PAGE + m % PAGE;
                t.a[at] = [(n.level - h_ref) as f32, (n.ground - h_ref) as f32, n.sd, if n.kind == Kind::Lake { 1.0 } else { 2.0 }];
                t.b[at] = [n.top, n.stony, n.drift, n.rock as u32 as f32];
            }
        }
        Some(t)
    }))
}

/// `old`: the windows on the GPU and their reference height; what they share is not built again.
fn build(field: &ShoreField, win: WinKey, ci: u64, cj: u64, eye: DVec3, h: f64, old: Option<(WinKey, f64)>) -> Built {
    let old = old.filter(|o| o.0.0 == win.0 && (o.1 - h).abs() < 200.0);
    let h_ref = old.map_or(h.round(), |o| o.1);
    let keep = [0, 1].map(|w| old.is_some_and(|o| o.0.1[w] == win.1[w]));
    Built { win, data: windows(field, win, h_ref, keep), h_ref, eye, items: scatter::build(field, win.0, ci, cj, eye, eye) }
}

impl Shore {
    /// `terrain_depth`: the terrain's own depth, already copied to `vis.depth`.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, w: u32, h: u32, field: Arc<ShoreField>, terrain_depth: ResourceId) -> Self {
        let dev = &gpu.device;
        for (id, format) in [(G_ALBEDO, wgpu::TextureFormat::Rgba16Float), (G_NORMAL, wgpu::TextureFormat::Rgba16Float), (G_DEPTH, wgpu::TextureFormat::R32Float)] {
            graph.import_texture(
                id,
                dev.create_texture(&wgpu::TextureDescriptor {
                    label: Some(id.name()),
                    size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                }),
            );
        }
        let all = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let tex = |binding, dim| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: dim, multisampled: false },
            count: None,
        };
        let buffer = |binding, uniform: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: all,
            ty: wgpu::BindingType::Buffer {
                ty: if uniform { wgpu::BufferBindingType::Uniform } else { wgpu::BufferBindingType::Storage { read_only: true } },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        use wgpu::TextureViewDimension::{D2, D2Array};
        let common = [buffer(0, true), tex(1, D2), tex(2, D2Array), tex(3, D2Array)];
        let mut geo = common.to_vec();
        geo.push(buffer(4, false));
        let mut shade = common.to_vec();
        shade.extend([5, 6, 7, 8].map(|b| tex(b, D2)));
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("shore"), entries });
        let geo_layout = layout(&geo);
        let shade_layout = layout(&shade);
        let atmo_layout = stw_atmosphere::sky_pass::consumer_layout(dev);
        let pl = |sets: &[Option<&wgpu::BindGroupLayout>]| dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("shore"), bind_group_layouts: sets, ..Default::default() });
        let geo_pl = pl(&[Some(&geo_layout)]);
        let shade_pl = pl(&[Some(&shade_layout), Some(&atmo_layout)]);
        let module = gpu.shader_module("shore", SPIRV);
        use wgpu::CompareFunction::{Always, Greater};
        let make = |vs: &str, fs: &str, geometry: Option<(wgpu::CompareFunction, bool)>| {
            let plain = |format| Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL });
            let gbuf = [plain(wgpu::TextureFormat::Rgba16Float), plain(wgpu::TextureFormat::Rgba16Float), plain(wgpu::TextureFormat::R32Float)];
            // Premultiplied over color.hdr; its alpha (rod channel, ADR 0013) is kept.
            let over = [Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba16Float,
                blend: Some(wgpu::BlendState {
                    color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
                    alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
                }),
                write_mask: wgpu::ColorWrites::ALL,
            })];
            dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(if geometry.is_some() { &geo_pl } else { &shade_pl }),
                vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: geometry.map(|(compare, write)| wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(write),
                    depth_compare: Some(compare),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState { module: &module, entry_point: Some(fs), compilation_options: Default::default(), targets: if geometry.is_some() { &gbuf } else { &over } }),
                multiview_mask: None,
                cache: None,
            })
        };
        let mark = make("vs_full", "fs_mark", Some((Always, false)));
        let draws = [("vs_stone_near", "fs_stone"), ("vs_stone_far", "fs_stone"), ("vs_blade", "fs_blade")].map(|(v, f)| make(v, f, Some((Greater, true))));
        let ground = make("vs_full", "fs_ground", None);
        let field_tex = ["shore.field_a", "shore.field_b"].map(|label| {
            dev.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 2 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
        });
        let buffer = |label, size: usize, usage| dev.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size as u64, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let shared = Rc::new(Shared {
            views: [0, 1].map(|k| field_tex[k].create_view(&wgpu::TextureViewDescriptor { dimension: Some(D2Array), ..Default::default() })),
            field: field_tex,
            frame: buffer("shore.frame", std::mem::size_of::<FrameU>(), wgpu::BufferUsages::UNIFORM),
            items: buffer("shore.items", MAX_ITEMS * std::mem::size_of::<Item>(), wgpu::BufferUsages::STORAGE),
            ranges: Default::default(),
            active: Cell::new(false),
            geo_layout,
            shade_layout,
            atmo_layout,
            mark,
            draws,
            ground,
        });
        graph.add_pass(Box::new(GeometryPass { shared: shared.clone(), terrain_depth, reads: Box::leak(Box::new([terrain_depth])), bind: None }));
        Shore { shared, field, state: Default::default(), pending: Default::default(), deterministic: Cell::new(true) }
    }

    pub fn add_ground(&self, graph: &mut FrameGraph) {
        let mut reads = vec![VIS_DEPTH, SUN_VIS, G_ALBEDO, G_NORMAL, G_DEPTH];
        reads.extend_from_slice(stw_atmosphere::sky_pass::CONSUMER_READS);
        graph.add_pass(Box::new(GroundPass { shared: self.shared.clone(), reads: Box::leak(reads.into_boxed_slice()), bind: None }));
    }

    /// Whether the last frame drew the bank.
    pub fn active(&self) -> bool {
        self.shared.active.get()
    }

    /// Near stones, far stones and blades drawn.
    pub fn drawn(&self) -> [u32; 3] {
        self.shared.ranges.get().map(|r| r.1)
    }

    pub fn set_frame(&self, gpu: &GpuContext, f: &ShoreFrame) {
        let c = f.camera_ecef;
        let (lat, lon, hc) = stw_planet_shape::ecef_to_geodetic(c);
        let sh = &self.shared;
        // Above 8 km the far window is a few pixels of shore line.
        if hc > 8_000.0 || f.snow > 0.5 {
            sh.active.set(false);
            return;
        }
        let up = normal_from_geodetic(lat, lon);
        let (k, sub) = normal_to_key(up, 32);
        let (ci, cj) = (k.i as u64, k.j as u64);
        let first = |w: usize| {
            let side = STEP[w] * PAGE as u64;
            let at = |x: u64| ((x + side / 2) / side).saturating_sub(WIN_PAGES as u64 / 2) as u32;
            (at(ci), at(cj))
        };
        let want: WinKey = (k.face, [first(0), first(1)]);
        self.refresh(gpu, want, ci, cj, c, hc);
        let st = self.state.borrow();
        let Some(st) = st.as_ref().filter(|s| s.filled != [false; 2] && s.win.0 == k.face) else {
            sh.active.set(false);
            return;
        };
        sh.active.set(true);
        // Metres (ECEF axes) per level-24 cell at the camera, and the inverse on the ground plane.
        let e = 1u64 << 12;
        let at = |i: u64, j: u64| WGS84.point_from_normal(finest_to_normal(k.face, i, j), hc);
        let scale = STEP[0] as f64 / (2 * e) as f64;
        let ei = (at(ci + e, cj) - at(ci - e, cj)) * scale;
        let ej = (at(ci, cj + e) - at(ci, cj - e)) * scale;
        let inv = DMat3::from_cols(ei, ej, up).inverse().transpose();
        let win = [0, 1].map(|w| {
            let o = STEP[w] * PAGE as u64;
            let x = |c: u64, s: f64, p: u32| ((c as i64 - (p as u64 * o) as i64) as f64 + s) / STEP[w] as f64;
            [x(ci, sub.x, st.win.1[w].0) as f32, x(cj, sub.y, st.win.1[w].1) as f32, 0.0, st.filled[w] as u32 as f32]
        });
        let v = |a: DVec3, w: f64| [a.x as f32, a.y as f32, a.z as f32, w as f32];
        let rn = 6_378_137.0 / (1.0 - 0.006_694_379_990_14 * lat.sin().powi(2)).sqrt();
        let pad = |a: [f32; 3]| [a[0], a[1], a[2], 0.0];
        let u = FrameU {
            view_proj: f.view_proj.as_mat4().to_cols_array_2d(),
            inv_view_proj: f.view_proj.inverse().as_mat4().to_cols_array_2d(),
            cam: v(c, f.pre_exposure),
            sun: v(f.sun_dir, f.sun_vis as u32 as f64),
            up: v(up, rn + hc),
            win,
            di: v(inv.x_axis, f.px_angle),
            dj: v(inv.y_axis, hc - st.h_ref),
            ei: v(ei, f.time_s.rem_euclid(2048.0)),
            ej: v(ej, 0.0),
            cell: [((st.win.1[0].0 as u64 * PAGE as u64) % (1 << 20)) as i32, ((st.win.1[0].1 as u64 * PAGE as u64) % (1 << 20)) as i32, 0, 0],
            item: v(st.eye - c, 0.0),
            sun_w: pad(f.sun_w),
            sky_w: pad(f.sky_w),
            sky_ratio: pad(f.sky_ratio),
        };
        gpu.queue.write_buffer(&sh.frame, 0, bytemuck::bytes_of(&u));
    }

    /// Off in live flight: a new field is taken when it is ready and the old one, which stays where
    /// it is on the ground, is drawn until then. On (films, stills): every frame waits for its own.
    pub fn set_deterministic(&self, on: bool) {
        self.deterministic.set(on);
    }

    /// Field windows and items around the camera, built on a worker thread.
    fn refresh(&self, gpu: &GpuContext, want: WinKey, ci: u64, cj: u64, eye: DVec3, hc: f64) {
        let mut pending = self.pending.borrow_mut();
        let old = self.state.borrow().as_ref().map(|s| (s.win, s.h_ref));
        let stale = self.state.borrow().as_ref().is_none_or(|s| s.eye.distance(eye) > MOVE_M || s.win != want);
        if stale && pending.is_none() {
            let field = self.field.clone();
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(build(&field, want, ci, cj, eye, hc, old));
            });
            *pending = Some(rx);
        }
        let Some(rx) = pending.as_ref() else { return };
        let got = if self.deterministic.get() { rx.recv().map_err(|_| mpsc::TryRecvError::Disconnected) } else { rx.try_recv() };
        // A worker that died leaves the way free for the next one.
        if !matches!(got, Err(mpsc::TryRecvError::Empty)) {
            *pending = None;
        }
        let Ok(b) = got else { return };
        let sh = &self.shared;
        let mut filled = self.state.borrow().as_ref().map_or([false; 2], |s| s.filled);
        for (w, t) in b.data.iter().enumerate() {
            let Some(t) = t else { continue };
            filled[w] = t.is_some();
            let Some(t) = t else { continue };
            for (tex, texels) in sh.field.iter().zip([&t.a, &t.b]) {
                gpu.queue.write_texture(
                    wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d { x: 0, y: 0, z: w as u32 }, aspect: wgpu::TextureAspect::All },
                    bytemuck::cast_slice(texels),
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(N as u32 * 16), rows_per_image: None },
                    wgpu::Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 1 },
                );
            }
        }
        let mut first = 0usize;
        let mut ranges = [(0u32, 0u32); 3];
        for (range, set) in ranges.iter_mut().zip([&b.items.near, &b.items.far, &b.items.blades]) {
            let count = set.len().min(MAX_ITEMS - first);
            if count > 0 {
                gpu.queue.write_buffer(&sh.items, (first * std::mem::size_of::<Item>()) as u64, bytemuck::cast_slice(&set[..count]));
            }
            *range = (first as u32, count as u32);
            first += count;
        }
        sh.ranges.set(ranges);
        *self.state.borrow_mut() = Some(State { win: b.win, filled, h_ref: b.h_ref, eye: b.eye });
    }
}

fn depth_only(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() })
}

fn common<'a>(sh: &'a Shared, depth: &'a wgpu::TextureView) -> Vec<wgpu::BindGroupEntry<'a>> {
    let tv = wgpu::BindingResource::TextureView;
    let e = |binding, resource| wgpu::BindGroupEntry { binding, resource };
    vec![e(0, sh.frame.as_entire_binding()), e(1, tv(depth)), e(2, tv(&sh.views[0])), e(3, tv(&sh.views[1]))]
}

struct GeometryPass {
    shared: Rc<Shared>,
    terrain_depth: ResourceId,
    reads: &'static [ResourceId],
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for GeometryPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: GEOMETRY,
            kind: PassKind::Raster(RasterTargets { color: GEO_COLOR, depth: Some(DepthTarget { id: VIS_DEPTH, clear: None }) }),
            reads: self.reads,
            writes: &[],
            max_dispatches: 4,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let depth = depth_only(ctx.resources.texture(self.terrain_depth));
            let mut entries = common(sh, &depth);
            entries.push(wgpu::BindGroupEntry { binding: 4, resource: sh.items.as_entire_binding() });
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(GEOMETRY), layout: &sh.geo_layout, entries: &entries });
            self.bind = Some((ctx.generation, bg));
        }
        let mut r = ctx.raster();
        if !sh.active.get() {
            return;
        }
        r.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        r.set_pipeline(&sh.mark);
        r.draw(0..3, 0..1);
        for ((pipe, (first, count)), verts) in sh.draws.iter().zip(sh.ranges.get()).zip(VERTS) {
            if count > 0 {
                r.set_pipeline(pipe);
                r.draw(0..verts, first..first + count);
            }
        }
    }
}

struct GroundPass {
    shared: Rc<Shared>,
    reads: &'static [ResourceId],
    bind: Option<(u64, wgpu::BindGroup, wgpu::BindGroup)>,
}

impl Pass for GroundPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: GROUND, kind: PassKind::Raster(RasterTargets { color: &[ColorTarget { id: COLOR_HDR, clear: None }], depth: None }), reads: self.reads, writes: &[], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let res = ctx.resources;
            let depth = depth_only(res.texture(VIS_DEPTH));
            let mut entries = common(sh, &depth);
            for (binding, id) in [(5, G_ALBEDO), (6, G_NORMAL), (7, G_DEPTH), (8, SUN_VIS)] {
                entries.push(wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(res.view(id)) });
            }
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(GROUND), layout: &sh.shade_layout, entries: &entries });
            let atmo = stw_atmosphere::sky_pass::consumer_bind_group(ctx.gpu, res, &sh.atmo_layout);
            self.bind = Some((ctx.generation, bg, atmo));
        }
        let mut r = ctx.raster();
        if !sh.active.get() {
            return;
        }
        let (_, bg, atmo) = self.bind.as_ref().unwrap();
        r.set_pipeline(&sh.ground);
        r.set_bind_group(0, bg, &[]);
        r.set_bind_group(1, atmo, &[]);
        r.draw(0..3, 0..1);
    }
}
