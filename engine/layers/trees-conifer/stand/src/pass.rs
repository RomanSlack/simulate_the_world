//! `trees_conifer.stand`: one compute pass after the terrain bridge and `lighting.sun` (reads
//! `vis.depth`, `app.surface_ldr`, `light.sun_vis` and ecology's community field) that writes
//! `trees_conifer.stand` (Rgba16Float, render size): rgb = stand radiance in terrain shade units
//! with `light.sun_vis` applied, a = the stand's weight (0 where there is no woody cover, water,
//! no field data, or inside the near fade). The material resolve mixes it over its own result.

use std::rc::Rc;
use std::sync::{Arc, Mutex};

use bytemuck::{Pod, Zeroable};
use glam::{DMat3, DVec3, Mat4};
use stw_ecology::{CommunityField, gpu::GpuField};
use stw_procgen_core::LayerSeed;
use stw_procgen_core::noise3::octave_seed3;
use stw_render_core::{GpuContext, FrameGraph, Pass, PassContext, PassDesc, PassKind, ResourceId, vis::VIS_DEPTH};

use crate::map::{BLOCK, GpuMap, MAP_N};
use crate::near::NearPlacement;
use crate::{CLIFF_SLOPE_DEG, TOPO_INSOLATION, TOPO_SPACING_M, CROWN_CELL_M, CROWN_RESOLVE_PX, CROWN_SKY, GROUND_MAX, GROUND_MIN, VIEW_MEAN_BOUNDS, EDGE_HALF_WIDTH, GENERATOR_VERSION, GNOISE3_RMS, LAYER_ID, MAX_CLUMP_COVER, NP_WORLD_SEED, OCT_EXPONENT, OCT_W, REF_DIFFUSE, crown_reflectance, crown_transmittance, anchored_crowns, cover_from_ndvi, CLOSED_COVER, is_needle, unmix_cover, cover_table, COVER_TABLE_N, MAX_JUNE_COVER, OPEN_MATRIX_RGB, PIXEL_CLUMP_MAX_W, reference_gap_with, gap_plausible, JuneCommunity, GAP_RANGE, TABLE_LAT_DEG, solar_declination, form_of, woody_cover};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/stand.spv"));
pub const PASS_NAME: &str = "trees_conifer.stand";
/// Published output (README "Outputs").
pub const FOREST_SURFACE: ResourceId = ResourceId::Shared("trees_conifer.stand");
/// The app's terrain shade and lighting-gi's sun visibility (inputs).
pub const SURFACE_LDR: ResourceId = ResourceId::Shared("app.surface_ldr");
pub const LIGHT_SUN_VIS: ResourceId = ResourceId::Transient("light.sun_vis");
/// lighting-gi's sky visibility (z: cosine-weighted, w: occluders' sun cosine; lighting-gi-0010).
pub const LIGHT_SKY_VIS: ResourceId = ResourceId::Transient("light.sky_vis");
/// `geology.rock` (ADR 0025): rock cover, cell fraction, lithology and k, valid.
pub const GEOLOGY_ROCK: ResourceId = ResourceId::Shared("geology.rock");
/// `snow_ice.ground` (ADR 0038): r snow cover of the ground before canopy hiding, g snow
/// albedo, b depth / 4 m, a interception share of the crowns.
pub const SNOW_GROUND: ResourceId = ResourceId::Shared("snow_ice.ground");
pub const MAX_OCT: usize = 8;
/// Depth-difference span for the shading normal (px), as snow-ice.
pub const NORMAL_SPAN_PX: f32 = 2.0;
/// Volume crowns (ADR 0091): direct gain (matches the statistical crown mean), share of the sky
/// and fill light left at the crown foot.
pub const CROWN_VOLUME: [f32; 4] = [0.6, 0.35, 0.0, 0.0];
/// Fade-in distance of the stand for every community (m): no per-tree conifer level exists
/// yet inside it; ADR 0010 Amendment 1 puts the tree-by-tree handoff at about 1 km.
pub const NEAR_FADE_M: [f32; 2] = [600.0, 1000.0];

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct StandFrame {
    inv_view_proj: [[f32; 4]; 4],
    camera: [f32; 4],
    cam_units: [i32; 4],
    cam_frac: [f32; 4],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
    refl: [f32; 4],
    ramp: [f32; 4],
    shape: [f32; 4],
    limits: [f32; 4],
    topo: [f32; 4],
    crowns: [f32; 4],
    crown_seed: [u32; 4],
    dbg: [f32; 4],
    unmix: [f32; 4],
    rock_ends: [[f32; 4]; 9],
    oct: [[u32; 4]; MAX_OCT],
    off: [[u32; 4]; MAX_OCT],
    hand: [f32; 4],
    rock: [f32; 4],
    plant_snow: [f32; 4],
    crowns_v: [f32; 4],
    map_o: [f32; 4],
    map_axes: [[f32; 4]; 3],
    map_i: [f32; 8],
    map_j: [f32; 8],
    map_rho: [f32; 4],
    map_tau: [f32; 4],
    wind_field: stw_wind::FieldRows,
}

