//! Utah juniper (Juniperus osteosperma, JUOS) and Rocky Mountain juniper (J. scopulorum, JUSC2).
//!
//! Numbers, sources and the wiring: docs/research/species/junipers.md. [`KIND_UTAH`] and
//! [`KIND_ROCKY`] are the records of the shared grower. What a record cannot say is here: the
//! size and stem count of one plant as measured ([`plant`]), its several stems, lobes of tufts and
//! dead limbs ([`grow`]), where the two grow ([`grows_utah`], [`grows_rocky`]) and how far apart
//! ([`stands`]).
//!
//! Pure functions of (integer address, seed). Counts and choices come from integers only; the
//! positions are floats. Tree-local metres, x east, y north, z up, foot at the origin.

#[path = "kind.rs"]
pub mod kind;
use kind::ConiferKind;

/// Round, low, many-stemmed bush-tree, as wide as tall, foliage to the ground.
pub const KIND_UTAH: ConiferKind = ConiferKind {
    name: "Utah juniper",
    symbol: "JUOS",
    height_m: (2.4, 3.7, 5.5),
    belt_m: (1_450.0, 1_600.0, 1_950.0, 2_350.0),
    width: (1.197, 0.315),
    profile: (0.18, 0.35),
    tip_slope: 3.0,
    base: [0.20, 0.05, 0.01, 0.01],
    whorl_m: 0.18,
    per_whorl: (2, 3),
    angle_top: 65.0,
    angle_base: 5.0,
    missing: (0.15, 0.08),
    stubs: 0.8,
    dbh_over_h: 0.034,
    stems: (1, 8),
    sag: 0.10,
    lift: 0.35,
    spacing: 0.030,
    hang: 0.0,
    live_m: 0.45,
    needle_m: 0.020,
    needle_w_m: 0.0018,
    needles_per_m: 250.0,
    needle_deg: 40.0,
    comb: 0.0,
    round: 1.0,
    needle_refl: [0.116, 0.114, 0.049],
    needle_under: [0.116, 0.114, 0.049],
    needle_trans: [0.010, 0.015, 0.0],
    bark: [0.20, 0.17, 0.14],
    bark_inner: [0.15, 0.09, 0.06],
    twig: [0.13, 0.09, 0.06],
    cone: [0.20, 0.21, 0.24],
    furrow_m: 0.006,
    cone_m: 0.010,
    cone_up: 0.0,
};

/// Narrower cone on one stem, fine sprays that droop, green to blue-grey from plant to plant.
pub const KIND_ROCKY: ConiferKind = ConiferKind {
    name: "Rocky Mountain juniper",
    symbol: "JUSC2",
    height_m: (3.7, 6.1, 9.1),
    belt_m: (1_700.0, 1_950.0, 2_350.0, 2_650.0),
    width: (0.699, 0.495),
    profile: (0.20, 0.66),
    tip_slope: 1.2,
    base: [0.22, 0.05, 0.01, 0.01],
    whorl_m: 0.20,
    per_whorl: (2, 3),
    angle_top: 50.0,
    angle_base: 0.0,
    missing: (0.12, 0.05),
    stubs: 0.5,
    dbh_over_h: 0.032,
    stems: (1, 3),
    sag: 0.35,
    lift: 0.10,
    spacing: 0.035,
    hang: 0.45,
    live_m: 0.90,
    needle_m: 0.018,
    needle_w_m: 0.0011,
    needles_per_m: 300.0,
    needle_deg: 40.0,
    comb: 0.3,
    round: 1.0,
    needle_refl: [0.087, 0.099, 0.060],
    needle_under: [0.087, 0.099, 0.060],
    needle_trans: [0.010, 0.015, 0.0],
    bark: [0.15, 0.11, 0.085],
    bark_inner: [0.15, 0.08, 0.05],
    twig: [0.13, 0.08, 0.055],
    cone: [0.14, 0.17, 0.25],
    furrow_m: 0.004,
    cone_m: 0.0075,
    cone_up: 0.0,
};

/// Rocky Mountain juniper's two ends of leaf wax: green plants and blue-grey ones (without gloss).
pub const ROCKY_GREEN: [f32; 3] = [0.089, 0.099, 0.040];
pub const ROCKY_BLUE: [f32; 3] = [0.084, 0.098, 0.080];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Utah,
    Rocky,
}

impl Which {
    pub fn kind(self) -> &'static ConiferKind {
        match self {
            Which::Utah => &KIND_UTAH,
            Which::Rocky => &KIND_ROCKY,
        }
    }

    fn m(self) -> &'static Measured {
        match self {
            Which::Utah => &UTAH,
            Which::Rocky => &ROCKY,
        }
    }
}

