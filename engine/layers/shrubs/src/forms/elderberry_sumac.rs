//! Blue elderberry, red elderberry and smooth sumac on the Wasatch Front. Numbers, sources and
//! which of them are only estimates: `docs/research/species/elderberry-sumac.md`.
//!
//! The three `ShrubKind` entries carry most of the look. The functions carry what an entry cannot:
//! the sumac clone (outline, one sex, tallest in the middle, stems 0.57 m apart), the arching
//! stems of an elderberry and the leaflets of a feather-shaped leaf. Everything is a pure function
//! of (integer address, seed); what exists, how many and which kind use integers only.
#![allow(dead_code)]

#[path = "../kinds.rs"]
mod kinds;
use kinds::*;

const CREAM: [f32; 3] = [0.62, 0.58, 0.38];

pub const BLUE_ELDERBERRY: ShrubKind = ShrubKind {
    name: "blue elderberry",
    height_m: [2.0, 3.0, 4.4],
    width: 1.1,
    foot: 0.25,
    lobes: 10,
    lobe_r: 0.42,
    lobe_flat: 0.7,
    stems: 9,
    stem_r: 0.008,
    spread: 0.25,
    crook: 0.15,
    bark: [0.157, 0.127, 0.098],
    leaf: Leaf::Pinnate,
    leaf_m: [0.22, 0.16],
    leaf_up: -0.1,
    lai: 3.5,
    refl: [0.072, 0.105, 0.034],
    trans: [0.078, 0.105, 0.0],
    days: [120.0, 155.0, 283.0, 300.0],
    autumn: [0.40, 0.33, 0.05],
    accent: CREAM,
    accent_share: 0.07,
    accent_days: [160.0, 205.0],
    clonal: false,
    share: [0.02, 0.03, 0.015, 0.02, 0.06, 0.05],
    elev_m: [1390.0, 1590.0, 2420.0, 2900.0],
    north: 0.1,
};

/// Lives near 2,700 m: its days are the days THERE. Do not shift them by elevation again.
pub const RED_ELDERBERRY: ShrubKind = ShrubKind {
    name: "red elderberry",
    height_m: [0.9, 1.7, 3.0],
    width: 1.1,
    foot: 0.10,
    lobes: 7,
    lobe_r: 0.45,
    lobe_flat: 0.8,
    stems: 3,
    stem_r: 0.0053,
    spread: 0.25,
    crook: 0.10,
    bark: [0.157, 0.127, 0.098],
    leaf: Leaf::Pinnate,
    leaf_m: [0.21, 0.15],
    leaf_up: 0.0,
    lai: 3.5,
    refl: [0.072, 0.105, 0.034],
    trans: [0.078, 0.105, 0.0],
    days: [135.0, 160.0, 262.0, 280.0],
    autumn: [0.40, 0.33, 0.05],
    accent: CREAM,
    accent_share: 0.05,
    accent_days: [155.0, 196.0],
    clonal: false,
    share: [0.0, 0.01, 0.0, 0.01, 0.05, 0.05],
    elev_m: [1820.0, 2370.0, 2960.0, 3250.0],
    north: 0.45,
};
pub const RED_ELDERBERRY_DAYS_AT_M: f32 = 2700.0;

/// One lattice crown (about 2 m wide) is a piece of a clone, not a plant: nine bare stems under
/// one flat canopy. The accent is the red cones, held from August to late April: its last day is
/// past 365 and wraps.
pub const SMOOTH_SUMAC: ShrubKind = ShrubKind {
    name: "smooth sumac",
    height_m: [0.82, 1.3, 1.85],
    width: 1.5,
    foot: 0.55,
    lobes: 7,
    lobe_r: 0.45,
    lobe_flat: 0.35,
    stems: 9,
    stem_r: 0.006,
    spread: 0.9,
    crook: 0.35,
    bark: [0.179, 0.156, 0.111],
    leaf: Leaf::Pinnate,
    leaf_m: [0.37, 0.15],
    leaf_up: 0.1,
    lai: 2.5,
    refl: [0.065, 0.097, 0.036],
    trans: [0.068, 0.095, 0.0],
    days: [115.0, 145.0, 279.0, 300.0],
    autumn: [0.32, 0.07, 0.05],
    accent: [0.16, 0.025, 0.018],
    accent_share: 0.02,
    accent_days: [213.0, 480.0],
    clonal: true,
    share: [0.02, 0.005, 0.01, 0.04, 0.0, 0.0],
    elev_m: [1290.0, 1380.0, 1690.0, 1850.0],
    north: -0.7,
};

