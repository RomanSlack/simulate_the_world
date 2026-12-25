#[path = "../formation.rs"]
mod formation;
use formation::*;

// Big Cottonwood Formation: ribs of quartzite and recesses of argillite along strike.
// Numbers, sources and what is only an estimate: docs/research/rocks/big-cottonwood.md.
//
// `strata_at` names the rock at a height along the bed normal, in three steps:
//   package  tens to hundreds of metres: what the 1:24,000 map separates (Zbcq, Zbcs)
//   run      decimetres to metres: argillite partings in quartzite, quartzite ribs in argillite
//   bed      centimetres to 2 m (`bed_at`), and the laminae of the black argillite (`light_lamina`)
// All integers (millimetres), so every machine names the same rock.

/// The quartzite: what stands out.
pub const FORMATION: Formation = Formation {
    name: "Big Cottonwood Formation, quartzite",
    class: 2,
    beds: Some(range(0.23, 0.45, 1.2)),
    bed_dip: Some(BED_DIP),
    joints: JOINTS_QUARTZITE,
    block: range(0.25, 0.7, 2.2),
    block_ratio: [0.75, 0.5],
    block_round: 0.15,
    fresh: [0.459, 0.388, 0.311],
    weathered: [0.377, 0.330, 0.281],
    stained: [0.342, 0.232, 0.183],
    share: Shares { fresh: 0.05, stained: 0.25, varnish: 0.06, lichen_dark: 0.10, lichen_green: 0.05 },
    clasts: None,
    rough: range(0.004, 0.012, 0.04),
};

/// The argillite, shale and siltstone: what recedes.
pub const FORMATION_ARGILLITE: Formation = Formation {
    name: "Big Cottonwood Formation, argillite",
    class: 4,
    beds: Some(range(0.023, 0.045, 0.11)),
    bed_dip: Some(BED_DIP),
    joints: JOINTS_ARGILLITE,
    block: range(0.04, 0.15, 0.5),
    block_ratio: [0.7, 0.25],
    block_round: 0.15,
    fresh: [0.103, 0.105, 0.103],
    weathered: [0.139, 0.128, 0.115],
    stained: [0.174, 0.134, 0.105],
    share: Shares { fresh: 0.15, stained: 0.15, varnish: 0.05, lichen_dark: 0.05, lichen_green: 0.02 },
    clasts: None,
    rough: range(0.003, 0.010, 0.03),
};

/// The engine's own bed attitude (`BED_DIP` in lib.rs); the map symbols near Olympus average 49.6 toward 345.5.
const BED_DIP: (f32, f32) = (52.7, 340.1);
/// Joints at right angles to the beds and to each other: down the dip, then along strike.
const JOINTS_QUARTZITE: [Option<JointSet>; 2] = [
    Some(JointSet { spacing: range(0.2, 0.6, 2.5), dip_az: 70.1, dip: 90.0, open: range(0.0005, 0.003, 0.05) }),
    Some(JointSet { spacing: range(0.3, 0.9, 3.5), dip_az: 160.1, dip: 37.3, open: range(0.0005, 0.002, 0.03) }),
];
const JOINTS_ARGILLITE: [Option<JointSet>; 2] = [
    Some(JointSet { spacing: range(0.04, 0.12, 0.4), dip_az: 70.1, dip: 90.0, open: range(0.0002, 0.001, 0.01) }),
    Some(JointSet { spacing: range(0.05, 0.15, 0.5), dip_az: 160.1, dip: 37.3, open: range(0.0002, 0.001, 0.01) }),
];

/// Mean dip and dip azimuth of the beds elsewhere, from the UGS map symbols (UTM 12 east, north in km).
pub const ATTITUDES: [(&str, f32, f32, (f32, f32)); 4] = [
    ("Mount Olympus, summit and south side", 49.6, 345.5, (434.8, 4500.9)),
    ("north side of the canyon mouth", 47.7, 358.4, (435.0, 4499.0)),
    ("lower Big Cottonwood Canyon, toward Storm Mountain", 57.9, 70.6, (437.0, 4497.0)),
    ("ridge toward Broads Fork and Twin Peaks", 33.2, 44.5, (437.0, 4495.0)),
];

