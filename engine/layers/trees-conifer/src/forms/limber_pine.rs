//! Limber pine (*Pinus flexilis*, PIFL2) of Wasatch ridges and cliffs, 2,300 to 3,200 m.
//!
//! [`KIND`] holds the numbers of the shared conifer record. What it cannot say is here as pure
//! functions of (address, seed): several stems from one foot ([`stems`]), round and wind-pruned
//! crowns ([`outline`], [`wind_factor`]), limbs that leave the stem low and end turned up like
//! plumes, needles only on the last decimetre of every twig ([`tree`]), and where it grows
//! ([`grows`]). Every number with its source: docs/research/species/limber-pine.md.
//!
//! What exists, how many and which kind come from integer hashes and integer tables; lengths and
//! positions are floats. Local frame: x downwind, z up, origin at the foot of the clump.

#[path = "kind.rs"]
pub mod kind;
use kind::ConiferKind;

pub const KIND: ConiferKind = ConiferKind {
    name: "limber pine",
    symbol: "PIFL2",
    height_m: (6.4, 11.3, 16.5),
    belt_m: (1_830.0, 2_480.0, 3_080.0, 3_540.0),
    width: (0.187, 1.03),
    profile: (0.09, 0.52),
    tip_slope: 1.8,
    base: [0.45, 0.15, 0.05, 0.03],
    whorl_m: 0.34,
    per_whorl: (3, 5),
    angle_top: 50.0,
    angle_base: 0.0,
    missing: (0.30, 0.15),
    stubs: 0.8,
    dbh_over_h: 0.0249,
    stems: (1, 5),
    sag: 0.30,
    lift: 1.0,
    spacing: 0.092,
    hang: 0.0,
    live_m: 0.144,
    needle_m: 0.040,
    needle_w_m: 0.00125,
    needles_per_m: 6_250.0,
    needle_deg: 40.0,
    comb: 0.10,
    round: 0.0,
    needle_refl: [0.082, 0.107, 0.042],
    needle_under: [0.095, 0.120, 0.065],
    needle_trans: [0.032, 0.042, 0.010],
    bark: [0.120, 0.110, 0.090],
    bark_inner: [0.150, 0.095, 0.060],
    twig: [0.240, 0.220, 0.190],
    cone: [0.250, 0.160, 0.080],
    furrow_m: 0.012,
    cone_m: 0.11,
    cone_up: 0.0,
};

/// Dead wood without bark: measured weathered cedar (`wood_weathered_grey`).
pub const SILVER_WOOD: [f32; 3] = [0.142, 0.105, 0.074];
/// Bark is smooth and pale below the first stem radius (m), dark and plated above the second.
pub const BARK_TURNS_M: (f32, f32) = (0.04, 0.12);
/// Bark colour of wood of radius `r` (m).
pub fn bark(r: f32) -> [f32; 3] {
    let t = ((r - BARK_TURNS_M.0) / (BARK_TURNS_M.1 - BARK_TURNS_M.0)).clamp(0.0, 1.0);
    std::array::from_fn(|c| KIND.twig[c] + (KIND.bark[c] - KIND.twig[c]) * t)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Among other trees: the FIA crown.
    Stand,
    /// Alone on a ridge: broad and round.
    Open,
    /// Alone in the wind: limbs only to the lee, stem bent over, half the wood dead.
    Flag,
}

/// Planet-fixed address and layer seed of one clump.
#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub addr: [u32; 3],
    pub seed: u32,
}

fn mix(mut x: u32) -> u32 {
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb_352d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}
impl Key {
    fn hash(&self, salt: u32) -> u32 {
        let h = [self.addr[0], self.addr[1], self.addr[2], salt].iter().fold(mix(self.seed ^ 0x5049_464c), |h, v| mix(h ^ v.wrapping_mul(0x9e37_79b9)).wrapping_add(0x6d2b_79f5));
        mix(h)
    }
}
struct Rng(u32);
impl Rng {
    fn u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9);
        mix(self.0)
    }
    fn f(&mut self) -> f32 {
        (self.u32() >> 8) as f32 / 16_777_216.0
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    /// True `n` times in 1,000.
    fn pick(&mut self, n: u32) -> bool {
        self.u32() % 1_000 < n
    }
}

