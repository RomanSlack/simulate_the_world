#[path = "../formation.rs"] mod formation;
use formation::*;

// Glacial till of the Wasatch: the boulder field on moraines, and polish with striations on the
// bedrock the ice crossed. Numbers and sources: docs/research/rocks/till.md.
// What exists, its size class, rock and shape kind come from integer hashing of the address.
// Sizes and positions are floats.

/// The last glaciation's till at Bells and Little Cottonwood canyons: granite boulders in brown
/// stony soil. `block` is the boulders over 0.224 m, `clasts` every stone over 0.144 m. `weathered` is the topsoil, `fresh` a scar in the till, `stained` the subsoil.
pub const FORMATION: Formation = Formation {
    name: "glacial till",
    class: 1,
    beds: None,
    bed_dip: None,
    joints: [None, None],
    block: range(0.29, 0.35, 0.55),
    block_ratio: [0.76, 0.57],
    block_round: 0.33,
    fresh: [0.356, 0.283, 0.211],
    weathered: [0.147, 0.112, 0.081],
    stained: [0.291, 0.176, 0.072],
    share: Shares { fresh: 0.02, stained: 0.05, varnish: 0.0, lichen_dark: 0.03, lichen_green: 0.0 },
    clasts: Some(Clasts { cover: 0.356, size: range(0.19, 0.23, 0.36), round: 0.33, rgb: BOULDER_PALE }),
    rough: range(0.02, 0.05, 0.15),
};
/// Granite boulders: whitish on the inner moraines, brownish and decayed on the old till.
pub const BOULDER_PALE: [f32; 3] = [0.303, 0.286, 0.258];
pub const BOULDER_BROWN: [f32; 3] = [0.236, 0.205, 0.165];

/// Mapped kind of till (`code` in `tools/till_units.py`), and bare rock the ice crossed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Till {
    /// Ridge of the last glaciation.
    Moraine,
    /// Its till without a ridge.
    Blanket,
    /// Older till: fewer boulders, brown and decayed.
    Old,
    /// High cirque moraines: angular blocks with little between them.
    Blocky,
    /// Polished bedrock with scattered erratics.
    Bare,
}

impl Till {
    pub fn from_code(code: u8) -> Option<Till> {
        [Till::Moraine, Till::Blanket, Till::Old, Till::Blocky, Till::Bare].get(code.wrapping_sub(1) as usize).copied()
    }
    /// Boulders with a middle axis over 0.224 m, in thousandths per square metre.
    pub const fn per_1000_m2(self) -> u32 {
        match self {
            Till::Moraine => 1300,
            Till::Blanket => 1200,
            Till::Old => 580,
            Till::Blocky => 2200,
            Till::Bare => 10,
        }
    }
}

/// Whose ice brought it: decides the rock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Valley {
    Bells,
    LittleCottonwood,
    Albion,
    Neffs,
    LakeBlanche,
}

/// Lithology ids of `LITHOLOGY`.
pub const QUARTZITE: u8 = 2;
pub const CARBONATE: u8 = 3;
pub const SHALE: u8 = 4;
pub const GRANITE: u8 = 5;

impl Valley {
    /// Shares of (granite, quartzite, carbonate, shale) in 256ths, for boulders and for cobbles.
    const fn rocks(self, cobble: bool) -> [u32; 4] {
        match (self, cobble) {
            (Valley::Bells, _) => [256, 0, 0, 0],
            (Valley::LittleCottonwood, false) => [230, 16, 8, 2],
            (Valley::LittleCottonwood, true) => [150, 60, 36, 10],
            (Valley::Albion, _) => [0, 96, 160, 0],
            (Valley::Neffs, _) => [0, 208, 30, 18],
            (Valley::LakeBlanche, _) => [0, 236, 0, 20],
        }
    }
}

