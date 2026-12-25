#[path = "../formation.rs"] mod formation;
use formation::*;
// Park City Formation (with the Phosphoria's phosphatic shale and chert), Woodside Shale and
// Thaynes Formation, as a function of height along the bed normal. Sources and the status of
// every number: docs/research/rocks/thaynes_parkcity.md.
//
// The members and their thicknesses are measured sections. A member is a mix of rocks, one rock
// per bed: that gives the Thaynes its grey and brown bands. Beds come from a hashed integer split
// of the member's height, so they tile the column exactly. Heights and cells are integers of
// 2^-8 m; what exists comes from integer hashes, only colours and outlines are floats.

/// Feet to 2^-8 m, rounded.
const fn ft(feet: i32) -> i32 {
    ((feet as i64 * 780_288 + 5_000) / 10_000) as i32
}

/// Metres per unit.
const UNIT: f32 = 1.0 / 256.0;

/// What a bed is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rock {
    /// Pure limestone, "bluish-white" on the weathered face.
    BlueLimestone,
    /// Limy sandstone, blue-grey when fresh, with a deep brown crust.
    BrownSandstone,
    /// Sandy limestone, weathers yellowish.
    BuffLimestone,
    OliveShale,
    BrownShale,
    RedShale,
    RedSandstone,
    GreyLimestone,
    PaleSandstone,
    /// Dark grey phosphatic shale.
    BlackShale,
    /// Pelletal phosphate rock, dark with a pale blue-grey bloom.
    Phosphorite,
    BeddedChert,
}
use Rock::*;

/// Hues of luminance 1: `rock_limestone_grey`, `rock_shale_brown` and `rock_argillite_red` of
/// measured-optics.md, and neutral for "blue-grey".
const GREY: [f32; 3] = [1.079, 0.991, 0.873];
const BUFF: [f32; 3] = [1.183, 0.969, 0.784];
const RED: [f32; 3] = [1.393, 0.901, 0.818];
const BLUE_GREY: [f32; 3] = [0.98, 1.01, 0.98];

const fn tint(hue: [f32; 3], y: f32) -> [f32; 3] {
    [hue[0] * y, hue[1] * y, hue[2] * y]
}

impl Rock {
    /// Weathered face, linear Rec.709.
    pub const fn rgb(self) -> [f32; 3] {
        match self {
            BlueLimestone => tint(BLUE_GREY, 0.36),
            BrownSandstone => tint(BUFF, 0.15),
            BuffLimestone => tint(BUFF, 0.30),
            OliveShale => [0.150, 0.146, 0.100],
            BrownShale => tint(BUFF, 0.22),
            RedShale => tint(RED, 0.13),
            RedSandstone => tint(RED, 0.17),
            GreyLimestone => tint(GREY, 0.30),
            PaleSandstone => tint(BUFF, 0.34),
            BlackShale => [0.103, 0.105, 0.103],
            Phosphorite => [0.186, 0.200, 0.215],
            BeddedChert => tint(BLUE_GREY, 0.20),
        }
    }

    /// Weathers back into a groove or a slope.
    pub const fn soft(self) -> bool {
        matches!(self, OliveShale | BrownShale | RedShale | BlackShale)
    }
}

/// Chert nodules lying in the bedding, at most one per cell (2^-8 m: along strike, down dip,
/// across): rows 0.2 m apart, flat ellipsoids of half axes over the cell.
const CHERT_CELL: [i32; 3] = [160, 120, 52];
const CHERT_HALF: [[f32; 2]; 3] = [[0.30, 0.50], [0.30, 0.50], [0.10, 0.40]];
/// "Medium bluish-gray to dark-gray", weathers brownish.
pub const CHERT_RGB: [f32; 3] = tint(GREY, 0.13);

/// Volume share of nodules where `present` of 256 cells hold one.
const fn chert_share(present: u32) -> f32 {
    let mut v = present as f32 / 256.0 * 4.188_790_2;
    let mut k = 0;
    while k < 3 {
        v *= 0.5 * (CHERT_HALF[k][0] + CHERT_HALF[k][1]);
        k += 1;
    }
    v
}

#[derive(Clone, Copy, Debug)]
pub struct Member {
    /// Thickness and bed target (2^-8 m); beds come out 0.3 to 2 targets thick.
    pub thick: i32,
    pub bed: i32,
    /// Rocks and their share of the height, of 256 in all.
    pub mix: [(Rock, u32); 3],
    /// Cells with a chert nodule, of 256.
    pub chert: u32,
}

