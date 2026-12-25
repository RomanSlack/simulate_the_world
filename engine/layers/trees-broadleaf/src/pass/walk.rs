//! The walk over the placed trees that every frame makes on the main thread: which trees are
//! drawn, at which level, into which list. Trees lie in square blocks with bounds, so whole
//! blocks outside the picture and the sun maps cost one test, and blocks wholly inside skip the
//! tests per tree. The lists hold exactly the trees and levels of a walk over every tree
//! (`tests::reference`), only their order differs.

use super::*;
use crate::place::CLONE_THIN_M;

/// Edge of a block of trees (m).
const BLOCK_M: f64 = 64.0;
/// Slack (m) on block bounds against rounding.
const SLACK_M: f64 = 0.01;
/// The sun map's half extent (m) and what sway and its filter add to a crown.
const SUN_HALF_M: f64 = 256.0;
const SUN_PAD_M: f64 = 3.0;

/// Wood lists per crown shape: (LOD, casts), then casters whose wood is not in the picture.
pub(super) const BUCKETS: usize = LODS + 1;
/// Leaf lists of trees that cast: camera, sun map, fine sun map.
pub(super) const LEAF_USES: usize = 3;
/// Lists of seen trees that do not cast: by LOD (the last: wood not drawn), then by leaf level
/// (the first: no leaves).
pub(super) const SEEN_LODS: usize = LODS + 1;
pub(super) const SEEN_LEVELS: usize = LEAF_LEVELS + 1;

/// What the walk needs of a crown shape.
#[derive(Clone, Copy)]
struct Shape {
    height: f64,
    bound_r: f64,
    crown_r: f32,
    /// Leaves, and the share of the picture's leaf count an aspen's crown gets.
    leaves: f32,
    share: f32,
    /// Leaf share in the sun map and the fine sun map.
    cast: [f32; 2],
}

/// A tree with everything that does not change from frame to frame.
#[derive(Clone, Copy)]
#[repr(C, align(64))]
struct Item {
    pos: [f64; 3],
    scale: f32,
    rot: [f32; 2],
    seed: u32,
    arch: u32,
    fade_u: f32,
    /// Aspens: crown width over the mesh's, and the shape and scale once the trunk is gone.
    broad: f32,
    far_arch: u32,
    far_scale: f32,
    dead: bool,
    aspen: bool,
}

struct Block {
    first: u32,
    /// End of the trees that stay at any distance, and of all trees.
    keep: u32,
    end: u32,
    /// Middle of the crown centres, their greatest distance from it, largest crown radius and
    /// tallest tree.
    mid: DVec3,
    spread: f64,
    r: f64,
    h: f64,
}

pub(super) struct Blocks {
    items: Vec<Item>,
    blocks: Vec<Block>,
    shapes: Vec<Shape>,
}

