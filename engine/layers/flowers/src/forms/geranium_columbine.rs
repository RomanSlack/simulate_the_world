//! Sticky and Richardson's geranium (GEVI2, GERI), Colorado, yellow and western columbine
//! (AQCO, AQFL, AQFO): table entries, the plant at an address, its leaves, flowers and year.
//! Sources, and what is only an estimate: docs/research/species/geranium-columbine.md.
//! Counts and classes come from integer hashes only; floats shape what exists (rule 3).

use super::spec::*;

const STEM_G: [f32; 4] = [0.115, 0.165, 0.065, 0.20];

/// Corrected: taller, paler petals, larger flowers, a longer season.
pub const GEVI2: Species = Species {
    code: "GEVI2",
    name: "sticky geranium",
    form: Form::Geranium,
    stem_m: 0.66,
    stems: 6,
    leaves: 26,
    leaf_m: [0.045, 0.028],
    head_m: 0.037,
    parts: 5,
    density: 2.6,
    drift_share: 0.33,
    elev: [1700., 1900., 2900., 3145.],
    habitat: [0.17, 0.34, 1.0, 0.7, 0.17, 0.0],
    bloom: [128., 153., 184., 238.],
    rgbt: [GERANIUM_LEAF, [0.500, 0.225, 0.450, 0.45], [0.56, 0.44, 0.44, 0.3], STEM_G, [0.24, 0.028, 0.150, 0.3]],
};
const GERANIUM_LEAF: [f32; 4] = [0.085, 0.118, 0.044, 0.75];

/// New: the white geranium of aspen, spruce-fir and creek sides.
pub const GERI: Species = Species {
    code: "GERI",
    name: "Richardson's geranium",
    form: Form::Geranium,
    stem_m: 0.585,
    stems: 4,
    leaves: 18,
    leaf_m: [0.043, 0.029],
    head_m: 0.036,
    parts: 5,
    density: 2.0,
    drift_share: 0.14,
    elev: [1735., 1900., 3050., 3235.],
    habitat: [0.0, 0.1, 0.45, 0.7, 0.55, 0.0],
    bloom: [135., 154., 188., 238.],
    rgbt: [[0.072, 0.102, 0.040, 0.75], [0.690, 0.650, 0.660, 0.45], [0.56, 0.50, 0.44, 0.3], STEM_G, [0.36, 0.09, 0.24, 0.3]],
};

/// Corrected: white sepals and spurs, three times the leaflets, three weeks earlier, sparser.
pub const AQCO: Species = Species {
    code: "AQCO",
    name: "Colorado columbine",
    form: Form::Columbine,
    stem_m: 0.54,
    stems: 4,
    leaves: 18,
    leaf_m: [0.034, 0.031],
    head_m: 0.068,
    parts: 5,
    density: 1.0,
    drift_share: 0.08,
    elev: [1675., 2050., 3250., 3660.],
    habitat: [0.0, 0.1, 0.5, 0.7, 0.6, 0.5],
    bloom: [131., 144., 163., 180.],
    rgbt: [COLUMBINE_LEAF, [0.700, 0.690, 0.620, 0.45], [0.70, 0.48, 0.035, 0.2], STEM_G, [0.640, 0.640, 0.670, 0.45]],
};
const COLUMBINE_LEAF: [f32; 4] = [0.086, 0.117, 0.061, 0.60];
/// Sepal and spur colour of the one Wasatch plant in [`BLUE_IN`] that is blue.
pub const AQCO_BLUE: [f32; 3] = [0.380, 0.390, 0.640];
pub const BLUE_IN: u32 = 15;

/// New: the creek columbine of the central Wasatch. Hangs its flowers.
pub const AQFL: Species = Species {
    code: "AQFL",
    name: "yellow columbine",
    form: Form::Columbine,
    stem_m: 0.52,
    stems: 5,
    leaves: 20,
    leaf_m: [0.032, 0.029],
    head_m: 0.033,
    parts: 5,
    density: 1.2,
    drift_share: 0.06,
    elev: [1370., 1700., 2950., 3265.],
    habitat: [0.0, 0.0, 0.5, 0.25, 0.15, 0.1],
    bloom: [140., 156., 178., 200.],
    rgbt: [COLUMBINE_LEAF, [0.680, 0.560, 0.085, 0.45], [0.66, 0.46, 0.030, 0.2], STEM_G, [0.660, 0.620, 0.290, 0.45]],
};

