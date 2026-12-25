use crate::formation::*;
// The three limestones of the central Wasatch: Deseret, Gardison (the "Madison" of older reports)
// and Maxfield, as a function of height along the bed normal. Sources and the status of every
// number: docs/research/rocks/limestones.md.
//
// A formation is a column of members with measured thicknesses. A member is cut into beds by a
// recursive hashed split of its height, so any height finds its bed in a few steps and beds tile
// the column exactly. Chert and mottles are flattened ellipsoids, one per lattice cell.
// Heights and cells are integers of 2^-8 m (the materials lattice), and every choice of what
// exists comes from integer hashes; only colours, recess and ellipsoid outlines are floats.

/// Feet to 2^-8 m, rounded.
const fn ft(feet: i32) -> i32 {
    ((feet as i64 * 780_288 + 5_000) / 10_000) as i32
}

/// Metres per unit.
const UNIT: f32 = 1.0 / 256.0;

/// What a member does on a mountainside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Habit {
    Cliff,
    Ledges,
    Slope,
}

/// Flattened ellipsoids lying in the bedding, at most one per cell: chert or mottles.
#[derive(Clone, Copy, Debug)]
pub struct Blobs {
    /// Cell along strike, down dip and across the beds (2^-8 m).
    pub cell: [i32; 3],
    /// Half axes over the cell, smallest and largest, at most 0.5.
    pub half: [[f32; 2]; 3],
    /// Cells that hold one, of 256.
    pub present: u32,
    pub rgb: [f32; 3],
}

impl Blobs {
    /// Volume share, which is also the area share on any cut face.
    pub fn share(&self) -> f32 {
        let mean = |r: [f32; 2]| 0.5 * (r[0] + r[1]);
        self.present as f32 / 256.0 * (4.0 / 3.0) * std::f32::consts::PI * self.half.iter().map(|r| mean(*r)).product::<f32>()
    }

