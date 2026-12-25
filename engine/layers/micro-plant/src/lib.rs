//! `stw-micro-plant` (micro-plant-0002): one grass blade as a continuous zoom from arm's
//! length to its epidermal cells (bands B5 and B6). Spec and sources: README.
//!
//! The blade is an arc-shaped ribbon rooted at an integer ground address. Its surface is
//! addressed by whole micrometres along the blade plus a fraction, so cell indices are exact
//! integers at any depth. Each frame the CPU finds the point of the blade nearest the camera
//! in f64, and the shader works in the tangent frame there, in micrometres: no Earth
//! coordinate and no blade-length coordinate enters the small-scale maths (ARCHITECTURE,
//! "nested local frames").

use std::cell::RefCell;
use std::rc::Rc;

use glam::{DMat3, DQuat, DVec2, DVec3};
use stw_core_coords::CameraState;
use stw_planet_shape::{cube::normal_to_key, offset::OffsetAnchor};
use stw_procgen_core::pcg4d;
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, vis::VIS_DEPTH};
use stw_terrain::Terrain;

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/micro_plant.spv"));
pub const PASS_NAME: &str = "micro_plant.blade";

/// Bluebunch wheatgrass leaf: length, half width (m), total bend (rad), slope at the root.
const LEN_M: f64 = 0.28;
const HALF_WIDTH_UM: f64 = 2080.0;
const BEND: f64 = 1.35;
const ROOT_ELEVATION: f64 = 1.32;
/// The zoom looks at this share of the blade's length.
const TARGET: f64 = 0.52;

/// A blade fixed to the planet.
#[derive(Clone, Copy, Debug)]
pub struct Blade {
    /// Root (ECEF, m).
    root: DVec3,
    /// Horizontal growth direction, up, and across (right-handed: along x normal = -across).
    out: DVec3,
    up: DVec3,
    pub seed: u32,
}

/// Point, tangent and upper-surface normal at arc length `s` metres.
#[derive(Clone, Copy, Debug)]
pub struct Station {
    pub p: DVec3,
    pub t: DVec3,
    pub n: DVec3,
}

impl Blade {
    /// The blade of the ground cell (finest units >> 6, 0.14 m) under `ground` (ECEF).
    pub fn at(terrain: &Terrain, ground: DVec3) -> Self {
        let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(ground);
        let (k, _) = normal_to_key(stw_planet_shape::normal_from_geodetic(lat, lon), 32);
        let (i, j) = ((k.i as u64 >> 6 << 6) + 32, (k.j as u64 >> 6 << 6) + 32);
        let h = terrain.height_at_key(k.face, i, j, DVec2::ZERO, 26).0;
        let off = OffsetAnchor::enu(k.face, i, j, h);
        let seed = pcg4d([i as u32, j as u32, k.face as u32, 0x626c])[0];
        // it arches toward the east-south-east, its upper face to the afternoon sun
        let az = -0.25 + (seed >> 8) as f64 / 16_777_216.0 * 0.5;
        let out = off.basis.x_axis * az.cos() + off.basis.y_axis * az.sin();
        Self { root: off.origin() - off.basis.z_axis * 0.004, out, up: off.basis.z_axis, seed }
    }

    pub fn station(&self, s: f64) -> Station {
        let k = BEND / LEN_M;
        let a = |s: f64| ROOT_ELEVATION - k * s;
        // integral of (cos a, sin a) along the arc
        let (x, z) = ((ROOT_ELEVATION.sin() - a(s).sin()) / k, (a(s).cos() - ROOT_ELEVATION.cos()) / k);
        let dir = |e: f64| self.out * e.cos() + self.up * e.sin();
        Station { p: self.root + self.out * x + self.up * z, t: dir(a(s)), n: dir(a(s) + std::f64::consts::FRAC_PI_2) }
    }

