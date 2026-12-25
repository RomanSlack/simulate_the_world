//! Things that lie or stand on the ground: a pure function of (integer address, the plants, the
//! litter field, the day). One hash per candidate slot of a planet-fixed cell decides whether it
//! is there, from integer thresholds; heights and tilts are continuous (AGENTS.md rule 3).
//!
//! Every log, stump, branch, cone and seedling has a parent: a standing plant within 23 m, which
//! gives it its species, bark and row of [`LOADS`]. No plants, no dead wood.

use glam::{DMat2, DVec2, DVec3, Vec3};
use rayon::prelude::*;
use stw_planet_shape::cube::{CellKey, cell_metrics};
use stw_planet_shape::offset::OffsetAnchor;
use stw_procgen_core::pcg4d;

use crate::field::{Field, Plant};
use crate::loads::*;
use crate::mesh::{Shape, VARIANTS};
use crate::shed::{Form, Rgb, SHEDS, Shed, shed_of};

/// Ground under a finest-unit address: height above the ellipsoid (m), or `None` where it is not
/// known.
pub trait Ground: Sync {
    fn height(&self, face: u8, i: u64, j: u64) -> Option<f64>;
    /// Under open water, where nothing may lie. `h` is the height there.
    fn wet(&self, _face: u8, _i: u64, _j: u64, _h: f64) -> bool {
        false
    }
}

impl<F: Fn(u8, u64, u64) -> Option<f64> + Sync> Ground for F {
    fn height(&self, face: u8, i: u64, j: u64) -> Option<f64> {
        self(face, i, j)
    }
}

/// One object for the GPU, anchor-local east, north, up (m).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Item {
    /// Start of the axis; w: length along it (m).
    pub pos: [f32; 4],
    /// Unit axis; w: radius at the start (m).
    pub axis: [f32; 4],
    /// Reflectance of bark, needles, cap or soil; w: radius at the end (m).
    pub rgb: [f32; 4],
    /// shape * VARIANTS + variant; hash; decay x 255 | bare << 8; reach (m).
    pub info: [u32; 4],
}

/// A candidate class: cell size (finest-unit shift), slots per cell, distance it is drawn to.
struct Class {
    shift: u32,
    slots: u32,
    reach_m: f64,
    salt: u32,
}
const LOG: Class = Class { shift: 11, slots: 4, reach_m: 130.0, salt: 0x6c6f67 };
const STUMP: Class = Class { shift: 11, slots: 1, reach_m: 130.0, salt: 0x737470 };
const BRANCH: Class = Class { shift: 9, slots: 7, reach_m: 28.0, salt: 0x627263 };
const SEEDLING: Class = Class { shift: 9, slots: 6, reach_m: 45.0, salt: 0x736564 };
const CONE: Class = Class { shift: 8, slots: 2, reach_m: 14.0, salt: 0x636f6e };
const STONE: Class = Class { shift: 9, slots: 1, reach_m: 30.0, salt: 0x73746e };
const MOUND: Class = Class { shift: 10, slots: 2, reach_m: 60.0, salt: 0x6d6e64 };
const MUSHROOM: Class = Class { shift: 10, slots: 1, reach_m: 14.0, salt: 0x6d7368 };
/// Largest reach: plants are needed this far out plus 25 m.
pub const REACH_M: f64 = 130.0;

/// Branch pieces: mean length (m, assumed), thick end 30 mm x 2.4^u, thin end 0.55 of that. Their
/// mean section (m2) turns the measured volume into a count.
const BRANCH_M: f32 = 0.6;
const BRANCH_M2: f32 = 0.785 * 0.0009 * (4.76 / 1.751) * 0.6175;
/// Stumps per log over 22.9 cm. Assumed: most down trees snap at the root or uproot, and
/// inventory plots do not count natural stumps.
const STUMPS_PER_LOG: f32 = 0.35;
/// Cones on a square metre under full cover of a cone-dropping tree. Assumed.
const CONES_M2: f32 = 2.0;
/// Half-buried cobbles on a square metre. Assumed; the boulders layer has the large ones.
const STONES_M2: f32 = 0.05;
/// Pocket gopher mounds on a square metre of aspen ground, all of it in colonies: 0.06 to 0.22
/// in Tony Grove Canyon, 46 x 38 cm across and 9 cm high (McDonough 1974, Great Basin Nat. 34).
const MOUNDS_M2: f32 = 0.14;
const COLONY_SHARE: f32 = 0.4;
/// Mushroom groups on a square metre in season (day 190 to 290). Assumed.
const GROUPS_M2: f32 = 0.012;