/// One bed of a column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bed {
    pub member: usize,
    pub rock: Rock,
    /// Base above the formation's base and thickness (2^-8 m).
    pub base: i32,
    pub thick: i32,
    /// How far the bed lies behind the member's face (m).
    pub recess: f32,
    pub tone: f32,
}

const fn one(feet: i32, bed_cm: i32, rock: Rock) -> Member {
    mix(feet, bed_cm, [(rock, 256), (rock, 0), (rock, 0)])
}

const fn mix(feet: i32, bed_cm: i32, mix: [(Rock, u32); 3]) -> Member {
    Member { thick: ft(feet), bed: bed_cm * 256 / 100, mix, chert: 0 }
}

/// Nodules in 128 or 256 of 256 cells: 7 or 14 percent of the rock.
const fn cherty(present: u32, m: Member) -> Member {
    Member { chert: present, ..m }
}

/// Base first, Granger 1953, divide between Red Butte and Emigration Canyons: 974 feet.
pub const PARK_CITY: [Member; 18] = [
    one(40, 50, GreyLimestone),
    one(30, 50, PaleSandstone),
    one(33, 60, GreyLimestone),
    one(15, 50, PaleSandstone),
    one(20, 50, GreyLimestone),
    one(10, 40, PaleSandstone),
    cherty(128, one(20, 50, GreyLimestone)),
    one(75, 150, BlueLimestone), // "massive ... very resistant"
    cherty(256, one(140, 15, GreyLimestone)),
    cherty(128, one(55, 20, PaleSandstone)),
    cherty(64, mix(204, 12, [(BlackShale, 236), (Phosphorite, 20), (BlackShale, 0)])),
    one(22, 40, PaleSandstone),
    cherty(128, one(40, 40, BuffLimestone)),
    mix(60, 50, [(GreyLimestone, 216), (BeddedChert, 40), (GreyLimestone, 0)]),
    cherty(128, mix(48, 40, [(BlackShale, 216), (Phosphorite, 40), (BlackShale, 0)])),
    cherty(128, one(37, 40, PaleSandstone)),
    mix(20, 40, [(BlackShale, 236), (Phosphorite, 20), (BlackShale, 0)]),
    mix(105, 50, [(GreyLimestone, 160), (BuffLimestone, 96), (GreyLimestone, 0)]),
];

/// Greenish shale at the base (map 285DM: under 6 to 9 feet), then red shale with a few thin
/// sandy layers. 700 feet is the middle of the map's 400 to 1,000.
pub const WOODSIDE: [Member; 2] = [one(8, 4, OliveShale), mix(692, 5, [(RedShale, 225), (RedSandstone, 23), (BrownShale, 8)])];

const LIMY_SHALE: [(Rock, u32); 3] = [(OliveShale, 226), (BuffLimestone, 30), (OliveShale, 0)];
const SANDY: [(Rock, u32); 3] = [(BuffLimestone, 154), (BrownSandstone, 102), (BuffLimestone, 0)];
const WHITE_LENSES: [(Rock, u32); 3] = [(BuffLimestone, 128), (BrownSandstone, 77), (BlueLimestone, 51)];

