#[path = "../formation.rs"] mod formation;
use formation::*;

// Nugget Sandstone and the red beds of the Ankareh Formation: Parleys, Emigration and Red Butte
// canyons. Sources and what is measured, derived or estimated:
// docs/research/rocks/nugget-ankareh.md.
//
// `bed_at` names the rock at a height over the Ankareh's base (top of the Thaynes), along the bed
// normal, in millimetres: Granger's measured column at the mouth of Parleys Canyon, unit by unit,
// split into beds by integer hashing, so every machine names the same rock.

/// Attitude of the two limbs of the Parleys Canyon syncline: dip, dip azimuth.
pub const SOUTH_LIMB: (f32, f32) = (58.0, 323.0);
pub const NORTH_LIMB: (f32, f32) = (51.0, 139.0);
const RED_DIP: (f32, f32) = (68.0, 335.0);
const GRIT_DIP: (f32, f32) = (72.0, 343.0);

/// Joints square to beds of this attitude: down the dip, then along strike.
const fn joints(bed: (f32, f32), a: Range, b: Range, open: Range) -> [Option<JointSet>; 2] {
    [
        Some(JointSet { spacing: a, dip_az: (bed.1 + 90.0) % 360.0, dip: 90.0, open }),
        Some(JointSet { spacing: b, dip_az: (bed.1 + 180.0) % 360.0, dip: 90.0 - bed.0, open }),
    ]
}

/// Orange dune sandstone: cliffs, ledges and steep talus. Its beds are the cross-bed sets.
pub const NUGGET: Formation = Formation {
    name: "Nugget Sandstone",
    class: 2,
    beds: Some(range(3.0, 6.5, 14.0)),
    bed_dip: Some(SOUTH_LIMB),
    joints: joints(SOUTH_LIMB, range(0.8, 2.5, 7.0), range(1.0, 3.0, 9.0), range(0.001, 0.004, 0.04)),
    block: range(0.3, 0.9, 2.5),
    block_ratio: [0.7, 0.45],
    block_round: 0.25,
    fresh: [0.563, 0.313, 0.186],
    weathered: [0.322, 0.240, 0.152],
    stained: [0.306, 0.133, 0.085],
    share: Shares { fresh: 0.04, stained: 0.10, varnish: 0.10, lichen_dark: 0.12, lichen_green: 0.03 },
    clasts: None,
    rough: range(0.003, 0.008, 0.03),
};

/// Red shale and mudstone: slopes of red chips and red soil. `weathered` is the mean of its kinds.
pub const RED_BEDS: Formation = Formation {
    name: "Ankareh Formation, shale and mudstone",
    class: 4,
    beds: Some(range(0.03, 0.06, 0.10)),
    bed_dip: Some(RED_DIP),
    joints: joints(RED_DIP, range(0.03, 0.08, 0.25), range(0.03, 0.10, 0.30), range(0.0002, 0.001, 0.01)),
    block: range(0.01, 0.04, 0.15),
    block_ratio: [0.7, 0.3],
    block_round: 0.2,
    fresh: [0.197, 0.097, 0.084],
    weathered: [0.215, 0.125, 0.072],
    stained: [0.306, 0.133, 0.085],
    share: Shares { fresh: 0.08, stained: 0.05, varnish: 0.02, lichen_dark: 0.03, lichen_green: 0.01 },
    clasts: None,
    rough: range(0.003, 0.010, 0.03),
};

/// Purple, somewhat quartzitic sandstone: ribs in the red slopes.
pub const PURPLE_SANDSTONE: Formation = Formation {
    name: "Ankareh Formation, sandstone",
    class: 2,
    beds: Some(range(0.10, 0.18, 0.30)),
    bed_dip: RED_BEDS.bed_dip,
    joints: joints(RED_DIP, range(0.15, 0.4, 1.2), range(0.2, 0.5, 1.5), range(0.0005, 0.002, 0.02)),
    block: range(0.12, 0.35, 0.9),
    block_ratio: [0.7, 0.35],
    block_round: 0.2,
    fresh: [0.169, 0.103, 0.100],
    weathered: [0.260, 0.175, 0.115],
    stained: [0.306, 0.133, 0.085],
    share: Shares { fresh: 0.04, stained: 0.06, varnish: 0.08, lichen_dark: 0.12, lichen_green: 0.03 },
    clasts: None,
    rough: range(0.003, 0.008, 0.02),
};

