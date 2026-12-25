//! Lake Bonneville shorelines at the foot of the Wasatch: step profile, gravel, pebbles.
//!
//! Numbers and sources: `docs/research/rocks/bonneville.md`. Heights are ellipsoidal metres
//! (WGS84, as the terrain pages); the sources give NAVD88, see [`ELLIPSOID_MINUS_NAVD88_M`].
//!
//! The lidar already holds the benches. [`Step::height`] is only for ground without lidar and
//! for checks: inside the lidar pages take the slope from the terrain and use [`shore_at`]
//! for the material alone, or every bench is there twice.
//!
//! What exists, how many and which kind is drawn from integer hashes. Lengths and angles are f64.

/// Ellipsoidal minus NAVD88 height at the foot of Mount Olympus: GEOID12B -16.45 m and NAD83(2011)
/// to ITRF2014 at 2020.0 -0.70 m (EPSG:6319 to 7912). -17.8 m in mid valley, -17.9 at the lake.
pub const ELLIPSOID_MINUS_NAVD88_M: f64 = -17.1;

/// Length of shore that shares one [`Step`] (m); heights blend from cell to cell.
pub const SHORE_CELL_M: f64 = 250.0;

fn mix64(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Hash of an integer address.
fn h(seed: u64, salt: u64, a: i64, b: i64) -> u64 {
    let g = 0x9e37_79b9_7f4a_7c15u64;
    mix64(mix64(mix64(seed ^ salt.wrapping_mul(g)).wrapping_add(a as u64).wrapping_mul(g)).wrapping_add(b as u64).wrapping_add(g))
}

fn unit(x: u64) -> f64 {
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// Index drawn from integer weights.
fn pick(x: u64, w: &[u16]) -> usize {
    let mut r = x % w.iter().map(|&v| u64::from(v)).sum::<u64>();
    for (i, &v) in w.iter().enumerate() {
        if r < u64::from(v) {
            return i;
        }
        r -= u64::from(v);
    }
    unreachable!("r is below the sum")
}

/// Value at quantile `u` of a distribution given at its 5, 16, 25, 50, 75, 84 and 95 percent points.
fn quantile(u: f64, q: &[f64; 7]) -> f64 {
    const P: [f64; 7] = [0.05, 0.16, 0.25, 0.50, 0.75, 0.84, 0.95];
    let u = u.clamp(P[0], P[6]);
    let i = P[1..6].iter().take_while(|&&p| p <= u).count();
    q[i] + (q[i + 1] - q[i]) * (u - P[i]) / (P[i + 1] - P[i])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Bonneville,
    Provo,
    Stansbury,
    Gilbert,
}

pub const LEVELS: [Level; 4] = [Level::Bonneville, Level::Provo, Level::Stansbury, Level::Gilbert];

impl Level {
    /// Back edge of the bench, NAVD88 metres, lowest and highest. The first three in the Sugar
    /// House quadrangle (UGS M-285DM, table 1), Gilbert for the basin (UGS MP 14-3).
    pub const fn navd88(self) -> [f64; 2] {
        match self {
            Level::Bonneville => [1573.0, 1595.0],
            Level::Provo => [1466.0, 1478.0],
            Level::Stansbury => [1365.0, 1372.0],
            Level::Gilbert => [1295.0, 1297.0],
        }
    }

    /// Bench width quantiles (m). Bonneville: lidar at the foot of Olympus; Provo: the same on
    /// built ground, so rougher; the lower two are estimates.
    const fn width_q(self) -> [f64; 7] {
        match self {
            Level::Bonneville => [11.0, 31.4, 53.5, 100.0, 172.5, 228.4, 253.0],
            Level::Provo => [22.0, 27.9, 33.0, 55.5, 103.5, 152.6, 347.3],
            Level::Stansbury => [20.0, 30.0, 40.0, 70.0, 120.0, 150.0, 200.0],
            Level::Gilbert => [10.0, 15.0, 20.0, 35.0, 60.0, 75.0, 100.0],
        }
    }

    /// Mean slope of the bench from back edge to outer edge (degrees), same sources.
    const fn tread_q(self) -> [f64; 7] {
        match self {
            Level::Bonneville => [3.2, 4.9, 5.5, 7.9, 9.9, 12.0, 15.0],
            Level::Provo => [0.7, 1.4, 3.0, 3.7, 6.2, 8.9, 14.9],
            Level::Stansbury => [0.5, 0.8, 1.0, 1.5, 2.2, 2.6, 3.5],
            Level::Gilbert => [0.2, 0.3, 0.4, 0.6, 1.0, 1.2, 1.6],
        }
    }

    /// Largest fall across a bench (m); the 95 percent point at Bonneville.
    const fn max_drop(self) -> f64 {
        match self {
            Level::Bonneville => 32.1,
            Level::Provo => 20.0,
            Level::Stansbury => 5.0,
            Level::Gilbert => 1.5,
        }
    }

    /// Height of the scarp cut above the back edge and of the riser below the outer edge (m).
    const fn faces(self) -> [f64; 2] {
        match self {
            Level::Bonneville | Level::Provo => [15.0, 15.0],
            Level::Stansbury => [3.0, 3.0],
            Level::Gilbert => [1.0, 1.0],
        }
    }
}

/// One bench across the slope. `x` is metres lakeward of the back edge (the notch).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step {
    pub level: Level,
    /// Ellipsoidal height of the back edge (m).
    pub notch: f64,
    pub width: f64,
    /// Degrees.
    pub tread: f64,
    pub scarp: f64,
    pub riser: f64,
}

/// The bench of `level` at shore cell `cell`, on a front that slopes `front` degrees.
pub fn step(level: Level, cell: i64, seed: u64, front: f64) -> Step {
    let l = level as i64;
    let u = |salt| unit(h(seed, salt, cell, l));
    let [lo, hi] = level.navd88();
    let width = quantile(u(2), &level.width_q());
    let tread = quantile(u(3), &level.tread_q()).to_radians().tan().min(level.max_drop() / width).atan().to_degrees();
    // scarp and riser as shares of the front's own slope (lidar, fronts steeper than 25 degrees)
    let share = |salt, q| (front * quantile(u(salt), q)).clamp(tread + 1.0, 38.0);
    Step {
        level,
        notch: lo + (hi - lo) * u(1) + ELLIPSOID_MINUS_NAVD88_M,
        width,
        tread,
        scarp: share(4, &[0.6, 0.7, 0.8, 0.95, 1.1, 1.15, 1.2]),
        riser: share(5, &[0.3, 0.45, 0.55, 0.8, 1.0, 1.05, 1.15]),
    }
}

/// Back edge height at a distance `s` metres along the shore: linear between cell middles.
pub fn notch_along(level: Level, s: f64, seed: u64) -> f64 {
    let t = s / SHORE_CELL_M - 0.5;
    let c = t.floor();
    let at = |k: i64| step(level, k, seed, 28.0).notch;
    at(c as i64) + (at(c as i64 + 1) - at(c as i64)) * (t - c)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Hillside above or between the benches.
    Slope,
    /// Wave-cut face above the back edge.
    Scarp,
    Tread,
    /// Steep face of lake gravel below the outer edge.
    Riser,
}

impl Step {
    /// Knots (x, tangent of the fall) of a slope that is linear in between.
    fn knots(&self, front: f64) -> [(f64, f64); 8] {
        let [s, t, r, f] = [self.scarp, self.tread, self.riser, front].map(|d| d.to_radians().tan());
        let [up, down] = self.level.faces();
        let b = (0.15 * self.width).min(8.0); // half the round of the notch and of the brow
        let (a, e) = (-(b + up / s), self.width + b + down / r);
        [(a - b, f), (a, s), (-b, s), (b, t), (self.width - b, t), (self.width + b, r), (e, r), (e + b, f)]
    }

    /// Ellipsoidal height at `x`, on a front that slopes `front` degrees.
    pub fn height(&self, x: f64, front: f64) -> f64 {
        let k = self.knots(front);
        // fall from the first knot to `x`
        let fall = |x: f64| {
            if x <= k[0].0 {
                return (x - k[0].0) * k[0].1;
            }
            let mut sum = 0.0;
            for w in k.windows(2) {
                let ((x0, s0), (x1, s1)) = (w[0], w[1]);
                if x <= x1 {
                    let d = x - x0;
                    return sum + d * (s0 + 0.5 * (s1 - s0) * d / (x1 - x0));
                }
                sum += 0.5 * (s0 + s1) * (x1 - x0);
            }
            sum + (x - k[7].0) * k[7].1
        };
        self.notch - (fall(x) - fall(0.0))
    }

    /// Slope at `x` (degrees, falling lakeward).
    pub fn slope(&self, x: f64, front: f64) -> f64 {
        let k = self.knots(front);
        let i = k.iter().take_while(|p| p.0 <= x).count();
        let t = match i {
            0 => k[0].1,
            8 => k[7].1,
            _ => k[i - 1].1 + (k[i].1 - k[i - 1].1) * (x - k[i - 1].0) / (k[i].0 - k[i - 1].0),
        };
        t.atan().to_degrees()
    }

    pub fn part(&self, x: f64, front: f64) -> Part {
        let k = self.knots(front);
        if x < k[0].0 || x > k[7].0 {
            Part::Slope
        } else if x < 0.0 {
            Part::Scarp
        } else if x <= self.width {
            Part::Tread
        } else {
            Part::Riser
        }
    }

    /// The `x` at which the step has height `z` (the profile always falls).
    pub fn x_at(&self, z: f64, front: f64) -> f64 {
        let (mut a, mut b) = (-4000.0, 4000.0);
        for _ in 0..60 {
            let m = 0.5 * (a + b);
            if self.height(m, front) > z { a = m } else { b = m }
        }
        0.5 * (a + b)
    }
}

/// Where the gravel came from: it sets the rock kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Quartzite spurs of Mount Olympus.
    OlympusFront,
    BigCottonwood,
    Parleys,
}

