//! `shrubs.near`: the crowns of `shrubs.surface` within about 70 m as wood and single leaves
//! (ADR 0095). The placement is the CPU twin of the shader's crown lattice (same cells, hashes,
//! patches, clone heights), with the terrain shift read from a height raster; the pass draws
//! into `trees_broadleaf.surface` and `vis.depth` after the trees, in that contract's units
//! (rgb shade, a = 1 + direct share). Leaves come from the vertex index alone: no mesh, no
//! texture. A crown is drawn here while its hash is under the fade at its distance, by
//! `shrubs.surface` otherwise.

use rayon::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glam::{DVec3, DVec4, Vec3};
use stw_ecology::phenology::{Kind, community_kinds};
use stw_ecology::{CommunityField, field::{W_WATER, interp_state}};
use stw_planet_shape::{ecef_to_geodetic, finest_to_normal, geodetic_from_normal, geodetic_to_ecef, normal_from_geodetic, normal_to_key};
use stw_procgen_core::noise::pcg3d;
use stw_procgen_core::noise3::{LatticePoint3, gnoise3};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, taau::{MOTION, MOTION_FORMAT}, vis::VIS_DEPTH};

use crate::*;

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/near.spv"));
pub const NEAR_PASS: &str = "shrubs.near";
/// The trees' published surface (layers/trees-broadleaf README, "Outputs").
pub const TREES_SURFACE: ResourceId = ResourceId::Shared("trees_broadleaf.surface");
/// Leaf quads of a full crown; a level halves them.
const LEAVES: u32 = 6000;
const LEVELS: usize = 8;
/// Leaves drawn per squared pixel of crown height.
const LEAVES_PER_PX2: f64 = 0.2;
const MAX_NEAR: usize = 1 << 15;
/// Every crown drawn here also casts into the trees' sun depth map: within this distance (m)
/// with stems and this many leaves, beyond it as fewer, larger leaves alone.
const CASTER_M: f32 = 55.0;
const CASTER_LEAVES: [f32; 2] = [230.0, 90.0];
const FAR_CASTER_LEAVES: f32 = 48.0;
const MAX_CASTERS: usize = 1 << 14;
/// Leaves of a crown in the trees' fine sun map (ADR 0135) at `FINE_M` (m) from the camera;
/// beyond, as many as its size on screen needs.
const FINE_LEAVES: [f32; 2] = [2400.0, 2400.0];
const FINE_M: f32 = 14.0;
/// The trees' sun depth map (layers/trees-broadleaf `pass::SUN_DEPTH`).
pub const TREES_SUN: ResourceId = ResourceId::Shared("trees_broadleaf.sun_depth");
pub const SUN_PASS: &str = "shrubs.near_sun";
/// Their fine sun map (`pass::SUN_NEAR`).
pub const TREES_SUN_FINE: ResourceId = ResourceId::Shared("trees_broadleaf.sun_near");
pub const SUN_FINE_PASS: &str = "shrubs.near_sun_fine";
/// The placement re-runs when the camera has moved this far (m).
const REPLACE_M: f64 = 24.0;
/// A background placement is applied this many frames after it starts (rule 3).
const APPLY_AFTER_FRAMES: u64 = 8;

