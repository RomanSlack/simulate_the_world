//! Stand-in scenes and a frame rig for `lighting.sun` tests and `examples/sun-bench.rs`
//! (lighting-gi-0004). Not used by the engine.
//!
//! Scenes are render-core cluster pools in a local frame (x east, y up, z south,
//! metres, the convention of `stw_render_core::scene`), built from integer hashes only
//! (`pcg4d`), so every scene is a pure function of its parameters. Each scene also keeps
//! its triangles in world coordinates for the CPU ray-cast reference in the bench.
//!
//! - [`gnomon`]: a 1 x 1 x 10 m pole and a 100 m ridge on flat ground (the bench scene
//!   `gnomon`: pole shadow tip, ridge penumbra).
//! - [`meadow_patch`]: 10 x 10 m of grass blades at 1,024 per m^2 on flat ground
//!   (stand-in for lighting-gi-0003's `meadow-patch`; blades carry the grass layer id).
//! - [`forest_edge`]: a fir stand next to a meadow, 300 x 300 m (stand-in).
//! - [`FlightWorld`]: render-core's S1-style stress ground plus a fir field, for the
//!   `stress-1000mph-100m` and landing timing stand-ins.

use glam::{DVec3, Mat4, Vec3};
use stw_procgen_core::pcg4d;
use stw_render_core::cull::{Culling, add_culled_visibility};
use stw_render_core::vis::{self, ClusterHeader, ClusterSet};
use stw_render_core::{FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId};

use crate::sun::{CloudMapping, HorizonPageDesc, SunDebugTerm, SunDesc, SunFrame};
use crate::{BodyLight, LightFrame, Lighting, LightingDesc, LightingMode, add_lighting, constant_sky_sh9, resources::*};

/// Layer ids from procgen-core's table.
pub const GRASS_LAYER: u16 = stw_procgen_core::layer_id("grass").unwrap();
pub const CONIFER_LAYER: u16 = stw_procgen_core::layer_id("trees-conifer").unwrap();
pub const TERRAIN_LAYER: u16 = stw_procgen_core::layer_id("terrain").unwrap();

fn unit(seed: u32, a: u32, b: u32, ch: u32) -> f32 {
    (pcg4d([seed, a, b, ch])[0] >> 8) as f32 / (1u32 << 24) as f32
}

/// A scene: the cluster pool plus world-space anchors and triangles.
#[derive(Default)]
pub struct Scene {
    pub set: ClusterSet,
    /// World anchor of each cluster (`set.anchors` holds camera-relative copies).
    pub anchors: Vec<DVec3>,
    /// World triangles, for the CPU reference.
    pub tris: Vec<[Vec3; 3]>,
    /// Layer id of each triangle in `tris`.
    pub tri_layer: Vec<u16>,
}

impl Scene {
    /// Adds one cluster (at most 256 vertices, 128 triangles) of world-space vertices.
    pub fn push(&mut self, verts: &[Vec3], tris: &[[u8; 3]], layer: u16, material: u16) {
        assert!(verts.len() <= 256 && tris.len() <= 128);
        let anchor = verts.iter().fold(Vec3::ZERO, |a, v| a + *v) / verts.len() as f32;
        let anchor = anchor.as_dvec3();
        let local: Vec<Vec3> = verts.iter().map(|v| (v.as_dvec3() - anchor).as_vec3()).collect();
        let radius = local.iter().map(|v| v.length()).fold(0.0f32, f32::max);
        let idx = self.set.headers.len() as u32;
        self.set.headers.push(ClusterHeader {
            anchor_slot: idx,
            center: [0.0; 3],
            radius,
            lod_error_m: 0.0,
            parent_error_m: 0.0,
            vertex_offset: self.set.vertices.len() as u32,
            vertex_count: verts.len() as u32,
            index_offset: self.set.triangles.len() as u32,
            triangle_count: tris.len() as u32,
            material_id: material,
            layer_id: layer,
        });
        self.set.vertices.extend(local.iter().map(|v| v.extend(0.0).to_array()));
        self.set.triangles.extend(tris.iter().map(|t| t[0] as u32 | (t[1] as u32) << 8 | (t[2] as u32) << 16));
        self.set.anchors.push([0.0; 4]);
        self.anchors.push(anchor);
        for t in tris {
            self.tris.push([verts[t[0] as usize], verts[t[1] as usize], verts[t[2] as usize]]);
            self.tri_layer.push(layer);
        }
    }

