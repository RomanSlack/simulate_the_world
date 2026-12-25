//! Shrubs of the salt flats: greasewood, shadscale and fourwing saltbush. Sizes, crown outline,
//! spines, spacing, seasons and colour. Every number and its source:
//! `docs/research/species/greasewood-saltbush.md`. Pure functions of (integer address, seed);
//! what stands where, how many and which kind come from integers only (AGENTS.md rule 3).
//! Uses `std` alone, so it tests without the crate:
//! `rustc --edition 2024 -O --test layers/shrubs/src/forms/greasewood_saltbush.rs`.

use std::f32::consts::{PI, TAU};

/// One species. Lengths in metres, leaves in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SaltShrub {
    pub name: &'static str,
    /// Height of a mature plant: least, median, most; spread of ln h.
    pub h: [f32; 3],
    pub h_sd: f32,
    /// Crown diameter (mean of two axes) at the median height; it grows with height^0.85.
    pub crown: f32,
    /// Share of the ground under crowns in its own stand.
    pub cover: f32,
    /// Plants per 2 m lattice cell in 1/65536: cover over mean crown area, as an integer.
    pub per_cell: u32,
    /// How far a plant strays from the middle of its share of the cell: 1 all of it.
    pub stray: f32,
    /// Main stems at the ground.
    pub stems: [u32; 2],
    /// Lowest foliage over height; how far the top falls to the rim; unevenness of the crown.
    pub base: f32,
    pub dome: f32,
    pub ragged: f32,
    /// Leaf length and width (mm): least, middle, most.
    pub leaf: [[f32; 3]; 2],
    /// Side twigs end in spines, at about this angle to the branch (radians); 0: no spines.
    pub spine: f32,
    /// Share of the view of a crown in full leaf that is leaf.
    pub leafy: f32,
    pub leaf_rgb: [f32; 3],
    /// The leaf after the summer drought.
    pub late_rgb: [f32; 3],
}

pub const GREASEWOOD: SaltShrub = SaltShrub {
    name: "greasewood",
    h: [0.40, 0.95, 2.20],
    h_sd: 0.30,
    crown: 1.25,
    cover: 0.24,
    per_cell: 43_700,
    stray: 0.75,
    stems: [3, 8],
    base: 0.12,
    dome: 0.35,
    ragged: 0.18,
    leaf: [[12.0, 25.0, 38.0], [1.0, 1.5, 2.0]],
    spine: PI / 2.0,
    leafy: 0.60,
    leaf_rgb: [0.095, 0.118, 0.050],
    late_rgb: [0.150, 0.140, 0.050],
};
pub const SHADSCALE: SaltShrub = SaltShrub {
    name: "shadscale",
    h: [0.15, 0.28, 0.90],
    h_sd: 0.25,
    crown: 0.47,
    cover: 0.16,
    per_cell: 214_500,
    stray: 1.0,
    stems: [4, 9],
    base: 0.04,
    dome: 0.45,
    ragged: 0.08,
    leaf: [[6.0, 14.0, 25.0], [4.0, 10.0, 18.0]],
    spine: 0.9,
    leafy: 0.50,
    leaf_rgb: SALTBUSH_RGB,
    late_rgb: SALTBUSH_RGB,
};
pub const FOURWING: SaltShrub = SaltShrub {
    name: "fourwing saltbush",
    h: [0.30, 0.80, 2.10],
    h_sd: 0.35,
    crown: 0.98,
    cover: 0.02,
    per_cell: 5_600,
    stray: 1.0,
    stems: [3, 7],
    base: 0.06,
    dome: 0.40,
    ragged: 0.14,
    leaf: [[10.0, 25.0, 40.0], [2.0, 5.0, 8.0]],
    spine: 0.0,
    leafy: 0.55,
    leaf_rgb: SALTBUSH_RGB,
    late_rgb: SALTBUSH_RGB,
};

