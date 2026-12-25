//! Ferns of the Wasatch: bracken (Pteridium aquilinum) as a level canopy of single fronds, and the
//! rock ferns (brittle bladderfern, two cliff ferns, Brewer's cliffbrake) as tufts in cracks.
//! Every number and its source: docs/research/species/ferns.md.
//!
//! What exists, how many and which kind come from integer hashes only. A frond is one recursive
//! function: an axis carries pairs of axes, each a smaller copy of the outline, down to the leaflet.
//! Cut the recursion at any level and the leaf area stays the same, so far fronds match near ones.

use super::spec::*;

/// Bracken: one plant is 2 fronds, neighbours on a runner. The canopy is level: draw it with a
/// size spread of about 0.92 to 1.08, not the 0.50 to 1.42 of the flowers.
pub const PTAQ: Species = Species {
    code: "PTAQ",
    name: "western bracken",
    form: Form::Fern,
    stem_m: 0.82,
    stems: 0,
    leaves: 2,
    leaf_m: [0.55, 0.66],
    head_m: 0.52,
    parts: 9,
    density: 5.0,
    drift_share: 0.03,
    elev: [1400., 1700., 2450., 2600.],
    habitat: [0.0, 0.35, 0.30, 1.0, 0.15, 0.0],
    // days with green fronds, for the engine's rule (later uphill); see `cured_q16` for autumn
    bloom: [122., 148., 252., 274.],
    rgbt: [LEAF_GREEN, LEAF_GREEN, LEAF_GREEN, [0.150, 0.170, 0.060, 0.15], [0.210, 0.115, 0.050, 0.30]],
};
pub const PTAQ_EXTRA: Extra = Extra {
    leafy: [122., 148., 252., 274.],
    height_range_m: [0.50, 1.20],
    leaf_range_m: [0.35, 0.98],
    crown_r_m: 0.62,
    open_per_stem: 0,
    // where a patch stands: 10 fronds per m^2 and 56 % cover; patches fill 3 % of aspen ground
    stands: &[("Aspen", 5.0, 0.56), ("Gambel Oak", 3.0, 0.39), ("Subalpine Meadow", 4.0, 0.49)],
};

/// Brittle bladderfern: shaded, damp cracks and boulder feet.
pub const CYFR2: Species = Species {
    code: "CYFR2",
    name: "brittle bladderfern",
    form: Form::Fern,
    stem_m: 0.21,
    stems: 0,
    leaves: 8,
    leaf_m: [0.13, 0.055],
    head_m: 0.085,
    parts: 11,
    density: 1.5,
    drift_share: 0.04,
    elev: [1600., 1900., 3050., 3150.],
    habitat: [0.0, 0.10, 0.10, 0.35, 1.0, 0.35],
    bloom: [118., 140., 225., 250.],
    rgbt: [THIN_GREEN, THIN_GREEN, THIN_GREEN, [0.130, 0.160, 0.055, 0.25], [0.227, 0.157, 0.096, 0.30]],
};
pub const CYFR2_EXTRA: Extra = Extra {
    leafy: [118., 140., 225., 250.],
    height_range_m: [0.06, 0.32],
    leaf_range_m: [0.06, 0.20],
    crown_r_m: 0.23,
    open_per_stem: 0,
    stands: &[("Spruce-Fir", 0.06, 0.003), ("Aspen", 0.02, 0.001)],
};

// One-leaf reflectance: no fern spectrum was found; inside the measured broadleaf range
// (measured-optics.md: maple 0.069/0.098/0.035, box elder 0.080/0.110/0.040).
const LEAF_GREEN: [f32; 4] = [0.074, 0.104, 0.038, 0.95];
const THIN_GREEN: [f32; 4] = [0.080, 0.112, 0.040, 1.10];
/// Fronds that have turned, then dead ones (estimates; docs/research/species/ferns.md).
pub const TURNED: [f32; 3] = [0.360, 0.225, 0.055];
pub const DEAD: [f32; 3] = [0.210, 0.115, 0.050];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fern {
    Bracken,
    /// Cystopteris fragilis
    Bladder,
    /// Woodsia (Physematium) scopulina: high country
    RockyCliff,
    /// Woodsia (Physematium) oregana: foothills
    OregonCliff,
    /// Pellaea breweri: limestone
    Cliffbrake,
}
pub const ROCK_FERNS: [Fern; 4] = [Fern::Bladder, Fern::RockyCliff, Fern::OregonCliff, Fern::Cliffbrake];

/// Shape of a kind of frond. Lengths in mm.
pub struct Build {
    /// Fronds per plant and pairs of pinnae: lowest count, then the sizes of two dice added to it.
    fronds: [u32; 3],
    pairs: [u32; 3],
    /// Blade length and stalk as a share of the blade (percent), smallest and largest.
    blade_mm: [u32; 2],
    stalk_pct: [u32; 2],
    /// Longest pinna over blade length.
    pinna: f32,
    /// Each internode of the rachis over the one below it.
    step: f32,
    /// Where the frond is widest (0 base, 1 tip), and the power its outline falls with.
    widest: f32,
    taper: f32,
    /// Pinna angle to the rachis (rad) at the base and at the tip.
    angle: [f32; 2],
    /// Per level below the frond: pairs, longest child over parent, power of the outline.
    sub: [(u32, f32, f32); 2],
    /// Width over length of the last leaflet.
    leaflet_w: f32,
}