    /// Camera-relative anchors (f64 subtraction, then f32).
    pub fn anchors_rel(&self, cam: DVec3) -> Vec<[f32; 4]> {
        self.anchors.iter().map(|a| (*a - cam).as_vec3().extend(0.0).to_array()).collect()
    }

    /// Ground cells over [x0, x1) x [z0, z1), `cell` metres, clusters of 8 x 8 cells.
    pub fn ground(&mut self, x0: f32, z0: f32, x1: f32, z1: f32, cell: f32, h: &dyn Fn(f32, f32) -> f32) {
        let tris: Vec<[u8; 3]> = (0..8u8)
            .flat_map(|j| (0..8u8).flat_map(move |i| {
                let a = j * 9 + i;
                [[a, a + 1, a + 10], [a, a + 10, a + 9]]
            }))
            .collect();
        let step = cell * 8.0;
        let mut z = z0;
        while z < z1 {
            let mut x = x0;
            while x < x1 {
                let verts: Vec<Vec3> = (0..9)
                    .flat_map(|j| (0..9).map(move |i| (x + i as f32 * cell, z + j as f32 * cell)))
                    .map(|(px, pz)| Vec3::new(px, h(px, pz), pz))
                    .collect();
                self.push(&verts, &tris, TERRAIN_LAYER, 1);
                x += step;
            }
            z += step;
        }
    }

    /// An axis-aligned box [lo, hi] (12 triangles).
    pub fn cuboid(&mut self, lo: Vec3, hi: Vec3, layer: u16) {
        let v: Vec<Vec3> = (0..8).map(|c| Vec3::new(if c & 1 == 0 { lo.x } else { hi.x }, if c & 2 == 0 { lo.y } else { hi.y }, if c & 4 == 0 { lo.z } else { hi.z })).collect();
        let quads = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
        let tris: Vec<[u8; 3]> = quads.iter().flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]).collect();
        self.push(&v, &tris, layer, 2);
    }

    /// A fir: trunk plus `whorls` drooping cones, height `h`, crown radius 0.22 h.
    pub fn fir(&mut self, base: Vec3, h: f32, yaw: f32) {
        let seg = 8u8;
        let mut verts = Vec::new();
        let mut tris: Vec<[u8; 3]> = Vec::new();
        // Trunk: hexagonal prism to 0.3 h.
        let tr = 0.012 * h + 0.05;
        for k in 0..6 {
            let a = yaw + k as f32 * std::f32::consts::TAU / 6.0;
            verts.push(base + Vec3::new(tr * a.cos(), 0.0, tr * a.sin()));
            verts.push(base + Vec3::new(tr * a.cos(), 0.3 * h, tr * a.sin()));
        }
        for k in 0..6u8 {
            let (a, b) = (2 * k, 2 * ((k + 1) % 6));
            tris.push([a, b, a + 1]);
            tris.push([b, b + 1, a + 1]);
        }
        // Whorls from 0.25 h to the top, radius shrinking towards the top.
        let whorls = 5;
        for w in 0..whorls {
            let t = w as f32 / whorls as f32;
            let y0 = (0.25 + 0.75 * t) * h;
            let y1 = (0.25 + 0.75 * (t + 1.6 / whorls as f32)).min(1.0) * h;
            let r = 0.22 * h * (1.0 - t * 0.85);
            let apex = verts.len() as u8;
            verts.push(base + Vec3::new(0.0, y1, 0.0));
            let ring = verts.len() as u8;
            for k in 0..seg {
                let a = yaw + (k as f32 + 0.5 * (w % 2) as f32) * std::f32::consts::TAU / seg as f32;
                verts.push(base + Vec3::new(r * a.cos(), y0 - 0.08 * r, r * a.sin()));
            }
            let under = verts.len() as u8;
            verts.push(base + Vec3::new(0.0, y0 + 0.1 * r, 0.0));
            for k in 0..seg {
                let (a, b) = (ring + k, ring + (k + 1) % seg);
                tris.push([apex, a, b]);
                tris.push([under, b, a]);
            }
        }
        self.push(&verts, &tris, CONIFER_LAYER, 3);
    }
}