/// FIA trees over 12.7 cm at the root collar, twelve Wasatch counties. Tables are quantiles at
/// 2, 10, 20 .. 90, 98%, in integers, so that every machine reads the same plant.
struct Measured {
    height_cm: [i32; 11],
    /// Root collar diameter (cm) is drc.0 h^drc.1 times this (per mille).
    drc: (f32, f32),
    drc_spread: [i32; 11],
    /// Crown width (m) is wide.0 drc^wide.1 times this (per mille).
    wide: (f32, f32),
    wide_spread: [i32; 11],
    /// Height of the lowest foliage over tree height (per mille).
    base: [i32; 11],
    /// Share of plants with at most 1, 2, .. 12 stems (of 65,536).
    stems: [u32; 12],
}

const UTAH: Measured = Measured {
    height_cm: [183, 244, 274, 305, 335, 366, 396, 427, 488, 549, 732],
    drc: (13.26, 0.509),
    drc_spread: [510, 620, 690, 780, 860, 960, 1070, 1210, 1410, 1790, 2400],
    wide: (0.452, 0.639),
    wide_spread: [750, 853, 930, 970, 1000, 1030, 1060, 1080, 1100, 1130, 1160],
    base: [10, 10, 10, 10, 20, 50, 50, 50, 100, 200, 400],
    stems: [18484, 28720, 36815, 43762, 49367, 53516, 56529, 58937, 60720, 62062, 63056, 65536],
};
const ROCKY: Measured = Measured {
    height_cm: [274, 366, 457, 518, 549, 610, 671, 732, 792, 914, 1067],
    drc: (7.62, 0.669),
    drc_spread: [560, 670, 750, 820, 880, 960, 1050, 1160, 1300, 1580, 2110],
    wide: (0.290, 0.762),
    wide_spread: [720, 840, 920, 965, 1000, 1030, 1060, 1090, 1120, 1150, 1180],
    base: [10, 10, 10, 10, 20, 50, 60, 110, 150, 220, 370],
    stems: [47054, 53215, 56492, 58589, 60293, 61210, 62390, 62783, 63438, 63569, 63963, 65536],
};

/// Mean crown area (m^2, top view) of [`plant`]s: the far view's number.
pub const MEAN_CROWN_AREA_M2: [f32; 2] = [12.1, 11.1];
/// Share of the crown's outline seen from above that tufts cover.
pub const TOP_FILL: [f32; 2] = [0.84, 0.926];
/// Projected leaf area over crown area.
pub const CROWN_LAI: [f32; 2] = [5.6, 5.6];

/// pcg3d (Jarzynski and Olano 2020), as in procgen-core.
fn pcg3d(mut v: [u32; 3]) -> [u32; 3] {
    for x in &mut v {
        *x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    }
    let mix = |v: &mut [u32; 3]| {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    };
    mix(&mut v);
    for x in &mut v {
        *x ^= *x >> 16;
    }
    mix(&mut v);
    v
}

/// Uniform in [0, 1) from a hash.
fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// Quantile table read at `h`, in integers.
fn quantile(t: &[i32; 11], h: u32) -> i32 {
    let p = ((h >> 16) * 1000 >> 16) as i32;
    let at = |k: usize| if k == 0 { 20 } else if k == 10 { 980 } else { 100 * k as i32 };
    if p <= at(0) {
        return t[0];
    }
    for k in 0..10 {
        if p < at(k + 1) {
            return t[k] + (t[k + 1] - t[k]) * (p - at(k)) / (at(k + 1) - at(k));
        }
    }
    t[10]
}

/// One plant's size, as measured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plant {
    pub which: Which,
    pub height_m: f32,
    /// Crown radii along `yaw` and across it (m).
    pub radii: [f32; 2],
    pub yaw: f32,
    /// Lowest foliage (m).
    pub base_m: f32,
    /// Diameter at the root collar: of several stems, the root of the summed squares (m).
    pub drc_m: f32,
    pub stems: u32,
    pub tufts: u32,
    pub dead: u32,
    /// Leaf colour of this plant (reflectance without gloss).
    pub leaf: [f32; 3],
    seed: [u32; 3],
}

impl Plant {
    pub fn crown_area_m2(&self) -> f32 {
        std::f32::consts::PI * self.radii[0] * self.radii[1]
    }
    pub fn leaf_area_m2(&self) -> f32 {
        CROWN_LAI[self.which as usize] * self.crown_area_m2()
    }
    /// Crown radius over its largest at height `z` (m).
    pub fn outline(&self, z: f32) -> f32 {
        let k = self.which.kind();
        let (a, b) = k.profile;
        let t = ((z - self.base_m) / (self.height_m - self.base_m)).clamp(0.02, 1.0);
        let f = |t: f32| t.powf(a) * (1.0 - t).max(0.0).powf(b);
        let r = (self.radii[0] * self.radii[1]).sqrt();
        (f(t) / f(a / (a + b))).min(k.tip_slope * (self.height_m - z).max(0.0) / r)
    }
}