/// Shape at `exposure` (0 closed stand, 255 bare crest).
pub fn shape(key: Key, exposure: u8) -> Shape {
    let e = exposure as u32;
    let u = key.hash(1) % 256;
    // Flags from the upper half of exposure, to about half the trees of a bare crest.
    if u < e.saturating_sub(128) {
        Shape::Flag
    } else if u < 2 * e {
        Shape::Open
    } else {
        Shape::Stand
    }
}

/// Stems of 1,000 clumps: 550 have one (measured 55%), the rest two to five.
pub const STEMS_PER_MILLE: [u32; 5] = [550, 120, 135, 125, 70];
pub fn stem_count(key: Key) -> usize {
    let mut u = key.hash(2) % 1_000;
    for (k, n) in STEMS_PER_MILLE.iter().enumerate() {
        if u < *n {
            return k + 1;
        }
        u -= n;
    }
    1
}

/// Height (m) of a grown tree: the FIA percentiles 5, 10, 25, 50, 75, 90, 95 of the Wasatch; up to
/// 45% lower on a bare crest.
pub fn height_m(key: Key, exposure: u8) -> f32 {
    const P: [(f32, f32); 9] = [(0.0, 3.0), (0.05, 5.4), (0.10, 6.1), (0.25, 7.6), (0.50, 10.8), (0.75, 13.4), (0.90, 16.5), (0.95, 18.3), (1.0, 21.6)];
    let u = (key.hash(3) >> 8) as f32 / 16_777_216.0;
    let k = P.iter().rposition(|p| p.0 <= u).unwrap_or(0).min(7);
    let ((a, x), (b, y)) = (P[k], P[k + 1]);
    (x + (y - x) * (u - a) / (b - a)) * (1.0 - 0.45 * exposure as f32 / 255.0)
}

/// Width over height of a whole open clump, one stem and several (photographed Wasatch trees).
pub const OPEN_WIDTH: [f32; 2] = [0.73, 1.0];
/// Largest crown radius known (m): the champion south of Snowbird, 14.6 m across.
pub const MAX_RADIUS_M: f32 = 7.3;
/// Crown radius (m) of a whole clump of `n` stems, `h` m tall; of a flag, to the lee.
pub fn radius_m(shape: Shape, n: usize, h: f32) -> f32 {
    match shape {
        Shape::Stand => KIND.radius_m(h),
        _ => 0.5 * OPEN_WIDTH[(n > 1) as usize] * h,
    }
    .min(MAX_RADIUS_M)
}

/// Crown radius over its largest at `z` (0 crown base, 1 top): near.rs `outline`.
pub fn outline(z: f32) -> f32 {
    let (a, b) = KIND.profile;
    let f = |z: f32| z.powf(a) * (1.0 - z).powf(b);
    f(z.clamp(0.02, 1.0)) / f(a / (a + b))
}

/// Limb length at azimuth `az` (0 downwind) of a wind-pruned tree over its longest.
pub fn wind_factor(az: f32) -> f32 {
    0.20 + 0.80 * (0.5 + 0.5 * az.cos()).powf(0.8)
}

#[derive(Clone, Copy, Debug)]
pub struct Stem {
    pub foot: [f32; 2],
    /// Offset of the top from the foot (m): the stem leaves the ground leaning and straightens.
    pub top: [f32; 2],
    pub h: f32,
    pub r_dbh: f32,
    /// Crown radius of this stem alone (m).
    pub crown: f32,
}
impl Stem {
    /// Axis at share `t` of the height.
    pub fn at(&self, t: f32) -> [f32; 3] {
        let s = t * (2.0 - t);
        [self.foot[0] + self.top[0] * s, self.foot[1] + self.top[1] * s, t * self.h]
    }
}

