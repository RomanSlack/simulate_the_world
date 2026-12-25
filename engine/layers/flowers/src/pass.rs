//! The three passes and their per-frame state.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, mpsc};

use glam::DVec3;
use stw_core_coords::CameraState;
use stw_ecology::CommunityField;
use stw_planet_shape::{cube::normal_to_key, offset::OffsetAnchor};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, taau::{MOTION, MOTION_FORMAT}, vis::VIS_DEPTH};
use stw_terrain::{Terrain, gpu::{COLOR, NORMAL}};
use stw_water_lakes::Region;
use wgpu::util::DeviceExt;

use crate::mesh::{LODS, VARIANTS, Vertex, build, projected};
use crate::place::{EDGE, FIELD, FIELD_SETS, Field, KeepOut, Plant, WINDOW, WINDOW_LAYERS, WINDOW_SHIFT, Window, build_field, build_window, field_at, place, salt, threshold, unit_to_local};
use crate::species::{SLOTS, SPECIES};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/flowers.spv"));
pub const PASS_CULL: &str = "flowers.cull";
pub const PASS_DRIFT: &str = "flowers.drift";
pub const PASS_DRAW: &str = "flowers.draw";
/// ADR 0101: the near-vegetation surface, owned by grass, shared by flowers.
const SURFACE: ResourceId = ResourceId::Shared("app.surface_ldr");
const NEAR_VEGETATION: ResourceId = ResourceId::Shared("grass.surface");
/// The far tint alone: rgb its shade, a its cover. The resolve lays it over ground that replaces
/// the terrain's colour (alpine, ADR 0107), which would otherwise bury it.
pub const TINT: ResourceId = ResourceId::Shared("flowers.tint");
const VISIBLE: ResourceId = ResourceId::Shared("flowers.visible");
const ARGS: ResourceId = ResourceId::Shared("flowers.args");
/// How far each visible plant leans, this frame and the last (cull writes, draw reads).
const LEAN: ResourceId = ResourceId::Shared("flowers.lean");

/// Plants are drawn whole inside R0 and handed to the drifts by R1 (m).
pub(crate) const R0_M: f32 = 34.0;
pub(crate) const R1_M: f32 = 58.0;
/// Drifts fade out over this range (inside the 9 km bloom window).
const FAR_M: [f32; 2] = [3200.0, 4200.0];
/// Room for every candidate cell within reach (about 180,000), so none is ever cut.
const MAX_PLANTS: usize = 262_144;
/// List capacity per mesh and level (shader CAP, CAP_AT, CAP_ALL).
const CAP: [u64; LODS] = [256, 2048, 8192, 32768];
const CAP_AT: [u64; LODS] = [0, 256, 2304, 10496];
const CAP_ALL: u64 = 43264;
/// Anchor snap (finest units, about 9 m) and bloom window snap (texels).
pub(crate) const SNAP: u64 = 4096;
pub(crate) const WINDOW_SNAP: i64 = 32;
/// Forbs bend under a few centimetres of wet snow: none are drawn above this depth.
const SNOWED_IN_M: f32 = 0.05;
/// A half-metre plant this tall in pixels seen from the camera's own height above the ground:
/// whole from the first, only the tint below the second (its coarsest mesh has 72 to 284 triangles).
const HIGH_PX: [f32; 2] = [5.0, 3.0];
/// Anchor snap from the air (75 m): the tint needs no plants, so nothing is placed on the way.
const HIGH_SNAP: u64 = 32768;
const TREES: ResourceId = ResourceId::Shared("trees_broadleaf.surface");
const APPLY_AFTER_FRAMES: u64 = 2;
/// A background build that fails this often for one place is not tried again there.
const BUILD_TRIES: u32 = 3;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct FrameGpu {
    view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    anchor_rel: [f32; 4],
    basis: [[f32; 4]; 3],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
    l2f: [f32; 4],
    window: [i32; 4],
    cell0: [u32; 4],
    field: [i32; 4],
    lod: [f32; 4],
    wind: [f32; 4],
    wind_field: stw_wind::FieldRows,
    shelter: [[f32; 4]; 18],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SpeciesGpu {
    rgbt: [[f32; 4]; SLOTS],
    drift: [f32; 4],
    flower: [f32; 4],
    green: [f32; 4],
    bound: [f32; 4],
}

/// Per-frame inputs from the app.
#[derive(Clone, Copy, Debug)]
pub struct FlowerFrame<'a> {
    pub cam: &'a CameraState,
    pub sun: DVec3,
    /// Terrain's forward-shade weights, as grass.
    pub sun_w: [f32; 3],
    pub sky_w: [f32; 3],
    /// Day of year of the world clock (ADR 0039).
    pub day_of_year: u32,
    /// Rows of the shared wind field (layers/wind/shaders/wind.slang, ADR 0100).
    pub wind_field: stw_wind::FieldRows,
    /// Terrain shelter rows (layers/weather, ADR 0075), as grass takes them.
    pub shelter: [[f32; 4]; 18],
    /// Snow lying on open ground (m).
    pub snow_depth_m: f32,
}

