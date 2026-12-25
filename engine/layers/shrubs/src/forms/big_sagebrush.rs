//! Big sagebrush (Artemisia tridentata) in its three subspecies: sizes, crown outline, spacing,
//! leaves, flower stalks, seasons and colour. Every number and its source:
//! `docs/research/species/big-sagebrush.md`. Pure functions of (integer address, seed); what
//! stands where, how many and which kind come from integers only (AGENTS.md rule 3).
//! Uses `std` alone, so it tests without the crate:
//! `rustc --edition 2024 -O --test layers/shrubs/src/forms/big_sagebrush.rs`.

use std::f32::consts::{PI, TAU};

/// One subspecies. Lengths in metres, leaves in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sage {
    pub name: &'static str,
    /// Top of the foliage of a mature plant, stalks not counted: least, median, most; spread of ln h.
    pub h: [f32; 3],
    pub h_sd: f32,
    /// Crown diameter (mean of two axes) at the median height, and its power of height.
    pub crown: [f32; 2],
    /// Share of the ground under crowns in an undisturbed stand.
    pub cover: f32,
    /// Plants per 2 m lattice cell in 1/65536: cover over mean crown area, as an integer.
    pub per_cell: u32,
    /// Main stems at the ground, and basal diameter over plant height.
    pub stems: [u32; 2],
    pub stem_d: f32,
    /// Lowest foliage over height at the centre, and how much it rises to the rim (Y shape).
    pub base: f32,
    pub flare: f32,
    /// How far the top falls from the centre toward the rim (the last tenth rounds off), and its
    /// unevenness.
    pub dome: f32,
    pub ragged: f32,
    /// Persistent leaf: length and width, each mean and standard deviation.
    pub leaf: [[f32; 2]; 2],
    /// Side margins of the wedge: 1 straight, above 1 bell-shaped, below 1 bulging.
    pub margin: f32,
    /// Flower stalk and leafy shoot: mean and standard deviation (m).
    pub stalk: [f32; 2],
    pub shoot: [f32; 2],
    /// Stalks rise only from the crown above this share of the height.
    pub stalk_from: f32,
    /// Day of the year flowering begins.
    pub bloom: f32,
}

pub const WYOMING: Sage = Sage {
    name: "Wyoming big sagebrush",
    h: [0.28, 0.50, 0.90],
    h_sd: 0.25,
    crown: [0.71, 0.80],
    cover: 0.12,
    per_cell: 73_600,
    stems: [2, 3],
    stem_d: 0.085,
    base: 0.10,
    flare: 0.10,
    dome: 0.50,
    ragged: 0.16,
    leaf: [[8.3, 2.8], [2.7, 0.8]],
    margin: 1.8,
    stalk: [0.104, 0.042],
    shoot: [0.047, 0.024],
    stalk_from: 0.35,
    bloom: 220.0,
};
pub const BASIN: Sage = Sage {
    name: "basin big sagebrush",
    h: [0.80, 1.50, 3.00],
    h_sd: 0.28,
    crown: [1.55, 0.85],
    cover: 0.15,
    per_cell: 19_000,
    stems: [1, 1],
    stem_d: 0.060,
    base: 0.30,
    flare: 0.12,
    dome: 0.36,
    ragged: 0.22,
    leaf: [[17.3, 3.1], [3.1, 0.7]],
    margin: 1.0,
    stalk: [0.201, 0.085],
    shoot: [0.112, 0.064],
    stalk_from: 0.35,
    bloom: 236.0,
};
pub const MOUNTAIN: Sage = Sage {
    name: "mountain big sagebrush",
    h: [0.33, 0.62, 1.20],
    h_sd: 0.24,
    crown: [0.90, 0.78],
    cover: 0.24,
    per_cell: 92_000,
    stems: [2, 4],
    stem_d: 0.085,
    base: 0.10,
    flare: 0.12,
    dome: 0.16,
    ragged: 0.05,
    leaf: [[12.0, 4.4], [3.0, 1.1]],
    margin: 0.8,
    stalk: [0.214, 0.060],
    shoot: [0.069, 0.020],
    stalk_from: 0.75,
    bloom: 200.0,
};
/// Lake Bonneville's terraces: plants shaped as the Wyoming, leaves of the mountain subspecies.
pub const BONNEVILLE: Sage = Sage { name: "Bonneville big sagebrush", leaf: MOUNTAIN.leaf, margin: MOUNTAIN.margin, ..WYOMING };