impl Blocks {
    /// `leaves`: leaf count per own shape. `measured`: the extra trees take `canopy::width`.
    pub fn new(trees: &[PlacedTree], lib: &[Archetype], leaves: &[(u32, u32)], measured: bool) -> Self {
        let shapes: Vec<Shape> = lib
            .iter()
            .enumerate()
            .map(|(k, a)| {
                let blade = if k < leaves.len() { SPECIES[a.species as usize].blade_m } else { 0.0 };
                Shape {
                    height: a.height_m as f64,
                    bound_r: a.bound_r as f64,
                    crown_r: a.crown_r.x,
                    leaves: leaves.get(k).map_or(0.0, |l| l.1 as f32),
                    share: if a.species == QUAKING_ASPEN { (5.0 * a.crown_r.x * a.crown_r.z / (a.height_m * a.height_m)).min(1.0) } else { 1.0 },
                    cast: [CASTER_LEAF_M, NEAR_CASTER_LEAF_M].map(|m| (blade / m).powi(2)),
                }
            })
            .collect();
        let mut items: Vec<((i32, i32, bool, u32), Item)> = trees
            .iter()
            .map(|&(pos, scale, rot, seed, arch, fade_u)| {
                let a = &lib[arch as usize];
                let h = (a.height_m as f64 * scale as f64) as f32;
                let aspen = a.species == QUAKING_ASPEN;
                let far_arch = if aspen { QUAKING_ASPEN as u32 * VARIANTS + arch % ASPEN_OPEN } else { arch };
                let item = Item {
                    pos,
                    scale,
                    rot,
                    seed,
                    arch,
                    fade_u,
                    // Small aspens are broad, tall ones narrow: crown radius 0.349 h^0.69 (FVS Utah on
                    // 8,746 Wasatch trees, scout-crowns' crown-allometry.md) over the mesh's 0.145 h.
                    broad: (2.407 * h.powf(-0.31)).clamp(0.9, 1.4),
                    far_arch,
                    far_scale: if aspen { h / lib[far_arch as usize].height_m } else { scale },
                    dead: aspen && dead_stem(seed, scale),
                    aspen,
                };
                let thinned = aspen && clone_rank(seed) >= CLONE_KEEP_MIN as f32;
                (((pos[1] / BLOCK_M).floor() as i32, (pos[0] / BLOCK_M).floor() as i32, thinned, far_arch), item)
            })
            .collect();
        items.sort_by_key(|i| i.0);
        let mut blocks = Vec::new();
        let mut first = 0;
        for list in items.chunk_by(|a, b| (a.0.0, a.0.1) == (b.0.0, b.0.1)) {
            // Centre, radius and height a tree is culled by; a wide crown reaches farther.
            let ball = |t: &Item| {
                let s = &shapes[t.arch as usize];
                let h = s.height * t.scale as f64;
                let wide = if measured && t.arch as usize >= leaves.len() { canopy::WIDEST as f64 } else { 1.0 };
                let r = (s.bound_r * t.scale as f64 * wide).max(shapes[t.far_arch as usize].bound_r * t.far_scale as f64);
                (DVec3::from_array(t.pos) + DVec3::Z * 0.5 * h, r, h)
            };
            let (mut low, mut high) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
            for (_, t) in list {
                low = low.min(ball(t).0);
                high = high.max(ball(t).0);
            }
            let mid = 0.5 * (low + high);
            let (spread, r, h) = list.iter().map(|(_, t)| ball(t)).fold((0.0f64, 0.0f64, 0.0f64), |m, (c, r, h)| (m.0.max(c.distance(mid)), m.1.max(r), m.2.max(h)));
            let end = first + list.len() as u32;
            let keep = first + list.partition_point(|t| !t.0.2) as u32;
            blocks.push(Block { first, keep, end, mid, spread: spread + SLACK_M, r: r + SLACK_M, h });
            first = end;
        }
        Blocks { items: items.into_iter().map(|i| i.1).collect(), blocks, shapes }
    }
}

/// The frame as the walk sees it. Positions are relative to the camera; planes and maps in ECEF.
pub(super) struct Lens {
    /// Camera in the anchor's frame, and that frame's axes.
    pub cam: DVec3,
    pub enu: DMat3,
    pub planes: [DVec4; 4],
    /// Sun map and fine sun map, `None` without tree shadows.
    pub maps: Option<[DMat4; 2]>,
    pub sun_dir: DVec3,
    pub px_angle: f64,
    pub leaf_off: bool,
    pub fade_m: [f64; 2],
    /// The extra trees take `canopy::width`.
    pub measured: bool,
}

impl Lens {
    pub fn in_view(&self, pos: DVec3, r: f64) -> bool {
        self.planes.iter().all(|pl| pl.truncate().dot(pos) >= -r)
    }

    pub fn in_shadow(&self, pos: DVec3, r: f64) -> bool {
        // The map is read at visible points only (app.slang direct_visibility): a caster
        // counts if its sphere, swept down the sun ray through the map's 1024 m of depth,
        // can reach the frustum (ADR 0111).
        self.maps.is_some_and(|[clip, _]| {
            let uv = clip * pos.extend(1.0);
            uv.x.abs().max(uv.y.abs()) <= 1.0 + r / SUN_HALF_M
                && self.planes.iter().all(|pl| pl.truncate().dot(pos) + 1024.0 * (-pl.truncate().dot(self.sun_dir)).max(0.0) >= -r)
        })
    }

    fn in_near(&self, pos: DVec3, r: f64) -> bool {
        self.maps.is_some_and(|[_, clip]| {
            let uv = clip * pos.extend(1.0);
            uv.x.abs().max(uv.y.abs()) <= 1.0 + r / NEAR_HALF_M && uv.z.abs() < 1.0
        })
    }
}