    /// Whether the point lies in one.
    fn at(&self, p: [i32; 3], salt: u32) -> bool {
        let c: [i32; 3] = std::array::from_fn(|k| p[k].div_euclid(self.cell[k]));
        let h = pcg3d([c[0] as u32, c[1] as u32, c[2] as u32 ^ salt]);
        if h[0] & 255 >= self.present {
            return false;
        }
        let g = pcg3d([h[0], h[1], h[2] ^ 0x9e37_79b9]);
        let r2: f32 = (0..3)
            .map(|k| {
                let half = self.half[k][0] + (self.half[k][1] - self.half[k][0]) * unit(h[k]);
                // the centre is placed so that the whole ellipsoid stays in its cell
                let centre = half + (1.0 - 2.0 * half) * unit(g[k]);
                let x = (p[k].rem_euclid(self.cell[k]) as f32 + 0.5) / self.cell[k] as f32;
                ((x - centre) / half).powi(2)
            })
            .sum();
        r2 < 1.0
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Member {
    pub name: &'static str,
    /// Thickness and the bed target (2^-8 m); beds come out 0.3 to 2 targets thick.
    pub thick: i32,
    pub bed: i32,
    pub habit: Habit,
    /// Beds that weather back into a groove, of 256.
    pub soft: u32,
    /// Weathered face without chert and mottles (linear Rec.709); beds vary by +- vary.
    pub rgb: [f32; 3],
    pub vary: f32,
    pub chert: Option<Blobs>,
    pub mottle: Option<Blobs>,
}

/// One bed of the column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bed {
    pub member: usize,
    /// Base above the formation's base and thickness (2^-8 m).
    pub base: i32,
    pub thick: i32,
    pub hash: u32,
    pub soft: bool,
    /// How far the bed lies behind the member's face (m).
    pub recess: f32,
    pub tone: f32,
}

/// Mean hue of ten measured grey limestones (`rock_limestone_grey`), luminance 1.
const GREY: [f32; 3] = [1.079, 0.991, 0.873];
/// "Blue-gray" of the reports: neutral, see the table.
const BLUE_GREY: [f32; 3] = [0.98, 1.01, 0.98];
/// Hue of measured buff shale (`rock_shale_brown`), luminance 1.
const BUFF: [f32; 3] = [1.183, 0.969, 0.784];

const fn tint(hue: [f32; 3], y: f32) -> [f32; 3] {
    [hue[0] * y, hue[1] * y, hue[2] * y]
}

// Munsell values of the rock colour chart as luminance.
const N3: f32 = 0.066; // dark grey
const N4: f32 = 0.120; // medium dark grey
const N5: f32 = 0.198; // medium grey, medium bluish grey
const N6: f32 = 0.300; // medium light grey, pale yellowish brown
const N7: f32 = 0.431; // light grey, light bluish grey

/// Nodules and lenses of dark chert that weathers brown, in rows 8 inches apart.
const fn chert(present: u32) -> Option<Blobs> {
    Some(Blobs { cell: [180, 120, 52], half: [[0.38, 0.50], [0.38, 0.50], [0.07, 0.30]], present, rgb: tint(BUFF, 0.10) })
}

/// Large pale lumps at the base of the crinoidal dolomite.
const PALE_CHERT: Option<Blobs> = Some(Blobs { cell: [410, 410, 256], half: [[0.20, 0.38], [0.20, 0.38], [0.15, 0.40]], present: 150, rgb: tint(BUFF, 0.40) });

/// Buff clay mottles between limestone nodules.
const fn buff(present: u32) -> Option<Blobs> {
    Some(Blobs { cell: [16, 16, 6], half: [[0.36, 0.50], [0.36, 0.50], [0.36, 0.50]], present, rgb: tint(BUFF, N6) })
}

/// Light grey patches and "worms" in dark dolomite.
const fn clouds(present: u32) -> Option<Blobs> {
    Some(Blobs { cell: [14, 10, 8], half: [[0.36, 0.50], [0.30, 0.50], [0.30, 0.50]], present, rgb: tint(GREY, N7) })
}

const fn member(name: &'static str, feet: i32, bed_cm: i32, habit: Habit, soft: u32, rgb: [f32; 3]) -> Member {
    Member { name, thick: ft(feet), bed: bed_cm * 256 / 100, habit, soft, rgb, vary: 0.18, chert: None, mottle: None }
}

/// Base first. USGS Professional Paper 201, generalized section and page 25.
pub const DESERET: [Member; 6] = [
    member("black shale", 25, 4, Habit::Slope, 256, tint(GREY, N3)),
    Member { chert: chert(256), ..member("lower cherty limestone", 225, 45, Habit::Cliff, 26, tint(BLUE_GREY, N5)) },
    Member { chert: PALE_CHERT, ..member("crinoidal dolomite, base", 20, 120, Habit::Cliff, 0, tint(GREY, N7)) },
    member("crinoidal dolomite", 80, 120, Habit::Cliff, 0, tint(GREY, N7)),
    Member { chert: chert(256), ..member("upper cherty limestone", 250, 45, Habit::Cliff, 26, tint(BLUE_GREY, N5)) },
    Member { chert: chert(20), ..member("upper light limestone", 300, 50, Habit::Ledges, 64, tint(BLUE_GREY, N6)) },
];

/// Base first. Professional Paper 201, page 24: "beds mostly less than a foot thick".
pub const GARDISON: [Member; 3] = [
    member("dark fossil beds", 50, 18, Habit::Ledges, 38, tint(BLUE_GREY, N4)),
    member("blue-grey limestone", 270, 28, Habit::Cliff, 26, tint(BLUE_GREY, N5)),
    Member { chert: chert(64), ..member("upper limestone", 130, 40, Habit::Cliff, 20, tint(BLUE_GREY, N5)) },
];

/// Base first. Professional Paper 201: lower member east of the Pittsburg mine, middle member
/// west of the Sampson shaft, upper member at its greatest thickness.
pub const MAXFIELD: [Member; 18] = [
    member("thin oolite", 12, 14, Habit::Ledges, 64, tint(GREY, N6)),
    Member { mottle: clouds(90), ..member("banded dark dolomite", 26, 45, Habit::Cliff, 13, tint(BLUE_GREY, N4)) },
    Member { mottle: clouds(128), ..member("flaggy dark dolomite", 23, 9, Habit::Ledges, 38, tint(BLUE_GREY, N4)) },
    Member { mottle: clouds(100), ..member("dark oolite", 18, 40, Habit::Cliff, 13, tint(BLUE_GREY, N4)) },
    Member { mottle: clouds(140), ..member("thick mottled dolomite", 13, 90, Habit::Cliff, 0, tint(BLUE_GREY, N4)) },
    member("soft grey bed", 2, 8, Habit::Slope, 256, tint(GREY, N5)),
    Member { mottle: clouds(100), ..member("dark gritty dolomite", 8, 50, Habit::Cliff, 13, tint(BLUE_GREY, N5)) },
    member("light banded dolomite", 45, 60, Habit::Cliff, 13, tint(GREY, N6)),
    member("white dolomite", 18, 110, Habit::Cliff, 0, tint(GREY, 0.55)),
    Member { mottle: clouds(110), ..member("clouded black dolomite", 25, 80, Habit::Cliff, 13, tint(BLUE_GREY, N4)) },
    Member { mottle: clouds(110), ..member("clouded dark limestone", 113, 70, Habit::Cliff, 20, tint(BLUE_GREY, N4)) },
    Member { mottle: clouds(80), ..member("flags", 8, 5, Habit::Ledges, 64, tint(GREY, N5)) },
    member("olive shale", 9, 3, Habit::Slope, 256, [0.150, 0.146, 0.100]),
    Member { mottle: buff(180), ..member("buff-mottled limestone", 35, 14, Habit::Ledges, 77, tint(BLUE_GREY, N5)) },
    Member { mottle: buff(120), ..member("olive shale with nodules", 40, 4, Habit::Slope, 230, [0.160, 0.154, 0.108]) },
    Member { mottle: buff(200), ..member("flaggy mottled limestone", 40, 9, Habit::Ledges, 51, tint(BLUE_GREY, N5)) },
    member("dark limestone", 10, 35, Habit::Ledges, 26, tint(BLUE_GREY, N4)),
    Member { mottle: clouds(110), ..member("upper dolomite", 100, 60, Habit::Cliff, 20, tint(GREY, N5)) },
];

/// The columns in the order of [`FORMATIONS`].
pub const COLUMNS: [&[Member]; 3] = [&DESERET, &GARDISON, &MAXFIELD];

fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    for round in 0..2 {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        if round == 0 {
            v = v.map(|x| x ^ (x >> 16)); // as procgen-core: none after the last round
        }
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
    let i = ((z - base) as i64 * n as i64 / m.thick as i64) as i32;
    // the division above can land one cell low at a boundary
    let edge = |i: i32| (i as i64 * m.thick as i64 / n as i64) as i32;
    let i = if z - base >= edge(i + 1) { i + 1 } else { i };
    let (mut lo, mut hi) = (base + edge(i), base + edge(i + 1));
    let mut node = 1u32;
    loop {
        let h = pcg3d([id ^ (i as u32) << 16, node, seed]);
        if hi - lo <= m.bed + m.bed * (h[0] & 255) as i32 / 256 {
            let soft = h[1] & 255 < m.soft;
            let thick = hi - lo;
            let t = thick as f32 * UNIT;
            let u = unit(h[1]);
            let recess = if soft { (t * (0.4 + 0.6 * u)).min(0.5) } else { (0.35 * t).min(0.25) * u * u };
            return Bed { member: k, base: lo, thick, hash: h[2], soft, recess, tone: 1.0 + m.vary * (2.0 * unit(h[2]) - 1.0) };
        }
        let cut = lo + ((hi - lo) as i64 * (77 + (h[1] >> 8) % 103) as i64 / 256) as i32;
        (lo, hi, node) = if z < cut { (lo, cut, 2 * node) } else { (cut, hi, 2 * node + 1) };
    }
}

/// Weathered colour at a point (2^-8 m: along strike, down dip, height over the formation's
/// base), without joints, streaks and lichen, and whether it is chert.
pub fn face_rgb(col: &[Member], p: [i32; 3], seed: u32) -> ([f32; 3], bool) {
    let b = bed_at(col, p[2], seed);
    let m = &col[b.member];
    let salt = seed ^ (b.member as u32) << 24;
    if m.chert.is_some_and(|c| c.at(p, salt ^ 0x5bd1)) {
        return (m.chert.unwrap().rgb, true);
    }
    if m.mottle.is_some_and(|c| c.at(p, salt ^ 0x2f63)) {
        return (m.mottle.unwrap().rgb, false);
    }
    (m.rgb.map(|c| c * b.tone), false)
}

/// Mean colour of a member: what a view shows once the beds are finer than its footprint.
pub fn member_rgb(m: &Member) -> [f32; 3] {
    let c = m.chert.map_or(0.0, |c| c.share());
    let t = m.mottle.map_or(0.0, |c| c.share()) * (1.0 - c);
    std::array::from_fn(|k| (1.0 - c - t) * m.rgb[k] + m.chert.map_or(0.0, |b| c * b.rgb[k]) + m.mottle.map_or(0.0, |b| t * b.rgb[k]))
}

/// Mean colour of the whole column, for views that no longer resolve the members.
pub fn column_rgb(col: &[Member]) -> [f32; 3] {
    let total = column_thick(col) as f32;
    let mut s = [0.0; 3];
    for m in col {
        let c = member_rgb(m);
        for k in 0..3 {
            s[k] += c[k] * m.thick as f32 / total;
        }
    }
    s
}

/// Joints stand on the beds (52 deg toward 338) and stop at them: one set down the dip, one along strike.
const fn joints(lo: f32, mid: f32, hi: f32) -> [Option<JointSet>; 2] {
    let open = range(0.001, 0.005, 0.03);
    [
        Some(JointSet { spacing: range(lo, mid, hi), dip_az: 68.0, dip: 90.0, open }),
        Some(JointSet { spacing: range(1.5 * lo, 1.5 * mid, 1.5 * hi), dip_az: 158.0, dip: 38.0, open }),
    ]
}

const SHARE: Shares = Shares { fresh: 0.03, stained: 0.06, varnish: 0.04, lichen_dark: 0.08, lichen_green: 0.01 };

/// Fallen blocks: long axis 2.5 and middle 1.42 of the joint spacing; middle over long 0.62, short over
/// long 0.31 (Verdian 2021, table 2, recomputed by vt-rock-quartzite).
const BLOCK_RATIO: [f32; 2] = [0.62, 0.31];

/// Most exposed near Mount Olympus first. `beds` weighs each bed by its height, as a line down a
/// cliff does; the test measures it from the column.
pub const FORMATIONS: [Formation; 3] = [
    Formation {
        name: "Deseret Limestone",
        class: 3,
        beds: Some(range(0.29, 0.51, 0.89)),
        bed_dip: Some((52.0, 338.0)),
        joints: joints(0.29, 0.51, 0.89),
        block: range(0.73, 1.27, 2.23),
        block_ratio: BLOCK_RATIO,
        block_round: 0.15,
        fresh: tint(GREY, N4),
        weathered: [0.248, 0.247, 0.234],
        stained: tint(BUFF, N6),
        share: SHARE,
        clasts: None,
        rough: range(0.004, 0.010, 0.025),
    },
    Formation {
        name: "Gardison Limestone",
        class: 3,
        beds: Some(range(0.18, 0.30, 0.49)),
        bed_dip: Some((44.0, 330.0)),
        joints: joints(0.18, 0.30, 0.49),
        block: range(0.45, 0.75, 1.23),
        block_ratio: BLOCK_RATIO,
        block_round: 0.15,
        fresh: tint(BLUE_GREY, 0.09),
        weathered: [0.185, 0.190, 0.184],
        stained: tint(BUFF, N6),
        share: SHARE,
        clasts: None,
        rough: range(0.004, 0.008, 0.020),
    },
    Formation {
        name: "Maxfield Limestone",
        class: 3,
        beds: Some(range(0.06, 0.51, 0.97)),
        bed_dip: Some((36.0, 330.0)),
        joints: joints(0.06, 0.51, 0.97),
        block: range(0.15, 1.27, 2.42),
        block_ratio: BLOCK_RATIO,
        block_round: 0.15,
        fresh: tint(GREY, N4),
        weathered: [0.221, 0.209, 0.187],
        stained: tint(BUFF, N6),
        share: SHARE,
        clasts: None,
        rough: range(0.005, 0.012, 0.030),
    },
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

    /// Professional Paper 201: Deseret 900 ft, Madison 450, Maxfield 165 + 270 (its beds add to 280) + 100.
    #[test]
    fn columns_have_the_measured_thickness() {
        for (col, feet) in COLUMNS.iter().zip([900.0, 450.0, 545.0]) {
            let m = column_thick(col) as f32 * UNIT;
            assert!((m / (feet * 0.3048) - 1.0).abs() < 0.002, "{m} m");
        }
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
        }
        // below the base and above the top the column goes on
        for z in [-1, -30_000, 200_000] {
            let b = bed_at(&DESERET, z, 7);
            assert!(b.base <= z && z < b.base + b.thick);
        }
    }