/// The plant at an integer address.
pub fn plant(which: Which, address: [u32; 3], seed: u32) -> Plant {
    let m = which.m();
    let h = pcg3d([address[0] ^ seed, address[1], address[2] ^ (which as u32 + 1).wrapping_mul(0x9e37_79b9)]);
    let g = pcg3d([h[2] ^ 0x4a55, h[0], h[1]]);
    let e = pcg3d([g[1], g[2] ^ 0x4e49, g[0]]);
    let height_cm = quantile(&m.height_cm, h[0]);
    let thick = quantile(&m.drc_spread, h[1]);
    let wide = quantile(&m.wide_spread, h[2]);
    let height_m = height_cm as f32 * 0.01;
    let drc_cm = (m.drc.0 * height_m.powf(m.drc.1) * thick as f32 * 0.001).max(12.7);
    let width = m.wide.0 * drc_cm.powf(m.wide.1) * wide as f32 * 0.001;
    // Longest over shortest crown diameter 1.19 to 1.38 (Miller et al. 1981).
    let oval = (1.05 + 0.40 * unit(g[0])).sqrt();
    let s = g[1] >> 16;
    let stems = 1 + m.stems.iter().take_while(|&&c| s >= c).count().min(11) as u32;
    // Crown surface grows as height x width: h^1.5 and the spread of the diameter, in integers.
    let surface = (height_cm as u32 * (height_cm as u32).isqrt() / 10) * (300 + 7 * thick as u32 / 10) / 1000;
    let tufts = (surface * if which == Which::Utah { 10 } else { 7 } / 17).clamp(64, 1600) / 8 * 8;
    let dead = match which {
        Which::Utah => 1 + (g[2] >> 16) % 4 + if thick > 1200 { 3 } else { 0 },
        Which::Rocky => (g[2] >> 16) % 3,
    };
    let bright = 0.85 + 0.30 * unit(e[0]);
    let wax = unit(e[1]);
    let leaf = std::array::from_fn(|c| {
        bright * if which == Which::Utah { KIND_UTAH.needle_refl[c] } else { ROCKY_GREEN[c] + (ROCKY_BLUE[c] - ROCKY_GREEN[c]) * wax }
    });
    Plant {
        which,
        height_m,
        radii: [0.5 * width * oval, 0.5 * width / oval],
        yaw: std::f32::consts::TAU * unit(e[2]),
        base_m: height_m * quantile(&m.base, g[2].rotate_left(16)) as f32 * 0.001,
        drc_m: drc_cm * 0.01,
        stems,
        tufts,
        dead,
        leaf,
        seed: e,
    }
}

type V = [f32; 3];
fn add(a: V, b: V, s: f32) -> V {
    std::array::from_fn(|k| a[k] + b[k] * s)
}
fn sub(a: V, b: V) -> V {
    add(a, b, -1.0)
}
fn len(a: V) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}
fn norm(a: V) -> V {
    let l = len(a).max(1e-6);
    a.map(|v| v / l)
}

/// Bark tube: a polyline with a radius at every point.
#[derive(Clone, Debug)]
pub struct Wood {
    pub pts: Vec<V>,
    pub radii: Vec<f32>,
    pub dead: bool,
}

/// A dense tuft of scale-leaved twiglets at the end of a limb.
#[derive(Clone, Copy, Debug)]
pub struct Tuft {
    pub centre: V,
    pub radius: f32,
    /// Way its twiglets point: up and out (Utah), out and down (Rocky).
    pub axis: V,
    /// Projected leaf area (m^2).
    pub leaf_m2: f32,
    /// Limb it sits on (index into [`Tree::limbs`]).
    pub limb: u32,
}

pub struct Tree {
    /// Stems from the root collar, then the forks of trees with one to three stems.
    pub stems: Vec<Wood>,
    pub limbs: Vec<Wood>,
    pub dead: Vec<Wood>,
    pub tufts: Vec<Tuft>,
}

/// A curved piece of wood from `a` to `b`, bowed by `bow`, with small kinks.
fn wood(a: V, b: V, bow: V, r: [f32; 2], n: usize, kink: f32, dead: bool, seed: [u32; 3]) -> Wood {
    let l = len(sub(b, a));
    let mut pts = Vec::with_capacity(n + 1);
    let mut radii = Vec::with_capacity(n + 1);
    for k in 0..=n {
        let t = k as f32 / n as f32;
        let h = pcg3d([seed[0] ^ k as u32, seed[1], seed[2]]);
        let inner = if k == 0 || k == n { 0.0 } else { kink * l };
        let j: V = std::array::from_fn(|c| (unit(h[c]) - 0.5) * inner);
        pts.push(add(add(add(a, sub(b, a), t), bow, 4.0 * t * (1.0 - t)), j, 1.0));
        radii.push(r[0] + (r[1] - r[0]) * t);
    }
    Wood { pts, radii, dead }
}

