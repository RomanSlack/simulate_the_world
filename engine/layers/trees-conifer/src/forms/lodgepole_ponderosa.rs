//! Lodgepole pine (*Pinus contorta* var. *latifolia*, PICO), more than half of the conifers of the
//! Uinta between 2,600 and 3,000 m, and ponderosa pine (*P. ponderosa* var. *scopulorum*, PIPO) of
//! its eastern foothills. Neither grows wild on the Wasatch front ([`share`] is 0 there).
//!
//! [`LODGEPOLE`] and [`PONDEROSA`] hold the numbers of the shared conifer record. What it cannot
//! say is here as pure functions of (address, seed): even-aged stands whose crowns get shorter as
//! they get denser ([`stand`]), heights within a stand ([`height_m`]), bottlebrush twigs against
//! pompons ([`tree`]), silver dead trees, and where they grow. Every number with its source:
//! docs/research/species/lodgepole-ponderosa.md.
//!
//! What exists, how many and which kind come from integer hashes and integer tables; lengths and
//! positions are floats. Local frame: z up, origin at the foot of the tree.

#[path = "kind.rs"]
pub mod kind;
use kind::ConiferKind;

pub const LODGEPOLE: ConiferKind = ConiferKind {
    name: "lodgepole pine",
    symbol: "PICO",
    height_m: (9.5, 14.0, 18.9),
    belt_m: (2_200.0, 2_620.0, 3_210.0, 3_500.0),
    width: (0.145, 0.73),
    profile: (0.20, 0.75),
    tip_slope: 0.9,
    base: [0.75, 0.65, 0.15, 0.05],
    whorl_m: 0.25,
    per_whorl: (3, 5),
    angle_top: 45.0,
    angle_base: 5.0,
    missing: (0.25, 0.08),
    stubs: 0.8,
    dbh_over_h: 0.0143,
    stems: (1, 1),
    sag: 0.05,
    lift: 0.3,
    spacing: 0.11,
    hang: 0.0,
    live_m: 0.20,
    needle_m: 0.055,
    needle_w_m: 0.0016,
    needles_per_m: 1_800.0,
    needle_deg: 45.0,
    comb: 0.10,
    round: 0.0,
    needle_refl: [0.112, 0.148, 0.050],
    needle_under: [0.112, 0.148, 0.050],
    needle_trans: [0.032, 0.042, 0.010],
    bark: [0.150, 0.122, 0.095],
    bark_inner: [0.220, 0.130, 0.080],
    twig: [0.150, 0.122, 0.095],
    cone: [0.190, 0.130, 0.080],
    furrow_m: 0.003,
    cone_m: 0.04,
    cone_up: 0.0,
};

pub const PONDEROSA: ConiferKind = ConiferKind {
    name: "ponderosa pine",
    symbol: "PIPO",
    height_m: (7.0, 12.2, 21.0),
    belt_m: (1_900.0, 2_130.0, 2_620.0, 2_800.0),
    width: (0.348, 0.73),
    profile: (0.182, 0.463),
    tip_slope: 2.0,
    base: [0.55, 0.35, 0.20, 0.05],
    whorl_m: 0.35,
    per_whorl: (2, 4),
    angle_top: 45.0,
    angle_base: 0.0,
    missing: (0.35, 0.12),
    stubs: 0.25,
    dbh_over_h: 0.0242,
    stems: (1, 1),
    sag: 0.12,
    lift: 0.7,
    spacing: 0.20,
    hang: 0.0,
    live_m: 0.18,
    needle_m: 0.112,
    needle_w_m: 0.0015,
    needles_per_m: 1_600.0,
    needle_deg: 50.0,
    comb: 0.0,
    round: 0.0,
    needle_refl: [0.109, 0.128, 0.067],
    needle_under: [0.109, 0.128, 0.067],
    needle_trans: [0.032, 0.042, 0.010],
    bark: [0.224, 0.194, 0.167],
    bark_inner: [0.300, 0.170, 0.095],
    twig: [0.085, 0.072, 0.060],
    cone: [0.210, 0.130, 0.075],
    furrow_m: 0.030,
    cone_m: 0.071,
    cone_up: 0.0,
};

