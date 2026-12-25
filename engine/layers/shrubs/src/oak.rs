//! `shrubs.oak`: oak and maple brush within [`FADE_M`] as grown multi-stem clumps (ADR 0180).
//! The placement is `near.rs`'s (the lattice, hashes, patches, heights and tints of
//! `shrubs.surface`); `oak_grow.rs` grows the forms; `shaders/oak.slang` culls, picks levels and
//! draws them into `trees_broadleaf.surface`, `vis.depth` and the trees' sun depth map. Each crown
//! passes to `shrubs.surface` at its own hash between the two fade distances.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, DVec4};
use stw_planet_shape::ecef_to_geodetic;
use stw_render_core::{DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, taau::MOTION_FORMAT, vis::VIS_DEPTH};

use crate::near::{NearInput, NearPlacement, NearShrub, TARGET, TREES_SUN, ground_within};
use crate::oak_grow::{FORMS, LEAVES, ROSETTES, STRIDE, TUFTS, WOOD, grow};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/oak.spv"));
pub const CULL_PASS: &str = "shrubs.oak_cull";
pub const SUN_PASS: &str = "shrubs.oak_sun";
pub const DRAW_PASS: &str = "shrubs.oak";
const ARGS: ResourceId = ResourceId::Shared("shrubs.oak_args");
const VISIBLE: ResourceId = ResourceId::Shared("shrubs.oak_visible");

/// Vertices per clump of each level: leaves (whole, half, quarter), rosettes, tufts.
const LEVELS: [u32; 7] = [
    6 * (WOOD + LEAVES) as u32,
    6 * (WOOD + LEAVES / 2) as u32,
    6 * (WOOD + LEAVES / 4) as u32,
    6 * (24 + ROSETTES) as u32,
    6 * (24 + ROSETTES / 2) as u32,
    18 * TUFTS as u32,
    18 * TUFTS as u32 / 2,
];
const SUN_VERTS: u32 = 18 * 10;
/// Closed brush holds one crown per 4 m2 of the placed disc: about 175,000.
const MAX_CLUMPS: usize = 1 << 18;
/// The placement re-runs when the camera has moved this far (m); a run is applied this many
/// frames after it starts (rule 3), within the margin the placed disc has.
const REPLACE_M: f64 = 48.0;
const APPLY_AFTER_FRAMES: u64 = 40;

/// `STW_OAK=1` turns the clumps on. Off: at 120 m the leaf crowns won the blind review (oak-1).
pub fn on() -> bool {
    std::env::var("STW_OAK").as_deref() == Ok("1")
}