    /// Arc length of the blade point nearest `p`, kept on the blade.
    pub fn foot(&self, p: DVec3) -> f64 {
        let k = BEND / LEN_M;
        let s0 = self.station(0.0);
        let centre = s0.p - s0.n / k;
        let d = p - centre;
        // elevation of the normal, from the one at mid blade: no jump behind the root
        let mid = self.station(0.5 * LEN_M);
        let a = d.dot(mid.t).atan2(d.dot(mid.n));
        (0.5 * LEN_M + a / k).clamp(0.0, LEN_M)
    }

    /// The stoma nearest [`TARGET`] in the row the zoom ends on (um from the root). Twin of the
    /// shader's lattice: cell `k` of row 20 holds one where its hash says so.
    pub fn stoma_um(&self) -> f64 {
        const CELL: i32 = 128;
        const ROW: i32 = 20;
        let h01 = |x: u32| (x >> 8) as f64 / 16_777_216.0;
        let hash = |k: i32, salt: u32| pcg4d([k as u32, ROW as u32, salt, self.seed])[0];
        let k0 = (TARGET * LEN_M * 1e6) as i32 / CELL;
        let k = (0..64).map(|i| if i % 2 == 0 { k0 + i / 2 } else { k0 - i / 2 - 1 }).find(|&k| h01(hash(k, 25)) < 0.86).expect("a stoma within 4 mm");
        (k * CELL) as f64 + (h01(hash(k, 22)) - 0.5) * 0.5 * CELL as f64
    }

    /// Eye and orientation `distance` metres from the target point of the upper surface.
    pub fn view(&self, distance: f64) -> (DVec3, DQuat) {
        let st = self.station(self.stoma_um() * 1e-6);
        let across = st.t.cross(st.n);
        // the target sits on the flank between two veins, where a row of stomata runs
        let target = st.p + across * 410e-6;
        // oblique from arm's length, nearly square on at the cells
        let w = ((distance.log10() + 3.3) / 2.3).clamp(0.0, 1.0);
        let w = w * w * (3.0 - 2.0 * w);
        let dir = (st.n * (1.0 - 0.35 * w) + across * (0.22 + 0.62 * w) - st.t * (0.18 + 0.2 * w)).normalize();
        let eye = target + dir * distance;
        let up = (st.t * (1.0 - w) + self.up * w).normalize();
        let x = up.cross(dir).normalize();
        (eye, DQuat::from_mat3(&DMat3::from_cols(x, dir.cross(x), dir)))
    }
}

/// `--blade-zoom D0[,D1,SECONDS]`: distance to the leaf (m), and a log-uniform zoom.
#[derive(Clone, Copy, Debug)]
pub struct Zoom {
    pub from_m: f64,
    pub to_m: f64,
    pub seconds: f64,
}