/// Rock kinds, their ids in `stw_geology::LITHOLOGY`, reflectance (linear Rec.709, dry,
/// `docs/research/measured-optics.md`).
pub const ROCKS: [(&str, u8, [f64; 3]); 6] = [
    ("quartzite, white to tan", 2, [0.377, 0.330, 0.281]),
    ("quartzite, pink to purple", 2, [0.356, 0.280, 0.244]),
    ("red sandstone", 2, [0.306, 0.133, 0.085]),
    ("quartz monzonite", 5, [0.236, 0.225, 0.202]),
    ("limestone", 3, [0.268, 0.246, 0.217]),
    ("shale and argillite", 4, [0.103, 0.105, 0.103]),
];

impl Source {
    /// Shares of [`ROCKS`] in thousandths (estimates; the order of the kinds is reported).
    pub const fn rocks(self) -> [u16; 6] {
        match self {
            Source::OlympusFront => [600, 250, 40, 0, 60, 50],
            Source::BigCottonwood => [550, 190, 20, 170, 20, 50],
            Source::Parleys => [120, 30, 430, 0, 350, 70],
        }
    }

    /// Mean dry reflectance of the clasts.
    pub fn mean(self) -> [f64; 3] {
        let w = self.rocks();
        std::array::from_fn(|c| (0..6).map(|i| f64::from(w[i]) * ROCKS[i].2[c]).sum::<f64>() / 1000.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facies {
    Beach,
    Bar,
    Delta,
}

/// Lower edge (mm) of the coarsest class of [`GRADES`]; each next class is half as large.
pub const TOP_CLASS_MM: f64 = 512.0;

/// Weight shares in tenths of a percent, classes 512-1024 mm down to 1-2 mm: screen analyses of
/// lake gravel in southern Utah Valley (Bissell 1963, USGS PP 257-B, tables 8 and 10).
/// The first six are table 8 (beach 2, bar 2, delta 2). The rest are seven of the 16 samples of
/// table 10, all without blocks above 1 m; it does not name their setting, so the match here is
/// an estimate.
pub const GRADES: [(Facies, [u16; 10]); 13] = [
    (Facies::Beach, [72, 292, 411, 192, 32, 0, 0, 0, 0, 0]),
    (Facies::Beach, [0, 55, 314, 460, 113, 54, 0, 0, 0, 0]),
    (Facies::Bar, [0, 27, 208, 511, 174, 77, 0, 0, 0, 0]),
    (Facies::Bar, [0, 0, 151, 469, 217, 135, 22, 0, 0, 0]),
    (Facies::Delta, [90, 307, 425, 173, 0, 0, 0, 0, 0, 0]),
    (Facies::Delta, [33, 258, 372, 182, 127, 26, 0, 0, 0, 0]),
    (Facies::Delta, [0, 0, 0, 0, 0, 32, 60, 512, 377, 12]),
    (Facies::Delta, [0, 0, 0, 0, 0, 29, 411, 406, 145, 7]),
    (Facies::Delta, [85, 153, 186, 372, 200, 0, 0, 0, 0, 0]),
    (Facies::Bar, [0, 33, 127, 219, 234, 245, 51, 42, 46, 0]),
    (Facies::Bar, [0, 0, 50, 114, 411, 357, 63, 0, 0, 0]),
    (Facies::Beach, [25, 507, 333, 116, 17, 0, 0, 0, 0, 0]),
    (Facies::Bar, [0, 62, 191, 455, 217, 64, 10, 0, 0, 0]),
];

/// Median diameter by weight (mm), log-linear inside its class.
pub fn d50(grade: &[u16; 10]) -> f64 {
    let half = 0.5 * grade.iter().map(|&w| f64::from(w)).sum::<f64>();
    let mut above = 0.0;
    for (i, &w) in grade.iter().enumerate() {
        let w = f64::from(w);
        if above + w >= half {
            return TOP_CLASS_MM * (1.0 - (half - above) / w - i as f64).exp2();
        }
        above += w;
    }
    unreachable!("the weights reach half their sum")
}

/// The analysed sample that stands for a bed: one of its facies, by hash.
pub fn grade_of(facies: Facies, bed: [i64; 2], seed: u64) -> usize {
    let n = GRADES.iter().filter(|g| g.0 == facies).count() as u64;
    let k = h(seed, 20, bed[0], bed[1]) % n;
    GRADES.iter().enumerate().filter(|(_, g)| g.0 == facies).nth(k as usize).expect("k is below n").0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Round {
    Subangular,
    Subrounded,
    Rounded,
    WellRounded,
}

/// A worn clast. Half axes in metres, `a >= b >= c`; `b` is what a screen measures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pebble {
    pub half: [f64; 3],
    pub round: Round,
    /// Index in [`ROCKS`].
    pub rock: usize,
    pub disc: bool,
    /// Exponent of the superellipsoid: 2 an ellipsoid, larger is boxier with tighter corners.
    pub p: f64,
    bump: [f64; 3],
    /// Brightness of this clast; mean 1.
    pub tone: f64,
}

/// The clast that covers point `at` of bed `bed`. By weight, because the share of points that
/// fall on a size is that size's share of the volume.
pub fn pebble(at: [i64; 2], seed: u64, grade: usize, source: Source) -> Pebble {
    let r = |salt| h(seed, salt, at[0], at[1]);
    let u = |salt| unit(r(salt));
    let s = |salt| 2.0 * u(salt) - 1.0;
    let (facies, w) = &GRADES[grade];
    let class = pick(r(30), w) as f64;
    let b = 0.5e-3 * TOP_CLASS_MM * (u(31) - class).exp2();
    // discs 1:3:5 (reported for a bar, 80 percent of the clasts); the other shares are estimates
    let disc = r(32) % 1000 < match facies { Facies::Bar => 800, Facies::Beach => 500, Facies::Delta => 300 };
    let (ba, cb) = if disc { (0.6 + 0.08 * s(33), 0.333 + 0.06 * s(34)) } else { (0.76 + 0.12 * s(33), 0.74 + 0.12 * s(34)) };
    let round = [Round::Subangular, Round::Subrounded, Round::Rounded, Round::WellRounded][pick(r(35), &[80, 440, 400, 80])];
    let [p0, p1] = match round {
        Round::Subangular => [5.6, 6.6],
        Round::Subrounded => [3.9, 4.9],
        Round::Rounded => [2.9, 3.5],
        Round::WellRounded => [2.25, 2.5],
    };
    Pebble {
        half: [b / ba, b, b * cb],
        round,
        rock: pick(r(37), &source.rocks()),
        disc,
        p: p0 + (p1 - p0) * u(36),
        bump: [s(38), s(39), s(40)],
        tone: 1.0 + 0.2 * s(41),
    }
}

impl Pebble {
    /// Distance from the centre to the surface along the unit vector `d` (axes a, b, c).
    pub fn radius(&self, d: [f64; 3]) -> f64 {
        let q: f64 = (0..3).map(|i| (d[i] / self.half[i]).abs().powf(self.p)).sum();
        // one end blunter than the other: no two sides of a real pebble match
        let e: f64 = (0..3).map(|i| self.bump[i] * d[i]).sum();
        q.powf(-1.0 / self.p) * (1.0 + 0.05 * e)
    }

    /// Dry reflectance of the bare clast.
    pub fn colour(&self) -> [f64; 3] {
        ROCKS[self.rock].2.map(|v| v * self.tone)
    }
}

/// Reflectance (linear Rec.709) of the fine earth, dry then moist: NRCS series descriptions of the
/// units the soil survey maps on each bench below Olympus.
/// Henefer (10YR 4/2) and Harkers (3/2) at 30 to 25, moist 10YR 2/2: the Bonneville bench.
pub const SOIL_HARKERS: [[f64; 3]; 2] = [[0.125, 0.087, 0.054], [0.045, 0.028, 0.015]];
/// Bingham gravelly loam and Preston sand, both 10YR 4/2, moist 3/2: the Provo bench.
pub const SOIL_BINGHAM: [[f64; 3]; 2] = [[0.156, 0.110, 0.070], [0.089, 0.059, 0.036]];
pub const SOIL_HILLFIELD: [[f64; 3]; 2] = [[0.267, 0.180, 0.102], [0.173, 0.107, 0.053]]; // 10YR 5/3, 4/3
/// Bingham 2Bk at 0.69 to 1.52 m, what a fresh cut shows: 10YR 6/3, 4/3.
pub const CUT_MATRIX: [[f64; 3]; 2] = [[0.388, 0.278, 0.169], [0.173, 0.107, 0.053]];
/// Moist over dry for bare clasts (estimate).
pub const WET_CLAST: f64 = 0.65;

/// What a point of the ground is covered by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cover {
    Earth,
    /// Debris from the slope above: take size and rock from the clast, the shape from the
    /// angular blocks of `terrain-micro/src/block_shape.rs`.
    Angular(Pebble),
    /// Lake gravel, with [`Pebble::radius`] as its shape.
    Lake(Pebble),
}

/// What lies at the surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mix {
    /// Ground covered by clasts, thousandths.
    pub clasts: u16,
    /// Of the clasts, thousandths that are angular rock from the slope above, not lake gravel.
    pub angular: u16,
    pub facies: Facies,
    pub source: Source,
    pub soil: [[f64; 3]; 2],
}

impl Mix {
    /// Mean reflectance, dry or wet: what the far view must show.
    pub fn mean(&self, wet: bool) -> [f64; 3] {
        let c = f64::from(self.clasts) / 1000.0;
        let (rock, k) = (self.source.mean(), if wet { WET_CLAST } else { 1.0 });
        std::array::from_fn(|i| c * k * rock[i] + (1.0 - c) * self.soil[usize::from(wet)][i])
    }

