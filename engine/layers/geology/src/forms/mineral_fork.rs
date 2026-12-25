#[path = "../formation.rs"] mod formation;
use formation::*;

// Mineral Fork Formation (Precambrian tillite, central Wasatch): the formation's row, and what the
// row cannot say: which stone sits where in the dark matrix, and which bed is tillite.
// Numbers and sources: docs/research/rocks/mineral-fork.md.
//
// Stones: ten size classes, each half the size of the one before. Per class two lattices of cubic
// cells, the second shifted by half a cell; a cell holds one stone or none, and the stone lies wholly
// inside its cell, so one cell lookup per lattice decides a point. Whether there is a stone and
// its kind are integer comparisons of hashes. Cell sizes are whole 2^-12 m (the unit of joints.rs).

pub const FORMATION: Formation = Formation {
    name: "Mineral Fork Formation (tillite)",
    class: 2, // the state map calls the unit arenite; a dark class does not exist yet
    beds: Some(range(1.0, 3.0, 7.0)),
    // not exposed near Mount Olympus; its contacts elsewhere dip 14 to 33 degrees, every way
    bed_dip: None,
    joints: [
        Some(JointSet { spacing: range(0.6, 1.5, 4.0), dip_az: 198.0, dip: 85.0, open: range(0.001, 0.004, 0.02) }),
        Some(JointSet { spacing: range(0.8, 2.0, 5.0), dip_az: 108.0, dip: 85.0, open: range(0.001, 0.004, 0.02) }),
    ],
    block: range(0.25, 0.7, 2.0),
    block_ratio: [0.75, 0.5],
    block_round: 0.4,
    fresh: [0.050, 0.053, 0.048],
    weathered: MATRIX,
    stained: [0.120, 0.066, 0.036],
    share: Shares { fresh: 0.03, stained: 0.15, varnish: 0.0, lichen_dark: 0.12, lichen_green: 0.03 },
    // the pale stones only (quartzite, granite, carbonate): the dark ones read as matrix
    clasts: Some(Clasts { cover: 0.289, size: range(0.008, 0.092, 0.50), round: 0.7, rgb: [0.2290, 0.1914, 0.1357] }),
    rough: range(0.010, 0.022, 0.045),
};

/// The weathered matrix: reddish brown over black sandstone.
pub const MATRIX: [f32; 3] = [0.085, 0.060, 0.042];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    Quartzite,
    /// Granite, gneiss, pegmatite.
    Plutonic,
    /// Dolomite and limestone.
    Carbonate,
    /// Torn pieces of the formation's own dark sandstone and shale.
    DarkSandstone,
}

/// Weathered colour per `Kind`: quartzite and granite from the engine's June end members through
/// the band matrix, grey limestone from the laboratory, the dark pieces as the matrix.
pub const KIND_RGB: [[f32; 3]; 4] = [[0.241, 0.198, 0.138], [0.197, 0.163, 0.105], [0.268, 0.246, 0.217], MATRIX];
/// How far a stone stands out of the matrix, per metre of its long axis (negative: hollow).
const PROUD: [f64; 4] = [0.12, 0.07, -0.03, 0.0];
const PROUD_MAX: f64 = 0.10;

pub const CLASSES: usize = 10;
/// Positions are ECEF in 2^-12 m.
pub const UNIT: f64 = 1.0 / 4096.0;
/// Cell edge of class 0: 3 m. A stone's long axis is at most 0.8 of its cell.
const CELL0: i64 = 12288;
/// Share of the rock's volume (and of any flat face) per class, in percent: long axes 1.2 to
/// 2.4 m first, 2.3 to 4.7 mm last. 43 % in all.
pub const SHARE_PC: [f64; CLASSES] = [0.3, 1.5, 4.0, 5.0, 6.5, 6.5, 6.0, 5.0, 4.5, 3.7];
/// A cell holds a stone where a 16-bit hash is below this (test `occupancy_is_the_share`).
const OCCUPIED: [u32; CLASSES] = [1689, 8510, 23327, 30876, 43373, 48043, 49577, 46225, 46269, 42216];
/// Of 256 stones of a class: quartzite, plutonic, carbonate; the rest dark sandstone.
const KINDS: [[u32; 3]; CLASSES] =
    [[102, 141, 13], [108, 128, 20], [102, 128, 26], [110, 115, 26], [102, 90, 23], [97, 51, 21], [92, 26, 18], [85, 10, 15], [77, 10, 13], [77, 10, 13]];
