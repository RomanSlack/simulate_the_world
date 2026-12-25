#[path = "../formation.rs"] mod formation;
use formation::*;
// The Oquirrh Group (the Oquirrh Mountains, the upper cliffs of Mount Timpanogos) and the Weber
// Quartzite, as a function of height along the bed normal. Sources and the status of every
// number: docs/research/rocks/oquirrh-weber.md.
//
// A column is a list of units measured bed by bed in the field, base first. A unit that mixes
// quartzite and limestone is cut into packages of one rock, a package into beds, both by a
// recursive hashed split of the height: any height finds its bed in a few steps and beds tile
// the column exactly. Heights are integers of 2^-8 m, every choice of what exists comes from
// integer hashes; only colours, recess and chert outlines are floats.

/// Feet to 2^-8 m, rounded.
const fn ft(feet: i32) -> i32 {
    ((feet as i64 * 780_288 + 5_000) / 10_000) as i32
}

/// Metres per unit of height.
const UNIT: f32 = 1.0 / 256.0;

/// One unit of a measured section.
#[derive(Clone, Copy, Debug)]
pub struct Unit {
    pub feet: i32,
    /// Limestone, of 256; the rest is quartzite and sandstone.
    pub lime: u32,
    pub chert: Chert,
    /// "Poorly exposed" or "mostly covered": blocks of quartzite lie on it.
    pub covered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chert {
    None,
    /// Black nodules and lenses in rows, weathering brownish.
    Nodules,
    /// "About half chert, which is black where fresh but weathers gray."
    Half,
}

/// Quartzite and sandstone.
const fn q(feet: i32) -> Unit {
    Unit { feet, lime: 0, chert: Chert::None, covered: false }
}
/// Limestone.
const fn l(feet: i32) -> Unit {
    Unit { lime: 256, ..q(feet) }
}
/// Cherty limestone.
const fn c(feet: i32) -> Unit {
    Unit { chert: Chert::Nodules, ..l(feet) }
}
/// Both rocks, by packages.
const fn m(feet: i32, lime: u32) -> Unit {
    Unit { lime, ..q(feet) }
}
/// Both rocks, the limestone with chert.
const fn mc(feet: i32, lime: u32) -> Unit {
    Unit { chert: Chert::Nodules, ..m(feet, lime) }
}
const fn hidden(u: Unit) -> Unit {
    Unit { covered: true, ..u }
}

/// A measured section and the thickness its beds aim at (2^-8 m; they come out 0.3 to 2 times it).
#[derive(Clone, Copy, Debug)]
pub struct Column {
    pub units: &'static [Unit],
    pub bed_quartzite: i32,
    pub bed_lime: i32,
    /// Weathered quartzite (linear Rec.709).
    pub quartzite: [f32; 3],
}

/// Tan to light brown and red brown: half `rock_quartzite_grey`, a quarter each of the rock
/// colour chart's pale yellowish brown and light brown.
const TAN: [f32; 3] = [0.390, 0.301, 0.233];
/// "Very characteristic pale grayish brown": half `rock_quartzite_grey`, half pale yellowish brown.
const PALE_BROWN: [f32; 3] = [0.368, 0.307, 0.243];
/// `rock_limestone_grey`: medium to light grey.
const LIME: [f32; 3] = [0.268, 0.246, 0.217];
const CHERT_BROWN: [f32; 3] = [0.118, 0.097, 0.078];
const CHERT_GREY: [f32; 3] = [0.214, 0.196, 0.173];
/// A bed is this much lighter or darker than the mean of its rock.
const VARY: f32 = 0.18;
/// Packages of one rock in a mixed unit aim at 5 m.
const PACKAGE: i32 = 1280;

/// The big limestone at the base: West Canyon Limestone, first reference section, 1,436 ft. Stands
/// for the Bridal Veil Limestone (1,245 ft), the blue-grey cliff under Mount Timpanogos.
pub const WEST_CANYON: Column = Column {
    units: &[hidden(l(82)), l(262), q(3), l(80), l(231), c(43), q(13), l(32), m(29, 26), c(347), q(11), c(87), m(15, 128), c(201)],
    bed_quartzite: 128,
    bed_lime: 72,
    quartzite: TAN,
};

/// Butterfield Peaks Formation, type section, 9,072 ft. Also the nearest measured section to the
/// Bear Canyon Member that makes the top of Mount Timpanogos.
pub const BUTTERFIELD_PEAKS: Column = Column {
    units: &[
        q(7), c(279), mc(610, 154), mc(630, 205), mc(780, 171), hidden(q(121)), mc(612, 171), c(109), q(39), l(82), // 1 to 10
        q(115), l(43), q(66), c(364), m(115, 26), c(60), q(90), l(73), m(133, 128), c(479), // to 20
        l(85), m(149, 26), hidden(l(68)), q(104), m(41, 85), c(308), l(66), m(107, 26), mc(79, 128), q(222), // to 30
        l(95), c(236), hidden(m(392, 26)), hidden(m(213, 102)), q(23), c(101), l(140), hidden(m(232, 128)), hidden(l(6)), m(182, 128), // to 40
        q(222), l(51), c(7), hidden(m(231, 128)), l(1), m(196, 26), q(9), m(473, 128), l(11), hidden(m(215, 26)), // to 50
    ],
    bed_quartzite: 180,
    bed_lime: 72,
    quartzite: TAN,
};

/// Bingham Mine Formation, Clipper Ridge Member, type section, 2,985 ft. The second unit is the
/// Jordan limestone, a cliff traced across the range.
pub const CLIPPER_RIDGE: Column = Column {
    units: &[
        q(10), mc(361, 192), m(144, 85), c(136), m(626, 85), l(14), m(659, 85), l(15), m(95, 26), c(10), //
        mc(456, 128), l(10), m(65, 85), m(26, 128), m(142, 26), m(23, 171), q(160), l(10), m(18, 26), l(5),
    ],
    bed_quartzite: 180,
    bed_lime: 72,
    quartzite: TAN,
};

/// Kessler Canyon Formation, lower part, 1,033 ft: the north end of the Oquirrh Mountains (now
/// mapped as Bingham Mine Formation).
pub const KESSLER_CANYON: Column = Column {
    units: &[q(58), q(8), q(151), hidden(c(28)), q(97), q(75), c(125), q(41), c(92), l(34), q(33), l(21), q(3), mc(212, 64), c(22), c(33)],
    bed_quartzite: 180,
    bed_lime: 60,
    quartzite: TAN,
};

/// Weber Quartzite near Mule Hollow in Big Cottonwood Canyon, 810 ft of about 1,350.
pub const WEBER: Column = Column {
    units: &[
        m(240, 6), q(5), c(5), hidden(mc(140, 128)), q(20), c(35), c(25), q(5), q(250), //
        Unit { chert: Chert::Half, ..l(50) }, mc(5, 128), q(30),
    ],
    bed_quartzite: 100,
    bed_lime: 72,
    quartzite: PALE_BROWN,
};

/// In the order of [`FORMATIONS`].
pub const COLUMNS: [Column; 5] = [KESSLER_CANYON, CLIPPER_RIDGE, BUTTERFIELD_PEAKS, WEST_CANYON, WEBER];

/// One bed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bed {
    pub unit: usize,
    pub lime: bool,
    /// Base above the column's base, and thickness (2^-8 m).
    pub base: i32,
    pub thick: i32,
    /// The package of one rock that holds it (in a pure unit the unit itself).
    pub package: [i32; 2],
    pub covered: bool,
    /// How far the bed lies behind the cliff's face (m): quartzite stands out, limestone lies back.
    pub recess: f32,
    pub tone: f32,
    pub hash: u32,
}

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