    /// Reflectance at one point of the ground near by, and what lies there.
    pub fn point(&self, at: [i64; 2], seed: u64, wet: bool) -> ([f64; 3], Cover) {
        if h(seed, 50, at[0], at[1]) % 1000 >= u64::from(self.clasts) {
            return (self.soil[usize::from(wet)], Cover::Earth);
        }
        let p = pebble(at, seed, grade_of(self.facies, [at[0] >> 6, at[1] >> 6], seed), self.source);
        let lies = if h(seed, 51, at[0], at[1]) % 1000 < u64::from(self.angular) { Cover::Angular(p) } else { Cover::Lake(p) };
        (p.colour().map(|v| if wet { v * WET_CLAST } else { v }), lies)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shore {
    /// The shoreline this height belongs to; `None` between them.
    pub level: Option<Level>,
    pub part: Part,
    /// Metres lakeward of the back edge; 0 where `level` is `None`.
    pub x: f64,
    /// Slope of the generated profile (degrees). With lidar take the terrain's own.
    pub slope: f64,
    pub mix: Mix,
}

/// Shoreline, part of the step and ground at ellipsoidal height `z`, shore cell `cell`, on a
/// front that slopes `front` degrees.
pub fn shore_at(z: f64, cell: i64, seed: u64, front: f64, source: Source) -> Shore {
    for level in LEVELS {
        let s = step(level, cell, seed, front);
        let x = s.x_at(z, front);
        let part = s.part(x, front);
        if part != Part::Slope {
            return Shore { level: Some(level), part, x, slope: s.slope(x, front), mix: mix(Some(level), part, x / s.width, source) };
        }
    }
    let [low, high] = [Level::Gilbert.navd88()[0], Level::Bonneville.navd88()[1]].map(|v| v + ELLIPSOID_MINUS_NAVD88_M);
    let mut m = mix(None, Part::Slope, 0.0, source);
    if z > high {
        m.angular = 1000; // never under the lake
    } else if z < low {
        m.clasts = 0;
    }
    Shore { level: None, part: Part::Slope, x: 0.0, slope: front, mix: m }
}

/// Ground of a part of a bench; `t` runs from the back edge (0) to the outer edge (1).
/// Clast cover follows the soil survey: 12 to 35 percent by volume in Henefer and Harkers; on Provo
/// 20 in Bingham and none in Preston sand, 7 by area. Scarp, riser and angular shares are estimates;
/// slope debris covers the back of the benches (M-285DM, Schofield 2004).
pub fn mix(level: Option<Level>, part: Part, t: f64, source: Source) -> Mix {
    let high = !matches!(level, Some(Level::Stansbury | Level::Gilbert));
    let (clasts, angular) = match part {
        Part::Scarp => (400, 900),
        Part::Tread => (if level == Some(Level::Provo) { 70 } else { 250 }, (800.0 * (1.0 - t.clamp(0.0, 1.0))) as u16 + 100),
        Part::Riser => (450, 100),
        Part::Slope => (250, 400),
    };
    let soil = match level {
        Some(Level::Bonneville) => SOIL_HARKERS,
        Some(Level::Provo) | None => SOIL_BINGHAM,
        _ => SOIL_HILLFIELD,
    };
    // the lower two lie in lake silt: a little fine gravel only
    if high { Mix { clasts, angular, facies: Facies::Beach, source, soil } } else { Mix { clasts: clasts / 5, angular: 0, facies: Facies::Bar, source, soil } }
}

/// Lime on the undersides of clasts by depth below the surface (m): share of clasts coated.
/// Depths: Bingham 2Btk and 2Bk; the shares are estimates.
pub fn lime_coat(depth: f64) -> f64 {
    0.7 * ((depth - 0.46) / 0.23).clamp(0.0, 1.0)
}
/// The coat's colour, greyish white (10YR 7/2).
pub const LIME: [f64; 3] = [0.500, 0.408, 0.305];

/// Share of the ground under tufa, `dz` metres above the bench surface at its outer edge.
/// Felton and others 2006: Provo level, 1 m above to 10 m below, on rock; the share is an estimate
/// and low, since no tufa site is reported between Parleys and Little Cottonwood canyons.
pub fn tufa(level: Level, dz: f64, on_rock: bool) -> f64 {
    if level == Level::Provo && on_rock && (-10.0..=1.0).contains(&dz) { 0.05 } else { 0.0 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BedKind {
    Topset,
    Foreset,
}

/// A layer in a cut through a delta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bed {
    pub kind: BedKind,
    pub index: i64,
    /// Degrees, falling lakeward.
    pub dip: f64,
    /// Sand, else gravel of sample `grade` in [`GRADES`].
    pub sand: bool,
    pub grade: usize,
}

/// Mean thickness of a layer (m); single layers run from 0.2 to 1.8 of it (estimate).
pub const BED_M: f64 = 0.25;

/// The layer at `x` metres lakeward and `z` metres below the top of delta `delta`.
/// Gravel topsets cut across foresets that dip up to 25 degrees (USGS OFR 82-845, stop JV-3).
pub fn bed(delta: i64, x: f64, z: f64, seed: u64) -> Bed {
    let u = |salt| unit(h(seed, salt, delta, 0));
    let top = 3.0 + 5.0 * u(60);
    let (kind, dip) = if z < top { (BedKind::Topset, 1.0) } else { (BedKind::Foreset, 15.0 + 10.0 * u(61)) };
    let (sin, cos) = f64::to_radians(dip).sin_cos();
    let v = (z * cos - x * sin) / BED_M;
    let k = kind as i64;
    // the lower face of layer i lies at i + 1 plus up to 0.4 either way
    let face = |i: i64| i as f64 + 0.8 * (unit(h(seed, 62 + k as u64, delta, i)) - 0.5);
    let f = v.floor() as i64;
    let index = if v < face(f) { f - 1 } else if v >= face(f + 1) { f + 1 } else { f };
    let r = h(seed, 64 + k as u64, delta, index);
    let sand = r % 1000 < if kind == BedKind::Topset { 200 } else { 500 };
    Bed { kind, index, dip, sand, grade: grade_of(Facies::Delta, [delta, 2 * index + k], seed) }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: u64 = 0x5731_0b0e;
    const FRONT: f64 = 28.0;

    fn median(mut v: Vec<f64>) -> f64 {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    }
    fn near(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol * b.abs()
    }

    #[test]
    fn benches_hold_the_lidar() {
        let s: Vec<Step> = (0..4000).map(|c| step(Level::Bonneville, c, SEED, FRONT)).collect();
        let w = median(s.iter().map(|s| s.width).collect());
        assert!(near(w, 100.0, 0.08), "median width {w}");
        let t = median(s.iter().map(|s| s.tread).collect());
        assert!((6.5..9.0).contains(&t), "median tread {t}");
        let r = median(s.iter().map(|s| s.riser).collect());
        assert!((18.8..25.0).contains(&r), "median riser {r}");
        for s in &s {
            assert!((1555.9..=1577.9).contains(&s.notch), "notch {}", s.notch);
            assert!((11.0..=253.0).contains(&s.width) && s.tread < s.riser && s.tread < s.scarp);
            let drop = s.width * s.tread.to_radians().tan();
            assert!(drop < 32.2, "drop {drop}");
        }
        for l in LEVELS {
            let [lo, hi] = l.navd88();
            for c in 0..1000 {
                let n = step(l, c, SEED, FRONT).notch - ELLIPSOID_MINUS_NAVD88_M;
                assert!((lo - 1e-6..=hi + 1e-6).contains(&n));
            }
        }
    }

    #[test]
    fn profile_falls_without_a_jump_and_inverts() {
        for c in 0..1000 {
            let s = step(LEVELS[(c % 2) as usize], c, SEED, FRONT);
            assert!((s.height(0.0, FRONT) - s.notch).abs() < 1e-9);
            let mut z = s.height(-200.0, FRONT);
            for i in 1..=1000 {
                let x = -200.0 + 0.7 * f64::from(i);
                let n = s.height(x, FRONT);
                assert!(n < z && z - n < 0.7 * 0.8, "cell {c} x {x}: {z} to {n}");
                let g = (z - n) / 0.7;
                let m = s.slope(x - 0.35, FRONT).to_radians().tan();
                assert!((g - m).abs() < 0.03, "slope {g} {m}");
                z = n;
            }
            let x = 0.37 * s.width;
            assert!((s.x_at(s.height(x, FRONT), FRONT) - x).abs() < 1e-6);
        }
        // neighbouring cells agree where they meet
        for k in 1..1000 {
            let e = (f64::from(k) + 0.5) * SHORE_CELL_M;
            assert!((notch_along(Level::Provo, e - 1e-6, SEED) - notch_along(Level::Provo, e + 1e-6, SEED)).abs() < 1e-3);
        }
    }

    #[test]
    fn heights_find_their_shoreline() {
        let at = |navd: f64, c| shore_at(navd + ELLIPSOID_MINUS_NAVD88_M, c, SEED, FRONT, Source::OlympusFront);
        for c in 0..1000 {
            assert_eq!(at(1640.0, c).mix.angular, 1000);
            assert_eq!(at(1640.0, c).level, None);
            // Bonneville ends at 1573 - 32 - 15 m less its rounded brow, Provo starts at 1478 + 15 m
            assert_eq!(at(1506.0, c).level, None);
            for l in LEVELS {
                let s = step(l, c, SEED, FRONT);
                let q = shore_at(s.height(0.5 * s.width, FRONT), c, SEED, FRONT, Source::OlympusFront);
                assert_eq!((q.level, q.part), (Some(l), Part::Tread));
            }
        }
    }

    #[test]
    fn gravel_keeps_its_screen_analyses() {
        for (i, (f, g)) in GRADES.iter().enumerate() {
            let sum: u16 = g.iter().sum();
            assert!((990..=1000).contains(&sum), "sample {i}: {sum}");
            let v: Vec<f64> = (0..8000).map(|k| 2000.0 * pebble([k, 7], SEED, i, Source::OlympusFront).half[1]).collect();
            let m = median(v);
            assert!(near(m, d50(g), 0.08), "sample {i} {f:?}: {m} mm against {}", d50(g));
        }
        assert!(near(d50(&GRADES[0].1), 204.0, 0.02) && near(d50(&GRADES[1].1), 106.0, 0.02), "by hand from table 8");
    }

    /// Wadell roundness in the plane of a and b: mean radius of the corners over the inscribed one.
    fn wadell(p: &Pebble) -> f64 {
        const N: usize = 720;
        let pt: Vec<[f64; 2]> = (0..N).map(|i| {
            let (s, c) = (i as f64 / N as f64 * std::f64::consts::TAU).sin_cos();
            let r = p.radius([c, s, 0.0]);
            [r * c, r * s]
        }).collect();
        let d = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let k: Vec<f64> = (0..N).map(|i| {
            let (a, b, c) = (pt[(i + N - 3) % N], pt[i], pt[(i + 3) % N]);
            let area = 0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]));
            if area <= 0.0 { 1e9 } else { d(a, b) * d(b, c) * d(c, a) / (4.0 * area) }
        }).collect();
        let inner = p.half[1];
        let c: Vec<f64> = (0..N).filter(|&i| k[i] <= k[(i + N - 1) % N] && k[i] < k[(i + 1) % N] && k[i] < inner).map(|i| k[i]).collect();
        if c.is_empty() { 1.0 } else { c.iter().sum::<f64>() / c.len() as f64 / inner }
    }

