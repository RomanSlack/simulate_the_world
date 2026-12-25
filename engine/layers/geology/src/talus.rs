//! Blocks and talus as geometry near the camera (ADR 0093, `shaders/talus.slang`): boulders
//! rooted in the outcrops along the joint planes, and loose stones on the slope below them.
//!
//! Every stone is a pure function of its lattice slot: a tile (cube-sphere level 19, about 19 m)
//! holds a fixed number of slots per size class, and the slot's integer hash and the rock field
//! decide whether a stone exists. Tiles are built on the CPU as the camera nears them.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3, Vec3};
use stw_planet_shape::{finest_to_normal, geodetic_from_normal, geodetic_to_ecef, normal_to_key};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId};

use crate::{RockField, attitude, decode};

pub const TALUS_PASS: &str = "geology.talus";
const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/talus.spv"));

const TILE_LEVEL: u32 = 19;
const MAX_STONES: usize = 40_000;
/// Size classes: diameter range (m), slots per tile, draw distance (m).
const CLASSES: [(f64, f64, u32, f64); 3] = [(1.1, 3.6, 14, 260.0), (0.40, 1.1, 70, 110.0), (0.12, 0.40, 330, 42.0)];
/// Stones nearer than this get the finer mesh.
const FINE_M: f64 = 30.0;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct Stone {
    p: [f32; 4],
    x: [f32; 4],
    y: [f32; 4],
    z: [f32; 4],
}

/// A stone in ECEF, before the batch origin is known.
#[derive(Clone, Copy, Debug)]
struct Placed {
    centre: DVec3,
    axes: [Vec3; 3],
    seed: u32,
    reach: f32,
}

/// Ellipsoidal height and normal of the drawn ground at a finest-lattice point (face, i, j).
pub type Ground<'a> = &'a dyn Fn(u8, u64, u64) -> (f64, DVec3);

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}