/// The piece of [lo, hi) that holds z, 0.3 to 2 targets thick, and its hash.
fn split(z: i32, lo: i32, hi: i32, target: i32, seed: u32) -> (i32, i32, [u32; 3]) {
    // whole cells of 16 to 32 targets first, so that the loop below stays short
    let (all, n) = ((hi - lo) as i64, ((hi - lo) / (16 * target)).max(1) as i64);
    let edge = |i: i64| lo + (i * all / n) as i32;
    let i = (z - lo) as i64 * n / all;
    let i = if z >= edge(i + 1) { i + 1 } else { i };
    let (mut lo, mut hi, mut node) = (edge(i), edge(i + 1), 1u32);
    loop {
        let h = pcg3d([i as u32, node, seed]);
        if hi - lo <= target + target * (h[0] & 255) as i32 / 256 {
            return (lo, hi, h);
        }
        let cut = lo + ((hi - lo) as i64 * (77 + (h[1] >> 8) % 103) as i64 / 256) as i32;
        (lo, hi, node) = if z < cut { (lo, cut, 2 * node) } else { (cut, hi, 2 * node + 1) };
    }
}

/// Thickness of a column (2^-8 m).
pub fn column_thick(col: &Column) -> i32 {
    col.units.iter().map(|u| ft(u.feet)).sum()
}

