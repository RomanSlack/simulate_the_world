//! The late summer meadow: showy goldeneye (HEMU3), Engelmann aster (EUEN), showy fleabane
//! (ERSP4), yarrow (ACMI2): table entries, the plant at an address, its stems, leaves, heads and
//! year. Sources, and what is only an estimate: docs/research/species/aster-yarrow.md.
//! Counts and classes come from integer hashes only; floats shape what exists (rule 3).

use super::spec::*;

const GREEN: [f32; 4] = [0.085, 0.118, 0.044, 0.75];
const STEM_G: [f32; 4] = [0.115, 0.165, 0.065, 0.20];

// In the entries `stems` counts open heads, because the engine draws one head on every stem.
// `heads_per_stem` groups them on their real stems. The engine puts `leaves / 6` leaves on each.

/// Corrected: more and smaller heads, narrower leaves, rare under aspen, lower on the mountain.
pub const HEMU3: Species = Species {
    code: "HEMU3",
    name: "showy goldeneye",
    form: Form::Composite,
    stem_m: 0.70,
    stems: 15,
    leaves: 30,
    leaf_m: [0.055, 0.012],
    head_m: 0.036,
    parts: 12,
    density: 5.0,
    drift_share: 0.38,
    elev: [1340., 1550., 2850., 3050.],
    habitat: [0.25, 0.30, 1.0, 0.04, 0.04, 0.0],
    bloom: [155., 177., 222., 243.],
    rgbt: [GREEN, [0.76, 0.50, 0.014, 0.55], [0.40, 0.22, 0.012, 0.1], STEM_G, STEM_G],
};

/// New: the tall white aster of aspen and spruce-fir openings.
pub const EUEN: Species = Species {
    code: "EUEN",
    name: "Engelmann aster",
    form: Form::Composite,
    stem_m: 0.93,
    stems: 15,
    leaves: 30,
    leaf_m: [0.065, 0.018],
    head_m: 0.052,
    parts: 13,
    density: 1.2,
    drift_share: 0.15,
    elev: [1850., 2050., 3000., 3200.],
    habitat: [0.0, 0.15, 0.6, 0.75, 0.40, 0.0],
    bloom: [164., 180., 202., 224.],
    rgbt: [[0.080, 0.112, 0.046, 0.75], [0.72, 0.71, 0.69, 0.50], [0.60, 0.40, 0.030, 0.1], STEM_G, STEM_G],
};

/// New: lavender daisies of many fine rays.
pub const ERSP4: Species = Species {
    code: "ERSP4",
    name: "showy fleabane",
    form: Form::Composite,
    stem_m: 0.52,
    stems: 22,
    leaves: 30,
    leaf_m: [0.060, 0.013],
    head_m: 0.039,
    // really 75 to 150, 1 mm wide: they touch, so fewer and wider ones cover the same
    parts: 34,
    density: 1.6,
    drift_share: 0.10,
    elev: [1760., 1950., 3150., 3420.],
    habitat: [0.05, 0.15, 1.0, 0.43, 0.10, 0.30],
    bloom: [148., 164., 186., 206.],
    rgbt: [GREEN, [0.47, 0.36, 0.60, 0.50], [0.66, 0.42, 0.020, 0.1], STEM_G, STEM_G],
};

/// New: flat white heads over feather leaves. Needs its own mesh (see Wiring), not cow parsnip's.
pub const ACMI2: Species = Species {
    code: "ACMI2",
    name: "yarrow",
    form: Form::Umbel,
    stem_m: 0.52,
    stems: 3,
    leaves: 31,
    leaf_m: [0.110, 0.022],
    head_m: 0.075,
    parts: 18,
    density: 3.0,
    drift_share: 0.30,
    elev: [1070., 1300., 3400., 3750.],
    habitat: [0.35, 0.40, 1.0, 0.46, 0.10, 0.40],
    bloom: [139., 163., 200., 232.],
    rgbt: [[0.105, 0.135, 0.068, 0.45], [0.66, 0.65, 0.57, 0.40], [0.52, 0.50, 0.36, 0.2], [0.140, 0.165, 0.100, 0.15], [0.52, 0.50, 0.36, 0.2]],
};