/// Per-frame inputs (the app's existing per-frame state).
#[derive(Clone, Copy, Debug)]
pub struct StandFrameInput {
    /// `stw_render_core::dissolve::phase` of the frame.
    pub dissolve_phase: f32,
    pub camera_ecef: DVec3,
    /// Camera-relative clip to position (the resolve's matrix).
    pub inv_view_proj: Mat4,
    /// Vertical field of view / image height (radians per pixel).
    pub px_angle: f64,
    pub sun_dir: DVec3,
    /// Terrain's direct and sky weights (the resolve's `sun_w`, `sky_w`).
    pub sun_w: [f32; 3],
    pub sky_w: [f32; 3],
    /// Apply `light.sun_vis` (the app's `--no-sun-vis` turns it off).
    pub sun_vis: bool,
    /// Apply `light.sky_vis` to the sky terms, and its terrain bounce (the resolve's
    /// `sky_vis`, `sky_bounce`; lighting-gi-0010).
    pub sky_vis: bool,
    pub sky_bounce: bool,
    /// Deciduous communities are leaf-off (the world date; ADR 0038 point 4, ADR 0039).
    pub leaf_off: bool,
    /// Day of year of the world date (aspen season, ADR 0113).
    pub doy: f32,
    /// Explicit interception trial. None uses the spatial snow field.
    pub plant_snow: Option<[f32; 4]>,
    /// Rows of the shared wind field (layers/wind/shaders/wind.slang, ADR 0100).
    pub wind_field: stw_wind::FieldRows,
}

struct Shared {
    pipeline: wgpu::ComputePipeline,
    uniforms: wgpu::Buffer,
    forms: wgpu::Buffer,
    /// The tree map drawn and the one being filled; `front` is the index drawn.
    trees: [wgpu::Buffer; 2],
    front: std::cell::Cell<usize>,
    eco: Vec<wgpu::Buffer>,
    /// `geology.rock` is read (`--rock`); else a 1 x 1 texture with w 0 stands in.
    rock: Option<[[f32; 4]; 9]>,
    rock_stand_in: wgpu::TextureView,
    /// `snow_ice.ground` is read (`--snow`); else the zero 1 x 1 stand-in (no snow).
    snow: bool,
    width: u32,
    height: u32,
}

/// The near placement trees-broadleaf draws from this frame on: (centre lat deg, lon deg,
/// radius m, crown cells). Written by [`handover_applied`]'s callback, taken by
/// the app's forest floor (`duff.rs`).
pub type HandoverSlot = Arc<Mutex<Option<(f64, f64, f64, Vec<[i32; 3]>)>>>;

/// trees-broadleaf's applied-placement callback (ADR 0026) feeding `slot`: crown cells from
/// the stem bases (a base is (cell + jitter) x cell size with jitter in [0, 1), so the floor
/// of base / cell size is the cell, exactly in f64).
pub fn handover_applied(slot: HandoverSlot) -> stw_trees_broadleaf::pass::ExtAppliedFn {
    Arc::new(move |lat, lon, radius, trees: &[stw_trees_broadleaf::pass::ExtTree]| {
        let cm = CROWN_CELL_M as f64;
        let cells = trees.iter().map(|t| [(t.base.x / cm).floor() as i32, (t.base.y / cm).floor() as i32, (t.base.z / cm).floor() as i32]).collect();
        *slot.lock().unwrap() = Some((lat, lon, radius, cells));
    })
}

pub struct Stand {
    shared: Rc<Shared>,
    octaves: Vec<(u32, f32, stw_procgen_core::noise3::OctaveSeed3)>,
    /// Fade range (m) for communities that another layer draws as trees nearer than that.
    pub near_drawn_fade: [f32; 2],
    /// Day of year at the centre of the land albedo set's windows (terrain's albedo index
    /// `centre_doy`): sets the reference sun of the rule-4 solve. Default 274 (the fall set v1).
    pub albedo_centre_doy: f32,
    /// `STW_STAND_DEBUG`: 1 cover, 2 clump membership, 3 ground reflectance, 4 common factor used, 5 topography terms; `STW_STAND_TOPO=w` insolation weight; `STW_STAND_CLUMP=0`
    /// turns clumping off (A/B).
    crown_seed: [u32; 3],
    debug: [f32; 4],
    /// Insolation weight of the clump threshold ([`TOPO_INSOLATION`], `STW_STAND_TOPO` overrides).
    topo: f32,
    /// Clump edge half-width ([`EDGE_HALF_WIDTH`], `STW_STAND_EDGE` overrides).
    edge: f32,
    instances: bool,
    /// The tree map (ADR 0090): its source, the one drawn, and one being built.
    pub placement: Option<Arc<NearPlacement>>,
    /// Take a new map after a fixed number of frames, waiting if it is late (replays repeat);
    /// off in live flight, which takes it when it is ready and never waits.
    pub deterministic: bool,
    map: Option<MapFrame>,
    building: Option<(u64, std::sync::mpsc::Receiver<GpuMap>)>,
    /// A finished map on its way to the GPU, and the words already there.
    uploading: Option<(GpuMap, usize)>,
    /// Frame of the last swap, and the last map's cells minus the new one's (far off where there was none).
    swapped: Option<(u64, [f32; 2])>,
    frame: u64,
    /// The forms table as uploaded ([`Stand::leave_to`] edits it).
    forms_cpu: Vec<[f32; 4]>,
    /// Reflectance of the mapped trees' crowns: the mixed-conifer community's.
    needle_rho: [f32; 3],
}