/// Size classes of `terrain-micro/talus.rs`: middle axis from `SMALLEST_M` 2^k to twice that, one
/// candidate per cell of a lattice with edges of about `CELL_M` 2^k.
pub const CLASSES: u8 = 9;
pub const SMALLEST_M: f64 = 0.018;
const CELL_M: f64 = 0.0373;
/// N(>d) falls as d^-SIZE_POWER.
pub const SIZE_POWER: f64 = 3.6;
/// Boulders per cell in 2^-32, at one boulder over 0.224 m per 1000 m2: the size law summed over
/// each class (`thresholds_follow_the_size_law` checks it). Below class 3 the law would cover the
/// ground more than once, so gravel has a fixed share (`GRAVEL`).
const PER_CELL: [u32; CLASSES as usize] = [0, 0, 0, 1_723_100, 568_410, 187_510, 61_855, 20_405, 6_726];
const GRAVEL: [u32; 3] = [1_073_741_824, 944_892_805, 858_993_459];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boulder {
    /// Place in its cell, both in [0, 1).
    pub at: [f32; 2],
    /// Half axes (m), long to short. The short one stands on the ground.
    pub half: [f32; 3],
    /// Direction of the long axis (radians, any reference).
    pub turn: f32,
    /// Share of the short axis under the ground.
    pub sunk: f32,
    /// Corner radius over inscribed radius: 0 a sharp block, 1 a ball.
    pub round: f32,
    /// Flat ground-off underside, at this share of the short half axis.
    pub sole: Option<f32>,
    /// Scratches on the sole and the flanks.
    pub striated: bool,
    /// Lithology id.
    pub lith: u8,
    pub rgb: [f32; 3],
    pub seed: u32,
}

pub fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}
fn key(a: u32, b: u32, c: u32) -> u32 {
    hash(hash(a) ^ hash(b).rotate_left(13) ^ hash(c).rotate_left(7) ^ 0x7111_b0d5)
}
fn unit(h: u32) -> f32 {
    (hash(h) >> 8) as f32 / 16_777_216.0
}

/// The boulder of lattice cell (`ci`, `cj`) of size class `class` on cube face `face`, if there is
/// one. `area_1024` is the cell's true area over (`CELL_M` 2^class)^2, times 1024.
pub fn boulder(class: u8, face: u8, ci: u32, cj: u32, till: Till, valley: Valley, area_1024: u32) -> Option<Boulder> {
    let k = class as usize;
    let seed = key(ci, cj, class as u32 | (face as u32) << 5);
    let most = match GRAVEL.get(k) {
        Some(&g) if till == Till::Bare => g as u64 / 64,
        Some(&g) => g as u64,
        None => PER_CELL[k] as u64 * till.per_1000_m2() as u64,
    };
    if hash(seed ^ 0x11) as u64 >= most * area_1024 as u64 / 1024 {
        return None;
    }
    let u = |n: u32| unit(seed ^ n.wrapping_mul(0x9e37_79b9));
    let pick = |n: u32| hash(seed ^ n.wrapping_mul(0x9e37_79b9)) >> 24;

    let d0 = SMALLEST_M * (1u32 << k) as f64;
    let d = d0 * (1.0 - u(1) as f64 * (1.0 - 2f64.powf(-SIZE_POWER))).powf(-1.0 / SIZE_POWER);
    let mid = 0.5 * d as f32;
    // middle over long 0.64 to 0.92, short over middle 0.60 to 0.90
    let half = [(mid / (0.64 + 0.28 * u(2))).min(4.5), mid, mid * (0.60 + 0.30 * u(3))];

    let mut left = pick(4);
    let mut lith = GRANITE;
    for (share, id) in valley.rocks(class < 4).into_iter().zip([GRANITE, QUARTZITE, CARBONATE, SHALE]) {
        if left < share {
            lith = id;
            break;
        }
        left -= share;
    }
    let angular = till == Till::Blocky || pick(5) < 26;
    let round = if angular { 0.12 + 0.13 * u(6) } else { 0.17 + 0.32 * u(6) };
    let sole = (!angular && pick(7) < 102).then(|| 0.45 + 0.35 * u(8));
    let tone = 0.85 + 0.30 * u(9);
    let rgb = match lith {
        GRANITE if till == Till::Old => BOULDER_BROWN,
        GRANITE => BOULDER_PALE,
        QUARTZITE => [0.356, 0.280, 0.244],
        CARBONATE => [0.26, 0.25, 0.23],
        _ => [0.14, 0.13, 0.12],
    };
    Some(Boulder {
        at: [u(10), u(11)],
        half,
        turn: std::f32::consts::TAU * u(12),
        sunk: if till == Till::Bare { 0.0 } else { 0.25 + 0.25 * u(13) },
        round,
        sole,
        // hard fine rock keeps scratches; coarse granite sheds its skin
        striated: sole.is_some() && pick(14) < if lith == QUARTZITE { 154 } else { 38 },
        lith,
        rgb: rgb.map(|c| c * tone),
        seed,
    })
}