/// Visible-side sign convention: the sun comes from -z (south... azimuth 0 = towards -z
/// here), so shadows fall towards +z. Unit direction to the sun at elevation `el_deg`.
pub fn sun_from_minus_z(el_deg: f64) -> DVec3 {
    let e = el_deg.to_radians();
    DVec3::new(0.0, e.sin(), -e.cos())
}

/// Gnomon geometry.
pub mod gnomon_geo {
    /// Pole: x, z in [-0.5, 0.5], height 10 m.
    pub const POLE_HALF: f64 = 0.5;
    pub const POLE_H: f64 = 10.0;
    /// Ridge: crest along x in [RIDGE_X0, RIDGE_X1] at z = RIDGE_Z, height RIDGE_H,
    /// faces down to y = 0 at z = RIDGE_Z -+ RIDGE_HALF_BASE.
    pub const RIDGE_X0: f64 = 100.0;
    pub const RIDGE_X1: f64 = 500.0;
    pub const RIDGE_Z: f64 = -400.0;
    pub const RIDGE_H: f64 = 100.0;
    pub const RIDGE_HALF_BASE: f64 = 30.0;
}

/// `gnomon`: flat ground 2.4 x 2.4 km, the pole at the origin, the ridge north of it.
pub fn gnomon() -> Scene {
    use gnomon_geo::*;
    let mut s = Scene::default();
    s.ground(-1200.0, -1200.0, 1200.0, 1200.0, 8.0, &|_, _| 0.0);
    s.cuboid(Vec3::new(-0.5, 0.0, -0.5), Vec3::new(0.5, POLE_H as f32, 0.5), 2);
    ridge(&mut s, RIDGE_X0 as f32, RIDGE_X1 as f32, RIDGE_Z as f32, RIDGE_H as f32, RIDGE_HALF_BASE as f32);
    s
}

/// A triangular prism ridge with closed ends.
pub fn ridge(s: &mut Scene, x0: f32, x1: f32, zc: f32, h: f32, half: f32) {
    let v = vec![
        Vec3::new(x0, 0.0, zc - half),
        Vec3::new(x0, h, zc),
        Vec3::new(x0, 0.0, zc + half),
        Vec3::new(x1, 0.0, zc - half),
        Vec3::new(x1, h, zc),
        Vec3::new(x1, 0.0, zc + half),
    ];
    let t = vec![[0, 3, 4], [0, 4, 1], [1, 4, 5], [1, 5, 2], [0, 1, 2], [3, 5, 4]];
    s.push(&v, &t, TERRAIN_LAYER, 4);
}

/// Analytic sun visibility on flat ground at (x, z) behind the gnomon ridge (a long
/// crest at height RIDGE_H, z = RIDGE_Z), sun from -z at `el` (rad), limb-darkened disc
/// of angular radius `radius`. Valid away from the ridge ends.
pub fn gnomon_ridge_visibility(z: f64, el: f64, radius: f64) -> f64 {
    use gnomon_geo::*;
    let dz = z - RIDGE_Z;
    if dz <= RIDGE_HALF_BASE {
        return f64::NAN;
    }
    let crest = (RIDGE_H / dz).atan();
    crate::horizon::sun_visibility(el, crest, radius)
}