pub fn stems(key: Key, shape: Shape, h: f32) -> Vec<Stem> {
    let n = stem_count(key);
    let mut rng = Rng(key.hash(4));
    let all = radius_m(shape, n, h);
    let own = if n == 1 { all } else { 0.84 * all };
    let r = 0.5 * KIND.dbh_over_h * h * rng.range(0.75, 1.35) / (n as f32).sqrt();
    let az0 = rng.range(0.0, std::f32::consts::TAU);
    (0..n)
        .map(|k| {
            let az = az0 + (k as f32 + rng.range(-0.25, 0.25)) * std::f32::consts::TAU / n as f32;
            let (out, foot) = if n == 1 { (rng.range(0.0, 0.05) * h, 0.0) } else { (0.42 * all * rng.range(0.8, 1.2), r * rng.range(1.5, 3.0)) };
            let mut top = [out * az.cos(), out * az.sin()];
            if shape == Shape::Flag {
                top = [0.4 * top[0] + 0.45 * h, 0.4 * top[1]];
            }
            Stem { foot: [foot * az.cos(), foot * az.sin()], top, h: h * if k == 0 { 1.0 } else { rng.range(0.72, 1.0) }, r_dbh: r * if k == 0 { 1.15 } else { rng.range(0.7, 1.1) }, crown: own }
        })
        .collect()
}

/// A limb or a twig: a curve from `p[0]` over `p[1]` to `p[2]` (quadratic Bezier).
#[derive(Clone, Copy, Debug)]
pub struct Limb {
    pub p: [[f32; 3]; 3],
    /// Radius at its start and end (m).
    pub r: [f32; 2],
    /// Bare silver wood.
    pub dead: bool,
    pub order: u8,
}
impl Limb {
    pub fn at(&self, t: f32) -> [f32; 3] {
        let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
        std::array::from_fn(|k| a * self.p[0][k] + b * self.p[1][k] + c * self.p[2][k])
    }
    pub fn len(&self) -> f32 {
        (0..8).map(|k| dist(self.at(k as f32 / 8.0), self.at((k + 1) as f32 / 8.0))).sum()
    }
    /// Angle above the horizontal (rad) at the start and at the end.
    pub fn angles(&self) -> [f32; 2] {
        [0, 1].map(|k| {
            let d: [f32; 3] = std::array::from_fn(|c| self.p[k + 1][c] - self.p[k][c]);
            d[2].atan2(d[0].hypot(d[1]))
        })
    }
}
fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
}

/// The needled end of a twig.
#[derive(Clone, Copy, Debug)]
pub struct Tuft {
    pub tip: [f32; 3],
    /// Unit vector from the bare wood to the tip.
    pub dir: [f32; 3],
    /// Length of twig that carries needles (m).
    pub len: f32,
}
/// Width of a tuft (m): needles 4 cm long at 40 degrees on both sides of the twig.
pub const TUFT_W_M: f32 = 0.056;
/// Length of twig with needles (cm), means of 11 stands at 2,450 to 3,328 m.
pub const FOLIAGE_CM: [f32; 11] = [13.0, 20.9, 20.2, 13.8, 15.9, 7.4, 17.3, 12.1, 7.2, 18.5, 12.3];

pub struct Tree {
    pub stems: Vec<Stem>,
    pub limbs: Vec<Limb>,
    pub tufts: Vec<Tuft>,
}

/// Dead limbs of 1,000 by shape (estimate; 8 of 22 photographed trees carry silver limbs or tops).
pub fn dead_per_mille(shape: Shape) -> u32 {
    match shape {
        Shape::Stand => 80,
        Shape::Open => 100,
        Shape::Flag => 300,
    }
}