/// Litter cover (x 255) at which a stand has the inventory's mean load: the 72% that crews found
/// on average in closed stands (64 to 86% by type). A denser stand has up to 1.39 times as much.
pub const MEAN_COVER: u32 = 184;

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

/// Plants in 9 m bins, in an order of their own.
struct Bins {
    plants: Vec<(u32, u32, Plant)>,
}
const BIN: u32 = 12;
impl Bins {
    fn new(plants: &[Plant]) -> Self {
        let mut v: Vec<_> = plants.iter().map(|p| (p.j >> BIN, p.i >> BIN, *p)).collect();
        v.sort_unstable_by_key(|(y, x, p)| (*y, *x, p.j, p.i, p.shed));
        Self { plants: v }
    }
    fn run(&self, y: i64, x0: i64, x1: i64) -> &[(u32, u32, Plant)] {
        let at = |x: i64| self.plants.partition_point(|&(b, a, _)| (b as i64, a as i64) < (y, x));
        &self.plants[at(x0)..at(x1 + 1)]
    }
    /// One of the plants of the 5 x 5 bins around an address.
    fn parent(&self, i: i64, j: i64, pick: u32) -> Option<&Plant> {
        let (x, y) = (i >> BIN, j >> BIN);
        let rows: [&[_]; 5] = std::array::from_fn(|k| self.run(y + k as i64 - 2, x - 2, x + 2));
        let n: usize = rows.iter().map(|r| r.len()).sum();
        let k = (pick as usize).checked_rem(n)?;
        rows.iter().flat_map(|r| r.iter()).nth(k).map(|e| &e.2)
    }
    /// Does a strip of half width `w` from a to b hit a stem?
    fn hits(&self, a: [i64; 2], b: [i64; 2], w: i64) -> bool {
        let pad = w + 700; // no stem is thicker than 1.5 m
        let (x0, x1) = ((a[0].min(b[0]) - pad) >> BIN, (a[0].max(b[0]) + pad) >> BIN);
        let (y0, y1) = ((a[1].min(b[1]) - pad) >> BIN, (a[1].max(b[1]) + pad) >> BIN);
        let d = [b[0] - a[0], b[1] - a[1]];
        let dd = (d[0] * d[0] + d[1] * d[1]).max(1);
        (y0..=y1).any(|y| {
            self.run(y, x0, x1).iter().any(|(_, _, p)| {
                let q = [p.i as i64 - a[0], p.j as i64 - a[1]];
                let t = (q[0] * d[0] + q[1] * d[1]).clamp(0, dd);
                // squared distance times dd^2 stays inside i128
                let e = [q[0] * dd - d[0] * t, q[1] * dd - d[1] * t].map(|v| v as i128);
                let r = (w + p.stem_r as i64) as i128 * dd as i128;
                e[0] * e[0] + e[1] * e[1] < r * r
            })
        })
    }
}

/// Square metres of one finest unit, from the level-10 cell around it: the same for every window.
pub fn unit_m2(face: u8, i: i64, j: i64) -> f64 {
    let k = CellKey::new(face, 10, (i >> 22) as u32, (j >> 22) as u32);
    let (a, b, g) = cell_metrics(k);
    a * b * g.sin() / (1u64 << 44) as f64
}