pub const fn build_of(f: Fern) -> Build {
    match f {
        Fern::Bracken => Build {
            fronds: [1, 1, 1],
            pairs: [6, 4, 5],
            blade_mm: [350, 750],
            stalk_pct: [60, 140],
            pinna: 0.70,
            step: 0.72,
            widest: 0.0,
            taper: 0.58,
            angle: [1.13, 0.87],
            sub: [(14, 0.34, 0.80), (8, 0.155, 0.60)],
            leaflet_w: 0.75,
        },
        Fern::Bladder => Build {
            fronds: [4, 5, 5],
            pairs: [7, 5, 5],
            blade_mm: [60, 200],
            stalk_pct: [50, 100],
            pinna: 0.24,
            step: 0.87,
            widest: 0.22,
            taper: 0.85,
            angle: [1.45, 1.05],
            sub: [(6, 0.42, 0.75), (3, 0.40, 0.60)],
            leaflet_w: 0.62,
        },
        Fern::RockyCliff => Build {
            fronds: [10, 9, 9],
            pairs: [9, 9, 9],
            blade_mm: [130, 235],
            stalk_pct: [40, 70],
            pinna: 0.15,
            step: 0.91,
            widest: 0.38,
            taper: 0.80,
            angle: [1.40, 1.05],
            sub: [(8, 0.36, 0.70), (3, 0.40, 0.60)],
            leaflet_w: 0.70,
        },
        Fern::OregonCliff => Build {
            fronds: [6, 7, 7],
            pairs: [6, 5, 6],
            blade_mm: [36, 138],
            stalk_pct: [40, 80],
            pinna: 0.15,
            step: 0.89,
            widest: 0.35,
            taper: 0.80,
            angle: [1.40, 1.05],
            sub: [(6, 0.36, 0.70), (3, 0.40, 0.60)],
            leaflet_w: 0.70,
        },
        Fern::Cliffbrake => Build {
            fronds: [6, 8, 8],
            pairs: [6, 3, 4],
            blade_mm: [50, 138],
            stalk_pct: [40, 80],
            pinna: 0.16,
            step: 0.92,
            widest: 0.25,
            taper: 0.55,
            angle: [1.35, 1.00],
            // a mitten: two lobes and a long tip
            sub: [(1, 0.62, 0.50), (0, 0.0, 1.0)],
            leaflet_w: 0.42,
        },
    }
}

/// One frond: discrete counts, then sizes (m) and angles (rad).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frond {
    pub kind: Fern,
    pub pairs: u32,
    pub blade_m: f32,
    pub stalk_m: f32,
    /// Foot in the plant's frame (m), compass direction, rise of the blade at its base.
    pub foot: [f32; 2],
    pub azimuth: f32,
    pub rise: f32,
    /// 0..65535: which fronds turn first in autumn (`turned`).
    pub turn: u32,
}

/// The blade bows over by this much from base to tip (rad).
pub const DROOP: f32 = 0.61;
/// Pinna tips hang this much below the blade (rad).
const HANG: f32 = 0.24;

fn between(r: [u32; 2], h: u32) -> u32 {
    r[0] + (h >> 8) % (r[1] - r[0] + 1)
}
/// Middle values are likelier than the ends: the mean of two draws.
fn middling(r: [u32; 2], h: u32) -> u32 {
    (between(r, h) + between(r, h.wrapping_mul(0x9e37_79b1))) / 2
}
fn dice(r: [u32; 3], h: u32) -> u32 {
    r[0] + (h >> 4) % r[1] + (h >> 18) % r[2]
}
fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// Height a blade of 1 m gains when it leaves the stalk at `rise` and bows over by [`DROOP`].
fn lift(rise: f32) -> f32 {
    ((rise - DROOP).cos() - rise.cos()) / DROOP
}

/// Frond `n` of a plant. `canopy_mm`: height of the bracken canopy here (`bracken_at`), 0 for others.
pub fn frond(kind: Fern, addr: [u32; 3], n: u32, seed: u32, canopy_mm: u32) -> Frond {
    let b = build_of(kind);
    let h = pcg4d([addr[0], addr[1], addr[2] ^ (n << 24), seed ^ (0x6665_7200 + kind as u32)]);
    let g = pcg4d([h[0], h[1], h[2], h[3] ^ 0x51]);
    let blade_m = middling(b.blade_mm, h[1]) as f32 * 0.001;
    if kind == Fern::Bracken {
        // the runners hold their fronds at one level: the stalk makes up what the blade lacks
        let rise = 0.75 + 0.35 * unit(g[0]);
        let top = canopy_mm as f32 * 0.001 * (0.92 + 0.16 * unit(g[1]));
        let stalk_m = (top - blade_m * lift(rise)).clamp(0.29, 0.91);
        // neighbours on a runner stand 0.2 to 0.35 m apart, one on each side of the plant's address
        let (s, c) = (unit(pcg4d([addr[0], addr[1], addr[2], seed ^ 0x72])[0]) * std::f32::consts::TAU).sin_cos();
        let d = (0.10 + 0.075 * unit(g[2])) * if n & 1 == 0 { 1.0 } else { -1.0 };
        return Frond { kind, pairs: dice(b.pairs, h[0]), blade_m, stalk_m, foot: [c * d, s * d], azimuth: unit(h[2]) * std::f32::consts::TAU, rise, turn: g[3] >> 16 };
    }
    let stalk_m = blade_m * between(b.stalk_pct, h[2]) as f32 * 0.01;
    // a tuft: fronds spiral out of one crown, the outer ones lower
    let k = n as f32 + 0.5;
    let rise = 0.60 + 0.60 * unit(g[0]);
    Frond { kind, pairs: dice(b.pairs, h[0]), blade_m, stalk_m, foot: [0.0; 2], azimuth: k * 2.399_963 + 0.5 * unit(g[1]), rise, turn: g[3] >> 16 }
}