fn ramp(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Rock share around finest (i, j): bilinear between the level-18 cell centres. Bedrock only.
fn rock_share(field: &RockField, face: u8, i: u64, j: u64) -> f64 {
    let at = |ci: i64, cj: i64| -> f64 {
        if ci < 0 || cj < 0 {
            return 0.0;
        }
        field.word(18, face as u32, ci as u32, cj as u32).map(decode).filter(|c| c.lith >= 2).map_or(0.0, |c| c.f as f64)
    };
    let (x, y) = (i as f64 / 16384.0 - 0.5, j as f64 / 16384.0 - 0.5);
    let (ci, cj) = (x.floor(), y.floor());
    let (tx, ty) = (x - ci, y - cj);
    let (ci, cj) = (ci as i64, cj as i64);
    (at(ci, cj) * (1.0 - tx) + at(ci + 1, cj) * tx) * (1.0 - ty) + (at(ci, cj + 1) * (1.0 - tx) + at(ci + 1, cj + 1) * tx) * ty
}

/// The stones of size class `class` in tile (ti, tj).
fn tile(field: &RockField, ground: Ground, face: u8, ti: u32, tj: u32, class: usize) -> Vec<Placed> {
    let (d0, d1, slots, reach) = CLASSES[class];
    let step = 1u64 << (32 - TILE_LEVEL);
    let [_, _, _, na, nb] = attitude();
    let mut out = Vec::new();
    for s in 0..slots {
        let seed = hash(hash(ti) ^ hash(tj).rotate_left(13) ^ hash(face as u32 | (class as u32) << 4 | s << 8).rotate_left(7) ^ 0x51a7_e5e5);
        let u = |k: u32| hash(seed.wrapping_add(k.wrapping_mul(0x9e37_79b9))) as f64 / 4294967296.0;
        let i = ti as u64 * step + hash(seed ^ 0x11) as u64 % step;
        let j = tj as u64 * step + hash(seed ^ 0x22) as u64 % step;
        let f = rock_share(field, face, i, j);
        if f <= 0.02 {
            continue;
        }
        // stones gather in drifts: a hash per 5 m patch
        let patch = hash(hash((i >> 11) as u32) ^ hash((j >> 11) as u32).rotate_left(9) ^ 0x77) as f64 / 4294967296.0;
        if u(1) > ramp(0.02, 0.6, f) * (0.25 + 1.1 * patch * patch) {
            continue;
        }
        let up = finest_to_normal(face, i, j);
        let (h, n) = ground(face, i, j);
        let flat = n.dot(up);
        let (lat, lon) = geodetic_from_normal(up);
        let p = geodetic_to_ecef(lat, lon, h);
        // loose on ground a stone can rest on, rooted where the slope is steeper
        let rooted = flat < 0.70 + 0.10 * (u(2) - 0.5);
        if rooted && u(3) > 0.55 {
            continue;
        }
        // power law of sizes: many small, few large
        let d = d0 * (d1 / d0).powf(u(4).powf(2.2));
        let shape = DVec3::new(0.62 + 0.38 * u(5), 0.50 + 0.36 * u(6), 0.30 + 0.34 * u(7)) * (0.5 * d);
        let (ax, ay, az, sink) = if rooted {
            // axes along the joints, turned a little: broken bedrock standing proud
            let t = 0.22 * (u(8) - 0.5);
            let x = (nb + na * t + up * (0.25 * (u(9) - 0.5))).normalize();
            let z = (na - x * na.dot(x) + up * (0.35 * (u(10) - 0.5))).normalize();
            let z = (z - x * z.dot(x)).normalize();
            (x, z.cross(x), z, 0.35)
        } else {
            let a = std::f64::consts::TAU * u(8);
            let e = up.cross(DVec3::Z).normalize();
            let t = e * a.cos() + e.cross(up) * a.sin();
            // resting on its broad side, tipped by its neighbours
            let z = (n + 0.5 * (u(9) - 0.5) * t + 0.5 * (u(10) - 0.5) * t.cross(n)).normalize();
            let x = (t - z * t.dot(z)).normalize();
            (x, z.cross(x), z, 0.12 + 0.35 * u(11))
        };
        // half-height of the stone against the ground
        let half = (ax * shape.x).dot(n).abs().max((ay * shape.y).dot(n).abs()).max((az * shape.z).dot(n).abs());
        out.push(Placed {
            centre: p + n * (half * (0.85 - 1.7 * sink)),
            axes: [(ax * shape.x).as_vec3(), (ay * shape.y).as_vec3(), (az * shape.z).as_vec3()],
            seed,
            reach: (reach * (0.65 + 0.35 * (d - d0) / (d1 - d0))) as f32,
        });
    }
    out
}

/// Unit icosphere after `n` subdivisions: vertices and triangle indices.
fn icosphere(n: u32) -> (Vec<Vec3>, Vec<u16>) {
    let g = (1.0 + 5.0f32.sqrt()) / 2.0;
    let mut v: Vec<Vec3> = [
        [-1.0, g, 0.0], [1.0, g, 0.0], [-1.0, -g, 0.0], [1.0, -g, 0.0], [0.0, -1.0, g], [0.0, 1.0, g],
        [0.0, -1.0, -g], [0.0, 1.0, -g], [g, 0.0, -1.0], [g, 0.0, 1.0], [-g, 0.0, -1.0], [-g, 0.0, 1.0],
    ]
    .iter()
    .map(|&p| Vec3::from(p).normalize())
    .collect();
    let mut t: Vec<u16> = vec![
        0, 11, 5, 0, 5, 1, 0, 1, 7, 0, 7, 10, 0, 10, 11, 1, 5, 9, 5, 11, 4, 11, 10, 2, 10, 7, 6, 7, 1, 8, 3, 9, 4, 3, 4, 2, 3, 2, 6, 3, 6, 8, 3, 8,
        9, 4, 9, 5, 2, 4, 11, 6, 2, 10, 8, 6, 7, 9, 8, 1,
    ];
    for _ in 0..n {
        let mut mid = HashMap::new();
        let mut next = Vec::with_capacity(4 * t.len());
        for f in t.chunks_exact(3) {
            let mut m = |a: u16, b: u16| {
                *mid.entry((a.min(b), a.max(b))).or_insert_with(|| {
                    v.push((v[a as usize] + v[b as usize]).normalize());
                    (v.len() - 1) as u16
                })
            };
            let (a, b, c) = (f[0], f[1], f[2]);
            let (ab, bc, ca) = (m(a, b), m(b, c), m(c, a));
            next.extend([a, ab, ca, b, bc, ab, c, ca, bc, ab, bc, ca]);
        }
        t = next;
    }
    (v, t)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TalusFrame {
    vp: [[f32; 4]; 4],
    offset: [f32; 4],
    sun: [f32; 4],
    sky: [f32; 4],
    up: [f32; 4],
}

type TileKey = (u8, u32, u32, usize);

struct Shared {
    pipe: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    index: wgpu::Buffer,
    /// Index ranges of the fine and the coarse mesh.
    fine: std::ops::Range<u32>,
    coarse: std::ops::Range<u32>,
    counts: RefCell<(u32, u32)>,
}

struct State {
    tiles: HashMap<TileKey, Vec<Placed>>,
    origin: DVec3,
    built_at: Option<DVec3>,
}

/// The `geology.talus` pass: draws into terrain's colour, normal and depth. Register before the
/// terrain depth is copied.
pub struct Talus {
    shared: Rc<Shared>,
    field: Rc<RockField>,
    frame: wgpu::Buffer,
    stones: wgpu::Buffer,
    state: RefCell<State>,
}

impl Talus {
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, field: Rc<RockField>, color: wgpu::TextureFormat, normal: wgpu::TextureFormat) -> Self {
        use wgpu::BufferUsages as B;
        let module = gpu.shader_module("geology.talus", SPIRV);
        let t = |format| Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL });
        let pipe = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(TALUS_PASS),
            layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_talus"), compilation_options: Default::default(), buffers: &[] },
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
                module: &module,
                entry_point: Some("fs_talus"),
                compilation_options: Default::default(),
                targets: &[t(color), t(normal)],
            }),
            multiview_mask: None,
            cache: None,
        });
        let (mut verts, mut ix) = (Vec::new(), Vec::new());
        let mut mesh = |n| {
            let (v, t) = icosphere(n);
            let base = verts.len() as u16;
            let start = ix.len() as u32;
            verts.extend(v.iter().map(|p| p.extend(0.0).to_array()));
            ix.extend(t.iter().map(|k| k + base));
            start..ix.len() as u32
        };
        let (fine, coarse) = (mesh(3), mesh(1));
        let frame = crate::buffer_init(gpu, "geology.talus_frame", &[0u8; std::mem::size_of::<TalusFrame>()], B::UNIFORM);
        let stones = crate::buffer_init(gpu, "geology.talus_stones", &vec![0u8; MAX_STONES * std::mem::size_of::<Stone>()], B::STORAGE);
        let sphere = crate::buffer_init(gpu, "geology.talus_sphere", bytemuck::cast_slice(&verts), B::STORAGE);
        let index = crate::buffer_init(gpu, "geology.talus_index", bytemuck::cast_slice(&ix), B::INDEX);
        let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(TALUS_PASS),
            layout: &pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: frame.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: stones.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: sphere.as_entire_binding() },
            ],
        });
        let shared = Rc::new(Shared { pipe, bind, index, fine, coarse, counts: RefCell::new((0, 0)) });
        graph.add_pass(Box::new(TalusPass { shared: shared.clone() }));
        Talus { shared, field, frame, stones, state: RefCell::new(State { tiles: HashMap::new(), origin: DVec3::ZERO, built_at: None }) }
    }

    /// Streams the tiles around `cam` (at most `budget` new tiles a frame) and writes the frame.
    pub fn set_frame(&self, gpu: &GpuContext, cam: DVec3, vp: DMat4, sun: [f32; 4], sky: [f32; 4], ground: Ground, budget: usize) {
        let mut st = self.state.borrow_mut();
        let up = cam.normalize();
        let (key, _) = normal_to_key(geodetic_up(cam), TILE_LEVEL as u8);
        let face = key.face;
        let centre_of = |ti: u32, tj: u32| {
            let s = 1u64 << (32 - TILE_LEVEL);
            finest_to_normal(face, ti as u64 * s + s / 2, tj as u64 * s + s / 2)
        };
        let here = centre_of(key.i, key.j);
        let r = 6_371_000.0;
        let mut wanted: Vec<(f64, TileKey)> = Vec::new();
        for (class, c) in CLASSES.iter().enumerate() {
            let n = (c.3 / 14.0).ceil() as i64;
            for di in -n..=n {
                for dj in -n..=n {
                    let (ti, tj) = (key.i as i64 + di, key.j as i64 + dj);
                    if ti < 0 || tj < 0 || ti >= 1 << TILE_LEVEL || tj >= 1 << TILE_LEVEL {
                        continue;
                    }
                    let d = (centre_of(ti as u32, tj as u32) - here).length() * r;
                    if d < c.3 + 28.0 {
                        wanted.push((d, (face, ti as u32, tj as u32, class)));
                    }
                }
            }
        }
        wanted.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut built = 0;
        for (_, k) in &wanted {
            if built < budget && !st.tiles.contains_key(k) {
                let v = tile(&self.field, ground, k.0, k.1, k.2, k.3);
                st.tiles.insert(*k, v);
                built += 1;
            }
        }
        // new stones, or far enough for the fine mesh to move: rewrite the list
        if built > 0 || st.built_at.is_none_or(|p| p.distance(cam) > 4.0) {
            if st.tiles.len() > 2 * wanted.len() + 64 {
                let keep: std::collections::HashSet<TileKey> = wanted.iter().map(|w| w.1).collect();
                st.tiles.retain(|k, _| keep.contains(k));
            }
            st.origin = cam;
            st.built_at = Some(cam);
            let (mut near, mut far) = (Vec::new(), Vec::new());
            for (_, k) in &wanted {
                for s in st.tiles.get(k).into_iter().flatten() {
                    let rel = (s.centre - cam).as_vec3();
                    let d = rel.length();
                    if d > s.reach + 6.0 {
                        continue;
                    }
                    let g = Stone {
                        p: rel.extend(f32::from_bits(s.seed)).to_array(),
                        x: s.axes[0].extend(s.reach).to_array(),
                        y: s.axes[1].extend(0.0).to_array(),
                        z: s.axes[2].extend(0.0).to_array(),
                    };
                    let size = s.axes[0].length();
                    if (d as f64) < FINE_M * (size as f64).clamp(0.15, 2.0) { near.push(g) } else { far.push(g) }
                }
            }
            let n = near.len();
            near.append(&mut far);
            near.truncate(MAX_STONES);
            *self.shared.counts.borrow_mut() = (n.min(MAX_STONES) as u32, near.len() as u32);
            if !near.is_empty() {
                gpu.queue.write_buffer(&self.stones, 0, bytemuck::cast_slice(&near));
            }
        }
        let f = TalusFrame { vp: vp.as_mat4().to_cols_array_2d(), offset: (st.origin - cam).as_vec3().extend(0.0).to_array(), sun, sky, up: up.as_vec3().extend(0.0).to_array() };
        gpu.queue.write_buffer(&self.frame, 0, bytemuck::bytes_of(&f));
    }
}