pub type HeightFn = Arc<dyn Fn(f64, f64) -> f64 + Send + Sync>;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct NearShrub {
    /// Base relative to the camera (ECEF m, set per frame) and crown height.
    pub pos_h: [f32; 4],
    /// Ground vertical (ECEF) and crown radius.
    pub up_r: [f32; 4],
    /// Colour factor and kind (0 oak, 0.25 maple, 1 sagebrush, 2 rabbitbrush).
    pub tint: [f32; 4],
    pub seed: u32,
    /// Leaves drawn in full detail, and the count drawn this frame (floats' bits).
    pub full: f32,
    pub drawn: f32,
    /// How closed the canopy around the crown is (0 to 1).
    pub closed: f32,
    /// Rise of the ground per metre east and north.
    pub slope: [f32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct NearFrame {
    view_proj: [[f32; 4]; 4],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
    wind_field: stw_wind::FieldRows,
}

pub struct NearInput {
    pub camera_ecef: DVec3,
    pub view_proj: glam::DMat4,
    pub px_angle: f64,
    pub sun_dir: DVec3,
    pub sun_w: [f32; 3],
    pub sky_w: [f32; 3],
    /// The trees' sun projection (`TreesBroadleaf::sun_projection`); None without their map.
    pub sun_proj: Option<glam::DMat4>,
    /// The same for their fine sun map (`TreesBroadleaf::near_projection`).
    pub sun_fine: glam::DMat4,
    /// Rows of the shared wind field (layers/wind/shaders/wind.slang, ADR 0100).
    pub wind_field: stw_wind::FieldRows,
    /// Day of year of the world date (ADR 0130).
    pub doy: f32,
}

pub struct NearPlacement {
    pub cover: ShrubCover,
    pub field: Arc<CommunityField>,
    pub height: HeightFn,
    /// Ground (ECEF) where no crown roots, such as a creek.
    pub keep_out: Option<Arc<dyn Fn(DVec3) -> bool + Send + Sync>>,
    forms: Vec<[f32; 4]>,
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn noise_cdf(z: f32) -> f32 {
    0.5 * ((0.851 * z).tanh() + 1.0)
}
fn phi_inv(p: f32) -> f32 {
    (2.0 * p - 1.0).clamp(-0.9999, 0.9999).atanh() / 0.851
}

/// Draw level holding a crown of this many leaves.
fn level_of(leaves: f32) -> usize {
    ((LEAVES as f32 / leaves).log2().floor().max(0.0) as usize).min(LEVELS - 1)
}

/// Whether the ground may come within `reach` (m) of the camera although the ground straight
/// below is farther: beside a steep face, where `shrubs.surface` still leaves its near crowns
/// to this pass. Sixteen samples and a margin; a false yes only costs a placement.
fn ground_within(height: &HeightFn, camera: DVec3, reach: f64) -> bool {
    let (lat, lon, _) = ecef_to_geodetic(camera);
    (0..16).any(|k| {
        let (r, a) = (reach * if k < 8 { 0.5 } else { 1.0 }, k as f64 * std::f64::consts::FRAC_PI_4);
        let (la, lo) = (lat + r * a.sin() / 6_371_000.0, lon + r * a.cos() / (6_386_000.0 * lat.cos()));
        let ground = geodetic_to_ecef(la, lo, height(la.to_degrees(), lo.to_degrees()));
        (ground - camera).length() < 1.35 * reach
    })
}

/// Terrain positions at the nodes of the cube-sphere's level-22 grid (about 2 m) around a point.
/// The nodes belong to the planet, not to the call, so two placements agree bit for bit where
/// they overlap and a crown never flips because the camera moved.
struct Raster {
    face: u8,
    i0: i64,
    j0: i64,
    ni: i64,
    nj: i64,
    pos: Vec<DVec3>,
}

const RASTER_LEVEL: u8 = 22;

fn up_of(p: DVec3) -> DVec3 {
    let (lat, lon, _) = ecef_to_geodetic(p);
    normal_from_geodetic(lat, lon)
}

impl Raster {
    fn build(height: &HeightFn, c: DVec3, half: f64) -> Self {
        let (key, _) = normal_to_key(up_of(c), RASTER_LEVEL);
        let (ci, cj) = (key.i as i64, key.j as i64);
        let last = 1i64 << RASTER_LEVEL;
        let node = |i: i64, j: i64| {
            let shift = 32 - RASTER_LEVEL;
            let (lat, lon) = geodetic_from_normal(finest_to_normal(key.face, (i as u64) << shift, (j as u64) << shift));
            geodetic_to_ecef(lat, lon, height(lat.to_degrees(), lon.to_degrees()))
        };
        // node spacing here (the grid is finest at the face corners), then the reach in cells
        let surf = |i: i64, j: i64| {
            let shift = 32 - RASTER_LEVEL;
            let (lat, lon) = geodetic_from_normal(finest_to_normal(key.face, (i as u64) << shift, (j as u64) << shift));
            geodetic_to_ecef(lat, lon, 0.0)
        };
        let (di, dj) = ((surf(ci + 1, cj) - surf(ci, cj)).length(), (surf(ci, cj + 1) - surf(ci, cj)).length());
        let (hi, hj) = ((1.3 * half / di).ceil() as i64, (1.3 * half / dj).ceil() as i64);
        let (i0, j0) = ((ci - hi).max(0), (cj - hj).max(0));
        let (ni, nj) = ((ci + hi).min(last) - i0 + 1, (cj + hj).min(last) - j0 + 1);
        let pos = (0..nj * ni).into_par_iter().map(|k| node(i0 + k % ni, j0 + k / ni)).collect();
        Raster { face: key.face, i0, j0, ni, nj, pos }
    }

    /// Terrain point and normal under `q` (ECEF); None outside or on another cube face.
    fn at(&self, q: DVec3) -> Option<(DVec3, DVec3)> {
        let (key, f) = normal_to_key(up_of(q), RASTER_LEVEL);
        let (i, j) = (key.i as i64 - self.i0, key.j as i64 - self.j0);
        if key.face != self.face || i < 1 || j < 1 || i + 2 >= self.ni || j + 2 >= self.nj {
            return None;
        }
        let p = |i: i64, j: i64| self.pos[(j * self.ni + i) as usize];
        let bil = |i: i64, j: i64| (p(i, j) * (1.0 - f.x) + p(i + 1, j) * f.x) * (1.0 - f.y) + (p(i, j + 1) * (1.0 - f.x) + p(i + 1, j + 1) * f.x) * f.y;
        let g = bil(i, j);
        let n = (bil(i + 1, j) - bil(i - 1, j)).cross(bil(i, j + 1) - bil(i, j - 1)).normalize();
        Some((g, if n.dot(g) < 0.0 { -n } else { n }))
    }
}

impl NearPlacement {
    pub fn new(cover: ShrubCover, field: Arc<CommunityField>, height: HeightFn) -> Self {
        Self { cover, field, height, keep_out: None, forms: forms_table() }
    }

    /// Crowns within `radius` of `centre` (ECEF): base (ECEF), up, height, radius, tint, kind,
    /// seed, fade hash, closure. Same lattice and hashes as `crowns_along`.
    pub fn place(&self, centre: DVec3, radius: f64) -> Vec<(DVec3, NearShrub, f32)> {
        let ras = Raster::build(&self.height, centre, radius + CONCAVITY_SPACING_M as f64 + 8.0);
        let (oct, seed) = pass::seeds();
        let var_all: f32 = oct.iter().map(|o| o.1 * o.1).sum();
        let cell = CROWN_CELL_M as f64;
        let up0 = up_of(centre);
        let mut cells: Vec<[i32; 3]> = ras
            .pos
            .par_iter()
            .filter(|p| {
                let d = **p - centre;
                (d - up0 * d.dot(up0)).length_squared() <= radius * radius
            })
            .flat_map_iter(|p| {
                let c = (*p / cell).floor();
                (0..27).map(move |k| [c.x as i32 + k % 3 - 1, c.y as i32 + (k / 3) % 3 - 1, c.z as i32 + k / 9 - 1])
            })
            .collect();
        cells.par_sort_unstable();
        cells.dedup();
        let u24 = |x: u32| (x >> 8) as f32 / 16_777_216.0;
        // in the order of the cells, whatever the thread count
        let crown = |c: [i32; 3]| {
            let cu = c.map(|v| v as u32);
            let hs = pcg3d([cu[0] ^ seed[0], cu[1] ^ seed[1], cu[2] ^ seed[2]]);
            let h2 = pcg3d([hs[0] ^ seed[2], hs[1] ^ seed[0], hs[2] ^ seed[1]]);
            let q = DVec3::new(c[0] as f64 + u24(h2[0]) as f64, c[1] as f64 + u24(h2[1]) as f64, c[2] as f64 + u24(h2[2]) as f64) * cell;
            let (g, n) = ras.at(q)?;
            if (q - g).dot(n).abs() >= 0.5 * cell {
                return None;
            }
            let (lat, lon, hh) = ecef_to_geodetic(g);
            let up = normal_from_geodetic(lat, lon);
            let (key, _) = normal_to_key(up, 32);
            let wd = state_filtered(&self.field, key.face as u32, key.i, key.j);
            let (id0, id1) = (wd & 1023, (wd >> 10) & 1023);
            if id0 >= W_WATER {
                return None;
            }
            let w0 = ((wd >> 20) & 255) as f32 / 255.0;
            let f0 = self.forms[id0 as usize * FORM_STRIDE];
            let f1 = if id1 < W_WATER { self.forms[id1 as usize * FORM_STRIDE] } else { f0 };
            let cv = self.cover.at(key.face as u32, key.i, key.j);
            let site = Site::of([f0, f1], w0, cv, hh as f32)?;
            // terrain shift, from the raster (the shader: from vis.depth)
            let sp = CONCAVITY_SPACING_M as f64;
            let e = DVec3::Z.cross(up).normalize();
            let no = up.cross(e);
            let ring: Option<Vec<DVec3>> = (0..8)
                .map(|k| {
                    let a = k as f64 * std::f64::consts::FRAC_PI_4;
                    ras.at(g + (e * a.cos() + no * a.sin()) * sp).map(|r| r.0)
                })
                .collect();
            let ring = ring?;
            let mean = ring.iter().fold(DVec3::ZERO, |a, b| a + *b) / 8.0;
            let r2 = ring.iter().map(|p| (*p - g).length_squared()).sum::<f64>() / 8.0;
            let conc = n.dot(mean - g) * sp * sp / r2.max(1.0);
            let nr = (ring[4] - ring[0]).cross(ring[6] - ring[2]).normalize();
            let nr = if nr.dot(n) < 0.0 { -nr } else { nr };
            let south = -(DVec3::Z - up * up.z).normalize();
            let ins = lat.tan() * (n - nr).dot(south);
            let tshift = (TOPO_CONCAVITY as f64 * conc).clamp(-2.0, 2.0) as f32 - TOPO_ASPECT * ins as f32;
            let tshift = if site.sage { 0.0 } else { tshift };
            let base = q - (q - g).dot(n) * n;
            let lp = LatticePoint3::from_metres(base.to_array());
            let z: f32 = oct.iter().map(|(w, a, sd)| a * gnoise3(&lp, *w, sd).v).sum::<f32>() / GNOISE3_RMS / var_all.sqrt();
            let zt = if site.occ_mean < 0.999 { phi_inv(1.0 - site.occ_mean) - tshift } else { -10.0 };
            let pp = noise_cdf((z - zt) / EDGE_HALF_WIDTH);
            if u24(hs[0]) >= pp * site.keep {
                return None;
            }
            if self.keep_out.as_ref().is_some_and(|f| f(base)) {
                return None;
            }
            let cr = Crown::of(c, hs, h2, seed, &site, pp, if site.occ_mean < 0.999 { z - zt } else { f32::INFINITY });
            // which of the two turns here (ADR 0130), in the community's own shares
            let (k0, k1) = (community_kinds(id0 as u16), community_kinds(if id1 < W_WATER { id1 } else { id0 } as u16));
            let share = |k: Kind| k0[k as usize] * w0 + k1[k as usize] * (1.0 - w0);
            let maple = share(Kind::Maple) > cr.pick * (share(Kind::Maple) + share(Kind::Oak));
            let kind = if cr.sage { if hs[1] >> 30 == 0 { 2.0 } else { 1.0 } } else if maple { 0.25 } else { 0.0 };
            let full = LEAVES as f32 * if cr.sage { (cr.r / 0.6).powi(2) } else { (cr.r / 1.6).powi(2) * 1.2 };
            Some((
                base,
                NearShrub {
                    pos_h: [0.0, 0.0, 0.0, cr.h],
                    up_r: [up.x as f32, up.y as f32, up.z as f32, cr.r],
                    tint: [cr.tint[0], cr.tint[1], cr.tint[2], kind],
                    seed: hs[1] ^ h2[2],
                    full: full.clamp(600.0, LEAVES as f32),
                    drawn: 0.0,
                    closed: if cr.sage { 0.0 } else { pp * site.c_in },
                    slope: [e, no].map(|a| (-n.dot(a) / n.dot(up).max(0.3)) as f32),
                },
                near_u(h2),
            ))
        };
        cells.into_par_iter().filter_map(crown).collect()
    }
}

/// Handover hash of a crown (low bytes of the jitter hash); twin of the shader's `near_u`.
pub fn near_u(h2: [u32; 3]) -> f32 {
    (((h2[0] & 0xff) << 8) | (h2[1] & 0xff)) as f32 / 65_536.0
}

/// Share of the crowns drawn as leaves at a distance (m).
pub fn near_fade(sage: bool, d: f32) -> f32 {
    let f = if sage { SAGE_FADE_M } else { NEAR_FADE_M };
    1.0 - smoothstep(f[1], f[0], d)
}

/// Community word blended between the four nearest level-20 cell centres, as the shader's
/// `state_filtered` close to the camera.
fn state_filtered(field: &CommunityField, face: u32, i: u32, j: u32) -> u32 {
    const S: u32 = 32 - 20;
    let (ii, jj) = (i.saturating_sub(1 << (S - 1)), j.saturating_sub(1 << (S - 1)));
    let (kx, ky) = (ii >> S, jj >> S);
    let (fx, fy) = ((ii >> (S - 8)) & 255, (jj >> (S - 8)) & 255);
    let c = |a: u32, b: u32| field.stored_state(20, face, kx + a, ky + b);
    interp_state(&[c(0, 0), c(1, 0), c(0, 1), c(1, 1)], &[(256 - fx) * (256 - fy), fx * (256 - fy), (256 - fx) * fy, fx * fy])
}

type Placed = Vec<(DVec3, NearShrub, f32)>;

struct NearState {
    frame: u64,
    pending: Option<(u64, DVec3, std::sync::mpsc::Receiver<Placed>)>,
    centre: DVec3,
    list: Placed,
    draws: Vec<(u32, std::ops::Range<u32>)>,
    casters: [Vec<(u32, std::ops::Range<u32>)>; 2],
}

struct Shared {
    pipe: wgpu::RenderPipeline,
    sun_pipe: Option<wgpu::RenderPipeline>,
    frame: wgpu::Buffer,
    /// Uniforms for the trees' sun map and their fine sun map.
    sun_frames: [wgpu::Buffer; 2],
    inst: wgpu::Buffer,
    state: RefCell<NearState>,
}

pub struct NearShrubs {
    shared: Rc<Shared>,
    place: Arc<NearPlacement>,
}

impl NearShrubs {
    /// `sun_map`: the trees publish their sun depth map, and near crowns cast into it.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, place: NearPlacement, sun_map: bool) -> Self {
        let dev = &gpu.device;
        let module = gpu.shader_module("shrubs.near", SPIRV);
        let attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Uint32, 4 => Float32, 5 => Float32, 6 => Float32, 7 => Float32x2];
        let mk = |sun: bool| dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(NEAR_PASS),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("near_vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<NearShrub>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &attrs })],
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
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("near_fs"),
                compilation_options: Default::default(),
                targets: if sun { &[] } else { &[
                    Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba16Float, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                    Some(wgpu::ColorTargetState { format: MOTION_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL }),
                ] },
            }),
            multiview_mask: None,
            cache: None,
        });
        let buf = |label, size, usage| dev.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
        let frame = buf("shrubs.near.frame", std::mem::size_of::<NearFrame>() as u64, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST);
        let sun_frames = [0, 1].map(|_| buf("shrubs.near.sun_frame", std::mem::size_of::<NearFrame>() as u64, wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST));
        let inst = buf("shrubs.near.instances", ((MAX_NEAR + 2 * MAX_CASTERS) * std::mem::size_of::<NearShrub>()) as u64, wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST);
        let state = RefCell::new(NearState { frame: 0, pending: None, centre: DVec3::ZERO, list: Vec::new(), draws: Vec::new(), casters: Default::default() });
        let shared = Rc::new(Shared { pipe: mk(false), sun_pipe: sun_map.then(|| mk(true)), frame, sun_frames, inst, state });
        if sun_map {
            graph.add_pass(Box::new(NearPass { shared: shared.clone(), map: Some(0), bind: None }));
            graph.add_pass(Box::new(NearPass { shared: shared.clone(), map: Some(1), bind: None }));
        }
        graph.add_pass(Box::new(NearPass { shared: shared.clone(), map: None, bind: None }));
        Self { shared, place: Arc::new(place) }
    }

    pub fn set_frame(&self, gpu: &GpuContext, f: &NearInput) {
        let mut st = self.shared.state.borrow_mut();
        let outer = NEAR_FADE_M[0] as f64;
        let (lat, lon, h) = ecef_to_geodetic(f.camera_ecef);
        st.draws.clear();
        st.casters = Default::default();
        let below = (self.place.height)(lat.to_degrees(), lon.to_degrees());
        if h - below > outer && !ground_within(&self.place.height, f.camera_ecef, outer) {
            return;
        }
        // Centres snap to a planet-fixed grid, so the set drawn depends on the pose only.
        let centre = (f.camera_ecef / REPLACE_M).round() * REPLACE_M;
        st.frame += 1;
        let r = outer + REPLACE_M;
        let now = st.frame;
        if let Some((_, c, rx)) = st.pending.take_if(|p| now >= p.0 + APPLY_AFTER_FRAMES) {
            st.list = rx.recv().expect("shrubs.near placement");
            st.centre = c;
        }
        if (centre - st.centre).length() > 4.0 * REPLACE_M {
            // first frame or a cut: block
            st.pending = None;
            let t = std::time::Instant::now();
            st.list = self.place.place(centre, r);
            st.centre = centre;
            eprintln!("shrubs.near: {} crowns placed in {:.0} ms", st.list.len(), t.elapsed().as_secs_f64() * 1e3);
        } else if centre != st.centre && st.pending.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            let p = self.place.clone();
            std::thread::spawn(move || {
                let _ = tx.send(p.place(centre, r));
            });
            st.pending = Some((st.frame, centre, rx));
        }
        let m = f.view_proj;
        let row = |i: usize| DVec4::new(m.x_axis[i], m.y_axis[i], m.z_axis[i], m.w_axis[i]);
        let planes = [row(3) + row(0), row(3) - row(0), row(3) + row(1), row(3) - row(1)].map(|p| p / p.truncate().length());
        let mut levels: Vec<Vec<NearShrub>> = vec![Vec::new(); LEVELS];
        let mut casters: [Vec<NearShrub>; 3] = Default::default();
        let mut fine: Vec<Vec<NearShrub>> = vec![Vec::new(); LEVELS];
        for (base, s, u) in &st.list {
            let mut s = *s;
            let rel = *base - f.camera_ecef;
            let sage = (s.tint[3] > 0.5) as usize;
            let gone = *u >= near_fade(sage == 1, rel.length() as f32);
            if f.sun_proj.is_some() && !gone {
                let pos_h = [rel.x as f32, rel.y as f32, rel.z as f32, s.pos_h[3]];
                let close = (rel.length() as f32) < CASTER_M;
                let (k, leaves) = if close { (sage, CASTER_LEAVES[sage]) } else { (2, FAR_CASTER_LEAVES) };
                casters[k].push(NearShrub { pos_h, drawn: leaves.min(s.full), ..s });
                let q = f.sun_fine * rel.extend(1.0);
                if q.x.abs().max(q.y.abs()) < 1.0 + 0.1 * s.up_r[3].max(s.pos_h[3]) as f64 {
                    let near = (FINE_M / rel.length() as f32).min(1.0).powi(2);
                    let drawn = (FINE_LEAVES[sage] * near).clamp(CASTER_LEAVES[sage], s.full);
                    fine[level_of(drawn)].push(NearShrub { pos_h, drawn, ..s });
                }
            }
            let h = s.pos_h[3] as f64;
            let up = Vec3::new(s.up_r[0], s.up_r[1], s.up_r[2]).as_dvec3();
            let centre = rel + up * 0.5 * h;
            let r = h.max(2.0 * s.up_r[3] as f64);
            if gone || planes.iter().any(|p| p.truncate().dot(centre) + p.w < -r) {
                continue;
            }
            let px = h / centre.length().max(0.5) / f.px_angle;
            s.drawn = ((px * px * LEAVES_PER_PX2) as f32).clamp(60.0, s.full);
            s.pos_h = [rel.x as f32, rel.y as f32, rel.z as f32, s.pos_h[3]];
            levels[level_of(s.drawn)].push(s);
        }
        let mut all: Vec<NearShrub> = Vec::new();
        for (l, list) in levels.iter().enumerate() {
            let list = &list[..list.len().min(MAX_NEAR - all.len())];
            if !list.is_empty() {
                let n = all.len() as u32;
                all.extend_from_slice(list);
                st.draws.push((6 * ((LEAVES >> l) + 1), n..all.len() as u32));
            }
        }
        let [oak, sage] = CASTER_LEAVES;
        let coarse = [oak, sage, FAR_CASTER_LEAVES].map(|n| n as u32).into_iter().zip(&casters);
        let fine = fine.iter().enumerate().map(|(l, list)| ((LEAVES >> l) + 1, list));
        for (map, lists) in [coarse.collect::<Vec<_>>(), fine.collect()].into_iter().enumerate() {
            let mut left = MAX_CASTERS;
            for (leaves, list) in lists {
                let list = &list[..list.len().min(left)];
                left -= list.len();
                if !list.is_empty() {
                    let n = all.len() as u32;
                    all.extend_from_slice(list);
                    st.casters[map].push((6 * leaves, n..all.len() as u32));
                }
            }
        }
        if !all.is_empty() {
            gpu.queue.write_buffer(&self.shared.inst, 0, bytemuck::cast_slice(&all));
        }
        let v = |a: DVec3, w: f32| [a.x as f32, a.y as f32, a.z as f32, w];
        let u = NearFrame {
            view_proj: m.as_mat4().to_cols_array_2d(),
            sun: v(f.sun_dir, f.px_angle as f32),
            sun_w: [f.sun_w[0], f.sun_w[1], f.sun_w[2], f.doy + (h as f32).clamp(0.0, 9000.0) * 1e-4],
            sky_w: [f.sky_w[0], f.sky_w[1], f.sky_w[2], 0.0],
            wind_field: f.wind_field,
        };
        gpu.queue.write_buffer(&self.shared.frame, 0, bytemuck::bytes_of(&u));
        if let Some(p) = f.sun_proj {
            let mut c = NearFrame { view_proj: p.as_mat4().to_cols_array_2d(), ..u };
            c.sky_w[3] = 1.0;
            gpu.queue.write_buffer(&self.shared.sun_frames[0], 0, bytemuck::bytes_of(&c));
            c.view_proj = f.sun_fine.as_mat4().to_cols_array_2d();
            c.sky_w[3] = 2.0;
            gpu.queue.write_buffer(&self.shared.sun_frames[1], 0, bytemuck::bytes_of(&c));
        }
    }
}