fn along(w: &Wood, t: f32) -> (V, f32) {
    let n = w.pts.len() - 1;
    let x = (t.clamp(0.0, 1.0) * n as f32).min(n as f32 - 1e-3);
    let (k, f) = (x as usize, x.fract());
    (add(w.pts[k], sub(w.pts[k + 1], w.pts[k]), f), w.radii[k] + (w.radii[k + 1] - w.radii[k]) * f)
}

/// Tufts on one limb.
const LOBE: u32 = 8;
const GOLDEN: f32 = 2.399_963;

/// Grows the plant's wood and tufts.
pub fn grow(p: &Plant) -> Tree {
    let tau = std::f32::consts::TAU;
    let utah = p.which == Which::Utah;
    let rnd = |salt: u32, i: u32| pcg3d([p.seed[0] ^ i, p.seed[1] ^ salt.wrapping_mul(0x9e37_79b9), p.seed[2]]);
    // Point of the crown's outline at azimuth `az` and height `z`, `s` of the way out.
    let shell = |az: f32, z: f32, s: f32| -> V {
        let q = p.outline(z) * s;
        let (x, y) = (p.radii[0] * q * (az - p.yaw).cos(), p.radii[1] * q * (az - p.yaw).sin());
        let (sn, cs) = p.yaw.sin_cos();
        [x * cs - y * sn, x * sn + y * cs, z]
    };

    // Stems: the collar's cross section is shared out (FIA adds the squares). A Utah juniper with
    // one to three stems forks low instead; a Rocky Mountain juniper keeps a stem to the top.
    let n = p.stems;
    let share: Vec<f32> = (0..n).map(|i| 0.5 + unit(rnd(1, i)[0])).collect();
    let sum: f32 = share.iter().map(|v| v * v).sum::<f32>().sqrt();
    let az0 = tau * unit(rnd(2, 0)[0]);
    let forks = if utah && n < 4 { 2 + rnd(3, 0)[0] % 2 + (n == 1) as u32 } else { 1 };
    let axes = n * forks;
    let mut stems = Vec::new();
    let mut tips = Vec::new();
    for i in 0..n {
        let h = rnd(4, i);
        let az = az0 + tau * (i as f32 + 0.5 * unit(h[0])) / n as f32;
        let r = 0.5 * p.drc_m * share[i as usize] / sum;
        let foot = if n == 1 { [0.0; 3] } else { [az.cos() * 0.5 * p.drc_m, az.sin() * 0.5 * p.drc_m, 0.0] };
        let trunk = (forks > 1).then(|| {
            // The fork sits just above the ground, higher where the foliage starts higher.
            let z = (0.06 + 0.12 * unit(h[1])) * p.height_m + 0.5 * p.base_m;
            let lean = 0.35 * z * unit(h[2]);
            wood(add(foot, [0.0, 0.0, -0.25], 1.0), [foot[0] + az.cos() * lean, foot[1] + az.sin() * lean, z], [0.0; 3], [r * 1.1, r * 0.9], 4, 0.05, false, h)
        });
        let start = trunk.as_ref().map_or(add(foot, [0.0, 0.0, -0.25], 1.0), |t| t.pts[4]);
        stems.extend(trunk);
        for f in 0..forks {
            let k = i * forks + f;
            let g = rnd(5, k);
            let (az, z, out) = if utah {
                (az0 + tau * (k as f32 + 0.6 * unit(g[0])) / axes as f32, p.height_m * (0.70 + 0.22 * unit(g[1])), 0.25 + 0.45 * unit(g[2]))
            } else if k == 0 {
                (az0, p.height_m * 0.985, 0.0)
            } else {
                (az, p.height_m * (0.55 + 0.35 * unit(g[1])), 0.25 + 0.3 * unit(g[2]))
            };
            let tip = shell(az, z, out);
            // Spreads first, then turns up to the light.
            let bow = [0.18 * tip[0], 0.18 * tip[1], -0.05 * z * (out > 0.0) as u32 as f32];
            let r = if forks > 1 { 0.9 * r / (forks as f32).sqrt() } else { r * 1.1 };
            tips.push(stems.len());
            stems.push(wood(start, tip, bow, [r, (0.15 * r).max(0.004)], 8, if utah { 0.06 } else { 0.015 }, false, g));
        }
    }

    // Lobes of foliage, each on its own limb: golden angle round the crown, stratified in height.
    let lobes = p.tufts / LOBE;
    let crown = p.height_m - p.base_m;
    let surface: f32 = (0..32).map(|k| p.outline(p.base_m + crown * (k as f32 + 0.5) / 32.0)).sum::<f32>() / 32.0 * tau * (p.radii[0] * p.radii[1]).sqrt() * crown + 0.6 * p.crown_area_m2();
    let tuft_r = (1.35 * surface / (std::f32::consts::PI * p.tufts as f32)).sqrt();
    let lobe_r = (1.1 * surface / (std::f32::consts::PI * lobes as f32)).sqrt();
    // Heights at equal crown surface.
    let mut cum = [0.0f32; 33];
    for k in 0..32 {
        cum[k + 1] = cum[k] + p.outline(p.base_m + crown * (k as f32 + 0.5) / 32.0).max(0.15);
    }
    let mut limbs = Vec::new();
    let mut tufts = Vec::new();
    for l in 0..lobes {
        let h = rnd(6, l);
        let k = l % axes;
        // A lobe belongs to one stem and stands in its sector.
        let az = if utah && axes > 2 { az0 + tau * (k as f32 + 0.3 + 1.2 * (unit(h[0]) - 0.5)) / axes as f32 } else { az0 + l as f32 * GOLDEN + 0.5 * unit(h[0]) };
        // Bit-reversed order within each stem, so that its lobes run from the ground to the top.
        let turn = (l / axes).reverse_bits().wrapping_add(k.wrapping_mul(0x9e37_79b9));
        let x = (unit(turn) + 0.6 / lobes as f32 * unit(h[1])).min(0.999) * cum[32];
        let row = (1..32).take_while(|&k| cum[k] < x).count();
        let z = p.base_m + crown * (row as f32 + ((x - cum[row]) / (cum[row + 1] - cum[row])).clamp(0.0, 1.0)) / 32.0;
        let z = z.clamp(p.base_m + 0.5 * tuft_r, p.height_m - 0.5 * tuft_r);
        // Some lobes stand out, others stay back: the outline is lumpy.
        let reach = 0.80 + 0.20 * unit(h[2]);
        let end = shell(az, z, 0.78 * reach);
        // A Utah limb climbs outward; a Rocky Mountain limb leaves level, higher on the stem below.
        let axis = &stems[tips[if utah { k } else { 0 } as usize]];
        let away = len([end[0], end[1], 0.0]);
        let from = (z - if utah { 0.6 } else { 0.25 } * away) / axis.pts[8][2];
        let (a, wide) = along(axis, from.clamp(0.10, 0.97));
        let long = len(sub(end, a));
        let r0 = (0.004 + 0.008 * long).min(0.7 * wide);
        let bow = [0.0, 0.0, if utah { -0.10 } else { 0.08 } * long];
        limbs.push(wood(a, end, bow, [r0, 0.0025f32.min(r0)], 5, if utah { 0.07 } else { 0.03 }, false, h));
        for j in 0..LOBE {
            let g = rnd(7, l * LOBE + j);
            let e = rnd(8, l * LOBE + j);
            let (s, c) = (j as f32 * GOLDEN + unit(g[0])).sin_cos();
            let d = lobe_r * ((j as f32 + 0.5 + 0.4 * unit(g[1])) / LOBE as f32).sqrt();
            let zt = (z + d * s).clamp(p.base_m + 0.4 * tuft_r, p.height_m - 0.45 * tuft_r);
            let round = (p.radii[0] * p.radii[1]).sqrt() * p.outline(zt);
            let azt = az + d * c / round.max(0.5 * lobe_r);
            // The tuft's outer side touches the outline.
            let s = ((reach + 0.10 * (unit(g[2]) - 0.5)) - 0.75 * tuft_r / round.max(tuft_r)).max(0.0);
            let centre = shell(azt, zt, s);
            let out = norm([centre[0], centre[1], 0.0]);
            let up = if utah { 0.9 } else { -0.55 } + 0.6 * (unit(e[0]) - 0.5) + if utah { 0.0 } else { 1.8 * ((zt / p.height_m) - 0.8).max(0.0) };
            tufts.push(Tuft { centre, radius: tuft_r * (0.85 + 0.30 * unit(e[1])), axis: norm([out[0], out[1], up]), leaf_m2: p.leaf_area_m2() / p.tufts as f32, limb: l });
        }
    }

    // Dead limbs: bare, grey, low on the stems, some as long as the crown is wide.
    let dead = (0..p.dead)
        .map(|i| {
            let h = rnd(9, i);
            let az = tau * unit(h[0]);
            let axis = &stems[tips[(rnd(10, i)[0] % if utah { axes } else { 1 }) as usize]];
            let (a, wide) = along(axis, 0.12 + 0.35 * unit(h[1]));
            let z = (a[2] + p.height_m * (0.05 + 0.35 * unit(h[2]))).min(0.8 * p.height_m);
            let r0 = 0.65 * wide;
            wood(a, shell(az, z.max(p.base_m), 0.55 + 0.5 * unit(rnd(11, i)[0])), [0.0, 0.0, -0.08 * z], [r0, 0.15 * r0], 7, 0.10, true, h)
        })
        .collect();
    Tree { stems, limbs, dead, tufts }
}