/// Roundness of the outline |x|^e + |y|^e = 1: radius of its corner over its inscribed radius.
pub fn roundness(e: f32) -> f32 {
    2f32.powf(0.5 - 1.0 / e) / (e - 1.0)
}
/// The exponent with that roundness.
pub fn exponent(round: f32) -> f32 {
    let (mut lo, mut hi) = (2.0f32, 40.0f32);
    for _ in 0..24 {
        let m = 0.5 * (lo + hi);
        if roundness(m) > round { lo = m } else { hi = m }
    }
    0.5 * (lo + hi)
}

impl Boulder {
    /// Reach of the worn block along unit direction `n` in its own axes (m): cut its solid with the
    /// plane `n . x = support(n)`, as `block_shape::worn` does. The sole is `sole_plane`.
    pub fn support(&self, n: [f32; 3]) -> f32 {
        let e = exponent(self.round);
        let g = e / (e - 1.0);
        (0..3).map(|k| (n[k].abs() * self.half[k]).powf(g)).sum::<f32>().powf(1.0 / g)
    }
    /// Height of the flat underside below the centre (m).
    pub fn sole_plane(&self) -> Option<f32> {
        self.sole.map(|s| s * self.half[2])
    }
    /// How far it stands out of the ground (m).
    pub fn stands(&self) -> f32 {
        (1.0 - self.sunk) * (self.half[2] + self.sole_plane().unwrap_or(self.half[2]))
    }
    /// Its outline from above (m2).
    pub fn footprint(&self) -> f32 {
        // area of a superellipse; the integral by 32 midpoints
        let e = exponent(self.round);
        let q: f32 = (0..32).map(|i| (1.0 - ((i as f32 + 0.5) / 32.0).powf(e)).powf(1.0 / e)).sum::<f32>() / 32.0;
        4.0 * q * self.half[0] * self.half[1]
    }
}

/// Mean share of the ground under stones of class 3 and up (over 0.144 m), for the far view: the sum
/// of their outlines, before any that overlap give way.
pub fn mean_cover(till: Till) -> f32 {
    // the size law over each class, times the mean outline of 0.93 of the box
    let n = till.per_1000_m2() as f64 / 1000.0;
    let b = SIZE_POWER;
    let area = |d: f64| b / (b - 2.0) * 0.224f64.powf(b) * d.powf(2.0 - b);
    let long = 0.28f64.recip() * (0.92f64 / 0.64).ln(); // mean of 1 / (middle over long)
    let e = if till == Till::Blocky { 0.977 } else { 0.924 };
    (n * e * long * (area(0.144) - area(SMALLEST_M * 512.0))) as f32
}

/// Mean colour of the ground: soil and boulders, without plants and shadows.
pub fn mean_rgb(till: Till) -> [f32; 3] {
    let c = mean_cover(till);
    let rock = if till == Till::Old { BOULDER_BROWN } else { BOULDER_PALE };
    std::array::from_fn(|k| c * rock[k] + (1.0 - c) * FORMATION.weathered[k])
}

// ---------------------------------------------------------------- polished bedrock

/// Radius over which the ground's slope gives the ice's direction (m). The local slope does not:
/// over 100 m it is near random round Lake Blanche.
pub const ICE_RADIUS_M: f64 = 450.0;

/// Unit vector (east, north) the ice moved along: down the plane fitted to `height(east, north)`
/// within `ICE_RADIUS_M` of the point. Striations and grooves lie along it.
pub fn ice_axis(height: impl Fn(f64, f64) -> f64, east: f64, north: f64) -> [f64; 2] {
    const N: i32 = 9;
    let step = ICE_RADIUS_M / N as f64;
    let (mut a, mut b) = (0.0, 0.0);
    for j in -N..=N {
        for i in -N..=N {
            if i * i + j * j <= N * N {
                let h = height(east + i as f64 * step, north + j as f64 * step);
                a += i as f64 * h;
                b += j as f64 * h;
            }
        }
    }
    let l = a.hypot(b).max(1e-9);
    [-a / l, -b / l]
}

/// Fine relief of a polished face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Polish {
    /// Below the polished surface (m), 0 or more.
    pub depth: f32,
    /// GGX roughness.
    pub rough: f32,
    /// 1 in a stria, 0 beside it.
    pub scratch: f32,
}