/// Gartra Grit Member: the white to pale purple ledge between the two red slopes.
pub const GARTRA: Formation = Formation {
    name: "Ankareh Formation, Gartra Grit Member",
    class: 2,
    beds: Some(range(0.12, 0.30, 0.80)),
    bed_dip: Some(GRIT_DIP),
    joints: joints(GRIT_DIP, range(0.3, 0.9, 2.5), range(0.3, 1.0, 3.0), range(0.001, 0.003, 0.03)),
    block: range(0.25, 0.7, 1.8),
    block_ratio: [0.7, 0.45],
    block_round: 0.15,
    fresh: [0.525, 0.412, 0.394],
    weathered: [0.377, 0.330, 0.281],
    stained: [0.306, 0.133, 0.085],
    share: Shares { fresh: 0.04, stained: 0.05, varnish: 0.08, lichen_dark: 0.18, lichen_green: 0.05 },
    clasts: Some(Clasts { cover: 0.10, size: range(0.004, 0.010, 0.030), round: 0.7, rgb: [0.42, 0.38, 0.34] }),
    rough: range(0.003, 0.008, 0.03),
};

/// Most exposed first.
pub const FORMATIONS: [Formation; 4] = [NUGGET, RED_BEDS, PURPLE_SANDSTONE, GARTRA];

/// Leached balls in the chocolate-red mudstone: diameter (m), up to 3 inches.
pub const SPOTS: Range = range(0.01, 0.03, 0.076);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rock {
    OrangeSandstone,
    PaleSandstone,
    RedShale,
    GreenShale,
    Mudstone,
    PurpleSandstone,
    BuffSandstone,
    Grit,
    Limestone,
}

impl Rock {
    /// Row of `FORMATIONS`; `None` for the one thin limestone, which has no row of its own.
    pub fn row(self) -> Option<usize> {
        match self {
            Rock::OrangeSandstone | Rock::PaleSandstone => Some(0),
            Rock::RedShale | Rock::GreenShale | Rock::Mudstone => Some(1),
            Rock::PurpleSandstone | Rock::BuffSandstone => Some(2),
            Rock::Grit => Some(3),
            Rock::Limestone => None,
        }
    }

    /// Weathered face, linear Rec.709: takes the place of the row's `weathered`.
    pub fn rgb(self) -> [f32; 3] {
        match self {
            Rock::OrangeSandstone => [0.2886, 0.1993, 0.1121],
            Rock::PaleSandstone => [0.400, 0.335, 0.245],
            Rock::RedShale => [0.2352, 0.1308, 0.0709],
            Rock::GreenShale => [0.135, 0.145, 0.115],
            Rock::Mudstone => [0.190, 0.105, 0.062],
            Rock::PurpleSandstone => [0.253, 0.166, 0.109],
            Rock::BuffSandstone => [0.300, 0.225, 0.150],
            Rock::Grit => GARTRA.weathered,
            Rock::Limestone => [0.450, 0.430, 0.390],
        }
    }

    /// Stands out of the slope as a ledge or rib; the others weather back to soft slopes.
    pub fn stands(self) -> bool {
        !matches!(self, Rock::RedShale | Rock::GreenShale | Rock::Mudstone)
    }
}

/// What a measured unit is made of; the number is the share (of 256) of sandstone packets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    /// Red shale with sandstone packets; `green`: a quarter of the shale is greenish.
    Shale { sand: u32, brown: bool, green: bool },
    Mudstone,
    Grit,
    Limestone,
    Dune,
}
use Part::*;

const fn shale(sand: u32) -> Part {
    Shale { sand, brown: false, green: false }
}
const fn green(sand: u32) -> Part {
    Shale { sand, brown: false, green: true }
}
const fn brown(sand: u32) -> Part {
    Shale { sand, brown: true, green: false }
}