/// Height in pixels of a half-metre plant seen straight down from `height_m`.
pub(crate) fn plant_px(ppr: f64, height_m: f64) -> f32 {
    (0.5 * ppr / height_m.max(0.05)) as f32
}

/// Distances (m) where plants start to thin out and where none are left.
pub(crate) fn reach_at(px: f32) -> [f32; 2] {
    let f = ((px - HIGH_PX[1]) / (HIGH_PX[0] - HIGH_PX[1])).clamp(0.0, 1.0);
    [R0_M * f, (R1_M * f).max(0.01)]
}

/// Middle height and radius (m) of a sphere around every form and level of a species at scale 1,
/// bent by the wind too: the head swings by up to a third of its height.
pub(crate) fn bounds(vtx: &[Vertex]) -> [f32; 2] {
    let top = vtx.iter().fold(0f32, |a, v| a.max(v.pos[2]));
    let mid = glam::Vec3::Z * (top * 0.5);
    [top * 0.5, vtx.iter().fold(0f32, |a, v| a.max(mid.distance(v.pos.into()))) + top * 0.35]
}

/// A saving's switch: on unless the variable is 0.
fn on(name: &str) -> bool {
    std::env::var(name).map_or(true, |v| v != "0")
}

/// Face, anchor (finest units), day of year, seen from too high for plants.
type Key = (u8, u64, u64, u32, bool);
struct Built {
    key: Key,
    off: OffsetAnchor,
    plants: Vec<Plant>,
    /// Species with a plant here; whether anything blooms in the window at all.
    here: Vec<bool>,
    blooms: bool,
    /// Sphere around the plants, from the anchor, m.
    ball: (DVec3, f64),
    /// The bloom window when it was rebuilt for this anchor.
    window: Arc<Window>,
    new_window: bool,
    /// Drift noise around the camera, and whether it was rebuilt for this anchor.
    field: Arc<Field>,
    new_field: bool,
}

struct Shared {
    terrain: Arc<Terrain>,
    field: Arc<CommunityField>,
    lakes: Option<Arc<Region>>,
    keep_out: Option<KeepOut>,
    frame_buf: wgpu::Buffer,
    species: wgpu::Buffer,
    plants: wgpu::Buffer,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    /// Per mesh: index count, first index, base vertex.
    ranges: Vec<[u32; 3]>,
    bloom: wgpu::Texture,
    field_tex: wgpu::Texture,
    sampler: wgpu::Sampler,
    current: Option<Built>,
    pending: Option<(Key, u64, mpsc::Receiver<Built>)>,
    /// A key whose background build failed, and how often in a row.
    failed: Option<(Key, u32)>,
    frame: u64,
    deterministic: bool,
    /// Snow deeper than [`SNOWED_IN_M`] lies on the plants.
    snowed_in: bool,
    /// The plants placed are in the frame.
    in_view: bool,
    /// Switches of the savings: STW_FLOWERS_LEAN, _SKIP, _HIGH, _VIEW, _FIELD.
    save: [bool; 5],
    /// Highest ground in reach of the plants, and the cell (face, 9 m steps) it was read for.
    top: Option<((u8, i64, i64), f64)>,
    /// `trees_broadleaf.surface` exists: the tint stays off its pixels.
    trees: bool,
    no_trees: wgpu::Texture,
}

pub struct Flowers {
    shared: Rc<RefCell<Shared>>,
}

fn build_at(t: &Terrain, field: &CommunityField, lakes: Option<&Region>, keep_out: Option<&KeepOut>, key: Key, old: Option<(Arc<Window>, Arc<Field>)>, old_doy: u32) -> Built {
    let (face, i0, j0, doy, high) = key;
    let snap = |x: u64| (x as i64 >> WINDOW_SHIFT).div_euclid(WINDOW_SNAP) * WINDOW_SNAP - WINDOW as i64 / 2 + WINDOW_SNAP / 2;
    let want = (face, snap(i0), snap(j0));
    let (old_window, old_field) = old.unzip();
    let (window, new_window) = match old_window.filter(|w| (w.face, w.ci, w.cj) == want && old_doy == doy) {
        Some(w) => (w, false),
        None => (Arc::new(build_window(t, field, doy as f32, want)), true),
    };
    let (off, plants) = if high {
        (OffsetAnchor::enu(face, i0, j0, t.height_at_key(face, i0, j0, glam::DVec2::ZERO, 26).0), Vec::new())
    } else {
        place(t, &window, lakes, keep_out, (face, i0, j0), R1_M as f64 + 9.0)
    };
    assert!(plants.len() <= MAX_PLANTS);
    let here = (0..SPECIES.len()).map(|k| plants.iter().any(|p| p.info[0] == k as u32)).collect();
    let blooms = window.texels.iter().any(|t| *t != [0; 4]);
    // the noise is one lattice over all faces: only the addresses count
    let want = [0, 1].map(|s| [field_at(s, i0), field_at(s, j0)]);
    let (field, new_field) = match old_field.filter(|f| f.at == want || !blooms) {
        Some(f) => (f, false),
        None => (Arc::new(build_field(want)), true),
    };
    Built { key, off, ball: ball(&plants), plants, here, blooms, window, new_window, field, new_field }
}