pub fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    // the bit pattern of stw_procgen_core::noise::pcg3d
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v = v.map(|x| x ^ (x >> 16));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v
}
fn u(x: u32) -> f32 {
    (x >> 8) as f32 / 16_777_216.0
}
fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Bell-shaped number, mean 0 and deviation 1, within +-2.45, from two hashes.
fn bell(h: u32, k: u32) -> f32 {
    let [a, b, c] = pcg3d([h, k, 0x5a6e]);
    ((u(a) + u(b) + u(c) + u(a.rotate_left(16) ^ b)) - 2.0) * 1.732
}

/// Shares (of 256) of basin and mountain big sagebrush at a height (m), soil depth (cm) and
/// wetness (0 ridge, 128 plane, 255 stream terrace); the rest is Wyoming in growth.
pub fn shares(height_m: i32, soil_cm: i32, wet: i32) -> [i32; 2] {
    // basin: soils of 0.9 m and deeper, in the drainages and valley bottoms, below 2,100 m
    let deep = ((soil_cm - 75) * 256 / 30).clamp(0, 256);
    let low = ((2100 - height_m) * 256 / 200).clamp(0, 256);
    let run = ((wet - 110) * 256 / 80).clamp(0, 256);
    let basin = (deep * low / 256) * run / 256;
    // mountain: from the upper terraces on; shallow soil keeps the Wyoming form higher up
    let line = 1600 + ((50 - soil_cm) * 6).clamp(0, 200) - ((wet - 128) * 100 / 128).clamp(-100, 100);
    let mountain = ((height_m - line + 125) * 256 / 250).clamp(0, 256);
    [basin, (256 - basin) * mountain / 256]
}

/// The subspecies of one plant; stands are mostly of one kind, so `drift` is a hash shared by
/// some 30 m of ground and `own` the plant's. `bonneville`: on the lake's terrace soils.
pub fn which(height_m: i32, soil_cm: i32, wet: i32, drift: u32, own: u32, bonneville: bool) -> &'static Sage {
    let [b, m] = shares(height_m, soil_cm, wet);
    let x = ((if own & 7 == 0 { own } else { drift }) >> 24) as i32;
    if x < b {
        &BASIN
    } else if x < b + m {
        &MOUNTAIN
    } else if bonneville {
        &BONNEVILLE
    } else {
        &WYOMING
    }
}

/// Plants of one 2 m lattice cell: how many, and where from its middle (m east, m north). The
/// counts of two cells differ by one at most and a pair takes opposite quarters, so gaps are
/// more even than chance; each plant is free within its quarter (a lone one in the cell), or
/// the lattice would show as rows.
pub fn stand(cell: [i32; 3], seed: [u32; 3], s: &Sage) -> (usize, [[f32; 2]; 4]) {
    let h = pcg3d([0, 1, 2].map(|i| cell[i] as u32 ^ seed[i]));
    let g = pcg3d([h[1], h[2], 0x7374_616e]);
    let n = (s.per_cell >> 16) + ((h[0] >> 16) < (s.per_cell & 0xffff)) as u32;
    let first = g[0] >> 30;
    let at = std::array::from_fn(|k| {
        let c = first ^ [0, 3, 1, 2][k];
        let j = pcg3d([g[1], g[2], k as u32]);
        let [x, y] = [u(j[0]) - 0.5, u(j[1]) - 0.5];
        if n == 1 { [2.0 * x, 2.0 * y] } else { [(c & 1) as f32 - 0.5 + x, (c >> 1) as f32 - 0.5 + y] }
    });
    (n.min(4) as usize, at)
}

/// One mature plant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plant {
    pub h: f32,
    /// Radius of the circle of the crown's area, long over short axis, direction of the long axis.
    pub r: f32,
    pub axes: f32,
    pub az: f32,
    pub stems: u32,
    /// Basal diameter of all main stems together (m).
    pub stem_d: f32,
    pub hash: u32,
}

pub fn plant(cell: [i32; 3], k: u32, seed: [u32; 3], s: &Sage) -> Plant {
    let a = pcg3d([0, 1, 2].map(|i| cell[i] as u32 ^ seed[i]));
    let b = pcg3d([a[0] ^ k.wrapping_mul(0x9e37_79b9), a[1], a[2] ^ 0x706c_616e]);
    let h = (s.h[1] * (s.h_sd * bell(b[0], 1)).exp()).clamp(s.h[0], s.h[2]);
    let r = 0.5 * s.crown[0] * (h / s.h[1]).powf(s.crown[1]) * (0.12 * bell(b[0], 2)).exp();
    let c = pcg3d(b);
    let stems = s.stems[0] + c[0] % (s.stems[1] - s.stems[0] + 1);
    Plant { h, r, axes: 1.0 + 0.35 * u(c[1]), az: u(c[2]) * PI, stems, stem_d: s.stem_d * h, hash: b[1] }
}