/// How far a rock stands out of (above 0) or back from the slope beside a contact: m over the 40 m Gaussian mean.
pub const STAND_OUT: [f32; 2] = [1.7, -1.0];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rock {
    WhiteQuartzite,
    GreenQuartzite,
    PurpleArgillite,
    GreenArgillite,
    BlackArgillite,
}

impl Rock {
    pub fn quartzite(self) -> bool {
        matches!(self, Rock::WhiteQuartzite | Rock::GreenQuartzite)
    }

    /// Weathered face, linear Rec.709.
    pub fn rgb(self) -> [f32; 3] {
        match self {
            Rock::WhiteQuartzite => FORMATION.weathered,
            Rock::GreenQuartzite => [0.300, 0.300, 0.235],
            Rock::PurpleArgillite => [0.178, 0.134, 0.126],
            Rock::GreenArgillite => [0.135, 0.145, 0.115],
            Rock::BlackArgillite => FORMATION_ARGILLITE.fresh,
        }
    }
}

/// A package or a run: rock, and its lower and upper contact (mm along the bed normal, up section).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layer {
    pub rock: Rock,
    pub base: i32,
    pub top: i32,
}

/// A package: quartzite or argillite on the map, its contacts, its hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Package {
    pub quartzite: bool,
    pub base: i32,
    pub top: i32,
    pub key: u32,
}

/// Formation thickness: three super-blocks of nine couplets (4,878 m; mapped estimate 4,880 m).
pub const SUPER: i32 = 1_626_000;
pub const THICKNESS: i32 = 3 * SUPER;
const COUPLETS: usize = 9;
/// Package thickness (mm) at 0, 10, 25, 50, 75, 90 and 100 % of the mapped packages, quartzite then argillite; the
/// last is set so that the 95 % point is the measured one, since the longest are cut by the measuring window.
const PACKAGE: [[i32; 7]; 2] = [[2_000, 12_000, 30_100, 53_200, 107_400, 184_600, 360_000], [2_000, 24_200, 39_900, 83_800, 155_100, 202_800, 423_000]];
const PACKAGE_P: [i32; 7] = [0, 102, 256, 512, 768, 922, 1024];
/// Argillite partings in quartzite (sections 91-13, 91-17) and quartzite ribs in argillite (91-16), mm, as logged.
const PARTINGS: [i32; 12] = [200, 300, 400, 400, 600, 700, 1_000, 1_500, 2_000, 2_600, 3_000, 6_000];
const RIBS: [i32; 7] = [400, 600, 1_200, 1_300, 1_500, 4_100, 7_300];
/// Logged metres per parting (107.8 m, 12) and per rib (57.2 m, 7).
const PARTING_EVERY: i32 = 8_983;
const RIB_EVERY: i32 = 8_171;
/// Green intervals of 1 m between 4 to 6 m of purple.
const GREEN_EVERY: i32 = 6_000;
const GREEN: i32 = 1_000;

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

/// The 18 packages of super-block `block`, base to top, quartzite first. Heights from the formation's base.
/// Bake these once per seed (54 rows); a shader needs only the table and `run_in`.
pub fn packages(block: i32, seed: u32) -> [Package; 2 * COUPLETS] {
    let h: [[u32; 3]; 2 * COUPLETS] = std::array::from_fn(|k| pcg3d([block as u32, k as u32, seed]));
    let raw: [i64; 2 * COUPLETS] = std::array::from_fn(|k| {
        let (t, p) = (PACKAGE[k & 1], (h[k][0] >> 22) as i32);
        let j = (1..6).find(|&j| p < PACKAGE_P[j]).unwrap_or(6);
        (t[j - 1] + (t[j] - t[j - 1]) * (p - PACKAGE_P[j - 1]) / (PACKAGE_P[j] - PACKAGE_P[j - 1])) as i64
    });
    let sum: i64 = raw.iter().sum();
    let at = |k: usize| block * SUPER + (raw[..k].iter().sum::<i64>() * SUPER as i64 / sum) as i32;
    std::array::from_fn(|k| Package { quartzite: k & 1 == 0, base: at(k), top: at(k + 1), key: h[k][1] })
}