/// Granger 1953, sections at the mouth of Parleys Canyon, base first: feet, rock.
const COLUMN: [(i32, Part); 24] = [
    // Mahogany Member
    (245, brown(51)), (20, brown(256)), (215, green(77)), (43, shale(256)), (75, shale(192)), (90, green(26)), (60, shale(256)), (107, Mudstone),
    // Gartra Grit ("Suicide") Member
    (60, Grit),
    // upper member
    (70, shale(256)), (14, Limestone), (50, shale(0)), (80, Mudstone), (75, shale(218)), (7, Dune), (10, Mudstone), (18, Dune), (20, shale(256)),
    (10, Dune), (30, shale(26)),
    // Nugget Sandstone
    (500, Dune), (30, Dune), (250, Dune), (50, Dune),
];

const fn mm(feet: i32) -> i32 {
    feet * 3048 / 10
}

/// Heights over the Ankareh's base (mm): Gartra base and top, Nugget base, Nugget top.
pub const GARTRA_BASE: i32 = mm(855);
pub const GARTRA_TOP: i32 = mm(915);
pub const NUGGET_BASE: i32 = mm(1_299);
pub const NUGGET_TOP: i32 = mm(2_129);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bed {
    pub base: i32,
    pub top: i32,
    pub rock: Rock,
    /// Dip of the cross-beds against the bed (degrees), 0 where the bed is plain, and the
    /// direction they dip toward before the folding (degrees from north).
    pub foreset: u32,
    pub foreset_az: u32,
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

/// Cuts the layer (base, top, id) around `z` in uneven parts until it is thinner than `least`, or
/// thinner than `most` and a hash (`keep` of 256) says stop. A fixed number of cuts, so a shader
/// can unroll it.
fn split(mut l: (i32, i32, u32), z: i32, seed: u32, most: i32, least: i32, keep: u32) -> (i32, i32, u32) {
    for _ in 0..12 {
        let h = pcg3d([l.2, seed, 0x4e75]);
        let size = l.1 - l.0;
        if size < least || (size <= most && h[0] & 255 < keep) {
            break;
        }
        let cut = l.0 + ((size as i64 * (77 + (h[1] % 103) as i64)) >> 8) as i32;
        l = if z < cut { (l.0, cut, h[2]) } else { (cut, l.1, !h[2]) };
    }
    l
}

/// The bed at height `z` (mm) over the Ankareh's base, `None` outside the two formations.
pub fn bed_at(z: i32, seed: u32) -> Option<Bed> {
    if z < 0 {
        return None;
    }
    let mut feet = 0;
    let (k, unit) = COLUMN.iter().enumerate().find(|(_, u)| {
        feet += u.0;
        z < mm(feet)
    })?;
    let layer = (mm(feet - unit.0), mm(feet), pcg3d([k as u32, seed, 0x2a91])[0]);
    // first the packet that has one rock, then the bed in it
    let roll = |id: u32| pcg3d([id, seed, 0x77d3]);
    let (l, rock) = match unit.1 {
        Shale { sand, brown, green } => {
            let p = split(layer, z, seed, 5_000, 1_500, 128);
            let h = roll(p.2);
            if h[0] & 255 < sand {
                (split(p, z, seed, 390, 220, 128), if brown { Rock::BuffSandstone } else { Rock::PurpleSandstone })
            } else {
                (split(p, z, seed, 130, 68, 128), if green && h[1] & 3 == 0 { Rock::GreenShale } else { Rock::RedShale })
            }
        }
        Mudstone => (split(layer, z, seed, 2_600, 1_500, 128), Rock::Mudstone),
        Grit => (split(layer, z, seed, 1_100, 260, 135), Rock::Grit),
        Limestone => (split(layer, z, seed, 600, 200, 128), Rock::Limestone),
        Dune => {
            let p = split(layer, z, seed, 18_000, 7_500, 128);
            let h = roll(p.2);
            let rock = if h[0] % 10 < 3 { Rock::PaleSandstone } else { Rock::OrangeSandstone };
            // "locally thin-bedded, flagstone type"
            if h[1] & 255 < 38 { (split(p, z, seed, 500, 60, 128), rock) } else { (p, rock) }
        }
    };
    let h = pcg3d([l.2, seed, 0x6b2d]);
    let crossed = match rock {
        Rock::OrangeSandstone | Rock::PaleSandstone => l.1 - l.0 > 500,
        Rock::Grit => h[0] & 255 < 180,
        Rock::PurpleSandstone => h[0] & 255 < 90,
        _ => false,
    };
    let (foreset, foreset_az) = if crossed { (18 + h[1] % 7 + h[2] % 7, 95 + (h[1] >> 8) % 41 + (h[2] >> 8) % 41) } else { (0, 0) };
    Some(Bed { base: l.0, top: l.1, rock, foreset, foreset_az, id: l.2 })
}

/// Share of the Ankareh's thickness by row of `FORMATIONS`, and of the thin limestone.
pub const ANKAREH_SHARE: [f32; 5] = [0.027, 0.563, 0.353, 0.046, 0.011];

/// Area mean colour of the whole Ankareh, without joints and shadows: the far view.
pub fn ankareh_mean_rgb() -> [f32; 3] {
    let rows = FORMATIONS.map(|f| f.mean_rgb());
    std::array::from_fn(|k| (0..4).map(|r| ANKAREH_SHARE[r] * rows[r][k]).sum::<f32>() + ANKAREH_SHARE[4] * Rock::Limestone.rgb()[k])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(what: &str, got: f32, want: f32, tol: f32) {
        assert!((got / want - 1.0).abs() <= tol, "{what}: {got} against {want}");
    }

    fn walk(seeds: u32, from: i32, to: i32, mut f: impl FnMut(&Bed)) {
        for seed in 0..seeds {
            let mut z = from;
            while z < to {
                let b = bed_at(z, seed).unwrap();
                assert!(b.base == z && b.top > z, "{b:?} at {z}");
                assert_eq!(Some(b), bed_at(b.top - 1, seed), "one bed, one answer");
                z = b.top;
                f(&b);
            }
            assert_eq!(z, to, "beds end at the unit");
        }
    }

    fn quantiles(mut v: Vec<f32>) -> [f32; 3] {
        v.sort_by(f32::total_cmp);
        [0.1, 0.5, 0.9].map(|q| v[(q * (v.len() - 1) as f32) as usize])
    }

    #[test]
    fn rows_are_sound_and_keep_the_satellite_colour() {
        for f in &FORMATIONS {
            f.check().unwrap();
        }
        // open ground in the satellite (0.162, 0.115, 0.073) and (0.129, 0.083, 0.051), times 1.72:
        // the engine's quartzite over the satellite median it was made from
        for (what, got, want) in [("Nugget", NUGGET.mean_rgb(), [0.279, 0.198, 0.126]), ("Ankareh", ankareh_mean_rgb(), [0.222, 0.143, 0.088])] {
            println!("{what}: mean {got:.4?}, satellite {want:?}");
            for k in 0..3 {
                near(what, got[k], want[k], 0.10);
            }
        }
    }

    #[test]
    fn column_is_grangers() {
        assert_eq!(COLUMN.iter().map(|u| u.0).sum::<i32>(), 1_299 + 830);
        assert_eq!(COLUMN[..8].iter().map(|u| u.0).sum::<i32>(), 855);
        assert_eq!(COLUMN[9..20].iter().map(|u| u.0).sum::<i32>(), 384);
        for seed in 0..1000 {
            assert!(bed_at(-1, seed).is_none() && bed_at(NUGGET_TOP, seed).is_none());
            assert_eq!(bed_at(GARTRA_BASE, seed).unwrap().rock, Rock::Grit);
            assert_eq!(bed_at(GARTRA_TOP - 1, seed).unwrap().rock, Rock::Grit);
            assert_eq!(bed_at(GARTRA_BASE - 1, seed).unwrap().rock, Rock::Mudstone);
            assert_eq!(bed_at(NUGGET_BASE, seed).unwrap().rock.row(), Some(0));
        }
    }

    #[test]
    fn beds_match_the_table() {
        let mut t: [Vec<f32>; 5] = Default::default();
        walk(1000, 0, NUGGET_TOP, |b| {
            let d = (b.top - b.base) as f32 * 1e-3;
            match b.rock {
                Rock::Mudstone => t[4].push(d),
                Rock::OrangeSandstone | Rock::PaleSandstone if b.foreset == 0 || b.base < NUGGET_BASE => {}
                r => r.row().into_iter().for_each(|k| t[k].push(d)),
            }
        });
        let want: Vec<Range> = FORMATIONS.iter().map(|f| f.beds.unwrap()).chain([range(0.6, 1.1, 2.0)]).collect();
        for (v, w) in t.into_iter().zip(want) {
            let q = quantiles(v);
            println!("bed p10 {:.3} median {:.3} p90 {:.3} m, table {w:?}", q[0], q[1], q[2]);
            near("p10", q[0], w.lo, 0.25);
            near("median", q[1], w.mid, 0.15);
            near("p90", q[2], w.hi, 0.15);
        }
    }

    #[test]
    fn far_colour_and_shares_are_the_mean_of_the_near_ones() {
        let (mut sum, mut len) = ([[0.0f64; 3]; 5], [0.0f64; 5]);
        let mut add = |b: &Bed| {
            let (t, k) = ((b.top - b.base) as f64, b.rock.row().unwrap_or(4));
            len[k] += t;
            (0..3).for_each(|c| sum[k][c] += t * b.rock.rgb()[c] as f64);
        };
        walk(1000, 0, NUGGET_BASE, &mut add);
        let total: f64 = len.iter().sum();
        for k in 0..5 {
            println!("row {k}: share {:.4}", len[k] / total);
            near("share", (len[k] / total) as f32, ANKAREH_SHARE[k], 0.03);
        }
        walk(1000, NUGGET_BASE, NUGGET_TOP, |b| {
            let t = (b.top - b.base) as f64;
            len[0] += t;
            (0..3).for_each(|c| sum[0][c] += t * b.rock.rgb()[c] as f64);
        });
        for (k, f) in FORMATIONS.iter().enumerate() {
            println!("{}: near {:.4?}", f.name, sum[k].map(|s| s / len[k]));
            for c in 0..3 {
                near(f.name, (sum[k][c] / len[k]) as f32, f.weathered[c], 0.03);
            }
        }
    }

    #[test]
    fn foresets_dip_as_measured() {
        let (mut n, mut dip, mut flat, mut all) = (0u64, 0u64, 0i64, 0i64);
        walk(1000, NUGGET_BASE, NUGGET_TOP, |b| {
            all += (b.top - b.base) as i64;
            if b.foreset == 0 {
                flat += (b.top - b.base) as i64;
                return;
            }
            assert!((18..=30).contains(&b.foreset) && (95..=175).contains(&b.foreset_az));
            n += 1;
            dip += b.foreset as u64;
        });
        println!("foreset {:.2} deg, flaggy share {:.3}", dip as f32 / n as f32, flat as f32 / all as f32);
        near("foreset", dip as f32 / n as f32, 24.0, 0.02);
        near("flaggy", flat as f32 / all as f32, 0.15, 0.10);
    }

    #[test]
    fn joints_are_square_to_the_beds() {
        let pole = |(dip, az): (f32, f32)| {
            let (d, a) = (dip.to_radians(), az.to_radians());
            [a.sin() * d.sin(), a.cos() * d.sin(), d.cos()]
        };
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        for f in &FORMATIONS {
            let n = pole(f.bed_dip.unwrap());
            let [a, b] = f.joints.map(|j| j.map(|j| pole((j.dip, j.dip_az))).unwrap());
            assert!(dot(a, b).abs() < 0.02 && dot(a, n).abs() < 0.02 && dot(b, n).abs() < 0.02);
        }
    }
}