    #[test]
    fn pebbles_are_worn_and_flat_as_reported() {
        let (mut discs, mut bar) = (Vec::new(), 0);
        let mut n = [0usize; 4];
        for k in 0..4000 {
            let p = pebble([k, -3], SEED, 2, Source::OlympusFront);
            let r = wadell(&p);
            let [lo, hi] = [[0.25, 0.35], [0.35, 0.49], [0.49, 0.70], [0.70, 1.0]][p.round as usize];
            assert!(r > lo - 0.06 && r < hi + 0.06, "{:?} p {} roundness {r}", p.round, p.p);
            n[p.round as usize] += 1;
            assert!(p.half[0] >= p.half[1] && p.half[1] >= p.half[2]);
            bar += 1;
            if p.disc {
                discs.push(p.half);
            }
        }
        let share = discs.len() as f64 / f64::from(bar);
        assert!((share - 0.8).abs() < 0.03, "discs {share}");
        let mean = |i: usize, j: usize| discs.iter().map(|h| h[i] / h[j]).sum::<f64>() / discs.len() as f64;
        assert!(near(mean(1, 0), 0.6, 0.03) && near(mean(2, 1), 1.0 / 3.0, 0.03), "1:3:5");
        assert!(n[1] + n[2] > 3 * (n[0] + n[3]), "most are subrounded to rounded: {n:?}");
    }