/// Frame of the uploaded tree map.
struct MapFrame {
    anchor: DVec3,
    enu: DMat3,
    h0: f64,
    cell_i: [f32; 6],
    cell_j: [f32; 6],
}

impl MapFrame {
    /// Window cell of `p` (ECEF); spires.slang `map_point`.
    fn cell(&self, p: DVec3) -> [f64; 2] {
        let q = self.enu.transpose() * (p - self.anchor);
        let (e, n) = (q.x * (1.0 - q.z / 6_371_000.0), q.y * (1.0 - q.z / 6_371_000.0));
        [self.cell_i, self.cell_j].map(|c| {
            let c = c.map(f64::from);
            c[0] + c[1] * e + c[2] * n + c[3] * e * e + c[4] * e * n + c[5] * n * n
        })
    }
}

/// The map is rebuilt around the camera when it has moved this far from the map's middle (m),
/// taken from its thread this many frames later (a fixed count, so a replay repeats) and
/// uploaded over [`MAP_UPLOAD_FRAMES`] (53 MB in one frame would be a hitch).
const MAP_SHIFT_M: f64 = 700.0;
const MAP_AFTER_FRAMES: u64 = 480;
const MAP_UPLOAD_FRAMES: usize = 50;
/// Ground a new map covers and the last one did not changes to the mapped trees over this many frames.
const MAP_FADE_FRAMES: f32 = 60.0;

fn storage(gpu: &GpuContext, label: &str, data: &[u8]) -> wgpu::Buffer {
    let b = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (data.len() as u64).max(16).next_multiple_of(4),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&b, 0, data);
    b
}

/// float4 rows per community in the forms table.
pub const FORM_STRIDE: usize = 4 + COVER_TABLE_N / 4;

/// Handover of the stand's crowns to the near conifer instances (ADR 0026 decision 3, m): the
/// instances draw a crown whose handover hash u is under f(d), f rising from 0 at the outer
/// distance to 1 at the inner one; the stand draws the rest. `STW_CONIFER_HANDOVER=outer,inner`
/// overrides (A/B and the mask measurement).
///
/// Nearer than ADR 0026's 1000 to 800 m since ADR 0090: the traced spires keep a crisp crown
/// where the instances' far cards blur into round tops.
pub const HANDOVER_M: [f64; 2] = [420.0, 300.0];

/// Mapped crowns over the June community's crown reflectance: the lit conifers of vv014's bands
/// against the engine's at the same light (medians 0.048, 0.065, 0.050 and 0.073, 0.118, 0.090;
/// the June mean holds the maple and oak among them). Red over green is 0.85, set by eye and
/// vv014: measured needles alone give 0.74, a crown also shows twigs, bark and dead needles.
/// Blue is conifer-a's 0.27: at 0.12 near sunlit crowns turned lime.
const NEEDLE_LIT: [f32; 3] = [0.77, 0.62, 0.27];

pub fn handover_m() -> [f64; 2] {
    std::env::var("STW_CONIFER_HANDOVER")
        .ok()
        .and_then(|v| v.split_once(',').and_then(|(a, b)| Some([a.parse().ok()?, b.parse().ok()?])))
        .unwrap_or(HANDOVER_M)
}

/// Instance group of a form drawn by near conifer instances ([`crate::near`]): 0 mixed conifer
/// (Douglas fir, white fir), 1 spruce-fir (subalpine fir, Engelmann spruce).
pub fn instance_group(f: &crate::Form) -> Option<u32> {
    if f.name == crate::MIXED_CONIFER.name {
        Some(0)
    } else if f.name == crate::SPRUCE_FIR.name {
        Some(1)
    } else {
        None
    }
}

/// Insolation weight and clump edge half-width ([`TOPO_INSOLATION`], [`EDGE_HALF_WIDTH`];
/// `STW_STAND_TOPO`, `STW_STAND_EDGE` override).
pub fn topo_edge() -> (f32, f32) {
    let env = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f32>().ok());
    (env("STW_STAND_TOPO").unwrap_or(TOPO_INSOLATION), env("STW_STAND_EDGE").unwrap_or(EDGE_HALF_WIDTH))
}

/// Octave seeds and crown lattice seed of the stand (shared by the pass and the near placement).
pub fn seeds() -> (Vec<(u32, f32, stw_procgen_core::noise3::OctaveSeed3)>, [u32; 3]) {
    let ls = LayerSeed::new(NP_WORLD_SEED, LAYER_ID, GENERATOR_VERSION, 3);
    let octaves = OCT_W.map(|w| (w, 2f32.powf((w as f32 - 8.0) * OCT_EXPONENT), octave_seed3(&ls, w, 0))).collect();
    (octaves, octave_seed3(&ls, CROWN_CELL_M.log2() as u32 + 8, 1).s)
}