// (aspen stands: plants per m2 and cover over all 2,137 stands of Mueggler 1988)
pub const HEMU3_EXTRA: Extra = Extra {
    leafy: [95., 140., 240., 262.],
    height_range_m: [0.20, 1.30],
    leaf_range_m: [0.01, 0.10],
    crown_r_m: 0.208,
    open_per_stem: 3,
    stands: &[("Aspen", 0.0226, 0.0006)],
};
pub const EUEN_EXTRA: Extra = Extra {
    leafy: [95., 140., 225., 250.],
    height_range_m: [0.20, 1.52],
    leaf_range_m: [0.02, 0.135],
    crown_r_m: 0.245,
    open_per_stem: 5,
    stands: &[("Aspen", 0.135, 0.0054)],
};
pub const ERSP4_EXTRA: Extra = Extra {
    leafy: [90., 130., 220., 250.],
    height_range_m: [0.15, 1.00],
    leaf_range_m: [0.02, 0.15],
    crown_r_m: 0.188,
    open_per_stem: 2,
    stands: &[("Aspen", 0.069, 0.0026)],
};
pub const ACMI2_EXTRA: Extra = Extra {
    leafy: [75., 115., 245., 275.],
    height_range_m: [0.05, 1.00],
    leaf_range_m: [0.02, 0.26],
    crown_r_m: 0.169,
    open_per_stem: 1,
    stands: &[("Aspen", 0.41, 0.0112)],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Goldeneye,
    Aster,
    Fleabane,
    Yarrow,
}
use Which::{Aster, Fleabane, Goldeneye, Yarrow};
pub const ALL: [Which; 4] = [Goldeneye, Aster, Fleabane, Yarrow];

impl Which {
    pub fn species(self) -> &'static Species {
        [&HEMU3, &EUEN, &ERSP4, &ACMI2][self as usize]
    }
    pub fn extra(self) -> &'static Extra {
        [&HEMU3_EXTRA, &EUEN_EXTRA, &ERSP4_EXTRA, &ACMI2_EXTRA][self as usize]
    }
    /// Open heads that share one stem in the entry's `stems`.
    pub fn heads_per_stem(self) -> u32 {
        [3, 5, 1, 1][self as usize]
    }
    fn plan(self) -> &'static Plan {
        &PLANS[self as usize]
    }
}

/// Natural spans the plant is drawn from (m, rad).
struct Plan {
    stems: [u32; 2],
    basal: [u32; 2],
    stem_leaves: u32,
    height: [f32; 2],
    leaf: [f32; 2],
    width: [f32; 2],
    /// Heads of a stem, open and not; how far the head cluster spreads around the stem's top.
    heads: [u32; 2],
    spread: f32,
    /// Disc width, ray length and width, ray count. Yarrow: of one of its tiny heads.
    disc: [f32; 2],
    ray: [f32; 2],
    ray_w: f32,
    rays: [u32; 2],
}
const PLANS: [Plan; 4] = [
    Plan { stems: [2, 8], basal: [0, 0], stem_leaves: 14, height: [0.38, 0.86], leaf: [0.030, 0.080], width: [0.006, 0.018], heads: [3, 8], spread: 0.09, disc: [0.007, 0.013], ray: [0.009, 0.017], ray_w: 0.0060, rays: [10, 14] },
    Plan { stems: [1, 5], basal: [0, 0], stem_leaves: 22, height: [0.55, 1.09], leaf: [0.050, 0.110], width: [0.013, 0.027], heads: [4, 16], spread: 0.09, disc: [0.012, 0.018], ray: [0.013, 0.024], ray_w: 0.0032, rays: [8, 18] },
    Plan { stems: [8, 22], basal: [0, 0], stem_leaves: 8, height: [0.30, 0.62], leaf: [0.038, 0.090], width: [0.007, 0.019], heads: [1, 4], spread: 0.05, disc: [0.011, 0.018], ray: [0.008, 0.017], ray_w: 0.00085, rays: [75, 150] },
    Plan { stems: [1, 5], basal: [6, 14], stem_leaves: 7, height: [0.25, 0.65], leaf: [0.070, 0.180], width: [0.014, 0.032], heads: [40, 110], spread: 0.0, disc: [0.002, 0.003], ray: [0.002, 0.003], ray_w: 0.0025, rays: [3, 6] },
];
/// Width of a yarrow's flat head (m).
const CORYMB: [f32; 2] = [0.045, 0.105];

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
    let x = h(addr, seed, 0x6173, 0);
    [count(w.plan().stems, x[0]), count(w.plan().basal, x[1])]
}