/// The bed at height z (2^-8 m) over the column's base. Above the top the column repeats with
/// other beds, so a slab of any height has an answer.
pub fn bed_at(col: &Column, z: i32, seed: u32) -> Bed {
    let total = column_thick(col);
    let turn = z.div_euclid(total);
    let (mut base, mut k) = (turn * total, 0);
    while z >= base + ft(col.units[k].feet) {
        base += ft(col.units[k].feet);
        k += 1;
    }
    let u = &col.units[k];
    let top = base + ft(u.feet);
    let salt = pcg3d([turn as u32, k as u32, seed]);
    let (lo, hi, lime) = if u.lime == 0 || u.lime == 256 {
        (base, top, u.lime == 256)
    } else {
        let (lo, hi, h) = split(z, base, top, PACKAGE, salt[0]);
        (lo, hi, h[2] & 255 < u.lime)
    };
    let (b, t, h) = split(z, lo, hi, if lime { col.bed_lime } else { col.bed_quartzite }, salt[1] ^ lo as u32);
    let thick = (t - b) as f32 * UNIT;
    let recess = if lime { 0.15 + 0.35 * unit(h[1]) } else { (0.3 * thick).min(0.2) * unit(h[1]) };
    let tone = 1.0 + VARY * (2.0 * unit(h[2]) - 1.0);
    Bed { unit: k, lime, base: b, thick: t - b, package: [lo, hi], covered: u.covered, recess, tone, hash: h[2] }
}

/// Chert lenses lying in the beds, at most one per cell: along strike, down dip, across the beds.
const CELL: [i32; 3] = [180, 120, 52];
/// Half axes over the cell, smallest and largest.
const fn lens(chert: Chert) -> [[f32; 2]; 3] {
    match chert {
        Chert::Half => [[0.5, 0.5], [0.5, 0.5], [0.45, 0.5]],
        _ => [[0.38, 0.50], [0.38, 0.50], [0.07, 0.30]],
    }
}

/// Share of the limestone that is chert.
pub fn chert_share(chert: Chert) -> f32 {
    match chert {
        Chert::None => 0.0,
        c => 4.0 / 3.0 * std::f32::consts::PI * lens(c).iter().map(|r| 0.5 * (r[0] + r[1])).product::<f32>(),
    }
}

fn chert_rgb(chert: Chert) -> [f32; 3] {
    if chert == Chert::Half { CHERT_GREY } else { CHERT_BROWN }
}