impl Flowers {
    /// Adds the passes. Register after grass (whose `grass.surface` they share).
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, terrain: Arc<Terrain>, field: Arc<CommunityField>, trees: bool, size: (u32, u32)) -> Self {
        let d = &gpu.device;
        let module = gpu.shader_module("stw-flowers", SPIRV);
        let (mut vtx, mut idx, mut ranges, mut table) = (Vec::<Vertex>::new(), Vec::<u32>::new(), Vec::new(), Vec::new());
        for (k, s) in SPECIES.iter().enumerate() {
            let (mut flower, mut green) = ([0f32; 4], [0f32; 4]);
            let first = vtx.len();
            for v in 0..VARIANTS {
                for lod in 0..LODS {
                    let m = build(k, v, lod);
                    ranges.push([m.idx.len() as u32, idx.len() as u32, vtx.len() as u32]);
                    if lod == LODS - 1 {
                        for (e, el) in [10f32, 35., 80.].iter().enumerate() {
                            // mean plant scale squared: 0.99 (scale 0.50 to 1.42)
                            let [f, g] = projected(&m, el.to_radians());
                            flower[e] += f / VARIANTS as f32;
                            green[e] += g / VARIANTS as f32;
                        }
                    }
                    vtx.extend(m.vtx);
                    idx.extend(m.idx);
                }
            }
            flower[3] = s.stem_m;
            green[3] = salt(k) as f32;
            let [mid, radius] = bounds(&vtx[first..]);
            table.push(SpeciesGpu { rgbt: s.rgbt, drift: [s.density, threshold(s.drift_share), EDGE, s.form as u32 as f32], flower, green, bound: [mid, radius, 0.0, 0.0] });
        }
        let init = |label: &str, contents: &[u8], usage| d.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents, usage });
        let empty = |label: &str, size: u64, usage| d.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage, mapped_at_creation: false });
        use wgpu::BufferUsages as U;
        let meshes = (SPECIES.len() * VARIANTS) as u64;
        graph.import_texture(TINT, d.create_texture(&wgpu::TextureDescriptor {
            label: Some(TINT.name()),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        }));
        graph.import_buffer(VISIBLE, empty("flowers.visible", meshes * CAP_ALL * 4, U::STORAGE));
        graph.import_buffer(ARGS, empty("flowers.args", ranges.len() as u64 * 20, U::STORAGE | U::INDIRECT | U::COPY_DST));
        graph.import_buffer(LEAN, empty("flowers.lean", MAX_PLANTS as u64 * 16, U::STORAGE));
        let bloom = d.create_texture(&wgpu::TextureDescriptor {
            label: Some("flowers.bloom"),
            size: wgpu::Extent3d { width: WINDOW, height: WINDOW, depth_or_array_layers: WINDOW_LAYERS as u32 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let field_tex = d.create_texture(&wgpu::TextureDescriptor {
            label: Some("flowers.field"),
            size: wgpu::Extent3d { width: FIELD, height: FIELD, depth_or_array_layers: (WINDOW_LAYERS * FIELD_SETS.len()) as u32 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        // one empty texel: reads outside it are zero, "no tree"
        let no_trees = d.create_texture(&wgpu::TextureDescriptor {
            label: Some("flowers.no_trees"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let shared = Rc::new(RefCell::new(Shared {
            terrain,
            field,
            lakes: None,
            keep_out: None,
            frame_buf: empty("flowers.frame", std::mem::size_of::<FrameGpu>() as u64, U::UNIFORM | U::COPY_DST),
            species: init("flowers.species", bytemuck::cast_slice(&table), U::STORAGE),
            plants: empty("flowers.plants", (MAX_PLANTS * std::mem::size_of::<Plant>()) as u64, U::STORAGE | U::COPY_DST),
            vertices: init("flowers.vertices", bytemuck::cast_slice(&vtx), U::VERTEX),
            indices: init("flowers.indices", bytemuck::cast_slice(&idx), U::INDEX),
            ranges,
            bloom,
            field_tex,
            sampler: d.create_sampler(&wgpu::SamplerDescriptor { label: Some("flowers.linear"), mag_filter: wgpu::FilterMode::Linear, min_filter: wgpu::FilterMode::Linear, ..Default::default() }),
            current: None,
            pending: None,
            failed: None,
            frame: 0,
            deterministic: true,
            top: None,
            snowed_in: false,
            in_view: true,
            save: ["LEAN", "SKIP", "HIGH", "VIEW", "FIELD"].map(|n| on(&format!("STW_FLOWERS_{n}"))),
            trees,
            no_trees,
        }));
        graph.add_pass(Box::new(CullPass::new(gpu, &module, &shared)));
        graph.add_pass(Box::new(DriftPass::new(gpu, &module, &shared)));
        graph.add_pass(Box::new(DrawPass::new(gpu, &module, &shared)));
        for p in [PASS_CULL, PASS_DRIFT, PASS_DRAW] {
            graph.set_timing_group(p, "flowers");
        }
        Self { shared }
    }

    /// Ground without flowers besides lakes, such as creeks. Set before the first frame.
    pub fn set_keep_out(&self, f: KeepOut) {
        self.shared.borrow_mut().keep_out = Some(f);
    }

    /// Lakes: no flowers root in open water.
    pub fn set_lakes(&self, lakes: Arc<Region>) {
        self.shared.borrow_mut().lakes = Some(lakes);
    }

    /// As `Grass::set_deterministic`: off applies background builds as soon as they are ready.
    pub fn set_deterministic(&self, on: bool) {
        self.shared.borrow_mut().deterministic = on;
    }

    pub fn set_frame(&self, gpu: &GpuContext, f: &FlowerFrame) {
        let s = &mut *self.shared.borrow_mut();
        s.frame += 1;
        s.snowed_in = f.snow_depth_m > SNOWED_IN_M;
        let cam = f.cam;
        let (lat, lon, h) = stw_planet_shape::ecef_to_geodetic(cam.pos);
        let (k, _) = normal_to_key(stw_planet_shape::normal_from_geodetic(lat, lon), 32);
        let ppr = cam.viewport.y as f64 / (2.0 * (cam.fov_y * 0.5).tan());
        // over the highest ground in reach of the plants: at a cliff edge they stand beside the eye
        let cell = (k.face, k.i as i64 / SNAP as i64, k.j as i64 / SNAP as i64);
        if s.top.is_none_or(|t| t.0 != cell) {
            let height = |i: i64, j: i64| s.terrain.height_at_key(k.face, i.clamp(0, u32::MAX as i64) as u64, j.clamp(0, u32::MAX as i64) as u64, glam::DVec2::ZERO, 18).0;
            s.top = Some((cell, top_near(height, k.i as i64, k.j as i64)));
        }
        let above = h - s.top.unwrap().1;
        let px = if s.save[2] { plant_px(ppr, above) } else { f32::MAX };
        // the plants are placed a little before the first of them shows
        let high = px < 0.9 * HIGH_PX[1];
        let step = if high { HIGH_SNAP } else { SNAP };
        let snap = |x: u32| (x as u64 / step) * step + step / 2;
        let want: Key = (k.face, snap(k.i), snap(k.j), f.day_of_year, high);
        if s.current.is_none() {
            let b = build_at(&s.terrain, &s.field, s.lakes.as_deref(), s.keep_out.as_ref(), want, None, 0);
            s.apply(gpu, b);
        }
        let done = s.pending.as_ref().and_then(|(_, started, rx)| match s.deterministic {
            true => (s.frame >= started + APPLY_AFTER_FRAMES).then(|| rx.recv().ok()),
            false => match rx.try_recv() {
                Ok(b) => Some(Some(b)),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(None),
            },
        });
        if let Some(b) = done {
            let (key, ..) = s.pending.take().unwrap();
            match b {
                Some(b) => {
                    s.failed = None;
                    s.apply(gpu, b)
                }
                None => {
                    let n = s.failed.filter(|f| f.0 == key).map_or(1, |f| f.1 + 1);
                    s.failed = Some((key, n));
                    eprintln!("stw: WARNING flowers: background build failed, try {n} of {BUILD_TRIES}");
                }
            }
        }
        let cur = s.current.as_ref().unwrap();
        if cur.key != want && s.pending.is_none() && s.failed.is_none_or(|f| f.0 != want || f.1 < BUILD_TRIES) {
            let (tx, rx) = mpsc::channel();
            let (t, field, lakes, keep_out, old, doy) = (s.terrain.clone(), s.field.clone(), s.lakes.clone(), s.keep_out.clone(), (cur.window.clone(), cur.field.clone()), cur.key.3);
            std::thread::spawn(move || {
                let _ = tx.send(build_at(&t, &field, lakes.as_deref(), keep_out.as_ref(), want, Some(old), doy));
            });
            s.pending = Some((want, s.frame, rx));
        }
        let cur = s.current.as_ref().unwrap();
        let (_, i0, j0, ..) = cur.key;
        let basis = cur.off.basis;
        let r = cur.off.origin() - cam.pos;
        let vp = stw_core_coords::view_proj_rte_f64(cam);
        let col = |v: DVec3, w: f64| [v.x as f32, v.y as f32, v.z as f32, w as f32];
        let m = unit_to_local(&cur.off).inverse();
        let at = |c: i64, x: u64| ((c << WINDOW_SHIFT) - x as i64) as i32;
        // the tint gives way only to plants that are there: none are placed from the air
        let bare = cur.key.4 || std::env::var_os("STW_FLOWERS_FAR").is_some();
        let reach = if bare { [0.0, 0.01] } else { reach_at(px) };
        let (mid, radius) = cur.ball;
        let mid = r + basis * mid;
        s.in_view = !s.save[3] || (reach[0] > 0.0 && sphere_in_view(&vp, mid, radius));
        let fg = FrameGpu {
            view_proj: vp.as_mat4().to_cols_array_2d(),
            inv_view_proj: vp.inverse().as_mat4().to_cols_array_2d(),
            anchor_rel: col(r, ppr),
            basis: [col(basis.x_axis, 0.0), col(basis.y_axis, 0.0), col(basis.z_axis, 0.0)],
            sun: col(f.sun, 0.0),
            sun_w: [f.sun_w[0], f.sun_w[1], f.sun_w[2], 0.0],
            sky_w: [f.sky_w[0], f.sky_w[1], f.sky_w[2], 0.0],
            l2f: [m.x_axis.x as f32, m.y_axis.x as f32, m.x_axis.y as f32, m.y_axis.y as f32],
            window: [WINDOW as i32, WINDOW_SHIFT as i32, at(cur.window.ci, i0), at(cur.window.cj, j0)],
            cell0: [i0 as u32, j0 as u32, cur.plants.len() as u32, SPECIES.len() as u32],
            field: [cur.field.at[0][0], cur.field.at[0][1], cur.field.at[1][0], cur.field.at[1][1]].map(|c| c as i32),
            // STW_FLOWERS_FAR=1: the far tint right up to the camera, to compare it with the plants
            // (tools/handoff.sh)
            lod: [reach[0], reach[1], FAR_M[0], FAR_M[1]],
            wind: [f32::from(u8::from(s.save[0])), f32::from(u8::from(s.save[1])), f32::from(u8::from(s.save[3])), f32::from(u8::from(s.save[4]))],
            wind_field: f.wind_field,
            shelter: f.shelter,
        };
        gpu.queue.write_buffer(&s.frame_buf, 0, bytemuck::bytes_of(&fg));
    }
}

/// Highest ground within reach of the plants (every 27 m, to 54 m each way), m.
fn top_near(height: impl Fn(i64, i64) -> f64, i: i64, j: i64) -> f64 {
    let step = 3 * SNAP as i64;
    (0..25).map(|q| height(i + (q % 5 - 2) * step, j + (q / 5 - 2) * step)).fold(f64::MIN, f64::max)
}

/// Sphere around all placed plants, from the anchor, m.
fn ball(plants: &[Plant]) -> (DVec3, f64) {
    let at = |p: &Plant| DVec3::new(p.pos[0] as f64, p.pos[1] as f64, p.pos[2] as f64);
    let (lo, hi) = plants.iter().map(at).fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(a, b), p| (a.min(p), b.max(p)));
    if plants.is_empty() { (DVec3::ZERO, 0.0) } else { ((lo + hi) * 0.5, (hi - lo).length() * 0.5 + 3.0) }
}

/// Whether a sphere (centre relative to the camera, m) reaches into the frame.
fn sphere_in_view(vp: &glam::DMat4, c: DVec3, r: f64) -> bool {
    let p = *vp * c.extend(1.0);
    let side = |k: usize| r * (1.0 + vp.row(k).truncate().length_squared()).sqrt();
    p.w > -r && p.x.abs() <= p.w + side(0) && p.y.abs() <= p.w + side(1)
}

impl Shared {
    fn apply(&mut self, gpu: &GpuContext, b: Built) {
        gpu.queue.write_buffer(&self.plants, 0, bytemuck::cast_slice(&b.plants));
        if b.new_window {
            gpu.queue.write_texture(
                self.bloom.as_image_copy(),
                bytemuck::cast_slice(&b.window.texels),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(WINDOW * 4), rows_per_image: Some(WINDOW) },
                self.bloom.size(),
            );
        }
        if b.new_field {
            gpu.queue.write_texture(
                self.field_tex.as_image_copy(),
                bytemuck::cast_slice(&b.field.texels),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(FIELD * 8), rows_per_image: Some(FIELD) },
                self.field_tex.size(),
            );
        }
        if self.current.is_none() {
            eprintln!("stw: flowers: {} plants near the camera on day {}", b.plants.len(), b.key.3);
        }
        self.current = Some(b);
    }
    fn active(&self) -> bool {
        !self.snowed_in && self.in_view && self.current.as_ref().is_some_and(|c| !c.plants.is_empty())
    }
}

struct CullPass {
    shared: Rc<RefCell<Shared>>,
    pipeline: wgpu::ComputePipeline,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl CullPass {
    fn new(gpu: &GpuContext, m: &wgpu::ShaderModule, shared: &Rc<RefCell<Shared>>) -> Self {
        let pipeline = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(PASS_CULL),
            layout: None,
            module: m,
            entry_point: Some("cull_cs"),
            compilation_options: Default::default(),
            cache: None,
        });
        Self { shared: shared.clone(), pipeline, bind: None }
    }
}

fn buf(binding: u32, b: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() }
}
fn tv(binding: u32, v: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) }
}