/// The whole tree. A grower may take the stems and first-order limbs and make its own twigs; the
/// twigs and tufts here are what the tests compare with the photographs.
pub fn tree(key: Key, shape: Shape, h: f32) -> Tree {
    let stems = stems(key, shape, h);
    let foliage = FOLIAGE_CM[(key.hash(5) % 11) as usize] * 0.01;
    // Crown base, how far limb masses stand out of the round crown, limbs missing on top of KIND's.
    let (base, lobes, bare) = match shape {
        Shape::Stand => (KIND.base[1], 0.15, 0),
        Shape::Open => (KIND.base[2], 0.18, 0),
        Shape::Flag => (0.28, 0.50, 250),
    };
    let mut rng = Rng(key.hash(6));
    let (mut limbs, mut tufts) = (Vec::new(), Vec::new());
    for s in &stems {
        // Tips of the limbs, from the crown's base to its top, a golden angle apart.
        let step = KIND.whorl_m * (h / 10.0).clamp(0.45, 1.0) / 4.0;
        let n = (((1.0 - base) * s.h / step) as usize).max(12);
        let az0 = rng.range(0.0, std::f32::consts::TAU);
        let phase = [rng.range(0.0, std::f32::consts::TAU), rng.range(0.0, std::f32::consts::TAU)];
        for k in 0..n {
            let z = (k as f32 + rng.f()) / n as f32;
            let miss = KIND.missing.0 + (KIND.missing.1 - KIND.missing.0) * z;
            let az = az0 + k as f32 * 2.399_963 + rng.range(-0.3, 0.3);
            let mass = 0.5 * (2.0 * az + 5.0 * z + phase[0]).sin() + 0.5 * (3.0 * az - 11.0 * z + phase[1]).sin();
            if rng.pick((miss * 1_000.0) as u32 + bare) {
                continue;
            }
            let wind = if shape == Shape::Flag { wind_factor(az) } else { 1.0 };
            let reach = (s.crown * outline(z)).min(KIND.tip_slope * (1.0 - z) * s.h) * wind * (1.0 + lobes * mass) * rng.range(0.78, 1.16);
            let tip_t = base + (1.0 - base) * z;
            // The limb leaves the stem below its tip: near level at the crown's base, steep above.
            let chord = (KIND.angle_base + (KIND.angle_top - KIND.angle_base) * z).to_radians() + rng.range(0.05, 0.30);
            let foot = s.at((tip_t - reach * chord.tan() / s.h).max(0.35 * tip_t));
            let axis = s.at(tip_t);
            let tip = [axis[0] + reach * az.cos(), axis[1] + reach * az.sin(), axis[2]];
            let rise = tip[2] - foot[2];
            let bend: [f32; 3] = [foot[0] + 0.62 * (tip[0] - foot[0]), foot[1] + 0.62 * (tip[1] - foot[1]), foot[2] + 0.30 * rise - 0.06 * reach];
            let dead = rng.pick(dead_per_mille(shape) + if wind < 0.45 { 400 } else { 0 });
            let len = dist(foot, tip);
            let limb = Limb { p: [foot, bend, tip], r: [(0.0035 + 0.0085 * len).min(0.5 * s.r_dbh.max(0.02)), 0.002], dead, order: 1 };
            limbs.push(limb);
            grow_twigs(&limb, foliage, &mut limbs, &mut tufts, &mut rng);
        }
    }
    Tree { stems, limbs, tufts }
}

