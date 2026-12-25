//! Bounded ridge and shoreline studies. Closed joint blocks inserted before the terrain depth copy.
use glam::{DMat4, DVec3, DVec4, Mat4};
use stw_planet_shape::{ecef_to_geodetic, finest_to_normal, geodetic_from_normal, geodetic_to_ecef, normal_from_geodetic, normal_to_key};
use stw_render_core::later::Later;
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets};
use stw_terrain::{
    Terrain,
    gpu::{COLOR, COLOR_FORMAT, DEPTH, Look, NORMAL, NORMAL_FORMAT},
};
use wgpu::util::DeviceExt;
use std::sync::Arc;
use stw_water_rivers::{Rivers, Wakes};

// Site coordinates select a finite working set. Individual stones are
// addressed by the planet lattice, independently of the camera.
const OLYMPUS: (f64, f64, f64) = (40.6576, -111.773, 2600.0);
const BLANCHE: (f64, f64, f64) = (40.606146, -111.692602, 2684.607861328125);

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}

fn shore_weight(height: f64) -> f64 {
    let dh = height - BLANCHE.2;
    (1.0 - dh.max(0.0) / 4.0).clamp(0.0, 1.0) * (dh / 0.10).clamp(0.0, 1.0)
}

// Flattened water contains no bottom survey. A nearby dry sample
// supports a short extension of the bank, tapering with immersion.
fn shallow_support(depth: f64, rise: f64, diameter: f64) -> f64 {
    let grounded = ((rise - 0.04) / 0.20).clamp(0.0, 1.0);
    grounded * (1.0 - depth.max(0.0) / (0.12 + diameter * 0.42)).clamp(0.0, 1.0)
}

// Reach slope governs transport, but a local drop can be much
// steeper. Use the segment endpoints for lodging and the waterline.
fn channel_grade(segment: &stw_water_rivers::SegmentGpu) -> f64 {
    let [x, y, u, v] = segment.a;
    let run = (u - x).hypot(v - y);
    if run <= 0.01 {
        return segment.c[3] as f64;
    }
    ((segment.b[0] - segment.b[1]) / run).max(0.) as f64
}

// Exposed bedrock can continue through a cliff where loose stones
// cannot lodge. Fade it toward flat ground and away from the channel.
fn outcrop_exposure(up_dot: f64, bank_m: f64) -> f64 {
    ((0.90 - up_dot) / 0.15).clamp(0., 1.) * ((10. - bank_m) / 4.).clamp(0., 1.)
}

/// Side of a block of lattice cells tested against the channels at once.
const BLOCK: u32 = 8;
/// Farthest a loose stone and an outcrop lie from the water (m).
const LOOSE_M: f64 = 1.25;
const WALL_M: f64 = 10.0;

/// Which blocks of the lattice square from cell (i0, j0) can hold loose stones (bit 0) and
/// outcrops (bit 1). Most of the square is dry hillside, and its height samples were the cost
/// of a set. Never drops a block with a stone: the distance changes by at most 1 m per metre,
/// and `slack` covers the plane shift of 300 m of height, more than the square can rise.
fn near_water(r: &Rivers, face: u8, level: u8, (i0, j0): (u32, u32), n: u32, height: f64) -> Vec<u8> {
    let step = 1u64 << (32 - level);
    let (_, east, north) = r.plane_frame();
    let normal = |i: u64, j: u64| {
        let top = 1u64 << 32;
        finest_to_normal(face, (i * step).min(top - 1), (j * step).min(top - 1))
    };
    let at = |i: u64, j: u64| {
        let (lat, lon) = geodetic_from_normal(normal(i, j));
        geodetic_to_ecef(lat, lon, height)
    };
    let mut out = Vec::with_capacity((n * n) as usize);
    for bi in 0..n {
        for bj in 0..n {
            let (i, j) = (u64::from(i0 + bi * BLOCK), u64::from(j0 + bj * BLOCK));
            let b = u64::from(BLOCK);
            let c = at(i + b / 2, j + b / 2);
            let corners = [at(i, j), at(i + b, j), at(i, j + b), at(i + b, j + b)];
            let radius = corners.iter().map(|p| p.distance(c)).fold(0.0, f64::max);
            let up = normal(i + b / 2, j + b / 2);
            let slack = 300.0 * up.dot(east).hypot(up.dot(north)) + 0.5;
            let d = f64::from(r.distance_to_water_m(c, WALL_M + radius + slack));
            // Marsh pools come from a map with an edge: test every cell on it.
            let marsh = r.natural.marsh.as_ref().is_some_and(|m| {
                corners.iter().chain([&c]).any(|&p| { let (e, n) = r.plane(p); (m.0)(e, n).is_some() })
            });
            out.push((marsh || d <= LOOSE_M + radius + slack) as u8 | ((marsh || d <= WALL_M + radius + slack) as u8) << 1);
        }
    }
    out
}