/// Table of (elevation, value), straight between its rows, in integers.
fn by_elevation(t: &[(i32, i32)], e: i32) -> i32 {
    if e <= t[0].0 {
        return t[0].1;
    }
    for w in t.windows(2) {
        if e < w[1].0 {
            return w[0].1 + (w[1].1 - w[0].1) * (e - w[0].0) / (w[1].0 - w[0].0);
        }
    }
    t[t.len() - 1].1
}

/// Utah junipers per mille of the conifers at a point of the Wasatch front and the Oquirrhs.
/// `south`: 1 faces south, -1 north. Inside a pinyon-juniper community use [`WOODLAND`] instead.
pub fn grows_utah(elev_m: f32, slope_deg: f32, south: f32, _ridge: f32, _rock: bool) -> u32 {
    // Elevation shifts with the sun: the north side has at 1,950 m what the south side has at 2,200.
    let e = elev_m.round() as i32 - (110.0 * south.clamp(-1.0, 1.0)).round() as i32;
    let p = by_elevation(&[(1450, 950), (1600, 900), (1725, 850), (1875, 640), (2025, 520), (2175, 230), (2325, 30), (2475, 5), (2600, 0)], e);
    // Over 30 degrees two fifths of the share on gentler ground.
    let s = by_elevation(&[(25, 100), (35, 40)], slope_deg.round() as i32);
    (p * s / 100) as u32
}