    #[test]
    fn near_ground_has_the_far_colour() {
        for (part, t) in [(Part::Tread, 0.5), (Part::Riser, 0.0), (Part::Scarp, 0.0)] {
            for level in LEVELS {
                for wet in [false, true] {
                    let m = mix(Some(level), part, t, Source::BigCottonwood);
                    let (mut s, mut stones, mut angular) = ([0.0; 3], 0.0, 0.0);
                    let n = 40_000;
                    for k in 0..n {
                        let (c, lies) = m.point([k % 200, k / 200], SEED, wet);
                        stones += f64::from(u8::from(lies != Cover::Earth));
                        angular += f64::from(u8::from(matches!(lies, Cover::Angular(_))));
                        (0..3).for_each(|i| s[i] += c[i] / n as f64);
                    }
                    assert!((1000.0 * stones / n as f64 - f64::from(m.clasts)).abs() < 10.0, "cover");
                    assert!((1000.0 * angular / stones - f64::from(m.angular)).abs() < 40.0, "angular share");
                    let f = m.mean(wet);
                    (0..3).for_each(|i| assert!(near(s[i], f[i], 0.03), "{level:?} {part:?} {wet}: {s:?} {f:?}"));
                }
            }
        }
        for s in [Source::OlympusFront, Source::BigCottonwood, Source::Parleys] {
            assert_eq!(s.rocks().iter().sum::<u16>(), 1000);
        }
    }