/// `meadow-patch` stand-in: 10 x 10 m of grass (1,024 blades per m^2, 0.15 to 0.35 m,
/// 4 mm wide at the base, bent, random yaw) centred at the origin on flat ground.
pub fn meadow_patch(seed: u32) -> Scene {
    let mut s = Scene::default();
    s.ground(-512.0, -512.0, 512.0, 512.0, 4.0, &|_, _| 0.0);
    let per_side = 320u32; // 3.125 cm cells over 10 m
    let cell = 10.0 / per_side as f32;
    let mut verts = Vec::new();
    let mut tris: Vec<[u8; 3]> = Vec::new();
    for j in 0..per_side {
        for i in 0..per_side {
            let u = |ch| unit(seed, i, j, ch);
            let base = Vec3::new(-5.0 + (i as f32 + u(0)) * cell, 0.0, -5.0 + (j as f32 + u(1)) * cell);
            let h = 0.15 + 0.2 * u(2);
            let yaw = u(3) * std::f32::consts::TAU;
            let lean = 0.15 + 0.35 * u(4);
            let (side, fwd) = (Vec3::new(yaw.cos(), 0.0, yaw.sin()), Vec3::new(-yaw.sin(), 0.0, yaw.cos()));
            let w0 = 0.002;
            let b = verts.len() as u8;
            for (k, f) in [0.0f32, 0.35, 0.7].iter().enumerate() {
                let c = base + Vec3::Y * (h * f) + fwd * (h * lean * f * f);
                let w = w0 * (1.0 - 0.5 * k as f32 / 2.0);
                verts.push(c - side * w);
                verts.push(c + side * w);
            }
            verts.push(base + Vec3::Y * h + fwd * (h * lean));
            tris.extend_from_slice(&[[b, b + 1, b + 3], [b, b + 3, b + 2], [b + 2, b + 3, b + 5], [b + 2, b + 5, b + 4], [b + 4, b + 5, b + 6]]);
            if tris.len() + 5 > 125 {
                s.push(&verts, &tris, GRASS_LAYER, 5);
                verts.clear();
                tris.clear();
            }
        }
    }
    if !tris.is_empty() {
        s.push(&verts, &tris, GRASS_LAYER, 5);
    }
    s
}

/// `forest-edge` stand-in: firs (15 to 25 m, 0.06 per m^2 where a cover hash allows) for
/// x < 0 over 300 x 300 m, open meadow for x >= 0, plus 40 boulders in the meadow.
pub fn forest_edge(seed: u32) -> Scene {
    let mut s = Scene::default();
    s.ground(-1024.0, -1024.0, 1024.0, 1024.0, 4.0, &|_, _| 0.0);
    let cell = 4.08f32; // 0.06 per m^2
    let n = (150.0 / cell) as i32;
    for j in -n..n {
        for i in -n..0 {
            let (a, b) = (i as u32, j as u32);
            if unit(seed ^ 0x11, a, b, 9) < 0.25 {
                continue;
            }
            let x = (i as f32 + unit(seed, a, b, 0)) * cell;
            let z = (j as f32 + unit(seed, a, b, 1)) * cell;
            if !(-150.0..=150.0).contains(&z) {
                continue;
            }
            s.fir(Vec3::new(x, 0.0, z), 15.0 + 10.0 * unit(seed, a, b, 2), unit(seed, a, b, 3) * std::f32::consts::TAU);
        }
    }
    for k in 0..40u32 {
        let x = 5.0 + 140.0 * unit(seed ^ 0x22, k, 0, 0);
        let z = -140.0 + 280.0 * unit(seed ^ 0x22, k, 0, 1);
        let r = 0.3 + 1.2 * unit(seed ^ 0x22, k, 0, 2);
        s.cuboid(Vec3::new(x - r, 0.0, z - r), Vec3::new(x + r, 1.4 * r, z + r), TERRAIN_LAYER);
    }
    s
}