impl Pass for CullPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS_CULL, kind: PassKind::Compute, reads: &[], writes: &[VISIBLE, ARGS, LEAN], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.shared.borrow();
        if !s.active() {
            return;
        }
        // instance counts start from zero each frame
        let args: Vec<u32> = s.ranges.iter().flat_map(|r| [r[0], 0, r[1], r[2], 0]).collect();
        ctx.gpu.queue.write_buffer(ctx.resources.buffer(ARGS), 0, bytemuck::cast_slice(&args));
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_CULL),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[buf(0, &s.frame_buf), buf(1, &s.species), buf(10, ctx.resources.buffer(LEAN)), buf(2, &s.plants), buf(3, ctx.resources.buffer(VISIBLE)), buf(4, ctx.resources.buffer(ARGS))],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let n = s.current.as_ref().unwrap().plants.len() as u32;
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(n.div_ceil(64), 1, 1);
    }
}

const TARGETS: &[ColorTarget] = &[ColorTarget { id: SURFACE, clear: None }, ColorTarget { id: NEAR_VEGETATION, clear: None }, ColorTarget { id: TINT, clear: Some(wgpu::Color::TRANSPARENT) }];
const DRAW_TARGETS: &[ColorTarget] = &[ColorTarget { id: SURFACE, clear: None }, ColorTarget { id: NEAR_VEGETATION, clear: None }, ColorTarget { id: MOTION, clear: None }];