/// Local east and north metres per finest unit.
pub fn unit_to_local(off: &OffsetAnchor) -> DMat2 {
    let st = 1i64 << 16;
    let bt = off.basis.transpose();
    let col = |di, dj| (bt * stw_planet_shape::offset::rel_offset_f64_ecef(off, di, dj, DVec2::ZERO, 0.0) / st as f64).truncate();
    DMat2::from_cols(col(st, 0), col(0, st))
}

/// Smooth integer noise 0..=255 on a lattice of 2^shift units.
fn noise8(i: i64, j: i64, shift: u32, salt: u32) -> u32 {
    let (ci, cj) = (i >> shift, j >> shift);
    let f = |x: i64| ((x & ((1 << shift) - 1)) << 8 >> shift) as u32;
    let (x, y) = (f(i), f(j));
    let c = |a: i64, b: i64| pcg4d([(ci + a) as u32, (cj + b) as u32, salt, shift])[0] & 255;
    let (a, b) = (c(0, 0) * (256 - x) + c(1, 0) * x, c(0, 1) * (256 - x) + c(1, 1) * x);
    (a * (256 - y) + b * y) >> 16
}

/// Leaf and needle colour of a living seedling (one leaf, `measured-optics.md`).
fn green(s: &Shed) -> Rgb {
    match s.symbol {
        "POTR5" => [0.050, 0.074, 0.033],
        "QUGA" => [0.068, 0.097, 0.044],
        "ACGR3" => [0.069, 0.098, 0.035],
        "ACNE2" => [0.080, 0.110, 0.040],
        _ if s.form == Form::Needle => [0.065, 0.088, 0.033],
        _ => [0.080, 0.103, 0.056],
    }
}

/// Large-end diameter (m) and length (m) of a log drawn from a forest type's logs.
pub fn log_size(l: &Load, h: [u32; 4]) -> (f32, f32) {
    let n: f32 = l.logs.iter().sum();
    let mut u = r01(h[0]) * n;
    let k = l.logs.iter().position(|&w| { u -= w; u < 0.0 }).unwrap_or(1);
    let (a, b) = CLASS_CM[k];
    // thin ones are commoner within a class too
    let d = a * (b / a).powf(r01(h[1]));
    let (q, t) = ((r01(h[2]) * 4.0) as usize, (r01(h[2]) * 4.0).fract());
    // steeper than linear in the last quarter, where a few whole trees lie
    let t = if q == 3 { t * t * t } else { t };
    (d * 0.01, LENGTH_M[k][q] + (LENGTH_M[k][q + 1] - LENGTH_M[k][q]) * t)
}

pub struct Scene<'a> {
    pub field: &'a Field,
    pub plants: &'a [Plant],
    pub ground: &'a dyn Ground,
    pub day: u32,
    pub leaf_off: bool,
    /// Lay logs, stumps and branches; false when the deadwood layer draws them.
    pub wood: bool,
}

/// Everything within its reach of an anchor (finest-unit address on the field's face).
pub fn place<'a>(sc: &'a Scene<'a>, i0: u64, j0: u64) -> (OffsetAnchor, Vec<Item>) {
    let face = sc.field.face;
    let h_ref = sc.ground.height(face, i0, j0).unwrap_or(0.0);
    let off = OffsetAnchor::enu(face, i0, j0, h_ref);
    let u2l = unit_to_local(&off);
    let ctx = Ctx { sc, bins: Bins::new(sc.plants), dirs: dirs(), u2l, h_ref, i0: i0 as i64, j0: j0 as i64, unit: u2l.determinant().abs().sqrt() };
    let mut items = Vec::new();
    type Make<'a> = fn(&Ctx<'a>, &Class, Slot) -> Vec<Item>;
    let kinds: [(&Class, Make<'a>); 8] = [
        // wood first: the loop below skips it without `wood`
        (&LOG, Ctx::log),
        (&STUMP, Ctx::stump),
        (&BRANCH, Ctx::branch),
        (&SEEDLING, Ctx::seedling),
        (&CONE, Ctx::cone),
        (&STONE, Ctx::stone),
        (&MOUND, Ctx::mound),
        (&MUSHROOM, Ctx::mushroom),
    ];
    for (c, f) in kinds.into_iter().skip(if sc.wood { 0 } else { 3 }) {
        let half = (c.reach_m / (ctx.unit * (1u64 << c.shift) as f64)).ceil() as i64 + 1;
        let (bi, bj) = (ctx.i0 >> c.shift, ctx.j0 >> c.shift);
        items.par_extend((-half..=half).into_par_iter().flat_map_iter(|y| {
            let ctx = &ctx;
            (-half..=half).flat_map(move |x| {
                (0..c.slots).flat_map(move |k| {
                    let (ci, cj) = (bi + x, bj + y);
                    let h = pcg4d([ci as u32, cj as u32, c.salt + k, face as u32]);
                    let m = (1i64 << c.shift) - 1;
                    let s = Slot { i: (ci << c.shift) + (h[1] as i64 & m), j: (cj << c.shift) + (h[2] as i64 & m), h, m2: unit_m2(face, ci << c.shift, cj << c.shift) * (1u64 << (2 * c.shift)) as f64 / c.slots as f64 };
                    f(ctx, c, s)
                })
            })
        }));
    }
    (off, items)
}