/// Linear Rec.709 reflectance (docs/research/measured-optics.md): `leaf_saltbush`, `twigs_dead`,
/// `litter_broadleaf` for ripe fruit and dry leaves. Greasewood's leaf is `leaf_willow` standing in.
pub const SALTBUSH_RGB: [f32; 3] = [0.281, 0.267, 0.122];
pub const WOOD_RGB: [f32; 3] = [0.157, 0.127, 0.098];
pub const DRY_RGB: [f32; 3] = [0.227, 0.157, 0.096];
/// Light a crown loses in its own shade, and the share of scattered light that meets it again:
/// fitted to measured crowns of sagebrush (forms/big_sagebrush.rs).
const SHADE: f32 = 0.370;
const AGAIN: f32 = 0.70;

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
/// Bell-shaped number, mean 0 and deviation 1, within +-3.5, from two hashes.
fn bell(h: u32, k: u32) -> f32 {
    let [a, b, c] = pcg3d([h, k, 0x5a6e]);
    let d = pcg3d([a, b, c])[0];
    (u(a) + u(b) + u(c) + u(d) - 2.0) * 1.732
}

/// The kind of one plant. Stands are nearly pure: `drift` is a hash shared by some 40 m of ground
/// and picks the stand, `own` is the plant's and picks the rare stranger. `salt_desert`: the
/// community is Mixed Salt Desert Scrub, otherwise Greasewood Flat.
pub fn which(salt_desert: bool, drift: u32, own: u32) -> &'static SaltShrub {
    let (d, o) = (drift >> 16, own >> 16);
    // stands of shadscale: 3 in 50 on the flat, 3 in 5 of the salt desert
    let shad = d < if salt_desert { 39_322 } else { 3_932 };
    // strangers by plant count: a big greasewood among shadscale, shadscale under greasewood
    match (shad, o) {
        (_, 0..1_311) => &FOURWING,
        (true, 1_311..2_900) => &GREASEWOOD,
        (true, _) => &SHADSCALE,
        (false, 1_311..4_600) => &SHADSCALE,
        (false, _) => &GREASEWOOD,
    }
}