/// What the map shows on Mount Olympus, as heights (mm) along the bed normal from the ground at the summit anchor
/// (40.6566, -111.7712): upper contact, quartzite. The Mutual Formation starts above the first.
pub const OLYMPUS: [(i32, bool); 9] = [
    (30_000, true),
    (-230_000, false),
    (-310_000, true),
    (-460_000, false),
    (-490_000, true),
    (-1_250_000, false),
    (-1_350_000, true),
    (-1_500_000, false),
    (-1_580_000, true),
];
/// `dot(n_bed, p - ATTITUDE_ANCHOR)` of that ground point (mm): the anchor's height of 2800 m is 81 m above it.
pub const OLYMPUS_GROUND: i32 = -49_000;

/// The package at `s` mm along the bed normal from the summit ground of Mount Olympus, `None` above the formation.
/// The map gives it down to -1580 m; below that the hashed column goes on.
pub fn package_at(s: i32, seed: u32) -> Option<Package> {
    if s >= OLYMPUS[0].0 {
        return None;
    }
    if let Some(k) = (0..OLYMPUS.len() - 1).find(|&k| s >= OLYMPUS[k + 1].0) {
        let key = pcg3d([k as u32, 0x0b16_c077, seed])[1];
        return Some(Package { quartzite: OLYMPUS[k].1, base: OLYMPUS[k + 1].0, top: OLYMPUS[k].0, key });
    }
    let top = OLYMPUS[OLYMPUS.len() - 1].0;
    let block = (s - top).div_euclid(SUPER);
    let p = packages(block, seed).into_iter().find(|p| s - top < p.top)?;
    Some(Package { base: p.base + top, top: p.top + top, ..p })
}

/// Third of the formation (0 lower, 1 middle, 2 upper) a package's middle lies in.
fn third(p: &Package) -> usize {
    let up = (p.base / 2 + p.top / 2) - OLYMPUS[0].0 + THICKNESS;
    (up.rem_euclid(THICKNESS) / SUPER) as usize
}

/// Rock of a package's quartzite and of its argillite: colours go by thirds of the formation.
fn facies(p: &Package) -> [Rock; 2] {
    let t = third(p);
    let q = if (p.key & 255) < [26, 128, 77][t] { Rock::GreenQuartzite } else { Rock::WhiteQuartzite };
    let a = (p.key >> 8) & 255;
    let a = if a < [230, 51, 128][t] {
        Rock::PurpleArgillite
    } else if a < [230, 102, 230][t] {
        Rock::GreenArgillite
    } else {
        Rock::BlackArgillite
    };
    [q, a]
}

fn cell_of(p: &Package) -> (i32, i32) {
    let t = p.top - p.base;
    let every = if p.quartzite { PARTING_EVERY } else { RIB_EVERY };
    let n = (t + every / 2) / every;
    (n, if n > 0 { t / n } else { t })
}

