#[path = "../formation.rs"] mod formation;
use formation::*;

// Mutual Formation (Precambrian): the band of Mount Olympus between the summit's Big Cottonwood
// quartzite and the Tintic slabs. Ribs of pink to maroon quartzite with slots of red and green
// argillite between them. Sources and what is measured, derived or estimated:
// docs/research/rocks/mutual.md.
//
// `rib_at` and `bed_at` name the rock at a height over the formation's base, along the bed normal,
// in millimetres: all integers, so every machine names the same rock.

/// The quartzite: ribs and cliffs.
pub const FORMATION: Formation = Formation {
    name: "Mutual Formation, quartzite",
    class: 2,
    beds: Some(range(0.15, 0.45, 1.2)),
    bed_dip: Some((49.1, 341.9)),
    joints: [
        // square to the beds and to each other: down the dip, then along strike
        Some(JointSet { spacing: range(0.2, 0.6, 2.0), dip_az: 71.9, dip: 90.0, open: range(0.001, 0.003, 0.03) }),
        Some(JointSet { spacing: range(0.3, 0.9, 2.7), dip_az: 161.9, dip: 40.9, open: range(0.001, 0.003, 0.02) }),
    ],
    block: range(0.3, 0.8, 2.2),
    block_ratio: [0.65, 0.4],
    block_round: 0.15,
    fresh: [0.165, 0.104, 0.111],
    weathered: [0.356, 0.280, 0.244],
    stained: [0.306, 0.133, 0.085],
    share: Shares { fresh: 0.04, stained: 0.08, varnish: 0.12, lichen_dark: 0.20, lichen_green: 0.06 },
    clasts: None,
    rough: range(0.003, 0.008, 0.03),
};

/// The argillite: slots and slopes. `weathered` is the area mean of red and green.
pub const FORMATION_ARGILLITE: Formation = Formation {
    name: "Mutual Formation, argillite",
    class: 4,
    beds: Some(range(0.02, 0.05, 0.12)),
    bed_dip: FORMATION.bed_dip,
    joints: [
        Some(JointSet { spacing: range(0.04, 0.12, 0.4), dip_az: 71.9, dip: 90.0, open: range(0.0002, 0.001, 0.01) }),
        Some(JointSet { spacing: range(0.05, 0.15, 0.5), dip_az: 161.9, dip: 40.9, open: range(0.0002, 0.001, 0.01) }),
    ],
    block: range(0.04, 0.12, 0.4),
    block_ratio: [0.7, 0.25],
    block_round: 0.15,
    fresh: [0.252, 0.163, 0.148],
    weathered: [0.213, 0.157, 0.137],
    stained: [0.165, 0.104, 0.091],
    share: Shares { fresh: 0.10, stained: 0.15, varnish: 0.03, lichen_dark: 0.05, lichen_green: 0.02 },
    clasts: None,
    rough: range(0.003, 0.010, 0.03),
};

/// Pebble beds: white and purple quartzite, milky quartz, a little jasper.
pub const PEBBLES: Clasts = Clasts { cover: 0.35, size: range(0.01, 0.03, 0.08), round: 0.7, rgb: [0.42, 0.34, 0.31] };

/// Open talus of the maroon beds in Neffs Canyon: seen from the air, stones, gaps and lichen together.
pub const TALUS_MAROON: [f32; 3] = [0.134, 0.110, 0.073];

/// Base and top (mm) on `dot(n_bed, p - summit ground)` of Mount Olympus, with the engine's plane
/// (52.7 toward 340.1); measured by rock-big-cottonwood. The Tintic starts at the second.
pub const OLYMPUS: [i32; 2] = [30_000, 280_000];
/// Thickness on Mount Olympus (mm). 0 near the divide to Little Cottonwood, up to 365 m northward.
pub const THICKNESS: i32 = OLYMPUS[1] - OLYMPUS[0];