fn instances(terrain: &Terrain, origin: DVec3, center: DVec3, bank: bool, river: Option<&Rivers>) -> Vec<[[f32; 4]; 6]> {
    place(terrain, origin, center, bank, river, true)
}

/// `cull`: skip lattice blocks away from the channels. The stones are the same without it.
fn place(terrain: &Terrain, origin: DVec3, center: DVec3, bank: bool, river: Option<&Rivers>, cull: bool) -> Vec<[[f32; 4]; 6]> {
    let mut rocks = Vec::new();
    let scales: &[(u8, u32, f64)] = if river.is_some() {
        &[(22, 35, 2.0), (23, 52, 1.05), (24, 68, 0.50), (25, 88, 0.24), (26, 94, 0.115)]
    } else if bank {
        &[(23, 112, 1.05), (24, 104, 0.48), (25, 90, 0.22), (26, 84, 0.10)]
    } else {
        &[(20, 102, 9.0), (21, 105, 4.2), (22, 120, 2.0)]
    };
    for &(level, half, diameter) in scales {
        let (key, _) = normal_to_key(center, level);
        let step = 1u64 << (32 - level);
        let (i0, j0) = (key.i.saturating_sub(half), key.j.saturating_sub(half));
        let side = (2 * half).div_ceil(BLOCK);
        let near = river.filter(|_| cull).map(|r| near_water(r, key.face, level, (i0, j0), side, ecef_to_geodetic(origin).2));
        for i in i0..(key.i + half).min(1 << level) {
            for j in j0..(key.j + half).min(1 << level) {
                let seed = hash(hash(i) ^ hash(j).rotate_left(13) ^ hash(level as u32) ^ 0x734621b9);
                // Use a disjoint portion of the same planet lattice,
                // preserving all previously sampled clast locations.
                let wall = river.is_some() && level <= 24 && seed & 255 > 124;
                if !wall && seed & 255 > 124 {
                    continue;
                }
                let bit = if wall { 2 } else { 1 };
                if near.as_ref().is_some_and(|m| (m[((i - i0) / BLOCK * side + (j - j0) / BLOCK) as usize] & bit) == 0) {
                    continue;
                }
                let u = |k| hash(seed ^ k) as f64 / 4294967296.0;
                let x = i as u64 * step + hash(seed ^ 1) as u64 % step;
                let y = j as u64 * step + hash(seed ^ 2) as u64 % step;
                let up = finest_to_normal(key.face, x, y);
                let (lat, lon) = geodetic_from_normal(up);
                let (h, n) = terrain.height_at_key(key.face, x, y, glam::DVec2::ZERO, level.max(23));
                let p = geodetic_to_ecef(lat, lon, h) - origin;
                let mut face = 0.;
                let mut bank_m = 0.;
                let channel = if let Some(r) = river {
                    let pt = p + origin;
                    if wall {
                        if n.dot(up) >= 0.90 { continue; }
                        bank_m = r.distance_to_water_m(pt, WALL_M) as f64;
                        face = outcrop_exposure(n.dot(up), bank_m);
                        if face <= 0. { continue; }
                    }
                    let at = r.channel_at(pt);
                    if !wall && at.is_none() && f64::from(r.distance_to_water_m(pt, LOOSE_M)) > LOOSE_M { continue; }
                    at
                } else { None };
                let steep = ((0.80 - n.dot(up)) * 4.2).clamp(0.0, 1.0);
                let rim = (i.abs_diff(key.i).max(j.abs_diff(key.j))) as f64 / half as f64;
                // Share the fracture direction over a parent patch. A broad
                // release plane keeps adjacent ribs from spinning separately.
                let parent = hash(hash((x >> 13) as u32) ^ hash((y >> 13) as u32).rotate_left(13));
                let joint = parent as f64 / 4294967296.0;
                let mut sink = 0.0;
                let mut shelf = 0.;
                let (weight, angle, thickness) = if wall {
                    // Follow a common strike along the wall. Project less
                    // into the flowing core than out of the bordering ribs.
                    let edge = channel.map_or(1., |ch| 0.22 + 0.78 * f64::from(ch.across.abs()).powi(2));
                    // A common height interval breaks the smooth incline into
                    // ledges. Keep the lip on its terrain root and let the
                    // upper face dip back into the hillside.
                    // Approximate 1.7 m bedding with a shallow northward dip.
                    // Ease back near vertical to keep the slab embedded.
                    let course = (h + up.z * 6_371_000. * 0.104) * 0.58;
                    let support = ((n.dot(up) - 0.24) / 0.39).clamp(0., 1.);
                    shelf = (1. - (course - course.round()).abs() * 3.5).max(0.) * edge * (0.18 + 0.82 * support);
                    let reach = if level == 22 { 0.62 + 0.56 * shelf } else { 1.62 + 0.63 * shelf };
                    (face * edge * reach * (0.86 + 0.48 * joint), 1.57 + 0.67 * (joint - 0.5) + 0.32 * (u(4) - 0.5), 0.32 + 0.17 * u(9))
                } else if let Some(r) = river {
                    // Abrupt reaches expose larger clasts. Taper the largest
                    // blocks on deep, low-gradient beds and into the bank.
                    let apron = if let Some(ch) = channel {
                        let slope = r.segments[ch.segment as usize].c[3] as f64;
                        let energy = (slope / 0.09).sqrt().min(1.0);
                        // A block can lodge on a step, but not on a free fall.
                        let grade = channel_grade(&r.segments[ch.segment as usize]);
                        // Nor does the line through a lake carry any: it has no fall.
                        let support = ((1.15 - grade.max(slope)) / 0.80).clamp(0.0, 1.0) * (grade / 0.004 - 0.5).clamp(0.0, 1.0);
                        let exposure = 0.45 + 0.55 * (ch.across.abs() as f64).powi(2);
                        let size = (0.18 + 1.35 * energy) / diameter;
                        support * exposure * size.min(1.0) * (0.58 + 0.68 * joint)
                    } else {
                        let d = r.distance_to_water_m(p + origin, 1.25).max(0.0) as f64;
                        (1.0 - d / 1.25).max(0.0) * (0.55 / diameter).min(1.0)
                    };
                    let ledge = ((n.dot(up) - 0.45) / 0.40).clamp(0.0, 1.0);
                    // The current carries the small ones off: few stay in the main flow,
                    // about a third on the wet margin.
                    let keep = match (level, channel) {
                        (25.., Some(ch)) => 0.30 * f64::from(ch.across.abs()).powi(2),
                        (24, Some(_)) => 0.30,
                        (_, Some(_)) => 0.8,
                        (..=24, None) => 0.6,
                        _ => 0.35,
                    };
                    if u(18) > keep { continue; }
                    // Bedded: a third of its height is in the ground.
                    let thickness = 0.43 + 0.47 * u(9);
                    sink = 0.35 * diameter * 0.6 * apron * ledge * thickness;
                    (apron * ledge, std::f64::consts::PI * u(4), thickness)
                } else if bank {
                    // Hydroflattened lidar is the surface of open water. Use the
                    // source scale before micro-relief to select dry roots.
                    let base = if level == 23 { h } else { terrain.height_at_key(key.face, x, y, glam::DVec2::ZERO, 23).0 };
                    let mut apron = shore_weight(base);
                    let depth = BLANCHE.2 - base;
                    if depth > -0.10 && depth < 0.12 + diameter * 0.42 {
                        // One deterministic probe per candidate. Interior water
                        // never grows rocks from a flat sample alone.
                        let (dy, dx) = (u(15) * std::f64::consts::TAU).sin_cos();
                        let reach = (0.85 + diameter) * (0.6 + 0.7 * u(16)) / 6_371_000.;
                        let bank_h = terrain.height_at((lat + reach * dy).to_degrees(),
                            (lon + reach * dx / lat.cos()).to_degrees(), 23).0;
                        let support = shallow_support(depth, bank_h - BLANCHE.2, diameter);
                        if support > apron {
                            apron = support;
                            sink = (0.06 + 0.23 * u(17)) * diameter * support;
                        }
                    }
                    // Coherent bedding across outcrop fragments. Small scree rolls freely.
                    let slab = (diameter / 0.95).min(1.);
                    let angle = joint * slab + u(4) * (1. - 0.86 * slab);
                    (apron, std::f64::consts::PI * angle, 0.30 + 0.41 * u(9))
                } else {
                    (steep * (0.8 + 0.50 * joint), 0.60 * (joint - 0.5) + 0.19 * (u(4) - 0.5), 0.41 + 0.43 * u(9))
                };
                let radius = diameter * (0.42 + 0.39 * u(3)) * weight * ((1.0 - rim) * 5.0).min(1.0);
                if radius <= 0.0 { continue; }
                if let (false, Some(ch)) = (wall, channel) {
                    // The hydrographic surface can lie under the terrain sample. A stone in
                    // the main flow reaches below it. At the edges that ground is dry bank.
                    if ch.across.abs() < 0.7 {
                        let half = radius * thickness;
                        let over = h - ch.surface_h;
                        sink = sink.max(over + 0.55 * half); // its widest part is under water
                        // One that needs a small lift to break the surface gets it. Deeper ones are
                        // left out: seen through the water they read as dry stones under glass.
                        let lift = sink - (over + 0.75 * half);
                        if radius > 0.12 && lift > 0.0 {
                            if lift > 0.12 { continue; }
                            sink -= lift;
                        }
                    }
                }
                // Loose stones come to rest near level, not along a steep bank.
                let outward = if wall { (n + up * (0.70 * shelf)).normalize() } else if river.is_some() { (n + 2.0 * up).normalize() } else { n };
                let strike = if bank && !wall { DVec3::Z.cross(outward) } else { up.cross(n) }.normalize_or_zero();
                let dip = outward.cross(strike);
                let (s, c) = angle.sin_cos();
                let axis = |v: DVec3, w: f64| v.as_vec3().extend(w as f32).to_array();
                let mut rgb = terrain
                    .albedo
                    .as_ref()
                    .and_then(|a| a.at_normal(up, 20))
                    .map_or([0.14, 0.12, 0.1], |a| a.0);
                if river.is_some() {
                    // The colour here is the bank's grass and soil. Stones are the reach's
                    // quartzite and granite (about 0.25, unfitted), a little stained by it.
                    rgb = std::array::from_fn(|c| 0.25 * rgb[c] + 0.75 * [0.27, 0.25, 0.225][c]);
                }
                if bank {
                    // Vary grain brightness and oxidation across adjacent clasts.
                    let iron = (u(12) - 0.5) as f32 * if river.is_some() { 0.58 } else { 0.42 };
                    let value = if wall { 0.49 + 0.28 * u(13) } else { 0.5 + 0.83 * u(13) } as f32;
                    let mean = (rgb[0] + rgb[1] + rgb[2]) / 3.0;
                    rgb = [mean * value * (1.055 + iron * 0.44), mean * value, mean * value * (0.945 - iron * 0.32)];
                }
                // Height over a sloping water surface at each point on a clast.
                let root = p - up * sink - n * if wall { radius * thickness * (0.48 - 0.31 * shelf) } else { 0. };
                let water = if let (true, Some(r)) = (wall, river) {
                    // Project the signed bank distance across the whole face.
                    // Sample once at load, even when the exposed edge crosses
                    // the channel and the rock centre lies on dry ground.
                    let east = DVec3::new(-lon.sin(), lon.cos(), 0.);
                    let north = up.cross(east);
                    let gradient = if bank_m < 4. + 1.5 * radius {
                        let slope = |v: DVec3| {
                            let d = r.distance_to_water_m(p + origin + v * 0.25, 11.);
                            ((f64::from(d) - bank_m) * 4.).clamp(-1., 1.)
                        };
                        (east * slope(east) + north * slope(north)).clamp_length_max(1.)
                    } else { DVec3::ZERO };
                    axis(gradient, bank_m + gradient.dot(root - p))
                } else if let (Some(ch), Some(r)) = (channel, river) {
                    let e = DVec3::new(-lon.sin(), lon.cos(), 0.0);
                    let down = e * ch.dir[0] as f64 + up.cross(e) * ch.dir[1] as f64;
                    let slope = channel_grade(&r.segments[ch.segment as usize]).min(2.0);
                    axis(up + down * slope, (h - sink - ch.surface_h).clamp(-2.0, 0.45))
                } else if bank && river.is_none() {
                    axis(up, h - sink - BLANCHE.2)
                } else { [0.0, 0.0, 0.0, 1.0] };
                rocks.push([
                    axis(root, u(5)),
                    axis((strike * c + dip * s) * radius * (if wall { 0.55 + 0.28 * u(6) } else { 0.29 + 0.31 * u(6) }), u(7)),
                    axis((dip * c - strike * s) * radius, u(8)),
                    axis(outward * radius * thickness, u(10)),
                    [rgb[0], rgb[1], rgb[2], if wall { -1. - u(11) as f32 } else { u(11) as f32 }],
                    water,
                ]);
            }
        }
    }
    rocks
}