/// Flight world for the timing stand-ins: render-core's stress ground (8 x 8-cell
/// clusters refined to `cell_px` at their nearest point, out to 8 km) plus a fir field
/// (one 92-triangle cluster per tree, 0.01 per m^2 where cover allows, within the
/// corridor of the paths), clear within 40 m of the landing target at the origin.
pub struct FlightWorld {
    pub scene: Scene,
    /// Per frame of the precomputed path: candidate cluster indices.
    pub candidates: Vec<Vec<u32>>,
    pub cameras: Vec<DVec3>,
    pub views: Vec<Mat4>,
    pub agl: Vec<f64>,
    tree_tiles: Vec<((i64, i64), Vec<u32>)>,
}

/// Ground height of the flight world (render-core's `stress_ground`).
pub fn flight_ground(x: f64, z: f64) -> f64 {
    stw_render_core::scene::stress_ground(x, z)
}

/// A camera on a precomputed path: world position, view rotation (camera-relative).
pub type PathPose = (DVec3, Mat4, f64);

/// `stress-1000mph-100m` stand-in (render-core scene): frames 1300..=2299, level flight
/// at 447.04 m/s, 100 m above the ground, pitch -15 deg, heading -z.
pub fn stress_path() -> Vec<PathPose> {
    use stw_render_core::scene::{STRESS_FIRST_FRAME, STRESS_LAST_FRAME, stress_camera};
    (STRESS_FIRST_FRAME..=STRESS_LAST_FRAME)
        .map(|f| {
            let c = stress_camera(f);
            (c, Mat4::from_rotation_x(15f32.to_radians()), c.y - flight_ground(c.x, c.z))
        })
        .collect()
}

/// Landing stand-in (the landing segment of `twin-peaks-walk`): 600 frames from 1,000 m
/// to 1.7 m above the ground, height falling exponentially, moving towards the target
/// at the origin from 2 km south, pitch from -40 to -8 deg.
pub fn landing_path() -> Vec<PathPose> {
    (0..600)
        .map(|f| {
            let t = f as f64 / 599.0;
            let agl = 1000.0 * (1.7f64 / 1000.0).powf(t);
            let z = 2000.0 * (1.0 - t).powi(2);
            let pitch = (40.0 - 32.0 * t) as f32;
            let c = DVec3::new(0.0, flight_ground(0.0, z) + agl, z);
            (c, Mat4::from_rotation_x(pitch.to_radians()), agl)
        })
        .collect()
}

impl FlightWorld {
    /// Builds the pool for every pose of `path` (terrain from render-core's `TerrainPool`,
    /// trees per 64 m tile within `tree_radius` m of the camera).
    pub fn new(path: &[PathPose], height_px: u32, cell_px: f32, tree_radius: f64, seed: u32) -> Self {
        let mut pool = stw_render_core::scene::TerrainPool::new(height_px, cell_px, 8000.0);
        let terrain: Vec<Vec<u32>> = path.iter().map(|p| pool.candidates(p.0)).collect();
        let mut scene = Scene::default();
        // Terrain clusters: copy the pool; anchors recovered from the pool's own
        // camera-relative anchors at the origin.
        let rel0 = pool.anchors_rel(DVec3::ZERO);
        scene.set = pool.set.clone();
        scene.anchors = rel0.iter().map(|a| DVec3::new(a[0] as f64, a[1] as f64, a[2] as f64)).collect();
        // f32 anchors lose precision far out; rebuild them exactly from the pool nodes.
        for (i, a) in scene.anchors.iter_mut().enumerate() {
            let (x0, z0, size) = pool.node(i as u32);
            let (cx, cz) = (x0 + size / 2.0, z0 + size / 2.0);
            *a = DVec3::new(cx, flight_ground(cx, cz), cz);
        }
        let mut world = Self { scene, candidates: Vec::new(), cameras: Vec::new(), views: Vec::new(), agl: Vec::new(), tree_tiles: Vec::new() };
        let mut tiles = std::collections::BTreeMap::new();
        for (pose, terr) in path.iter().zip(terrain) {
            let mut c = terr;
            let r = (tree_radius / 64.0).ceil() as i64;
            let (ti, tj) = ((pose.0.x / 64.0).floor() as i64, (pose.0.z / 64.0).floor() as i64);
            for j in tj - r..=tj + r {
                for i in ti - r..=ti + r {
                    let (cx, cz) = ((i as f64 + 0.5) * 64.0, (j as f64 + 0.5) * 64.0);
                    if (cx - pose.0.x).hypot(cz - pose.0.z) > tree_radius {
                        continue;
                    }
                    let ids = tiles.entry((i, j)).or_insert_with(|| world.tile_trees(i, j, seed));
                    c.extend_from_slice(ids);
                }
            }
            world.candidates.push(c);
            world.cameras.push(pose.0);
            world.views.push(pose.1);
            world.agl.push(pose.2);
        }
        world.tree_tiles = tiles.into_iter().collect();
        world
    }