/// Crowns fade from clumps to `shrubs.surface` between the second and the first distance (m).
/// `STW_OAK_FADE=far,near` for calibration.
pub fn fade_m() -> [f32; 2] {
    let v: Option<Vec<f32>> = std::env::var("STW_OAK_FADE").ok().map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect());
    v.filter(|v| v.len() == 2).map_or(FADE_M, |v| [v[0], v[1]])
}
pub const FADE_M: [f32; 2] = [400.0, 250.0];

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
struct Clump {
    pos_h: [f32; 4],
    up_r: [f32; 4],
    tint: [f32; 4],
    seed: u32,
    form: u32,
    u: f32,
    slope: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Frame {
    view_proj: [[f32; 4]; 4],
    sun_proj: [[f32; 4]; 4],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
    origin: [f32; 4],
    fade: [f32; 4],
    planes: [[f32; 4]; 4],
    wind_field: stw_wind::FieldRows,
}

/// Largest ground rise per metre the packed slope holds.
const SLOPE_MAX: f32 = 4.0;

fn slope16(x: f32) -> u32 {
    ((x / SLOPE_MAX).clamp(-1.0, 1.0) * 32767.0).round() as i16 as u16 as u32
}

/// The form of a crown: by its height, and leafy to the ground where the canopy is open around it.
fn form_of(s: &NearShrub) -> u32 {
    let (h, pick) = (s.pos_h[3], s.seed >> 16);
    if h < 1.7 {
        5
    } else if s.closed < 0.62 {
        6 + pick % 2
    } else if h < 3.4 {
        3 + pick % 2
    } else {
        pick % 3
    }
}

/// Clumps around `centre`, positions from it.
fn place(p: &NearPlacement, centre: DVec3, radius: f64) -> Vec<Clump> {
    let mut v: Vec<(f64, Clump)> = p
        .place(centre, radius)
        .iter()
        .filter(|(_, s, _)| s.tint[3] < 0.5)
        .map(|(base, s, u)| {
            let q = *base - centre;
            (q.length_squared(), Clump {
                pos_h: [q.x as f32, q.y as f32, q.z as f32, s.pos_h[3]],
                up_r: s.up_r,
                tint: [s.tint[0], s.tint[1], s.tint[2], s.closed],
                seed: s.seed,
                form: form_of(s),
                u: *u,
                slope: slope16(s.slope[0]) | slope16(s.slope[1]) << 16,
            })
        })
        .collect();
    if v.len() > MAX_CLUMPS {
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        eprintln!("shrubs.oak: WARNING {} clumps, the farthest {} are not drawn", v.len(), v.len() - MAX_CLUMPS);
        v.truncate(MAX_CLUMPS);
    }
    v.into_iter().map(|c| c.1).collect()
}

struct State {
    frame: u64,
    pending: Option<(u64, DVec3, std::sync::mpsc::Receiver<Vec<Clump>>)>,
    centre: DVec3,
    count: usize,
    live: bool,
}

struct Shared {
    cull: wgpu::ComputePipeline,
    draw: wgpu::RenderPipeline,
    sun: Option<wgpu::RenderPipeline>,
    frame: wgpu::Buffer,
    sun_frame: wgpu::Buffer,
    clumps: wgpu::Buffer,
    elems: wgpu::Buffer,
    state: RefCell<State>,
}

pub struct Oaks {
    shared: Rc<Shared>,
    place: Arc<NearPlacement>,
    args: wgpu::Buffer,
}

impl Oaks {
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, place: Arc<NearPlacement>, sun_map: bool) -> Self {
        let dev = &gpu.device;
        let module = gpu.shader_module(DRAW_PASS, SPIRV);
        let cull = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(CULL_PASS),
            layout: None,
            module: &module,
            entry_point: Some("cull_cs"),
            compilation_options: Default::default(),
            cache: None,
        });
        let attrs = wgpu::vertex_attr_array![0 => Uint32x2];
        let mk = |sun: bool| dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(if sun { SUN_PASS } else { DRAW_PASS }),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("oak_vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: 8, step_mode: wgpu::VertexStepMode::Instance, attributes: &attrs })],
            },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: if sun { None } else {
                Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("oak_fs"),
                    compilation_options: Default::default(),
                    targets: &[
                        Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba16Float, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                        Some(wgpu::ColorTargetState { format: MOTION_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                    ],
                })
            },
            multiview_mask: None,
            cache: None,
        });
        use wgpu::BufferUsages as U;
        let buf = |label: &str, size: usize, usage| dev.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size as u64, usage, mapped_at_creation: false });
        let forms: Vec<_> = (0..FORMS).flat_map(grow).collect();
        let elems = buf("shrubs.oak.forms", forms.len() * 32, U::STORAGE | U::COPY_DST);
        gpu.queue.write_buffer(&elems, 0, bytemuck::cast_slice(&forms));
        eprintln!("shrubs.oak: {FORMS} clumps grown, {} records each, {:.1} MB", STRIDE, (forms.len() * 32) as f64 / 1e6);
        let args = buf(ARGS.name(), (LEVELS.len() + 1) * 16, U::STORAGE | U::INDIRECT | U::COPY_DST | U::COPY_SRC);
        graph.import_buffer(ARGS, args.clone());
        graph.import_buffer(VISIBLE, buf(VISIBLE.name(), (LEVELS.len() + 1) * MAX_CLUMPS * 8, U::STORAGE | U::VERTEX));
        let shared = Rc::new(Shared {
            cull,
            draw: mk(false),
            sun: sun_map.then(|| mk(true)),
            frame: buf("shrubs.oak.frame", std::mem::size_of::<Frame>(), U::UNIFORM | U::COPY_DST),
            sun_frame: buf("shrubs.oak.sun_frame", std::mem::size_of::<Frame>(), U::UNIFORM | U::COPY_DST),
            clumps: buf("shrubs.oak.clumps", MAX_CLUMPS * std::mem::size_of::<Clump>(), U::STORAGE | U::COPY_DST),
            elems,
            state: RefCell::new(State { frame: 0, pending: None, centre: DVec3::ZERO, count: 0, live: false }),
        });
        graph.add_pass(Box::new(OakPass { shared: shared.clone(), stage: Stage::Cull, bind: None }));
        graph.set_timing_group(CULL_PASS, "shrubs_near");
        if sun_map {
            graph.add_pass(Box::new(OakPass { shared: shared.clone(), stage: Stage::Sun, bind: None }));
            graph.set_timing_group(SUN_PASS, "shrubs_near");
        }
        graph.add_pass(Box::new(OakPass { shared: shared.clone(), stage: Stage::Draw, bind: None }));
        graph.set_timing_group(DRAW_PASS, "shrubs_near");
        Self { shared, place, args }
    }

    /// Draws nothing until the next `set_frame`.
    pub fn hide(&self) {
        self.shared.state.borrow_mut().live = false;
    }

    pub fn set_frame(&self, gpu: &GpuContext, f: &NearInput) {
        let mut st = self.shared.state.borrow_mut();
        let fade = fade_m();
        let outer = fade[0] as f64;
        st.live = false;
        let (lat, lon, h) = ecef_to_geodetic(f.camera_ecef);
        let below = (self.place.height)(lat.to_degrees(), lon.to_degrees());
        if h - below > outer && !ground_within(&self.place.height, f.camera_ecef, outer) {
            return;
        }
        st.frame += 1;
        let now = st.frame;
        // Centres snap to a planet-fixed grid, so the set drawn depends on the pose only.
        let centre = (f.camera_ecef / REPLACE_M).round() * REPLACE_M;
        let r = outer + 1.5 * REPLACE_M;
        let mut fresh = None;
        if let Some((_, c, rx)) = st.pending.take_if(|p| now >= p.0 + APPLY_AFTER_FRAMES) {
            fresh = Some((c, rx.recv().expect("shrubs.oak placement")));
        }
        if (centre - st.centre).length() > outer && fresh.is_none() {
            // first frame or a cut: block
            st.pending = None;
            let t = std::time::Instant::now();
            let v = place(&self.place, centre, r);
            eprintln!("shrubs.oak: {} clumps placed in {:.0} ms", v.len(), t.elapsed().as_secs_f64() * 1e3);
            fresh = Some((centre, v));
        } else if centre != st.centre && st.pending.is_none() && fresh.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            let p = self.place.clone();
            std::thread::spawn(move || {
                let _ = tx.send(place(&p, centre, r));
            });
            st.pending = Some((now, centre, rx));
        }
        if let Some((c, v)) = fresh {
            gpu.queue.write_buffer(&self.shared.clumps, 0, bytemuck::cast_slice(&v));
            st.centre = c;
            st.count = v.len();
        }
        st.live = st.count > 0;
        let m = f.view_proj;
        let row = |i: usize| DVec4::new(m.x_axis[i], m.y_axis[i], m.z_axis[i], m.w_axis[i]);
        let planes = [row(3) + row(0), row(3) - row(0), row(3) + row(1), row(3) - row(1)].map(|p| (p / p.truncate().length()).as_vec4().to_array());
        let v = |a: DVec3, w: f32| [a.x as f32, a.y as f32, a.z as f32, w];
        let env = |k: &str, d: f32| std::env::var(k).ok().and_then(|x| x.parse().ok()).unwrap_or(d);
        let mut u = Frame {
            view_proj: m.as_mat4().to_cols_array_2d(),
            sun_proj: f.sun_proj.unwrap_or(glam::DMat4::ZERO).as_mat4().to_cols_array_2d(),
            sun: v(f.sun_dir, f.px_angle as f32),
            sun_w: [f.sun_w[0], f.sun_w[1], f.sun_w[2], 0.0],
            sky_w: [f.sky_w[0], f.sky_w[1], f.sky_w[2], st.count as f32],
            origin: v(st.centre - f.camera_ecef, env("STW_OAK_DETAIL", 1.0)),
            fade: [fade[0], fade[1], env("STW_OAK_G1", 1.15), env("STW_OAK_G2", 0.94)],
            planes,
            wind_field: f.wind_field,
        };
        gpu.queue.write_buffer(&self.shared.frame, 0, bytemuck::bytes_of(&u));
        u.sun_w[3] = 1.0;
        gpu.queue.write_buffer(&self.shared.sun_frame, 0, bytemuck::bytes_of(&u));
        let args: Vec<[u32; 4]> = LEVELS.iter().chain([&SUN_VERTS]).map(|n| [*n, 0, 0, 0]).collect();
        gpu.queue.write_buffer(&self.args, 0, bytemuck::cast_slice(&args));
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Cull,
    Sun,
    Draw,
}