/// Side twigs of a limb and their own: upturned, needles only at the ends.
fn grow_twigs(limb: &Limb, foliage: f32, limbs: &mut Vec<Limb>, tufts: &mut Vec<Tuft>, rng: &mut Rng) {
    let len = limb.len();
    if !limb.dead {
        tufts.push(tuft(limb, foliage * rng.range(0.7, 1.3)));
    }
    if limb.order >= 3 || len < 0.16 {
        return;
    }
    let spacing = KIND.spacing * if limb.order == 1 { 1.2 } else { 1.0 };
    let n = (0.80 * len / spacing) as usize;
    let mut side = if rng.u32() & 1 == 0 { 1.0 } else { -1.0 };
    for k in 0..n {
        side = -side;
        // Dead limbs have lost most of their twigs.
        if rng.pick(if limb.dead { 650 } else { 120 }) {
            continue;
        }
        let t = 0.18 + 0.80 * (k as f32 + rng.f()) / n as f32;
        let (p, q) = (limb.at(t), limb.at((t + 0.05).min(1.0)));
        let d = unit([q[0] - p[0], q[1] - p[1], q[2] - p[2]]);
        let flat = unit([d[1] + 1e-5, -d[0], 0.0]);
        let l = (0.50 * len * (1.0 - t) + 0.10).min(1.1) * rng.range(0.6, 1.15);
        let (c, s) = (0.62, 0.78 * side);
        let up = rng.range(0.05, 0.55);
        let dir = unit([d[0] * c + flat[0] * s, d[1] * c + flat[1] * s, d[2] * c + up]);
        let mid: [f32; 3] = std::array::from_fn(|k| p[k] + dir[k] * 0.55 * l);
        let end = unit([dir[0], dir[1], dir[2] + rng.range(0.3, 0.8)]);
        let tip = std::array::from_fn(|k| mid[k] + end[k] * 0.45 * l);
        let r = (0.0022 + 0.007 * l).min(0.7 * limb.r[0]);
        let twig = Limb { p: [p, mid, tip], r: [r, 0.002], dead: limb.dead || rng.pick(60), order: limb.order + 1 };
        limbs.push(twig);
        grow_twigs(&twig, foliage, limbs, tufts, rng);
    }
}
fn tuft(l: &Limb, len: f32) -> Tuft {
    let t = (1.0 - len / l.len().max(1e-3)).clamp(0.0, 0.9);
    let (a, b) = (l.at(t), l.p[2]);
    Tuft { tip: b, dir: unit([b[0] - a[0], b[1] - a[1], b[2] - a[2]]), len: len.min(l.len()) }
}
fn unit(v: [f32; 3]) -> [f32; 3] {
    let l = dist(v, [0.0; 3]).max(1e-6);
    v.map(|x| x / l)
}

/// Live limber pines per 1,000 conifers over 12.7 cm at a place: elevation (m), slope (deg), `south`
/// and `ridge` from -1 (north, hollow) to 1 (south, crest), bare `rock`. Only sums, products and
/// quotients, so every machine gets the same integer. In LANDFIRE's limber and bristlecone
/// woodland (community 37) take at least 700 (estimate).
pub fn grows(elev_m: f32, slope_deg: f32, south: f32, ridge: f32, rock: bool) -> u32 {
    let table = |t: &[(f32, f32)], x: f32| {
        let k = t.partition_point(|p| p.0 <= x);
        if k == 0 {
            t[0].1
        } else if k == t.len() {
            t[k - 1].1
        } else {
            t[k - 1].1 + (t[k].1 - t[k - 1].1) * (x - t[k - 1].0) / (t[k].0 - t[k - 1].0)
        }
    };
    let odds = 0.0105
        * table(&[(1_800.0, 0.0), (2_200.0, 0.25), (2_500.0, 0.7), (2_800.0, 1.2), (3_100.0, 1.6), (3_300.0, 1.3), (3_550.0, 0.0)], elev_m)
        * table(&[(5.0, 0.2), (20.0, 1.0), (30.0, 1.6), (55.0, 1.6)], slope_deg)
        * table(&[(-1.0, 0.62), (0.0, 1.0), (1.0, 1.62)], south)
        * table(&[(-1.0, 0.11), (-0.5, 0.33), (0.0, 1.0), (0.5, 3.1), (1.0, 9.3)], ridge)
        * if rock { 4.0 } else { 1.0 };
    (1_000.0 * odds / (1.0 + odds)) as u32
}