/// Coverage-blended. `canopy`: also add to the canopy's coverage, the alpha of grass.surface
/// (plants leave it alone).
fn targets(canopy: bool) -> [Option<wgpu::ColorTargetState>; 2] {
    let surface = if canopy { wgpu::ColorWrites::ALL } else { wgpu::ColorWrites::COLOR };
    [(stw_terrain::gpu::COLOR_FORMAT, wgpu::ColorWrites::COLOR), (wgpu::TextureFormat::Rgba16Float, surface)]
        .map(|(format, write_mask)| Some(wgpu::ColorTargetState { format, blend: Some(wgpu::BlendState::ALPHA_BLENDING), write_mask }))
}

struct DriftPass {
    shared: Rc<RefCell<Shared>>,
    pipeline: wgpu::RenderPipeline,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl DriftPass {
    fn new(gpu: &GpuContext, m: &wgpu::ShaderModule, shared: &Rc<RefCell<Shared>>) -> Self {
        let mut drift = targets(true).to_vec();
        drift.push(Some(wgpu::TextureFormat::Rgba16Float.into()));
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(PASS_DRIFT),
            layout: None,
            vertex: wgpu::VertexState { module: m, entry_point: Some("fs_vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: m, entry_point: Some("drift_fs"), compilation_options: Default::default(), targets: &drift }),
            multiview_mask: None,
            cache: None,
        });
        Self { shared: shared.clone(), pipeline, bind: None }
    }
}

impl Pass for DriftPass {
    fn desc(&self) -> PassDesc {
        // vis.depth is only sampled; declared written to keep the order after grass.draw
        PassDesc { name: PASS_DRIFT, kind: PassKind::Raster(RasterTargets { color: TARGETS, depth: None }), reads: if self.shared.borrow().trees { &[VIS_DEPTH, NORMAL, COLOR, TREES] } else { &[VIS_DEPTH, NORMAL, COLOR] }, writes: &[VIS_DEPTH], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.shared.borrow();
        if s.snowed_in || s.current.as_ref().is_none_or(|c| !c.blooms) {
            return;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let depth = r.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let bloom = s.bloom.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
            let field = s.field_tex.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
            let none = s.no_trees.create_view(&Default::default());
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_DRIFT),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    buf(0, &s.frame_buf),
                    buf(1, &s.species),
                    tv(5, &depth),
                    tv(6, &bloom),
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(&s.sampler) },
                    tv(8, r.view(NORMAL)),
                    tv(9, if s.trees { r.view(TREES) } else { &none }),
                    tv(12, &field),
                    tv(13, r.view(COLOR)),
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

struct DrawPass {
    shared: Rc<RefCell<Shared>>,
    pipeline: wgpu::RenderPipeline,
    bind: Option<(u64, wgpu::BindGroup, Vec<wgpu::BindGroup>)>,
}

impl DrawPass {
    fn new(gpu: &GpuContext, m: &wgpu::ShaderModule, shared: &Rc<RefCell<Shared>>) -> Self {
        let [ldr, surf] = targets(false);
        let motion = Some(wgpu::ColorTargetState { format: MOTION_FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL });
        let attrs = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4, 2 => Float32x2, 3 => Uint32];
        let pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(PASS_DRAW),
            layout: None,
            vertex: wgpu::VertexState {
                module: m,
                entry_point: Some("plant_vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &attrs })],
            },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..Default::default() },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: m, entry_point: Some("plant_fs"), compilation_options: Default::default(), targets: &[ldr, surf, motion] }),
            multiview_mask: None,
            cache: None,
        });
        Self { shared: shared.clone(), pipeline, bind: None }
    }
}