/// Per community id ([`FORM_STRIDE`] rows): (r, b, hc, median woody cover), (crown reflectance
/// rgb, near flag), (crown transmittance rgb, 1 = per-pixel cover), the [`cover_table`] (16),
/// (1 = near conifer instances, their [`instance_group`], deciduous share, 1 = the tree map's).
/// Communities in the June table get crowns and cover from it ([`community_crowns`],
/// trees-conifer-0018) and per-pixel unmixing; others keep the ecology cover and leaf optics.
/// Communities whose reference gap leaves [`GAP_RANGE`] are reported on stderr.
/// Community state word of level `level` at (face, i, j) (finest units), blended bilinearly
/// between the four nearest cell centres. CPU twin of `state_filtered` in
/// `shaders/stand.slang`.
pub fn state_filtered(field: &CommunityField, face: u32, i: u32, j: u32, level: u8) -> u32 {
    let s = 32 - level as u32;
    let half = 1u32 << (s - 1);
    let (ii, jj) = (i.max(half) - half, j.max(half) - half);
    let (kx, ky) = (ii >> s, jj >> s);
    let (fx, fy) = ((ii >> (s - 8)) & 255, (jj >> (s - 8)) & 255);
    let c = |x: u32, y: u32| field.stored_state(level, face, x, y);
    let corners = [c(kx, ky), c(kx + 1, ky), c(kx, ky + 1), c(kx + 1, ky + 1)];
    let weights = [(256 - fx) * (256 - fy), fx * (256 - fy), (256 - fx) * fy, fx * fy];
    stw_ecology::field::interp_state(&corners, &weights)
}

/// Whether a June-table community unmixes its cover per pixel: wooded by its June median
/// (cover above zero) or a thicket form.
pub fn per_pixel_community(june_cover: f32, thicket: bool) -> bool {
    june_cover > 0.0 || thicket
}

pub fn forms_table(near_drawn: &dyn Fn(&str) -> bool, june: &[JuneCommunity], centre_doy: f32, instances: bool) -> Vec<[f32; 4]> {
    let comms = stw_ecology::table::communities();
    let n = comms.iter().map(|c| c.id as usize + 1).max().unwrap_or(0);
    let table = stw_ecology::table::cover_table();
    let mut out = vec![[0.0f32; 4]; n * FORM_STRIDE];
    // Crown anchors: closed conifer and closed broadleaf communities of the June table.
    let anchor = |key: &str| {
        comms.iter().filter(|c| c.name.contains(key)).find_map(|c| june.iter().find(|j| j.id == c.id)).map(|j| (j.median_rgb, cover_from_ndvi(j.ndvi_p50)))
    };
    let anchors = [anchor("Mesic Montane Mixed Conifer"), anchor("Bigtooth Maple")];
    for c in comms {
        if c.nonvegetated {
            // Barren rock: no cover of its own, but the lidar measures single trees on such cells
            // (rest class 1), and a row of zeros drew them black.
            let f = form_of("").0;
            let rho = anchors[0].map_or_else(|| crown_reflectance(&f), |(rgb, cov)| anchored_crowns(rgb, cov, &f, centre_doy));
            let tau = crown_transmittance(&f);
            let i = c.id as usize * FORM_STRIDE;
            out[i] = [f.r, f.b, f.hc, 0.0];
            out[i + 1] = [rho[0], rho[1], rho[2], 0.0];
            out[i + 2] = [tau[0], tau[1], tau[2], 0.0];
            continue;
        }
        let (f, thicket) = form_of(&c.name);
        let i = c.id as usize * FORM_STRIDE;
        let (rho, cov, per_pixel) = match (june.iter().find(|j| j.id == c.id), anchors[if is_needle(&f) { 0 } else { 1 }]) {
            (Some(j), Some(class_anchor)) => {
                // A closed community (NDVI cover 0.85 or more) anchors its own crowns.
                let own = cover_from_ndvi(j.ndvi_p50);
                let (a_rgb, a_cov) = if own >= CLOSED_COVER { (j.median_rgb, own) } else { class_anchor };
                let rho = anchored_crowns(a_rgb, a_cov, &f, centre_doy);
                let cov = unmix_cover(j.median_rgb, rho, &f, centre_doy);
                let (gap, clamped) = reference_gap_with(j.median_rgb, rho, cov, &f, TABLE_LAT_DEG.to_radians(), centre_doy);
                if cov > 0.0 && (clamped || !gap_plausible(gap)) {
                    eprintln!("trees-conifer stand: WARNING community {} ({}) cover {cov:.2}: gap reflectance {gap:?} outside {GAP_RANGE:?}", c.id, c.name);
                }
                let t = cover_table(rho, &f, centre_doy);
                for (k, row) in t.chunks(4).enumerate() {
                    out[i + 3 + k] = [row[0], row[1], row[2], row[3]];
                }
                // Per-pixel unmixing only where the community is wooded by its own June
                // statistics, or is a thicket: in open communities (steppe, greasewood, valley
                // riparian; median cover 0) a pixel darker than the matrix is the city's roofs,
                // asphalt and lawns, not trees (trees-conifer-0023, owner view).
                (rho, cov, if per_pixel_community(cov, thicket) { 1.0 } else { 0.0 })
            }
            _ => (crown_reflectance(&f), table.get(c.id as usize).map_or(0.0, |q| woody_cover(q, thicket)), 0.0),
        };
        out[i] = [f.r, f.b, f.hc, cov];
        out[i + 1] = [rho[0], rho[1], rho[2], near_drawn(&c.name) as u32 as f32];
        let tau = crown_transmittance(&f);
        // w: 1 per-pixel June cover, + 2 a shrub thicket (oak, maple, mahogany): one continuous,
        // low-relief canopy, the statistics only, no explicit crowns (trees-conifer-0019).
        out[i + 2] = [tau[0], tau[1], tau[2], per_pixel + 2.0 * thicket as u32 as f32];
        if let Some(g) = instance_group(&f).filter(|_| instances && !near_drawn(&c.name)) {
            out[i + 3 + COVER_TABLE_N / 4] = [1.0, g as f32, 0.0, 0.0];
        }
        // w: conifers the tree map draws (pinyon and juniper keep the stand's round crowns)
        out[i + 3 + COVER_TABLE_N / 4][3] = (is_needle(&f) && !thicket && f.name != crate::PINYON_JUNIPER.name) as u32 as f32;
        // z: deciduous share (leaf-off in winter, the frame's refl.y)
        out[i + 3 + COVER_TABLE_N / 4][2] = crate::deciduous_share(&c.name);
        // w: -1 aspen groves by clone (ADR 0113); above 0 is the tree map's conifers (ADR 0090)
        if stw_ecology::clones::groves_on() && c.name.contains("Aspen Forest") {
            out[i + 3 + COVER_TABLE_N / 4][3] = -1.0;
        }
    }
    for c in 0..n {
        // Barren rock has the form its row above has: with zeros here the solve drew black patches.
        let f = comms.iter().find(|q| q.id as usize == c).map(|q| form_of(if q.nonvegetated { "" } else { &q.name }).0);
        out.extend(reference_rows(f.as_ref()));
    }
    out
}