/// Base first, Granger 1953, ridge between Red Butte and Emigration Canyons: 1,931.5 feet by his
/// total, 1,946 by the sum of his beds.
pub const THAYNES: [Member; 53] = [
    mix(154, 40, WHITE_LENSES),
    one(50, 60, BlueLimestone),
    mix(44, 30, [(BrownSandstone, 180), (BrownShale, 76), (BrownShale, 0)]),
    one(32, 5, BrownShale),
    one(80, 60, BlueLimestone),
    mix(125, 5, [(OliveShale, 128), (RedShale, 128), (RedShale, 0)]),
    one(15, 60, BlueLimestone),
    mix(44, 12, [(BrownShale, 230), (BlueLimestone, 26), (BrownShale, 0)]),
    one(13, 60, BlueLimestone),
    one(18, 5, RedShale),
    mix(20, 40, SANDY),
    mix(28, 5, LIMY_SHALE),
    one(46, 5, RedShale),
    mix(59, 12, [(OliveShale, 196), (BuffLimestone, 60), (OliveShale, 0)]),
    one(72, 110, BlueLimestone), // the thick medial limestone that stands out as a ridge
    one(100, 8, BrownShale),
    one(21, 60, BlueLimestone),
    one(9, 5, OliveShale),
    mix(29, 40, SANDY),
    one(31, 5, OliveShale),
    one(13, 50, BuffLimestone),
    mix(8, 8, LIMY_SHALE),
    mix(117, 40, [(BuffLimestone, 130), (BrownSandstone, 80), (OliveShale, 46)]),
    one(25, 5, BrownShale),
    mix(48, 40, [(BrownSandstone, 200), (BrownShale, 56), (BrownShale, 0)]),
    one(14, 5, BrownShale),
    one(7, 40, BrownSandstone),
    one(15, 5, OliveShale),
    one(4, 40, BlueLimestone),
    one(10, 5, BrownShale),
    one(3, 40, BlueLimestone),
    one(14, 5, BrownShale),
    one(3, 40, BlueLimestone),
    one(9, 5, BrownShale),
    mix(6, 40, SANDY),
    one(10, 5, BrownShale),
    mix(5, 40, SANDY),
    one(8, 5, BrownShale),
    mix(21, 40, SANDY),
    mix(30, 8, [(BrownShale, 239), (BlueLimestone, 17), (BrownShale, 0)]),
    mix(41, 40, WHITE_LENSES),
    one(21, 5, OliveShale),
    mix(37, 40, WHITE_LENSES),
    one(6, 5, OliveShale),
    mix(21, 40, WHITE_LENSES),
    mix(120, 50, [(BrownSandstone, 190), (BuffLimestone, 66), (BrownSandstone, 0)]),
    mix(20, 40, SANDY),
    one(5, 5, BrownShale),
    one(22, 60, BlueLimestone),
    one(6, 40, BlueLimestone),
    one(3, 30, BrownSandstone),
    one(9, 5, OliveShale),
    mix(275, 35, [(BrownSandstone, 128), (BlueLimestone, 90), (BrownShale, 38)]),
];

/// The columns in the order of [`FORMATIONS`].
pub const COLUMNS: [&[Member]; 3] = [&PARK_CITY, &WOODSIDE, &THAYNES];

/// Beds of one tone vary by this much.
const VARY: f32 = 0.18;

fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    for _ in 0..2 {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        v = v.map(|x| x ^ (x >> 16));
    }
    v
}

/// A hash's upper bits as [0, 1); its low 8 bits are free for a choice.
fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// Thickness of a column (2^-8 m).
pub fn column_thick(col: &[Member]) -> i32 {
    col.iter().map(|m| m.thick).sum()
}

/// The bed at height z (2^-8 m) over the formation's base. Above the top the column repeats with
/// other beds, so a slab of any height has an answer.
pub fn bed_at(col: &[Member], z: i32, seed: u32) -> Bed {
    let total = column_thick(col);
    let turn = z.div_euclid(total);
    let mut base = turn * total;
    let mut k = 0;
    while z >= base + col[k].thick {
        base += col[k].thick;
        k += 1;
    }
    let m = &col[k];
    let id = (turn as u32).wrapping_mul(64).wrapping_add(k as u32);
    // whole cells of 16 to 32 targets, then the split
    let n = (m.thick / (16 * m.bed)).max(1);
    let edge = |i: i32| (i as i64 * m.thick as i64 / n as i64) as i32;
    let i = ((z - base) as i64 * n as i64 / m.thick as i64) as i32;
    // the division above can land one cell low at a boundary
    let i = if z - base >= edge(i + 1) { i + 1 } else { i };
    let (mut lo, mut hi) = (base + edge(i), base + edge(i + 1));
    let mut node = 1u32;
    loop {
        let h = pcg3d([id ^ (i as u32) << 16, node, seed]);
        if hi - lo <= m.bed + m.bed * (h[0] & 255) as i32 / 256 {
            let pick = h[1] & 255;
            let rock = if pick < m.mix[0].1 {
                m.mix[0].0
            } else if pick < m.mix[0].1 + m.mix[1].1 {
                m.mix[1].0
            } else {
                m.mix[2].0
            };
            let thick = hi - lo;
            let t = thick as f32 * UNIT;
            let u = unit(h[1]);
            let recess = if rock.soft() { (t * (0.4 + 0.6 * u)).min(0.5) } else { (0.35 * t).min(0.25) * u * u };
            return Bed { member: k, rock, base: lo, thick, recess, tone: 1.0 + VARY * (2.0 * unit(h[2]) - 1.0) };
        }
        let cut = lo + ((hi - lo) as i64 * (77 + (h[1] >> 8) % 103) as i64 / 256) as i32;
        (lo, hi, node) = if z < cut { (lo, cut, 2 * node) } else { (cut, hi, 2 * node + 1) };
    }
}