/// Dead wood without bark: measured weathered cedar (`wood_weathered_grey`).
pub const SILVER_WOOD: [f32; 3] = [0.142, 0.105, 0.074];
/// Ponderosa bark is dark below the first stem radius (m) and plated above the second.
pub const BARK_TURNS_M: (f32, f32) = (0.10, 0.225);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pine {
    Lodgepole,
    Ponderosa,
}
impl Pine {
    pub fn kind(self) -> &'static ConiferKind {
        match self {
            Pine::Lodgepole => &LODGEPOLE,
            Pine::Ponderosa => &PONDEROSA,
        }
    }
    /// Bark colour of wood of radius `r` (m).
    pub fn bark(self, r: f32) -> [f32; 3] {
        let t = ((r - BARK_TURNS_M.0) / (BARK_TURNS_M.1 - BARK_TURNS_M.0)).clamp(0.0, 1.0);
        std::array::from_fn(|c| self.kind().twig[c] + (self.kind().bark[c] - self.kind().twig[c]) * t)
    }
    /// Width of a needled twig end (m): needles on both sides at their angle.
    pub fn tuft_w_m(self) -> f32 {
        2.0 * self.kind().needle_m * self.kind().needle_deg.to_radians().sin()
    }
    /// Share of a tuft's outline that its needles cover: random flat needles, all directions.
    pub fn tuft_opacity(self) -> f32 {
        let k = self.kind();
        1.0 - (-k.needles_per_m * k.needle_m * k.needle_w_m * std::f32::consts::FRAC_2_PI / self.tuft_w_m()).exp()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// Among other trees: crown base from the stand's density.
    Stand,
    /// Alone in a meadow or at a road: broad, green nearly to the ground.
    Open,
    /// Standing dead, silver, without needles.
    Snag,
}

/// Planet-fixed address and layer seed of one stand or one tree.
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
        let h = [self.addr[0], self.addr[1], self.addr[2], salt].iter().fold(mix(self.seed ^ 0x5049_434f), |h, v| mix(h ^ v.wrapping_mul(0x9e37_79b9)).wrapping_add(0x6d2b_79f5));
        mix(h)
    }
    /// A normal deviate, cut at 2.5.
    fn normal(&self, salt: u32) -> f32 {
        let mut r = Rng(self.hash(salt));
        ((-2.0 * (1.0 - r.f()).ln()).sqrt() * (std::f32::consts::TAU * r.f()).cos()).clamp(-2.5, 2.5)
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

/// Straight lines through a table of (x, y), in integers; the end values hold beyond the ends.
fn table(t: &[(i64, i64)], x: i64) -> i64 {
    let k = t.partition_point(|p| p.0 <= x);
    if k == 0 {
        t[0].1
    } else if k == t.len() {
        t[k - 1].1
    } else {
        let ((a, y), (b, z)) = (t[k - 1], t[k]);
        y + (z - y) * (x - a) / (b - a)
    }
}

/// One stand: trees of about one age, since most lodgepole stands start after a fire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stand {
    /// Stems per hectare over and under 12.7 cm diameter.
    pub trees: u32,
    pub small: u32,
    /// Live crown length over height, and standing dead stems, of 1,000.
    pub crown: u32,
    pub dead: u32,
}
pub fn stand(p: Pine, key: Key) -> Stand {
    let u = |salt| (key.hash(salt) % 1_000) as i64;
    // Inventory percentiles; the ends below 5% and above 95% are estimates.
    let (trees, small, crown, dead): (&[_], &[_], &[_], &[_]) = match p {
        Pine::Lodgepole => (
            &[(0, 40), (50, 77), (100, 159), (250, 289), (500, 463), (750, 724), (900, 1_060), (950, 1_220), (1_000, 1_800)],
            &[(0, 0), (100, 0), (250, 297), (500, 741), (750, 1_330), (900, 2_670), (950, 3_330), (1_000, 6_000)],
            &[(150, 600), (297, 500), (470, 450), (681, 350), (1_090, 280), (1_800, 180)],
            &[(0, 0), (100, 0), (250, 48), (500, 153), (750, 324), (900, 467), (1_000, 700)],
        ),
        Pine::Ponderosa => (
            &[(0, 20), (50, 33), (100, 43), (250, 78), (500, 139), (750, 238), (900, 338), (950, 431), (1_000, 550)],
            &[(0, 0), (250, 0), (500, 148), (750, 593), (900, 1_480), (950, 1_670), (1_000, 2_500)],
            &[(127, 550), (256, 550), (347, 500)],
            &[(0, 0), (500, 0), (750, 80), (900, 200), (1_000, 350)],
        ),
    };
    let n = table(trees, u(1));
    Stand { trees: n as u32, small: table(small, u(2)) as u32, crown: table(crown, n) as u32, dead: table(dead, u(3)) as u32 }
}