struct OakPass {
    shared: Rc<Shared>,
    stage: Stage,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for OakPass {
    fn desc(&self) -> PassDesc {
        let (name, kind, reads, writes): (_, _, &[ResourceId], &[ResourceId]) = match self.stage {
            Stage::Cull => (CULL_PASS, PassKind::Compute, &[], &[ARGS, VISIBLE]),
            Stage::Sun => (SUN_PASS, PassKind::Raster(RasterTargets { color: &[], depth: Some(DepthTarget { id: TREES_SUN, clear: None }) }), &[ARGS, VISIBLE], &[]),
            Stage::Draw => (DRAW_PASS, PassKind::Raster(RasterTargets { color: TARGET, depth: Some(DepthTarget { id: VIS_DEPTH, clear: None }) }), &[ARGS, VISIBLE], &[]),
        };
        PassDesc { name, kind, reads, writes, max_dispatches: LEVELS.len() as u32 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        let (live, count) = { let s = sh.state.borrow(); (s.live, s.count) };
        if !live {
            return;
        }
        let args = ctx.resources.buffer(ARGS).clone();
        let visible = ctx.resources.buffer(VISIBLE).clone();
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let e = |binding, b: &wgpu::Buffer| (binding, b.clone());
            let (layout, bufs) = match self.stage {
                Stage::Cull => (sh.cull.get_bind_group_layout(0), vec![e(0, &sh.frame), e(1, &sh.clumps), e(3, &visible), e(4, &args)]),
                Stage::Sun => (sh.sun.as_ref().unwrap().get_bind_group_layout(0), vec![e(0, &sh.sun_frame), e(1, &sh.clumps), e(2, &sh.elems)]),
                Stage::Draw => (sh.draw.get_bind_group_layout(0), vec![e(0, &sh.frame), e(1, &sh.clumps), e(2, &sh.elems)]),
            };
            let entries: Vec<_> = bufs.iter().map(|(b, r)| wgpu::BindGroupEntry { binding: *b, resource: r.as_entire_binding() }).collect();
            self.bind = Some((ctx.generation, ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(DRAW_PASS), layout: &layout, entries: &entries })));
        }
        let bind = &self.bind.as_ref().unwrap().1;
        if self.stage == Stage::Cull {
            let mut c = ctx.compute();
            c.set_pipeline(&sh.cull);
            c.set_bind_group(0, bind, &[]);
            c.dispatch_workgroups((count as u32).div_ceil(64), 1, 1);
            return;
        }
        let slice = |l: usize| visible.slice((l * MAX_CLUMPS * 8) as u64..((l + 1) * MAX_CLUMPS * 8) as u64);
        let mut e = ctx.raster();
        e.set_pipeline(if self.stage == Stage::Sun { sh.sun.as_ref().unwrap() } else { &sh.draw });
        e.set_bind_group(0, bind, &[]);
        let levels = if self.stage == Stage::Sun { LEVELS.len()..LEVELS.len() + 1 } else { 0..LEVELS.len() };
        for l in levels {
            e.set_vertex_buffer(0, slice(l));
            e.draw_indirect(&args, 16 * l as u64);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slopes_pack() {
        for (x, q) in [(0.0f32, 0u32), (4.0, 0x7fff), (-4.0, 0x8001), (9.0, 0x7fff)] {
            assert_eq!(slope16(x), q, "{x}");
        }
    }

    #[test]
    fn shader_constants_match() {
        let src = include_str!("../shaders/oak.slang");
        assert!(src.contains(&format!("MAX_CLUMPS = {MAX_CLUMPS}u;")) && src.contains(&format!("LEVELS = {}u;", LEVELS.len())));
        let rows: Vec<String> = crate::oak_grow::SPECS.iter().map(|s| format!("float2({:?}, {:.2})", s.h, s.r)).collect();
        assert!(src.contains(&format!("FORM[8] = {{ {} }};", rows.join(", "))), "{rows:?}");
    }
}