/// Whether the point lies in a chert nodule.
fn in_chert(present: u32, p: [i32; 3], salt: u32) -> bool {
    let c: [i32; 3] = std::array::from_fn(|k| p[k].div_euclid(CHERT_CELL[k]));
    let h = pcg3d([c[0] as u32, c[1] as u32, c[2] as u32 ^ salt]);
    if h[0] & 255 >= present {
        return false;
    }
    let g = pcg3d([h[0], h[1], h[2] ^ 0x9e37_79b9]);
    let r2: f32 = (0..3)
        .map(|k| {
            let half = CHERT_HALF[k][0] + (CHERT_HALF[k][1] - CHERT_HALF[k][0]) * unit(h[k]);
            // the centre is placed so that the whole ellipsoid stays in its cell
            let centre = half + (1.0 - 2.0 * half) * unit(g[k]);
            let x = (p[k].rem_euclid(CHERT_CELL[k]) as f32 + 0.5) / CHERT_CELL[k] as f32;
            ((x - centre) / half).powi(2)
        })
        .sum();
    r2 < 1.0
}

/// Weathered colour at a point (2^-8 m: along strike, down dip, height over the formation's
/// base), without joints, streaks and lichen, and whether it is a chert nodule.
pub fn face_rgb(col: &[Member], p: [i32; 3], seed: u32) -> ([f32; 3], bool) {
    let b = bed_at(col, p[2], seed);
    if in_chert(col[b.member].chert, p, seed ^ (b.member as u32) << 24 ^ 0x5bd1) {
        return (CHERT_RGB, true);
    }
    (b.rock.rgb().map(|c| c * b.tone), false)
}

/// Mean colour of a member: what a view shows once the beds are finer than its footprint.
pub const fn member_rgb(m: &Member) -> [f32; 3] {
    let chert = chert_share(m.chert);
    let mut s = [0.0; 3];
    let mut k = 0;
    while k < 3 {
        let mut j = 0;
        while j < 3 {
            s[k] += (1.0 - chert) * m.mix[j].1 as f32 / 256.0 * m.mix[j].0.rgb()[k];
            j += 1;
        }
        s[k] += chert * CHERT_RGB[k];
        k += 1;
    }
    s
}

/// Mean colour of the whole column, for views that no longer resolve the members.
pub const fn column_rgb(col: &[Member]) -> [f32; 3] {
    let mut s = [0.0; 3];
    let mut total = 0.0;
    let mut i = 0;
    while i < col.len() {
        let c = member_rgb(&col[i]);
        let t = col[i].thick as f32;
        total += t;
        let mut k = 0;
        while k < 3 {
            s[k] += c[k] * t;
            k += 1;
        }
        i += 1;
    }
    [s[0] / total, s[1] / total, s[2] / total]
}

/// Share of the formation's ground that shows as rock (estimate): the Woodside is a "slope former
/// with very few outcrops", so its ground is red soil and shale chips under plants.
pub const OUTCROP: [f32; 3] = [0.15, 0.03, 0.30];

/// Joints stand on the beds and stop at them: one set down the dip, one along strike.
const fn joints(b: Range, dip: f32, az: f32) -> [Option<JointSet>; 2] {
    let open = range(0.001, 0.005, 0.03);
    [
        Some(JointSet { spacing: b, dip_az: (az + 90.0) % 360.0, dip: 90.0, open }),
        Some(JointSet { spacing: range(1.5 * b.lo, 1.5 * b.mid, 1.5 * b.hi), dip_az: (az + 180.0) % 360.0, dip: 90.0 - dip, open }),
    ]
}

/// Fallen blocks: long axis 2.5, middle 1.42 and short 0.48 of the joint spacing (Verdian 2021).
const BLOCK_RATIO: [f32; 2] = [0.57, 0.19];

const fn row(name: &'static str, class: u8, b: Range, dip: f32, az: f32, fresh: [f32; 3], col: &[Member], stained: [f32; 3], share: Shares, rough: Range) -> Formation {
    Formation {
        name,
        class,
        beds: Some(b),
        bed_dip: Some((dip, az)),
        joints: joints(b, dip, az),
        block: range(2.5 * b.lo, 2.5 * b.mid, 2.5 * b.hi),
        block_ratio: BLOCK_RATIO,
        block_round: 0.15,
        fresh,
        weathered: column_rgb(col),
        stained,
        share,
        clasts: None,
        rough,
    }
}