/// Plants of one 2 m lattice cell: how many, and where from its middle (m east, m north).
pub fn stand(cell: [i32; 3], seed: [u32; 3], s: &SaltShrub) -> (usize, [[f32; 2]; 4]) {
    let h = pcg3d([0, 1, 2].map(|i| cell[i] as u32 ^ seed[i]));
    let g = pcg3d([h[1], h[2], 0x7361_6c74]);
    let n = (s.per_cell >> 16) + ((h[0] >> 16) < (s.per_cell & 0xffff)) as u32;
    let at = std::array::from_fn(|k| {
        let j = pcg3d([g[1], g[2], k as u32]);
        [j[0], j[1]].map(|x| 2.0 * s.stray * (u(x) - 0.5))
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
    /// Saltbushes have separate sexes; only females carry fruit.
    pub female: bool,
    pub hash: u32,
}

pub fn plant(cell: [i32; 3], k: u32, seed: [u32; 3], s: &SaltShrub) -> Plant {
    let a = pcg3d([0, 1, 2].map(|i| cell[i] as u32 ^ seed[i]));
    let b = pcg3d([a[0] ^ k.wrapping_mul(0x9e37_79b9), a[1], a[2] ^ 0x706c_616e]);
    let h = (s.h[1] * (s.h_sd * bell(b[0], 1)).exp()).clamp(s.h[0], s.h[2]);
    let r = 0.5 * s.crown * (h / s.h[1]).powf(0.85) * (0.12 * bell(b[0], 2)).exp();
    let c = pcg3d(b);
    let stems = s.stems[0] + c[0] % (s.stems[1] - s.stems[0] + 1);
    Plant { h, r, axes: 1.0 + 0.35 * u(c[1]), az: u(c[2]) * PI, stems, female: b[2] >> 31 == 1, hash: b[1] }
}

/// Lobes of a crown: waves of 2 to 6 round it, amplitude falling with number; deviation about 1.
fn lobes(hash: u32, k: u32, az: f32) -> f32 {
    (2..7u32).map(|n| ((n as f32 * az) + u(pcg3d([hash, k, n])[0]) * TAU).cos() / (n as f32).sqrt()).sum::<f32>() * 1.174
}

impl Plant {
    /// Crown radius in direction `az`.
    pub fn rim(&self, s: &SaltShrub, az: f32) -> f32 {
        let (c, d) = ((az - self.az).cos(), (az - self.az).sin());
        let e = self.r / (c * c / self.axes + d * d * self.axes).sqrt();
        let amp = 0.03 + 0.5 * s.ragged;
        e * (1.0 + amp * lobes(self.hash, 1, az)) / (1.0 + amp * amp).sqrt()
    }
    /// Lowest and highest foliage at `t` (0 middle, 1 rim) in direction `az`.
    pub fn span(&self, s: &SaltShrub, az: f32, t: f32) -> [f32; 2] {
        let lump = (0.4 * lobes(self.hash, 2, az) * t.min(1.0) + 0.4 * lobes(self.hash, 3, 2.0 * az + 5.0 * t)).clamp(-1.6, 1.0);
        let low = self.h * (s.base + 0.12 * t.powi(8));
        let top = self.h * (1.0 - s.dome * t.powf(2.4) - 0.25 * t.powi(12)) * (1.0 + s.ragged * lump);
        [low, top.max(low + 0.08 * self.h)]
    }
    /// Main stem `k` of `stems`: direction at the ground (unit, z up). They fan out from one crown.
    pub fn stem(&self, k: u32) -> [f32; 3] {
        let a = pcg3d([self.hash, k, 0x5374]);
        let az = (k as f32 + 0.6 * (u(a[0]) - 0.5)) / self.stems as f32 * TAU + self.az;
        let lean = 0.25 + 0.65 * u(a[1]);
        [lean.sin() * az.cos(), lean.sin() * az.sin(), lean.cos()]
    }
    /// Spine `k` on a branch of unit direction `d`: a unit direction at the species' angle to it.
    pub fn spine(&self, s: &SaltShrub, d: [f32; 3], k: u32) -> Option<[f32; 3]> {
        if s.spine == 0.0 {
            return None;
        }
        let a = pcg3d([self.hash, k, 0x7370]);
        let cross = |p: [f32; 3], q: [f32; 3]| [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]];
        let e = cross(d, if d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] });
        let l = e.iter().map(|x| x * x).sum::<f32>().sqrt();
        let e = e.map(|x| x / l);
        let f = cross(d, e);
        let (turn, tilt) = (u(a[0]) * TAU, s.spine + 0.15 * bell(a[1], 6));
        Some(std::array::from_fn(|i| tilt.cos() * d[i] + tilt.sin() * (turn.cos() * e[i] + turn.sin() * f[i])))
    }
}

/// Length and width (mm) of a leaf.
pub fn leaf_size(s: &SaltShrub, hash: u32) -> [f32; 2] {
    let a = bell(hash, 4); // long leaves are wide ones
    let of = |m: [f32; 3], x: f32| (m[1] + (m[2] - m[1]).min(m[1] - m[0]) * 0.45 * x).clamp(m[0], m[2]);
    [of(s.leaf[0], a), of(s.leaf[1], 0.7 * a + 0.714 * bell(hash, 5))]
}

/// Share of the leaf area of early June on the plant at a day of the year.
pub fn leaves_left(s: &SaltShrub, day: f32) -> f32 {
    if s.name == GREASEWOOD.name {
        // bare in winter
        return step(105.0, 145.0, day) * (1.0 - 0.25 * step(168.0, 227.0, day)) * (1.0 - step(275.0, 308.0, day));
    }
    let (winter, summer) = if s.name == SHADSCALE.name { (0.58, 0.65) } else { (0.55, 0.90) };
    let spring = winter + (1.0 - winter) * step(75.0, 145.0, day);
    spring - (1.0 - summer) * step(165.0, 205.0, day) - (summer - winter) * step(270.0, 335.0, day)
}
/// How far the leaf has turned to its late colour (0 to 1).
pub fn turned(day: f32) -> f32 {
    step(166.0, 227.0, day)
}
/// Share of the leaf view that ripe fruit takes, averaged over both sexes.
pub fn fruit(s: &SaltShrub, day: f32) -> f32 {
    let (peak, from, to) = if s.name == GREASEWOOD.name { (0.06, 200.0, 250.0) } else if s.name == SHADSCALE.name { (0.05, 230.0, 270.0) } else { (0.15, 235.0, 275.0) };
    // fourwing keeps its fruit into the next spring, the others lose it in autumn
    let old = if s.name == FOURWING.name { 1.0 - step(60.0, 120.0, day) } else { 0.0 };
    let gone = if s.name == FOURWING.name { 0.0 } else { step(290.0, 330.0, day) };
    peak * (step(from, to, day) * (1.0 - gone)).max(old)
}