/// What is known of a whole block, so that its trees need not ask.
#[derive(Clone, Copy)]
struct Known {
    /// Every tree is in the picture; none casts; none is in the fine sun map.
    seen: bool,
    no_cast: bool,
    no_near: bool,
    /// Farther than every distance at which stems and trunks change.
    far: bool,
    /// Nearer than 70 m is possible (ground contacts).
    close: bool,
}

/// The trees of a frame, by draw. Kept from frame to frame for their memory.
#[derive(Default)]
pub(super) struct Lists {
    /// Seen, not casting: one list serves the wood and the leaves.
    pub seen: Vec<Vec<Inst>>,
    /// Casting trees: wood, and leaves by use and level.
    pub wood: Vec<Vec<Inst>>,
    pub leafy: Vec<Vec<Inst>>,
    /// In the fine sun map.
    pub near: Vec<Vec<Inst>>,
    pub extra: Vec<ExtInst>,
    /// Trees less than 70 m away.
    pub close: Vec<Inst>,
    /// Extra trees in the picture, by LOD.
    pub extra_drawn: [usize; LODS],
}

/// floor(log2(q)), at least 0, as `f32::log2` rounds it.
fn halvings(q: f32) -> usize {
    let bits = q.to_bits();
    // Beside a power of two log2 may round to the other side: ask it.
    if (bits + 0x100) & 0x7f_ffff < 0x200 { q.log2().floor().max(0.0) as usize } else { (bits >> 23).saturating_sub(127) as usize }
}

impl Lists {
    pub fn fill(&mut self, b: &Blocks, l: &Lens, own: usize) {
        let clear = |v: &mut Vec<Vec<Inst>>, n: usize| {
            v.resize_with(n, Vec::new);
            v.iter_mut().for_each(Vec::clear);
        };
        clear(&mut self.seen, own * SEEN_LODS * SEEN_LEVELS);
        clear(&mut self.wood, own * BUCKETS);
        clear(&mut self.leafy, own * LEAF_USES * LEAF_LEVELS);
        clear(&mut self.near, own);
        self.extra.clear();
        self.close.clear();
        self.extra_drawn = [0; LODS];
        // Beyond this distance a grove keeps CLONE_KEEP_MIN of its stems and no trunk.
        let far_m = BOLE_M[1].max(CLONE_THIN_M / CLONE_KEEP_MIN) + 1.0;
        let sweep = l.planes.map(|pl| 1024.0 * (-pl.truncate().dot(l.sun_dir)).max(0.0));
        for k in &b.blocks {
            let rel = k.mid - l.cam;
            let mid = l.enu * rel;
            let side = l.planes.map(|pl| pl.truncate().dot(mid));
            let outside = side.iter().any(|&s| s + k.spread < -k.r);
            let off = |clip: DMat4, half: f64, r: f64| {
                let uv = clip * mid.extend(1.0);
                uv.x.abs().max(uv.y.abs()) > 1.0 + (r + k.spread) / half
            };
            let no_cast = l.maps.is_none_or(|[sun, _]| off(sun, SUN_HALF_M, k.r + SUN_PAD_M) || side.iter().zip(sweep).any(|(s, w)| s + w + k.spread < -(k.r + SUN_PAD_M)));
            if outside && no_cast {
                continue;
            }
            let d = rel.length();
            // All its trees are under MIN_PX.
            if k.h * 1.001 < (d - k.spread) * MIN_PX * l.px_angle {
                continue;
            }
            // Feet lie up to half a tree farther from the middle than the crown centres.
            let reach = k.spread + 0.5 * k.h;
            let known = Known {
                seen: side.iter().all(|&s| s - k.spread >= 0.0),
                no_cast,
                no_near: l.maps.is_none_or(|[_, near]| off(near, NEAR_HALF_M, k.r)),
                far: d - reach > far_m,
                close: d - reach < 71.0,
            };
            let trees = &b.items[k.first as usize..if known.far { k.keep } else { k.end } as usize];
            if known.far && known.seen && no_cast && known.no_near {
                let known = Known { seen: true, no_cast: true, no_near: true, far: true, close: false };
                for t in trees {
                    self.tree(t, &b.shapes, l, own, known);
                }
            } else {
                for t in trees {
                    self.tree(t, &b.shapes, l, own, known);
                }
            }
        }
    }