// Three octagonal rings, with a chipped shoulder between the body and cap.
const INDEX_COUNT: u32 = 46 * 3;
fn indices() -> Vec<u16> {
    let mut ix = Vec::new();
    for base in [0, 8] {
        for k in 0..8 {
            let a = base + k;
            let b = base + (k + 1) % 8;
            ix.extend([a, b, b + 8, a, b + 8, a + 8]);
        }
    }
    for k in 1..7 {
        ix.extend([0, k + 1, k]);
    }
    for k in 0..8 {
        ix.extend([16 + k, 16 + (k + 1) % 8, 24]);
    }
    ix
}

// Encode the two endpoints in the vertex ID. Both neighbours use the
// same ordered pair, so a chipped edge stays closed in both depth passes.
fn split_indices(base: &[u16]) -> Vec<u16> {
    let edge = |a: u16, b: u16| 32 + a.min(b) * 25 + a.max(b);
    let mut out = Vec::with_capacity(4 * base.len());
    for t in base.chunks_exact(3) {
        let (a, b, c) = (t[0], t[1], t[2]);
        let (ab, bc, ca) = (edge(a, b), edge(b, c), edge(c, a));
        out.extend([edge(a, a), ab, ca, ab, edge(b, b), bc, ca, bc, edge(c, c), ab, bc, ca]);
    }
    out
}