/// Red and yellow. Not in Salt Lake, Utah, Wasatch or Summit county (A Utah Flora 1987): keep
/// it out of the central Wasatch table, use [`AQFL`] there.
pub const AQFO: Species = Species {
    code: "AQFO",
    name: "western columbine",
    stem_m: 0.58,
    head_m: 0.036,
    elev: [1370., 1600., 2500., 2685.],
    bloom: AQFL.bloom,
    rgbt: [COLUMBINE_LEAF, [0.680, 0.420, 0.015, 0.45], [0.66, 0.46, 0.030, 0.2], STEM_G, [0.520, 0.050, 0.018, 0.45]],
    ..AQFL
};

pub const GEVI2_EXTRA: Extra = Extra {
    leafy: [85., 122., 218., 250.],
    height_range_m: [0.20, 1.20],
    leaf_range_m: [0.03, 0.17],
    crown_r_m: 0.224,
    open_per_stem: 2,
    stands: &[("Aspen", 0.60, 0.031)],
};
pub const GERI_EXTRA: Extra = Extra {
    leafy: [88., 126., 222., 252.],
    height_range_m: [0.10, 1.30],
    leaf_range_m: [0.015, 0.17],
    crown_r_m: 0.185,
    open_per_stem: 2,
    stands: &[("Aspen", 0.085, 0.003)],
};
pub const AQCO_EXTRA: Extra = Extra {
    leafy: [80., 115., 215., 245.],
    height_range_m: [0.15, 1.00],
    leaf_range_m: [0.05, 0.40],
    crown_r_m: 0.242,
    open_per_stem: 2,
    stands: &[("Aspen", 0.013, 0.001)],
};
pub const AQFL_EXTRA: Extra = Extra { height_range_m: [0.15, 0.80], leaf_range_m: [0.04, 0.40], crown_r_m: 0.227, open_per_stem: 3, stands: &[], ..AQCO_EXTRA };
pub const AQFO_EXTRA: Extra = Extra { height_range_m: [0.15, 1.05], leaf_range_m: [0.04, 0.38], crown_r_m: 0.227, open_per_stem: 3, stands: &[("Aspen", 0.03, 0.002)], ..AQCO_EXTRA };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Sticky,
    Richardson,
    Colorado,
    Yellow,
    Western,
}
use Which::{Colorado, Richardson, Sticky, Western, Yellow};
pub const ALL: [Which; 5] = [Sticky, Richardson, Colorado, Yellow, Western];

impl Which {
    pub fn species(self) -> &'static Species {
        [&GEVI2, &GERI, &AQCO, &AQFL, &AQFO][self as usize]
    }
    pub fn extra(self) -> &'static Extra {
        [&GEVI2_EXTRA, &GERI_EXTRA, &AQCO_EXTRA, &AQFL_EXTRA, &AQFO_EXTRA][self as usize]
    }
    pub fn geranium(self) -> bool {
        matches!(self, Sticky | Richardson)
    }
    fn plan(self) -> &'static Plan {
        &PLANS[self as usize]
    }
}

/// Natural spans the plant is drawn from. Leaf: blade width (geranium), whole leaf with its
/// stalk (columbine).
struct Plan {
    stems: [u32; 2],
    basal: [u32; 2],
    height: [f32; 2],
    leaf: [f32; 2],
    stalk: [f32; 2],
    /// Petal (geranium) or sepal, spur, petal blade, and stamens beyond the blades (m).
    petal: [f32; 2],
    spur: [f32; 2],
    blade: [f32; 2],
    stamen: [f32; 2],
    /// Flower axis above the horizon (rad): up is positive, hanging is negative.
    axis: [f32; 2],
}
const PLANS: [Plan; 5] = [
    Plan { stems: [3, 9], basal: [8, 20], height: [0.35, 0.85], leaf: [0.06, 0.12], stalk: [0.10, 0.30], petal: [0.013, 0.020], spur: [0.0; 2], blade: [0.0; 2], stamen: [0.0; 2], axis: [0.2, 1.3] },
    Plan { stems: [2, 6], basal: [6, 14], height: [0.32, 0.72], leaf: [0.05, 0.12], stalk: [0.07, 0.25], petal: [0.013, 0.020], spur: [0.0; 2], blade: [0.0; 2], stamen: [0.0; 2], axis: [0.2, 1.3] },
    Plan { stems: [2, 6], basal: [6, 14], height: [0.30, 0.68], leaf: [0.14, 0.34], stalk: [0.0; 2], petal: [0.028, 0.040], spur: [0.036, 0.054], blade: [0.016, 0.023], stamen: [0.0, 0.004], axis: [0.15, 1.2] },
    Plan { stems: [2, 8], basal: [6, 14], height: [0.28, 0.66], leaf: [0.125, 0.32], stalk: [0.0; 2], petal: [0.013, 0.023], spur: [0.011, 0.020], blade: [0.006, 0.012], stamen: [0.005, 0.011], axis: [-1.45, -0.6] },
    Plan { stems: [2, 8], basal: [6, 14], height: [0.32, 0.75], leaf: [0.125, 0.32], stalk: [0.0; 2], petal: [0.015, 0.025], spur: [0.015, 0.020], blade: [0.002, 0.007], stamen: [0.012, 0.017], axis: [-1.5, -0.8] },
];