    #[inline(always)]
    fn tree(&mut self, t: &Item, shapes: &[Shape], l: &Lens, own: usize, known: Known) {
        let h = shapes[t.arch as usize].height * t.scale as f64;
        let rel = DVec3::from_array(t.pos) - l.cam;
        let (mut arch, mut scale, mut rot, mut bole) = (t.arch as usize, t.scale, t.rot, true);
        if t.fade_u >= 0.0 {
            // The canopy envelope fades by distance even over short trees.
            let s = ((rel.length() - l.fade_m[0]) / (l.fade_m[1] - l.fade_m[0])).clamp(0.0, 1.0);
            if t.fade_u as f64 >= s * s * (3.0 - 2.0 * s) {
                return;
            }
        }
        // Beyond CLONE_THIN_M (place.rs) a grove shows fewer of its stems.
        if t.aspen {
            let mut wide = 1.0;
            if known.far {
                bole = false;
            } else {
                let away = rel.length();
                let (keep, u) = (clone_keep(away), clone_rank(t.seed));
                if u >= keep {
                    return;
                }
                // Stems grow in as they are reached; well inside CLONE_THIN_M all have their full
                // width. The ones left out are not made up for by wider crowns (flat plates from
                // afar): the stand's canopy closes between those that stay.
                if u >= CLONE_KEEP_MIN as f32 {
                    wide = (6.0 * (1.0 - u / keep)).clamp(0.05, 1.0);
                }
                // Where stems are thinned nothing hides the trunks a closed grove hides. A trunk
                // under a pixel leaves the picture, and its crown reaches down in its place.
                bole = away < BOLE_M[0] + (BOLE_M[1] - BOLE_M[0]) * f64::from((u * 97.0).fract());
            }
            rot = rot.map(|v| v * wide * t.broad);
            if !bole {
                (arch, scale) = (t.far_arch as usize, t.far_scale);
            }
        }
        let shape = &shapes[arch];
        let centre = rel + DVec3::Z * 0.5 * h;
        // Horizontal scale of measured crowns. Their bases, height
        // and azimuth stay fixed. Carry the scale in the yaw vector.
        let width = if l.measured && arch >= own { canopy::width(h as f32, shape.crown_r * scale, t.seed) } else { 1.0 };
        let (visible, casts, in_near);
        if known.seen && known.no_cast && known.no_near {
            (visible, casts, in_near) = (true, [false; 2], false);
        } else {
            let r = shape.bound_r * scale as f64 * f64::from(width.max(1.0));
            let ecef = l.enu * centre;
            visible = known.seen || l.in_view(ecef, r);
            // Wind sway and the map's filter reach SUN_PAD_M past the crown.
            casts = [!known.no_cast && l.in_shadow(ecef, r + SUN_PAD_M), !known.no_cast && arch >= own && l.in_shadow(ecef, r)];
            if !visible && !casts[0] {
                return;
            }
            in_near = !known.no_near && l.in_near(ecef, r);
        }
        let px = h / centre.length().max(1e-3) / l.px_angle;
        if px < MIN_PX {
            return;
        }
        let rel = [rel.x as f32, rel.y as f32, rel.z as f32];
        let inst = Inst { pos: [rel[0], rel[1], rel[2], scale], rot: [rot[0] * width, rot[1] * width], seed: t.seed, arch: arch as u32 };
        if known.close {
            let base = DVec3::new(rel[0] as f64, rel[1] as f64, rel[2] as f64);
            if base.length_squared() < 70.0 * 70.0 {
                self.close.push(inst);
            }
        }
        let lod = if px > LOD_PX[0] { 0 } else if px > LOD_PX[1] { 1 } else { 2 };
        if arch >= own {
            self.extra.push(ExtInst { rel, scale, rot, seed: t.seed, arch: (arch - own) as u32, visible, casts: [casts[1], in_near] });
            if visible {
                self.extra_drawn[lod] += 1;
            }
            return;
        }
        if in_near {
            self.near[arch].push(inst);
        }
        let leafs = !l.leaf_off && !t.dead;
        let n = shape.leaves;
        let full = n * scale.min(1.0).powi(2);
        // The shader's count, with a margin for rounding.
        let level = |want: f32| halvings(n / (1.02 * want).max(25.0).min(full + 1.0)).min(LEAF_LEVELS - 1);
        // An aspen counts leaves by its crown's pixels, as in leaves.slang.
        let seen_level = || level(LEAVES_PER_PX2 * shape.share * (px * px) as f32);
        if !casts[0] {
            let list = (arch * SEEN_LODS + if bole { lod } else { LODS }) * SEEN_LEVELS + if leafs { 1 + seen_level() } else { 0 };
            self.seen[list].push(inst);
            return;
        }
        if leafs {
            let first = LEAF_USES * arch * LEAF_LEVELS;
            if visible {
                self.leafy[first + seen_level()].push(inst);
            }
            self.leafy[first + LEAF_LEVELS + level(full * shape.cast[0])].push(inst);
            if in_near {
                self.leafy[first + 2 * LEAF_LEVELS + level(full * shape.cast[1])].push(inst);
            }
        }
        self.wood[arch * BUCKETS + if visible && bole { lod } else { LODS }].push(inst);
    }
}