const RIBS: usize = 8;
/// Rib to rib distance (mm) at 0, 10, 50, 90 and 100 % of the ribs in the 1 m lidar.
const SPACING: [i32; 5] = [6_000, 12_000, 28_500, 61_100, 80_000];
const SPACING_P: [i32; 5] = [0, 102, 512, 922, 1024];
/// Share (of 256) of maroon beds per 25 m over the base: the dark red pixels of the air photo.
const MAROON: [u32; 10] = [36, 52, 54, 52, 45, 37, 32, 28, 33, 41];
/// Weathered faces of the beds; the shares above make their mean `FORMATION.weathered`.
const MAROON_RGB: [f32; 3] = [0.165, 0.104, 0.100];
const PINK_RGB: [f32; 3] = [0.393, 0.314, 0.272];
const RED_ARGILLITE: [f32; 3] = [0.252, 0.163, 0.148];
const GREEN_ARGILLITE: [f32; 3] = [0.135, 0.145, 0.115];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rock {
    PinkQuartzite,
    MaroonQuartzite,
    RedArgillite,
    GreenArgillite,
}

impl Rock {
    pub fn quartzite(self) -> bool {
        matches!(self, Rock::PinkQuartzite | Rock::MaroonQuartzite)
    }

    /// Weathered face, linear Rec.709: takes the place of the row's `weathered`.
    pub fn rgb(self) -> [f32; 3] {
        match self {
            Rock::PinkQuartzite => PINK_RGB,
            Rock::MaroonQuartzite => MAROON_RGB,
            Rock::RedArgillite => RED_ARGILLITE,
            Rock::GreenArgillite => GREEN_ARGILLITE,
        }
    }
}

/// One rib and the slot under it: argillite from `base` to `slot_top`, quartzite up to `top` (mm).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rib {
    pub base: i32,
    pub slot_top: i32,
    pub top: i32,
    pub key: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bed {
    pub base: i32,
    pub top: i32,
    pub rock: Rock,
    pub pebbly: bool,
    /// Dip of the cross-beds against the bed (degrees), 0 where the bed is plain.
    pub foreset: u32,
    pub id: u32,
}

/// Same words as procgen-core's `pcg3d`.
fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    for turn in 0..2 {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        if turn == 0 {
            v = v.map(|x| x ^ (x >> 16));
        }
    }
    v
}

/// The ribs, base to top. Bake once per seed: a shader needs only these eight rows and `bed_at`.
pub fn ribs(seed: u32) -> [Rib; RIBS] {
    let h: [[u32; 3]; RIBS] = std::array::from_fn(|k| pcg3d([k as u32, 0x3f7a, seed]));
    let raw: [i64; RIBS] = std::array::from_fn(|k| {
        let p = (h[k][0] >> 22) as i32;
        let j = (1..4).find(|&j| p < SPACING_P[j]).unwrap_or(4);
        (SPACING[j - 1] + (SPACING[j] - SPACING[j - 1]) * (p - SPACING_P[j - 1]) / (SPACING_P[j] - SPACING_P[j - 1])) as i64
    });
    let sum: i64 = raw.iter().sum();
    let at = |k: usize| (raw[..k].iter().sum::<i64>() * THICKNESS as i64 / sum) as i32;
    std::array::from_fn(|k| {
        let (base, top) = (at(k), at(k + 1));
        // the slot is 10 to 30 % of the distance
        let slot = ((top - base) as i64 * (102 + (h[k][1] % 206) as i64) / 1024) as i32;
        Rib { base, slot_top: base + slot, top, key: h[k][2] }
    })
}