/// Covers (0 to [`MAX_CLUMP_COVER`]) and sun zenith angles (10 degree steps) of [`reference_rows`].
const REF_C: usize = 17;
const REF_Z: usize = 8;

/// The stand's shares at the reference geometry (level ground seen from above) behind the forms:
/// two rows per cover, covers within zenith angles. The shader solved them 12 times per pixel.
fn reference_rows(f: Option<&crate::Form>) -> Vec<[f32; 4]> {
    let mut out = vec![[0.0; 4]; 2 * REF_C * REF_Z];
    let Some(f) = f else { return out };
    for (i, row) in out.chunks_mut(2).enumerate() {
        let c = (i % REF_C) as f32 / (REF_C - 1) as f32 * MAX_CLUMP_COVER;
        let z = ((i / REF_C) as f32 * 10.0).to_radians();
        let w = crate::fractions(c, f, glam::Vec3::Z, glam::Vec3::new(z.sin(), 0.0, z.cos()), glam::Vec3::Z, glam::Vec3::Z);
        row[0] = [w.gv, w.kg, w.dg, w.kc_dir];
        row[1] = [w.kc_sky, w.kc_fill, w.kc_tr, 0.0];
    }
    out
}

impl Stand {
    /// Uploads the community field (state pages only are read; cover comes from the table) and
    /// the forms table, imports `trees_conifer.stand` and adds the pass. `june`: terrain's June
    /// community table (empty: ecology cover), `centre_doy`: the albedo set's centre day.
    /// `rock_ends`: geology's rock end members per lithology (ADR 0025) when `geology.rock` is
    /// in the graph; the stand then unmixes its cover from the albedo without the rock.
    /// `snow`: `snow_ice.ground` is in the graph (ADR 0038); the stand then carries the snow
    /// on its ground and crowns.
    /// `instances`: near conifer instances draw the mixed-conifer and spruce-fir crowns inside
    /// [`HANDOVER_M`] (trees-conifer-0020); the stand keeps their ground there.
    #[allow(clippy::too_many_arguments)]
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, width: u32, height: u32, field: &CommunityField, near_drawn: &dyn Fn(&str) -> bool, june: &[JuneCommunity], centre_doy: f32, instances: bool, rock_ends: Option<[[f32; 4]; 9]>, snow: bool) -> Self {
        let dev = &gpu.device;
        let module = gpu.shader_module("trees_conifer_stand", SPIRV);
        let pipeline = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(PASS_NAME),
            layout: None,
            module: &module,
            entry_point: Some("stand_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let uniforms = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("trees_conifer.stand.frame"),
            size: std::mem::size_of::<StandFrame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let forms_cpu = forms_table(near_drawn, june, centre_doy, instances);
        let needle_rho = stw_ecology::table::communities().iter().find(|c| !c.nonvegetated && form_of(&c.name).0.name == crate::MIXED_CONIFER.name)
            .map_or(crown_reflectance(&crate::MIXED_CONIFER), |c| { let r = forms_cpu[c.id as usize * FORM_STRIDE + 1]; [r[0], r[1], r[2]] });
        let forms = storage(gpu, "trees_conifer.stand.forms", bytemuck::cast_slice(&forms_cpu));
        let g = GpuField::build(&CommunityField { state: field.state.clone(), cover: Default::default(), cover_table: field.cover_table.clone() });
        let eco = [&g.tables, &g.slots, &g.state, &g.cover, &g.cover_table]
            .iter()
            .enumerate()
            .map(|(i, v)| storage(gpu, &format!("trees_conifer.stand.eco{i}"), bytemuck::cast_slice(v)))
            .collect();
        let out = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some(FOREST_SURFACE.name()),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        graph.import_texture(FOREST_SURFACE, out);
        let stand_in = dev.create_texture(&wgpu::TextureDescriptor {
            label: Some("trees_conifer.stand.rock_stand_in"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let rock_stand_in = stand_in.create_view(&Default::default());
        let env = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f32>().ok());
        let debug = [env("STW_STAND_DEBUG").unwrap_or(0.0), env("STW_STAND_CLUMP").unwrap_or(1.0), env("STW_STAND_CROWNS").unwrap_or(1.0), env("STW_STAND_DEBUG_THR").unwrap_or(0.0)];
        let trees = [0, 1].map(|_| dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("trees_conifer.stand.trees"),
            size: if instances { 8 * (MAP_N * MAP_N + (MAP_N / BLOCK).pow(2)) as u64 } else { 16 },
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        let shared = Rc::new(Shared { pipeline, uniforms, forms, trees, front: std::cell::Cell::new(0), eco, rock: rock_ends, rock_stand_in, snow, width, height });
        graph.add_pass(Box::new(StandPass { shared: shared.clone(), bind: None }));
        let (octaves, crown_seed) = seeds();
        let (topo, edge) = topo_edge();
        Stand { shared, octaves, crown_seed, near_drawn_fade: [2_800.0, 3_000.0], albedo_centre_doy: centre_doy, debug, topo, edge, instances, placement: None, deterministic: true, map: None, building: None, uploading: None, swapped: None, frame: 0, forms_cpu, needle_rho }
    }

    /// Communities another layer draws in full at every distance (shrubs-0002: oak, maple and
    /// mahogany thickets when `shrubs.surface` runs, ADR 0031): the stand keeps no woody cover
    /// there (row 7 y of the forms table; the shader scales their cover by 1 - y. Row 7 z is the
    /// deciduous share for leaf-off, snow-ice-0003).
    pub fn leave_to(&mut self, gpu: &GpuContext, drawn: &dyn Fn(&str) -> bool) {
        for c in stw_ecology::table::communities() {
            let i = c.id as usize * FORM_STRIDE + 3 + COVER_TABLE_N / 4;
            if i < self.forms_cpu.len() && drawn(&c.name) {
                self.forms_cpu[i][1] = 1.0;
            }
        }
        gpu.queue.write_buffer(&self.shared.forms, 0, bytemuck::cast_slice(&self.forms_cpu));
    }

    /// Drops the tree map: the next frame builds one around the camera in place, as at startup.
    pub fn restart_map(&mut self) {
        (self.map, self.building, self.uploading) = (None, None, None);
        self.frame = 0; // `update_map` builds in place on frame 1 only
    }

    /// Keeps a tree map around the camera: the first in place, later ones on a thread.
    fn update_map(&mut self, gpu: &GpuContext, camera: DVec3) {
        let Some(p) = self.placement.clone() else { return };
        self.frame += 1;
        let (lat, lon, h) = stw_planet_shape::ecef_to_geodetic(camera);
        let far = |m: &MapFrame| {
            let d = m.enu.transpose() * (camera - m.anchor);
            d.x.hypot(d.y) > MAP_SHIFT_M
        };
        let mut chunk = 0;
        if let Some((m, _)) = &self.uploading {
            chunk = m.words.len().div_ceil(MAP_UPLOAD_FRAMES);
        } else if let Some((since, rx)) = &self.building {
            let map = if !self.deterministic {
                match rx.try_recv() {
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => panic!("tree map thread"),
                    m => m.ok(),
                }
            } else if self.frame >= since + MAP_AFTER_FRAMES {
                Some(rx.recv().expect("tree map thread"))
            } else {
                None
            };
            if let Some(m) = map {
                self.building = None;
                self.uploading = Some((m, 0));
            }
        } else if h < 60_000.0 {
            // In place only on the very first frame, where nothing is moving yet.
            if self.frame == 1 {
                let t = std::time::Instant::now();
                let m = p.gpu_map(lat, lon);
                eprintln!("trees-conifer: tree map of {} trees in {:.0} ms", m.count, t.elapsed().as_secs_f64() * 1e3);
                chunk = m.words.len();
                self.uploading = Some((m, 0));
            } else if self.map.as_ref().is_none_or(far) {
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(p.gpu_map(lat, lon));
                });
                self.building = Some((self.frame, rx));
            }
        }
        if chunk == 0 {
            return;
        }
        let back = 1 - self.shared.front.get();
        if let Some((m, done)) = &mut self.uploading {
            let end = (*done + chunk).min(m.words.len());
            gpu.queue.write_buffer(&self.shared.trees[back], 8 * *done as u64, bytemuck::cast_slice(&m.words[*done..end]));
            *done = end;
        }
        if let Some((m, _)) = self.uploading.take_if(|(m, done)| *done == m.words.len()) {
            self.shared.front.set(back);
            if self.map.is_some() {
                eprintln!("trees-conifer: tree map of {} trees swapped in at frame {}", m.count, self.frame);
            }
            let map = MapFrame { anchor: m.anchor, enu: m.enu, h0: m.h0, cell_i: m.cell_i, cell_j: m.cell_j };
            self.swapped = (self.frame > 1).then(|| {
                let new = map.cell(camera);
                let shift = self.map.as_ref().map_or([1e6; 2], |old| std::array::from_fn(|k| (old.cell(camera)[k] - new[k]).round() as f32));
                (self.frame, shift)
            });
            self.map = Some(map);
        }
    }

    pub fn set_frame(&mut self, gpu: &GpuContext, f: &StandFrameInput) {
        let mut u = StandFrame::zeroed();
        u.inv_view_proj = f.inv_view_proj.to_cols_array_2d();
        let c = f.camera_ecef;
        u.camera = [c.x as f32, c.y as f32, c.z as f32, f.px_angle as f32];
        let units = c * 256.0;
        let fl = units.floor();
        u.cam_units = [fl.x as i32, fl.y as i32, fl.z as i32, 0];
        let fr = units - fl;
        u.cam_frac = [fr.x as f32, fr.y as f32, fr.z as f32, self.octaves.len().min(MAX_OCT) as f32];
        u.sun = [f.sun_dir.x as f32, f.sun_dir.y as f32, f.sun_dir.z as f32, f.sun_vis as u32 as f32];
        u.sun_w = [f.sun_w[0], f.sun_w[1], f.sun_w[2], NORMAL_SPAN_PX];
        u.sky_w = [f.sky_w[0], f.sky_w[1], f.sky_w[2], if f.sky_vis { if f.sky_bounce { 2.0 } else { 1.0 } } else { 0.0 }];
        u.refl = [solar_declination(self.albedo_centre_doy), f.leaf_off as u32 as f32, REF_DIFFUSE, 1.0 / GNOISE3_RMS];
        u.ramp = [NEAR_FADE_M[0], NEAR_FADE_M[1], self.near_drawn_fade[0], self.near_drawn_fade[1]];
        u.shape = [self.edge, MAX_CLUMP_COVER, 0.0, CROWN_SKY];
        u.limits = [GROUND_MIN, GROUND_MAX, VIEW_MEAN_BOUNDS[0], VIEW_MEAN_BOUNDS[1]];
        u.topo = [self.topo, TOPO_SPACING_M, CLIFF_SLOPE_DEG[0], CLIFF_SLOPE_DEG[1]];
        // `STW_CROWN_PX=a,b` overrides the explicit crowns' fade-in radii (px), for experiments.
        let px = std::env::var("STW_CROWN_PX").ok().and_then(|v| {
            let x: Vec<f32> = v.split(',').filter_map(|t| t.parse().ok()).collect();
            (x.len() == 2).then(|| [x[0], x[1]])
        });
        let px = px.unwrap_or(CROWN_RESOLVE_PX);
        u.crowns = [CROWN_CELL_M, CROWN_CELL_M.log2() + 8.0, px[0], px[1]];
        // Volume crowns (ADR 0091); `STW_STAND_VOL=gain,foot` overrides.
        let vol = std::env::var("STW_STAND_VOL").ok().map(|v| v.split(',').filter_map(|t| t.parse().ok()).collect::<Vec<f32>>()).unwrap_or_default();
        u.crowns_v = std::array::from_fn(|i| vol.get(i).copied().unwrap_or(CROWN_VOLUME[i]));
        u.crowns_v[2] = f.doy;
        u.crown_seed = [self.crown_seed[0], self.crown_seed[1], self.crown_seed[2], 0];
        u.dbg = [self.debug[0], self.debug[1], self.debug[2], self.debug[3]];
        u.unmix = [1.0 / OPEN_MATRIX_RGB[0], 1.0 / OPEN_MATRIX_RGB[1], MAX_JUNE_COVER, PIXEL_CLUMP_MAX_W as f32];
        let h = handover_m();
        u.hand = [h[0] as f32, h[1] as f32, self.instances as u32 as f32, f.dissolve_phase];
        self.update_map(gpu, f.camera_ecef);
        if let Some(m) = &self.map {
            let q = m.enu.transpose() * (f.camera_ecef - m.anchor);
            u.map_o = q.as_vec3().extend(1.0).to_array();
            u.map_axes = [m.enu.x_axis, m.enu.y_axis, m.enu.z_axis].map(|a| a.as_vec3().extend(0.0).to_array());
            u.map_axes[0][3] = m.h0 as f32;
            u.map_i[..6].copy_from_slice(&m.cell_i);
            u.map_j[..6].copy_from_slice(&m.cell_j);
            let (since, shift) = self.swapped.unwrap_or_default();
            (u.map_i[6], u.map_j[6]) = (shift[0], shift[1]);
            u.map_i[7] = self.swapped.map_or(1.0, |_| ((self.frame - since) as f32 / MAP_FADE_FRAMES).min(1.0));
            u.map_rho = [self.needle_rho[0] * NEEDLE_LIT[0], self.needle_rho[1] * NEEDLE_LIT[1], self.needle_rho[2] * NEEDLE_LIT[2], 0.0];
            let tau = crown_transmittance(&crate::MIXED_CONIFER);
            u.map_tau = [tau[0] * NEEDLE_LIT[0], tau[1] * NEEDLE_LIT[1], tau[2] * NEEDLE_LIT[2], 0.0];
        }
        if let Some(e) = self.shared.rock {
            u.rock_ends = e;
            u.rock[0] = 1.0;
        }
        // y: 1 = class 1 drawn the old way (split composite, clumps), `STW_ROCK1_SPLIT=1` for A/B
        u.rock[1] = std::env::var("STW_ROCK1_SPLIT").is_ok_and(|v| v == "1") as u32 as f32;
        // z: 1 = measured class 1 cells take the lidar crown shape (trees-conifer-0028), `STW_CROWN_SHAPE=0` for A/B
        u.rock[2] = (std::env::var("STW_CROWN_SHAPE").as_deref() != Ok("0")) as u32 as f32;
        // w: 1 reads snow_ice.ground (ADR 0038)
        u.plant_snow = f.plant_snow.unwrap_or([-1.0, 0.0, 0.0, 0.0]);
        // Mean flexibility of the near tree mesh. Keep diagnostic searches
        // at rest so the handover comparisons use the original coordinates.
        if self.debug[0] < 16. {
            u.wind_field = f.wind_field;
        }
        u.rock[3] = self.shared.snow as u32 as f32;
        for (i, (w, amp, sd)) in self.octaves.iter().take(MAX_OCT).enumerate() {
            u.oct[i] = [sd.s[0], sd.s[1], sd.s[2], *w];
            u.off[i] = [sd.off.0[0], sd.off.0[1], sd.off.0[2], amp.to_bits()];
        }
        gpu.queue.write_buffer(&self.shared.uniforms, 0, bytemuck::bytes_of(&u));
    }
}

fn tv(binding: u32, v: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) }
}