const SHARE: Shares = Shares { fresh: 0.03, stained: 0.06, varnish: 0.03, lichen_dark: 0.08, lichen_green: 0.01 };

/// `beds` weighs each bed by its height, as a line down a cliff does.
pub const FORMATIONS: [Formation; 3] = [
    row("Park City Formation", 3, range(0.10, 0.33, 0.93), 53.0, 352.0, tint(GREY, 0.20), &PARK_CITY, tint(BUFF, 0.30), SHARE, range(0.004, 0.010, 0.025)),
    row(
        "Woodside Shale",
        4,
        range(0.031, 0.047, 0.070),
        48.0,
        328.0,
        tint(RED, 0.11),
        &WOODSIDE,
        tint(BUFF, 0.22),
        Shares { fresh: 0.15, stained: 0.02, varnish: 0.0, lichen_dark: 0.01, lichen_green: 0.0 },
        range(0.003, 0.006, 0.015),
    ),
    row("Thaynes Formation", 3, range(0.047, 0.33, 0.68), 65.0, 340.0, tint(BLUE_GREY, 0.20), &THAYNES, tint(BUFF, 0.15), SHARE, range(0.004, 0.010, 0.030)),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn close(what: &str, a: [f32; 3], b: [f32; 3], tol: f32) {
        for k in 0..3 {
            assert!((a[k] / b[k] - 1.0).abs() < tol, "{what}: {a:?} against {b:?}");
        }
    }

    /// Every bed of a column, base first.
    fn beds(col: &[Member], seed: u32) -> Vec<Bed> {
        let (mut z, mut v) = (0, vec![]);
        while z < column_thick(col) {
            let b = bed_at(col, z, seed);
            assert_eq!(b.base, z, "beds must tile the column");
            z += b.thick;
            v.push(b);
        }
        assert_eq!(z, column_thick(col));
        v
    }

    /// Share of the column's height made of rocks that `f` picks: 100 heights in each of 1,000 seeds.
    fn share(col: &[Member], f: impl Fn(Rock) -> bool) -> f32 {
        let at = |s: u32, k: u32| bed_at(col, (pcg3d([s, k, 21])[0] % column_thick(col) as u32) as i32, s).rock;
        let n = (0..1000).flat_map(|s| (0..100).map(move |k| (s, k))).filter(|&(s, k)| f(at(s, k))).count();
        n as f32 / 100_000.0
    }

    #[test]
    fn rows_are_sound() {
        for f in FORMATIONS {
            f.check().unwrap();
        }
        for m in COLUMNS.concat() {
            assert_eq!(m.mix.iter().map(|x| x.1).sum::<u32>(), 256);
        }
    }

    /// Circular 296: Park City 974 ft, Thaynes 1,931.5; map 285DM: Woodside 400 to 1,000,
    /// Thaynes 1,800 to 2,400.
    #[test]
    fn columns_have_the_measured_thickness() {
        let feet = COLUMNS.map(|c| column_thick(c) as f32 * UNIT / 0.3048);
        assert!((feet[0] / 974.0 - 1.0).abs() < 0.001, "{feet:?}");
        assert!((400.0..=1000.0).contains(&feet[1]), "{feet:?}");
        assert!((feet[2] / 1931.5 - 1.0).abs() < 0.01, "{feet:?}");
    }

    #[test]
    fn any_height_of_a_bed_finds_the_same_bed() {
        for col in COLUMNS {
            for seed in 0..40 {
                for b in beds(col, seed) {
                    for z in [b.base + b.thick / 2, b.base + b.thick - 1] {
                        assert_eq!(bed_at(col, z, seed), b);
                    }
                }
            }
            for z in [-1, -30_000, 400_000] {
                let b = bed_at(col, z, 7);
                assert!(b.base <= z && z < b.base + b.thick);
            }
        }
    }

    /// The rows' bed thickness, weighted by height, over 1,000 seeds.
    #[test]
    fn bed_thickness_matches_the_rows() {
        for (col, f) in COLUMNS.iter().zip(FORMATIONS) {
            let mut t = vec![];
            for seed in 0..1000u32 {
                let z = pcg3d([seed, 5, 9])[0] % column_thick(col) as u32;
                for k in 0..20 {
                    let z = (z as i32 + k * column_thick(col) / 20) % column_thick(col);
                    t.push(bed_at(col, z, seed).thick as f32 * UNIT);
                }
            }
            t.sort_by(f32::total_cmp);
            let got = [0.1, 0.5, 0.9].map(|q| t[(q * (t.len() - 1) as f32) as usize]);
            let r = f.beds.unwrap();
            for (a, b) in got.iter().zip([r.lo, r.mid, r.hi]) {
                assert!((a / b - 1.0).abs() < 0.12, "{}: {got:?} against {r:?}", f.name);
            }
        }
    }

    /// Circular 296 by feet: Thaynes shale 676 of 1,946 in members named shale, 289 of pure
    /// bluish-white limestone; both a little more with the shale and limestone inside the others.
    /// Park City: 272 of 974 feet are shale.
    #[test]
    fn rocks_have_the_measured_shares() {
        let shale = share(&THAYNES, Rock::soft);
        assert!((0.35..0.48).contains(&shale), "Thaynes shale {shale}");
        let blue = share(&THAYNES, |r| r == BlueLimestone);
        assert!((0.15..0.28).contains(&blue), "Thaynes blue limestone {blue}");
        let red = share(&THAYNES, |r| r == RedShale);
        assert!((0.03..0.10).contains(&red), "Thaynes red shale {red}");
        let dark = share(&PARK_CITY, |r| r == BlackShale || r == Phosphorite);
        assert!((dark - 272.0 / 974.0).abs() < 0.01, "Park City shale {dark}");
        assert!(share(&WOODSIDE, |r| r == RedShale || r == RedSandstone) > 0.9);
    }

    /// Professional Paper 313-A, Grandeur member in Mill Creek Canyon: chert 9% of the section,
    /// 20 to 40% in the richest units, nodules up to 0.8 ft (0.24 m) thick, 0.2 ft on average.
    #[test]
    fn chert_is_as_measured() {
        let thick = |h: f32| 2.0 * h * CHERT_CELL[2] as f32 * UNIT / 0.3048;
        assert!(thick(CHERT_HALF[2][1]) <= 0.8);
        let mean = thick(0.5 * (CHERT_HALF[2][0] + CHERT_HALF[2][1]));
        assert!((0.2..0.4).contains(&mean), "{mean} ft");
        let of = |m: &[Member]| m.iter().map(|m| (chert_share(m.chert) + m.mix.iter().filter(|x| x.0 == BeddedChert).map(|x| x.1 as f32 / 256.0).sum::<f32>()) * m.thick as f32).sum::<f32>() / column_thick(m) as f32;
        let all = of(&PARK_CITY);
        assert!((0.04..0.12).contains(&all), "{all}");
    }

    /// "Broad banding in light gray and brown": the pale limestones are over twice as bright as
    /// the brown sandstones, and the red shale is red.
    #[test]
    fn bands_differ_as_described() {
        assert!(BlueLimestone.rgb()[1] > 2.0 * BrownSandstone.rgb()[1]);
        let r = column_rgb(&WOODSIDE);
        assert!(r[0] / r[1] > 1.4, "{r:?}");
    }

    /// Rule 4: the mean of many near points is the far colour, per member and per column.
    #[test]
    fn far_colour_is_the_mean_of_the_near_one() {
        for (col, f) in COLUMNS.iter().zip(FORMATIONS) {
            // members one by one, so that thin ones are sampled as well as thick ones
            let mut all = [0.0f64; 3];
            let mut base = 0;
            for (k, m) in col.iter().enumerate() {
                let mut sum = [0.0f64; 3];
                let n = 60_000u32;
                for s in 0..n {
                    let h = pcg3d([s, 77, k as u32]);
                    let z = base + (h[2] % m.thick as u32) as i32;
                    let (c, _) = face_rgb(col, [(h[0] >> 8) as i32 - (1 << 23), (h[1] >> 8) as i32 - (1 << 23), z], s);
                    (0..3).for_each(|k| sum[k] += c[k] as f64 / n as f64);
                }
                close(&format!("{} member {k}", f.name), sum.map(|x| x as f32), member_rgb(m), 0.03);
                (0..3).for_each(|k| all[k] += sum[k] * m.thick as f64 / column_thick(col) as f64);
                base += m.thick;
            }
            println!("{}: column {:?} natural face {:?}", f.name, column_rgb(col), f.mean_rgb());
            close(f.name, all.map(|x| x as f32), f.weathered, 0.01);
        }
    }
}