/// Fronds of the plant at an address.
pub fn fronds(kind: Fern, addr: [u32; 3], seed: u32) -> u32 {
    if kind == Fern::Bracken {
        return PTAQ.leaves;
    }
    dice(build_of(kind).fronds, pcg4d([addr[0], addr[1], addr[2], seed ^ (0x6372_0000 + kind as u32)])[0])
}

/// Height of the top of a frond above its foot (m).
pub fn top(f: &Frond) -> f32 {
    let stalk = if f.kind == Fern::Bracken { f.stalk_m } else { f.stalk_m * f.rise.sin() };
    stalk + f.blade_m * lift(f.rise)
}

pub fn herb(kind: Fern, addr: [u32; 3], seed: u32, canopy_mm: u32) -> Herb {
    let leaves = fronds(kind, addr, seed);
    let (mut height_m, mut crown_r_m, mut parts) = (0f32, 0f32, 0);
    for n in 0..leaves {
        let f = frond(kind, addr, n, seed, canopy_mm);
        height_m = height_m.max(top(&f));
        let out = (f.rise.sin() - (f.rise - DROOP).sin()) / DROOP;
        let stalk = if kind == Fern::Bracken { 0.0 } else { f.stalk_m * f.rise.cos() };
        crown_r_m = crown_r_m.max(f.foot[0].hypot(f.foot[1]) + stalk + f.blade_m * out);
        parts += f.pairs;
    }
    Herb { stems: 0, leaves, parts: parts / leaves, height_m, crown_r_m }
}

/// Outline of a frond: length of the pinna at `v` (0 base, 1 tip) over the longest.
pub fn pinna(kind: Fern, v: f32) -> f32 {
    let b = build_of(kind);
    if v < b.widest {
        return 0.72 + 0.28 * v / b.widest;
    }
    ((1.0 - v) / (1.0 - b.widest)).max(0.0).powf(b.taper)
}

/// Where pair `k` of `n` leaves the rachis: internodes shrink by `step` toward the tip.
pub fn node(k: u32, n: u32, step: f32) -> f32 {
    (1.0 - step.powi(k as i32)) / (1.0 - step.powi(n as i32 + 1))
}

/// A leaflet or, cut early, a whole pinna or pinnule as one blade of the same area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaflet {
    pub base: [f32; 3],
    /// Unit vectors along and across; the upper face is `across x along`.
    pub along: [f32; 3],
    pub across: [f32; 3],
    pub len: f32,
    pub half_w: f32,
}
/// Area of a leaflet over (length x full width): parallel sides and a round tip.
pub const FILL: f32 = 0.72;