    fn tile_trees(&mut self, i: i64, j: i64, seed: u32) -> Vec<u32> {
        let mut out = Vec::new();
        let (a, b) = (i as u32, j as u32);
        // Cover: half of the tiles are forest (hash), the rest open.
        if unit(seed ^ 0x77, a, b, 0) < 0.5 {
            return out;
        }
        for k in 0..41u32 {
            let x = (i as f64 + unit(seed, a, b, 2 * k) as f64) * 64.0;
            let z = (j as f64 + unit(seed, a, b, 2 * k + 1) as f64) * 64.0;
            if x.hypot(z) < 40.0 {
                continue;
            }
            let base = Vec3::new(x as f32, flight_ground(x, z) as f32, z as f32);
            out.push(self.scene.set.headers.len() as u32);
            let h = 15.0 + 10.0 * unit(seed ^ 0x33, a, b, k);
            self.scene.fir(base, h, unit(seed ^ 0x44, a, b, k) * std::f32::consts::TAU);
        }
        out
    }

    /// Trees in the pool.
    pub fn tree_count(&self) -> usize {
        self.tree_tiles.iter().map(|t| t.1.len()).sum()
    }
}

// ---------------------------------------------------------------------------------
// Rig: one frame graph with render-core's culled visibility and lighting

const SUN_READBACK: ResourceId = ResourceId::Shared("test.sun_readback");

fn row_bytes(w: u32) -> u32 {
    (w * 2).div_ceil(256) * 256
}

/// Copies `light.sun_vis` and `light.resolved_scale` into a buffer each frame.
struct Readback {
    w: u32,
    h: u32,
}

impl Pass for Readback {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "test.sun_readback",
            kind: PassKind::Copy,
            reads: &[LIGHT_SUN_VIS, LIGHT_RESOLVED_SCALE],
            writes: &[SUN_READBACK],
            max_dispatches: 2,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let r = ctx.resources;
        let rb = row_bytes(self.w);
        let dst = r.buffer(SUN_READBACK);
        let enc = ctx.encoder();
        for (k, id) in [LIGHT_SUN_VIS, LIGHT_RESOLVED_SCALE].into_iter().enumerate() {
            enc.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo { texture: r.texture(id), mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                wgpu::TexelCopyBufferInfo {
                    buffer: dst,
                    layout: wgpu::TexelCopyBufferLayout { offset: k as u64 * (rb * self.h) as u64, bytes_per_row: Some(rb), rows_per_image: Some(self.h) },
                },
                wgpu::Extent3d { width: self.w, height: self.h, depth_or_array_layers: 1 },
            );
        }
    }
}