impl Zoom {
    pub fn parse(s: &str) -> Result<Self, String> {
        let v: Vec<f64> = s.split(',').map(|x| x.parse().map_err(|_| format!("--blade-zoom D0[,D1,SECONDS], not {s}"))).collect::<Result<_, _>>()?;
        match v[..] {
            [d] if d > 0.0 => Ok(Self { from_m: d, to_m: d, seconds: 0.0 }),
            [a, b, t] if a > 0.0 && b > 0.0 && t > 0.0 => Ok(Self { from_m: a, to_m: b, seconds: t }),
            _ => Err(format!("--blade-zoom D0[,D1,SECONDS], not {s}")),
        }
    }
    /// Distance at `t` seconds: equal ratios in equal times, eased at both ends.
    pub fn distance(&self, t: f64) -> f64 {
        if self.seconds == 0.0 {
            return self.from_m;
        }
        let x = (t / self.seconds).clamp(0.0, 1.0);
        let x = x * x * (3.0 - 2.0 * x);
        self.from_m * (self.to_m / self.from_m).powf(x)
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameGpu {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    /// Local axes in ECEF: along, across, normal; w of each: camera position there (um).
    axes: [[f32; 4]; 3],
    /// Whole micrometres along the blade at the frame's origin, seed, 0, 0.
    s0: [i32; 4],
    /// Fraction of a micrometre, curvature (1/um), length (um), half width (um).
    shape: [f32; 4],
    /// w: frame width, frame height, radians per pixel.
    sun: [f32; 4],
    up: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
}

/// Per-frame inputs from the app.
#[derive(Clone, Copy, Debug)]
pub struct MicroFrame<'a> {
    pub cam: &'a CameraState,
    pub sun: DVec3,
    pub sun_w: [f32; 3],
    pub sky_w: [f32; 3],
}

struct Shared {
    frame_buf: wgpu::Buffer,
    visible: bool,
}

pub struct MicroPlant {
    pub blade: Blade,
    shared: Rc<RefCell<Shared>>,
}

impl MicroPlant {
    /// Adds the pass after flowers and grass, in the near-vegetation surface (ADR 0101).
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, blade: Blade) -> Self {
        let m = gpu.shader_module("stw-micro-plant", SPIRV);
        let target = |format| Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask: wgpu::ColorWrites::COLOR });
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(PASS_NAME),
            layout: None,
            vertex: wgpu::VertexState { module: &m, entry_point: Some("fs_vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &m,
                entry_point: Some("blade_fs"),
                compilation_options: Default::default(),
                targets: &[target(stw_terrain::gpu::COLOR_FORMAT), target(wgpu::TextureFormat::Rgba16Float)],
            }),
            multiview_mask: None,
            cache: None,
        });
        let frame_buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("micro_plant.frame"),
            size: std::mem::size_of::<FrameGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let shared = Rc::new(RefCell::new(Shared { frame_buf, visible: false }));
        graph.add_pass(Box::new(BladePass { shared: shared.clone(), pipeline, bind: None }));
        graph.set_timing_group(PASS_NAME, "micro_plant");
        Self { blade, shared }
    }

    pub fn set_frame(&self, gpu: &GpuContext, f: &MicroFrame) {
        let mut s = self.shared.borrow_mut();
        let b = &self.blade;
        // beyond a few metres the blade is thinner than a pixel and grass's own blades stand for it
        s.visible = b.station(TARGET * LEN_M).p.distance(f.cam.pos) < 4.0;
        if !s.visible {
            return;
        }
        let foot_um = b.foot(f.cam.pos) * 1e6;
        let whole = foot_um.floor();
        let st = b.station(foot_um * 1e-6);
        let across = st.t.cross(st.n);
        let c = (f.cam.pos - st.p) * 1e6;
        let ax = |v: DVec3| [v.x as f32, v.y as f32, v.z as f32, c.dot(v) as f32];
        let vp = stw_core_coords::view_proj_rte_f64(f.cam);
        let g = FrameGpu {
            view_proj: vp.as_mat4().to_cols_array_2d(),
            inv_view_proj: vp.inverse().as_mat4().to_cols_array_2d(),
            axes: [ax(st.t), ax(across), ax(st.n)],
            s0: [whole as i32, b.seed as i32, 0, 0],
            shape: [(foot_um - whole) as f32, (BEND / (LEN_M * 1e6)) as f32, (LEN_M * 1e6) as f32, HALF_WIDTH_UM as f32],
            sun: [f.sun.x as f32, f.sun.y as f32, f.sun.z as f32, f.cam.viewport.x as f32],
            up: [b.up.x as f32, b.up.y as f32, b.up.z as f32, f.cam.viewport.y as f32],
            sun_w: [f.sun_w[0], f.sun_w[1], f.sun_w[2], (2.0 * (f.cam.fov_y * 0.5).tan() / f.cam.viewport.y as f64) as f32],
            sky_w: [f.sky_w[0], f.sky_w[1], f.sky_w[2], 0.0],
        };
        gpu.queue.write_buffer(&s.frame_buf, 0, bytemuck::bytes_of(&g));
    }
}

const TARGETS: &[ColorTarget] = &[
    ColorTarget { id: ResourceId::Shared("app.surface_ldr"), clear: None },
    ColorTarget { id: ResourceId::Shared("grass.surface"), clear: None },
];