pub const STONE: stw_render_core::ResourceId = stw_render_core::ResourceId::Shared("app.stone_material");
const STONE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
pub const SUN_DEPTH: stw_render_core::ResourceId = stw_render_core::ResourceId::Shared("app.joint_depth");

// Creek stones follow the camera wherever rivers are drawn (STW_CREEK_STONES=0 turns them off).
static CREEK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_creek(rivers: bool) {
    let on = rivers && std::env::var("STW_CREEK_STONES").as_deref() != Ok("0");
    CREEK.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn enabled() -> bool {
    CREEK.load(std::sync::atomic::Ordering::Relaxed) || study()
}

fn study() -> bool {
    std::env::var_os("STW_RIVER_BLOCKS").is_some() || std::env::var_os("STW_OLYMPUS_BLOCKS").is_some() || std::env::var_os("STW_BANK_BLOCKS").is_some()
}

pub struct Blocks {
    material: f32,
    light_frame: wgpu::Buffer,
    span: f64,
    pub origin: DVec3,
    frame: wgpu::Buffer,
    radius: f64,
    extents: Vec<f32>,
    split_count: u32,
    obstacles: Vec<(DVec3, f32)>,
    rocks: wgpu::Buffer,
    stream: Option<Stream>,
    /// Live runs never wait for a set: the stones land a few frames after the first picture.
    pub live: bool,
}

/// Instances the creek buffer holds. The set is sorted by size, so the smallest drop out.
const CREEK_STONES: usize = 24_576;
/// The working set moves with the camera in steps of this many metres.
const CREEK_STEP_M: f64 = 4.0;
/// A fixed run (stills, recordings) changes to a new set this many frames after it was asked for.
const FIXED_FRAMES: u32 = 24;
const WAKE_REACH_M: f64 = 30.0;

struct Stream {
    terrain: Arc<Terrain>,
    rivers: Arc<Rivers>,
    at: Option<DVec3>,
    job: Option<Later<Set>>,
}

/// One working set, largest stone first.
struct Set {
    origin: DVec3,
    data: Vec<[[f32; 4]; 6]>,
    extents: Vec<f32>,
    split_count: u32,
    obstacles: Vec<(DVec3, f32)>,
    radius: f64,
    wakes: Option<Wakes>,
}

impl Set {
    fn new(origin: DVec3, mut data: Vec<[[f32; 4]; 6]>, river: Option<&Rivers>) -> Self {
        // Compact the draw list only. The persistent candidates keep their original seeds.
        let length = |a: [f32; 4]| glam::Vec3::new(a[0], a[1], a[2]).length();
        data.retain(|b| length(b[2]) > 0.0);
        data.sort_by(|a, b| length(b[2]).total_cmp(&length(a[2])));
        let split_count = if river.is_some() {
            data.partition_point(|b| length(b[2]) > 0.42) as u32
        } else { 0 };
        let extents = data.iter().map(|b| length(b[2])).collect();
        // The nominal long semi-axis is also the LOD sorting key.
        // Keep only stones large enough to deflect visible surface flow. With every 8 cm
        // pebble in it the wakes merged and the whole creek went white.
        let obstacles: Vec<_> = if river.is_some() {
            data.iter().take_while(|b| length(b[2]) >= 0.20).map(|b| {
                let c = DVec3::new(b[0][0] as f64, b[0][1] as f64, b[0][2] as f64);
                (origin + c, length(b[2]))
            }).collect()
        } else { Vec::new() };
        let radius = data.iter().map(|b| length(b[0])).fold(0.0, f32::max) as f64;
        // The map has 1024 texels a side. Over the nearest 30 m that is 7 cm, enough for a
        // foam collar; over the whole set it was 19 cm, about one texel per boulder.
        let wakes = river.map(|r| {
            let near: Vec<_> = obstacles.iter().copied().filter(|o| o.0.distance(origin) < WAKE_REACH_M).collect();
            r.wakes(&near)
        });
        Self { origin, data, extents, split_count, obstacles, radius, wakes }
    }

    /// Channel stones round the ground below `eye`; empty away from creeks.
    fn creek(terrain: &Terrain, rivers: &Rivers, eye: DVec3) -> Self {
        let (lat, lon, height) = ecef_to_geodetic(eye);
        let h = terrain.height_at(lat.to_degrees(), lon.to_degrees(), 20).0;
        let origin = geodetic_to_ecef(lat, lon, h);
        let near = height - h < 150.0 && rivers.distance_to_water_m(origin, 90.0) < 90.0;
        let mut data = if near { instances(terrain, origin, normal_from_geodetic(lat, lon), true, Some(rivers)) } else { Vec::new() };
        let size = |b: &[[f32; 4]; 6]| glam::Vec3::new(b[2][0], b[2][1], b[2][2]).length();
        if data.len() > CREEK_STONES {
            data.sort_by(|a, b| size(b).total_cmp(&size(a)));
            data.truncate(CREEK_STONES);
        }
        Self::new(origin, data, Some(rivers))
    }
}

struct BlockPass {
    shadow: bool,
    pipeline: wgpu::RenderPipeline,
    bind: wgpu::BindGroup,
    index: wgpu::Buffer,
    frame: wgpu::Buffer,
}

impl Blocks {
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, m: &wgpu::ShaderModule, terrain: &Terrain, rivers: Option<&Rivers>) -> Result<Self, String> {
        let d = &gpu.device;
        let location = std::env::var("STW_RIVER_BLOCKS").ok();
        let bank = location.is_some() || std::env::var_os("STW_BANK_BLOCKS").is_some();
        let creek = !study();
        let mut river = None;
        let (lat, lon, h) = if let Some(coords) = location {
            let usage = "STW_RIVER_BLOCKS needs latitude,longitude and --rivers";
            let (a,b) = coords.split_once(',').ok_or(usage)?;
            let lat = a.parse::<f64>().map_err(|_| usage)?;
            let lon = b.parse::<f64>().map_err(|_| usage)?;
            if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) { return Err(usage.into()); }
            river = Some(rivers.ok_or(usage)?);
            (lat, lon, terrain.height_at(lat, lon, 23).0)
        } else if bank || creek { BLANCHE } else { OLYMPUS };
        let center = normal_from_geodetic(lat.to_radians(), lon.to_radians());
        let origin = geodetic_to_ecef(lat.to_radians(), lon.to_radians(), h);
        let data = if creek { Vec::new() } else { instances(terrain, origin, center, bank, river) };
        let Set { mut data, extents, split_count, obstacles, radius, .. } = Set::new(origin, data, river);
        if !creek { eprintln!("Study nondegenerate blocks {}", data.len()); }
        let buffer = |label, contents: &[u8], usage| {
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        if creek { data.resize(CREEK_STONES, [[0.0; 4]; 6]); }
        if data.is_empty() { data.push([[0.0; 4]; 6]); }
        let rocks = buffer("joint blocks", bytemuck::cast_slice(&data), wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST);
        let frame_buffer = || buffer(
            "joint frame",
            &[0; 192],
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::INDIRECT,
        );
        let mut ix = indices();
        ix.extend(split_indices(&ix));
        let index = buffer("joint topology", bytemuck::cast_slice(&ix), wgpu::BufferUsages::INDEX);
        let target = |format| {
            Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })
        };
        let size = graph.resources().texture(COLOR).size();
        graph.import_texture(STONE, crate::glue::texture(gpu, STONE.name(), size.width, size.height, STONE_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING));
        let frame = frame_buffer();
        let light_frame = frame_buffer();
        graph.import_texture(SUN_DEPTH, d.create_texture(&wgpu::TextureDescriptor {
            label: Some(SUN_DEPTH.name()),
            size: wgpu::Extent3d { width: 2048, height: 2048, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[], texture_binding_view_dimension: None,
        }));
        for (shadow, frame) in [(false, &frame), (true, &light_frame)] {
            let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("app.blocks"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: m,
                    entry_point: Some("vs_block"),
                    compilation_options: Default::default(),
                    buffers: &[],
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
                fragment: (!shadow).then_some(wgpu::FragmentState {
                    module: m,
                    entry_point: Some("fs_block"),
                    compilation_options: Default::default(),
                    targets: &[target(COLOR_FORMAT), target(NORMAL_FORMAT), target(STONE_FORMAT)],
                }),
                multiview_mask: None,
                cache: None,
            });
            let bind = d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("joint blocks"),
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 30,
                        resource: frame.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 31,
                        resource: rocks.as_entire_binding(),
                    },
                ],
            });
            graph.add_pass(Box::new(BlockPass {
                pipeline,
                bind,
                shadow,
                index: index.clone(),
                frame: frame.clone(),
            }));
        }
        let material = std::env::var("STW_STONE_MATERIAL")
            .ok()
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(if river.is_some() || creek { 3 } else { 0 }) as f32;
        Ok(Self { origin, frame, radius, extents, split_count, obstacles, light_frame, material, rocks, stream: None, live: false, span: if bank || creek { 56.0 } else { 500.0 } })
    }

    /// Let the channel stones follow the camera (no study flag set).
    pub fn follow(&mut self, terrain: Arc<Terrain>, rivers: Arc<Rivers>) {
        if !study() {
            self.stream = Some(Stream { terrain, rivers, at: None, job: None });
        }
    }

    /// Forgets which set is in place, so a still of a list waits for its own stones as if alone.
    pub fn restart(&mut self) {
        if let Some(s) = &mut self.stream {
            (s.at, s.job) = (None, None);
        }
    }

    /// Move the working set with the camera. A worker builds each set and the old one stays
    /// until the new one is there. A fixed run waits for the first, so a still has its stones.
    /// Returns the new set's flow map.
    fn advance(&mut self, gpu: &GpuContext, eye: DVec3) -> Option<Wakes> {
        let s = self.stream.as_mut()?;
        let first = s.at.is_none();
        if s.job.is_none() && s.at.is_none_or(|p| p.distance(eye) > CREEK_STEP_M) {
            let (terrain, rivers) = (s.terrain.clone(), s.rivers.clone());
            s.job = Some(Later::start(if first { 0 } else { FIXED_FRAMES }, move || Set::creek(&terrain, &rivers, eye)));
            s.at = Some(eye);
        }
        let set = match s.job.as_mut()?.take(self.live) {
            Ok(None) => return None,
            r => { s.job = None; r }
        };
        let Ok(Some(set)) = set else {
            eprintln!("stw: the creek stone worker died; trying again after the next step");
            return None;
        };
        gpu.queue.write_buffer(&self.rocks, 0, bytemuck::cast_slice(&set.data));
        self.origin = set.origin;
        self.extents = set.extents;
        self.split_count = set.split_count;
        self.radius = set.radius;
        self.obstacles = set.obstacles;
        set.wakes
    }

    pub fn obstacles(&self) -> &[(DVec3, f32)] {
        &self.obstacles
    }

    // The study volume is fixed in ECEF. Only the translation depends
    // on the camera. One shadow texel spans 2.7 cm at the shoreline.
    pub fn projection(&self, eye: DVec3, sun: DVec3) -> Mat4 {
        let axis = if sun.z.abs() < 0.95 { DVec3::Z } else { DVec3::Y };
        let x = sun.cross(axis).normalize();
        let row = |v: DVec3| v.extend(v.dot(eye - self.origin));
        DMat4::from_cols(row(x * (2.0 / self.span)), row(sun.cross(x) * (2.0 / self.span)),
            row(sun / (2.0 * self.span)) + DVec4::W * 0.5, DVec4::W).transpose().as_mat4()
    }

    /// Returns the flow map of a new set of channel stones, for the river pass.
    pub fn update(&mut self, gpu: &GpuContext, vp: Mat4, eye: DVec3, look: &Look, px_angle: f64) -> Option<Wakes> {
        let wakes = self.advance(gpu, eye);
        // Bound the footprint by the nearest candidate centre. At the cutoff
        // the shader has already reduced the stone to zero area.
        let cutoff = ((self.origin.distance(eye) - self.radius).max(0.0) * px_angle * 0.1) as f32;
        let count = self.extents.partition_point(|&v| v > cutoff) as u32;
        let mut data = [[0.0; 4]; 12];
        data[..4].copy_from_slice(&vp.to_cols_array_2d());
        data[4] = (self.origin - eye).as_vec3().extend(cutoff).to_array();
        data[5] = look.sun.as_vec3().extend(look.sun_intensity).to_array();
        data[6] = glam::Vec3::from(look.sky).extend(look.ambient).to_array();
        data[7] = self.origin.normalize().as_vec3().extend(self.material).to_array();
        // DrawIndexedIndirectArgs at byte 128. Base vertex and first instance are zero.
        // The close mesh has a fixed size threshold, independent of camera motion.
        let large = count.min(self.split_count);
        data[8] = [f32::from_bits(INDEX_COUNT), f32::from_bits(count - large), 0., 0.];
        data[10] = [f32::from_bits(4 * INDEX_COUNT), f32::from_bits(large), f32::from_bits(INDEX_COUNT), 0.];
        // Leave the first instance at zero in data[9][0].
        // The rock pattern counts from a fixed 128 m grid, not from the origin: the origin moves
        // with the camera, and the grain of every ledge would jump with it.
        let grid = (self.origin / 128.0).floor() * 128.0;
        data[11][1..].copy_from_slice(&(self.origin - grid).as_vec3().to_array());
        data[9][1..].copy_from_slice(&grid.as_vec3().to_array());
        gpu.queue.write_buffer(&self.frame, 0, bytemuck::cast_slice(&data));
        data[..4].copy_from_slice(&self.projection(eye, look.sun).to_cols_array_2d());
        gpu.queue.write_buffer(&self.light_frame, 0, bytemuck::cast_slice(&data));
        wakes
    }
}