/// A second colour of the crown over the year; `ShrubKind` holds one (the flowers).
pub struct Accent {
    pub rgb: [f32; 3],
    pub share: f32,
    pub days: [f32; 2],
}
pub const BLUE_ELDERBERRY_FRUIT: Accent = Accent { rgb: [0.17, 0.21, 0.32], share: 0.05, days: [220.0, 275.0] };
pub const RED_ELDERBERRY_FRUIT: Accent = Accent { rgb: [0.35, 0.02, 0.02], share: 0.03, days: [201.0, 250.0] };

/// Same function as `stw_procgen_core::noise::pcg3d`.
fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    for pass in 0..2 {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        if pass == 0 {
            v = v.map(|x| x ^ (x >> 16));
        }
    }
    v
}
fn hash(a: [i32; 3], seed: [u32; 3]) -> [u32; 3] {
    pcg3d(std::array::from_fn(|i| a[i] as u32 ^ seed[i]))
}
/// Integer in 0..n from the high bits of a hash word.
fn below(h: u32, n: u32) -> u32 {
    ((h as u64 * n as u64) >> 32) as u32
}
fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

// ---------------------------------------------------------------- smooth sumac: the clone

/// Stem spacing (mm): 1 / 0.57^2 = 3.1 stems per m^2.
pub const SUMAC_SPACING_MM: i64 = 570;
pub const SUMAC_LEAVES_PER_TIP: u32 = 10;
/// Share of the tips of a female clone that carry a fruit cone.
pub const SUMAC_CONES_256: u32 = 112;
/// Ground hidden by the leaves inside a clone, seen from straight above, full leaf.
pub const SUMAC_CLONE_COVER: f32 = 0.76;
/// Mean clone area (m^2), for the number of clones a cover needs.
pub const SUMAC_CLONE_AREA_M2: f32 = 58.4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SumacClone {
    /// Half length and half width (mm) and the long axis' direction (rad from east).
    pub half_mm: [i64; 2],
    pub turn: f32,
    /// Smooth sumac has separate sexes and a clone has one: only half the clones carry cones.
    pub female: bool,
    /// Height of the oldest stems, in the middle (m).
    pub top_m: f32,
    /// Day of the year the clone is half turned: a clone turns as one plant.
    pub turned: u32,
    key: [u32; 3],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SumacStem {
    /// Foot in the clone's own axes (mm).
    pub at_mm: [i64; 2],
    pub h: f32,
    /// Leafy tips: the bare stem forks 0 to 4 times.
    pub tips: u32,
    pub cones: u32,
}

pub fn sumac_clone(addr: [i32; 3], seed: [u32; 3]) -> SumacClone {
    let a = hash(addr, seed);
    let b = pcg3d([a[0] ^ 0x5af1, a[1], a[2]]);
    // half length 2 to 20 m, most of them small: a product of three draws
    let q = (a[0] >> 22) as i64 * ((a[0] >> 12) & 1023) as i64 * ((a[0] >> 2) & 1023) as i64; // 0 to 2^30
    let long = 2000 + ((q * 18_010) >> 30).min(18_000);
    let wide = long * (55 + below(a[1], 41) as i64) / 100;
    SumacClone {
        half_mm: [long, wide],
        turn: unit(a[2]) * std::f32::consts::PI,
        female: b[0] >> 31 == 1,
        top_m: 2.1 + 0.6 * unit(b[1]),
        turned: 267 + below(b[2], 25),
        key: b,
    }
}

impl SumacClone {
    pub fn area_m2(&self) -> f32 {
        std::f32::consts::PI * self.half_mm[0] as f32 * self.half_mm[1] as f32 * 1e-6
    }
    /// Lattice cells to visit on each axis: -n..=n.
    pub fn reach(&self) -> [i32; 2] {
        self.half_mm.map(|m| (m / SUMAC_SPACING_MM + 1) as i32)
    }
    /// The stem of a cell of the clone's jittered lattice, if it stands inside the outline.
    pub fn stem(&self, i: i32, j: i32) -> Option<SumacStem> {
        let h = hash([i, j, 0x0573], self.key);
        let g = pcg3d([h[2], h[0], h[1]]);
        let at = |c: i32, h: u32| c as i64 * SUMAC_SPACING_MM + below(h, SUMAC_SPACING_MM as u32) as i64 - SUMAC_SPACING_MM / 2;
        let (x, y) = (at(i, h[0]), at(j, h[1]));
        let [a, b] = self.half_mm;
        let (d, one) = (x * x * b * b + y * y * a * a, a * a * b * b);
        if d > one {
            return None;
        }
        // oldest and tallest in the middle, last year's sprouts at the rim (Gilbert's pyramid)
        let rho = (d as f64 / one as f64).sqrt() as f32;
        let height = self.top_m * (1.0 - 0.68 * rho) * (0.88 + 0.24 * unit(g[0]));
        let tips = 1 + below(g[1], 5);
        let cones = if self.female { (0..tips).filter(|k| ((g[2] >> (6 * k)) & 63) * 4 < SUMAC_CONES_256).count() as u32 } else { 0 };
        Some(SumacStem { at_mm: [x, y], h: height, tips, cones })
    }
}

// ---------------------------------------------------------------- elderberry: arching stems

/// Stem from the root crown: rises steeply, bends out under its own weight. Point at t (0 to 1)
/// is `foot (1-t)^2 + 2 t (1-t) mid + t^2 tip`, metres, z up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arch {
    pub foot: [f32; 3],
    pub mid: [f32; 3],
    pub tip: [f32; 3],
    pub radius: f32,
}
impl Arch {
    pub fn at(&self, t: f32) -> [f32; 3] {
        let s = 1.0 - t;
        std::array::from_fn(|k| s * s * self.foot[k] + 2.0 * t * s * self.mid[k] + t * t * self.tip[k])
    }
}