struct StandPass {
    shared: Rc<Shared>,
    bind: Option<(u64, [wgpu::BindGroup; 2], wgpu::BindGroup)>,
}

const READS: &[ResourceId] = &[VIS_DEPTH, SURFACE_LDR, LIGHT_SUN_VIS, LIGHT_SKY_VIS];
const READS_ROCK: &[ResourceId] = &[VIS_DEPTH, SURFACE_LDR, LIGHT_SUN_VIS, LIGHT_SKY_VIS, GEOLOGY_ROCK];
const READS_SNOW: &[ResourceId] = &[VIS_DEPTH, SURFACE_LDR, LIGHT_SUN_VIS, LIGHT_SKY_VIS, SNOW_GROUND];
const READS_ROCK_SNOW: &[ResourceId] = &[VIS_DEPTH, SURFACE_LDR, LIGHT_SUN_VIS, LIGHT_SKY_VIS, GEOLOGY_ROCK, SNOW_GROUND];

impl Pass for StandPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS_NAME, kind: PassKind::Compute, reads: match (self.shared.rock.is_some(), self.shared.snow) {
                (false, false) => READS,
                (true, false) => READS_ROCK,
                (false, true) => READS_SNOW,
                (true, true) => READS_ROCK_SNOW,
            }, writes: &[FOREST_SURFACE], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let depth = r.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let bg0 = [0, 1].map(|k| ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_NAME),
                layout: &sh.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: sh.uniforms.as_entire_binding() },
                    tv(1, &depth),
                    tv(2, r.view(SURFACE_LDR)),
                    tv(3, r.view(LIGHT_SUN_VIS)),
                    wgpu::BindGroupEntry { binding: 4, resource: sh.forms.as_entire_binding() },
                    tv(5, r.view(FOREST_SURFACE)),
                    tv(6, r.view(LIGHT_SKY_VIS)),
                    wgpu::BindGroupEntry { binding: 7, resource: sh.trees[k].as_entire_binding() },
                    tv(8, if sh.rock.is_some() { r.view(GEOLOGY_ROCK) } else { &sh.rock_stand_in }),
                    tv(9, if sh.snow { r.view(SNOW_GROUND) } else { &sh.rock_stand_in }),
                ],
            }));
            // Bindings ecology.slang declares but this kernel never reads are stripped from the
            // derived layout, so only the ones present are bound.
            let layout1 = sh.pipeline.get_bind_group_layout(1);
            let entries: Vec<_> = [0u32, 1, 2].iter().map(|&b| wgpu::BindGroupEntry { binding: b, resource: sh.eco[b as usize].as_entire_binding() }).collect();
            let bg1 = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("trees_conifer.stand.eco"), layout: &layout1, entries: &entries });
            self.bind = Some((ctx.generation, bg0, bg1));
        }
        let mut c = ctx.compute();
        c.set_pipeline(&sh.pipeline);
        let b = self.bind.as_ref().unwrap();
        c.set_bind_group(0, &b.1[sh.front.get()], &[]);
        c.set_bind_group(1, &b.2, &[]);
        c.dispatch_workgroups(sh.width.div_ceil(8), sh.height.div_ceil(8), 1);
    }
}