impl Pass for BlockPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: if self.shadow { "app.blocks_sun" } else { "app.blocks" },
            kind: PassKind::Raster(if self.shadow {
                RasterTargets { color: &[], depth: Some(DepthTarget { id: SUN_DEPTH, clear: Some(0.0) }) }
            } else { RasterTargets {
                color: &[
                    ColorTarget { id: COLOR, clear: None },
                    ColorTarget { id: NORMAL, clear: None },
                    ColorTarget { id: STONE, clear: Some(wgpu::Color::TRANSPARENT) },
                ],
                depth: Some(DepthTarget { id: DEPTH, clear: None }),
            } }),
            reads: &[],
            writes: &[],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let mut r = ctx.raster();
        r.set_pipeline(&self.pipeline);
        r.set_bind_group(0, &self.bind, &[]);
        r.set_index_buffer(self.index.slice(..), wgpu::IndexFormat::Uint16);
        r.draw_indexed_indirect(&self.frame, 160);
        r.draw_indexed_indirect(&self.frame, 128);
    }
}

#[cfg(test)]
mod tests {
    use super::indices;
    use std::collections::BTreeMap;

    #[test]
    fn steep_banks_expose_rock_but_flat_beds_and_distant_slopes_do_not() {
        assert_eq!(super::outcrop_exposure(1., 0.), 0.);
        assert_eq!(super::outcrop_exposure(0.4, 11.), 0.);
        assert_eq!(super::outcrop_exposure(0.4, 1.), 1.);
        assert!(super::outcrop_exposure(0.7, 1.) > super::outcrop_exposure(0.7, 8.));
    }