/// One camera, sun and scene state for [`Rig::frame`].
#[derive(Clone, Debug)]
pub struct RigFrame<'a> {
    pub camera: DVec3,
    /// Camera rotation (camera-relative view matrix without translation).
    pub view: Mat4,
    pub sun: DVec3,
    pub angular_radius: f64,
    pub agl: f64,
    pub candidates: &'a [u32],
    pub horizon: &'a [HorizonPageDesc],
    pub cloud: Option<CloudMapping>,
    pub debug: SunDebugTerm,
    pub frame: u32,
}

/// Graph with render-core's culled visibility, lighting and an optional readback.
pub struct Rig {
    pub graph: FrameGraph,
    pub culling: Culling,
    pub lighting: Lighting,
    pub width: u32,
    pub height: u32,
    anchors: Vec<DVec3>,
    last_camera: Option<DVec3>,
    readback: bool,
}

/// The reversed-Z infinite projection used by the rig (render-core scenes: 60 deg).
pub fn projection(w: u32, h: u32) -> Mat4 {
    stw_render_core::scene::projection(w, h)
}

/// A view rotation looking from `eye` at `target` (y up).
pub fn look_at(eye: DVec3, target: DVec3) -> Mat4 {
    Mat4::look_to_rh(Vec3::ZERO, (target - eye).normalize().as_vec3(), Vec3::Y)
}

impl Rig {
    #[allow(clippy::too_many_arguments)]
    pub fn new(gpu: &GpuContext, scene: &Scene, width: u32, height: u32, mode: LightingMode, sun: SunDesc, readback: bool, horizon_pages: u32) -> Self {
        let mut graph = FrameGraph::new(gpu, 64);
        let max_candidates = scene.set.headers.len().max(1) as u32;
        let culling = add_culled_visibility(&mut graph, gpu, width, height, max_candidates);
        vis::upload_clusters(&mut graph, gpu, &scene.set);
        let lighting = add_lighting(
            &mut graph,
            gpu,
            &LightingDesc {
                width,
                height,
                mode,
                world_seed: 20_261_211,
                horizon_pages,
                sky_sh9: constant_sky_sh9([3.0, 5.0, 9.0]),
                sun: Some(sun),
            },
        );
        graph.import_texture(
            COLOR_HDR,
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("color.hdr"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }),
        );
        if readback {
            graph.import_buffer(
                SUN_READBACK,
                gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("test.sun_readback"),
                    size: 2 * (row_bytes(width) * height) as u64,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                }),
            );
            graph.add_pass(Box::new(Readback { w: width, h: height }));
        }
        Self { graph, culling, lighting, width, height, anchors: scene.anchors.clone(), last_camera: None, readback }
    }

    /// Records and submits one frame. Returns the cascade plan.
    pub fn frame(&mut self, gpu: &GpuContext, f: &RigFrame) -> crate::sun::CascadePlan {
        let view_proj = projection(self.width, self.height) * f.view;
        let rel: Vec<[f32; 4]> = self.anchors.iter().map(|a| (*a - f.camera).as_vec3().extend(0.0).to_array()).collect();
        vis::write_anchors(&self.graph, gpu, &rel);
        self.culling.set_candidates(&self.graph, gpu, f.candidates);
        let delta = self.last_camera.map_or(Vec3::ZERO, |c| (f.camera - c).as_vec3());
        self.culling.set_camera(&self.graph, gpu, view_proj, delta, stw_render_core::cull::CullMode::FrustumOcclusion, f.frame);
        self.last_camera = Some(f.camera);
        let s = f.sun.normalize().as_vec3();
        self.lighting.write_frame(
            &self.graph,
            gpu,
            &LightFrame {
                key: BodyLight { dir: s.to_array(), angular_radius: f.angular_radius as f32, rgb: [1000.0; 3] },
                key_is_moon: false,
                second: None,
                frame_index: f.frame,
            },
        );
        let plan = self.lighting.write_sun(
            gpu,
            &SunFrame {
                camera: f.camera,
                view_proj,
                sun_dir: f.sun,
                angular_radius: f.angular_radius,
                height_above_ground: f.agl,
                caster_count: f.candidates.len() as u32,
                horizon_pages: f.horizon,
                cloud: f.cloud,
                frame_index: f.frame,
                debug: f.debug,
                key_height: None,
            },
        );
        self.graph.run_frame(gpu).expect("frame");
        plan
    }

    /// `light.sun_vis` and `light.resolved_scale` of the last frame (blocks).
    pub fn read(&mut self, gpu: &GpuContext) -> (Vec<f32>, Vec<f32>) {
        assert!(self.readback, "rig built without readback");
        self.graph.finish(gpu);
        let src = self.graph.resources().buffer(SUN_READBACK);
        let size = src.size();
        let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sun readback map"),
            size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(src, 0, &dst, 0, size);
        gpu.queue.submit([enc.finish()]);
        dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let bytes = dst.slice(..).get_mapped_range().expect("mapped").to_vec();
        dst.unmap();
        let rb = row_bytes(self.width) as usize;
        let plane = |k: usize| -> Vec<f32> {
            let base = k * rb * self.height as usize;
            (0..self.height as usize)
                .flat_map(|y| (0..self.width as usize).map(move |x| (y, x)))
                .map(|(y, x)| {
                    let o = base + y * rb + 2 * x;
                    f16_to_f32(u16::from_le_bytes([bytes[o], bytes[o + 1]]))
                })
                .collect()
        };
        (plane(0), plane(1))
    }

    /// Writes one 64 x 64 horizon page (16 sectors x u16 per texel, 8 words) at `slot`.
    pub fn write_horizon_page(&self, gpu: &GpuContext, slot: u32, words: &[u32]) {
        let bytes = crate::HORIZON_PAGE_TEXELS * crate::HORIZON_TEXEL_BYTES;
        gpu.queue.write_buffer(self.graph.resources().buffer(LIGHT_HORIZON_PAGES), slot as u64 * bytes, bytemuck::cast_slice(words));
    }
}