type V = [f32; 3];
fn mix(a: V, x: f32, b: V, y: f32) -> V {
    [a[0] * x + b[0] * y, a[1] * x + b[1] * y, a[2] * x + b[2] * y]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// Leaf area of an axis of length 1 at `level` (1 pinna, 2 pinnule, 3 leaflet).
fn unit_area(b: &Build, level: usize) -> f32 {
    if level >= 3 || b.sub[level - 1].0 == 0 {
        return FILL * b.leaflet_w;
    }
    let (n, ratio, p) = b.sub[level - 1];
    let pairs: f32 = (0..n).map(|k| (ratio * (1.0 - child_at(k, n)).powf(p)).powi(2)).sum();
    2.0 * pairs * unit_area(b, level + 1) + tip_area(n)
}
fn child_at(k: u32, n: u32) -> f32 {
    (k as f32 + 0.35) / (n as f32 + 0.5)
}
/// The undivided tip of an axis.
fn tip_area(n: u32) -> f32 {
    let l = tip_len(n);
    FILL * l * l * 0.5
}
fn tip_len(n: u32) -> f32 {
    1.0 - child_at(n - 1, n)
}

/// Leaf area of a frond (m^2, one side).
pub fn leaf_area(f: &Frond) -> f32 {
    let b = build_of(f.kind);
    let a = unit_area(&b, 1);
    let pairs: f32 = (0..f.pairs).map(|k| (b.pinna * pinna(f.kind, node(k, f.pairs, b.step))).powi(2)).sum();
    let l = 1.0 - node(f.pairs - 1, f.pairs, b.step);
    f.blade_m * f.blade_m * (2.0 * pairs * a + FILL * l * l * 0.5)
}

#[allow(clippy::too_many_arguments)]
fn axis(b: &Build, o: V, t: V, s: V, len: f32, level: usize, cut: usize, out: &mut Vec<Leaflet>) {
    let n = if level >= 3 { 0 } else { b.sub[level - 1].0 };
    if level == cut || n == 0 {
        out.push(Leaflet { base: o, along: t, across: s, len, half_w: unit_area(b, level) * len / (2.0 * FILL) });
        return;
    }
    let (_, ratio, p) = b.sub[level - 1];
    for k in 0..n {
        let v = child_at(k, n);
        for side in [1.0, -1.0] {
            // children stand nearly square to the axis and lean a little to its tip
            let (sn, cs) = 1.40f32.sin_cos();
            axis(b, mix(o, 1.0, t, v * len), mix(t, cs, s, side * sn), mix(s, cs, t, -side * sn), len * ratio * (1.0 - v).powf(p), level + 1, cut, out);
        }
    }
    let l = tip_len(n) * len;
    out.push(Leaflet { base: mix(o, 1.0, t, len - l), along: t, across: s, len: l, half_w: l * 0.25 });
}

/// The leaflets of a frond in the plant's frame (m, z up, foot of the plant at the origin).
/// `cut` 1: a pinna is one blade; 2: a pinnule is; 3: every lobe is there. Same area at each.
pub fn leaflets(f: &Frond, cut: usize) -> Vec<Leaflet> {
    let b = build_of(f.kind);
    let (sa, ca) = f.azimuth.sin_cos();
    let out_dir = [ca, sa, 0.0];
    let side = [-sa, ca, 0.0];
    let foot = [f.foot[0], f.foot[1], 0.0];
    let stalk_top = if f.kind == Fern::Bracken { mix(foot, 1.0, [0.0, 0.0, 1.0], f.stalk_m) } else { mix(foot, 1.0, mix(out_dir, f.rise.cos(), [0.0, 0.0, 1.0], f.rise.sin()), f.stalk_m) };
    // the rachis bows over: position and direction at v in closed form
    let at = |v: f32| {
        let e = f.rise - DROOP * v;
        let (x, z) = ((f.rise.sin() - e.sin()) / DROOP, (e.cos() - f.rise.cos()) / DROOP);
        (mix(stalk_top, 1.0, mix(out_dir, x, [0.0, 0.0, 1.0], z), f.blade_m), mix(out_dir, e.cos(), [0.0, 0.0, 1.0], e.sin()))
    };
    let mut out = Vec::new();
    for k in 0..f.pairs {
        let v = node(k, f.pairs, b.step);
        let (o, t) = at(v);
        let up = cross(t, side);
        let ang = b.angle[0] + (b.angle[1] - b.angle[0]) * v;
        for sgn in [1.0, -1.0] {
            let flat = mix(t, ang.cos(), side, sgn * ang.sin());
            let dir = mix(flat, HANG.cos(), up, -HANG.sin());
            let across = mix(side, ang.cos(), t, -sgn * ang.sin());
            axis(&b, o, dir, across, f.blade_m * b.pinna * pinna(f.kind, v), 1, cut, &mut out);
        }
    }
    let v = node(f.pairs - 1, f.pairs, b.step);
    let (o, t) = at(v);
    let l = (1.0 - v) * f.blade_m;
    out.push(Leaflet { base: o, along: t, across: side, len: l, half_w: l * 0.25 });
    out
}

/// Mean leaf area of one bracken frond (m^2): Baer et al. 2020, shade fronds.
pub const BRACKEN_FROND_M2: f32 = 0.126;
/// Share of a leaf that shades the ground, of this form as drawn (Pitman 2000 measured 0.6 for light).
const EXTINCTION: f32 = 0.66;

/// A pinna drawn as one blade (cut 1) has no gaps between its pinnules: at the same area it hides more
/// ground. Times this width the cover stays what cut 2 shows.
pub const PINNA_BLADE_WIDTH: f32 = 0.88;
/// Canopy cover seen from straight above for bracken plants (2 fronds each) per m^2.
pub fn cover(plants_per_m2: f32) -> f32 {
    1.0 - (-EXTINCTION * BRACKEN_FROND_M2 * PTAQ.leaves as f32 * plants_per_m2).exp()
}
/// Cover of rock fern tufts, from the mean leaf area of a tuft.
pub fn rock_cover(plants_per_m2: f32, tuft_leaf_m2: f32) -> f32 {
    1.0 - (-EXTINCTION * tuft_leaf_m2 * plants_per_m2).exp()
}

/// Share (0..65536) of the bracken fronds that have turned on a day of the year. Autumn comes DOWN
/// the mountain (about 2.1 days earlier per 100 m up), spring goes up. Integers: it decides fronds.
pub fn cured_q16(doy: i32, elev_m: i32) -> u32 {
    let past_half = (doy as i64 - 280) * 1000 + (elev_m as i64 - 2300) * 21; // thousandths of a day
    let t = (past_half * 4096 / 44_000 + 2048).clamp(0, 4096);
    ((t * t * (12_288 - 2 * t)) >> 20) as u32
}
/// Has this frond turned? 0 green, 1 golden (its first 10 days or so), 2 dead brown.
pub fn turned(f: &Frond, doy: i32, elev_m: i32) -> u32 {
    let is = |d: i32| (cured_q16(d, elev_m) > f.turn) as u32;
    is(doy) + is(doy - 10)
}

/// Mean one-leaf reflectance of bracken fronds, for far views.
pub fn mean_reflectance(doy: i32, elev_m: i32) -> [f32; 3] {
    let share = |d: i32| cured_q16(d, elev_m) as f32 / 65_536.0;
    let (a, d) = (share(doy), share(doy - 10));
    std::array::from_fn(|k| LEAF_GREEN[k] * (1.0 - a) + TURNED[k] * (a - d) + DEAD[k] * d)
}

// ---- where bracken stands ----

/// Finest units per metre, nominal (2^15 units are about 71 m).
pub const UNITS_PER_M: i64 = 461;
/// One patch at most per cell of 2^15 units (71 m), in one of four stands of 2^17 (286 m).
const PATCH_SHIFT: u32 = 15;
const STAND_SHIFT: u32 = 17;
const STAND_IN_16: u32 = 4;
const PATCH_IN_16: u32 = 11;

/// Bracken at a finest-unit address: canopy height, and how far inside the patch (0 rim, 255 heart).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Canopy {
    pub height_mm: u32,
    pub inside: u32,
    /// Fronds per m^2 x 256 here.
    pub fronds_q8: u32,
}