/// Rocky Mountain junipers per mille of the conifers at a point.
pub fn grows_rocky(elev_m: f32, _slope_deg: f32, south: f32, _ridge: f32, rock: bool) -> u32 {
    let e = elev_m.round() as i32;
    let p = by_elevation(&[(1600, 5), (1725, 10), (1875, 50), (2025, 70), (2175, 100), (2325, 85), (2475, 30), (2625, 8), (2775, 1), (2850, 0)], e);
    // Above 2,000 m four times as many on south slopes as on north slopes.
    let sun = if e > 2000 { (600.0 * south.clamp(-1.0, 1.0)).round() as i32 } else { 0 };
    (p * (1000 + sun) / 1000 * if rock { 3 } else { 2 } / 2) as u32
}

/// Pinyon-juniper woodland: Utah and Rocky Mountain juniper per mille, pinyon counted in with
/// them by share because it has no kind of its own.
pub const WOODLAND: [u32; 2] = [937, 63];

/// Whether a lattice cell of `cell_dm2` (dm^2) holds a tree, for a mean canopy cover (per mille),
/// from the cell's hash. Overlap of neighbours is allowed for.
pub fn stands(which: Which, hash: u32, cover_permille: u32, cell_dm2: u32) -> bool {
    let c = cover_permille.min(600) as u64;
    let area = [1210u64, 1110][which as usize];
    // Crown area to draw per ground (parts per million): a jittered lattice overlaps less than
    // scattered points, fitted with the test below.
    let m = 1000 * c + 3 * c * c / 10;
    (hash as u64) < (m * cell_dm2 as u64 * 4295 / area).min(u32::MAX as u64)
}

