//! Where dead wood lies: a pure function of (integer address, the trees standing there, the
//! ground). One hash per candidate slot of a planet-fixed cell decides whether a tree fell there,
//! from integer sums over the standing trees; heights and tilts are continuous (AGENTS.md rule 3).
//!
//! The unit is a **fallen tree**, not a log: it has a butt, a fall direction and a decay class, and
//! has broken into pieces that lie one behind the other. It was thrown with its roots (a root
//! plate stands at its butt), snapped (a stump does), or rotted off.

use glam::{DMat2, DVec2, DVec3, Vec3};
use rayon::prelude::*;
use stw_planet_shape::cube::{CellKey, cell_metrics};
use stw_planet_shape::offset::OffsetAnchor;
use stw_procgen_core::pcg4d;

use crate::loads::*;
use crate::mesh::{Shape, VARIANTS};

/// Height above the ellipsoid (m) under a finest-unit address, `None` where nothing may lie.
pub trait Ground: Sync + Send {
    fn height(&self, face: u8, i: u64, j: u64) -> Option<f64>;
}
impl<F: Fn(u8, u64, u64) -> Option<f64> + Sync + Send> Ground for F {
    fn height(&self, face: u8, i: u64, j: u64) -> Option<f64> {
        self(face, i, j)
    }
}

/// Row of [`LOADS`] of a tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Kind {
    SpruceFir,
    DouglasFir,
    WhiteFir,
    Aspen,
    Cottonwood,
    Oak,
    Maple,
}

impl Kind {
    /// From a USDA PLANTS symbol.
    pub fn of(symbol: &str) -> Option<Kind> {
        Some(match symbol {
            "ABLA" | "PIEN" | "SNAG" => Kind::SpruceFir,
            "PSMEG" | "PSME" => Kind::DouglasFir,
            "ABCO" => Kind::WhiteFir,
            "POTR5" => Kind::Aspen,
            "POFR2" | "POAN3" => Kind::Cottonwood,
            "QUGA" => Kind::Oak,
            "ACGR3" | "ACNE2" => Kind::Maple,
            _ => return None,
        })
    }
    fn conifer(self) -> bool {
        self <= Kind::WhiteFir
    }
}

/// A standing tree: finest-unit address, radii in finest units (2.2 mm).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stem {
    pub i: u32,
    pub j: u32,
    pub stem_r: u32,
    pub crown_r: u32,
    pub kind: Kind,
}

/// One piece for the GPU, anchor-local east, north, up (m).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Item {
    /// Start of the axis; w: length (m).
    pub pos: [f32; 4],
    /// Unit axis; w: radius at the start (m).
    pub axis: [f32; 4],
    /// Unit side; w: radius at the end (m).
    pub side: [f32; 4],
    /// shape * VARIANTS + variant; hash; decay x 255 | kind << 8; distance it is drawn to (m).
    pub info: [u32; 4],
}

impl Item {
    pub fn shape(&self) -> usize {
        self.info[0] as usize / VARIANTS
    }
}

/// Largest distance anything is drawn to (m).
pub const REACH_M: f64 = 320.0;
/// A cell of fallen trees (finest-unit shift, 8.9 m) and its slots: at most 500 per hectare.
const CELL: u32 = 12;
const SLOTS: u32 = 4;
/// Cells of branches (1.1 m), their slots and reach.
const BRANCH_CELL: u32 = 9;
const BRANCH_SLOTS: u32 = 6; // the largest load, in the fullest heap under the densest stand, stays below one per slot
const BRANCH_REACH_M: f64 = 32.0;
/// Branch pieces: length (m, assumed) and thick end 30 mm x 2.4^u; thin end 0.55 of it. The mean
/// section turns the measured volume into a count (4.76 / ln 5.76 is the mean of 2.4^2u).
const BRANCH_M: f32 = 0.9;
const BRANCH_M2: f32 = 0.785 * 0.0009 * (4.76 / 1.751) * 0.6175;
/// Crown cover (x 256) of a stand with the inventory's mean load. Assumed: the plots' stands are
/// neither the closed nor the open ones. A denser stand has up to 1.4 times as much.
const MEAN_COVER: u32 = 128;
const MAX_COVER: u32 = 180;

fn r01(v: u32) -> f32 {
    (v >> 8) as f32 / 16_777_216.0
}