pub const ROUGH_POLISH: f32 = 0.30;
pub const ROUGH_SCRATCH: f32 = 0.50;
pub const ROUGH_FLAKED: f32 = 0.80;
/// Lattice of striae: across and along the ice (micrometres). One stria at most per cell.
const ACROSS_UM: i64 = 12_000;
const ALONG_UM: i64 = 600_000;
/// Plates that flake off or keep their polish (micrometres).
const PLATE_UM: i64 = 400_000;

/// Share of the polish left, in 256ths: "well preserved", quartzite better than granite.
pub fn polish_left(lith: u8) -> u32 {
    match lith {
        QUARTZITE => 128,
        GRANITE => 64,
        _ => 26,
    }
}

/// Width and length (m), and lane (0 to 1 across the cell) of the stria of a cell.
fn stria(i: i64, j: i64, seed: u32) -> (f32, f32, f32) {
    let h = key(i as u32, j as u32, seed ^ 0x57);
    // 1.4 to 6.0 mm, mean 3.7; 15 to 150 times longer than wide, inside its cell
    let w = 1.4e-3 + 4.6e-3 * unit(h ^ 1);
    (w, (w * (15.0 + 135.0 * unit(h ^ 2))).min(0.6), 0.25 + 0.5 * unit(h ^ 3))
}

/// The surface at a point `across` and `along` the ice direction, micrometres from the planet's
/// lattice origin. `lith` decides how much polish is left.
pub fn polish(across: i64, along: i64, lith: u8, seed: u32) -> Polish {
    let plate = key(across.div_euclid(PLATE_UM) as u32, along.div_euclid(PLATE_UM) as u32, seed ^ 0x91);
    if hash(plate) >> 24 >= polish_left(lith) {
        return Polish { depth: 0.001 + 0.004 * unit(plate ^ 5), rough: ROUGH_FLAKED, scratch: 0.0 };
    }
    let (i, j) = (across.div_euclid(ACROSS_UM), along.div_euclid(ALONG_UM));
    let (w, l, lane) = stria(i, j, seed);
    let x = across.rem_euclid(ACROSS_UM) as f32 * 1e-6 - lane * ACROSS_UM as f32 * 1e-6;
    let y = along.rem_euclid(ALONG_UM) as f32 * 1e-6 - 0.5 * ALONG_UM as f32 * 1e-6;
    let (x, y) = (2.0 * x / w, 2.0 * y / l);
    if x.abs() < 1.0 && y.abs() < 1.0 {
        // a round-bottomed groove a tenth as deep as wide, running out at both ends
        let depth = 0.1 * w * (1.0 - x * x) * (1.0 - y * y * y * y);
        return Polish { depth, rough: ROUGH_SCRATCH, scratch: 1.0 };
    }
    Polish { depth: 0.0, rough: ROUGH_POLISH, scratch: 0.0 }
}