/// Stem count of a plant: red 1 to 7, mean 3 (counted in Washington); blue 5 to 13, mean 9.
pub fn elder_stem_count(red: bool, addr: [i32; 3], seed: [u32; 3]) -> u32 {
    let h = pcg3d(hash(addr, seed));
    // 16 slots
    const RED: [u32; 16] = [1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 5, 5, 7];
    const BLUE: [u32; 16] = [5, 6, 7, 7, 8, 8, 9, 9, 9, 9, 10, 10, 11, 11, 12, 13];
    (if red { RED } else { BLUE })[(h[0] >> 28) as usize]
}

/// Stem `k` of `n` of a plant `h` tall with crown radius `r` (m). Stem 0 is the tallest.
pub fn elder_stem(red: bool, addr: [i32; 3], seed: [u32; 3], k: u32, n: u32, h: f32, r: f32) -> Arch {
    let kind = if red { &RED_ELDERBERRY } else { &BLUE_ELDERBERRY };
    let g = hash([k as i32, n as i32, 0x0e1d], hash(addr, seed));
    let q = pcg3d(g);
    let az = std::f32::consts::TAU * ((k as f32 + 0.6 * unit(g[0])) * 0.618_034 + unit(hash(addr, seed)[0]));
    // the first stands up, the others lean out further the lower they end
    let out = if k == 0 { 0.30 } else { 0.55 + 0.33 * unit(g[1]) };
    let top = if k == 0 { 0.95 } else { 0.95 - 0.45 * unit(g[2]) * out / 0.88 };
    let (s, c) = az.sin_cos();
    let f = kind.spread * r * unit(q[0]);
    let m = f + 0.30 * (out * r - f);
    Arch {
        foot: [f * c, f * s, 0.0],
        mid: [m * c, m * s, top * h * (0.72 + 0.16 * unit(q[1]))],
        tip: [out * r * c, out * r * s, top * h],
        radius: kind.stem_r * h * (0.75 + 0.5 * unit(q[2])),
    }
}

// ---------------------------------------------------------------- feather-shaped leaves