/// The bed at height `z` (mm) over the base, `None` outside the formation. A layer is cut in uneven
/// parts until a hash says it is one bed: a fixed number of cuts, so a shader can unroll it.
pub fn bed_at(ribs: &[Rib; RIBS], z: i32, seed: u32) -> Option<Bed> {
    let rib = ribs.iter().find(|r| z >= r.base && z < r.top)?;
    let quartzite = z >= rib.slot_top;
    let (mut lo, mut hi) = if quartzite { (rib.slot_top, rib.top) } else { (rib.base, rib.slot_top) };
    // thickest bed, and the thickness under which nothing is cut
    let (most, least) = if quartzite { (1_600, 220) } else { (150, 30) };
    let mut id = rib.key ^ quartzite as u32;
    for _ in 0..14 {
        let h = pcg3d([id, seed, 0x51ab]);
        let size = hi - lo;
        if size < least || (size <= most && h[0] & 255 < 150) {
            break;
        }
        let cut = lo + (size as i64 * (77 + (h[1] % 103) as i64) >> 8) as i32;
        if z < cut {
            hi = cut;
            id = h[2];
        } else {
            lo = cut;
            id = !h[2];
        }
    }
    let h = pcg3d([id, seed, 0x6b2d]);
    let (rock, pebbly, foreset) = if quartzite {
        // the bed's middle decides, so the whole bed has one colour
        let maroon = MAROON[((lo / 2 + hi / 2) / 25_000).clamp(0, 9) as usize];
        let rock = if h[0] & 255 < maroon { Rock::MaroonQuartzite } else { Rock::PinkQuartzite };
        (rock, h[1] & 255 < 20, if hi - lo >= 150 && h[1] >> 8 & 255 < 128 { 12 + h[2] % 14 } else { 0 })
    } else {
        (if h[0] % 3 == 0 { Rock::GreenArgillite } else { Rock::RedArgillite }, false, 0)
    };
    Some(Bed { base: lo, top: hi, rock, pebbly, foreset, id })
}

/// Mean share of argillite in the thickness.
pub const ARGILLITE_SHARE: f32 = 0.20;