impl Pass for DrawPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: PASS_DRAW,
            kind: PassKind::Raster(RasterTargets { color: DRAW_TARGETS, depth: Some(DepthTarget { id: VIS_DEPTH, clear: None }) }),
            reads: &[VISIBLE, ARGS, LEAN],
            writes: &[],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let s = self.shared.borrow();
        if !s.active() {
            return;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let d = &ctx.gpu.device;
            let bg = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_DRAW),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[buf(0, &s.frame_buf), buf(1, &s.species), buf(2, &s.plants), buf(11, ctx.resources.buffer(LEAN))],
            });
            let layout = self.pipeline.get_bind_group_layout(1);
            let lists = (0..s.ranges.len())
                .map(|m| {
                    let (group, lod) = (m / LODS, m % LODS);
                    let slice = wgpu::BufferBinding { buffer: ctx.resources.buffer(VISIBLE), offset: (group as u64 * CAP_ALL + CAP_AT[lod]) * 4, size: std::num::NonZeroU64::new(CAP[lod] * 4) };
                    d.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("flowers.list"), layout: &layout, entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(slice) }] })
                })
                .collect();
            self.bind = Some((ctx.generation, bg, lists));
        }
        let args = ctx.resources.buffer(ARGS).clone();
        let b = self.bind.as_ref().unwrap();
        // only species in bloom hereabouts
        let here = &s.current.as_ref().unwrap().here;
        let mut e = ctx.raster();
        e.set_pipeline(&self.pipeline);
        e.set_bind_group(0, &b.1, &[]);
        e.set_vertex_buffer(0, s.vertices.slice(..));
        e.set_index_buffer(s.indices.slice(..), wgpu::IndexFormat::Uint32);
        // nearest level first, so near plants hide the far ones before they are shaded
        for m in (0..LODS).flat_map(|lod| (lod..b.2.len()).step_by(LODS)) {
            if here[m / (LODS * VARIANTS)] {
                e.set_bind_group(1, &b.2[m], &[]);
                e.draw_indexed_indirect(&args, m as u64 * 20);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{Mat4, Vec3, vec3};

    /// cull_cs's sphere test (flowers.slang). `rel`: the root from the camera.
    fn kept(vp: &Mat4, up: Vec3, rel: Vec3, scale: f32, bound: [f32; 2]) -> bool {
        let [mid, r] = bound.map(|x| x * scale);
        let c = *vp * (rel + up * mid).extend(1.0);
        let side = |row: usize| r * (1.0 + vp.row(row).truncate().length_squared()).sqrt();
        c.w >= -r && c.x.abs() <= c.w + side(0) && c.y.abs() <= c.w + side(1)
    }

    /// A plant with any part in the picture is drawn (test by audit-flowers, e6a593fc): with the
    /// fixed margins tall ones vanished at the lower edge with their heads still in view.
    #[test]
    fn no_plant_in_view_is_culled() {
        let mut lost = Vec::new();
        for (k, s) in SPECIES.iter().enumerate() {
            let m = build(k, 0, LODS - 1);
            let all: Vec<Vertex> = (0..VARIANTS * LODS).flat_map(|q| build(k, q / LODS, q % LODS).vtx).collect();
            let bound = bounds(&all);
            for fov in [10f32, 20., 40., 60.] {
                for pitch in [-60f32, -35., -10., 0., 30.] {
                    let dir = vec3(0.0, pitch.to_radians().cos(), pitch.to_radians().sin());
                    let vp = Mat4::perspective_infinite_reverse_rh(fov.to_radians(), 16.0 / 9.0, 0.05) * Mat4::look_to_rh(Vec3::ZERO, dir, Vec3::Z);
                    for step in 1..60 {
                        for side in -4..=4 {
                            let d = step as f32 * 0.25;
                            let (scale, rel) = (1.42, vec3(d * side as f32 * 0.25, d, -1.7));
                            let seen = m.vtx.iter().any(|v| {
                                let c = vp * (rel + Vec3::from(v.pos) * scale).extend(1.0);
                                c.w > 0.05 && c.x.abs() < c.w && c.y.abs() < c.w
                            });
                            if seen && !kept(&vp, Vec3::Z, rel, scale, bound) {
                                lost.push((s.code, fov, pitch, d));
                            }
                        }
                    }
                }
            }
        }
        assert!(lost.is_empty(), "{} plants in view are not drawn: {:?}", lost.len(), &lost[..lost.len().min(8)]);
    }

    /// Plants thin out with height above the ground and are gone where the tint takes over.
    #[test]
    fn plants_end_from_the_air() {
        let ppr = 1080.0 / (2.0 * 20f64.to_radians().tan());
        assert_eq!(reach_at(plant_px(ppr, 1.7)), [R0_M, R1_M]);
        assert_eq!(reach_at(plant_px(ppr, 140.0)), [R0_M, R1_M]);
        assert_eq!(reach_at(plant_px(ppr, 260.0)), [0.0, 0.01]);
        assert!((1..260).all(|h| reach_at(plant_px(ppr, h as f64 + 1.0))[1] <= reach_at(plant_px(ppr, h as f64))[1]));
    }

    /// 20 m out past a 300 m cliff the meadow beside the eye keeps its plants.
    #[test]
    fn plants_stay_at_a_cliff_edge() {
        let ppr = 1080.0 / (2.0 * 20f64.to_radians().tan());
        let edge = 10_000_000i64;
        let height = |i: i64, _: i64| if i < edge { 300.0 } else { 0.0 };
        let eye = 301.7;
        let past = edge + 20 * SNAP as i64 / 9; // 20 m out
        assert_eq!(reach_at(plant_px(ppr, eye - top_near(height, past, 0))), [R0_M, R1_M]);
        assert_eq!(reach_at(plant_px(ppr, eye - height(past, 0))), [0.0, 0.01], "the height under the camera alone would drop them");
    }

    /// Port of drift_fs for a closed stand of leaves past OWN_LEVEL: rule 4, the tint keeps the
    /// brightness of the ground it covers. In their own colour the leaves drew a patch at half of it.
    #[test]
    fn far_leaves_keep_the_brightness_of_the_ground() {
        let luma = Vec3::new(0.2126, 0.7152, 0.0722);
        let (sun_w, sky_w) = (Vec3::new(1.0, 0.93, 0.82), Vec3::new(0.10, 0.13, 0.19));
        let (mut worst, mut old) = (0f32, 1f32);
        for s in SPECIES {
            let cg = Vec3::from_slice(&s.rgbt[0][..3]);
            for rho in [Vec3::new(0.16, 0.12, 0.08), Vec3::new(0.10, 0.11, 0.045), Vec3::splat(0.30)] {
                for el in [20f32, 45., 65.] {
                    let (gs, gk) = (el.to_radians().sin(), 1.0);
                    let light = sun_w * gs + sky_w * gk;
                    let ground = rho * light; // terrain.color
                    let hue = cg * ((ground / light).dot(luma) / cg.dot(luma));
                    worst = worst.max(((hue * light).dot(luma) / ground.dot(luma) - 1.0).abs());
                    let own = cg * (sun_w * (0.14 + 0.34 * gs) + sky_w * 0.62);
                    old = old.min(own.dot(luma) / ground.dot(luma));
                }
            }
        }
        assert!(worst < 0.1, "leaves change the brightness of far ground by {worst}");
        assert!(old < 0.6, "the leaves' own colour was the fault this guards against: {old}");
    }

    /// Port of what the resolve makes of a drift over ground without grass (app.slang, the
    /// `grass_cov` mix): in full shade only the sky's part of the light may stay.
    #[test]
    fn far_drifts_do_not_glow_in_shade_where_no_grass_grows() {
        let share = 0.75f32; // direct share of a clear June noon, tint and ground alike
        let canopy_b = share; // grass.slang canopy_main where no grass profile grows
        for a in [0.05f32, 0.2, 0.5] {
            let b = share * a + canopy_b * (1.0 - a); // the drift's blend into grass.surface
            let tint = 1.0 - b; // light left on it with the sun gone, over sunlit
            let pixel = (1.0 - share) * (1.0 - a) + tint * a;
            assert!((pixel / (1.0 - share) - 1.0).abs() < 0.02, "cover {a}: {:.2} times the light it should have in shade", pixel / (1.0 - share));
        }
    }
}