/// Far views: mean cover of the clump's circle ([`radius_m`]) seen from above, and the shares of
/// needles, barked wood and silver wood in what is seen. Held to the near form by the tests.
#[derive(Clone, Copy, Debug)]
pub struct Far {
    pub cover: f32,
    pub share: [f32; 3],
}
pub fn far(shape: Shape) -> Far {
    match shape {
        Shape::Stand => Far { cover: 0.833, share: [0.859, 0.122, 0.019] },
        Shape::Open => Far { cover: 0.754, share: [0.798, 0.175, 0.027] },
        Shape::Flag => Far { cover: 0.336, share: [0.682, 0.237, 0.081] },
    }
}
/// Mean surface colour of the far crown (needles, bark and wood before their shadows on each other).
pub fn far_colour(shape: Shape) -> [f32; 3] {
    let s = far(shape).share;
    std::array::from_fn(|c| s[0] * KIND.needle_refl[c] + s[1] * KIND.twig[c] + s[2] * SILVER_WOOD[c])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(k: u32) -> Key {
        Key { addr: [k, 77 + k / 7, 2], seed: 9 }
    }
    const PX: f32 = 0.02;
    /// 0 nothing, 1 needles, 2 bark, 3 silver: nearest wins. `side` looks along y, else down.
    struct Pic {
        w: usize,
        h: usize,
        id: Vec<u8>,
        z: Vec<f32>,
    }
    fn draw(t: &Tree, h: f32, side: bool, px: f32) -> Pic {
        let half = 1.6 * h.max(2.0) * 0.75;
        let (w, hh) = ((2.0 * half / px) as usize, if side { (1.15 * h / px) as usize } else { (2.0 * half / px) as usize });
        let mut p = Pic { w, h: hh, id: vec![0; w * hh], z: vec![f32::MIN; w * hh] };
        let map = |q: [f32; 3]| if side { [q[0], q[2], q[1]] } else { [q[0], q[1], q[2]] };
        let mut line = |a: [f32; 3], b: [f32; 3], r: f32, id: u8| {
            let (a, b) = (map(a), map(b));
            let y0 = if side { 0.0 } else { -half };
            let (lo, hi) = ([a[0].min(b[0]) - r, a[1].min(b[1]) - r], [a[0].max(b[0]) + r, a[1].max(b[1]) + r]);
            let c = |v: f32, o: f32, n: usize| (((v - o) / px).max(0.0) as usize).min(n);
            for j in c(lo[1], y0, hh)..c(hi[1] + px, y0, hh) {
                for i in c(lo[0], -half, w)..c(hi[0] + px, -half, w) {
                    let q = [-half + (i as f32 + 0.5) * px, y0 + (j as f32 + 0.5) * px];
                    let d = [b[0] - a[0], b[1] - a[1]];
                    let s = (((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-9)).clamp(0.0, 1.0);
                    let z = a[2] + (b[2] - a[2]) * s;
                    if (q[0] - a[0] - d[0] * s).hypot(q[1] - a[1] - d[1] * s) < r && z > p.z[j * w + i] {
                        p.z[j * w + i] = z;
                        p.id[j * w + i] = id;
                    }
                }
            }
        };
        for s in &t.stems {
            for k in 0..12 {
                line(s.at(k as f32 / 12.0), s.at((k + 1) as f32 / 12.0), s.r_dbh * (1.1 - k as f32 / 12.0), 2);
            }
        }
        for l in &t.limbs {
            for k in 0..4 {
                let m = l.r[0] + (l.r[1] - l.r[0]) * (k as f32 + 0.5) / 4.0;
                // Pixel centres sample the true width, so thin wood keeps its mean area.
                line(l.at(k as f32 / 4.0), l.at((k + 1) as f32 / 4.0), m, if l.dead { 3 } else { 2 });
            }
        }
        for f in &t.tufts {
            line(std::array::from_fn(|k| f.tip[k] - f.dir[k] * f.len), f.tip, 0.5 * TUFT_W_M, 1);
        }
        p
    }
    /// Left and right edge of row y (1st and 99th percentile of the drawn pixels, as for the photos).
    fn row(p: &Pic, y: usize) -> Option<(usize, usize)> {
        let v: Vec<usize> = (0..p.w).filter(|i| p.id[y * p.w + i] > 0).collect();
        (v.len() > 2).then(|| (v[v.len() / 100], v[v.len() - 1 - v.len() / 100]))
    }

    #[test]
    fn same_address_same_tree() {
        let f = |k| {
            let t = tree(key(k), Shape::Open, 9.0);
            (t.limbs.len(), t.tufts.iter().map(|t| t.tip[0].to_bits() ^ t.len.to_bits()).fold(0u32, |a, b| a.rotate_left(5) ^ b))
        };
        assert_eq!(f(3), f(3));
        assert_ne!(f(3), f(4));
    }

    #[test]
    fn stems_heights_and_shapes_follow_the_table() {
        const N: u32 = 20_000;
        let share = |f: &dyn Fn(Key) -> bool| (0..N).filter(|&k| f(key(k))).count() as f32 / N as f32;
        let multi = share(&|k| stem_count(k) > 1);
        assert!((multi - 0.45).abs() < 0.015, "multi-stemmed {multi}");
        assert!((0..N).all(|k| (1..=5).contains(&stem_count(key(k)))));
        let mut h: Vec<f32> = (0..N).map(|k| height_m(key(k), 0)).collect();
        h.sort_by(f32::total_cmp);
        for (q, want) in [(0.10, 6.1), (0.50, 10.8), (0.90, 16.5)] {
            let got = h[(q * N as f32) as usize];
            assert!((got / want - 1.0).abs() < 0.04, "height {q}: {got} for {want}");
        }
        assert_eq!(share(&|k| shape(k, 0) == Shape::Stand), 1.0);
        let crest = share(&|k| shape(k, 255) == Shape::Flag);
        assert!((crest - 0.5).abs() < 0.03, "flags on a crest {crest}");
    }

    #[test]
    fn it_grows_on_ridges_of_the_belt() {
        assert_eq!(grows(1_700.0, 30.0, 1.0, 1.0, true), 0);
        assert_eq!(grows(3_600.0, 30.0, 1.0, 1.0, true), 0);
        // FIA: 1 to 5% of the conifers on average ground between 2,400 and 3,200 m.
        for e in [2_500.0, 2_800.0, 3_100.0] {
            assert!((5..=50).contains(&grows(e, 25.0, 0.0, 0.0, false)), "{e}: {}", grows(e, 25.0, 0.0, 0.0, false));
        }
        // Observations: the odds on a crest are about 30 times those in a hollow.
        let odds = |r| grows(2_900.0, 30.0, 0.0, r, false) as f32 / (1_000.0 - grows(2_900.0, 30.0, 0.0, r, false) as f32);
        assert!((10.0..100.0).contains(&(odds(1.0) / odds(-0.5))), "{}", odds(1.0) / odds(-0.5));
        assert!(grows(3_000.0, 35.0, 1.0, 1.0, true) > 400);
    }

    #[test]
    fn limbs_end_turned_up_and_wood_is_bare_inside() {
        let (mut turned, mut n, mut end, mut lower) = (0, 0, 0.0, 0.0);
        let (mut bare, mut wood, mut m) = (0.0, 0.0, 0);
        for k in 0..1_000 {
            let t = tree(key(k), Shape::Open, 9.0);
            for l in t.limbs.iter().filter(|l| l.order == 1) {
                let a = l.angles();
                turned += (a[1] > a[0] + 0.15) as u32;
                end += a[1].to_degrees();
                n += 1;
                if l.p[2][2] < 0.3 * 9.0 {
                    lower += a[0].to_degrees();
                    m += 1;
                }
            }
            let long: f32 = t.limbs.iter().filter(|l| !l.dead).map(|l| l.len()).sum();
            wood += long;
            bare += long - t.tufts.iter().map(|t| t.len).sum::<f32>();
        }
        println!("limbs {n}: {:.2} turned up, end angle {:.0} deg, lower limbs leave at {:.0} deg; {:.2} of the live wood is bare", turned as f32 / n as f32, end / n as f32, lower / m as f32, bare / wood);
        assert!(turned as f32 > 0.9 * n as f32);
        assert!((30.0..65.0).contains(&(end / n as f32)));
        assert!((-15.0..15.0).contains(&(lower / m as f32)));
        assert!((0.4..0.8).contains(&(bare / wood)));
    }

    /// Widths over the largest and gaps of open trees against the silhouettes of the photos.
    #[test]
    fn silhouettes_match_the_photographs() {
        const Z: [f32; 7] = [0.95, 0.9, 0.8, 0.7, 0.6, 0.5, 0.4];
        const PHOTO: [f32; 7] = [0.22, 0.43, 0.60, 0.68, 0.84, 0.85, 0.90];
        let mut w = [0.0f32; 7];
        let (mut gap, mut inside, mut count, mut wide) = (0usize, 0usize, 0.0, [[0.0f32; 2]; 2]);
        for k in 0..1_000 {
            let h = 5.0 + (k % 6) as f32;
            let t = tree(key(k), Shape::Open, h);
            let p = draw(&t, h, true, 2.0 * PX);
            let rows: Vec<Option<(usize, usize)>> = (0..p.h).map(|y| row(&p, y)).collect();
            let max = rows.iter().flatten().map(|(l, r)| r - l).max().unwrap() as f32;
            let top = rows.iter().rposition(|r| r.is_some()).unwrap() as f32;
            for (s, z) in w.iter_mut().zip(Z) {
                *s += rows[(z * top) as usize].map_or(0.0, |(l, r)| (r - l) as f32 / max);
            }
            let i = (t.stems.len() > 1) as usize;
            wide[i][0] += max / top;
            wide[i][1] += 1.0;
            for y in (0.55 * top) as usize..(0.97 * top) as usize {
                if let Some((l, r)) = rows[y] {
                    gap += (l..=r).filter(|i| p.id[y * p.w + i] == 0).count();
                    inside += r - l + 1;
                }
            }
            count += t.tufts.len() as f32 / 1_000.0;
        }
        let w = w.map(|v| v / 1_000.0);
        let gap = gap as f32 / inside as f32;
        let wide = wide.map(|v| v[0] / v[1]);
        println!("width over largest at {Z:?}: {w:.2?}, photos {PHOTO:.2?}; gaps {gap:.3}, photos 0.25 (0.14 to 0.33); width/height {wide:.2?}, photos {OPEN_WIDTH:?}; {count:.0} tufts");
        for k in 0..7 {
            assert!((w[k] - PHOTO[k]).abs() < 0.12, "at {}: {} for {}", Z[k], w[k], PHOTO[k]);
        }
        assert!((0.18..0.31).contains(&gap), "gaps {gap}");
        for k in 0..2 {
            assert!((wide[k] / OPEN_WIDTH[k] - 1.0).abs() < 0.12, "{wide:?}");
        }
    }

    #[test]
    fn flags_stream_to_the_lee() {
        let (mut lee, mut luff) = (0.0, 0.0);
        for k in 0..1_000 {
            for f in tree(key(k), Shape::Flag, 5.0).tufts {
                if f.tip[0] > 0.0 { lee += f.tip[0] } else { luff -= f.tip[0] }
            }
        }
        println!("needles to the lee {:.2}", lee / (lee + luff));
        assert!(lee > 4.0 * luff);
    }

    #[test]
    fn far_mean_is_the_near_mean() {
        let mut off = Vec::new();
        for s in [Shape::Stand, Shape::Open, Shape::Flag] {
            let (mut seen, mut circle) = ([0usize; 4], 0.0);
            for k in 0..1_000 {
                let h = 5.0 + (k % 10) as f32;
                let t = tree(key(k), s, h);
                let p = draw(&t, h, false, 4.0 * PX);
                p.id.iter().for_each(|&i| seen[i as usize] += 1);
                circle += std::f32::consts::PI * radius_m(s, t.stems.len(), h).powi(2) / (16.0 * PX * PX);
            }
            let all = (seen[1] + seen[2] + seen[3]) as f32;
            let near = Far { cover: all / circle, share: [1, 2, 3].map(|i| seen[i] as f32 / all) };
            println!("{s:?}: cover {:.3}, needles {:.3} bark {:.3} silver {:.3}", near.cover, near.share[0], near.share[1], near.share[2]);
            let f = far(s);
            off.push(f.cover / near.cover - 1.0);
            let colour: [f32; 3] = std::array::from_fn(|c| near.share[0] * KIND.needle_refl[c] + near.share[1] * KIND.twig[c] + near.share[2] * SILVER_WOOD[c]);
            for c in 0..3 {
                off.push(far_colour(s)[c] / colour[c] - 1.0);
            }
        }
        assert!(off.iter().all(|v| v.abs() < 0.03), "cover, red, green, blue off by {off:.3?}");
    }
}