impl Lists {
    /// Lays the lists out in `all` and appends their draws. Returns how many instances did
    /// not fit.
    pub fn draws(&self, ranges: &[[[Range; 2]; LODS]], leaves: &[(u32, u32)], all: &mut Vec<Inst>, draws: &mut Vec<Draw>, near_draws: &mut Vec<Draw>) -> usize {
        let none = Range::default();
        let mut dropped = 0;
        let mut take = |list: &[Inst], all: &mut Vec<Inst>| {
            if list.is_empty() || all.len() + list.len() > MAX_INSTANCES {
                dropped += list.len();
                return None;
            }
            let start = all.len() as u32;
            all.extend_from_slice(list);
            Some(start..all.len() as u32)
        };
        let leaf_range = |arch: usize, level: usize| {
            let (first, n) = leaves[arch];
            (if level > 0 { Kind::Leaves } else { Kind::NearLeaves }, Range { first: 0, count: 6 * ((n >> level) + 1).min(n), base_vertex: 4 * first as i32 })
        };
        for (b, levels) in self.seen.chunks(SEEN_LEVELS).enumerate() {
            let (arch, lod) = (b / SEEN_LODS, b % SEEN_LODS);
            let start = all.len() as u32;
            for (k, list) in levels.iter().enumerate() {
                let Some(instances) = take(list, all) else { continue };
                if k > 0 {
                    let (kind, range) = leaf_range(arch, k - 1);
                    draws.push(Draw { kind, range, caster: none, instances });
                }
            }
            if lod < LODS && all.len() as u32 > start {
                draws.push(Draw { kind: Kind::Bark, range: ranges[arch][lod][0], caster: none, instances: start..all.len() as u32 });
            }
        }
        for (b, list) in self.wood.iter().enumerate() {
            let (arch, lod) = (b / BUCKETS, b % BUCKETS);
            let Some(instances) = take(list, all) else { continue };
            let range = if lod < LODS { ranges[arch][lod][0] } else { none };
            // The sun map covers a fixed 25 cm per texel. A camera zoom must
            // not swap out all the branches and holes casting each shadow.
            draws.push(Draw { kind: Kind::Bark, range, caster: ranges[arch][2][0], instances });
        }
        // Fine sun map: the finest wood, whatever the camera shows.
        for (arch, list) in self.near.iter().enumerate() {
            let Some(instances) = take(list, all) else { continue };
            near_draws.push(Draw { kind: Kind::Bark, range: none, caster: ranges[arch][0][0], instances });
        }
        for (b, list) in self.leafy.iter().enumerate() {
            let (arch, used, level) = (b / (LEAF_USES * LEAF_LEVELS), b / LEAF_LEVELS % LEAF_USES, b % LEAF_LEVELS);
            let Some(instances) = take(list, all) else { continue };
            let (kind, range) = leaf_range(arch, level);
            match used {
                0 => draws.push(Draw { kind, range, caster: none, instances }),
                1 => draws.push(Draw { kind: Kind::Leaves, range: none, caster: range, instances }),
                _ => near_draws.push(Draw { kind: Kind::Leaves, range: none, caster: range, instances }),
            }
        }
        dropped
    }

    /// Trees in the picture by the LOD of their wood.
    pub fn drawn(&self) -> [usize; LODS] {
        std::array::from_fn(|lod| {
            let seen = self.seen.chunks(SEEN_LEVELS).skip(lod).step_by(SEEN_LODS).flatten().map(Vec::len).sum::<usize>();
            let casting = self.wood.iter().skip(lod).step_by(BUCKETS).map(Vec::len).sum::<usize>();
            seen + casting + self.extra_drawn[lod]
        })
    }
}

#[cfg(test)]
#[path = "walk_tests.rs"]
mod tests;