/// Leaflets of one leaf: always odd (pairs and one at the end).
pub fn leaflet_count(kind: &ShrubKind, h: u32) -> u32 {
    match kind.name {
        "smooth sumac" => 11 + 2 * (below(h, 6) + below(h.wrapping_mul(0x9e37_79b9), 6)), // 11 to 31, mean 21
        "red elderberry" => 5 + 2 * below(h, 2),
        _ => 5 + 2 * below(h, 3),
    }
}

/// One leaflet: where it sits on the stalk (0 foot, 1 end), side (-1, 1, 0 the end one), angle
/// to the stalk (rad), length and width (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaflet {
    pub t: f32,
    pub side: i32,
    pub angle: f32,
    pub len: f32,
    pub wid: f32,
}

/// Share of length times width that a lance-shaped leaflet fills.
pub const LEAFLET_FILL: f32 = 0.7;

pub fn leaflet(kind: &ShrubKind, n: u32, i: u32) -> Leaflet {
    let sumac = kind.name == "smooth sumac";
    // bare part of the stalk, longest leaflet over leaf length, width over length, angle
    let (bare, l, w, angle) = if sumac { (0.20, 0.232, 0.29, 1.13) } else { (0.28, 0.44, 0.38, 0.95) };
    let pairs = n / 2;
    if i == n - 1 {
        return Leaflet { t: 1.0, side: 0, angle: 0.0, len: 0.92 * l * kind.leaf_m[0], wid: 0.92 * l * w * kind.leaf_m[0] };
    }
    let u = (i / 2) as f32 / pairs as f32;
    // longest at the middle pairs, shorter at the foot and the end
    let size = l * kind.leaf_m[0] * (1.0 - 0.9 * (u - 0.42) * (u - 0.42));
    Leaflet { t: bare + (1.0 - bare) * u, side: if i % 2 == 0 { -1 } else { 1 }, angle, len: size, wid: size * w }
}