/// Shape of a tree: `open` where it stands alone (decided by the caller's spacing).
pub fn shape(s: &Stand, tree: Key, open: bool) -> Shape {
    if tree.hash(4) % 1_000 < s.dead {
        Shape::Snag
    } else if open {
        Shape::Open
    } else {
        Shape::Stand
    }
}

/// Height (m) of a tree over 12.7 cm: all trees together follow the inventory percentiles, trees
/// of one stand lie .15 (lodgepole) and .23 (ponderosa) of their mean apart.
pub fn height_m(p: Pine, stand: Key, tree: Key) -> f32 {
    let (t, own): ([f32; 9], f32) = match p {
        Pine::Lodgepole => ([4.5, 8.2, 9.5, 11.6, 14.0, 16.5, 18.9, 20.4, 30.0], 0.57),
        Pine::Ponderosa => ([4.0, 6.4, 7.0, 9.1, 12.2, 16.5, 21.0, 22.6, 27.1], 0.55),
    };
    const Q: [f32; 9] = [0.0, 0.05, 0.10, 0.25, 0.50, 0.75, 0.90, 0.95, 1.0];
    let g = (1.0 - own * own).sqrt() * stand.normal(5) + own * tree.normal(6);
    // Normal distribution (logistic form, within .0002).
    let u = 1.0 / (1.0 + (-(0.070_56 * g * g * g + 1.597_6 * g)).exp());
    let k = Q.iter().rposition(|q| *q <= u).unwrap_or(0).min(7);
    t[k] + (t[k + 1] - t[k]) * (u - Q[k]) / (Q[k + 1] - Q[k])
}

/// Width over height of trees that stand alone (photographs).
pub fn open_width(p: Pine) -> f32 {
    match p {
        Pine::Lodgepole => 0.36,
        Pine::Ponderosa => 0.52,
    }
}
/// Crown radius (m) of a tree `h` m tall.
pub fn radius_m(p: Pine, shape: Shape, key: Key, h: f32) -> f32 {
    let sd = match p {
        Pine::Lodgepole => 0.34,
        Pine::Ponderosa => 0.22,
    };
    let mid = if shape == Shape::Open { 0.5 * open_width(p) * h } else { p.kind().radius_m(h) };
    mid * (sd * key.normal(7).clamp(-1.6, 1.6)).exp()
}

/// Crown radius over its largest at `z` (0 crown base, 1 top): near.rs `outline`.
pub fn outline(p: Pine, z: f32) -> f32 {
    let (a, b) = p.kind().profile;
    let f = |z: f32| z.powf(a) * (1.0 - z).powf(b);
    f(z.clamp(0.02, 1.0)) / f(a / (a + b))
}

/// A limb or a twig: a curve from `p[0]` over `p[1]` to `p[2]` (quadratic Bezier).
#[derive(Clone, Copy, Debug)]
pub struct Limb {
    pub p: [[f32; 3]; 3],
    /// Radius at its start and end (m).
    pub r: [f32; 2],
    /// Without needles.
    pub dead: bool,
    pub order: u8,
}
impl Limb {
    pub fn at(&self, t: f32) -> [f32; 3] {
        let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
        std::array::from_fn(|k| a * self.p[0][k] + b * self.p[1][k] + c * self.p[2][k])
    }
    pub fn len(&self) -> f32 {
        (0..4).map(|k| dist(self.at(k as f32 / 4.0), self.at((k + 1) as f32 / 4.0))).sum()
    }
}
fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f32>().sqrt()
}
fn unit(v: [f32; 3]) -> [f32; 3] {
    let l = dist(v, [0.0; 3]).max(1e-6);
    v.map(|x| x / l)
}
/// The needled end of a twig: `len` m back from `tip` along `dir`.
#[derive(Clone, Copy, Debug)]
pub struct Tuft {
    pub tip: [f32; 3],
    pub dir: [f32; 3],
    pub len: f32,
}
pub struct Tree {
    pub h: f32,
    /// Stem radius at breast height (m), crown radius (m), height of the crown base (m).
    pub r_dbh: f32,
    pub radius: f32,
    pub base: f32,
    pub limbs: Vec<Limb>,
    pub tufts: Vec<Tuft>,
}