/// The patch of a cell: discs (x, y, radius) in finest units, first the old heart, then the runners'
/// fronts, and the height of the mature canopy (mm).
pub fn patch(face: u32, ci: i64, cj: i64, seed: u32) -> Option<([[i64; 3]; 6], u32)> {
    let up = STAND_SHIFT - PATCH_SHIFT;
    let s = pcg4d([(ci >> up) as u32, (cj >> up) as u32, face, seed ^ 0x5354]);
    let h = pcg4d([ci as u32, cj as u32, face, seed ^ 0x5041]);
    if (s[0] >> 28) >= STAND_IN_16 || (h[0] >> 28) >= PATCH_IN_16 {
        return None;
    }
    let size = 1i64 << PATCH_SHIFT;
    let (x, y) = (ci * size + (h[1] as i64 & (size - 1)), cj * size + (h[2] as i64 & (size - 1)));
    // heart radius 7 to 21 m
    let r = UNITS_PER_M * middling([70, 210], h[3]) as i64 / 10;
    let mut d = [[x, y, r]; 6];
    for (k, d) in d.iter_mut().enumerate().skip(1) {
        let g = pcg4d([h[1], h[2], h[3], k as u32]);
        // fronts: 0.35 to 0.7 of the heart's radius, their middles near its rim
        let off = |v: u32| (v >> 16) as i64 * 2 * r / 65536 - r;
        *d = [x + off(g[0]), y + off(g[1]), r * (90 + (g[2] >> 24) as i64 * 90 / 256) / 256];
    }
    Some((d, 650 + (s[1] >> 8) % 351))
}

/// Integers only: the same answer on every machine.
pub fn bracken_at(face: u32, i: i64, j: i64, seed: u32) -> Option<Canopy> {
    let mut best: Option<(i64, u32)> = None;
    for dj in -1..=1 {
        for di in -1..=1 {
            let Some((discs, h)) = patch(face, (i >> PATCH_SHIFT) + di, (j >> PATCH_SHIFT) + dj, seed) else { continue };
            for [x, y, r] in discs {
                let depth = r * r - (i - x) * (i - x) - (j - y) * (j - y);
                if depth > 0 {
                    // metres-like distance from the rim, full height 5 m in
                    let q = (depth / (2 * r) * 255 / (5 * UNITS_PER_M)).min(255);
                    if best.is_none_or(|b| q > b.0) {
                        best = Some((q, h));
                    }
                }
            }
        }
    }
    // the rim is 0.6 as high as the heart, and thinner
    best.map(|(q, h)| Canopy { height_mm: h * (154 + 102 * q as u32 / 255) / 256, inside: q as u32, fronds_q8: 1536 + 1280 * q as u32 / 255 })
}

/// Is there a bracken plant (2 fronds) in this cell of 128 x 128 finest units? `cell_mm2`: ground
/// area of the cell (take it from the block's own address), an integer like all the rest.
pub fn bracken_plant(face: u32, ci: i64, cj: i64, cell_mm2: u32, seed: u32) -> Option<Canopy> {
    let c = bracken_at(face, ci * 128 + 64, cj * 128 + 64, seed)?;
    let h = pcg4d([ci as u32, cj as u32, face, seed ^ 0x504c])[0];
    // probability = fronds / 2 per m^2 x area
    let p = (c.fronds_q8 as u64 * cell_mm2 as u64) * (1 << 15) / 256 / 1_000_000;
    ((h >> 16) as u64 <= p).then_some(c)
}

// ---- where rock ferns stand ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rock {
    Granite = 0,
    Quartzite = 1,
    /// Limestone and dolomite.
    Carbonate = 2,
    /// Shale, tillite, sandstone, volcanic.
    Other = 3,
}

/// Tufts per 100 m of damp crack at the best site (an estimate: no survey gives it).
const PER_100M: [u32; 4] = [60, 25, 25, 45];
/// Weight of 8 per rock kind (specimen labels) and per aspect N, NE, E, SE, S, SW, W, NW
/// (records against the land), species in the order of [`ROCK_FERNS`].
const ON_ROCK: [[u32; 4]; 4] = [[8, 5, 7, 3], [8, 5, 1, 2], [6, 8, 2, 3], [0, 2, 8, 2]];
const ON_ASPECT: [[u32; 8]; 4] = [[8, 4, 2, 1, 0, 1, 2, 4], [6, 6, 6, 6, 5, 5, 5, 6], [6, 5, 4, 5, 6, 6, 5, 5], [4, 8, 4, 3, 1, 1, 1, 4]];
/// Elevation (m): none below, full from, full to, none above.
const ON_ELEV: [[u32; 4]; 4] = [[1600, 1900, 3000, 3150], [2550, 2750, 3250, 3400], [1500, 1600, 2400, 2950], [2100, 2700, 3150, 3300]];