/// Leaves are the basal ones first (yarrow only), then `stem_leaves` on every stem.
pub fn herb(w: Which, addr: [u32; 3], seed: u32) -> Herb {
    let [stems, basal] = counts(w, addr, seed);
    let leaves = basal + stems * w.plan().stem_leaves;
    let height_m = (0..stems).map(|k| stem(w, addr, seed, k).height_m).fold(0.0, f32::max);
    let crown_r_m = (0..leaves)
        .map(|k| {
            let l = leaf(w, addr, seed, k);
            l.base[0].hypot(l.base[1]) + l.len_m * l.rise.cos()
        })
        .fold(0.0, f32::max);
    Herb { stems, leaves, parts: w.species().parts, height_m, crown_r_m }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stem {
    /// Azimuth and lean from upright (rad), height of the top (m).
    pub az: f32,
    pub lean: f32,
    pub height_m: f32,
    /// Heads the stem carries, and how many of them are open at the peak of bloom.
    pub heads: u32,
    pub open: u32,
    /// Width of the flat cluster of a yarrow (m), else 0.
    pub corymb_m: f32,
}
pub fn stem(w: Which, addr: [u32; 3], seed: u32, k: u32) -> Stem {
    let (p, x, y) = (w.plan(), h(addr, seed, 0x7374, k), h(addr, seed, 0x7375, k));
    let heads = count(p.heads, x[3]);
    Stem {
        az: k as f32 * GOLDEN + mix([-0.5, 0.5], x[0]),
        lean: mix([0.04, 0.38], x[1]),
        height_m: mix(p.height, x[2]),
        heads,
        // half of a cluster is open at once; a yarrow's opens together
        open: if w == Yarrow { heads } else { heads.div_ceil(2) },
        corymb_m: if w == Yarrow { mix(CORYMB, y[0]) } else { 0.0 },
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaf {
    /// Foot of the leaf relative to the root (m), azimuth, angle above level (rad).
    pub base: [f32; 3],
    pub az: f32,
    pub rise: f32,
    pub len_m: f32,
    pub width_m: f32,
}
pub fn leaf(w: Which, addr: [u32; 3], seed: u32, k: u32) -> Leaf {
    let (p, x, y) = (w.plan(), h(addr, seed, 0x6c66, k), h(addr, seed, 0x6c67, k));
    let basal = counts(w, addr, seed)[1];
    let (mut base, mut az, mut size) = ([0.0; 3], k as f32 * GOLDEN + mix([-0.3, 0.3], x[1]), 1.0);
    if k >= basal {
        let (s, i) = ((k - basal) / p.stem_leaves, (k - basal) % p.stem_leaves);
        let st = stem(w, addr, seed, s);
        let v = (i as f32 + 0.5) / p.stem_leaves as f32;
        let r = st.height_m * v * 0.85 * st.lean.tan();
        base = [r * st.az.cos(), r * st.az.sin(), st.height_m * v * 0.85];
        // goldeneye: opposite pairs, each a quarter turn on; the others spiral
        az = st.az + if w == Goldeneye { i.div_euclid(2) as f32 * 1.571 + (i % 2) as f32 * 3.1416 } else { i as f32 * GOLDEN } + mix([-0.25, 0.25], x[1]);
        size = match w {
            Yarrow => 0.75 - 0.45 * v,
            // Engelmann aster: largest at the middle, scales at the foot
            Aster => 1.0 - 1.1 * (v - 0.5).abs(),
            _ => 1.0 - 0.45 * v,
        };
    }
    Leaf { base, az, rise: mix([0.10, 0.95], x[2]), len_m: mix(p.leaf, x[0]) * size, width_m: mix(p.width, y[0]) * size.sqrt() }
}
/// Half width of a leaf over its widest, `v` from foot to tip. Yarrow: the outline that its
/// feather segments fill; [`feather`] cuts them.
pub fn leaf_half_width(w: Which, v: f32) -> f32 {
    let at: f32 = [0.33, 0.45, 0.50, 0.55][w as usize];
    let p = at.ln() / 0.5f32.ln();
    (std::f32::consts::PI * v.clamp(0.0, 1.0).powf(1.0 / p)).sin().max(0.0).powf(0.8)
}
/// Is a point of a yarrow leaf green: midrib, or one of `FEATHER` slender segments a side.
pub fn feather(v: f32, u: f32) -> bool {
    u.abs() < 0.10 || (v * FEATHER as f32 - u.abs() * 0.8).rem_euclid(1.0) < FEATHER_FILL
}
pub const FEATHER: u32 = 18;
pub const FEATHER_FILL: f32 = 0.55;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    /// Centre relative to the root (m), azimuth and angle above the horizon it faces.
    pub at: [f32; 3],
    pub az: f32,
    pub up: f32,
    pub disc_m: f32,
    pub ray_m: f32,
    pub rays: u32,
}
impl Head {
    pub fn width_m(&self) -> f32 {
        self.disc_m + 2.0 * self.ray_m
    }
}
/// Head `i` of stem `k`; for yarrow one of the tiny heads in the flat cluster.
pub fn head(w: Which, addr: [u32; 3], seed: u32, k: u32, i: u32) -> Head {
    let (p, st) = (w.plan(), stem(w, addr, seed, k));
    let (x, y) = (h(addr, seed, 0x6864, k * 128 + i), h(addr, seed, 0x6865, k * 128 + i));
    let r0 = st.height_m * st.lean.tan();
    let q = ((i as f32 + 0.5) / st.heads as f32).sqrt();
    let r = if w == Yarrow { 0.5 * st.corymb_m } else { p.spread } * q;
    let a = i as f32 * GOLDEN + st.az;
    Head {
        at: [r0 * st.az.cos() + r * a.cos(), r0 * st.az.sin() + r * a.sin(), st.height_m - r * if w == Yarrow { 0.2 } else { 0.8 }],
        az: a,
        up: if w == Yarrow { 1.45 } else { mix([0.5, 1.45], x[0]) },
        disc_m: mix(p.disc, x[1]),
        ray_m: mix(p.ray, x[2]),
        rays: count(p.rays, y[0]),
    }
}
/// Share of the ring of rays that is petal and not gap, at the middle of the rays. Engelmann
/// aster shows the ground between its few rays, fleabane none.
pub fn ray_fill(w: Which, hd: &Head) -> f32 {
    let r = 0.5 * (hd.disc_m + hd.ray_m);
    (hd.rays as f32 * w.plan().ray_w * 0.9 / (std::f32::consts::TAU * r)).min(1.0)
}

// ------------------------------------------------------------------ the year

/// Days the bloom comes later per 100 m, from the dated records. The engine uses 3.3 for all.
pub const DAYS_PER_100M: [f32; 4] = [0.0, 0.3, 1.9, 2.4];
/// First, full from, full to, last day in flower at [`YEAR_ELEV_M`].
pub const FLOWERING: [[f32; 4]; 4] = [[188., 210., 255., 276.], [190., 206., 228., 250.], [174., 190., 212., 232.], [165., 189., 226., 258.]];
pub const YEAR_ELEV_M: f32 = 2300.0;

fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Share of the plants in flower on day `doy` at `elev_m`.
pub fn in_flower(w: Which, doy: f32, elev_m: f32) -> f32 {
    let d = doy - (elev_m - YEAR_ELEV_M) / 100.0 * DAYS_PER_100M[w as usize];
    let f = FLOWERING[w as usize];
    step(f[0], f[1], d) * (1.0 - step(f[2], f[3], d))
}
/// Yarrow keeps its flat heads after bloom, dry and tan, until snow: share of heads that are dry.
pub fn heads_dry(doy: f32, elev_m: f32) -> f32 {
    let f = FLOWERING[Yarrow as usize];
    step(f[2], f[3], doy - (elev_m - YEAR_ELEV_M) / 100.0 * DAYS_PER_100M[Yarrow as usize])
}
pub const DRY_HEAD: [f32; 3] = [0.295, 0.201, 0.100];

// ------------------------------------------------------------------ far means

/// Ground one mean plant hides from straight above in full bloom: leaves, rays, discs (m^2).
/// Measured on the forms themselves (test `far_means_match_the_plants`).
pub const HIDES_M2: [[f32; 3]; 4] = [[0.01285, 0.01215, 0.00158], [0.02239, 0.01483, 0.00294], [0.01476, 0.01884, 0.00420], [0.01558, 0.00713, 0.00463]];

/// Share of the ground hidden by plants standing at random at `plants_per_m2`.
pub fn cover(w: Which, plants_per_m2: f32) -> f32 {
    1.0 - (-plants_per_m2 * HIDES_M2[w as usize].iter().sum::<f32>()).exp()
}
/// Mean one-leaf and one-petal reflectance of a plant in bloom, from straight above, weighted
/// by visible area. No shadows in it.
pub fn mean_reflectance(w: Which) -> [f32; 3] {
    let (a, s) = (HIDES_M2[w as usize], &w.species().rgbt);
    std::array::from_fn(|c| (a[0] * s[LEAF as usize][c] + a[1] * s[PETAL as usize][c] + a[2] * s[CENTRE as usize][c]) / a.iter().sum::<f32>())
}

#[cfg(test)]
mod tests {
    use super::*;
    const N: u32 = 2000;
    fn at(q: u32) -> [u32; 3] {
        [q * 131 + 7, q * 57 + 1000, 2]
    }
    fn mean(v: &[f32]) -> f32 {
        v.iter().sum::<f32>() / v.len() as f32
    }
    #[track_caller]
    fn inside(what: &str, v: &[f32], r: [f32; 2]) {
        let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |a, &x| (a.0.min(x), a.1.max(x)));
        println!("{what}: {lo:.4} to {hi:.4}, mean {:.4} (table {:.4} to {:.4})", mean(v), r[0], r[1]);
        assert!(lo >= r[0] - 1e-5 && hi <= r[1] + 1e-5, "{what}: {lo} to {hi} outside {r:?}");
    }

    /// Ground hidden by one plant's leaves, rays and discs, by marking 3 mm squares.
    fn hidden(w: Which, a: [u32; 3]) -> [f32; 3] {
        const G: i32 = 420;
        let cell = 0.003f32;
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
            let (c, s, nv) = (l.az.cos(), l.az.sin(), (l.len_m / 0.0015).ceil() as i32);
            for iv in 0..nv {
                let v = (iv as f32 + 0.5) / nv as f32;
                let hw = 0.5 * l.width_m * leaf_half_width(w, v);
                let nu = (hw / 0.0015).ceil() as i32;
                for iu in -nu..=nu {
                    let u = iu as f32 / nu as f32;
                    if w != Yarrow || feather(v, u) {
                        let (t, x) = (v * l.len_m * l.rise.cos(), u * hw);
                        put(l.base[0] + c * t - s * x, l.base[1] + s * t + c * x, 1);
                    }
                }
            }
        }
        for k in 0..p.stems {
            for i in 0..stem(w, a, 1, k).open {
                let hd = head(w, a, 1, k, i);
                let (rad, disc, fill) = (0.5 * hd.width_m(), 0.5 * hd.disc_m, ray_fill(w, &hd));
                let samples = if w == Yarrow { 60 } else { 700 };
                for q in 0..samples {
                    let (rr, th) = (rad * ((q as f32 + 0.5) / samples as f32).sqrt(), q as f32 * GOLDEN);
                    // rays as sectors, so gaps are whole and not a mist
                    let sector = (th * hd.rays as f32 / std::f32::consts::TAU).rem_euclid(1.0);
                    if rr > disc && sector > fill {
                        continue;
                    }
                    let (x, y) = (rr * th.cos() * hd.up.sin(), rr * th.sin());
                    put(hd.at[0] + x * hd.az.cos() - y * hd.az.sin(), hd.at[1] + x * hd.az.sin() + y * hd.az.cos(), if rr > disc { 2 } else { 3 });
                }
            }
        }
        let mut n = [0u32; 4];
        g.iter().for_each(|&c| n[c as usize] += 1);
        [1, 2, 3].map(|v| n[v] as f32 * cell * cell)
    }

    #[test]
    fn far_means_match_the_plants() {
        const PLANTS: u32 = 1000;
        let mut off = vec![];
        let all = std::thread::scope(|s| ALL.map(|w| s.spawn(move || (0..PLANTS).map(|q| hidden(w, at(q + 50_000))).collect::<Vec<_>>())).map(|t| t.join().unwrap()));
        for w in ALL {
            let v = &all[w as usize];
            let m: [f32; 3] = std::array::from_fn(|i| v.iter().map(|x| x[i]).sum::<f32>() / PLANTS as f32);
            println!("{w:?} hides [{:.5}, {:.5}, {:.5}], cover at 1 per m2 {:.3}, mean {:?}", m[0], m[1], m[2], cover(w, 1.0), mean_reflectance(w));
            let have = HIDES_M2[w as usize];
            for i in 0..3 {
                if (m[i] / have[i] - 1.0).abs() >= 0.03 {
                    off.push(format!("{w:?} {i}: {} vs {}", m[i], have[i]));
                }
            }
            // stands: plants per m2 times ground hidden is the measured mean cover of aspen
            for (name, n, c) in w.extra().stands {
                assert_eq!(*name, "Aspen");
                let got = cover(w, *n);
                let s = w.species();
                let entry = s.density * s.drift_share * s.habitat[Habitat::Aspen as usize];
                // goldeneye is left three times commoner: the Wasatch has far more records of it
                if (entry / n - 1.0).abs() >= 0.05 && w != Goldeneye {
                    off.push(format!("{w:?} entry {entry} per m2 vs {n}"));
                }
                println!("  {n} per m2 hide {got:.5}, Mueggler {c}");
                if (got / c - 1.0).abs() >= 0.10 {
                    off.push(format!("{w:?} aspen cover {got} vs {c}"));
                }
            }
        }
        assert!(off.is_empty(), "{off:?}");
    }

    #[test]
    fn plants_stay_in_the_measured_ranges() {
        // widths: A Utah Flora 1987 (goldeneye 2 to 25 mm, fleabane 4 to 28); aster and yarrow
        // see the table
        let widths = [[0.002, 0.025], [0.003, 0.030], [0.004, 0.028], [0.005, 0.035]];
        let mut off = vec![];
        for w in ALL {
            let (s, e) = (w.species(), w.extra());
            let (mut hs, mut len, mut wid, mut crown, mut n) = (vec![], vec![], vec![], vec![], [0.0f32; 4]);
            for q in 0..N {
                let (a, p) = (at(q), herb(w, at(q), 1));
                crown.push(p.crown_r_m);
                n[0] += p.stems as f32 / N as f32;
                n[1] += p.leaves as f32 / N as f32;
                for k in 0..p.stems {
                    let st = stem(w, a, 1, k);
                    hs.push(st.height_m);
                    n[2] += if w == Yarrow { 1.0 } else { st.open as f32 } / N as f32;
                    n[3] += st.heads as f32 / N as f32;
                }
                for k in 0..p.leaves {
                    let l = leaf(w, a, 1, k);
                    len.push(l.len_m);
                    wid.push(l.width_m);
                }
            }
            println!("-- {w:?}: stems {:.2}, leaves {:.1}, open heads {:.1}, heads {:.1}", n[0], n[1], n[2], n[3]);
            inside("stem height", &hs, e.height_range_m);
            inside("leaf", &len, e.leaf_range_m);
            inside("leaf width", &wid, widths[w as usize]);
            inside("crown radius", &crown, [0.04, 0.75]);
            // the entry draws the same: open heads, leaves, height after the engine's scatter
            let drawn = if w == Yarrow { s.leaves as f32 } else { (s.stems * (s.leaves / 6)) as f32 };
            let engine = s.stem_m * if w == Yarrow { 0.86 } else { 0.92 } * 0.96;
            for (what, a, b, tol) in [("heads", n[2], s.stems as f32, 0.10), ("leaves", drawn, n[1], 0.15), ("height", engine, mean(&hs), 0.05), ("crown", mean(&crown), e.crown_r_m, 0.03), ("leaf length", s.leaf_m[0] * if w == Yarrow { 0.72 } else { 0.90 }, mean(&len), 0.20)] {
                if (a / b - 1.0).abs() >= tol {
                    off.push(format!("{w:?} {what}: {a} vs {b}"));
                }
            }
            match w {
                // Pardee 2018 in the BLM review: 15 stems on a plant
                Fleabane => assert!((n[0] - 15.0).abs() < 0.5),
                // BLM review: 6 to 30 heads and more
                Goldeneye => assert!(n[3] > 6.0 && n[3] < 32.0),
                _ => {}
            }
        }
        assert!(off.is_empty(), "{off:#?}");
    }

    #[test]
    fn heads_stay_in_the_measured_ranges() {
        // A Utah Flora 1987: disc or involucre width, ray length (m), ray count
        type Row = ([f32; 2], [f32; 2], [f32; 2]);
        let t: [Row; 4] = [
            ([0.006, 0.014], [0.007, 0.018], [10., 14.]),
            ([0.011, 0.025], [0.012, 0.025], [8., 23.]),
            ([0.011, 0.022], [0.007, 0.018], [75., 150.]),
            ([0.001, 0.006], [0.002, 0.0035], [3., 8.]),
        ];
        for (w, (disc, ray, rays)) in ALL.into_iter().zip(t) {
            let f: Vec<Head> = (0..N).flat_map(|q| (0..3).map(move |i| head(w, at(q), 1, 0, i))).collect();
            println!("-- {w:?}");
            inside("disc", &f.iter().map(|f| f.disc_m).collect::<Vec<_>>(), disc);
            inside("ray", &f.iter().map(|f| f.ray_m).collect::<Vec<_>>(), ray);
            inside("rays", &f.iter().map(|f| f.rays as f32).collect::<Vec<_>>(), rays);
            let fill = mean(&f.iter().map(|f| ray_fill(w, f)).collect::<Vec<_>>());
            println!("ray fill {fill:.2}");
            match w {
                Aster => assert!(fill < 0.6),
                Fleabane => assert!(fill > 0.85),
                Goldeneye => assert!(fill > 0.7),
                Yarrow => {
                    let c: Vec<f32> = (0..N).map(|q| stem(w, at(q), 1, 0).corymb_m).collect();
                    inside("corymb", &c, [0.04, 0.12]);
                    assert!((mean(&c) / ACMI2.head_m - 1.0).abs() < 0.03);
                }
            }
            if w != Yarrow {
                let d = mean(&f.iter().map(Head::width_m).collect::<Vec<_>>());
                assert!((d / w.species().head_m - 1.0).abs() < 0.05, "{w:?} head {d}");
            }
        }
    }

    /// Wasatch records (table, "Bloom"): day of 5, 10, 50, 90, 95% per band of ground height.
    #[test]
    fn bloom_follows_the_records() {
        type Band = (f32, [f32; 5]);
        let t: [&[Band]; 4] = [
            &[(1900., [178., 193., 242., 273., 278.]), (2300., [192., 201., 237., 269., 272.]), (2700., [202., 203., 236., 265., 271.])],
            &[(2300., [189., 199., 216., 256., 262.]), (2700., [193., 198., 215., 247., 253.])],
            &[(1900., [182., 185., 196., 220., 220.]), (2300., [176., 181., 199., 222., 239.]), (2700., [186., 187., 213., 231., 250.])],
            &[(1900., [157., 160., 191., 268., 281.]), (2300., [160., 171., 205., 253., 273.]), (2700., [173., 180., 210., 252., 270.])],
        ];
        for (w, bands) in ALL.into_iter().zip(t) {
            for (e, [p5, p10, p50, p90, p95]) in bands {
                let f = |d: f32| in_flower(w, d, *e);
                println!("{w:?} {e} m: {:.2} {:.2} {:.2} {:.2} {:.2}", f(*p5), f(*p10), f(*p50), f(*p90), f(*p95));
                assert!(f(p50 - 2.0) > 0.85 || f(p50 + 2.0) > 0.85, "{w:?} {e} m: {}", f(*p50));
                assert!(f(p5 - 14.0) < 0.10 && f(p95 + 14.0) < 0.10, "{w:?} {e} m too long");
            }
        }
        // FEIS, Ephraim Canyon, Utah: first yarrow in flower 29 June at 2,179 m, 21 July at 3,078 m
        for (d, e) in [(180.0, 2179.0), (202.0, 3078.0)] {
            assert!(in_flower(Yarrow, d - 14.0, e) < 0.15 && in_flower(Yarrow, d + 7.0, e) > 0.5);
        }
        // the entry in the engine's own rule agrees where the plants are commonest
        for w in ALL {
            let (b, e) = (w.species().bloom, if w == Goldeneye { 2500.0 } else { 2300.0 });
            for i in 0..4 {
                let day = b[i] + (e - 1500.0) * 0.033;
                assert!((day - FLOWERING[w as usize][i]).abs() < 2.0, "{w:?} {i}: {day}");
            }
        }
    }

    #[test]
    fn colours_stay_measured() {
        for w in ALL {
            let [r, g, b, _] = w.species().rgbt[LEAF as usize];
            assert!(g / r > 1.2 && g / r < 1.6 && b < r);
        }
        assert!(heads_dry(200.0, 2300.0) == 0.0 && heads_dry(270.0, 2300.0) == 1.0);
        let n = (0..100_000).filter(|i| feather((*i as f32 + 0.5) / 1e5, 0.5)).count() as f32 / 1e5;
        assert!((n - FEATHER_FILL).abs() < 0.01);
    }

    #[test]
    fn same_address_same_plant() {
        for w in ALL {
            for q in 0..200 {
                assert_eq!(herb(w, at(q), 1), herb(w, at(q), 1));
                assert_eq!(head(w, at(q), 1, 0, 2), head(w, at(q), 1, 0, 2));
            }
            assert_ne!(stem(w, at(1), 1, 0), stem(w, at(2), 1, 0));
            assert_ne!(stem(w, at(1), 1, 0), stem(w, at(1), 2, 0));
        }
    }
}