/// IEEE binary16 to f32.
pub fn f16_to_f32(h: u16) -> f32 {
    let s = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let e = ((h >> 10) & 0x1f) as i32;
    let m = (h & 0x3ff) as f32;
    match e {
        0 => s * m * 2f32.powi(-24),
        31 => if m == 0.0 { s * f32::INFINITY } else { f32::NAN },
        _ => s * (1.0 + m / 1024.0) * 2f32.powi(e - 15),
    }
}

/// Projects a world point to pixel coordinates (x right, y down) for camera `eye`/`view`.
pub fn project(p: DVec3, eye: DVec3, view: Mat4, w: u32, h: u32) -> Option<[f64; 2]> {
    let c = projection(w, h) * view * (p - eye).as_vec3().extend(1.0);
    if c.w <= 0.0 {
        return None;
    }
    Some([((c.x / c.w) as f64 * 0.5 + 0.5) * w as f64, (0.5 - (c.y / c.w) as f64 * 0.5) * h as f64])
}

/// World point on the plane y = `plane_y` seen through pixel centre (px, py).
pub fn unproject_to_plane(px: f64, py: f64, eye: DVec3, view: Mat4, w: u32, h: u32, plane_y: f64) -> Option<DVec3> {
    let inv = (projection(w, h) * view).inverse();
    let ndc = glam::Vec4::new(((px / w as f64) * 2.0 - 1.0) as f32, (1.0 - (py / h as f64) * 2.0) as f32, 0.5, 1.0);
    let p = inv * ndc;
    let dir = (p.truncate() / p.w).as_dvec3().normalize();
    if dir.y.abs() < 1e-9 {
        return None;
    }
    let t = (plane_y - eye.y) / dir.y;
    (t > 0.0).then(|| eye + dir * t)
}