/// Lobes of a crown: waves of 2 to 6 round it, amplitude falling with number; deviation about 1.
fn lobes(hash: u32, k: u32, az: f32) -> f32 {
    (2..7u32).map(|n| ((n as f32 * az) + u(pcg3d([hash, k, n])[0]) * TAU).cos() / (n as f32).sqrt()).sum::<f32>() * 1.174
}

impl Plant {
    /// Crown radius in direction `az`.
    pub fn rim(&self, s: &Sage, az: f32) -> f32 {
        let (c, d) = ((az - self.az).cos(), (az - self.az).sin());
        let e = self.r / (c * c / self.axes + d * d * self.axes).sqrt();
        let amp = 0.04 + 0.5 * s.ragged;
        e * (1.0 + amp * lobes(self.hash, 1, az)) / (1.0 + amp * amp).sqrt()
    }
    /// Top of the foliage at `t` (0 middle, 1 rim) in direction `az`.
    pub fn top(&self, s: &Sage, az: f32, t: f32) -> f32 {
        let lump = 0.6 * lobes(self.hash, 2, az) * t.min(1.0) + 0.8 * lobes(self.hash, 3, 2.0 * az + 5.0 * t);
        let z = self.h * (1.0 - s.dome * t.powf(2.4) - 0.35 * t.powi(12)) * (1.0 + s.ragged * (0.5 * lump).clamp(-1.6, 1.0));
        z.max(self.base(s, t) + 0.08 * self.h)
    }
    /// Lowest foliage there: near the ground (U shape), or carried on a trunk (Y shape).
    pub fn base(&self, s: &Sage, t: f32) -> f32 {
        self.h * (s.base + s.flare * t + 0.12 * t.powi(12))
    }
    /// Flower stalk `k` of `stalks()`: foot (m, plant frame, z up) and length.
    pub fn stalk(&self, s: &Sage, k: u32) -> ([f32; 3], f32) {
        let a = pcg3d([self.hash, k, 0x5374]);
        let az = u(a[0]) * TAU;
        let t = u(a[1]).sqrt() * 0.95;
        let top = self.top(s, az, t);
        // even-topped plants send them up from the top, the others from the flanks too
        let low = (s.stalk_from * self.h).max(self.base(s, t)).min(top);
        let z = top - (top - low) * u(a[2]) * u(a[2]);
        let r = t * self.rim(s, az);
        ([r * az.cos(), r * az.sin(), z], (s.stalk[0] + s.stalk[1] * bell(a[0] ^ a[2], 3)).max(0.03))
    }
    /// Stalks of the plant: 120 per square metre of crown (estimate from photographs).
    pub fn stalks(&self) -> u32 {
        (120.0 * PI * self.r * self.r) as u32
    }
}

/// Length and width (mm) of a persistent leaf.
pub fn leaf_size(s: &Sage, hash: u32) -> [f32; 2] {
    // long leaves are wide ones: half of the spread is shared
    let (a, b) = (bell(hash, 4), bell(hash, 5));
    let len = (s.leaf[0][0] + s.leaf[0][1] * a).max(0.35 * s.leaf[0][0]);
    [len, (s.leaf[1][0] + s.leaf[1][1] * (0.7 * a + 0.714 * b)).max(0.35 * s.leaf[1][0])]
}

/// Whether a point is on the leaf: `x` from -0.5 to 0.5 across, `v` from 0 at the stem to 1 at
/// the tips. A wedge that ends in three blunt teeth, the middle one longest.
pub fn on_leaf(s: &Sage, x: f32, v: f32) -> bool {
    let x = x.abs();
    let wide = 0.5 * (0.16 + 0.84 * (v / 0.84).min(1.0).powf(s.margin));
    let tooth = |c: f32, half: f32, end: f32| (x - c).abs() < half * (1.0 - ((v - 0.80) / (end - 0.80)).clamp(0.0, 1.0).powi(2)).sqrt();
    if v <= 0.80 { x < wide } else { x < wide && (tooth(0.0, 0.17, 1.0) || tooth(0.33, 0.17, 0.95)) }
}