/// Number of stones over long axis falls with this power (till's fractal dimension).
const FRACTAL: f64 = 2.9;
/// Of 256 stones, those with one flat face, cut at this share of the radius.
const FACETED: u32 = 31;
const FACET_AT: f64 = 0.72;
/// Matrix around every stone, to this multiple of its size: stones do not touch.
const HALO: f64 = 1.08;

/// Long axis of class `k`: at least this, at most twice this (m).
pub fn class_min(k: usize) -> f64 {
    1.2 / (1u32 << k) as f64
}

pub fn cell_units(k: usize) -> i64 {
    CELL0 >> k
}

/// stw_procgen_core::noise::pcg3d, word for word.
fn pcg3d(v: [u32; 3]) -> [u32; 3] {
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

fn unit(x: u32) -> f64 {
    (x >> 8) as f64 / 16_777_216.0
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clast {
    pub id: u32,
    pub kind: Kind,
    /// Long axis (m).
    pub long: f64,
    /// Half axes (m), long to short, and their directions (rows, ECEF).
    pub half: [f64; 3],
    pub axes: [[f64; 3]; 3],
    /// Centre from the cell's low corner (m).
    pub centre: [f64; 3],
    /// Outward direction of the flat face in the stone's unit sphere.
    pub facet: Option<[f64; 3]>,
}

/// The stone of one cell of lattice `sub` (0 or 1) of class `k`, if it has one.
pub fn clast(k: usize, sub: u32, cell: [i32; 3], seed: u32) -> Option<Clast> {
    let key = pcg3d([seed, (k as u32) << 1 | sub, 0x4d46_5431]);
    let h = pcg3d([cell[0] as u32 ^ key[0], cell[1] as u32 ^ key[1], cell[2] as u32 ^ key[2]]);
    if h[0] >> 16 >= OCCUPIED[k] {
        return None;
    }
    let pick = h[1] >> 24;
    let [q, p, c] = KINDS[k];
    let kind = if pick < q {
        Kind::Quartzite
    } else if pick < q + p {
        Kind::Plutonic
    } else if pick < q + p + c {
        Kind::Carbonate
    } else {
        Kind::DarkSandstone
    };
    let a = pcg3d([h[0], h[1], h[2]]);
    let b = pcg3d([a[0], a[1], a[2]]);
    let c = pcg3d([b[0], b[1], b[2]]);
    let long = class_min(k) * (1.0 - unit(h[2]) * (1.0 - 2f64.powf(-FRACTAL))).powf(-1.0 / FRACTAL);
    let half = [0.5 * long, 0.5 * long * (0.82 + 0.18 * unit(a[0])), 0.5 * long * (0.65 + 0.30 * unit(a[1]))];
    let axes = rotation([unit(b[0]), unit(b[1]), unit(b[2])]);
    let edge = cell_units(k) as f64 * UNIT;
    let centre = std::array::from_fn(|i| {
        let reach = (0..3).map(|j| (axes[j][i] * half[j]).powi(2)).sum::<f64>().sqrt();
        HALO * reach + unit(c[i]) * (edge - 2.0 * HALO * reach)
    });
    let facet = (a[2] >> 24 < FACETED).then(|| {
        let (z, t) = (2.0 * unit(a[2] << 8) - 1.0, std::f64::consts::TAU * unit(h[1] << 8));
        let r = (1.0 - z * z).sqrt();
        [r * t.cos(), r * t.sin(), z]
    });
    Some(Clast { id: h[0] ^ a[0], kind, long, half, axes, centre, facet })
}

/// A uniformly random rotation from three uniform numbers (Shoemake 1992).
fn rotation(u: [f64; 3]) -> [[f64; 3]; 3] {
    let (r1, r2) = ((1.0 - u[0]).sqrt(), u[0].sqrt());
    let (s1, c1) = (std::f64::consts::TAU * u[1]).sin_cos();
    let (s2, c2) = (std::f64::consts::TAU * u[2]).sin_cos();
    let (x, y, z, w) = (r1 * s1, r1 * c1, r2 * s2, r2 * c2);
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

/// 0 at the centre of the stone, 1 on its surface (`d` from the cell's low corner, m).
pub fn depth(c: &Clast, d: [f64; 3]) -> f64 {
    let q: [f64; 3] = std::array::from_fn(|j| (0..3).map(|i| c.axes[j][i] * (d[i] - c.centre[i])).sum::<f64>() / c.half[j]);
    let r = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
    match c.facet {
        Some(f) => r.max((q[0] * f[0] + q[1] * f[1] + q[2] * f[2]) / FACET_AT),
        None => r,
    }
}

/// Classes whose stones are at least as wide as the footprint `fp` (m): the ones to look up.
pub fn drawn(fp: f64) -> usize {
    (0..CLASSES).take_while(|&k| class_min(k) >= fp).count()
}

/// The stone at a point, with its class and depth, among the `classes` largest. Larger stones win.
pub fn at(p: [i64; 3], seed: u32, classes: usize) -> Option<(usize, Clast, f64)> {
    for k in 0..classes.min(CLASSES) {
        let edge = cell_units(k);
        for sub in 0..2u32 {
            let q = p.map(|x| x + sub as i64 * (edge / 2));
            let Some(c) = clast(k, sub, q.map(|x| x.div_euclid(edge) as i32), seed) else { continue };
            let r = depth(&c, q.map(|x| (x.rem_euclid(edge) as f64 + 0.5) * UNIT));
            if r < HALO {
                return (r < 1.0).then_some((k, c, r));
            }
        }
    }
    None
}

/// Height of a stone's face over the weathered matrix (m) at `depth` r.
pub fn relief(c: &Clast, r: f64) -> f64 {
    (PROUD[c.kind as usize] * c.long).min(PROUD_MAX) * (1.0 - r * r).max(0.0).sqrt()
}

/// Mean colour of a class's stones.
fn class_rgb(k: usize) -> [f64; 3] {
    let [q, p, c] = KINDS[k];
    let w = [q, p, c, 256 - q - p - c];
    std::array::from_fn(|i| (0..4).map(|j| w[j] as f64 / 256.0 * KIND_RGB[j][i] as f64).sum())
}

/// Mean colour between the stones of the `classes` largest: matrix and all smaller stones.
/// `ground_rgb(0)` is the far colour of the bare rock (without lichen, stain and shadow).
pub fn ground_rgb(classes: usize) -> [f64; 3] {
    let all: f64 = SHARE_PC.iter().sum::<f64>() / 100.0;
    let large: f64 = SHARE_PC[..classes].iter().sum::<f64>() / 100.0;
    std::array::from_fn(|i| {
        let small: f64 = (classes..CLASSES).map(|k| SHARE_PC[k] / 100.0 * class_rgb(k)[i]).sum();
        (small + (1.0 - all) * MATRIX[i] as f64) / (1.0 - large)
    })
}

/// Colour of the bare weathered rock at a point for a footprint (m); its mean is `ground_rgb(0)`
/// at every footprint.
pub fn colour(p: [i64; 3], seed: u32, fp: f64) -> [f64; 3] {
    let n = drawn(fp);
    match at(p, seed, n) {
        Some((_, c, _)) => KIND_RGB[c.kind as usize].map(|x| x as f64),
        None => ground_rgb(n),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Bed {
    Tillite,
    /// Graded dark sandstone.
    Sandstone,
    /// Thinly laminated black shale and siltstone, rare single stones.
    Shale,
    /// Dark grey quartzite.
    Quartzite,
    /// Stones touching one another.
    Conglomerate,
}

/// Of 256 beds: sandstone, shale, quartzite, conglomerate; the rest tillite.
const BEDS: [u32; 4] = [36, 26, 8, 2];
const BED_UNITS: i64 = 12288;
/// Beds are lenses: their kind changes about this far along the bed (m).
pub const LENS: i64 = 75;

/// The bed at height `h` across the bedding in lens patch `patch` (75 m along strike and dip), both
/// planet-fixed: its number, kind and the share of its thickness below the point. Beds are
/// 1 to 5 m thick, 3 m on average, and their boundaries run on through all patches.
pub fn bed(h: i64, patch: [i32; 2], seed: u32) -> (i32, Bed, f64) {
    let floor = |j: i64| j * BED_UNITS + ((pcg3d([seed, j as u32, 0x4d46_4231])[0] >> 19) as i64 - 4096);
    let mut j = h.div_euclid(BED_UNITS);
    if h < floor(j) {
        j -= 1;
    } else if h >= floor(j + 1) {
        j += 1;
    }
    let mut pick = pcg3d([patch[0] as u32 ^ seed, patch[1] as u32, j as u32 ^ 0x4d46_4b31])[0] >> 24;
    let mut kind = Bed::Tillite;
    for (w, b) in BEDS.into_iter().zip([Bed::Sandstone, Bed::Shale, Bed::Quartzite, Bed::Conglomerate]) {
        if pick < w {
            kind = b;
            break;
        }
        pick -= w;
    }
    (j as i32, kind, (h - floor(j)) as f64 / (floor(j + 1) - floor(j)) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: u32 = 0x5157;
    /// Point `n` of a random set in a box of 2 km around Mineral Fork (ECEF, 2^-12 m).
    fn point(n: u32) -> [i64; 3] {
        let (a, b) = (pcg3d([n, 1, 7]), pcg3d([n, 2, 7]));
        let base = [-1_791_000i64, -4_505_000, 4_131_000];
        std::array::from_fn(|i| base[i] * 4096 + ((a[i] as i64) << 8 | (b[i] >> 24) as i64) % (2000 * 4096))
    }
    fn close(what: &str, x: f64, y: f64, tol: f64) {
        assert!((x / y - 1.0).abs() < tol, "{what}: {x} against {y}");
    }
    /// Mean volume of a stone over its cell's volume.
    fn fill() -> f64 {
        let r = 2f64.powf(-FRACTAL);
        let d3 = FRACTAL / (1.0 - r) * (2f64.powf(3.0 - FRACTAL) - 1.0) / (3.0 - FRACTAL) / 8.0; // over the largest long axis
        let cap = (1.0 - FACET_AT).powi(2) * (2.0 + FACET_AT) / 4.0 * FACETED as f64 / 256.0;
        d3 * std::f64::consts::PI / 6.0 * 0.91 * 0.80 * (1.0 - cap) * 0.8f64.powi(3)
    }

    #[test]
    fn occupancy_is_the_share() {
        // one lattice fills v of the rock and keeps the smaller stones out of halo v; the share is
        // free v + free (1 - halo v) v
        let (halo, mut free) = (HALO.powi(3), 1.0);
        let want: Vec<u32> = SHARE_PC
            .iter()
            .map(|s| {
                let v = (1.0 - (1.0 - halo * s / 100.0 / free).sqrt()) / halo;
                free *= (1.0 - halo * v).powi(2);
                (v / fill() * 65536.0).round() as u32
            })
            .collect();
        assert_eq!(want, OCCUPIED);
        assert!(want.iter().all(|&w| w < 65536));
    }

    #[test]
    fn row_is_sound() {
        FORMATION.check().unwrap();
        // the row's pale stones are the field's
        let c = FORMATION.clasts.unwrap();
        let pale = |k: usize| KINDS[k].iter().sum::<u32>() as f64 / 256.0 * SHARE_PC[k] / 100.0;
        let cover: f64 = (0..CLASSES).map(pale).sum();
        close("cover", c.cover as f64, cover, 0.01);
        for i in 0..3 {
            let all: f64 = (0..CLASSES).map(|k| (0..3).map(|j| KINDS[k][j] as f64 / 256.0 * SHARE_PC[k] / 100.0 * KIND_RGB[j][i] as f64).sum::<f64>()).sum();
            close("clast colour", c.rgb[i] as f64, all / cover, 0.01);
        }
        // sizes by area, from the smallest class up, even in the logarithm inside a class
        let size = |share: f64| {
            let (mut left, mut k) = (share * cover, CLASSES - 1);
            while left > pale(k) {
                left -= pale(k);
                k -= 1;
            }
            class_min(k) * 2f64.powf(left / pale(k))
        };
        println!("pale stones p10, p50, p90: {:.4} {:.4} {:.4} m", size(0.1), size(0.5), size(0.9));
        for (row, p) in [(c.size.lo, 0.1), (c.size.mid, 0.5), (c.size.hi, 0.9)] {
            close("clast size", row as f64, size(p), 0.05);
        }
        // June satellite rock fit inside the mapped outcrop: red and green; blue is lifted on purpose
        let m = FORMATION.mean_rgb();
        close("red", m[0] as f64, 0.1330, 0.03);
        close("green", m[1] as f64, 0.0996, 0.05);
        assert!(m[2] > 0.0572 && m[2] < 0.0572 * 1.3, "{m:?}");
    }

    #[test]
    fn same_address_same_stone_inside_its_cell() {
        let mut found = 0;
        for n in 0..40_000u32 {
            let h = pcg3d([n, 3, 9]);
            let (k, sub, cell) = (n as usize % CLASSES, n >> 4 & 1, [h[0] as i32 >> 4, h[1] as i32 >> 4, h[2] as i32 >> 4]);
            let c = clast(k, sub, cell, SEED);
            assert_eq!(c, clast(k, sub, cell, SEED));
            let Some(c) = c else { continue };
            found += 1;
            let edge = cell_units(k) as f64 * UNIT;
            assert!(c.long >= class_min(k) * 0.999_999 && c.long <= 2.000_001 * class_min(k));
            assert!(c.half[2] <= c.half[0] && c.half[2] >= 0.649 * c.half[0]);
            for i in 0..3 {
                let reach = (0..3).map(|j| (c.axes[j][i] * c.half[j]).powi(2)).sum::<f64>().sqrt();
                assert!(c.centre[i] - reach > -1e-9 && c.centre[i] + reach < edge + 1e-9);
            }
        }
        assert!(found > 1000, "{found}");
    }

    #[test]
    fn measured_shares_and_kinds() {
        // volume shares by point count, as Condie counted them
        let n = 4_000_000u32;
        let (mut class, mut kind) = ([0u32; CLASSES], [0u32; 4]);
        for i in 0..n {
            if let Some((k, c, _)) = at(point(i), SEED, CLASSES) {
                class[k] += 1;
                kind[c.kind as usize] += 1;
            }
        }
        let pc = |x: u32| 100.0 * x as f64 / n as f64;
        println!("class {:?}\nkind {:?}", class.map(pc), kind.map(pc));
        for k in 0..CLASSES {
            close(&format!("class {k}"), pc(class[k]), SHARE_PC[k], if k == 0 { 0.08 } else { 0.03 });
        }
        let total: f64 = kind.iter().map(|&x| pc(x)).sum();
        assert!((28.0..57.0).contains(&total)); // three Mineral Fork units
        close("all stones", total, 43.0, 0.02);
        assert!((10.0..21.0).contains(&pc(kind[0])), "quartzite");
        assert!((8.0..19.0).contains(&pc(kind[1])), "plutonic");
        assert!((1.0..11.0).contains(&pc(kind[2])), "carbonate");
        close("dark", pc(kind[3]), 14.0, 0.05);
    }

    #[test]
    fn measured_sizes_and_counts() {
        // whole stones, counted per class and weighted to stones per cubic metre
        let (mut over3, mut mid, mut vol3, mut vol, mut over1, mut sed1, mut huge) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
        for k in 0..CLASSES {
            let w = 2.0 / 40_000.0 / (cell_units(k) as f64 * UNIT).powi(3);
            for n in 0..40_000u32 {
                let Some(c) = clast(k, 0, [n as i32, 17, -(k as i32)], SEED) else { continue };
                let v = w * c.half.iter().product::<f64>() * 4.18879;
                vol += v;
                if c.long > 0.03 {
                    over3 += w;
                    vol3 += v;
                    mid += if c.long < 0.15 { w } else { 0.0 };
                }
                if c.long > 0.01 {
                    over1 += w;
                    sed1 += if c.kind != Kind::Plutonic { w } else { 0.0 };
                }
                huge += if c.long > 2.0 { w } else { 0.0 };
            }
        }
        println!("3 to 15 cm of those over 3 cm: {:.3}; sedimentary over 1 cm: {:.3}; volume over 3 cm {:.3} of {:.3}; over 2 m per 1000 m3: {:.2}", mid / over3, sed1 / over1, vol3, vol, huge * 1000.0);
        assert!(mid / over3 > 0.9); // "a large majority from 3 to 15 cm"
        assert!((0.92..0.96).contains(&(sed1 / over1))); // 94 % of stones over 1 cm
        assert!((0.20..0.40).contains(&vol3));
        assert!(huge > 0.0 && huge * 1000.0 < 1.0); // "a few over 2 m"
    }

    #[test]
    fn far_mean_is_near_mean() {
        let far = ground_rgb(0);
        for fp in [0.001, 0.02, 0.1, 0.5, 5.0] {
            let n = 1_000_000u32;
            let mut s = [0.0; 3];
            for i in 0..n {
                let c = colour(point(i), SEED, fp);
                (0..3).for_each(|k| s[k] += c[k] / n as f64);
            }
            println!("footprint {fp} m: {} classes, {s:?} far {far:?}", drawn(fp));
            (0..3).for_each(|k| close("mean colour", s[k], far[k], 0.01));
        }
    }

    #[test]
    fn stones_make_the_measured_order_of_relief() {
        let n = 1_000_000u32;
        let (mut s, mut q) = (0.0, 0.0);
        for i in 0..n {
            // stones that a 1 m square can hold
            let z = at(point(i), SEED, CLASSES).filter(|h| h.0 >= 2).map_or(0.0, |(_, c, r)| relief(&c, r));
            s += z / n as f64;
            q += z * z / n as f64;
        }
        let rms = (q - s * s).sqrt();
        println!("relief of stones: mean {s:.4} m, rms {rms:.4} m");
        assert!(rms < FORMATION.rough.mid as f64 && rms > 0.2 * FORMATION.rough.lo as f64);
    }

    #[test]
    fn beds_share_and_thickness() {
        let (mut count, mut last, mut n) = ([0u32; 5], i32::MIN, 0);
        let (mut lo, mut hi, mut start) = (i64::MAX, 0, 0);
        let top = 12_000 * 4096i64;
        for h in (0..top).step_by(64) {
            let (j, b, t) = bed(h, [3, -5], SEED);
            assert!((0.0..1.0).contains(&t) && (last == i32::MIN || j == last || j == last + 1));
            if j != last {
                if n > 1 {
                    (lo, hi) = (lo.min(h - start), hi.max(h - start));
                }
                (last, start, n) = (j, h, n + 1);
            }
            count[b as usize] += 1;
        }
        let pc = count.map(|c| 100.0 * c as f64 / count.iter().sum::<u32>() as f64);
        println!("beds {pc:?} %, {n} beds, {:.2} to {:.2} m", lo as f64 * UNIT, hi as f64 * UNIT);
        close("tillite", pc[0], 71.9, 0.03);
        close("mean thickness", 12_000.0 / n as f64, 3.0, 0.01);
        assert!(lo as f64 * UNIT > 0.95 && hi as f64 * UNIT < 5.05);
    }
}