struct Ctx<'a> {
    sc: &'a Scene<'a>,
    bins: Bins,
    dirs: [[i64; 2]; 64],
    u2l: DMat2,
    h_ref: f64,
    i0: i64,
    j0: i64,
    /// Metres per finest unit.
    unit: f64,
}

/// One candidate: address, hash and the ground it speaks for.
#[derive(Clone, Copy)]
struct Slot {
    i: i64,
    j: i64,
    h: [u32; 4],
    m2: f64,
}

impl Slot {
    /// There, for `rate` objects per square metre at drive [`MEAN_COVER`]?
    fn there(&self, rate: f32, drive: u32) -> bool {
        let t24 = libm::rint(rate as f64 * self.m2 * 16_777_216.0) as u64 * drive as u64 / MEAN_COVER as u64;
        ((self.h[0] >> 8) as u64) < t24
    }
    fn more(&self, k: u32) -> [u32; 4] {
        pcg4d([self.h[3], self.h[0], self.h[1] ^ self.h[2], k])
    }
}

impl Ctx<'_> {
    fn at(&self, i: i64, j: i64) -> Option<DVec3> {
        let (face, i64, j64) = (self.sc.field.face, i as u64, j as u64);
        let h = self.sc.ground.height(face, i64, j64)?;
        if self.sc.ground.wet(face, i64, j64, h) {
            return None;
        }
        let z = h - self.h_ref;
        Some((self.u2l * DVec2::new((i - self.i0) as f64, (j - self.j0) as f64)).extend(z))
    }
    fn drive(&self, s: &Slot) -> u32 {
        self.sc.field.stand(s.i, s.j)
    }
    fn parent(&self, s: &Slot) -> Option<(&Shed, &Plant)> {
        let p = self.bins.parent(s.i, s.j, self.more_pick(s))?;
        Some((&SHEDS[p.shed as usize], p))
    }
    fn more_pick(&self, s: &Slot) -> u32 {
        s.more(9)[0] >> 4
    }
    /// Metres to whole finest units.
    fn units(&self, m: f32) -> i64 {
        // a fixed scale: the unit is within 20% of it everywhere, and it must not vary by window
        libm::rint(m as f64 * 458.0) as i64
    }
    #[allow(clippy::too_many_arguments)]
    fn item(&self, c: &Class, shape: Shape, pos: Vec3, len: f32, axis: Vec3, r: [f32; 2], rgb: Rgb, h: u32, decay: f32) -> Item {
        let bare = (self.sc.leaf_off && shape == Shape::Sprout) as u32;
        Item {
            pos: pos.extend(len).to_array(),
            axis: axis.extend(r[0]).to_array(),
            rgb: [rgb[0], rgb[1], rgb[2], r[1]],
            info: [shape as u32 * VARIANTS as u32 + h % VARIANTS as u32, h, (decay * 255.0) as u32 | bare << 8, c.reach_m as u32],
        }
    }
    /// A piece of wood lying between two points of the ground, clear of the standing stems.
    #[allow(clippy::too_many_arguments)]
    fn lying(&self, c: &Class, s: &Slot, shape: impl Fn(f32) -> Shape, (d, len): (f32, f32), taper: f32, rgb: Rgb, decay: f32, lean: bool) -> Option<Item> {
        let g = s.more(1);
        let (half, r) = (self.units(len) / 2, self.units(d) / 2);
        // Wind fells neighbours the same way: half of the wood follows its 71 m block.
        let block = pcg4d([(s.i >> 15) as u32, (s.j >> 15) as u32, 0x77696e, 0])[0];
        // a trunk in the way turns it; long ones need several goes in a close stand
        for t in 0..8 {
            let g = if t == 0 { g } else { s.more(20 + t) };
            let k = if lean && g[0] & 1 == 0 { block.wrapping_add((g[1] >> 8) % 9).wrapping_sub(4) } else { g[1] >> 8 } as usize % 64;
            let e = self.dirs[k].map(|v| v * half / 1024);
            let (a, b) = ([s.i - e[0], s.j - e[1]], [s.i + e[0], s.j + e[1]]);
            if self.bins.hits(a, b, r + 20) {
                continue;
            }
            let (pa, pm, pb) = (self.at(a[0], a[1])?, self.at(s.i, s.j)?, self.at(b[0], b[1])?);
            // rests on the higher of its ends and its middle; old wood has sunk in
            let up = (pm.z - 0.5 * (pa.z + pb.z)).max(0.0) as f32;
            let sink = d * 0.5 * (0.15 + 1.0 * decay * decay);
            let lift = DVec3::Z * (d * 0.5 - sink + up) as f64;
            // the thin end is not in the air: it lies on its own radius
            let (qa, qb) = (pa + lift, pb + lift - DVec3::Z * (d * 0.5 * (1.0 - taper)) as f64);
            let v = (qb - qa).as_vec3();
            return Some(self.item(c, shape(decay), qa.as_vec3(), v.length(), v.normalize_or(Vec3::X), [d * 0.5, d * 0.5 * taper], rgb, g[2], decay));
        }
        None
    }

    fn log(&self, c: &Class, s: Slot) -> Vec<Item> {
        let Some((shed, _)) = self.parent(&s) else { return Vec::new() };
        let l = &LOADS[shed.load];
        if !s.there(l.logs.iter().sum::<f32>() * 1e-4, self.drive(&s)) {
            return Vec::new();
        }
        let g = s.more(2);
        let mut u = r01(g[3]);
        let class = l.decay.iter().position(|&w| { u -= w; u < 0.0 }).unwrap_or(2);
        let decay = (class as f32 + r01(g[0] ^ 0x5bd1)) / 5.0;
        let shape = |d: f32| if d < 0.4 { Shape::LogSound } else if d < 0.7 { Shape::LogStubbed } else { Shape::LogSunken };
        let size = log_size(l, g);
        self.lying(c, &s, shape, size, SMALL_END.max(0.076 / size.0).min(1.0), shed.bark, decay, true).into_iter().collect()
    }

    fn branch(&self, c: &Class, s: Slot) -> Vec<Item> {
        let Some((shed, _)) = self.parent(&s) else { return Vec::new() };
        if !s.there(LOADS[shed.load].fine_m3[2] * 1e-4 / (BRANCH_M2 * BRANCH_M), self.drive(&s)) {
            return Vec::new();
        }
        let g = s.more(2);
        let d = 0.030 * (2.4f32).powf(r01(g[0]));
        self.lying(c, &s, |_| Shape::Branch, (d, BRANCH_M * (0.5 + r01(g[1]))), 0.55, shed.bark, 0.2 + 0.7 * r01(g[2]), false).into_iter().collect()
    }

    fn stump(&self, c: &Class, s: Slot) -> Vec<Item> {
        let Some((shed, _)) = self.parent(&s) else { return Vec::new() };
        let l = &LOADS[shed.load];
        if !s.there(STUMPS_PER_LOG * 1e-4 * l.logs[2..].iter().sum::<f32>(), self.drive(&s)) {
            return Vec::new();
        }
        let g = s.more(2);
        let r = 0.11 + 0.16 * r01(g[0]) * r01(g[1]);
        if self.bins.hits([s.i, s.j], [s.i, s.j], self.units(r * 1.6)) {
            return Vec::new();
        }
        let decay = 0.3 + 0.65 * r01(g[2]);
        let h = (0.25 + 1.1 * r01(g[3]).powi(2)) * (1.25 - decay);
        self.at(s.i, s.j).map(|p| self.item(c, Shape::Stump, p.as_vec3() - Vec3::Z * 0.06, h + 0.06, Vec3::Z, [r, r], shed.bark, g[1], decay)).into_iter().collect()
    }

    fn cone(&self, c: &Class, s: Slot) -> Vec<Item> {
        let Some((shed, _)) = self.parent(&s) else { return Vec::new() };
        let Some((len, wid)) = shed.cone_mm else { return Vec::new() };
        let near = self.sc.field.texel(0, s.i, s.j)[0] as u32;
        if !s.there(CONES_M2, near) {
            return Vec::new();
        }
        let g = s.more(2);
        let (a, k) = (r01(g[0]) * std::f32::consts::TAU, 0.75 + 0.4 * r01(g[1]));
        let (len, r) = (len * 1e-3 * k, wid * 0.5e-3 * k);
        let Some(p) = self.at(s.i, s.j) else { return Vec::new() };
        let axis = Vec3::new(a.cos(), a.sin(), 0.3 * (r01(g[2]) - 0.5)).normalize();
        // fresh cones are brown, last year's grey: dry needles to old litter
        let t = r01(g[3]);
        let rgb = std::array::from_fn(|n| [0.17, 0.10, 0.055][n] + ([0.13, 0.105, 0.08][n] - [0.17, 0.10, 0.055][n]) * t);
        vec![self.item(c, Shape::Cone, p.as_vec3() + Vec3::Z * (0.8 * r) - axis * (0.5 * len), len, axis, [r, r], rgb, g[1], t)]
    }

    fn seedling(&self, c: &Class, s: Slot) -> Vec<Item> {
        let Some((shed, _)) = self.parent(&s) else { return Vec::new() };
        let l = &LOADS[shed.load];
        // clumped: seedlings follow mineral soil and rotten wood, suckers their mother's roots
        let clump = 32 + noise8(s.i, s.j, 11, 0x73) * 3 / 2;
        if !s.there(l.seedlings * 1e-4, self.drive(&s) * clump / 223) {
            return Vec::new();
        }
        let g = s.more(2);
        let conifer = r01(g[0]) < l.seedling_conifer;
        // a child of its parent, else the usual invader: subalpine fir under aspen, maple under fir
        let kind = match (conifer, shed.form == Form::Needle) {
            (true, true) | (false, false) => shed,
            (true, false) => &SHEDS[shed_of("ABLA").unwrap() as usize],
            (false, true) => &SHEDS[shed_of(if shed.load == SPRUCE_FIR || shed.load == LODGEPOLE { "POTR5" } else { "QUGA" }).unwrap() as usize],
        };
        let Some(p) = self.at(s.i, s.j) else { return Vec::new() };
        // many small, few tall
        let u = r01(g[1]);
        let (shape, h, r) = if conifer { let h = 0.15 + 1.25 * u * u * u; (Shape::Sapling, h, 0.38 * h + 0.03) } else { let h = 0.30 + 1.1 * u * u; (Shape::Sprout, h, 0.30 * h + 0.03) };
        if self.bins.hits([s.i, s.j], [s.i, s.j], 40) {
            return Vec::new();
        }
        let lean = Vec3::new(r01(g[2]) - 0.5, r01(g[3]) - 0.5, 4.0).normalize();
        let tone = 0.8 + 0.4 * r01(g[2] ^ g[1]);
        vec![self.item(c, shape, p.as_vec3() - Vec3::Z * 0.01, h, lean, [r, r], green(kind).map(|v| v * tone), g[3], 0.0)]
    }

    /// Up-pointing normal of the ground from three heights 0.5 m apart.
    fn normal(&self, s: &Slot) -> Option<(DVec3, Vec3)> {
        let p = self.at(s.i, s.j)?;
        let (a, b) = (self.at(s.i + 230, s.j)?, self.at(s.i, s.j + 230)?);
        let n = (a - p).cross(b - p);
        Some((p, (if n.z < 0.0 { -n } else { n }).as_vec3().normalize_or(Vec3::Z)))
    }

    fn stone(&self, c: &Class, s: Slot) -> Vec<Item> {
        // open ground has its own stones (soil lane)
        if self.sc.field.closure(s.i, s.j) < 64 || !s.there(STONES_M2, noise8(s.i, s.j, 13, 0x73746e)) {
            return Vec::new();
        }
        let g = s.more(2);
        let Some((p, n)) = self.normal(&s) else { return Vec::new() };
        let r = 0.05 + 0.13 * r01(g[0]).powi(3);
        // granite to quartzite cobbles, weathered and dusty: rock_granite and rock_quartzite_grey x 0.7
        let t = r01(g[1]);
        let rgb = std::array::from_fn(|k| [0.165, 0.157, 0.141][k] + ([0.264, 0.231, 0.197][k] - [0.165, 0.157, 0.141][k]) * t);
        vec![self.item(c, Shape::Stone, p.as_vec3(), r * (0.5 + 0.5 * r01(g[2])), n, [r, r], rgb, g[3], 0.5)]
    }

    fn mound(&self, c: &Class, s: Slot) -> Vec<Item> {
        let Some((shed, _)) = self.parent(&s) else { return Vec::new() };
        if shed.load != ASPEN || noise8(s.i, s.j, 14, 0x676f70) < 140 || !s.there(MOUNDS_M2 / COLONY_SHARE, self.drive(&s)) {
            return Vec::new();
        }
        let g = s.more(2);
        let Some((p, n)) = self.normal(&s) else { return Vec::new() };
        let k = 0.75 + 0.5 * r01(g[0]);
        if self.bins.hits([s.i, s.j], [s.i, s.j], self.units(0.25)) {
            return Vec::new();
        }
        // dry crumbs over moist: mountain soil, dry 0.089 / 0.059 / 0.036, paler with age
        let t = 1.0 + 0.5 * r01(g[1]);
        vec![self.item(c, Shape::Mound, p.as_vec3() - n * 0.01, 0.09 * k, n, [0.21 * k, 0.21 * k], [0.089 * t, 0.059 * t, 0.036 * t], g[2], r01(g[1]))]
    }

    fn mushroom(&self, c: &Class, s: Slot) -> Vec<Item> {
        if !(190..=290).contains(&self.sc.day) || !s.there(GROUPS_M2, self.sc.field.closure(s.i, s.j) as u32) {
            return Vec::new();
        }
        let g = s.more(2);
        let tones: [Rgb; 3] = [[0.32, 0.20, 0.09], [0.42, 0.33, 0.22], [0.20, 0.10, 0.05]];
        (0..1 + g[0] % 5)
            .filter_map(|k| {
                let q = s.more(40 + k);
                let (i, j) = (s.i + (q[0] % 120) as i64 - 60, s.j + (q[1] % 120) as i64 - 60);
                let p = self.at(i, j)?;
                let h = 0.03 + 0.07 * r01(q[2]);
                let lean = Vec3::new(r01(q[3]) - 0.5, r01(q[2] ^ q[3]) - 0.5, 2.5).normalize();
                Some(self.item(c, Shape::Mushroom, p.as_vec3() - Vec3::Z * 0.005, h, lean, [h * 0.55; 2], tones[(g[1] % 3) as usize], q[3], 0.0))
            })
            .collect()
    }
}