// ------------------------------------------------------------------ hashes

fn h(a: [u32; 3], seed: u32, tag: u32, k: u32) -> [u32; 4] {
    let p = pcg4d([a[0], a[1], a[2], seed]);
    pcg4d([p[0], p[1], p[2] ^ tag, k])
}
fn unit(x: u32) -> f32 {
    (x >> 8) as f32 / 16_777_216.0
}
fn mix(r: [f32; 2], x: u32) -> f32 {
    r[0] + (r[1] - r[0]) * unit(x)
}
/// Whole number in lo..=hi.
fn count(r: [u32; 2], x: u32) -> u32 {
    r[0] + ((x as u64 * (r[1] - r[0] + 1) as u64) >> 32) as u32
}
const GOLDEN: f32 = 2.399_963;

// ------------------------------------------------------------------ the plant

fn counts(w: Which, addr: [u32; 3], seed: u32) -> [u32; 2] {
    let x = h(addr, seed, 0x6865, 0);
    [count(w.plan().stems, x[0]), count(w.plan().basal, x[1])]
}

/// Leaves are the basal ones first, then [`STEM_LEAVES`] on every stem.
pub fn herb(w: Which, addr: [u32; 3], seed: u32) -> Herb {
    let [stems, basal] = counts(w, addr, seed);
    let leaves = basal + stems * STEM_LEAVES;
    let height_m = (0..stems).map(|k| stem(w, addr, seed, k).height_m).fold(0.0, f32::max);
    let crown_r_m = (0..leaves).map(|k| leaf(w, addr, seed, k).reach()).fold(0.0, f32::max);
    Herb { stems, leaves, parts: 5, height_m, crown_r_m }
}
/// One opposite pair at the fork of a geranium stem; two alternate ones on a columbine.
pub const STEM_LEAVES: u32 = 2;