/// 64 integer directions, length 1024.
fn dirs() -> [[i64; 2]; 64] {
    std::array::from_fn(|k| {
        let a = k as f64 * std::f64::consts::TAU / 64.0;
        [libm::rint(1024.0 * libm::cos(a)) as i64, libm::rint(1024.0 * libm::sin(a)) as i64]
    })
}

/// The standing trees in 8.9 m bins, in an order of their own.
struct Bins(Vec<(u32, u32, Stem)>);
impl Bins {
    fn new(stems: &[Stem]) -> Self {
        let mut v: Vec<_> = stems.iter().map(|p| (p.j >> CELL, p.i >> CELL, *p)).collect();
        v.sort_unstable_by_key(|(y, x, p)| (*y, *x, p.j, p.i, p.kind));
        Self(v)
    }
    fn run(&self, y: i64, x0: i64, x1: i64) -> &[(u32, u32, Stem)] {
        let at = |x: i64| self.0.partition_point(|&(b, a, _)| (b as i64, a as i64) < (y, x));
        &self.0[at(x0)..at(x1 + 1)]
    }
    /// The trees within two bins of a cell.
    fn around(&self, x: i64, y: i64) -> impl Iterator<Item = &Stem> + Clone {
        (y - 2..=y + 2).flat_map(move |r| self.run(r, x - 2, x + 2).iter().map(|e| &e.2))
    }
    /// Does a strip of half width `w` from a to b hit a stem?
    fn hits(&self, a: [i64; 2], b: [i64; 2], w: i64) -> bool {
        let pad = w + 700; // no stem is thicker than 3 m
        let (x0, x1) = ((a[0].min(b[0]) - pad) >> CELL, (a[0].max(b[0]) + pad) >> CELL);
        let (y0, y1) = ((a[1].min(b[1]) - pad) >> CELL, (a[1].max(b[1]) + pad) >> CELL);
        let d = [b[0] - a[0], b[1] - a[1]];
        let dd = (d[0] * d[0] + d[1] * d[1]).max(1);
        (y0..=y1).any(|y| {
            self.run(y, x0, x1).iter().any(|(_, _, p)| {
                let q = [p.i as i64 - a[0], p.j as i64 - a[1]];
                let t = (q[0] * d[0] + q[1] * d[1]).clamp(0, dd);
                let e = [q[0] * dd - d[0] * t, q[1] * dd - d[1] * t].map(|v| v as i128);
                let r = (w + p.stem_r as i64) as i128 * dd as i128;
                e[0] * e[0] + e[1] * e[1] < r * r
            })
        })
    }
}

/// Square metres of one finest unit, from the level-10 cell around it: the same for every window.
pub fn unit_m2(face: u8, i: i64, j: i64) -> f64 {
    let (a, b, g) = cell_metrics(CellKey::new(face, 10, (i >> 22) as u32, (j >> 22) as u32));
    a * b * g.sin() / (1u64 << 44) as f64
}

/// Local east and north metres per finest unit.
fn unit_to_local(off: &OffsetAnchor) -> DMat2 {
    let st = 1i64 << 16;
    let bt = off.basis.transpose();
    let col = |di, dj| (bt * stw_planet_shape::offset::rel_offset_f64_ecef(off, di, dj, DVec2::ZERO, 0.0) / st as f64).truncate();
    DMat2::from_cols(col(st, 0), col(0, st))
}

/// Everything within its reach of an anchor.
pub fn place(ground: &dyn Ground, stems: &[Stem], face: u8, i0: u64, j0: u64) -> (OffsetAnchor, Vec<Item>) {
    let h_ref = ground.height(face, i0, j0).unwrap_or(0.0);
    let off = OffsetAnchor::enu(face, i0, j0, h_ref);
    let u2l = unit_to_local(&off);
    let c = Ctx { ground, bins: Bins::new(stems), dirs: dirs(), u2l, h_ref, face, i0: i0 as i64, j0: j0 as i64 };
    let unit = u2l.determinant().abs().sqrt();
    let mut items = c.cells(CELL, SLOTS, REACH_M / unit, 0x6c6f67, Ctx::fallen);
    items.extend(c.cells(CELL, 1, REACH_M / unit, 0x736e67, Ctx::snag));
    items.extend(c.cells(BRANCH_CELL, BRANCH_SLOTS, BRANCH_REACH_M / unit, 0x627263, Ctx::branch));
    (off, items)
}