fn in_chert(p: [i32; 3], chert: Chert, seed: u32) -> bool {
    if chert == Chert::None {
        return false;
    }
    let c: [u32; 3] = std::array::from_fn(|k| p[k].div_euclid(CELL[k]) as u32);
    let h = pcg3d([c[0], c[1], c[2] ^ seed]);
    let g = pcg3d([h[0], h[1], h[2] ^ 0x9e37_79b9]);
    let half = lens(chert);
    let r2: f32 = (0..3)
        .map(|k| {
            let r = half[k][0] + (half[k][1] - half[k][0]) * unit(h[k]);
            // the centre is placed so that the whole lens stays in its cell
            let centre = r + (1.0 - 2.0 * r) * unit(g[k]);
            let x = (p[k].rem_euclid(CELL[k]) as f32 + 0.5) / CELL[k] as f32;
            ((x - centre) / r).powi(2)
        })
        .sum();
    r2 < 1.0
}

/// Weathered colour at a point (2^-8 m: along strike, down dip, height over the column's base),
/// without joints, stain and lichen. On a covered unit it is the quartzite blocks lying there.
pub fn face_rgb(col: &Column, p: [i32; 3], seed: u32) -> [f32; 3] {
    let b = bed_at(col, p[2], seed);
    let u = &col.units[b.unit];
    if b.covered || !b.lime {
        return col.quartzite.map(|x| x * b.tone);
    }
    if in_chert(p, u.chert, seed ^ 0x5bd1) {
        return chert_rgb(u.chert);
    }
    LIME.map(|x| x * b.tone)
}

/// Mean colour of a unit: what a view shows once packages and beds are finer than its footprint.
pub fn unit_rgb(col: &Column, u: &Unit) -> [f32; 3] {
    let lime = if u.covered { 0.0 } else { u.lime as f32 / 256.0 };
    let (s, chert) = (chert_share(u.chert), chert_rgb(u.chert));
    std::array::from_fn(|k| (1.0 - lime) * col.quartzite[k] + lime * ((1.0 - s) * LIME[k] + s * chert[k]))
}

/// Mean over a column, weighted by thickness.
fn mean<const N: usize>(col: &Column, f: impl Fn(&Unit) -> [f32; N]) -> [f32; N] {
    let total: i32 = col.units.iter().map(|u| u.feet).sum();
    let mut s = [0.0; N];
    for u in col.units {
        let v = f(u);
        (0..N).for_each(|k| s[k] += v[k] * u.feet as f32 / total as f32);
    }
    s
}

/// Mean colour of the column, for views that no longer resolve the units.
pub fn column_rgb(col: &Column) -> [f32; 3] {
    mean(col, |u| unit_rgb(col, u))
}

/// Limestone share of the rock, and share of the column hidden under blocks.
pub fn lime_and_cover(col: &Column) -> [f32; 2] {
    mean(col, |u| [u.lime as f32 / 256.0, u.covered as u8 as f32])
}

/// Joints stand on the beds and stop at them: one set down the dip, one along strike.
const fn joints(s: Range, dip: f32, az: f32) -> [Option<JointSet>; 2] {
    let open = range(0.001, 0.005, 0.03);
    [
        Some(JointSet { spacing: s, dip_az: (az + 90.0) % 360.0, dip: 90.0, open }),
        Some(JointSet { spacing: range(1.5 * s.lo, 1.5 * s.mid, 1.5 * s.hi), dip_az: (az + 180.0) % 360.0, dip: 90.0 - dip, open }),
    ]
}

/// Long axis of a fallen block: 1.37 (middle axis over joint spacing) / 0.63 (middle over long).
const fn block(s: Range) -> Range {
    range(2.17 * s.lo, 2.17 * s.mid, 2.17 * s.hi)
}

/// Light brown to red brown: mean of the chart's light brown 5YR 5/6 and `rock_quartzite_red`.
const RED_BROWN: [f32; 3] = [0.340, 0.143, 0.073];
const QUARTZITE_FRESH: [f32; 3] = [0.377, 0.330, 0.281];
const SHARE: Shares = Shares { fresh: 0.05, stained: 0.10, varnish: 0.06, lichen_dark: 0.15, lichen_green: 0.02 };