/// Share of the leaf area of early June still on the plant. The large spring leaves drop with
/// the summer drought; the small ones stay through the winter.
pub fn leaves_left(day: f32) -> f32 {
    let spring = 0.33 + 0.67 * step(80.0, 155.0, day);
    spring - 0.62 * step(165.0, 238.0, day) - 0.05 * step(238.0, 320.0, day)
}

/// Stalks: how far they are out (0 to 1), and how far turned from yellow-green to dry tan.
pub fn stalk_state(s: &Sage, day: f32) -> [f32; 2] {
    // last year's stand dry until the spring growth
    let old = 1.0 - step(75.0, 150.0, day);
    let new = step(s.bloom - 45.0, s.bloom, day);
    [old.max(new), if day < s.bloom - 45.0 { 1.0 } else { step(s.bloom + 50.0, s.bloom + 90.0, day) }]
}

/// Linear Rec.709 reflectance (docs/research/measured-optics.md): leaf, dead grey wood, dead
/// leaves and stalks (mixed leaf litter stands in).
pub const LEAF_RGB: [f32; 3] = [0.288, 0.307, 0.228];
pub const WOOD_RGB: [f32; 3] = [0.157, 0.127, 0.098];
pub const DRY_RGB: [f32; 3] = [0.227, 0.157, 0.096];
/// Whole crown from above, measured in Rush Valley, Utah: replaces the placeholder `SAGE_RGB`.
pub const CROWN_RGB: [f32; 3] = [0.094, 0.078, 0.049];
/// Light a crown loses in its own shade, and the share of scattered light that meets it again.
const SHADE: f32 = 0.370;
const AGAIN: f32 = 0.70;