/// The whole tree. `crown` is the live crown's share of the height of 1,000 ([`Stand::crown`]);
/// a tree in the open takes the record's instead.
pub fn tree(p: Pine, key: Key, shape: Shape, crown: u32, h: f32) -> Tree {
    let k = p.kind();
    let mut rng = Rng(key.hash(8));
    let radius = radius_m(p, shape, key, h);
    let base = h * if shape == Shape::Open { k.base[2] + rng.range(-0.1, 0.1) } else { (1.0 - 0.001 * crown as f32 + rng.range(-0.08, 0.08)).clamp(0.05, 0.9) };
    let r_dbh = 0.5 * k.dbh_over_h * h * rng.range(0.78, 1.35);
    let mut t = Tree { h, r_dbh, radius, base, limbs: Vec::new(), tufts: Vec::new() };
    let live = h - base;
    let phase = [rng.range(0.0, std::f32::consts::TAU), rng.range(0.0, std::f32::consts::TAU)];
    // How far limb masses stand out: ponderosa is built of separate clouds, lodgepole is even.
    let lobes = if p == Pine::Ponderosa { 0.24 } else { 0.08 };
    let whorls = ((live / k.whorl_m) as u32).max(6);
    let mut az = phase[0];
    for w in 0..whorls {
        let n = k.per_whorl.0 + rng.u32() % (k.per_whorl.1 - k.per_whorl.0 + 1);
        for _ in 0..n {
            az += 2.399_963 + rng.range(-0.25, 0.25);
            let z = (w as f32 + rng.range(0.2, 0.8)) / whorls as f32;
            let miss = k.missing.0 + (k.missing.1 - k.missing.0) * z;
            if rng.pick((1_000.0 * miss) as u32) {
                continue;
            }
            let mass = 0.5 * (2.0 * az + 6.0 * z + phase[0]).sin() + 0.5 * (3.0 * az - 13.0 * z + phase[1]).sin();
            let reach = (radius * outline(p, z)).min(k.tip_slope * (1.0 - z) * live) * (1.0 + lobes * mass) * rng.range(0.78, 1.12);
            let up = (k.angle_base + (k.angle_top - k.angle_base) * z).to_radians() + rng.range(-0.1, 0.15);
            limb(p, &mut t, &mut rng, base + z * live, az, reach.max(0.06), up, shape == Shape::Snag);
        }
    }
    // The leader.
    if shape != Shape::Snag {
        t.tufts.push(Tuft { tip: [0.0, 0.0, h], dir: [0.0, 0.0, 1.0], len: k.live_m });
    }
    // Dead limbs under the crown, thin and short.
    let dead = (k.stubs * base / k.whorl_m) as u32;
    for d in 0..dead {
        let z = base * (d as f32 + rng.f()) / dead as f32;
        if z < 0.12 * h {
            continue;
        }
        az += 2.399_963;
        let reach = radius * rng.range(0.15, 0.75) * (z / base).sqrt();
        let up = rng.range(-0.25, 0.20);
        limb(p, &mut t, &mut rng, z, az, reach, up, true);
    }
    t
}