const fn formation(name: &'static str, class: u8, beds: Range, dip: (f32, f32), spacing: Range, fresh: [f32; 3], weathered: [f32; 3]) -> Formation {
    Formation {
        name,
        class,
        beds: Some(beds),
        bed_dip: Some(dip),
        joints: joints(spacing, dip.0, dip.1),
        block: block(spacing),
        block_ratio: [0.63, 0.31],
        block_round: 0.12,
        fresh,
        weathered,
        stained: RED_BROWN,
        share: SHARE,
        clasts: None,
        rough: range(0.003, 0.008, 0.020),
    }
}

const OQUIRRH_JOINTS: Range = range(0.12, 0.40, 1.0);

/// In the order of [`COLUMNS`]. `beds` weighs each bed by its height, as a line down a cliff
/// does; `weathered` is the mean of the column. Both are held to the column by the tests.
pub const FORMATIONS: [Formation; 5] = [
    formation("Kessler Canyon Formation", 2, range(0.19, 0.52, 0.98), (30.0, 20.0), OQUIRRH_JOINTS, QUARTZITE_FRESH, [0.338, 0.274, 0.221]),
    formation("Bingham Mine Formation", 2, range(0.23, 0.50, 0.98), (33.0, 310.0), OQUIRRH_JOINTS, QUARTZITE_FRESH, [0.334, 0.273, 0.222]),
    formation("Butterfield Peaks Formation", 2, range(0.21, 0.39, 0.91), (32.0, 310.0), OQUIRRH_JOINTS, QUARTZITE_FRESH, [0.315, 0.262, 0.216]),
    formation("Bridal Veil Limestone", 3, range(0.19, 0.30, 0.44), (1.5, 90.0), range(0.19, 0.30, 0.44), [0.129, 0.119, 0.105], [0.269, 0.241, 0.209]),
    formation("Weber Quartzite", 2, range(0.23, 0.38, 0.57), (56.0, 337.0), range(0.05, 0.15, 0.5), QUARTZITE_FRESH, [0.349, 0.294, 0.236]),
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
    fn beds(col: &Column, seed: u32) -> Vec<Bed> {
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

    /// Bed thickness (m) at 20,000 heights over 1,000 seeds, and which rock it is.
    fn sample(col: &Column) -> Vec<(f32, bool)> {
        let total = column_thick(col);
        (0..20_000u32)
            .map(|s| {
                let z = (pcg3d([s, 5, 9])[0] % total as u32) as i32;
                let b = bed_at(col, z, s % 1000);
                (b.thick as f32 * UNIT, b.lime)
            })
            .collect()
    }

    fn percentiles(mut t: Vec<f32>) -> [f32; 3] {
        t.sort_by(f32::total_cmp);
        [0.1, 0.5, 0.9].map(|q| t[(q * (t.len() - 1) as f32) as usize])
    }

    #[test]
    fn rows_are_sound() {
        for f in FORMATIONS {
            f.check().unwrap();
        }
    }

    /// USGS Professional Papers 629-A and 201: totals printed under the measured sections.
    #[test]
    fn columns_have_the_measured_thickness() {
        for (col, feet) in COLUMNS.iter().zip([1_033, 2_985, 9_072, 1_436, 810]) {
            assert_eq!(col.units.iter().map(|u| u.feet).sum::<i32>(), feet);
            assert!((column_thick(col) as f32 * UNIT / (feet as f32 * 0.3048) - 1.0).abs() < 0.001);
        }
    }

    #[test]
    fn any_height_of_a_bed_finds_the_same_bed() {
        for col in &COLUMNS {
            for seed in 0..20 {
                for b in beds(col, seed) {
                    for z in [b.base + b.thick / 2, b.base + b.thick - 1] {
                        assert_eq!(bed_at(col, z, seed), b);
                    }
                    assert!(b.package[0] <= b.base && b.base + b.thick <= b.package[1]);
                }
            }
        }
        for z in [-1, -30_000, 900_000] {
            let b = bed_at(&BUTTERFIELD_PEAKS, z, 7);
            assert!(b.base <= z && z < b.base + b.thick);
        }
    }

    /// Paper 629-A: limestone "thin to medium bedded, ranging from less than 1 foot to 3 feet";
    /// quartzite "medium bedded to massive", so mostly over 1 foot, some over 3.
    #[test]
    fn beds_are_as_thick_as_described() {
        for col in &COLUMNS[..4] {
            let t = sample(col);
            let lime = percentiles(t.iter().filter(|x| x.1).map(|x| x.0).collect());
            assert!(lime[0] < 0.305 && (0.15..0.6).contains(&lime[1]) && lime[2] < 0.914, "limestone {lime:?}");
        }
        for col in &COLUMNS[..3] {
            let t = sample(col);
            let q = percentiles(t.iter().filter(|x| !x.1).map(|x| x.0).collect());
            assert!(q[0] > 0.305 && (0.305..0.914).contains(&q[1]) && q[2] > 0.914, "quartzite {q:?}");
        }
    }

    #[test]
    fn rows_have_the_columns_beds() {
        for (col, f) in COLUMNS.iter().zip(FORMATIONS) {
            let got = percentiles(sample(col).iter().map(|x| x.0).collect());
            println!("{} beds {got:.2?} rgb {:.3?} lime, cover {:.3?}", f.name, column_rgb(col), lime_and_cover(col));
            let r = f.beds.unwrap();
            for (a, b) in got.iter().zip([r.lo, r.mid, r.hi]) {
                assert!((a / b - 1.0).abs() < 0.10, "{}: {got:?} against {r:?}", f.name);
            }
        }
    }

    /// "Predominantly" quartzite in both formations; the base is limestone; in the Weber "hardly
    /// more than half" is quartzite, the rest limestone and calcareous sandstone.
    #[test]
    fn limestone_share_is_as_described() {
        let s = COLUMNS.map(|c| lime_and_cover(&c)[0]);
        assert!(s[0] < 0.5 && s[1] < 0.5 && s[3] > 0.9 && (0.15..0.5).contains(&s[4]), "{s:?}");
    }

    /// Rule 4: the mean of many near points is the far colour, for the share of limestone too.
    #[test]
    fn far_is_the_mean_of_near() {
        for (col, f) in COLUMNS.iter().zip(FORMATIONS) {
            let total = column_thick(col);
            let (mut sum, mut lime, n) = ([0.0f64; 3], 0.0f64, 1_000_000u32);
            for s in 0..n {
                let h = pcg3d([s, 77, 3]);
                let p = [(h[0] >> 8) as i32 - (1 << 23), (h[1] >> 8) as i32 - (1 << 23), (h[2] % total as u32) as i32];
                let c = face_rgb(col, p, s % 1000);
                (0..3).for_each(|k| sum[k] += c[k] as f64);
                lime += bed_at(col, p[2], s % 1000).lime as u32 as f64;
            }
            let near = sum.map(|x| (x / n as f64) as f32);
            close(f.name, near, column_rgb(col), 0.03);
            close(f.name, f.weathered, column_rgb(col), 0.03);
            assert!((lime / n as f64 - lime_and_cover(col)[0] as f64).abs() < 0.02, "{}", f.name);
        }
    }

    /// The nodules of the cherty limestones are up to 6 inches thick (629-A, unit 36), and half of
    /// the 50 ft bed in the Weber is chert.
    #[test]
    fn chert_is_as_described() {
        let thick = 2.0 * lens(Chert::Nodules)[2][1] * CELL[2] as f32 * UNIT;
        assert!((0.05..=0.153).contains(&thick), "{thick}");
        assert!((0.42..0.55).contains(&chert_share(Chert::Half)), "{}", chert_share(Chert::Half));
    }
}