struct NearPass {
    shared: Rc<Shared>,
    /// Draws the casters into the trees' sun map (0) or their fine sun map (1).
    map: Option<usize>,
    bind: Option<wgpu::BindGroup>,
}

const TARGET: &[ColorTarget] = &[ColorTarget { id: TREES_SURFACE, clear: None }, ColorTarget { id: MOTION, clear: None }];

impl Pass for NearPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: [SUN_PASS, SUN_FINE_PASS, NEAR_PASS][self.map.unwrap_or(2)],
            kind: PassKind::Raster(if let Some(map) = self.map {
                RasterTargets { color: &[], depth: Some(DepthTarget { id: [TREES_SUN, TREES_SUN_FINE][map], clear: None }) }
            } else {
                RasterTargets { color: TARGET, depth: Some(DepthTarget { id: VIS_DEPTH, clear: None }) }
            }),
            reads: &[],
            writes: &[],
            max_dispatches: LEVELS as u32,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        let (pipe, frame) = if let Some(map) = self.map { (sh.sun_pipe.as_ref().unwrap(), &sh.sun_frames[map]) } else { (&sh.pipe, &sh.frame) };
        let bind = self.bind.get_or_insert_with(|| {
            ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(NEAR_PASS),
                layout: &pipe.get_bind_group_layout(0),
                entries: &[wgpu::BindGroupEntry { binding: 0, resource: frame.as_entire_binding() }],
            })
        });
        let st = sh.state.borrow();
        let mut e = ctx.raster();
        e.set_pipeline(pipe);
        e.set_bind_group(0, &*bind, &[]);
        e.set_vertex_buffer(0, sh.inst.slice(..));
        for (n, inst) in self.map.map_or(&st.draws, |map| &st.casters[map]) {
            e.draw(0..*n, inst.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flying beside a slope: the ground below is out of reach, the slope is not. The far shader
    /// drops the crowns within the fade distance of the camera, so the near pass must run.
    #[test]
    fn a_steep_face_beside_the_camera_is_in_reach() {
        let reach = NEAR_FADE_M[0] as f64;
        let (lat, lon) = (40.6f64, -111.7f64);
        let camera = |above: f64| geodetic_to_ecef(lat.to_radians(), lon.to_radians(), 2000.0 + above);
        // Rises 40 degrees toward the direction `az`, through 2000 m under the camera.
        for az in [0.0f64, 0.4, 2.0, 4.5] {
            let slope: HeightFn = Arc::new(move |la, lo| {
                let (x, y) = ((lo - lon).to_radians() * 6_386_000.0 * lat.to_radians().cos(), (la - lat).to_radians() * 6_371_000.0);
                2000.0 + 40f64.to_radians().tan() * (x * az.cos() + y * az.sin())
            });
            // 200 m above the ground below, 153 m from the slope.
            assert!(ground_within(&slope, camera(200.0), reach), "slope toward {az}");
        }
        let flat: HeightFn = Arc::new(|_, _| 2000.0);
        assert!(!ground_within(&flat, camera(1.4 * reach), reach));
    }

    /// Two placements started from different centres see the same ground, bit for bit.
    #[test]
    fn overlapping_rasters_agree() {
        let height: HeightFn = Arc::new(|lat, lon| 1500.0 + 40.0 * (lat * 9000.0).sin() + 25.0 * (lon * 7000.0).cos());
        let c = geodetic_to_ecef(40.67f64.to_radians(), (-111.79f64).to_radians(), 1500.0);
        let up = up_of(c);
        let e = DVec3::Z.cross(up).normalize();
        let n = up.cross(e);
        let (a, b) = (Raster::build(&height, c, 80.0), Raster::build(&height, c + e * 31.7 - n * 17.3, 80.0));
        let mut seen = 0;
        for k in 0..2000u32 {
            let h = pcg3d([k, 1, 2]).map(|x| x as f64 / u32::MAX as f64 - 0.5);
            let q = c + e * h[0] * 100.0 + n * h[1] * 100.0 + up * h[2] * 4.0;
            if let (Some(x), Some(y)) = (a.at(q), b.at(q)) {
                assert_eq!(x, y);
                assert!(x.1.dot(up) > 0.0);
                let (lat, lon, h) = ecef_to_geodetic(x.0);
                assert!((h - height(lat.to_degrees(), lon.to_degrees())).abs() < 0.5);
                seen += 1;
            }
        }
        assert!(seen > 1500, "{seen}");
    }

    /// The far shader blends cover and community between cell centres. Near crowns read the
    /// point's own cell, so their density jumped at the 38 m borders and the two passes held
    /// different crowns.
    #[test]
    fn near_crowns_blend_over_cell_borders() {
        use stw_ecology::pages::PageSet;
        let forms = forms_table();
        let oak = forms.chunks(FORM_STRIDE).position(|r| r[0][2] == 1.0).unwrap() as u32;
        let other = (0..(forms.len() / FORM_STRIDE) as u32).find(|&i| forms[i as usize * FORM_STRIDE][2] == 0.0).unwrap();
        let (lat, lon) = (40.67f64.to_radians(), (-111.79f64).to_radians());
        let (key, _) = normal_to_key(normal_from_geodetic(lat, lon), 32);
        let (ci, cj) = (key.i >> 14, key.j >> 14);
        let border = (ci << 14) as i64;
        // Crowns within `reach` finest units below and above the border.
        let sides = |h: f64, texel: &dyn Fn(u32) -> [u32; 3], community: &dyn Fn(u32) -> u32, reach: i64| {
            let texels = (0..32 * 32u32).map(|k| {
                let t = texel(ci - 16 + k % 32);
                t[0] | t[1] << 8 | t[2] << 16 | 1 << 24
            }).collect();
            let cover = ShrubCover { face: key.face as u32, ci0: ci - 16, cj0: cj - 16, ni: 32, nj: 32, texels };
            let (pi, pj) = (key.i >> 18, key.j >> 18);
            let keys: Vec<_> = (pi - 1..=pi + 1).flat_map(|i| (pj - 1..=pj + 1).map(move |j| (key.face as u32, i, j))).collect();
            let data = keys.iter().flat_map(|k| (0..64 * 64u32).map(move |c| (k.1 * 64 + c % 64) >> 2)).map(|c| {
                let id = community(c);
                id | id << 10 | 255 << 20
            }).collect();
            let state = PageSet { level: 20, words: 1, keys, data };
            let field = CommunityField { state: [(20, state)].into(), cover: Default::default(), cover_table: Vec::new() };
            let place = NearPlacement::new(cover, Arc::new(field), Arc::new(move |_, _| h));
            let centre = geodetic_to_ecef(lat, lon, h);
            let mut n = [0u32; 2];
            for (base, _, _) in place.place(centre, 150.0) {
                let d = normal_to_key(up_of(base), 32).0.i as i64 - border;
                if d.abs() < reach {
                    n[(d >= 0) as usize] += 1;
                }
            }
            n
        };
        // Foothill zone, a third covered against nearly closed; then one lidar cover on both
        // sides, oak against a community whose tall canopy is not this layer's.
        let cover = sides(1600.0, &|c| if c < ci { [26, 26, 0] } else { [77, 102, 0] }, &|_| other, 3000);
        let community = sides(2600.0, &|_| [26, 77, 51], &|c| if c < ci { other } else { oak }, 1600);
        eprintln!("crowns below and above the border: cover {cover:?}, community {community:?}");
        for n in [cover, community] {
            assert!(n[0] > 60 && (n[1] as f32) < 1.5 * n[0] as f32, "{n:?}");
        }
    }
}