/// The rock fern, if any, in slot `slot` (4 per metre) of a crack. `crack`: hash of the joint's own
/// integer address; `opening_mm`: its width; `octant`: aspect 0 N, 1 NE ... 7 NW, 8 a crack that
/// never sees the sun (roof, chimney, boulder foot).
pub fn on_crack(crack: [u32; 2], slot: u32, rock: Rock, octant: u32, elev_m: u32, opening_mm: u32, seed: u32) -> Option<Fern> {
    // roots need soil: hairlines hold none, wide clefts lose it
    if !(4..=150).contains(&opening_mm) {
        return None;
    }
    let pick = pcg4d([crack[0], crack[1], slot, seed ^ 0x6372])[0] >> 8;
    let mut acc = 0u64;
    for (k, f) in ROCK_FERNS.into_iter().enumerate() {
        let [a, b, c, d] = ON_ELEV[k];
        let e = elev_m.clamp(a, d);
        let up = ((e - a) * 64 / (b - a)).min(64).min((d - e) * 64 / (d - c));
        let asp = if octant >= 8 { 8 } else { ON_ASPECT[k][octant as usize] };
        // 100 m have 400 slots; weights are 8 x 8 x 64
        acc += PER_100M[k] as u64 * ON_ROCK[k][rock as usize] as u64 * asp as u64 * up as u64 * (1 << 24) / (400 * 4096);
        if (pick as u64) < acc {
            return Some(f);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: u32 = 2000;

    fn stats(v: &[f32]) -> (f32, f32, f32) {
        let lo = v.iter().fold(f32::MAX, |a, &b| a.min(b));
        let hi = v.iter().fold(f32::MIN, |a, &b| a.max(b));
        (v.iter().sum::<f32>() / v.len() as f32, lo, hi)
    }
    fn within(what: &str, v: &[f32], mean: (f32, f32), range: (f32, f32)) {
        let (m, lo, hi) = stats(v);
        println!("{what}: mean {m:.3}, {lo:.3} to {hi:.3}");
        assert!(m >= mean.0 && m <= mean.1, "{what} mean {m} outside {mean:?}");
        assert!(lo >= range.0 && hi <= range.1, "{what} {lo}..{hi} outside {range:?}");
    }

    #[test]
    fn bracken_fronds_are_the_measured_ones() {
        let mut f = Vec::new();
        for a in 0..N {
            for n in 0..2 {
                f.push(frond(Fern::Bracken, [a, 7, a * 3], n, 1, 650 + (a * 37) % 351));
            }
        }
        let g = |x: fn(&Frond) -> f32| f.iter().map(x).collect::<Vec<_>>();
        within("blade", &g(|f| f.blade_m), (0.50, 0.60), (0.35, 0.98));
        within("stalk", &g(|f| f.stalk_m), (0.44, 0.56), (0.29, 0.91));
        within("height", &g(top), (0.74, 0.90), (0.50, 1.20));
        within("pinna pairs", &g(|f| f.pairs as f32), (9.0, 10.0), (6.0, 13.0));
        within("lowest pinna", &g(|f| f.blade_m * build_of(f.kind).pinna), (0.35, 0.41), (0.24, 0.54));
        within("second over first pinna", &g(|f| pinna(f.kind, node(1, f.pairs, 0.72))), (0.78, 0.86), (0.6, 0.95));
        within("leaf area", &g(leaf_area), (0.97 * BRACKEN_FROND_M2, 1.03 * BRACKEN_FROND_M2), (0.03, 0.30));
    }

    #[test]
    fn rock_ferns_are_the_measured_ones() {
        // (kind, frond length range, pairs range) from the table
        for (kind, len, pairs) in [
            (Fern::Bladder, (0.075, 0.47), (7.0, 15.0)),
            (Fern::RockyCliff, (0.18, 0.40), (9.0, 25.0)),
            (Fern::OregonCliff, (0.04, 0.25), (6.0, 15.0)),
            (Fern::Cliffbrake, (0.06, 0.25), (6.0, 11.0)),
        ] {
            let mut l = Vec::new();
            let mut p = Vec::new();
            let mut a = 0.0;
            for i in 0..N {
                let n = fronds(kind, [i, 1, 2], 5);
                assert!((4..=26).contains(&n));
                for k in 0..n {
                    let f = frond(kind, [i, 1, 2], k, 5, 0);
                    l.push(f.blade_m + f.stalk_m);
                    p.push(f.pairs as f32);
                    a += leaf_area(&f);
                }
            }
            println!("{kind:?}: {:.4} m2 of leaf per tuft", a / N as f32);
            within("length", &l, (len.0, len.1), len);
            within("pairs", &p, (pairs.0, pairs.1), pairs);
            let h: Vec<f32> = (0..N).map(|i| herb(kind, [i, 1, 2], 5, 0).height_m).collect();
            within("tuft height", &h, (0.05, 0.40), (0.02, 0.45));
        }
    }

    #[test]
    fn same_address_same_fern_and_every_cut_has_the_same_area() {
        for kind in [Fern::Bracken, Fern::Bladder, Fern::RockyCliff, Fern::OregonCliff, Fern::Cliffbrake] {
            for a in 0..60 {
                let f = frond(kind, [a, 2, 3], 1, 9, 900);
                assert_eq!(f, frond(kind, [a, 2, 3], 1, 9, 900));
                assert_eq!(herb(kind, [a, 2, 3], 9, 900), herb(kind, [a, 2, 3], 9, 900));
                let want = leaf_area(&f);
                for cut in 1..=3 {
                    let l = leaflets(&f, cut);
                    let have: f32 = l.iter().map(|l| FILL * 2.0 * l.half_w * l.len).sum();
                    assert!((have / want - 1.0).abs() < 0.03, "{kind:?} cut {cut}: {have} against {want}");
                    for l in &l {
                        let d = |a: V, b: V| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
                        assert!((d(l.along, l.along) - 1.0).abs() < 1e-3 && (d(l.across, l.across) - 1.0).abs() < 1e-3);
                        assert!(d(l.along, l.across).abs() < 0.02);
                    }
                }
            }
        }
        let n = leaflets(&frond(Fern::Bracken, [1, 2, 3], 0, 9, 900), 2).len();
        println!("bracken leaflets at cut 2: {n}");
        assert!(n < 900);
    }

    /// Cover of a drawn stand from straight above, by rasterising its leaflets.
    fn drawn_cover(plants_per_m2: f32, cut: usize, wide: f32) -> f32 {
        const M: f32 = 6.0;
        const PX: usize = 1200;
        let mut hit = vec![false; PX * PX];
        for a in 0..(plants_per_m2 * M * M) as u32 {
            let h = pcg4d([a, 3, 4, 5]);
            let (x, y) = (unit(h[0]) * M, unit(h[1]) * M);
            for n in 0..2 {
                for l in leaflets(&frond(Fern::Bracken, [a, 1, 1], n, 2, 850), cut) {
                    // pixel middles inside the leaflet seen from above: parallel sides, then a point
                    let q = PX as f32 / M;
                    let (o, t, s) = ([(x + l.base[0]) * q, (y + l.base[1]) * q], [l.along[0] * l.len * q, l.along[1] * l.len * q], [l.across[0] * l.half_w * wide * q, l.across[1] * l.half_w * wide * q]);
                    let det = t[0] * s[1] - t[1] * s[0];
                    if det.abs() < 1e-6 {
                        continue;
                    }
                    let r = |c: usize| (o[c] + t[c].min(0.0) - s[c].abs(), o[c] + t[c].max(0.0) + s[c].abs());
                    for py in r(1).0.floor() as i32..=r(1).1.ceil() as i32 {
                        for px in r(0).0.floor() as i32..=r(0).1.ceil() as i32 {
                            let d = [px as f32 + 0.5 - o[0], py as f32 + 0.5 - o[1]];
                            let (u, w) = ((d[0] * s[1] - d[1] * s[0]) / det, (t[0] * d[1] - t[1] * d[0]) / det);
                            if (0.0..1.0).contains(&u) && w.abs() <= (1.0f32).min((1.0 - u) / 0.56) {
                                hit[py.rem_euclid(PX as i32) as usize * PX + px.rem_euclid(PX as i32) as usize] = true;
                            }
                        }
                    }
                }
            }
        }
        hit.iter().filter(|&&h| h).count() as f32 / (PX * PX) as f32
    }

    #[test]
    fn bracken_stand_covers_what_mueggler_measured() {
        let (near, mid, far) = (drawn_cover(5.0, 2, 1.0), drawn_cover(5.0, 1, PINNA_BLADE_WIDTH), cover(5.0));
        for p in [2.0, 3.0, 4.0, 7.0] {
            println!("{p} plants: drawn {:.3}, far {:.3}", drawn_cover(p, 2, 1.0), cover(p));
        }
        println!("cover at 10 fronds per m2: drawn {near:.3}, pinnae as blades {mid:.3}, far {far:.3}");
        assert!((0.53..0.60).contains(&far));
        assert!((near - far).abs() < 0.03, "{near} {far}");
        assert!((mid - far).abs() < 0.03, "{mid} {far}");
    }

    #[test]
    fn patches_are_tens_of_metres_wide_and_rare() {
        let step = 3 * UNITS_PER_M;
        let (n, mut inside, mut heights, mut fronds) = (2400i64, 0u32, Vec::new(), 0f64);
        for j in 0..n {
            for i in 0..n {
                if let Some(c) = bracken_at(0, 1 << 30 | (i * step), 1 << 29 | (j * step), 11) {
                    inside += 1;
                    heights.push(c.height_mm as f32 * 0.001);
                    fronds += c.fronds_q8 as f64 / 256.0;
                }
            }
        }
        let share = inside as f32 / (n * n) as f32;
        fronds /= inside as f64;
        println!("share of ground: {share:.4}, fronds per m2 over whole patches {fronds:.2}");
        assert!((9.0..10.6).contains(&fronds));
        assert!((0.022..0.038).contains(&share), "{share}");
        within("canopy", &heights, (0.65, 0.90), (0.38, 1.01));
        let mut wide = Vec::new();
        for c in 0..40_000i64 {
            if let Some((d, _)) = patch(0, c % 200, c / 200, 11) {
                let lo = d.iter().map(|d| d[0] - d[2]).min().unwrap();
                let hi = d.iter().map(|d| d[0] + d[2]).max().unwrap();
                wide.push((hi - lo) as f32 / UNITS_PER_M as f32);
            }
        }
        within("patch width", &wide, (25.0, 45.0), (13.0, 80.0));
    }

    #[test]
    fn bracken_density_in_the_heart_of_a_patch() {
        let (mut cells, mut plants, mut found) = (0, 0, 0);
        for c in 0..4000i64 {
            let (pi, pj) = (300 + c % 60, 300 + c / 60);
            if found == 12 || patch(0, pi, pj, 3).is_none() {
                continue;
            }
            found += 1;
            for a in 0..65_536i64 {
                let (i, j) = (pi * 256 + a % 256, pj * 256 + a / 256);
                if bracken_at(0, i * 128 + 64, j * 128 + 64, 3).is_some_and(|c| c.inside == 255) {
                    cells += 1;
                    plants += bracken_plant(0, i, j, 77_000, 3).is_some() as u32;
                }
            }
        }
        assert!(cells > 5000, "{cells}");
        let per_m2 = 2.0 * plants as f32 / (cells as f32 * 0.077);
        println!("fronds per m2 in the heart: {per_m2:.2} over {cells} cells");
        assert!((10.6..11.4).contains(&per_m2));
    }

    #[test]
    fn rock_ferns_choose_shade_rock_and_height() {
        let count = |rock, octant, elev, open| {
            let mut n = [0u32; 4];
            for c in 0..4000u32 {
                for s in 0..40 {
                    if let Some(f) = on_crack([c, 9], s, rock, octant, elev, open, 1) {
                        n[ROCK_FERNS.iter().position(|&g| g == f).unwrap()] += 1;
                    }
                }
            }
            n.map(|x| x as f32 / 400.0) // per 100 m
        };
        let north = count(Rock::Granite, 0, 2800, 20);
        let south = count(Rock::Granite, 4, 2800, 20);
        let lime = count(Rock::Carbonate, 1, 2900, 20);
        let foot = count(Rock::Quartzite, 5, 1700, 20);
        println!("per 100 m of crack: granite N {north:?}, granite S {south:?}, limestone NE {lime:?}, foothill quartzite SW {foot:?}");
        assert!((55.0..65.0).contains(&north[0]) && south[0] == 0.0);
        assert!(lime[3] > 40.0 && north[3] == 0.0);
        assert!(foot[2] > 10.0 && foot[1] == 0.0 && foot[3] == 0.0);
        assert_eq!(count(Rock::Granite, 0, 2800, 1), [0.0; 4]);
        assert_eq!(count(Rock::Granite, 0, 1300, 20), [0.0; 4]);
    }

    #[test]
    fn autumn_comes_down_the_mountain() {
        // dated photographs (table): half turned on 8 October at 2,300 m, green on 14 October at 1,400 m
        assert!((26_000..43_000).contains(&cured_q16(281, 2300)));
        assert!(cured_q16(287, 1400) < 23_000 && cured_q16(200, 2300) == 0);
        let f: Vec<Frond> = (0..4000).map(|a| frond(Fern::Bracken, [a, 5, 5], 0, 1, 900)).collect();
        for day in [262, 275, 285, 300] {
            let mut near = [0f32; 3];
            for f in &f {
                let c = [[LEAF_GREEN[0], LEAF_GREEN[1], LEAF_GREEN[2]], TURNED, DEAD][turned(f, day, 2300) as usize];
                (0..3).for_each(|k| near[k] += c[k] / 4000.0);
            }
            let far = mean_reflectance(day, 2300);
            println!("day {day}: near {near:.3?}, far {far:.3?}");
            (0..3).for_each(|k| assert!((near[k] / far[k] - 1.0).abs() < 0.03, "{near:?} {far:?}"));
        }
    }

    #[test]
    fn the_entries_say_what_the_form_draws() {
        for (kind, s, x) in [(Fern::Bracken, PTAQ, PTAQ_EXTRA), (Fern::Bladder, CYFR2, CYFR2_EXTRA)] {
            let h: Vec<Herb> = (0..N).map(|i| herb(kind, [i, 4, 2], 5, 650 + (i * 37) % 351)).collect();
            let m = |g: fn(&Herb) -> f32| h.iter().map(g).sum::<f32>() / N as f32;
            let (height, leaves, parts, crown) = (m(|h| h.height_m), m(|h| h.leaves as f32), m(|h| h.parts as f32), m(|h| h.crown_r_m));
            let blade = (0..N).map(|i| frond(kind, [i, 4, 2], 0, 5, 850)).map(|f| f.blade_m).sum::<f32>() / N as f32;
            println!("{}: height {height:.3}, leaves {leaves:.2}, pairs {parts:.2}, crown {crown:.3}, blade {blade:.3}", s.code);
            assert!((height / s.stem_m - 1.0).abs() < 0.05, "{height}");
            assert!((leaves - s.leaves as f32).abs() < 0.6 && (parts - s.parts as f32).abs() < 0.8);
            assert!((crown / x.crown_r_m - 1.0).abs() < 0.10, "{crown}");
            assert!((blade / s.leaf_m[0] - 1.0).abs() < 0.05, "{blade}");
        }
    }

    #[test]
    fn frond_widths_are_the_measured_ones() {
        for (kind, lo, hi) in [(Fern::Bladder, 0.025, 0.08), (Fern::RockyCliff, 0.03, 0.07)] {
            let w: Vec<f32> = (0..N).map(|i| frond(kind, [i, 8, 2], 0, 5, 0).blade_m * 2.0 * build_of(kind).pinna * build_of(kind).angle[0].sin()).collect();
            let (m, a, b) = stats(&w);
            println!("{kind:?} width: {m:.3}, {a:.3} to {b:.3}");
            assert!(m > lo && m < hi && a > lo * 0.95 && b < hi * 1.25);
        }
    }
}