/// What the eye meets in a crown, in 1/65536: leaf, grey wood; the rest is dead leaf and stalk.
pub fn seen(left: f32) -> [u32; 2] {
    let leaf = 1.0 - (-0.693 * left).exp(); // half of the view at full leaf
    [(leaf * 65536.0) as u32, ((1.0 - leaf) * 0.47 * 65536.0) as u32]
}
/// Colour of element `k` of a near crown: its own reflectance, before light and shade.
pub fn element_rgb(p: &Plant, k: u32, left: f32) -> [f32; 3] {
    let h = pcg3d([p.hash, k, 0x656c]);
    let [leaf, wood] = seen(left);
    let q = h[0] >> 16;
    let c = if q < leaf { LEAF_RGB } else if q < leaf + wood { WOOD_RGB } else { DRY_RGB };
    c.map(|x| x * (0.78 + 0.44 * u(h[1])))
}
/// A crown lit from above, given the mean reflectance of its elements.
pub fn crown_of(elements: [f32; 3]) -> [f32; 3] {
    elements.map(|x| SHADE * x / (1.0 - AGAIN * x))
}
/// Mean colour of a crown for the far view.
pub fn crown_rgb(left: f32) -> [f32; 3] {
    let [l, w] = seen(left).map(|q| q as f32 / 65536.0);
    crown_of(std::array::from_fn(|i| l * LEAF_RGB[i] + w * WOOD_RGB[i] + (1.0 - l - w) * DRY_RGB[i]))
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: [u32; 3] = [11, 22, 33];
    const ALL: [&Sage; 4] = [&WYOMING, &BASIN, &MOUNTAIN, &BONNEVILLE];

    fn many(s: &Sage) -> Vec<Plant> {
        (0..4000).map(|i| plant([i % 80, i / 80, 7], 0, SEED, s)).collect()
    }
    fn median(mut v: Vec<f32>) -> f32 {
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    }
    fn near(a: f32, b: f32, rel: f32, what: &str) {
        assert!((a / b - 1.0).abs() < rel, "{what}: {a} against {b}");
    }

    #[test]
    fn sizes_follow_the_table() {
        // median height and crown (m), least and most: table rows 1 to 4
        for (s, h, d) in [(&WYOMING, 0.50, 0.71), (&BASIN, 1.50, 1.55), (&MOUNTAIN, 0.62, 0.90)] {
            let v = many(s);
            near(median(v.iter().map(|p| p.h).collect()), h, 0.03, s.name);
            near(median(v.iter().map(|p| 2.0 * p.r).collect()), d, 0.03, s.name);
            assert!(v.iter().all(|p| p.h >= s.h[0] && p.h <= s.h[2] && (s.stems[0]..=s.stems[1]).contains(&p.stems)));
            for n in s.stems[0]..=s.stems[1] {
                assert!(v.iter().any(|p| p.stems == n));
            }
        }
    }

    #[test]
    fn outline_keeps_area_and_shape() {
        for s in ALL {
            let (mut area, mut round, mut top, mut edge) = (0.0, 0.0, 0.0, 0.0);
            let (mut rough, mut n) = (0.0, 0.0);
            for p in many(s).iter().take(1000) {
                let mut z = Vec::new();
                for k in 0..64 {
                    let a = k as f32 / 64.0 * TAU;
                    let r = p.rim(s, a);
                    assert!(r > 0.3 * p.r && r < 2.0 * p.r, "{} {r} {}", s.name, p.r);
                    area += 0.5 * r * r * TAU / 64.0;
                    assert!(p.base(s, 1.0) < p.top(s, a, 1.0), "{} has no foliage at the rim", s.name);
                    z.push(p.top(s, a, 0.5) / p.h);
                    edge += p.top(s, a, 0.8) / p.h / 64.0;
                }
                round += PI * p.r * p.r;
                top += p.top(s, 0.0, 0.0) / p.h;
                let m = z.iter().sum::<f32>() / 64.0;
                rough += (z.iter().map(|x| (x - m).powi(2)).sum::<f32>() / 64.0).sqrt();
                n += 1.0;
            }
            println!("{}: area {:.3}, middle {:.2} h, at 0.8 r {:.2} h, unevenness {:.3} h", s.name, area / round, top / n, edge / n, rough / n);
            near(area, round, 0.03, s.name);
            near(top / n, 1.0, 0.05, "top in the middle");
            // even-topped mountain plants against the uneven others
            if s.name == MOUNTAIN.name { assert!(edge / n > 0.85 && rough / n < 0.05) } else { assert!(edge / n < 0.80 && rough / n > 0.055) }
        }
    }

    /// Plants per cell times mean crown area is the table's cover; spacing is more regular than chance.
    #[test]
    fn cover_and_spacing() {
        for s in ALL {
            let area = many(s).iter().map(|p| PI * p.r * p.r).sum::<f32>() / 4000.0;
            let mut at = Vec::new();
            for i in 0..100 {
                for j in 0..100 {
                    let (n, o) = stand([i, j, 3], SEED, s);
                    at.extend(o[..n].iter().map(|o| [i as f32 * 2.0 + o[0], j as f32 * 2.0 + o[1]]));
                }
            }
            let dens = at.len() as f32 / 40_000.0;
            let inner: Vec<_> = at.iter().filter(|p| p.iter().all(|x| (8.0..190.0).contains(x))).collect();
            let gap = inner.iter().map(|p| at.iter().map(|q| (p[0] - q[0]).hypot(p[1] - q[1])).filter(|d| *d > 0.0).fold(9e9, f32::min)).sum::<f32>() / inner.len() as f32;
            let regular = gap * 2.0 * dens.sqrt();
            println!("{}: crown {area:.3} m2, {dens:.3} plants per m2, cover {:.3}, nearest neighbour {gap:.2} m, Clark-Evans {regular:.2}", s.name, dens * area);
            near(dens * area, s.cover, 0.05, s.name);
            let range = if s.name == BASIN.name { 0.98..1.2 } else { 1.1..1.35 };
            assert!(range.contains(&regular), "{}: {regular}", s.name);
        }
    }

    #[test]
    fn leaves_and_stalks_follow_the_table() {
        for (s, l, w, st) in [(&WYOMING, 8.3, 2.7, 0.104), (&BASIN, 17.3, 3.1, 0.201), (&MOUNTAIN, 12.0, 3.0, 0.214)] {
            let v: Vec<_> = (0..4000).map(|i| leaf_size(s, pcg3d([i, 1, 2])[0])).collect();
            near(v.iter().map(|x| x[0]).sum::<f32>() / 4000.0, l, 0.03, "leaf length");
            near(v.iter().map(|x| x[1]).sum::<f32>() / 4000.0, w, 0.03, "leaf width");
            let (mut len, mut n, mut low) = (0.0, 0.0, 0.0f32);
            for p in many(s).iter().take(1000) {
                for k in 0..20 {
                    let (f, l) = p.stalk(s, k);
                    assert!(f[2] <= 1.2 * p.h && f[2] > 0.0);
                    len += l;
                    n += 1.0;
                    low += (f[2] < 0.6 * p.h) as u32 as f32;
                }
            }
            near(len / n, st, 0.04, "stalk length");
            println!("{}: {:.2} of the stalks rise below 0.6 h", s.name, low / n);
            assert_eq!(low / n < 0.01, s.name == MOUNTAIN.name, "{}", s.name);
            // the blade fills about the share of its box that grow.rs counts (0.62), and has three tips
            let fill = (0..10_000).filter(|k| on_leaf(s, (k % 100) as f32 / 99.0 - 0.5, (k / 100) as f32 / 99.0)).count() as f32 / 1e4;
            println!("{}: blade fills {fill:.2} of its box", s.name);
            assert!((0.42..0.72).contains(&fill));
            let row: Vec<bool> = (0..200).map(|k| on_leaf(s, k as f32 / 199.0 - 0.5, 0.92)).collect();
            assert_eq!(row.windows(2).filter(|w| !w[0] && w[1]).count() + row[0] as usize, 3, "teeth");
        }
    }

    #[test]
    fn subspecies_by_height_and_soil() {
        let count = |h, soil, wet| {
            let mut n = [0; 3];
            for i in 0..4000u32 {
                let x = pcg3d([i, 5, 6]);
                let s = which(h, soil, wet, x[0], x[1], false).name;
                n[if s == WYOMING.name { 0 } else if s == BASIN.name { 1 } else { 2 }] += 1;
            }
            n.map(|x| x as f32 / 4000.0)
        };
        assert!(count(1450, 50, 128)[0] > 0.95); // terrace, shallow
        assert!(count(1350, 150, 220)[1] > 0.95); // stream terrace of the valley floor
        assert!(count(1900, 60, 128)[2] > 0.95); // montane
        assert_eq!(count(2300, 150, 255)[1], 0.0); // no basin sagebrush above 2,100 m
        assert!(count(1720, 20, 90)[0] > 0.6, "{:?}", count(1720, 20, 90)); // thin soil on a rib
        assert_eq!(which(1450, 50, 128, 1, 1, true).leaf, MOUNTAIN.leaf);
    }

    #[test]
    fn seasons() {
        near(leaves_left(155.0), 1.0, 0.01, "June");
        near(1.0 - leaves_left(238.0), 0.62, 0.05, "lost from June to August");
        near(leaves_left(20.0), 0.33, 0.01, "winter");
        near(leaves_left(365.0), leaves_left(0.0), 0.02, "new year");
        assert!(MOUNTAIN.bloom < WYOMING.bloom && WYOMING.bloom < BASIN.bloom);
        assert_eq!(stalk_state(&MOUNTAIN, 300.0), [1.0, 1.0]);
        assert_eq!(stalk_state(&BASIN, 240.0)[0], 1.0);
        assert_eq!(stalk_state(&BASIN, 365.0), stalk_state(&BASIN, 0.0));
    }

    /// Near elements and the far colour agree within 3%, and the late summer crown is the measured one.
    #[test]
    fn near_mean_is_far_mean() {
        for day in [155.0, 200.0, 238.0, 330.0] {
            let left = leaves_left(day);
            let mut m = [0.0f32; 3];
            for p in many(&WYOMING).iter().take(2000) {
                for k in 0..60 {
                    let c = element_rgb(p, k, left);
                    (0..3).for_each(|i| m[i] += c[i] / 120_000.0);
                }
            }
            let (near_c, far) = (crown_of(m), crown_rgb(left));
            println!("day {day}: leaf left {left:.2}, crown {:.3} {:.3} {:.3}", far[0], far[1], far[2]);
            (0..3).for_each(|i| near(near_c[i], far[i], 0.03, "near against far"));
        }
        let late = crown_rgb(leaves_left(238.0));
        (0..3).for_each(|i| near(late[i], CROWN_RGB[i], 0.07, "measured crown"));
    }

    #[test]
    fn same_address_same_plant() {
        for i in 0..1000 {
            let c = [i, -3 * i, 9];
            assert_eq!(plant(c, 1, SEED, &BASIN), plant(c, 1, SEED, &BASIN));
            assert_eq!(stand(c, SEED, &WYOMING), stand(c, SEED, &WYOMING));
        }
        assert_ne!(plant([1, 2, 3], 0, SEED, &BASIN), plant([1, 2, 3], 1, SEED, &BASIN));
        assert_eq!(pcg3d([1, 2, 3]), pcg3d([1, 2, 3]));
    }
}