/// A limb whose tip lies `reach` m out at height `z` m (but not above the top).
#[allow(clippy::too_many_arguments)]
fn limb(p: Pine, t: &mut Tree, rng: &mut Rng, z: f32, az: f32, reach: f32, up: f32, dead: bool) {
    let k = p.kind();
    let rise = (reach * up.tan()).min(0.5 * z);
    let (c, s) = (az.cos(), az.sin());
    let foot = [0.0, 0.0, z - rise];
    let bend = [0.6 * reach * c, 0.6 * reach * s, z - rise + 0.6 * rise - (0.12 * k.lift + k.sag) * reach];
    let l = Limb { p: [foot, bend, [reach * c, reach * s, z]], r: [(0.003 + if p == Pine::Ponderosa { 0.013 } else { 0.007 } * reach).min(0.6 * t.r_dbh), 0.002], dead: dead || rng.pick(50), order: 1 };
    t.limbs.push(l);
    twigs(p, &l, t, rng);
}
/// Side twigs of a limb and their own, needles only at the ends.
fn twigs(p: Pine, l: &Limb, t: &mut Tree, rng: &mut Rng) {
    let (k, len) = (p.kind(), l.len());
    if !l.dead {
        let (a, b) = (l.at(0.7), l.p[2]);
        t.tufts.push(Tuft { tip: b, dir: unit([b[0] - a[0], b[1] - a[1], b[2] - a[2]]), len: (k.live_m * rng.range(0.75, 1.25)).min(len) });
    }
    if l.order >= 3 || len < 1.2 * k.live_m {
        return;
    }
    let n = (0.85 * len / k.spacing) as u32;
    let mut side = if rng.u32() & 1 == 0 { 1.0 } else { -1.0 };
    for i in 0..n {
        side = -side;
        // Dead limbs have lost most of their twigs.
        if rng.pick(if l.dead { 700 } else { 100 }) {
            continue;
        }
        let at = 0.15 + 0.85 * (i as f32 + rng.f()) / n as f32;
        let (a, b) = (l.at(at), l.at((at + 0.05).min(1.02)));
        let d = unit([b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
        let flat = unit([d[1] + 1e-5, -d[0], 0.0]);
        let size = (0.45 * len * (1.0 - at) + 0.6 * k.live_m).min(1.0) * rng.range(0.7, 1.2);
        let dir = unit([0.7 * d[0] + 0.7 * side * flat[0], 0.7 * d[1] + 0.7 * side * flat[1], 0.7 * d[2] + rng.range(-0.05, 0.35)]);
        let mid: [f32; 3] = std::array::from_fn(|c| a[c] + 0.55 * size * dir[c]);
        let end = unit([dir[0], dir[1], dir[2] + k.lift * rng.range(0.4, 1.0)]);
        let tip = std::array::from_fn(|c| mid[c] + 0.45 * size * end[c]);
        let twig = Limb { p: [a, mid, tip], r: [(0.002 + 0.006 * size).min(0.7 * l.r[0]), 0.0015], dead: l.dead || rng.pick(40), order: l.order + 1 };
        t.limbs.push(twig);
        twigs(p, &twig, t, rng);
    }
}

/// Trees of 1,000 conifers over 12.7 cm that are this pine: elevation (m), longitude (thousandths
/// of a degree west), slope (percent), aspect (0 north, 1 east, 2 south, 3 west). Integers only.
/// Products of the odds in five Uinta counties; 0 west of 111.5 W, so 0 on the Wasatch front.
pub fn share(p: Pine, elev_m: i32, west: i32, slope: i32, aspect: u32) -> u32 {
    let (elev, lon, face): (&[_], &[_], [i64; 5]) = match p {
        Pine::Lodgepole => (
            &[(1_900, 0), (2_100, 3), (2_300, 24), (2_500, 400), (2_700, 1_179), (2_900, 1_639), (3_100, 898), (3_300, 297), (3_500, 14), (3_600, 0)],
            &[(109_000, 0), (109_250, 11), (109_500, 1_550), (109_750, 2_350), (110_000, 1_250), (110_250, 1_230), (110_500, 1_830), (110_750, 780), (111_000, 360), (111_250, 85), (111_500, 0)],
            [2_200, 750, 540, 1_000, 880],
        ),
        Pine::Ponderosa => (
            &[(1_700, 0), (1_900, 72), (2_100, 72), (2_300, 366), (2_500, 143), (2_700, 3), (2_800, 0)],
            &[(109_000, 0), (109_250, 3_700), (109_500, 3_900), (109_750, 1_350), (110_000, 450), (110_250, 2_700), (110_500, 40), (110_750, 40), (111_000, 0)],
            [1_100, 400, 1_300, 1_100, 800],
        ),
    };
    let f = if slope < 10 { face[0] } else { face[1 + (aspect % 4) as usize] };
    let odds = table(elev, elev_m as i64) * table(lon, west as i64) * f / 1_000_000;
    (1_000 * odds / (1_000 + odds)) as u32
}

/// Far views: mean cover of the crown's circle ([`Tree::radius`]) seen from above, and the shares of
/// needles, barked wood and silver wood in what is seen. Held to the near form by the tests.
#[derive(Clone, Copy, Debug)]
pub struct Far {
    pub cover: f32,
    pub share: [f32; 3],
}
pub fn far(p: Pine, shape: Shape) -> Far {
    match (p, shape) {
        (Pine::Lodgepole, Shape::Stand) => Far { cover: 0.829, share: [0.909, 0.084, 0.007] },
        (Pine::Lodgepole, Shape::Open) => Far { cover: 0.835, share: [0.884, 0.108, 0.008] },
        (Pine::Lodgepole, Shape::Snag) => Far { cover: 0.187, share: [0.0, 0.0, 1.0] },
        (Pine::Ponderosa, Shape::Stand) => Far { cover: 0.635, share: [0.867, 0.125, 0.008] },
        (Pine::Ponderosa, Shape::Open) => Far { cover: 0.667, share: [0.850, 0.141, 0.009] },
        (Pine::Ponderosa, Shape::Snag) => Far { cover: 0.139, share: [0.0, 0.0, 1.0] },
    }
}
fn mean_colour(p: Pine, share: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|c| share[0] * p.kind().needle_refl[c] + share[1] * p.kind().twig[c] + share[2] * SILVER_WOOD[c])
}
/// Mean surface colour of the far crown, before its parts shade each other.
pub fn far_colour(p: Pine, shape: Shape) -> [f32; 3] {
    mean_colour(p, far(p, shape).share)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Pine::*;

    fn key(k: u32) -> Key {
        Key { addr: [k, 77 + k / 7, 2], seed: 9 }
    }
    fn at(v: &mut [f32], q: f32) -> f32 {
        v.sort_by(f32::total_cmp);
        v[(q * (v.len() - 1) as f32) as usize]
    }
    fn near(name: &str, got: f32, want: f32, tol: f32) {
        assert!((got / want - 1.0).abs() < tol, "{name}: {got} for {want}");
    }
    fn sample(p: Pine, s: Shape, k: u32) -> Tree {
        let h = height_m(p, key(k + 50_000), key(k)).min(18.0);
        tree(p, key(k), s, stand(p, key(k + 50_000)).crown, h)
    }

    #[test]
    fn same_address_same_tree() {
        let f = |k| {
            let t = tree(Ponderosa, key(k), Shape::Open, 550, 12.0);
            (t.limbs.len(), t.tufts.iter().map(|t| t.tip[0].to_bits() ^ t.len.to_bits()).fold(0u32, |a, b| a.rotate_left(5) ^ b))
        };
        assert_eq!(f(3), f(3));
        assert_ne!(f(3), f(4));
    }

    #[test]
    fn heights_follow_the_inventory() {
        for (p, want, cv) in [(Lodgepole, [9.5, 14.0, 18.9], 0.15), (Ponderosa, [7.0, 12.2, 21.0], 0.23)] {
            let mut h: Vec<f32> = (0..20_000).map(|k| height_m(p, key(k / 10 + 100_000), key(k))).collect();
            let mut inside: Vec<f32> = h.chunks(10).map(|c| {
                let m = c.iter().sum::<f32>() / 10.0;
                (c.iter().map(|x| (x - m).powi(2)).sum::<f32>() / 9.0).sqrt() / m
            }).collect();
            for (q, w) in [0.1, 0.5, 0.9].iter().zip(want) {
                near("height", at(&mut h, *q), w, 0.05);
            }
            let m = at(&mut inside, 0.5);
            println!("{p:?}: height spread in a stand {m:.3} for {cv}");
            assert!((m - cv).abs() < 0.035, "{p:?} spread in a stand {m}");
        }
    }

    #[test]
    fn stands_follow_the_inventory() {
        for (p, n, small, dead) in [(Lodgepole, [159.0, 463.0, 1_060.0], 741.0, [0.0, 153.0, 467.0]), (Ponderosa, [43.0, 139.0, 338.0], 148.0, [0.0, 0.0, 200.0])] {
            let s: Vec<Stand> = (0..20_000).map(|k| stand(p, key(k))).collect();
            let col = |f: fn(&Stand) -> u32| s.iter().map(|s| f(s) as f32).collect::<Vec<_>>();
            for (i, q) in [0.1, 0.5, 0.9].into_iter().enumerate() {
                near("stems", at(&mut col(|s| s.trees), q), n[i], 0.06);
                assert!((at(&mut col(|s| s.dead), q) - dead[i]).abs() < 12.0);
            }
            near("small stems", at(&mut col(|s| s.small), 0.5), small, 0.08);
        }
        // Denser lodgepole stands carry shorter crowns: 50% of the height at 297, 28% at 1,090.
        let crown = |lo, hi| {
            let mut v: Vec<f32> = (0..20_000).map(|k| stand(Lodgepole, key(k))).filter(|s| (lo..hi).contains(&s.trees)).map(|s| s.crown as f32).collect();
            at(&mut v, 0.5)
        };
        near("thin stand", crown(280, 315), 500.0, 0.04);
        near("dense stand", crown(1_000, 1_180), 280.0, 0.04);
        let dead = (0..20_000).filter(|&k| shape(&stand(Lodgepole, key(k)), key(k + 7), false) == Shape::Snag).count();
        assert!((0.17..0.30).contains(&(dead as f32 / 20_000.0)), "dead {dead}");
    }

    /// Width at five heights of the crown over the largest, and width over height.
    #[test]
    fn crowns_have_the_measured_outline() {
        const Z: [f32; 5] = [0.9, 0.8, 0.6, 0.4, 0.2];
        for (p, want) in [(Lodgepole, [0.24, 0.45, 0.73, 0.93, 1.0]), (Ponderosa, Z.map(|z| outline(Ponderosa, z)))] {
            let (mut w, mut wide) = ([0.0f32; 5], Vec::new());
            for k in 0..1_000 {
                let t = sample(p, Shape::Open, k);
                let half = 0.5 * p.tuft_w_m();
                let slab = |lo: f32, hi: f32| {
                    let r = t.tufts.iter().filter(|f| (lo..hi).contains(&((f.tip[2] - t.base) / (t.h - t.base)))).fold((0.0f32, 0.0f32), |r, f| (r.0.min(f.tip[0]), r.1.max(f.tip[0])));
                    r.1 - r.0 + 2.0 * half
                };
                let max = (0..10).map(|i| slab(0.1 * i as f32, 0.1 * (i + 1) as f32)).fold(0.0, f32::max);
                Z.iter().zip(&mut w).for_each(|(z, w)| *w += slab(z - 0.05, z + 0.05) / max / 1_000.0);
                wide.push(max / t.h);
            }
            let wide = at(&mut wide, 0.5);
            println!("{p:?}: widths at {Z:?} {w:.2?} for {want:.2?}; width/height {wide:.2} for {}", open_width(p));
            for i in 0..5 {
                assert!((w[i] - want[i]).abs() < 0.12, "{p:?} at {}: {} for {}", Z[i], w[i], want[i]);
            }
            near("width over height", wide, open_width(p), 0.12);
        }
        // In a stand the median tree has the crown radius of the inventory's equation.
        for (p, r) in [(Lodgepole, 0.145 * 14f32.powf(0.73)), (Ponderosa, 0.348 * 14f32.powf(0.73))] {
            let mut v: Vec<f32> = (0..4_000).map(|k| radius_m(p, Shape::Stand, key(k), 14.0)).collect();
            near("radius", at(&mut v, 0.5), r, 0.04);
        }
    }

    #[test]
    fn needles_and_tufts_follow_the_table() {
        near("lodgepole tuft", Lodgepole.tuft_w_m(), 0.078, 0.02);
        near("ponderosa tuft", Ponderosa.tuft_w_m(), 0.17, 0.02);
        println!("tuft opacity {:.2} {:.2}", Lodgepole.tuft_opacity(), Ponderosa.tuft_opacity());
        for p in [Lodgepole, Ponderosa] {
            let (mut n, mut len) = (0, 0.0);
            for k in 0..1_000 {
                let t = sample(p, Shape::Stand, k);
                n += t.tufts.len();
                len += t.tufts.iter().map(|t| t.len).sum::<f32>();
                assert!(t.tufts.iter().all(|f| f.tip[2] <= t.h + 0.3 && f.tip[2] > 0.0));
                assert!(sample(p, Shape::Snag, k).tufts.is_empty());
            }
            println!("{p:?}: {} tufts a stand tree, needled length {:.3}", n / 1_000, len / n as f32);
            assert!((0.7..1.05).contains(&(len / n as f32 / p.kind().live_m)));
        }
    }

    #[test]
    fn they_grow_in_the_uinta_and_not_on_the_wasatch_front() {
        for p in [Lodgepole, Ponderosa] {
            for e in 0..40 {
                assert_eq!(share(p, 100 * e, 111_700, 20, 2), 0);
            }
        }
        // High Uinta, average ground: the inventory's .54, .62 and .47 within a tenth or so.
        let mean = |p, e| [(5, 0), (20, 0), (20, 1), (20, 2), (20, 3)].iter().map(|&(s, a)| share(p, e, 110_250, s, a)).sum::<u32>() / 5;
        for (e, want) in [(2_700, 541), (2_900, 621), (3_100, 473), (2_500, 286)] {
            println!("lodgepole at {e} m: {} for {want}", mean(Lodgepole, e));
            assert!(mean(Lodgepole, e).abs_diff(want) < 110);
        }
        assert!(share(Ponderosa, 2_300, 109_500, 20, 2) > 400 && share(Ponderosa, 2_900, 109_500, 20, 2) == 0);
        for e in (1_700..3_600).step_by(50) {
            for w in (109_000..111_500).step_by(50) {
                assert!(share(Lodgepole, e, w, 5, 0) + share(Ponderosa, e, w, 5, 0) <= 1_000);
            }
        }
    }

    /// Pixels (needles, bark, silver) seen from above; tufts let light through their needles.
    fn from_above(p: Pine, t: &Tree) -> [usize; 3] {
        const PX: f32 = 0.10;
        let half = 1.5 * t.radius + 0.3;
        let w = (2.0 * half / PX) as usize;
        let mut pic = vec![(f32::MIN, 0u8); w * w];
        let solid = (1_000.0 * p.tuft_opacity()) as u32;
        let mut line = |a: [f32; 3], b: [f32; 3], r: f32, id: u8, salt: u32| {
            let c = |v: f32| (((v + half) / PX).max(0.0) as usize).min(w);
            for j in c(a[1].min(b[1]) - r)..c(a[1].max(b[1]) + r + PX) {
                for i in c(a[0].min(b[0]) - r)..c(a[0].max(b[0]) + r + PX) {
                    let q = [(i as f32 + 0.5) * PX - half, (j as f32 + 0.5) * PX - half];
                    let d = [b[0] - a[0], b[1] - a[1]];
                    let s = (((q[0] - a[0]) * d[0] + (q[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-9)).clamp(0.0, 1.0);
                    let z = a[2] + (b[2] - a[2]) * s;
                    let o = &mut pic[j * w + i];
                    if (q[0] - a[0] - d[0] * s).powi(2) + (q[1] - a[1] - d[1] * s).powi(2) < r * r && z > o.0 && (id != 1 || mix(salt ^ mix((j * w + i) as u32)) % 1_000 < solid) {
                        *o = (z, id);
                    }
                }
            }
        };
        for l in &t.limbs {
            // Short pieces keep the boxes that are searched small.
            let n = (l.len() / 0.25).ceil().max(2.0);
            for k in 0..n as u32 {
                let r = l.r[0] + (l.r[1] - l.r[0]) * (k as f32 + 0.5) / n;
                line(l.at(k as f32 / n), l.at((k + 1) as f32 / n), r, if l.dead { 3 } else { 2 }, 0);
            }
        }
        for (i, f) in t.tufts.iter().enumerate() {
            line(std::array::from_fn(|k| f.tip[k] - f.dir[k] * f.len), f.tip, 0.5 * p.tuft_w_m(), 1, i as u32);
        }
        [1, 2, 3].map(|id| pic.iter().filter(|q| q.1 == id).count())
    }

    #[test]
    fn far_mean_is_the_near_mean() {
        const PX: f32 = 0.10;
        let cases = [Lodgepole, Ponderosa].into_iter().flat_map(|p| [Shape::Stand, Shape::Open, Shape::Snag].map(|s| (p, s)));
        let work = cases.map(|(p, s)| {
            std::thread::spawn(move || {
                let (mut seen, mut circle) = ([0usize; 3], 0.0);
                for k in 0..1_000 {
                    let t = sample(p, s, k);
                    from_above(p, &t).iter().zip(&mut seen).for_each(|(a, b)| *b += a);
                    circle += std::f32::consts::PI * (t.radius / PX).powi(2);
                }
                let all = seen.iter().sum::<usize>() as f32;
                let near = Far { cover: all / circle, share: seen.map(|n| n as f32 / all) };
                println!("{p:?} {s:?}: cover {:.3}, share {:.3?}", near.cover, near.share);
                let (a, b) = (far_colour(p, s), mean_colour(p, near.share));
                [far(p, s).cover / near.cover, a[0] / b[0], a[1] / b[1], a[2] / b[2]].map(|v| v - 1.0)
            })
        });
        let off: Vec<[f32; 4]> = work.collect::<Vec<_>>().into_iter().map(|w| w.join().unwrap()).collect();
        assert!(off.iter().flatten().all(|v| v.abs() < 0.03), "cover, red, green, blue off by {off:.3?}");
    }
}