struct BladePass {
    shared: Rc<RefCell<Shared>>,
    pipeline: wgpu::RenderPipeline,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for BladePass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS_NAME, kind: PassKind::Raster(RasterTargets { color: TARGETS, depth: Some(DepthTarget { id: VIS_DEPTH, clear: None }) }), reads: &[], writes: &[], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.shared.borrow();
        if !s.visible {
            return;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_NAME),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: s.frame_buf.as_entire_binding() }],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let mut e = ctx.raster();
        e.set_pipeline(&self.pipeline);
        e.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        e.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blade() -> Blade {
        let up = DVec3::new(-0.28, -0.70, 0.65).normalize();
        let out = up.cross(DVec3::Z).normalize();
        Blade { root: DVec3::new(-1_795_000.0, -4_490_000.0, 4_148_000.0), out, up, seed: 7 }
    }

    #[test]
    fn foot_inverts_station() {
        let b = blade();
        for s in [0.01, 0.1, 0.1456, 0.27] {
            let st = b.station(s);
            assert!((st.t.dot(st.n)).abs() < 1e-12 && (st.t.length() - 1.0).abs() < 1e-12);
            let f = b.foot(st.p + st.n * 3e-4 + st.t.cross(st.n) * 1e-3);
            // ECEF in f64 resolves about 1 nm
            assert!((f - s).abs() < 5e-9, "{f} {s}");
            let d = (b.station(s + 1e-6).p - st.p).length();
            assert!((d - 1e-6).abs() < 3e-9, "{d}");
        }
    }

    /// ADR 0102 decision 3: the frame at every point of the leaf is orthonormal and right-handed,
    /// and the marched side is the upper one.
    #[test]
    fn frames_are_orthonormal_and_face_up() {
        let b = blade();
        for k in 0..=2800 {
            let st = b.station(k as f64 * 1e-4);
            let across = st.t.cross(st.n);
            let m = DMat3::from_cols(st.t, across, st.n);
            assert!(m.is_finite() && (m.transpose() * m - DMat3::IDENTITY).to_cols_array().iter().all(|e| e.abs() < 1e-12), "{k}: {m}");
            assert!(m.determinant() < 0.0 && st.n.dot(b.up) > 0.0, "{k}: the shader's axes are along, across, normal with the normal up");
        }
    }

    /// Decision 3: the frame sits at the leaf point nearest the camera, from any side.
    #[test]
    fn foot_is_the_nearest_point() {
        let b = blade();
        let mid = b.station(0.5 * LEN_M).p;
        let side = b.out.cross(b.up);
        for k in 0..2000 {
            let r = pcg4d([k, 1, 2, 3]).map(|v| v as f64 / 4_294_967_296.0);
            let (z, a) = (2.0 * r[0] - 1.0, r[1] * std::f64::consts::TAU);
            let q = (1.0 - z * z).sqrt();
            let p = mid + (b.out * (q * a.cos()) + side * (q * a.sin()) + b.up * z) * 4.0f64 * (1e-4f64).powf(r[2]);
            let near = (0..=280).map(|i| b.station(i as f64 * 1e-3).p.distance(p)).fold(f64::MAX, f64::min);
            let got = b.station(b.foot(p)).p.distance(p);
            assert!(got <= near + 1e-8, "camera {:.3} m away: foot at {got}, nearest point at {near}", p.distance(mid));
        }
    }

    /// Runs functions of the shader as they are written: their text is also C++.
    fn shader(names: &[&str], main: &str) -> Vec<f64> {
        let src = include_str!("../shaders/micro_plant.slang");
        let text: String = names
            .iter()
            .map(|n| {
                let at = src.find(&format!(" {n}(")).unwrap();
                let start = src[..at].rfind('\n').unwrap() + 1;
                src[start..start + src[start..].find("\n}\n").unwrap() + 3].replace("out float r", "float& r")
            })
            .collect();
        let head = "#include <cmath>\n#include <cstdio>\n#include <initializer_list>\nusing namespace std;\nstruct float3 { float x, y, z; float3(float a, float b, float c) : x(a), y(b), z(c) {} };\n\
            struct { struct { int x; } s0; struct { float x, y; } shape; } F;\n";
        let base = std::env::temp_dir().join(format!("stw-micro-{}-{}", names[0], std::process::id()));
        let cpp = base.with_extension("cpp");
        std::fs::write(&cpp, format!("{head}{text}int main() {{ {main} }}\n")).unwrap();
        let built = std::process::Command::new("c++").args(["-O2", "-w"]).arg(&cpp).arg("-o").arg(&base).output().unwrap();
        assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
        let out = std::process::Command::new(&base).output().unwrap();
        let _ = (std::fs::remove_file(&cpp), std::fs::remove_file(&base));
        String::from_utf8(out.stdout).unwrap().split_whitespace().map(|v| v.parse().unwrap()).collect()
    }

    /// Decision 2: a cell index is exact and does not depend on where the frame sits. Points of
    /// the leaf seen from origins up to 3 mm away, against integer arithmetic.
    #[test]
    fn cell_indices_do_not_depend_on_the_origin() {
        let v = shader(
            &["along"],
            "int bad = 0, n = 0; float worst = 0; for (int L : {48, 64, 95, 128, 320, 512}) for (int p = 0; p < 280000; p += 37) for (int d : {-3000, -129, -1, 0, 1, 77, 2900}) {
             if (p - d < 0 || p - d > 280000) continue; F.s0.x = p - d; F.shape.x = .25f; float r; int k = along(float(d) + .25f, L, r); n++; bad += k != p / L; worst = fmaxf(worst, fabsf(r - (float(p % L) + .5f))); }
             printf(\"%d %d %g\", n, bad, worst);",
        );
        assert!(v[0] > 300_000.0 && v[1] == 0.0 && v[2] < 1e-3, "of {} points {} in a wrong cell, offset error {} um", v[0], v[1], v[2]);
    }

    /// Decision 4: the leaf unrolls without cancellation, so a point's error is a share of its own
    /// distance from the origin, not of the leaf's length.
    #[test]
    fn unrolling_keeps_small_distances() {
        let k = BEND / (LEN_M * 1e6);
        let mut points = Vec::new();
        for e in 0..=50 {
            let d = 10f64.powf(e as f64 * 0.1);
            for (a, b) in [(1.0, 0.0), (0.0, 1.0), (0.0, -0.3), (0.8, 0.6), (-0.8, 0.6), (-0.9, -0.05)] {
                points.push((a * d, f64::max(b * d, -0.3 / k)));
            }
        }
        let list: String = points.iter().map(|&(s, h)| {
            let (r, a) = (1.0 / k + h, s * k);
            // The frame point of (s along, h over the surface); 2 sin^2(a / 2) = 1 - cos a.
            format!("{{{:e}f, {:e}f}},", r * a.sin(), h - 2.0 * r * (0.5 * a).sin().powi(2))
        }).collect();
        let v = shader(&["to_blade"], &format!("F.shape.y = {k:e}f; float p[][2] = {{{list}}}; for (auto& q : p) {{ float3 b = to_blade(float3(q[0], 0.f, q[1])); printf(\"%.9g %.9g\\n\", b.x, b.z); }}"));
        assert_eq!(v.len(), 2 * points.len());
        for (&(s, h), g) in points.iter().zip(v.chunks(2)) {
            let e = (g[0] - s).hypot(g[1] - h) / s.hypot(h);
            assert!(e < 2e-6, "({s} um along, {h} um over) came back as {g:?}: {e:e}");
        }
    }

    #[test]
    fn zoom_is_continuous_and_reaches_the_cells() {
        let b = blade();
        let z = Zoom::parse("1.5,0.00012,20").unwrap();
        assert!((z.distance(0.0) - 1.5).abs() < 1e-12 && (z.distance(20.0) - 0.00012).abs() < 1e-15);
        let (mut last, mut q0) = b.view(z.distance(0.0));
        for k in 1..=2000 {
            let d = z.distance(k as f64 * 0.01);
            let (eye, q) = b.view(d);
            // the eye moves by a small share of its distance and turns by under half a degree
            assert!(eye.distance(last) < 0.02 * d + 2e-9, "step {k}");
            assert!(q.angle_between(q0) < 0.01, "step {k}");
            (last, q0) = (eye, q);
        }
        assert!(Zoom::parse("0").is_err());
    }
}