/// Geodetic normal at an ECEF position near the surface.
fn geodetic_up(x: DVec3) -> DVec3 {
    DVec3::new(x.x, x.y, x.z * 1.006_739_50).normalize()
}

struct TalusPass {
    shared: Rc<Shared>,
}

impl Pass for TalusPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: TALUS_PASS,
            kind: PassKind::Raster(RasterTargets {
                color: &[
                    ColorTarget { id: ResourceId::Shared("terrain.color"), clear: None },
                    ColorTarget { id: ResourceId::Shared("terrain.normal"), clear: None },
                ],
                depth: Some(DepthTarget { id: ResourceId::Shared("terrain.depth"), clear: None }),
            }),
            reads: &[],
            writes: &[],
            max_dispatches: 2,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let s = &self.shared;
        let (near, all) = *s.counts.borrow();
        let mut r = ctx.raster();
        r.set_pipeline(&s.pipe);
        r.set_bind_group(0, &s.bind, &[]);
        r.set_index_buffer(s.index.slice(..), wgpu::IndexFormat::Uint16);
        if near > 0 {
            r.draw_indexed(s.fine.clone(), 0, 0..near);
        }
        if all > near {
            r.draw_indexed(s.coarse.clone(), 0, near..all);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icosphere_is_closed() {
        for n in 0..4 {
            let (v, t) = icosphere(n);
            assert_eq!(t.len(), 60 << (2 * n));
            assert_eq!(v.len(), 2 + (10 << (2 * n)));
            let mut e = std::collections::HashSet::new();
            for f in t.chunks_exact(3) {
                for k in 0..3 {
                    assert!(e.insert((f[k], f[(k + 1) % 3])));
                }
            }
            assert!(e.iter().all(|&(a, b)| e.contains(&(b, a))));
        }
    }
}