/// Area mean colour of the whole formation, without joints and shadows: the far view.
pub fn mean_rgb() -> [f32; 3] {
    let (q, a) = (FORMATION.mean_rgb(), FORMATION_ARGILLITE.mean_rgb());
    std::array::from_fn(|k| (1.0 - ARGILLITE_SHARE) * q[k] + ARGILLITE_SHARE * a[k])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quantiles(mut v: Vec<f32>) -> [f32; 3] {
        v.sort_by(f32::total_cmp);
        [0.1, 0.5, 0.9].map(|q| v[(q * (v.len() - 1) as f32) as usize])
    }

    fn near(what: &str, got: f32, want: f32, tol: f32) {
        assert!((got / want - 1.0).abs() <= tol, "{what}: {got} against {want}");
    }

    /// Every bed of 1,000 columns.
    fn columns() -> Vec<Bed> {
        let mut all = vec![];
        for seed in 0..1000 {
            let r = ribs(seed);
            let mut z = 0;
            while z < THICKNESS {
                let b = bed_at(&r, z, seed).unwrap();
                assert!(b.base == z && b.top > z, "{b:?} at {z}");
                assert_eq!(Some(b), bed_at(&r, b.top - 1, seed), "one bed, one answer");
                z = b.top;
                all.push(b);
            }
            assert_eq!(z, THICKNESS);
            assert!(bed_at(&r, -1, seed).is_none() && bed_at(&r, THICKNESS, seed).is_none());
        }
        all
    }

    #[test]
    fn rows_are_sound_and_keep_the_satellite_colour() {
        FORMATION.check().unwrap();
        FORMATION_ARGILLITE.check().unwrap();
        // the engine's quartzite (0.241, 0.198, 0.138) times this rock over Tintic in the air photo
        // (1.03, 0.99, 0.99); joints and hollows take 7 %
        for (got, want) in FORMATION.mean_rgb().into_iter().zip([0.248, 0.196, 0.137]) {
            near("mean colour", 0.93 * got, want, 0.10);
        }
    }

    #[test]
    fn ribs_match_the_lidar() {
        let (mut d, mut slot) = (vec![], 0i64);
        for seed in 0..1000 {
            let r = ribs(seed);
            assert_eq!(r, ribs(seed));
            assert!(r[0].base == 0 && r[RIBS - 1].top == THICKNESS && r.windows(2).all(|w| w[0].top == w[1].base));
            d.extend(r.iter().map(|r| (r.top - r.base) as f32 * 1e-3));
            slot += r.iter().map(|r| (r.slot_top - r.base) as i64).sum::<i64>();
        }
        let (q, share) = (quantiles(d), slot as f32 / (1000.0 * THICKNESS as f32));
        println!("rib to rib p10 {:.1} median {:.1} p90 {:.1} m, argillite {share:.3}", q[0], q[1], q[2]);
        near("p10", q[0], 12.0, 0.15);
        near("median", q[1], 28.5, 0.10);
        near("p90", q[2], 61.1, 0.15);
        near("argillite", share, ARGILLITE_SHARE, 0.03);
    }

    #[test]
    fn beds_match_the_table() {
        let all = columns();
        for (quartzite, f) in [(true, &FORMATION), (false, &FORMATION_ARGILLITE)] {
            let q = quantiles(all.iter().filter(|b| b.rock.quartzite() == quartzite).map(|b| (b.top - b.base) as f32 * 1e-3).collect());
            println!("{}: bed p10 {:.3} median {:.3} p90 {:.3} m", f.name, q[0], q[1], q[2]);
            let r = f.beds.unwrap();
            near("p10", q[0], r.lo, 0.25);
            near("median", q[1], r.mid, 0.15);
            near("p90", q[2], r.hi, 0.15);
        }
        assert!(all.iter().all(|b| b.foreset == 0 || (12..=25).contains(&b.foreset)));
    }

    #[test]
    fn far_colour_is_the_mean_of_the_near_one() {
        let (mut sum, mut len) = ([[0.0f64; 3]; 2], [0.0f64; 2]);
        for b in columns() {
            let (t, k) = ((b.top - b.base) as f64, !b.rock.quartzite() as usize);
            len[k] += t;
            for (s, c) in sum[k].iter_mut().zip(b.rock.rgb()) {
                *s += t * c as f64;
            }
        }
        for (k, f) in [&FORMATION, &FORMATION_ARGILLITE].into_iter().enumerate() {
            println!("{}: near {:.4?}", f.name, sum[k].map(|s| s / len[k]));
            for c in 0..3 {
                near(f.name, (sum[k][c] / len[k]) as f32, f.weathered[c], 0.03);
            }
        }
    }

    #[test]
    fn maroon_beds_lie_low() {
        let (mut m, mut n) = ([0i64; 2], [0i64; 2]);
        for b in columns().iter().filter(|b| b.rock.quartzite()) {
            let k = if (25_000..125_000).contains(&b.base) { 0 } else if b.base >= 150_000 && b.base < 225_000 { 1 } else { continue };
            n[k] += (b.top - b.base) as i64;
            m[k] += if b.rock == Rock::MaroonQuartzite { (b.top - b.base) as i64 } else { 0 };
        }
        let [low, high] = [0, 1].map(|k| m[k] as f32 / n[k] as f32);
        println!("maroon share {low:.3} low, {high:.3} high");
        near("low", low, 0.20, 0.08);
        near("high", high, 0.12, 0.10);
    }

    #[test]
    fn joints_are_square_to_the_beds() {
        let pole = |(dip, az): (f32, f32)| {
            let (d, a) = (dip.to_radians(), az.to_radians());
            [a.sin() * d.sin(), a.cos() * d.sin(), d.cos()]
        };
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        for f in [&FORMATION, &FORMATION_ARGILLITE] {
            let n = pole(f.bed_dip.unwrap());
            let [a, b] = f.joints.map(|j| j.map(|j| pole((j.dip, j.dip_az))).unwrap());
            assert!(dot(a, b).abs() < 0.02 && dot(a, n).abs() < 0.02 && dot(b, n).abs() < 0.02);
        }
    }
}