    #[test]
    fn delta_layers_dip_and_keep_their_thickness() {
        for d in 0..1000 {
            let deep = bed(d, 0.0, 12.0, SEED);
            assert!(deep.kind == BedKind::Foreset && (15.0..=25.0).contains(&deep.dip));
            assert_eq!(bed(d, 0.0, 1.0, SEED).kind, BedKind::Topset);
            // along the dip the layer stays the same
            let far = bed(d, 20.0, 12.0 + 20.0 * deep.dip.to_radians().tan(), SEED);
            assert_eq!((deep.index, deep.grade), (far.index, far.grade));
        }
        let ids: Vec<i64> = (0..40_000).map(|i| bed(5, 0.0, 10.0 + 0.005 * f64::from(i), SEED).index).collect();
        assert!(ids.windows(2).all(|w| w[1] - w[0] == 0 || w[1] - w[0] == 1), "layers in order");
        let t = 200.0 * bed(5, 0.0, 12.0, SEED).dip.to_radians().cos() / (ids[39_999] - ids[0]) as f64;
        assert!(near(t, BED_M, 0.03), "mean thickness {t}");
    }

    #[test]
    fn same_address_same_result() {
        for k in 0..1000 {
            assert_eq!(pebble([k, 1], SEED, 1, Source::Parleys), pebble([k, 1], SEED, 1, Source::Parleys));
            assert_eq!(step(Level::Provo, k, SEED, FRONT), step(Level::Provo, k, SEED, FRONT));
        }
        assert_ne!(step(Level::Provo, 1, SEED, FRONT), step(Level::Provo, 1, SEED + 1, FRONT));
    }

    #[test]
    fn tufa_and_lime_keep_their_depths() {
        assert_eq!((tufa(Level::Bonneville, 0.0, true), tufa(Level::Provo, 0.0, false), tufa(Level::Provo, 2.0, true)), (0.0, 0.0, 0.0));
        assert!(tufa(Level::Provo, -5.0, true) > 0.0);
        assert!(lime_coat(0.3) == 0.0 && lime_coat(1.0) > 0.5);
    }
}