/// Height of the highest leaf stalk's end: the top of the leaf layer (m).
pub fn leaf_top(w: Which, addr: [u32; 3], seed: u32) -> f32 {
    (0..herb(w, addr, seed).leaves).map(|k| leaf(w, addr, seed, k).hub()[2]).fold(0.0, f32::max)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stem {
    /// Azimuth and lean from upright (rad), height of the top (m).
    pub az: f32,
    pub lean: f32,
    pub height_m: f32,
    /// Flowers and buds the stem carries. Geranium flowers come in pairs.
    pub flowers: u32,
}
pub fn stem(w: Which, addr: [u32; 3], seed: u32, k: u32) -> Stem {
    let x = h(addr, seed, 0x7374, k);
    let flowers = if w.geranium() { 2 * count([1, 3], x[3]) } else { count(if w == Colorado { [1, 3] } else { [2, 4] }, x[3]) };
    Stem { az: k as f32 * GOLDEN + mix([-0.5, 0.5], x[0]), lean: mix([0.05, 0.40], x[1]), height_m: mix(w.plan().height, x[2]), flowers }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaf {
    /// Start of the leaf stalk relative to the root (m).
    pub base: [f32; 3],
    pub az: f32,
    /// Stalk angle above the ground, and the blade's tilt from level (rad).
    pub rise: f32,
    pub tilt: f32,
    /// Stalk up to the blade (geranium) or to the first fork (columbine), m.
    pub stalk_m: f32,
    /// Geranium: blade width. Columbine: from the first fork to the farthest tip.
    pub blade_m: f32,
    /// Parts of a geranium blade (5 to 7), or a columbine's leaflets (9; 3 on the upper stem).
    pub parts: u32,
    /// Teeth of one part.
    pub teeth: u32,
}
impl Leaf {
    pub fn hub(&self) -> [f32; 3] {
        let r = self.stalk_m * self.rise.cos();
        [self.base[0] + r * self.az.cos(), self.base[1] + r * self.az.sin(), self.base[2] + self.stalk_m * self.rise.sin()]
    }
    fn reach(&self) -> f32 {
        let b = self.hub();
        b[0].hypot(b[1]) + self.blade_m * if self.stalk_m > 0.0 && self.teeth > 3 { 0.5 } else { 1.0 }
    }
}

pub fn leaf(w: Which, addr: [u32; 3], seed: u32, k: u32) -> Leaf {
    let p = w.plan();
    let basal = counts(w, addr, seed)[1];
    let (x, y) = (h(addr, seed, 0x6c66, k), h(addr, seed, 0x6c67, k));
    let (mut base, mut az, mut size) = ([0.0; 3], k as f32 * GOLDEN + mix([-0.3, 0.3], x[1]), 1.0);
    let on_stem = k >= basal;
    if on_stem {
        let (s, i) = ((k - basal) / STEM_LEAVES, (k - basal) % STEM_LEAVES);
        let st = stem(w, addr, seed, s);
        let v = if w.geranium() { 0.62 } else { [0.35, 0.65][i as usize] };
        let r = st.height_m * v * st.lean.tan();
        base = [r * st.az.cos(), r * st.az.sin(), st.height_m * v];
        az = st.az + 1.2 + i as f32 * if w.geranium() { std::f32::consts::PI } else { 2.4 } + mix([-0.3, 0.3], x[1]);
        size = if w.geranium() { 0.62 } else { [0.62, 0.40][i as usize] };
    }
    let rise = mix([0.75, 1.40], x[2]);
    let tilt = mix([0.10, 0.60], x[3]);
    let full = mix(p.leaf, x[0]) * size;
    if w.geranium() {
        // five parts most often; upper leaves have fewer
        let parts = if on_stem { count([3, 5], y[1]) } else { [5, 5, 5, 5, 5, 7, 7, 6][(y[1] >> 29) as usize] };
        let teeth = count(if w == Sticky { [5, 13] } else { [4, 7] }, y[2]);
        Leaf { base, az, rise, tilt, stalk_m: mix(p.stalk, y[0]) * if on_stem { 0.15 } else { 1.0 }, blade_m: full, parts, teeth }
    } else {
        let stalk = full * mix([0.50, 0.62], y[0]);
        let parts = if on_stem && (k - basal) % STEM_LEAVES == 1 { 3 } else { 9 };
        Leaf { base, az, rise, tilt, stalk_m: stalk, blade_m: full - stalk, parts, teeth: 3 }
    }
}

/// Radius of a geranium blade over its largest, `th` from the middle part (rad): parts cut
/// four fifths of the way to the stalk, pointed teeth, an acute gap at the stalk (0 there).
pub fn geranium_blade(th: f32, parts: u32, teeth: u32) -> f32 {
    let span = std::f32::consts::TAU * 0.94;
    let f = th / span + 0.5;
    if !(0.0..1.0).contains(&f) {
        return 0.0;
    }
    let q = f * parts as f32;
    let t = (q.fract() * 2.0 - 1.0).abs(); // 0 on a part's middle, 1 in the cut
    let part = 1.0 - 0.80 * t.powf(2.6) - 0.10 * t;
    let tooth = (q.fract() * teeth as f32).fract() * 2.0 - 1.0;
    // the lowest parts are a little shorter: a five-sided outline
    let low = 1.0 - 0.14 * (2.0 * f - 1.0).abs().powi(3);
    part * low * (1.0 - 0.14 * tooth.abs() * (1.0 - t))
}

/// A leaflet of a columbine leaf, in the leaf's plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaflet {
    /// Base relative to the first fork, along and across the leaf (m); direction (rad).
    pub at: [f32; 2],
    pub dir: f32,
    pub len_m: f32,
}
/// Leaflet `i` of a leaf: three stalked groups of three (or one group of three).
pub fn leaflet(l: &Leaf, i: u32) -> Leaflet {
    let len_m = l.blade_m * if l.parts == 9 { LEAFLET_SHARE } else { 0.5 };
    let side = |m: u32| [0.0f32, 1.0, -1.0][m as usize];
    let (g, m) = (if l.parts == 9 { side(i / 3) } else { 0.0 }, side(i % 3));
    let a = g * 0.95;
    let s = if l.parts == 9 { l.blade_m * if g == 0.0 { 0.50 } else { 0.42 } } else { l.blade_m * 0.30 };
    let dir = a + m * 1.05;
    let own = len_m * if m == 0.0 { 0.45 } else { 0.10 };
    Leaflet { at: [s * a.cos() + own * dir.cos(), s * a.sin() + own * dir.sin()], dir, len_m }
}
const LEAFLET_SHARE: f32 = 0.345;
/// Half width of a leaflet over its length: a wedge that ends in three round lobes.
pub fn leaflet_half_width(v: f32) -> f32 {
    0.48 * (0.10 + 1.35 * v).min(1.0) * (1.0 - v.powi(5) * 0.55)
}
/// Where the leaflet ends at `u` across (-1..1), over its length: cuts between the lobes.
pub fn leaflet_end(u: f32) -> f32 {
    1.0 - 0.30 * (1.0 - ((u.abs() - 0.36).abs() / 0.13).min(1.0)) - 0.10 * u * u
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flower {
    /// The flower's axis (the way its mouth points): azimuth, angle above the horizon.
    pub az: f32,
    pub up: f32,
    /// Geranium petals or columbine sepals: length (m), and the full width of the open flower.
    pub petal_m: f32,
    pub width_m: f32,
    /// Columbine: spur behind, blade in front, stamens beyond the blades (m).
    pub spur_m: f32,
    pub blade_m: f32,
    pub stamen_m: f32,
    /// A blue Colorado columbine: [`AQCO_BLUE`].
    pub blue: bool,
}
pub fn flower(w: Which, addr: [u32; 3], seed: u32, stem_k: u32, i: u32) -> Flower {
    let p = w.plan();
    let (x, y) = (h(addr, seed, 0x666c, stem_k * 16 + i), h(addr, seed, 0x666d, stem_k * 16 + i));
    let petal_m = mix(p.petal, x[2]);
    Flower {
        az: mix([0.0, std::f32::consts::TAU], x[0]),
        up: mix(p.axis, x[1]),
        petal_m,
        width_m: petal_m * if w.geranium() { 1.85 } else { 2.1 },
        spur_m: mix(p.spur, x[3]),
        blade_m: mix(p.blade, y[0]),
        stamen_m: mix(p.stamen, y[1]),
        // one plant, one colour
        blue: w == Colorado && h(addr, seed, 0x626c, 0)[0].is_multiple_of(BLUE_IN),
    }
}

// ------------------------------------------------------------------ the year

/// Share of full leaf size, and share of leaf area that has turned, on day `doy` at `elev_m`.
/// Spring climbs the mountain, autumn comes down it. `Extra::leafy` holds the same days
/// shifted to 1,500 m the spring way, right at [`YEAR_ELEV_M`].
pub fn leaves_on(w: Which, doy: f32, elev_m: f32) -> [f32; 2] {
    const DAY: f32 = 3.3 / 100.0;
    let e = w.extra().leafy.map(|d| d + (YEAR_ELEV_M - 1500.0) * DAY);
    let s = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let (up, down) = (doy - (elev_m - YEAR_ELEV_M) * DAY, doy + (elev_m - YEAR_ELEV_M) * DAY);
    [s(e[0], e[1], up) * (1.0 - s(e[3] - 14.0, e[3] + 14.0, down)), s(e[2] - 22.0, e[2] + 22.0, down)]
}
pub const YEAR_ELEV_M: f32 = 2400.0;

/// A turned leaf: geraniums bright red, from the teeth inward; columbines wither.
pub const RED_LEAF: [f32; 3] = [0.230, 0.038, 0.024];
pub const DRY_LEAF: [f32; 3] = [0.227, 0.157, 0.096];
pub fn leaf_colour(w: Which, turned: f32) -> [f32; 3] {
    let (g, t) = (w.species().rgbt[LEAF as usize], if w.geranium() { RED_LEAF } else { DRY_LEAF });
    std::array::from_fn(|c| g[c] + (t[c] - g[c]) * turned)
}

// ------------------------------------------------------------------ far means

/// Ground one mean plant hides from straight above in full bloom: leaves, flowers (m^2).
/// Measured on the forms themselves (test `far_means_match_the_plants`).
pub const HIDES_M2: [[f32; 2]; 5] = [[0.0459, 0.0072], [0.0303, 0.0048], [0.0632, 0.0118], [0.0574, 0.0097], [0.0567, 0.0121]];

/// Share of the ground hidden by plants standing at random at `plants_per_m2`.
pub fn cover(w: Which, plants_per_m2: f32) -> f32 {
    let a = HIDES_M2[w as usize];
    1.0 - (-plants_per_m2 * (a[0] + a[1])).exp()
}

/// Mean one-leaf and one-petal reflectance of a plant in bloom, from straight above, weighted
/// by visible area. No shadows in it.
pub fn mean_reflectance(w: Which) -> [f32; 3] {
    let (a, s) = (HIDES_M2[w as usize], &w.species().rgbt);
    let k = if w.geranium() { 0.0 } else { 0.55 }; // sepals' share of a columbine flower
    std::array::from_fn(|c| {
        let f = s[PETAL as usize][c] * (1.0 - k) + s[ACCENT as usize][c] * k;
        (a[0] * s[LEAF as usize][c] + a[1] * f) / (a[0] + a[1])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;
    const N: u32 = 2000;
    /// Marking squares is slow without optimisation; 1,000 plants settle the mean to 1%.
    const PLANTS: u32 = 1000;
    fn at(q: u32) -> [u32; 3] {
        [q * 131 + 7, q * 57 + 1000, 2]
    }
    fn mean(v: &[f32]) -> f32 {
        v.iter().sum::<f32>() / v.len() as f32
    }
    #[track_caller]
    fn inside(what: &str, v: &[f32], r: [f32; 2]) {
        let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |a, &x| (a.0.min(x), a.1.max(x)));
        println!("{what}: {lo:.3} to {hi:.3}, mean {:.3} (table {:.3} to {:.3})", mean(v), r[0], r[1]);
        assert!(lo >= r[0] - 1e-4 && hi <= r[1] + 1e-4, "{what}: {lo} to {hi} outside {r:?}");
    }

    /// Ground hidden by one plant's leaves and open flowers, by marking 4 mm squares.
    fn hidden(w: Which, a: [u32; 3]) -> [f32; 2] {
        const G: i32 = 300;
        let cell = 0.004f32;
        let mut g = vec![0u8; (G * G) as usize];
        let mut put = |x: f32, y: f32, v: u8| {
            let (i, j) = ((x / cell).floor() as i32 + G / 2, (y / cell).floor() as i32 + G / 2);
            assert!(i >= 0 && j >= 0 && i < G && j < G, "plant wider than the grid");
            let c = &mut g[(j * G + i) as usize];
            *c = (*c).max(v);
        };
        let p = herb(w, a, 1);
        for k in 0..p.leaves {
            let l = leaf(w, a, 1, k);
            let (hub, c, s, ct) = (l.hub(), l.az.cos(), l.az.sin(), l.tilt.cos());
            let mut mark = |t: f32, u: f32| put(hub[0] + c * t * ct - s * u, hub[1] + s * t * ct + c * u, 1);
            if w.geranium() {
                let r = 0.5 * l.blade_m;
                for i in 0..240 {
                    let th = (i as f32 / 240.0 - 0.5) * TAU;
                    let e = r * geranium_blade(th, l.parts, l.teeth);
                    let n = (e / 0.002).ceil() as i32;
                    for j in 0..n {
                        let q = e * (j as f32 + 0.5) / n as f32;
                        mark(q * th.cos(), q * th.sin());
                    }
                }
            } else {
                for i in 0..l.parts {
                    let f = leaflet(&l, i);
                    for iu in -8..=8 {
                        let u = iu as f32 / 8.0;
                        for iv in 0..24 {
                            let v = (iv as f32 + 0.5) / 24.0;
                            if v < leaflet_end(u) {
                                let (t, x) = (v * f.len_m, u * leaflet_half_width(v) * f.len_m);
                                mark(f.at[0] + t * f.dir.cos() - x * f.dir.sin(), f.at[1] + t * f.dir.sin() + x * f.dir.cos());
                            }
                        }
                    }
                }
            }
        }
        for k in 0..p.stems {
            let st = stem(w, a, 1, k);
            let r = st.height_m * st.lean.tan();
            for i in 0..st.flowers.min(w.extra().open_per_stem) {
                let f = flower(w, a, 1, k, i);
                let (cx, cy) = (r * st.az.cos() + 0.03 * f.az.cos(), r * st.az.sin() + 0.03 * f.az.sin());
                // an open disc seen at its tilt; five separate sepals fill two thirds of it
                let (rad, fill) = (0.5 * f.width_m, if w.geranium() { 0.95 } else { 0.68 });
                let squash = f.up.sin().abs().max(0.35);
                for q in 0..900 {
                    let (rr, th) = (rad * ((q as f32 + 0.5) / 900.0 * fill).sqrt(), q as f32 * GOLDEN);
                    let (x, y) = (rr * th.cos() * squash, rr * th.sin());
                    put(cx + x * f.az.cos() - y * f.az.sin(), cy + x * f.az.sin() + y * f.az.cos(), 2);
                }
            }
        }
        let n = |v: u8| g.iter().filter(|&&c| c == v).count() as f32 * cell * cell;
        [n(1), n(2)]
    }

    #[test]
    fn far_means_match_the_plants() {
        let mut off = vec![];
        for w in ALL {
            let v: Vec<[f32; 2]> = (0..PLANTS).map(|q| hidden(w, at(q + 50_000))).collect();
            let m: [f32; 2] = std::array::from_fn(|i| v.iter().map(|x| x[i]).sum::<f32>() / PLANTS as f32);
            println!("{w:?} hides [{:.4}, {:.4}], cover at 1 per m2 {:.3}, mean {:?}", m[0], m[1], cover(w, 1.0), mean_reflectance(w));
            let have = HIDES_M2[w as usize];
            for i in 0..2 {
                if (m[i] / have[i] - 1.0).abs() >= 0.03 {
                    off.push(format!("{w:?} {i}: {} vs {}", m[i], have[i]));
                }
            }
        }
        assert!(off.is_empty(), "{off:?}");
    }

    #[test]
    fn plants_stay_in_the_measured_ranges() {
        let mut off = vec![];
        for w in ALL {
            let e = w.extra();
            let (mut hs, mut top, mut size, mut stalk, mut crown) = (vec![], vec![], vec![], vec![], vec![]);
            for q in 0..N {
                let (a, p) = (at(q), herb(w, at(q), 1));
                crown.push(p.crown_r_m);
                hs.extend((0..p.stems).map(|k| stem(w, a, 1, k).height_m));
                for k in 0..counts(w, a, 1)[1] {
                    let l = leaf(w, a, 1, k);
                    top.push(l.hub()[2]);
                    stalk.push(l.stalk_m);
                    size.push(if w.geranium() { l.blade_m } else { l.blade_m + l.stalk_m });
                    assert!(if w.geranium() { (5..=7).contains(&l.parts) } else { l.parts == 9 });
                    assert!(!w.geranium() || (3..=15).contains(&l.teeth));
                    if !w.geranium() {
                        let f = leaflet(&l, 4);
                        assert!(f.len_m > 0.010 && f.len_m < 0.070, "{w:?} leaflet {}", f.len_m);
                        let tip = leaflet(&l, 0);
                        assert!((tip.at[0] + tip.len_m) / l.blade_m > 0.9 && (tip.at[0] + tip.len_m) / l.blade_m < 1.05);
                    }
                }
            }
            println!("-- {w:?}");
            inside("stem height", &hs, e.height_range_m);
            inside("leaf", &size, e.leaf_range_m);
            inside("top of basal leaves", &top, [0.02, 0.40]);
            inside("crown radius", &crown, [0.08, 0.60]);
            if (mean(&crown) / e.crown_r_m - 1.0).abs() >= 0.05 {
                off.push(format!("{w:?} crown {}", mean(&crown)));
            }
            // Jones and Jones 1943: 10 to 30 cm; Shaw 1952: 5 to 20, sometimes 30 cm
            if w.geranium() {
                inside("petiole", &stalk, if w == Sticky { [0.10, 0.30] } else { [0.05, 0.30] });
            }
            // the entry's stem_m gives the same mean height after the engine's own scatter
            // leaf layer: the lead asks for 0.30 to 0.60 m; the entry counts match the form
            let tops: Vec<f32> = (0..N).map(|q| leaf_top(w, at(q), 1)).collect();
            inside("leaf layer", &tops, [0.15, 0.62]);
            let n = |f: fn(&Herb) -> u32| (0..N).map(|q| f(&herb(w, at(q), 1))).sum::<u32>() as f32 / N as f32;
            let (st, lv) = (n(|p| p.stems), n(|p| p.leaves));
            assert!((st - w.species().stems as f32).abs() < 0.6 && (lv - w.species().leaves as f32).abs() < 1.0, "{w:?} stems {st}, leaves {lv}");
            let engine = w.species().stem_m * 0.925 * 0.96;
            assert!((engine / mean(&hs) - 1.0).abs() < 0.05, "{w:?}: engine {engine}, form {}", mean(&hs));
        }
        assert!(off.is_empty(), "{off:?}");
        // Shaw 1952, Wasatch: mean height of Richardson's geranium 52 cm
        let m: Vec<f32> = (0..N).map(|q| stem(Richardson, at(q), 1, 0).height_m).collect();
        assert!((mean(&m) - 0.52).abs() < 0.015, "{}", mean(&m));
    }

    #[test]
    fn flowers_stay_in_the_measured_ranges() {
        // A Utah Flora 1987: petal or sepal, spur, blade (m), and which way the flower faces
        type Row = ([f32; 2], [f32; 2], [f32; 2], f32);
        let t: [Row; 5] = [
            ([0.012, 0.026], [0.0; 2], [0.0; 2], 1.0),
            ([0.012, 0.022], [0.0; 2], [0.0; 2], 1.0),
            ([0.020, 0.040], [0.030, 0.073], [0.012, 0.023], 1.0),
            ([0.010, 0.025], [0.010, 0.022], [0.005, 0.013], -1.0),
            ([0.014, 0.027], [0.015, 0.020], [0.002, 0.007], -1.0),
        ];
        for (w, (petal, spur, blade, way)) in ALL.into_iter().zip(t) {
            let f: Vec<Flower> = (0..N).flat_map(|q| (0..2).map(move |i| flower(w, at(q), 1, 0, i))).collect();
            println!("-- {w:?}");
            inside("petal", &f.iter().map(|f| f.petal_m).collect::<Vec<_>>(), petal);
            inside("spur", &f.iter().map(|f| f.spur_m).collect::<Vec<_>>(), spur);
            inside("blade", &f.iter().map(|f| f.blade_m).collect::<Vec<_>>(), blade);
            inside("width", &f.iter().map(|f| f.width_m).collect::<Vec<_>>(), if w.geranium() { [0.022, 0.040] } else { [0.025, 0.090] });
            assert!(f.iter().all(|f| f.up * way > 0.1), "{w:?} faces the wrong way");
            let blue = f.iter().filter(|f| f.blue).count() as f32 / f.len() as f32;
            assert!(if w == Colorado { (blue - 1.0 / BLUE_IN as f32).abs() < 0.015 } else { blue == 0.0 }, "{w:?} blue {blue}");
        }
    }

    #[test]
    fn a_geranium_blade_is_cut_deep() {
        for parts in 5..=7 {
            let n = 7200;
            let r: Vec<f32> = (0..n).map(|i| geranium_blade((i as f32 / n as f32 - 0.5) * TAU, parts, 7)).collect();
            assert!(r.iter().all(|&x| (0.0..=1.0).contains(&x)));
            // cuts between parts reach the inner quarter, and there are parts - 1 of them
            let cuts = r.windows(3).filter(|x| x[1] < 0.25 && x[1] > 0.0 && x[1] <= x[0] && x[1] < x[2]).count();
            assert_eq!(cuts as u32, parts - 1);
            let fill = r.iter().map(|x| x * x).sum::<f32>() / n as f32;
            println!("{parts} parts fill {fill:.2} of the circle");
            assert!(fill > 0.35 && fill < 0.65);
        }
    }

    /// Bloom windows against 467 dated, placed Wasatch flowering records (table, "Bloom").
    #[test]
    fn bloom_follows_the_records() {
        for (w, p10, p50, p90) in [(Sticky, 135.0, 168.0, 244.0), (Richardson, 141.0, 171.0, 235.0), (Colorado, 137.0, 149.0, 166.0), (Yellow, 146.0, 162.0, 192.0)] {
            let b = w.species().bloom;
            assert!(b[0] < p10 && b[1] > p10 && b[1] < p50 && b[2] > p50 && b[2] < p90 && (b[3] - p90).abs() < 16.0, "{w:?} {b:?}");
        }
    }

    #[test]
    fn leaves_outlast_the_flowers_and_turn() {
        for w in ALL {
            // 20 July and 20 August at 2,400 m: full leaf, still green in July
            assert!(leaves_on(w, 201.0, 2400.0)[0] > 0.99 && leaves_on(w, 201.0, 2400.0)[1] < 0.02);
            assert!(leaves_on(w, 232.0, 2400.0)[0] > 0.95);
            assert_eq!(leaves_on(w, 15.0, 2400.0)[0], 0.0);
            // autumn comes down the mountain
            assert!(leaves_on(w, 245.0, 2800.0)[1] > leaves_on(w, 245.0, 2000.0)[1]);
        }
        let c = leaf_colour(Sticky, 1.0);
        assert!(c[0] > 4.0 * c[1]);
        for w in ALL {
            // measured single leaves: G over R 1.2 to 1.6
            let g = leaf_colour(w, 0.0);
            assert!(g[1] / g[0] > 1.2 && g[1] / g[0] < 1.6);
        }
    }

    #[test]
    fn same_address_same_plant() {
        for w in ALL {
            for q in 0..200 {
                assert_eq!(herb(w, at(q), 1), herb(w, at(q), 1));
                assert_eq!(leaf(w, at(q), 1, 3), leaf(w, at(q), 1, 3));
            }
            assert_ne!(stem(w, at(1), 1, 0), stem(w, at(2), 1, 0));
            assert_ne!(stem(w, at(1), 1, 0), stem(w, at(1), 2, 0));
        }
    }
}