/// What the eye meets in a crown, in 1/65536: leaf, ripe fruit; the rest is wood.
pub fn seen(s: &SaltShrub, day: f32) -> [u32; 2] {
    let leaf = 1.0 - (1.0 - s.leafy).powf(leaves_left(s, day));
    let f = fruit(s, day);
    [(leaf * (1.0 - f) * 65536.0) as u32, (f * 65536.0) as u32]
}
fn leaf_rgb(s: &SaltShrub, day: f32) -> [f32; 3] {
    std::array::from_fn(|i| s.leaf_rgb[i] + (s.late_rgb[i] - s.leaf_rgb[i]) * turned(day))
}
/// Colour of element `k` of a near crown: its own reflectance, before light and shade.
pub fn element_rgb(s: &SaltShrub, p: &Plant, k: u32, day: f32) -> [f32; 3] {
    let h = pcg3d([p.hash, k, 0x656c]);
    let [leaf, all] = seen(s, day);
    // of the saltbushes only females bear, twice the mean
    let fruit = if s.name == GREASEWOOD.name { all } else { 2 * all * p.female as u32 };
    let leaf = (leaf + all).saturating_sub(fruit);
    let q = h[0] >> 16;
    let c = if q < leaf { leaf_rgb(s, day) } else if q < leaf + fruit { DRY_RGB } else { WOOD_RGB };
    c.map(|x| x * (0.78 + 0.44 * u(h[1])))
}
/// A crown lit from above, given the mean reflectance of its elements.
pub fn crown_of(elements: [f32; 3]) -> [f32; 3] {
    elements.map(|x| SHADE * x / (1.0 - AGAIN * x))
}
/// Mean colour of a crown for the far view.
pub fn crown_rgb(s: &SaltShrub, day: f32) -> [f32; 3] {
    let [l, f] = seen(s, day).map(|q| q as f32 / 65536.0);
    let leaf = leaf_rgb(s, day);
    crown_of(std::array::from_fn(|i| l * leaf[i] + f * DRY_RGB[i] + (1.0 - l - f) * WOOD_RGB[i]))
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: [u32; 3] = [11, 22, 33];
    const ALL: [&SaltShrub; 3] = [&GREASEWOOD, &SHADSCALE, &FOURWING];

    fn many(s: &SaltShrub) -> Vec<Plant> {
        (0..4000).map(|i| plant([i % 80, i / 80, 7], 0, SEED, s)).collect()
    }
    fn median(mut v: Vec<f32>) -> f32 {
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    }
    fn near(a: f32, b: f32, rel: f32, what: &str) {
        assert!((a / b - 1.0).abs() < rel, "{what}: {a} against {b}");
    }

    /// Numbers typed from the table, not read from the constants.
    #[test]
    fn sizes_follow_the_table() {
        for (s, h, ratio, lo, hi) in [(&GREASEWOOD, 0.95, 1.32, 0.40, 2.20), (&SHADSCALE, 0.28, 1.68, 0.15, 0.90), (&FOURWING, 0.80, 1.23, 0.30, 2.10)] {
            let v = many(s);
            near(median(v.iter().map(|p| p.h).collect()), h, 0.03, s.name);
            near(median(v.iter().map(|p| 2.0 * p.r).collect()), h * ratio, 0.03, s.name);
            assert!(v.iter().all(|p| (lo..=hi).contains(&p.h)));
            for n in s.stems[0]..=s.stems[1] {
                assert!(v.iter().any(|p| p.stems == n));
            }
            near(v.iter().filter(|p| p.female).count() as f32, 2000.0, 0.05, "females");
        }
        // stand averages of greasewood on flats, 0.6 to 1.2 m (USGS SIR 2007-5078)
        let m = many(&GREASEWOOD).iter().map(|p| p.h).sum::<f32>() / 4000.0;
        assert!((0.6..=1.2).contains(&m), "{m}");
        let tall = many(&GREASEWOOD).iter().filter(|p| p.h > 1.0).count() as f32 / 4000.0;
        println!("greasewood: mean {m:.2} m, {tall:.2} of the plants above 1.0 m");
    }

    #[test]
    fn outline_keeps_area_and_height() {
        for s in ALL {
            let (mut area, mut round, mut top) = (0.0, 0.0, 0.0);
            for p in many(s).iter().take(1000) {
                for k in 0..64 {
                    let a = k as f32 / 64.0 * TAU;
                    let r = p.rim(s, a);
                    assert!(r > 0.3 * p.r && r < 2.0 * p.r);
                    area += 0.5 * r * r * TAU / 64.0;
                    for t in [0.0, 0.5, 1.0] {
                        let [low, high] = p.span(s, a, t);
                        assert!(low > 0.0 && low < high && high < 1.25 * p.h);
                    }
                }
                round += PI * p.r * p.r;
                top += p.span(s, 0.0, 0.0)[1] / p.h / 1000.0;
            }
            near(area, round, 0.03, s.name);
            near(top, 1.0, 0.05, "top in the middle");
        }
    }

    /// Plants per cell times mean crown area is the table's cover.
    #[test]
    fn cover_and_spacing() {
        for (s, cover, even, side) in [(&GREASEWOOD, 0.24, 1.08..1.4, 90), (&SHADSCALE, 0.16, 0.95..1.12, 50), (&FOURWING, 0.02, 0.9..1.12, 150)] {
            let area = many(s).iter().map(|p| PI * p.r * p.r).sum::<f32>() / 4000.0;
            let mut at = Vec::new();
            for i in 0..side {
                for j in 0..side {
                    let (n, o) = stand([i, j, 3], SEED, s);
                    at.extend(o[..n].iter().map(|o| [i as f32 * 2.0 + o[0], j as f32 * 2.0 + o[1]]));
                }
            }
            let dens = at.len() as f32 / (4 * side * side) as f32;
            let inner: Vec<_> = at.iter().filter(|p| p.iter().all(|x| (12.0..2.0 * side as f32 - 14.0).contains(x))).collect();
            let gap = inner.iter().map(|p| at.iter().map(|q| (p[0] - q[0]).hypot(p[1] - q[1])).filter(|d| *d > 0.0).fold(9e9, f32::min)).sum::<f32>() / inner.len() as f32;
            let regular = gap * 2.0 * dens.sqrt();
            println!("{}: crown {area:.3} m2, {dens:.3} plants per m2, cover {:.3}, Clark-Evans {regular:.2}", s.name, dens * area);
            near(dens * area, cover, 0.06, s.name);
            assert!(even.contains(&regular), "{}: {regular}", s.name);
        }
    }

    /// Stands hold their neighbour species as Utah Lake's do: cover 28.9 to 0.24 and 16.8 to 2.2.
    #[test]
    fn stands_are_nearly_pure() {
        let area = ALL.map(|s| many(s).iter().map(|p| PI * p.r * p.r).sum::<f32>() / 4000.0);
        for (desert, want) in [(false, 0.06), (true, 0.60)] {
            let mut stands = [0.0f32; 2];
            let mut by = [[0.0f32; 3]; 2];
            for d in 0..400u32 {
                let drift = pcg3d([d, 1, 2])[0];
                let mut n = [0.0f32; 3];
                for o in 0..500u32 {
                    let k = which(desert, drift, pcg3d([d, o, 9])[1]);
                    n[ALL.iter().position(|s| s.name == k.name).unwrap()] += 1.0;
                }
                let shad = (n[1] > n[0]) as usize;
                stands[shad] += 1.0 / 400.0;
                (0..3).for_each(|i| by[shad][i] += n[i] * area[i]);
            }
            println!("salt desert {desert}: shadscale stands {:.2}; shadscale over greasewood cover {:.3}; greasewood over shadscale {:.3}", stands[1], by[0][1] / by[0][0], by[1][0] / by[1][1]);
            assert!((stands[1] - want).abs() < 0.06);
            assert!((0.003..0.02).contains(&(by[0][1] / by[0][0]))); // 0.24 / 28.88 = 0.008
            assert!((0.09..0.28).contains(&(by[1][0] / by[1][1]))); // 2.22 / 16.80 = 0.13, the plants here are larger
        }
    }

    #[test]
    fn leaves_and_spines() {
        for (s, len, wid) in [(&GREASEWOOD, 12.0..=38.0, 1.0..=2.0), (&SHADSCALE, 6.0..=25.0, 4.0..=18.0), (&FOURWING, 10.0..=40.0, 2.0..=8.0)] {
            let v: Vec<_> = (0..4000).map(|i| leaf_size(s, pcg3d([i, 1, 2])[0])).collect();
            assert!(v.iter().all(|x| len.contains(&x[0]) && wid.contains(&x[1])));
            near(v.iter().map(|x| x[0]).sum::<f32>() / 4000.0, s.leaf[0][1], 0.03, "leaf length");
        }
        let (mut sum, mut n) = (0.0, 0.0);
        for p in many(&GREASEWOOD).iter().take(1000) {
            for k in 0..p.stems {
                let d = p.stem(k);
                let t = p.spine(&GREASEWOOD, d, k).unwrap();
                near(t.iter().map(|x| x * x).sum::<f32>(), 1.0, 0.01, "unit spine");
                sum += (0..3).map(|i| t[i] * d[i]).sum::<f32>().clamp(-1.0, 1.0).acos().to_degrees();
                n += 1.0;
            }
        }
        near(sum / n, 90.0, 0.02, "spine angle");
        assert!(many(&FOURWING)[0].spine(&FOURWING, [0.0, 0.0, 1.0], 1).is_none());
    }

    #[test]
    fn seasons() {
        assert_eq!(leaves_left(&GREASEWOOD, 20.0), 0.0); // bare in winter
        assert_eq!(leaves_left(&GREASEWOOD, 330.0), 0.0);
        near(leaves_left(&GREASEWOOD, 158.0), 1.0, 0.01, "greasewood in June");
        assert!(leaves_left(&SHADSCALE, 20.0) > 0.5); // most leaves stay
        assert!(leaves_left(&SHADSCALE, 215.0) < 0.7); // spring leaves dropped by late July
        for s in ALL {
            assert!((leaves_left(s, 365.0) - leaves_left(s, 0.0)).abs() < 0.01 && (fruit(s, 365.0) - fruit(s, 0.0)).abs() < 0.01, "new year");
        }
    }

    /// Near elements and the far colour agree within 3%; greasewood is green and dark, saltbush grey.
    #[test]
    fn near_mean_is_far_mean() {
        for s in ALL {
            for day in [20.0, 155.0, 240.0, 285.0] {
                let mut m = [0.0f32; 3];
                for p in many(s).iter() {
                    for k in 0..60 {
                        let c = element_rgb(s, p, k, day);
                        (0..3).for_each(|i| m[i] += c[i] / 240_000.0);
                    }
                }
                let (n, far) = (crown_of(m), crown_rgb(s, day));
                println!("{} day {day}: {:.3} {:.3} {:.3}", s.name, far[0], far[1], far[2]);
                (0..3).for_each(|i| near(n[i], far[i], 0.03, "near against far"));
            }
        }
        let (g, a) = (crown_rgb(&GREASEWOOD, 155.0), crown_rgb(&SHADSCALE, 155.0));
        assert!(g[1] > g[0] && a[1] < a[0] && g[1] < 0.65 * a[1], "{g:?} {a:?}");
    }

    #[test]
    fn same_address_same_plant() {
        for i in 0..1000 {
            let c = [i, -3 * i, 9];
            assert_eq!(plant(c, 1, SEED, &GREASEWOOD), plant(c, 1, SEED, &GREASEWOOD));
            assert_eq!(stand(c, SEED, &SHADSCALE), stand(c, SEED, &SHADSCALE));
        }
        assert_ne!(plant([1, 2, 3], 0, SEED, &GREASEWOOD), plant([1, 2, 3], 1, SEED, &GREASEWOOD));
        // integers that must be the same on every machine
        assert_eq!(pcg3d([1, 2, 3]), pcg3d([1, 2, 3]));
    }
}