/// Mean roughness of the face once the striae are smaller than a pixel.
pub fn mean_rough(lith: u8) -> f32 {
    let left = polish_left(lith) as f32 / 256.0;
    let s = left * STRIA_SHARE;
    s * ROUGH_SCRATCH + (left - s) * ROUGH_POLISH + (1.0 - left) * ROUGH_FLAKED
}
/// Share of a polished plate inside striae.
pub const STRIA_SHARE: f32 = 0.172;

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Till; 5] = [Till::Moraine, Till::Blanket, Till::Old, Till::Blocky, Till::Bare];

    /// Every boulder of class `from` and up on a square of about `side` metres.
    fn field(till: Till, valley: Valley, from: u8, side: f64) -> (Vec<Boulder>, f64) {
        let mut out = Vec::new();
        let mut area = f64::MAX;
        for k in from..CLASSES {
            let cell = CELL_M * (1u32 << k) as f64;
            let n = (side / cell).ceil() as u32;
            area = area.min((n as f64 * cell).powi(2));
            for i in 0..n {
                out.extend((0..n).filter_map(|j| boulder(k, 2, 900_000 + i, 70_000 + j, till, valley, 1024)));
            }
        }
        (out, area)
    }
    fn near(what: &str, got: f64, want: f64, tol: f64) {
        assert!((got / want - 1.0).abs() < tol, "{what}: {got} against {want}");
    }

    #[test]
    fn row_is_sound() {
        FORMATION.check().unwrap();
        near("cover of the row", FORMATION.clasts.unwrap().cover as f64, mean_cover(Till::Moraine) as f64, 0.03);
    }

    #[test]
    fn same_address_same_boulder() {
        for i in 0..2000 {
            let f = |a| boulder(4, 1, i, 77, Till::Moraine, Valley::Bells, a);
            assert_eq!(f(1024), f(1024));
            // more area only adds boulders
            assert!(f(1024).is_none() || f(1100).is_some());
        }
        assert_eq!(polish(5_000_123, -77_000_321, QUARTZITE, 3), polish(5_000_123, -77_000_321, QUARTZITE, 3));
    }

    #[test]
    fn thresholds_follow_the_size_law() {
        for k in 3..CLASSES as usize {
            let d = SMALLEST_M * (1u32 << k) as f64;
            let over = |d: f64| 0.001 * (d / 0.224).powf(-SIZE_POWER);
            let n = (over(d) - over(2.0 * d)) * (CELL_M * (1u32 << k) as f64).powi(2);
            near(&format!("class {k}"), PER_CELL[k] as f64 / 2f64.powi(32), n, 0.01);
            assert!(ALL.iter().all(|t| PER_CELL[k] as u64 * (t.per_1000_m2() as u64) < 1 << 32), "class {k}: more than one per cell");
        }
    }

    #[test]
    fn counts_match_the_moraines() {
        // over 0.224 m: 1.20 and 1.44 per m2 on Pinedale, 0.36 and 0.80 on Bull Lake moraines
        for (t, lo, hi) in [(Till::Moraine, 1.20, 1.44), (Till::Old, 0.36, 0.80)] {
            let (b, a) = field(t, Valley::Bells, 3, 160.0);
            let n = b.iter().filter(|b| 2.0 * b.half[1] > 0.224).count() as f64 / a;
            assert!((lo..hi).contains(&n), "{t:?} {n} per m2");
        }
        // standing over 0.7 m: the lidar's 2.8 to 4.8 per ha is a lower bound, allow three times
        let (b, _) = field(Till::Moraine, Valley::Bells, 5, 1000.0);
        let tall = b.iter().filter(|b| b.stands() > 0.7).count() as f64 / 100.0;
        assert!((2.8..14.4).contains(&tall), "{tall} per ha");
        assert!(b.iter().all(|b| b.half[0] <= 4.5));
    }

    #[test]
    fn shapes_lie_between_talus_and_gravel() {
        let (b, _) = field(Till::Moraine, Valley::Bells, 3, 120.0);
        assert!(b.len() > 1000);
        let n = b.len() as f64;
        assert!(b.iter().all(|b| (0.12..=0.49).contains(&b.round)));
        let sub = b.iter().filter(|b| b.round >= 0.17).count() as f64 / n;
        assert!(sub > 0.85, "{sub}");
        near("roundness", b.iter().map(|b| b.round as f64).sum::<f64>() / n, FORMATION.block_round as f64, 0.08);
        near("middle over long", b.iter().map(|b| (b.half[1] / b.half[0]) as f64).sum::<f64>() / n, 0.76, 0.05);
        near("short over long", b.iter().map(|b| (b.half[2] / b.half[0]) as f64).sum::<f64>() / n, 0.57, 0.05);
        // exposed height over exposed diameter, about 0.35 measured
        let r = b.iter().map(|b| (b.stands() / (2.0 * b.half[0])) as f64).sum::<f64>() / n;
        assert!((0.27..0.43).contains(&r), "{r}");
        let mut long: Vec<f32> = b.iter().filter(|b| 2.0 * b.half[1] > 0.224).map(|b| 2.0 * b.half[0]).collect();
        long.sort_by(f32::total_cmp);
        near("median long axis", long[long.len() / 2] as f64, FORMATION.block.mid as f64, 0.10);
        near("p90 long axis", long[long.len() * 9 / 10] as f64, FORMATION.block.hi as f64, 0.10);
        let (b, _) = field(Till::Blocky, Valley::LittleCottonwood, 5, 120.0);
        assert!(b.iter().all(|b| b.round <= 0.25));
    }

    #[test]
    fn roundness_is_the_corner_radius() {
        assert!((roundness(2.0) - 1.0).abs() < 1e-5); // a circle
        for r in [0.12, 0.17, 0.33, 0.49, 0.8] {
            assert!((roundness(exponent(r)) - r).abs() < 1e-3);
            // measured on the outline itself, by three points round the corner
            let e = exponent(r) as f64;
            let p = |t: f64| (t.cos().powf(2.0 / e), t.sin().powf(2.0 / e));
            let (a, b, c) = (p(0.7754), p(std::f64::consts::FRAC_PI_4), p(std::f64::consts::FRAC_PI_2 - 0.7754));
            let l = |p: (f64, f64), q: (f64, f64)| (p.0 - q.0).hypot(p.1 - q.1);
            let s = ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)).abs() / 2.0;
            near("corner radius", l(a, b) * l(b, c) * l(a, c) / (4.0 * s), r as f64, 0.02);
        }
    }

    #[test]
    fn rocks_follow_the_valley() {
        let share = |v: Valley, class: u8, id: u8| {
            let b: Vec<_> = (0..60_000).filter_map(|i| boulder(class, 0, i, 9, Till::Blocky, v, 1024)).collect();
            assert!(b.len() > 1000);
            b.iter().filter(|b| b.lith == id).count() as f64 / b.len() as f64
        };
        assert_eq!(share(Valley::Bells, 5, GRANITE), 1.0);
        assert!(share(Valley::LittleCottonwood, 5, GRANITE) > 0.85);
        assert!((0.5..0.68).contains(&share(Valley::LittleCottonwood, 3, GRANITE)));
        assert_eq!(share(Valley::Albion, 5, GRANITE), 0.0);
        near("Neffs quartzite", share(Valley::Neffs, 4, QUARTZITE), 208.0 / 256.0, 0.03);
    }

    #[test]
    fn far_mean_is_the_near_mean() {
        for t in ALL {
            let (b, a) = field(t, Valley::Bells, 3, if t == Till::Bare { 1200.0 } else { 260.0 });
            let cover = b.iter().map(|b| b.footprint() as f64).sum::<f64>() / a;
            let far = mean_cover(t) as f64;
            // a share, so 3% of it or one part in a thousand of the ground
            assert!((cover - far).abs() < (0.03 * far).max(0.001), "{t:?} cover {cover} against {far}");
            for k in 0..3 {
                let rock = b.iter().map(|b| b.footprint() as f64 * b.rgb[k] as f64).sum::<f64>() / a;
                near(&format!("{t:?} colour"), rock + (1.0 - cover) * FORMATION.weathered[k] as f64, mean_rgb(t)[k] as f64, 0.03);
            }
        }
    }

    #[test]
    fn ice_follows_the_valley_not_the_bumps() {
        // a valley falling north-west at 8%, with rock bars that slope back at up to 40%
        let s = std::f64::consts::FRAC_1_SQRT_2;
        let h = |e: f64, n: f64| 0.08 * s * (e - n) + 7.0 * (e / 19.0).sin() * (n / 23.0).cos();
        let mut local = 0.0f64;
        for i in 0..1000 {
            let (e, n) = (unit(i) as f64 * 900.0, unit(i ^ 0xffff) as f64 * 900.0);
            let a = ice_axis(h, e, n);
            assert!((a[0] * -s + a[1] * s) > 10f64.to_radians().cos(), "{a:?}");
            let (gx, gy) = (h(e + 1.0, n) - h(e - 1.0, n), h(e, n + 1.0) - h(e, n - 1.0));
            local += ((-gx * -s - gy * s) / gx.hypot(gy)).abs() / 1000.0;
        }
        assert!(local < 0.85, "the bumps should mislead the local slope: {local}");
    }

    #[test]
    fn striae_have_the_measured_form() {
        let mut w = 0.0;
        for i in 0..5000 {
            let (a, l, lane) = stria(i, 3, 1);
            assert!(l / a > 10.0);
            assert!((lane * 0.012 - a / 2.0) >= -1e-6 && lane * 0.012 + a / 2.0 <= 0.012 + 1e-6);
            w += a as f64 / 5000.0;
        }
        near("width", w, 0.0037, 0.03);
        for lith in [QUARTZITE, GRANITE, CARBONATE] {
            let (mut rough, mut left, mut cut) = (0.0, 0.0, 0.0);
            const N: i64 = 1500;
            for y in 0..N {
                for x in 0..N {
                    let p = polish(x * 40_013, y * 40_037, lith, 9);
                    rough += p.rough as f64;
                    left += (p.rough < ROUGH_FLAKED) as u32 as f64;
                    cut += p.scratch as f64;
                    assert!((0.0..0.006).contains(&p.depth));
                }
            }
            let n = (N * N) as f64;
            near("mean roughness", rough / n, mean_rough(lith) as f64, 0.03);
            near("polish left", left / n, polish_left(lith) as f64 / 256.0, 0.06);
            near("striae", cut / left, STRIA_SHARE as f64, 0.04);
        }
    }
}