struct Ctx<'a> {
    ground: &'a dyn Ground,
    bins: Bins,
    dirs: [[i64; 2]; 64],
    u2l: DMat2,
    h_ref: f64,
    face: u8,
    i0: i64,
    j0: i64,
}

/// One candidate: cell, address, hash and the ground it speaks for (m2).
#[derive(Clone, Copy)]
struct Slot {
    ci: i64,
    cj: i64,
    i: i64,
    j: i64,
    h: [u32; 4],
    m2: f64,
}

impl Slot {
    fn more(&self, k: u32) -> [u32; 4] {
        pcg4d([self.h[3], self.h[0], self.h[1] ^ self.h[2], k])
    }
    /// There, for `per_ha` at mean cover?
    fn there(&self, per_ha: f32, cover: u32) -> bool {
        let t24 = libm::rint(per_ha as f64 * 1e-4 * self.m2 * 16_777_216.0) as u64 * cover.min(MAX_COVER) as u64 / MEAN_COVER as u64;
        ((self.h[0] >> 8) as u64) < t24
    }
}

/// Metres to whole finest units, on a fixed scale (the unit is within 20% of it everywhere, and
/// it must not vary by window).
fn units(m: f32) -> i64 {
    libm::rint(m as f64 * 458.0) as i64
}

/// Butt diameter (m) of a fallen tree: thin ones are commoner, on a log scale between and past
/// the two percentiles.
pub fn butt(l: &Load, u: f32) -> f32 {
    let [a, b] = l.butt_m;
    a * libm::powf(b / a, (u - 0.1) / 0.8 + 0.7 * (u - 0.88).max(0.0) / 0.12)
}

/// Height (m) of a tree of butt diameter `d`: 10 m at 14 cm, 24 m at 45 cm.
fn height_of(d: f32, k: Kind) -> f32 {
    (if k.conifer() { 32.0 } else if k == Kind::Oak { 14.0 } else { 26.0 }) * (1.0 - libm::expf(-3.0 * d))
}