/// Mean colour of a crown seen from far: a deep volume of leaves of albedo `refl + trans`
/// (two-stream, as `crown_reflectance` of the stand).
pub fn crown_rgb(refl: [f32; 3], trans: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|c| {
        let g = (1.0 - refl[c] - trans[c]).max(0.0).sqrt();
        (1.0 - g) / (1.0 + g)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOTH: [Which; 2] = [Which::Utah, Which::Rocky];

    fn plants(w: Which, n: u32) -> Vec<Plant> {
        (0..n).map(|i| plant(w, [i, i / 7, 3], 11)).collect()
    }
    fn pct(mut v: Vec<f32>, p: f32) -> f32 {
        v.sort_by(f32::total_cmp);
        v[(p * (v.len() - 1) as f32) as usize]
    }
    fn near(a: f32, b: f32, tol: f32, what: &str) {
        assert!((a / b - 1.0).abs() < tol, "{what}: {a} against {b}");
    }

    /// FIA, trees over 12.7 cm (docs/research/species/junipers.md).
    #[test]
    fn sizes_are_the_measured_ones() {
        // 10, 50, 90% of height, crown width, width over height, collar diameter (cm).
        let table = [[[2.44, 3.66, 5.49], [2.43, 3.65, 5.39], [0.628, 0.977, 1.59], [14.7, 24.6, 47.2]], [[3.66, 6.10, 9.14], [2.20, 3.44, 5.26], [0.368, 0.562, 0.868], [15.0, 24.4, 45.7]]];
        for w in BOTH {
            let ps = plants(w, 20_000);
            let width = |p: &Plant| 2.0 * (p.radii[0] * p.radii[1]).sqrt();
            let get: [&dyn Fn(&Plant) -> f32; 4] = [&|p| p.height_m, &|p| width(p), &|p| width(p) / p.height_m, &|p| p.drc_m * 100.0];
            for (row, f) in table[w as usize].iter().zip(get) {
                for (q, &want) in [0.1, 0.5, 0.9].iter().zip(row) {
                    near(pct(ps.iter().map(f).collect(), *q), want, 0.08, &format!("{w:?} {row:?} at {q}"));
                }
            }
            let area = ps.iter().map(Plant::crown_area_m2).sum::<f32>() / ps.len() as f32;
            near(area, MEAN_CROWN_AREA_M2[w as usize], 0.03, "mean crown area");
            let k = w.kind();
            near(2.0 * k.radius_m(k.height_m.1), pct(ps.iter().map(width).collect(), 0.5), 0.06, "record width");
        }
    }

    #[test]
    fn stems_are_counted_as_fia_did() {
        // Mean and share of single stems among trees over 12.7 cm (12 stands for 12 and more).
        for (w, mean, single) in [(Which::Utah, 3.96, 0.282), (Which::Rocky, 2.0, 0.718)] {
            let ps = plants(w, 20_000);
            near(ps.iter().filter(|p| p.stems == 1).count() as f32 / ps.len() as f32, single, 0.03, "single");
            near(ps.iter().map(|p| p.stems as f32).sum::<f32>() / ps.len() as f32, mean, 0.08, "mean stems");
            for p in ps.iter().take(1000) {
                // The stems' cross sections add up to the collar's.
                let t = grow(p);
                let forked = w == Which::Utah && p.stems < 4;
                let foot: f32 = t.stems.iter().filter(|s| s.pts[0][2] < -0.2).map(|s| (2.0 * s.radii[0] / 1.1).powi(2)).sum::<f32>().sqrt();
                near(foot, p.drc_m, 0.01, "collar");
                assert_eq!(t.stems.iter().filter(|s| s.pts[0][2] < -0.2).count() as u32, p.stems, "{forked}");
            }
        }
    }

    #[test]
    fn same_address_same_tree() {
        for w in BOTH {
            for i in 0..1000 {
                let (a, b) = (plant(w, [i, 5, 9], 1), plant(w, [i, 5, 9], 1));
                assert_eq!(a, b);
                assert_ne!(a, plant(w, [i, 5, 9], 2));
                if i % 50 == 0 {
                    let (s, t) = (grow(&a), grow(&b));
                    assert!(s.tufts.iter().zip(&t.tufts).all(|(x, y)| x.centre == y.centre));
                }
            }
        }
        // Pinned: a change of the generator shows here.
        let p = plant(Which::Utah, [1, 2, 3], 4);
        assert_eq!((p.stems, p.tufts, p.dead), (3, 232, 2));
    }

    #[test]
    fn crowns_keep_their_outline() {
        for w in BOTH {
            let (mut out, mut all, mut size) = (0, 0, Vec::new());
            for p in plants(w, 1000) {
                let t = grow(&p);
                assert_eq!(t.tufts.len() as u32, p.tufts);
                let r = (p.radii[0] * p.radii[1]).sqrt();
                let (mut low, mut top) = (f32::MAX, 0.0f32);
                for f in &t.tufts {
                    let (sn, cs) = p.yaw.sin_cos();
                    let (x, y) = (f.centre[0] * cs + f.centre[1] * sn, f.centre[1] * cs - f.centre[0] * sn);
                    let q = (x / p.radii[0]).hypot(y / p.radii[1]);
                    all += 1;
                    out += (q > p.outline(f.centre[2]) + 0.05) as u32;
                    low = low.min(f.centre[2] - f.radius);
                    top = top.max(f.centre[2] + f.radius);
                    size.push(2.0 * f.radius);
                    assert!((f.limb as usize) < t.limbs.len());
                }
                assert!((top - p.height_m).abs() < 0.10 * p.height_m + 0.1, "{w:?} top {top} of {}", p.height_m);
                assert!(low < p.base_m + 0.12 * p.height_m, "{w:?} foliage starts at {low}, base {}", p.base_m);
                // Limbs end where their lobe is; nothing dead or live leaves the plant.
                for wood in t.limbs.iter().chain(&t.dead) {
                    let e = wood.pts[wood.pts.len() - 1];
                    assert!(e[0].hypot(e[1]) < 1.35 * r.max(p.radii[0]) && e[2] < p.height_m);
                    assert!(wood.radii.windows(2).all(|r| r[1] <= r[0] + 1e-6));
                }
            }
            assert!((out as f32) < 0.01 * all as f32, "{w:?} {out} of {all} tufts outside");
            let (a, b) = (pct(size.clone(), 0.05), pct(size, 0.95));
            assert!(a > 0.2 && b < 0.65, "{w:?} tufts {a} to {b} m");
        }
    }

    /// Near crowns against the far view's two numbers (rule 4).
    #[test]
    fn far_mean_is_the_near_mean() {
        for w in BOTH {
            // Colour, weighted by crown area.
            let ps = plants(w, 20_000);
            let total: f32 = ps.iter().map(Plant::crown_area_m2).sum();
            for c in 0..3 {
                let m = ps.iter().map(|p| p.leaf[c] * p.crown_area_m2()).sum::<f32>() / total;
                near(m, w.kind().needle_refl[c], 0.03, "leaf colour");
            }
            // Cover: tufts painted from above, over the ellipse.
            let (mut hit, mut ground) = (0.0f32, 0.0f32);
            for p in ps.iter().take(1000) {
                let t = grow(p);
                let cell = 0.08;
                let n = (2.4 * p.radii[0] / cell) as i32 + 2;
                let mut map = vec![false; (n * n) as usize];
                for f in &t.tufts {
                    let at = |v: f32| (v / cell + 0.5 * n as f32) as i32;
                    for j in at(f.centre[1] - f.radius)..=at(f.centre[1] + f.radius) {
                        for i in at(f.centre[0] - f.radius)..=at(f.centre[0] + f.radius) {
                            let (x, y) = ((i as f32 + 0.5 - 0.5 * n as f32) * cell - f.centre[0], (j as f32 + 0.5 - 0.5 * n as f32) * cell - f.centre[1]);
                            if x * x + y * y < f.radius * f.radius && i >= 0 && j >= 0 && i < n && j < n {
                                map[(j * n + i) as usize] = true;
                            }
                        }
                    }
                }
                hit += map.iter().filter(|&&m| m).count() as f32 * cell * cell;
                ground += p.crown_area_m2();
                near(t.tufts.iter().map(|f| f.leaf_m2).sum::<f32>() / p.crown_area_m2(), CROWN_LAI[w as usize], 0.01, "leaf area");
            }
            near(hit / ground, TOP_FILL[w as usize], 0.03, &format!("{w:?} cover from above"));
        }
    }

    /// Trees on a jittered lattice of 4.5 m cells give the asked cover.
    #[test]
    fn spacing_gives_the_cover() {
        for (w, cover) in [(Which::Utah, 120), (Which::Utah, 250), (Which::Utah, 400), (Which::Rocky, 200)] {
            let (n, cell) = (60u32, 4.5f32);
            let trees: Vec<([f32; 2], f32)> = (0..n * n)
                .filter_map(|k| {
                    let h = pcg3d([k, 77, cover]);
                    stands(w, h[0], cover, 2025).then(|| ([((k % n) as f32 + unit(h[1])) * cell, ((k / n) as f32 + unit(h[2])) * cell], plant(w, [k, 1, 1], 5).crown_area_m2()))
                })
                .collect();
            let side = 540;
            let mut map = vec![false; side * side];
            for (c, a) in &trees {
                let r = (a / std::f32::consts::PI).sqrt();
                for j in ((c[1] - r) * 2.0).max(0.0) as usize..(((c[1] + r) * 2.0) as usize + 1).min(side) {
                    for i in ((c[0] - r) * 2.0).max(0.0) as usize..(((c[0] + r) * 2.0) as usize + 1).min(side) {
                        map[j * side + i] |= ((i as f32 + 0.5) * 0.5 - c[0]).hypot((j as f32 + 0.5) * 0.5 - c[1]) < r;
                    }
                }
            }
            let got = map.iter().filter(|&&m| m).count() as f32 / map.len() as f32 * 1000.0;
            let per_ha = trees.len() as f32 / (n as f32 * cell).powi(2) * 1e4;
            eprintln!("{w:?} cover {cover}: {got:.0}, {per_ha:.0} trees per ha");
            near(got, cover as f32, 0.08, "cover");
            if cover == 250 {
                assert!((134.0..312.0).contains(&per_ha), "{per_ha} per ha, FIA 134 to 312");
            }
        }
    }

    #[test]
    fn belts_follow_the_plots() {
        assert!(grows_utah(1_650.0, 10.0, 0.0, 0.0, false) > 800);
        // 2,100 to 2,250 m: 20 per mille on north slopes, 512 on south slopes.
        assert!(grows_utah(2_175.0, 15.0, -1.0, 0.0, false) < 120 && grows_utah(2_175.0, 15.0, 1.0, 0.0, false) > 350);
        assert_eq!(grows_utah(2_750.0, 10.0, 1.0, 0.0, false), 0);
        assert!(grows_utah(1_800.0, 40.0, 0.0, 0.0, false) * 2 < grows_utah(1_800.0, 15.0, 0.0, 0.0, false));
        assert!(grows_rocky(2_175.0, 10.0, 1.0, 0.0, false) > 3 * grows_rocky(2_175.0, 10.0, -1.0, 0.0, false));
        assert_eq!(grows_rocky(2_900.0, 10.0, 1.0, 0.0, true), 0);
        for e in (1_300..3_600).step_by(25) {
            for s in [-1.0, 0.0, 1.0] {
                assert!(grows_utah(e as f32, 5.0, s, 0.0, true) + grows_rocky(e as f32, 5.0, s, 0.0, true) <= 1000, "{e} {s}");
            }
        }
        assert_eq!(WOODLAND[0] + WOODLAND[1], 1000);
    }
}