    #[test]
    fn local_drop_controls_whether_a_stone_can_lodge() {
        let mut s = stw_water_rivers::SegmentGpu::default();
        s.c[3] = 0.06;
        s.b[0] = 9.6;
        s.a[2] = 7.4;
        assert!(super::channel_grade(&s) > 1.15);
        s.b[1] = 9.6;
        assert_eq!(super::channel_grade(&s), 0.);
        s.a[2] = 0.;
        assert_eq!(super::channel_grade(&s), f64::from(s.c[3]));
    }

    /// Skipping the blocks away from the water changes no stone, bit for bit. Prints the times.
    #[test]
    fn stones_near_water_are_all_kept() {
        use super::*;
        let Ok(terrain) = Terrain::open_default() else { return };
        let Ok(rivers) = Rivers::open(&stw_water_rivers::default_dir()) else { return };
        // bench/water_set.sh: creek, trib, drop; the Jordan; a hillside without a creek.
        for (lat, lon) in [(40.622856, -111.755110), (40.617388, -111.682352), (40.603872, -111.700038), (40.7265, -111.9250), (40.6500, -111.7800)] {
            let (la, lo) = (f64::to_radians(lat), f64::to_radians(lon));
            let origin = geodetic_to_ecef(la, lo, terrain.height_at(lat, lon, 20).0);
            let run = |cull| {
                let t = std::time::Instant::now();
                let v = place(&terrain, origin, normal_from_geodetic(la, lo), true, Some(&rivers), cull);
                (v, t.elapsed().as_secs_f64() * 1e3)
            };
            let _ = run(true); // pages into memory
            let ((all, slow), (kept, fast)) = (run(false), run(true));
            let bits = |v: &[[[f32; 4]; 6]]| bytemuck::cast_slice::<_, u32>(v).to_vec();
            println!("{lat} {lon}: {} stones, {slow:.1} ms, with blocks skipped {fast:.1} ms", all.len());
            assert_eq!(bits(&all), bits(&kept));
            let t = std::time::Instant::now();
            let set = Set::new(origin, kept, Some(&rivers));
            println!("  sorting and flow map: {:.1} ms for {} obstacles", t.elapsed().as_secs_f64() * 1e3, set.obstacles.len());
        }
    }