impl Ctx<'_> {
    fn cells(&self, shift: u32, slots: u32, reach: f64, salt: u32, f: impl Fn(&Self, Slot, &mut Vec<Item>) + Sync) -> Vec<Item> {
        let half = (reach / (1u64 << shift) as f64).ceil() as i64 + 1;
        let (bi, bj) = (self.i0 >> shift, self.j0 >> shift);
        (-half..=half)
            .into_par_iter()
            .flat_map_iter(|y| {
                let mut out = Vec::new();
                for x in -half..=half {
                    let (ci, cj) = (bi + x, bj + y);
                    let m2 = unit_m2(self.face, ci << shift, cj << shift) * (1u64 << (2 * shift)) as f64 / slots as f64;
                    for k in 0..slots {
                        let h = pcg4d([ci as u32, cj as u32, salt + k, self.face as u32]);
                        let m = (1i64 << shift) - 1;
                        let (i, j) = ((ci << shift) + (h[1] as i64 & m), (cj << shift) + (h[2] as i64 & m));
                        f(self, Slot { ci: i >> CELL, cj: j >> CELL, i, j, h, m2 }, &mut out);
                    }
                }
                out
            })
            .collect()
    }

    fn at(&self, i: i64, j: i64) -> Option<DVec3> {
        let z = self.ground.height(self.face, i as u64, j as u64)? - self.h_ref;
        Some((self.u2l * DVec2::new((i - self.i0) as f64, (j - self.j0) as f64)).extend(z))
    }

    /// Crown cover (x 256) of the 45 m around, and one of the trees there.
    fn stand(&self, s: &Slot) -> Option<(u32, Kind)> {
        let near = self.bins.around(s.ci, s.cj);
        let (mut n, mut sum) = (0u32, 0u64);
        for t in near.clone() {
            n += 1;
            sum += t.crown_r as u64 * t.crown_r as u64;
        }
        let k = (s.more(9)[0] >> 4).checked_rem(n)?;
        Some(((sum * 804 / (25u64 << (2 * CELL))) as u32, near.clone().nth(k as usize)?.kind))
    }

    /// The open spot of three in the cell of a slot: the gap holds the tree that made it.
    fn gap(&self, s: &Slot) -> [i64; 2] {
        let mask = (1i64 << CELL) - 1;
        let base = [s.ci << CELL, s.cj << CELL];
        let spot = |k: u32| {
            let g = s.more(40 + k);
            [base[0] + (g[0] as i64 & mask), base[1] + (g[1] as i64 & mask)]
        };
        let clear = |p: &[i64; 2]| {
            self.bins.around(s.ci, s.cj).map(|t| {
                let (x, y) = (t.i as i64 - p[0], t.j as i64 - p[1]);
                (x * x + y * y) as u64 / (t.crown_r as u64 + 100)
            }).min().unwrap_or(0)
        };
        (0..3).map(spot).max_by_key(clear).unwrap()
    }

    #[allow(clippy::too_many_arguments)]
    fn item(&self, shape: Shape, pos: Vec3, len: f32, axis: Vec3, r: [f32; 2], h: u32, decay: f32, kind: Kind, reach: f32) -> Item {
        let flat = if axis.z.abs() > 0.8 { let a = r01(h.wrapping_mul(747_796_405)) * std::f32::consts::TAU; Vec3::new(a.cos(), a.sin(), 0.0) } else { Vec3::Z.cross(axis) };
        let side = (flat - axis * flat.dot(axis)).normalize_or(Vec3::X);
        Item {
            pos: pos.extend(len).to_array(),
            axis: axis.extend(r[0]).to_array(),
            side: side.extend(r[1]).to_array(),
            info: [shape as u32 * VARIANTS as u32 + (h >> 7) % VARIANTS as u32, h, (decay * 255.0) as u32 | (kind as u32) << 8, reach as u32],
        }
    }

    /// Fall direction: down the slope the steeper it is, else with the storm that threw the
    /// neighbours, else any way.
    fn fall(&self, s: &Slot, i: i64, j: i64, t: u32) -> Option<usize> {
        let g = s.more(20 + t);
        const D: i64 = 2048;
        // whole centimetres of the ground's own height, not of the height over this window's
        // anchor: the choice below is one of integers and the same from every window
        let z = |i: i64, j: i64| self.ground.height(self.face, i as u64, j as u64).map(|z| libm::rint(z * 100.0) as i64);
        let grad = [z(i + D, j)? - z(i - D, j)?, z(i, j + D)? - z(i, j - D)?];
        let steep = (grad[0].abs().max(grad[1].abs()) * 256 / 894).min(200) as u32;
        let spread = ((g[1] >> 8) % 9 + (g[2] >> 8) % 9) as i64 - 8;
        let toward = |v: [i64; 2]| (0..64).max_by_key(|&k: &usize| self.dirs[k][0] * v[0] + self.dirs[k][1] * v[1]).unwrap() as i64;
        let k = if (g[0] >> 24) < 40 + steep {
            toward([-grad[0], -grad[1]]) + spread
        } else if g[0] & 3 != 0 {
            (pcg4d([(s.i >> 15) as u32, (s.j >> 15) as u32, 0x77696e, 0])[0] >> 8) as i64 % 64 + spread / 2
        } else {
            (g[3] >> 8) as i64
        };
        Some(k.rem_euclid(64) as usize)
    }

    fn fallen(&self, s: Slot, out: &mut Vec<Item>) {
        let Some((cover, kind)) = self.stand(&s) else { return };
        let l = &LOADS[kind as usize];
        if !s.there(l.fallen, cover) {
            return;
        }
        let (g, e) = (s.more(2), s.more(3));
        let mut u = r01(g[3]);
        let class = l.decay.iter().position(|&w| { u -= w; u < 0.0 }).unwrap_or(2);
        let decay = (class as f32 + r01(e[0])) / 5.0;
        let d0 = butt(l, r01(g[0]));
        let tall = height_of(d0, kind) * (0.8 + 0.4 * r01(e[1]));
        // to where it is thinner than the inventory counts; the fine top is long gone from old ones
        let len = tall * (1.0 - THIN_M / d0).max(0.12) * if class == 0 { 1.12 } else { 1.0 };
        let [bi, bj] = self.gap(&s);
        // a trunk in the way turns it
        let mut line = None;
        for t in 0..8 {
            let Some(k) = self.fall(&s, bi, bj, t) else { return };
            let d = self.dirs[k];
            let to = |m: f32| [bi + d[0] * units(m) / 1024, bj + d[1] * units(m) / 1024];
            if !self.bins.hits(to(0.0), to(len), units(0.5 * d0) + 20) {
                line = Some(d);
                break;
            }
        }
        let Some(d) = line else { return };
        let to = |m: f32| [bi + d[0] * units(m) / 1024, bj + d[1] * units(m) / 1024];
        let radius = |m: f32| (0.5 * d0 * (1.0 - m / tall)).max(0.012);
        let reach = |r: f32| (REACH_M as f32).min(2400.0 * r).max(60.0);
        let Some(base) = self.at(bi, bj).map(|p| p.as_vec3()) else { return };
        let far = to(2.0);
        let Some(ahead) = self.at(far[0], far[1]).map(|p| p.as_vec3() - base) else { return };
        let ahead = ahead.normalize_or(Vec3::X);

        // How it came down.
        let how = r01(e[2]);
        let (mut start, mut butt_up) = (0.0f32, 0.0f32);
        if how < l.thrown && d0 > 0.12 {
            // plate radius over butt diameter: 3 to 4 (assumed from photographs)
            let r = (0.25 + 2.7 * d0) * (0.85 + 0.35 * r01(e[3])) * (1.0 - 0.45 * decay);
            let tilt = 0.12 + 0.5 * r01(g[1]) * decay;
            let away = (Vec3::new(-ahead.x, -ahead.y, 0.0).normalize_or(Vec3::X) + Vec3::Z * tilt).normalize();
            out.push(self.item(Shape::Plate, base + Vec3::Z * r * (0.50 - 0.35 * decay), 0.01, away, [r, r], e[3], decay, kind, reach(0.5 * r)));
            butt_up = 0.15 * r * (1.0 - decay);
            // the hollow lies on the side the plate came from; older ones have filled in and grown over
            let c = to(-0.6 * r);
            if class < 2 && let (Some(p), Some(q)) = (self.at(c[0], c[1]), self.at(c[0] + d[1] * units(r) / 1024, c[1] - d[0] * units(r) / 1024)) {
                let (p, across) = (p.as_vec3(), (q - p).as_vec3());
                let n = across.cross(ahead);
                let n = if n.z < 0.0 { -n } else { n }.normalize_or(Vec3::Z);
                let mut it = self.item(Shape::Pit, p, 0.01, n, [0.75 * r; 2], e[1], decay, kind, 90.0);
                // the rim's high side (+up of the piece) away from the trunk
                let side = (-ahead).cross(n).normalize_or(Vec3::X);
                it.side = side.extend(0.75 * r).to_array();
                out.push(it);
            }
        } else if how < l.thrown + l.snapped {
            let h = ((0.25 + 1.5 * r01(e[3]) * r01(g[1])) * (1.15 - decay)).min(0.12 + 2.2 * d0);
            out.push(self.item(Shape::Stump, base, h, Vec3::Z, [0.52 * d0; 2], e[3], (decay + 0.1).min(1.0), kind, reach(0.4 * d0)));
            if class < 2 && g[2] & 1 == 0 {
                butt_up = 0.9 * h; // still hangs on its stump
            } else {
                start = 0.3 + 0.8 * r01(g[1]);
            }
        }

        // Broken into pieces, more with age; some pieces are gone.
        let mean = [7.5, 4.4, 2.8, 2.3, 1.9][class];
        let mut x = start;
        let mut n = 0;
        while x < len - 0.4 && n < 14 {
            let q = s.more(60 + n);
            let mut piece = mean * (0.35 + 1.3 * r01(q[0]));
            if len - x - piece < 0.9 {
                piece = len - x;
            }
            let end = (x + piece).min(len);
            n += 1;
            let lost = [0.0, 0.05, 0.14, 0.22, 0.30][class];
            if r01(q[1]) >= lost {
                let r = [radius(x), radius(end)];
                // pieces roll and turn a little as they part
                let turn = |k: usize| units((r01(q[k]) - 0.5) * 0.16 * piece * (class.min(3) as f32 / 3.0));
                let (mut a, mut b) = (to(x), to(end));
                let (ta, tb) = (turn(2), turn(3));
                a = [a[0] - d[1] * ta / 1024, a[1] + d[0] * ta / 1024];
                b = [b[0] - d[1] * tb / 1024, b[1] + d[0] * tb / 1024];
                let m = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
                if let (Some(pa), Some(pm), Some(pb)) = (self.at(a[0], a[1]), self.at(m[0], m[1]), self.at(b[0], b[1])) {
                    let hump = (pm.z - 0.5 * (pa.z + pb.z)).max(0.0) as f32;
                    // old wood has sunk in, young trees are propped on their boughs
                    let sink = r[0] * (0.45 + 0.9 * decay * decay);
                    let prop = if class < 2 { (0.12 + 0.45 * r01(q[2])) * (end / len) } else { 0.0 };
                    let lift = |k: usize, up: f32| Vec3::Z * (r[k] - sink * r[k] / r[0] + hump + up);
                    let qa = pa.as_vec3() + lift(0, if x == start { butt_up } else { 0.6 * prop });
                    let qb = pb.as_vec3() + lift(1, prop);
                    let v = qb - qa;
                    let shape = match class {
                        0 => Shape::LogBoughs,
                        1 => if q[3] & 3 != 0 { Shape::LogBoughs } else { Shape::LogStubs },
                        2 => if q[3] & 3 != 0 { Shape::LogStubs } else { Shape::LogWorn },
                        3 => Shape::LogWorn,
                        _ => Shape::LogSunken,
                    };
                    let mut it = self.item(shape, qa, v.length(), v.normalize_or(Vec3::X), r, q[3], decay, kind, reach(r[0]));
                    // rolled with the ground, which its drift lies on
                    if let Some(p) = self.at(m[0] - d[1] * units(0.6) / 1024, m[1] + d[0] * units(0.6) / 1024) {
                        let (axis, side) = (Vec3::from_slice(&it.axis), Vec3::from_slice(&it.side));
                        let across = (p - pm).as_vec3();
                        let across = (across - axis * across.dot(axis)).normalize_or(side);
                        it.side = (if across.dot(side) < 0.0 { -across } else { across }).extend(r[1]).to_array();
                    }
                    out.push(it);
                }
            }
            x = end + if class > 1 { 0.05 + 0.25 * r01(q[0].rotate_left(9)) } else { 0.02 };
        }
    }

    /// Dead broadleaved trees. Dead conifers are in the conifers' own tree map.
    fn snag(&self, s: Slot, out: &mut Vec<Item>) {
        let Some((cover, kind)) = self.stand(&s) else { return };
        if kind.conifer() || !s.there(LOADS[kind as usize].snags, cover) {
            return;
        }
        let g = s.more(2);
        let d = butt(&LOADS[kind as usize], 0.15 + 0.8 * r01(g[0]));
        if self.bins.hits([s.i, s.j], [s.i, s.j], units(0.5 * d) + 60) {
            return;
        }
        let Some(p) = self.at(s.i, s.j) else { return };
        let gnarled = matches!(kind, Kind::Oak | Kind::Maple);
        let h = (d / if gnarled { 0.045 } else { 0.021 }).min(1.1 * height_of(d, kind));
        let lean = Vec3::new(r01(g[1]) - 0.5, r01(g[2]) - 0.5, 7.0).normalize();
        out.push(self.item(if gnarled { Shape::SnagGnarled } else { Shape::SnagAspen }, p.as_vec3(), h, lean, [h; 2], g[3], 0.15 + 0.4 * r01(g[1]), kind, REACH_M as f32));
    }

    fn branch(&self, s: Slot, out: &mut Vec<Item>) {
        let Some((cover, kind)) = self.stand(&s) else { return };
        // in heaps under the trees they fell from: 4.5 m squares with more and less (mean 1)
        const HEAP: [f32; 8] = [0.25, 0.25, 0.5, 1.0, 1.0, 1.25, 1.75, 2.0];
        let heap = HEAP[(pcg4d([(s.i >> 11) as u32, (s.j >> 11) as u32, 0x686561, 0])[0] >> 29) as usize];
        if !s.there(heap * LOADS[kind as usize].branch_m3 / (BRANCH_M2 * BRANCH_M), cover) {
            return;
        }
        let g = s.more(2);
        let r = 0.015 * libm::powf(2.4, r01(g[0]));
        let half = BRANCH_M * (0.25 + 0.5 * r01(g[1]));
        let d = self.dirs[(g[2] >> 8) as usize % 64].map(|v| v * units(half) / 1024);
        let (a, b) = ([s.i - d[0], s.j - d[1]], [s.i + d[0], s.j + d[1]]);
        if self.bins.hits(a, b, 8) {
            return;
        }
        let (Some(pa), Some(pb)) = (self.at(a[0], a[1]), self.at(b[0], b[1])) else { return };
        let v = (pb - pa).as_vec3();
        out.push(self.item(Shape::Branch, pa.as_vec3() + Vec3::Z * 0.7 * r, v.length(), v.normalize_or(Vec3::X), [r, 0.55 * r], g[3], 0.2 + 0.7 * r01(g[2]), kind, BRANCH_REACH_M as f32));
    }
}