    /// The rows' bed thickness, weighted by height (what a line down a cliff meets), over 1,000 seeds.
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
            let got = percentiles(t);
            let r = f.beds.unwrap();
            for (a, b) in got.iter().zip([r.lo, r.mid, r.hi]) {
                assert!((a / b - 1.0).abs() < 0.10, "{}: {got:?} against {r:?}", f.name);
            }
        }
    }

    /// "Mostly less than a foot thick" (Professional Paper 201 on the Madison).
    #[test]
    fn gardison_beds_are_mostly_under_a_foot() {
        let all: Vec<Bed> = (0..1000).flat_map(|s| beds(&GARDISON, s)).collect();
        let thin = all.iter().filter(|b| b.thick < ft(1)).count() as f32 / all.len() as f32;
        assert!((0.6..0.95).contains(&thin), "{thin}");
    }

    /// Chert up to 30% in its richest beds, about 20% in others, and flat: 1 to 5 inches thick.
    #[test]
    fn chert_is_as_measured() {
        let c = DESERET[1].chert.unwrap();
        assert!((0.08..0.30).contains(&c.share()), "{}", c.share());
        let inch = |k: usize, j: usize| 2.0 * c.half[k][j] * c.cell[k] as f32 * UNIT / 0.0254;
        assert!(inch(2, 0) >= 1.0 && inch(2, 1) <= 5.0, "{} to {}", inch(2, 0), inch(2, 1));
        assert!(inch(0, 1) <= 48.0);
        assert!(GARDISON[2].chert.unwrap().share() < 0.3 * c.share());
    }

    /// Rule 4: the mean of many near points is the far colour, per member and per column.
    #[test]
    fn far_colour_is_the_mean_of_the_near_one() {
        for (col, f) in COLUMNS.iter().zip(FORMATIONS) {
            let total = column_thick(col);
            let mut sum = vec![([0.0f64; 3], 0.0f64); col.len()];
            for s in 0..1_500_000u32 {
                let h = pcg3d([s, 77, 3]);
                let p = [(h[0] >> 8) as i32 - (1 << 23), (h[1] >> 8) as i32 - (1 << 23), (h[2] % total as u32) as i32];
                let (c, _) = face_rgb(col, p, s % 1000);
                let e = &mut sum[bed_at(col, p[2], s % 1000).member];
                (0..3).for_each(|k| e.0[k] += c[k] as f64);
                e.1 += 1.0;
            }
            let mut all = ([0.0f64; 3], 0.0);
            for (m, (c, n)) in col.iter().zip(&sum) {
                close(m.name, c.map(|x| (x / n) as f32), member_rgb(m), 0.03);
                (0..3).for_each(|k| all.0[k] += c[k]);
                all.1 += n;
            }
            let near = all.0.map(|x| (x / all.1) as f32);
            close(f.name, near, column_rgb(col), 0.03);
            close(f.name, f.weathered, column_rgb(col), 0.03);
        }
    }
}