    #[test]
    fn dry_shore_only() {
        let lake = super::BLANCHE.2;
        for dh in [-0.1, 0.0, 4.0, 4.1] {
            assert_eq!(super::shore_weight(lake + dh), 0.0);
        }
        assert!(super::shore_weight(lake + 0.1) > 0.97);
        assert_eq!(super::shore_weight(lake + 2.0), 0.5);
    }

    #[test]
    fn flat_water_cannot_support_blocks() {
        for diameter in [0.10, 0.48, 1.05] {
            assert_eq!(super::shallow_support(0.05, 0., diameter), 0.);
            assert_eq!(super::shallow_support(1., 0.6, diameter), 0.);
            let rim = super::shallow_support(0.05, 0.4, diameter);
            assert!(rim > 0. && rim < 1.);
        }
    }

    #[test]
    fn closed_block() {
        let base = indices();
        assert_eq!(base.len(), super::INDEX_COUNT as usize);
        assert!(base.iter().all(|&id| id < 25));
        let split = super::split_indices(&base);
        assert_eq!(split.len(), 4 * base.len());
        for &id in &split {
            assert!((32..657).contains(&id));
            assert!((id - 32) / 25 <= (id - 32) % 25);
        }
        for ix in [base, split] {
            let mut edges = BTreeMap::new();
            for tri in ix.chunks_exact(3) {
                for i in 0..3 {
                    let a = tri[i];
                    let b = tri[(i + 1) % 3];
                    assert_ne!(a, b);
                    assert!(edges.insert((a, b), ()).is_none());
                }
            }
            assert!(edges.keys().all(|&(a, b)| edges.contains_key(&(b, a))));
        }
    }
}