/// Area of a leaf (one side, m^2).
pub fn leaf_area(kind: &ShrubKind, n: u32) -> f32 {
    (0..n).map(|i| leaflet(kind, n, i)).map(|l| l.len * l.wid * LEAFLET_FILL).sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: [u32; 3] = [0x5057, 0x1234_5678, 0x9abc_def0];

    fn near(a: f32, b: f32, tol: f32, what: &str) {
        println!("{what}: {a:.3} (table {b:.3})");
        assert!((a / b - 1.0).abs() <= tol, "{what}: {a} against {b}");
    }
    fn stems(c: &SumacClone) -> Vec<SumacStem> {
        let [a, b] = c.reach();
        (-a..=a).flat_map(|i| (-b..=b).filter_map(move |j| c.stem(i, j))).collect()
    }

    #[test]
    fn hash_is_the_engines() {
        // the same three lines as layers/procgen-core/src/noise.rs, written out once more
        let mut v = [7u32, 11, 13].map(|x: u32| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        v = v.map(|x| x ^ (x >> 16));
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        assert_eq!(pcg3d([7, 11, 13]), v);
    }

    #[test]
    fn sumac_clones_hold_the_table() {
        let (mut hs, mut area, mut n, mut leaves, mut female, mut cones, mut tips) = (vec![], 0.0f64, 0u64, 0.0f64, 0, 0, 0);
        let mut size = vec![];
        for k in 0..2000 {
            let c = sumac_clone([k, -3 * k, 77], S);
            assert_eq!(c, sumac_clone([k, -3 * k, 77], S));
            // Gilbert: the largest clone 22 x 40 m
            assert!((2000..=20_000).contains(&c.half_mm[0]) && c.half_mm[1] * 100 >= c.half_mm[0] * 54 && c.half_mm[1] <= c.half_mm[0]);
            assert!((267..=291).contains(&c.turned));
            size.push(c.half_mm[0] as f32 * 0.002);
            female += c.female as u32;
            let st = stems(&c);
            assert_eq!(st, stems(&c));
            area += c.area_m2() as f64;
            n += st.len() as u64;
            for s in &st {
                assert!((0.4..=3.1).contains(&s.h) && (1..=5).contains(&s.tips) && s.cones <= s.tips);
                assert!(c.female || s.cones == 0);
                if c.female {
                    cones += s.cones;
                    tips += s.tips;
                }
                for t in 0..s.tips * SUMAC_LEAVES_PER_TIP {
                    let l = pcg3d([s.at_mm[0] as u32, s.at_mm[1] as u32, t])[0];
                    leaves += leaf_area(&SMOOTH_SUMAC, leaflet_count(&SMOOTH_SUMAC, l)) as f64;
                }
            }
            hs.extend(st.iter().map(|s| s.h));
        }
        hs.sort_by(f32::total_cmp);
        size.sort_by(f32::total_cmp);
        println!("clone length p10 {:.1} median {:.1} p90 {:.1} m", size[200], size[1000], size[1800]);
        let q = |p: f32| hs[(p * (hs.len() - 1) as f32) as usize];
        near(q(0.1), SMOOTH_SUMAC.height_m[0], 0.08, "sumac height p10");
        near(hs.iter().sum::<f32>() / hs.len() as f32, SMOOTH_SUMAC.height_m[1], 0.05, "sumac height mean");
        near(q(0.9), SMOOTH_SUMAC.height_m[2], 0.08, "sumac height p90");
        near((n as f64 / area) as f32, 3.08, 0.03, "sumac stems per m2");
        near((area / 2000.0) as f32, SUMAC_CLONE_AREA_M2, 0.03, "sumac clone area m2");
        near((leaves / area) as f32, SMOOTH_SUMAC.lai, 0.03, "sumac leaf area index, near against far");
        near(female as f32 / 2000.0, 0.5, 0.06, "female clones");
        near(cones as f32 / tips as f32, 0.44, 0.03, "tips with a cone");
        near((n as f64 / area) as f32 * std::f32::consts::PI * (0.5 * SMOOTH_SUMAC.width * SMOOTH_SUMAC.height_m[1]).powi(2), SMOOTH_SUMAC.stems as f32, 0.05, "stems in one lattice crown");
    }

    /// Ground hidden by the leaf whorls of the stems, point by point, against the far constant.
    #[test]
    fn sumac_cover_near_is_far() {
        let (mut hidden, mut points) = (0.0f64, 0u32);
        let mean_leaf = (0..4000).map(|k| leaf_area(&SMOOTH_SUMAC, leaflet_count(&SMOOTH_SUMAC, pcg3d([k, 1, 2])[0]))).sum::<f32>() / 4000.0;
        // a leaf arches out to 0.8 of its length from the tip and shows 0.85 of its area to the sky
        let reach = 0.8 * SMOOTH_SUMAC.leaf_m[0];
        let dens = SUMAC_LEAVES_PER_TIP as f32 * mean_leaf * 0.85 / (std::f32::consts::PI * reach * reach);
        for k in 0..1000 {
            let c = sumac_clone([k, 5, -k], S);
            // the tips of a stem stand on a circle of 0.28 m around it
            for p in 0..12u32 {
                let h = pcg3d([k as u32, p, 99]);
                let (r, (sn, cs)) = (unit(h[0]).sqrt() * 1e-3, (unit(h[1]) * std::f32::consts::TAU).sin_cos());
                let (x, y) = (r * cs * c.half_mm[0] as f32, r * sn * c.half_mm[1] as f32);
                let (ci, cj) = ((x / 0.57).round() as i32, (y / 0.57).round() as i32);
                let mut gap = 1.0f32;
                for i in ci - 2..=ci + 2 {
                    for j in cj - 2..=cj + 2 {
                        let Some(s) = c.stem(i, j) else { continue };
                        for t in 0..s.tips {
                            let a = (t as f32 / s.tips as f32 + unit(pcg3d([i as u32, j as u32, 5])[0])) * std::f32::consts::TAU;
                            let r = if s.tips == 1 { 0.0 } else { 0.28 };
                            let (dx, dy) = (s.at_mm[0] as f32 * 1e-3 + r * a.cos() - x, s.at_mm[1] as f32 * 1e-3 + r * a.sin() - y);
                            if dx * dx + dy * dy < reach * reach {
                                gap *= (-dens).exp();
                            }
                        }
                    }
                }
                hidden += (1.0 - gap) as f64;
                points += 1;
            }
        }
        near((hidden / points as f64) as f32, SUMAC_CLONE_COVER, 0.03, "sumac cover inside a clone");
    }

    #[test]
    fn elder_stems_hold_the_table() {
        for red in [false, true] {
            let kind = if red { &RED_ELDERBERRY } else { &BLUE_ELDERBERRY };
            let (h, r) = (kind.height_m[1], 0.5 * kind.width * kind.height_m[1]);
            let (mut count, mut wide, mut rad, mut lean) = (0, 0.0, 0.0, 0.0);
            for p in 0..4000 {
                let a = [p, 2 * p, -p];
                let n = elder_stem_count(red, a, S);
                assert!(if red { (1..=7).contains(&n) } else { (5..=13).contains(&n) });
                count += n;
                let mut top = 0.0f32;
                for k in 0..n {
                    let s = elder_stem(red, a, S, k, n, h, r);
                    assert_eq!(s, elder_stem(red, a, S, k, n, h, r));
                    let mut last = -1.0;
                    for t in 0..=16 {
                        let q = s.at(t as f32 / 16.0);
                        assert!(q[2] >= last - 1e-4 && q[0].hypot(q[1]) <= r, "a stem turns down or leaves the crown");
                        last = q[2];
                    }
                    let dir = |a: [f32; 3], b: [f32; 3]| (b[2] - a[2]).atan2((b[0] - a[0]).hypot(b[1] - a[1])).to_degrees();
                    let (d0, d1) = (dir(s.foot, s.mid), dir(s.mid, s.tip));
                    assert!(d0 > 65.0 && d1 < d0, "a fountain rises steeply and bends out: {d0} {d1}");
                    top = top.max(s.tip[2]);
                    wide += s.tip[0].hypot(s.tip[1]) / r;
                    rad += s.radius / h;
                    lean += d1;
                }
                // leaves stand 5% above the wood
                assert!((top / h - 0.95).abs() < 1e-4);
            }
            let c = count as f32;
            println!("{}: tips at {:.2} of the crown radius, outer half {:.0} degrees above level", kind.name, wide / c, lean / c);
            near(c / 4000.0, kind.stems as f32, 0.03, "stems per plant");
            near(rad / c, kind.stem_r, 0.03, "stem radius over height");
        }
    }

    #[test]
    fn leaves_hold_the_table() {
        for (kind, range, leaflet_m) in [(&BLUE_ELDERBERRY, 5..=9, 0.02..=0.15), (&RED_ELDERBERRY, 5..=7, 0.03..=0.17), (&SMOOTH_SUMAC, 11..=31, 0.05..=0.10)] {
            let (mut area, mut width) = (0.0, 0.0f32);
            for k in 0..3000u32 {
                let n = leaflet_count(kind, pcg3d([k, 3, 9])[0]);
                assert!(n % 2 == 1 && range.contains(&n));
                area += leaf_area(kind, n);
                for i in 0..n {
                    let l = leaflet(kind, n, i);
                    assert!(leaflet_m.contains(&l.len) && (0.0..=1.0).contains(&l.t), "{} {l:?}", kind.name);
                    width = width.max(2.0 * l.len * l.angle.sin());
                }
            }
            println!("{}: leaf {:.0} cm2", kind.name, area / 3000.0 * 1e4);
            near(width, kind.leaf_m[1], 0.06, "leaf width");
        }
    }

    #[test]
    fn entries_make_sense() {
        for k in [&BLUE_ELDERBERRY, &RED_ELDERBERRY, &SMOOTH_SUMAC] {
            assert!(k.height_m[0] < k.height_m[1] && k.height_m[1] < k.height_m[2]);
            assert!(k.elev_m.windows(2).all(|w| w[0] < w[1]) && k.days.windows(2).all(|w| w[0] < w[1]));
            let g = k.refl[1] / k.refl[0];
            assert!((1.2..=1.6).contains(&g), "one leaf is never emerald: {g}");
            for c in 0..3 {
                assert!(k.refl[c] + k.trans[c] < 0.5);
            }
        }
    }
}