/// The run at `s` inside its package: at most one parting (or rib) per cell of about 9 m, so no loop.
pub fn run_in(p: &Package, s: i32) -> Layer {
    let [q, a] = facies(p);
    let (host, guest) = if p.quartzite { (q, a) } else { (a, q) };
    let (n, len) = cell_of(p);
    let cut = |k: i32| -> (i32, i32) {
        let h = pcg3d([k as u32, p.key, 0x7a57]);
        let t = if p.quartzite { PARTINGS[(h[0] % 12) as usize] } else { RIBS[(h[0] % 7) as usize] }.min(len * 9 / 10);
        let base = p.base + k * len + (h[1] >> 16) as i32 * (len - t) / 65_536;
        (base, base + t)
    };
    let mut run = Layer { rock: host, base: p.base, top: p.top };
    if n > 0 {
        let k = ((s - p.base) / len).min(n - 1);
        let (b, t) = cut(k);
        if s >= b && s < t {
            return Layer { rock: guest, base: b, top: t };
        }
        if s >= t {
            run.base = t;
            run.top = if k + 1 < n { cut(k + 1).0 } else { p.top };
        } else {
            run.top = b;
            run.base = if k > 0 { cut(k - 1).1 } else { p.base };
        }
    }
    if host == Rock::PurpleArgillite {
        // a green interval in every 6 m of purple; the run is cut to the interval or the purple around it
        let k = (s - p.base) / GREEN_EVERY;
        let g = |k: i32| p.base + k * GREEN_EVERY + (pcg3d([k as u32, p.key, 0x6e])[0] >> 22) as i32 + 1_500;
        let b = g(k);
        if s >= b && s < b + GREEN {
            return Layer { rock: Rock::GreenArgillite, base: b.max(run.base), top: (b + GREEN).min(run.top) };
        }
        run.base = run.base.max(if s >= b { b + GREEN } else if k > 0 { g(k - 1) + GREEN } else { run.base });
        run.top = run.top.min(if s < b { b } else { g(k + 1) });
    }
    run
}

/// Which rock lies `s` mm along the bed normal from the summit ground of Mount Olympus (up section positive),
/// with its contacts. `None` above the formation.
pub fn strata_at(s: i32, seed: u32) -> Option<Layer> {
    package_at(s, seed).map(|p| run_in(&p, s))
}

/// The bed at `s`: contacts (mm). Quartzite splits cells of 2 m, argillite cells of 0.3 m, into a hashed number.
pub fn bed_at(s: i32, quartzite: bool, seed: u32) -> (i32, i32) {
    let (cell, into): (i32, [i32; 8]) = if quartzite { (2_000, [1, 1, 2, 2, 3, 4, 5, 8]) } else { (300, [1, 2, 3, 4, 5, 6, 8, 12]) };
    let k = s.div_euclid(cell);
    let n = into[(pcg3d([k as u32, quartzite as u32, seed])[0] >> 29) as usize];
    let len = cell / n;
    // inner contacts move by up to a quarter of a bed
    let at = |i: i32| match i {
        0 => k * cell,
        i if i == n => (k + 1) * cell,
        i => k * cell + i * len + (pcg3d([k as u32, i as u32, seed ^ 0xbed])[1] >> 16) as i32 * (len / 2) / 65_536 - len / 4,
    };
    let i = (0..n).rev().find(|&i| s >= at(i)).unwrap_or(0);
    (at(i), at(i + 1))
}

/// Laminae of the black argillite: 24 pairs of light sand and dark mud per tidal cycle of 96 mm, thinning upward from
/// 6.4 to 1.6 mm. True in a light lamina. `um` is micrometres along the bed normal.
pub fn light_lamina(um: i64) -> bool {
    let x = um.rem_euclid(96_000);
    // pair k starts at the sum of 6400 - 4800 (i + 0.5) / 24 over i < k
    let start = |k: i64| 6_400 * k - 100 * k * k;
    let k = (0..24).rev().find(|&k| x >= start(k)).unwrap_or(0);
    x - start(k) < (start(k + 1) - start(k)) * 11 / 20
}

/// What a package shows from too far to tell its runs: share of argillite, mean weathered colour. It walks the
/// package's own runs, so call it when baking the table, not per pixel.
pub fn far(p: &Package) -> (f32, [f32; 3]) {
    let (mut arg, mut rgb, mut s) = (0.0, [0.0; 3], p.base);
    let whole = (p.top - p.base) as f32;
    while s < p.top {
        let r = run_in(p, s);
        let w = (r.top - s) as f32 / whole;
        arg += if r.rock.quartzite() { 0.0 } else { w };
        rgb = std::array::from_fn(|k| rgb[k] + w * r.rock.rgb()[k]);
        s = r.top;
    }
    (arg, rgb)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pct(v: &mut [i32], q: f32) -> f32 {
        v.sort_unstable();
        v[((v.len() - 1) as f32 * q) as usize] as f32 / 1000.0
    }

    fn near(what: &str, got: f32, want: f32, tol: f32) {
        println!("{what}: {got:.3}, table {want:.3}");
        assert!((got / want - 1.0).abs() <= tol, "{what}: {got} against {want}");
    }

    #[test]
    fn rows_are_sound() {
        FORMATION.check().unwrap();
        FORMATION_ARGILLITE.check().unwrap();
        // the stripe: quartzite reflects at least twice what argillite does
        let lum = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        let r = lum(FORMATION.mean_rgb()) / lum(FORMATION_ARGILLITE.mean_rgb());
        println!("mean rgb {:?} {:?} ratio {r:.2}", FORMATION.mean_rgb(), FORMATION_ARGILLITE.mean_rgb());
        assert!(r > 2.0 && r < 3.0);
    }

    #[test]
    fn joints_are_square_to_the_beds() {
        let n = |dip: f32, az: f32| {
            let (d, a) = (dip.to_radians(), az.to_radians());
            [d.sin() * a.sin(), d.sin() * a.cos(), d.cos()]
        };
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let bed = n(BED_DIP.0, BED_DIP.1);
        for j in [JOINTS_QUARTZITE, JOINTS_ARGILLITE] {
            let [a, b] = j.map(|j| j.unwrap()).map(|j| n(j.dip, j.dip_az));
            assert!(dot(bed, a).abs() < 1e-3 && dot(bed, b).abs() < 1e-3 && dot(a, b).abs() < 1e-3);
        }
    }

    #[test]
    fn packages_hold_the_map() {
        let mut t = [vec![], vec![]];
        for seed in 0..1500 {
            let mut end = 0;
            for block in 0..3 {
                for p in packages(block, seed) {
                    assert!(p.base == end && p.top > p.base);
                    end = p.top;
                    t[!p.quartzite as usize].push(p.top - p.base);
                }
            }
            assert_eq!(end, THICKNESS);
        }
        for (v, want, name) in [(0, [12.0, 53.2, 184.6], "quartzite"), (1, [24.2, 83.8, 202.8], "argillite")] {
            for (q, w) in [0.1, 0.5, 0.9].into_iter().zip(want) {
                near(&format!("{name} package p{}", q * 100.0), pct(&mut t[v], q), w, 0.15);
            }
        }
    }

    #[test]
    fn runs_hold_the_sections() {
        // per kind of package: length and argillite length, and the guests' and hosts' thicknesses
        let (mut len, mut arg) = ([0i64; 2], [0i64; 2]);
        let mut runs = [vec![], vec![], vec![], vec![]];
        for seed in 0..1000 {
            for p in packages((seed % 3) as i32, seed) {
                let k = !p.quartzite as usize;
                let mut s = p.base;
                let (mut kind, mut thick) = (true, 0);
                while s < p.top {
                    let r = run_in(&p, s);
                    assert!(r.base == s && r.top > s && r.top <= p.top, "{p:?} {s} {r:?}");
                    for x in [s, (s + r.top) / 2, r.top - 1] {
                        assert_eq!(run_in(&p, x), r); // one address, one answer, from anywhere inside
                    }
                    let q = r.rock.quartzite();
                    if s > p.base && q != kind {
                        runs[2 * k + !kind as usize].push(thick);
                        thick = 0;
                    }
                    kind = q;
                    thick += r.top - s;
                    len[k] += (r.top - s) as i64;
                    arg[k] += if q { 0 } else { (r.top - s) as i64 };
                    s = r.top;
                }
            }
        }
        near("argillite share, quartzite package", arg[0] as f32 / len[0] as f32, 18.7 / 107.8, 0.10);
        near("quartzite share, argillite package", 1.0 - arg[1] as f32 / len[1] as f32, 16.4 / 57.2, 0.10);
        near("parting median", pct(&mut runs[1], 0.5), 0.85, 0.30);
        near("rib median", pct(&mut runs[2], 0.5), 1.3, 0.20);
        near("quartzite between partings, median", pct(&mut runs[0], 0.5), 6.9, 0.25);
        near("argillite between ribs, median", pct(&mut runs[3], 0.5), 3.9, 0.60);
    }

    #[test]
    fn beds_hold_the_table() {
        // thinnest and thickest bed the thesis gives: 0.15 to 2 m, 0.02 to 0.30 m
        for (q, f, lo, hi) in [(true, FORMATION, 0.15, 2.0), (false, FORMATION_ARGILLITE, 0.02, 0.30)] {
            let mut t = vec![];
            for seed in 0..1000 {
                let mut s = -30_000;
                while s < 30_000 {
                    let (b, e) = bed_at(s, q, seed);
                    assert!(b == s && e > s, "{s} {b} {e}");
                    assert_eq!(bed_at(e - 1, q, seed), (b, e));
                    t.push(e - b);
                    s = e;
                }
            }
            let w = f.beds.unwrap();
            println!("beds p10 {} p50 {} p90 {} max {}", pct(&mut t, 0.1), pct(&mut t, 0.5), pct(&mut t, 0.9), pct(&mut t, 1.0));
            near("bed p10", pct(&mut t, 0.1), w.lo, 0.10);
            near("bed median", pct(&mut t, 0.5), w.mid, 0.10);
            near("bed p90", pct(&mut t, 0.9), w.hi, 0.10);
            println!("thinner than the source: {:.3}", t.iter().filter(|&&x| (x as f32) < 1000.0 * lo).count() as f32 / t.len() as f32);
            assert!(pct(&mut t, 0.05) >= 0.85 * lo && pct(&mut t, 1.0) <= hi);
        }
    }

    #[test]
    fn olympus_reads_as_mapped() {
        let q = |m: i32| package_at(m * 1000, 7).map(|p| p.quartzite);
        assert_eq!(q(35), None); // Mutual
        assert_eq!([0, -270, -400, -475, -900, -1300, -1400, -1550].map(q), [true, false, true, false, true, false, true, false].map(Some));
        // no gap where the hashed column takes over, and none at a super-block's edge
        for s in [-1_580_000, -1_580_000 - SUPER] {
            assert_eq!(package_at(s - 1, 7).unwrap().top, package_at(s, 7).unwrap().base);
        }
    }

    #[test]
    fn far_matches_near() {
        // the near colour from evenly spaced points through `strata_at`, the far one from the package means
        let mut worst = 0.0f32;
        for seed in 0..1000 {
            let (mut close, mut far_sum) = ([0.0f32; 3], [0.0f32; 3]);
            let n = 4000;
            for i in 0..n {
                let s = -1_580_000 - (SUPER / n) * i - 137;
                let c = strata_at(s, seed).unwrap().rock.rgb();
                close = std::array::from_fn(|k| close[k] + c[k] / n as f32);
            }
            let ps = packages(-1, seed).map(|p| Package { base: p.base - 1_580_000, top: p.top - 1_580_000, ..p });
            for p in ps {
                let f = far(&p).1;
                far_sum = std::array::from_fn(|k| far_sum[k] + f[k] * (p.top - p.base) as f32 / SUPER as f32);
            }
            for k in 0..3 {
                worst = worst.max((far_sum[k] / close[k] - 1.0).abs());
            }
        }
        println!("worst far over near of 1000 columns: {worst:.4}");
        assert!(worst < 0.03);
    }

    #[test]
    fn laminae_thin_upward() {
        let mut changes = vec![];
        let mut light = 0;
        for um in 0..96_000 {
            light += light_lamina(um) as i32;
            if um > 0 && light_lamina(um) != light_lamina(um - 1) {
                changes.push(um);
            }
        }
        assert_eq!(changes.len(), 47); // 24 pairs
        assert!((light as f32 / 96_000.0 - 0.55).abs() < 0.01);
        assert!(changes[1] - changes[0] > 2 * (changes[46] - changes[45]));
    }
}
