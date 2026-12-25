//! Shorelines of Lake Bonneville between 32 m and 0.5 m: worn risers, treads and beach ridges.
//! Measurements, sources and what is estimated: `docs/research/landforms/benches.md`.
//!
//! A shore line is level when it forms, and rebound has bent it since. So a line has a number: its
//! height in the old lake, [`lake_height`], and the same number belongs to the same line all around
//! the basin. The wide benches are in the survey already. What is added here is the part the 32 m
//! means lose, after 14 to 18 thousand years of creep, so nothing here is sharp.
#![allow(clippy::approx_constant, clippy::inconsistent_digit_grouping, clippy::manual_is_multiple_of, clippy::manual_range_contains, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]
use super::site;
use site::{Ground, Relief, Site, hash, unit, zero_mean};

const STREAM: u32 = 16 * 256;
/// Lake height, m, and the share of the Bonneville rebound it got: Gilbert, Stansbury, Provo,
/// Bonneville. The shares below Provo are estimates that meet the mapped heights at Salt Lake City.
const LEVELS: [[f32; 2]; 4] = [[1294.0, 0.1], [1356.0, 0.4], [1445.0, 0.8], [1552.0, 1.0]];
/// Lake height between two neighbouring line numbers, m.
const STEP: f32 = 5.0;
/// A line acts within this many metres of its own height.
const REACH: f32 = 10.0;
/// Spread, m, that does to a line what the 32 m means and their interpolation do (a wave of 64 m
/// keeps 0.64 of its height there).
const SURVEY: f32 = 9.5;
const GATE: u32 = 15;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Place on cube face 4, scaled so the basin lies within about -1.3 to 1.4 both ways.
fn basin(s: &Site) -> [f32; 2] {
    let q = |v: u32| { let t = v as f32 / 4_294_967_296.0;
        if t >= 0.5 { (4.0 * t * t - 1.0) / 3.0 } else { (1.0 - 4.0 * (1.0 - t) * (1.0 - t)) / 3.0 } };
    [(q(s.i) + 0.920_959_8) / 0.05, (q(s.j) + 0.423_445_3) / 0.035].map(|v| v.clamp(-1.5, 1.5))
}

/// How far the Bonneville shore line has risen since, m: least squares on the contours of Bills,
/// Wambeam and Currey 2002 (1.1 m rms, 3.3 m at worst). Good only where [`weight`] is above zero.
pub fn rebound(s: &Site) -> f32 {
    const C: [[f32; 6]; 6] = [
        [56.992, 9.002, -74.707, -21.303, 22.979, 10.623],
        [-28.439, 3.153, 42.722, 7.946, -21.072, 0.0],
        [-60.935, -43.325, 28.624, 45.658, 0.0, 0.0],
        [41.144, -3.272, -44.070, 0.0, 0.0, 0.0],
        [16.965, 21.725, 0.0, 0.0, 0.0, 0.0],
        [-13.723, 0.0, 0.0, 0.0, 0.0, 0.0],
    ];
    let [a, b] = basin(s);
    C.iter().rev().fold(0.0, |h, r| h * a + r.iter().rev().fold(0.0, |g, c| g * b + c))
}

/// Height of the lake, before any rebound, whose shore was at this place, m.
pub fn lake_height(elev: f32, rebound: f32) -> f32 {
    let r = rebound.clamp(0.0, 75.0);
    let at = |k: usize| LEVELS[k][0] + LEVELS[k][1] * r;
    if elev <= at(0) { return elev - at(0) + LEVELS[0][0]; }
    for k in 0..3 {
        if elev <= at(k + 1) {
            return LEVELS[k][0] + (elev - at(k)) / (at(k + 1) - at(k)) * (LEVELS[k + 1][0] - LEVELS[k][0]);
        }
    }
    elev - at(3) + LEVELS[3][0]
}

/// 0 to 1: the lake stood here, and the ground is neither flat lake bed nor cliff.
pub fn weight(s: &Site) -> f32 {
    if s.face != 4 { return 0.0; }
    let [a, b] = basin(s);
    let r = rebound(s);
    let inside = 1.0 - smooth(0.85, 1.0, (a / 1.4).powi(2) + (b / 1.3).powi(2));
    let z = lake_height(s.elev, r);
    let slope = s.slope();
    inside * smooth(-3.0, 2.0, r) * smooth(1278.0, 1290.0, z) * (1.0 - smooth(1554.0, 1566.0, z))
        * smooth(0.03, 0.08, slope) * (1.0 - smooth(0.55, 0.8, slope)) * (1.0 - smooth(0.1, 0.4, s.rock))
        * smooth(0.3, 1.5, s.above_channel)
}

/// Metres. Each line comes without its broad part, so the mean over a cell is small already: 0.035 m
/// (median) on plain hillsides. Taking a larger mean out with `zero_mean` draws a quilt of 32 m pillows
/// across the lines (seen in hillshades), so use this one and correct the sum of all forms if you must.
/// Costs 9 hashes, 10 exponentials and 6 square roots.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 {
    let slope = s.slope();
    // Lines are seen in 2 to 20 % of the lidar windows and strong there: later fans have buried whole
    // stretches. The patch value must pass this mark, so the ground sets how much is left, not how high.
    let mark = match s.ground { Ground::Alluvium => 0.7, Ground::Playa | Ground::Sand => 0.8, _ => 0.52 };
    // Waves cut little on gentle ground (measured); on steep ground creep has taken most (estimate).
    let waves = 1.5 * smooth(0.045, 0.16, slope) * (1.0 - smooth(0.17, 0.6, slope));
    if waves <= 0.0 { return 0.0; }
    let z = lake_height(s.elev, rebound(s));
    // How well each line is kept along the shore: four corner words, stirred with the line number.
    let (ci, cj) = s.cell(GATE);
    let [u, v] = s.uv(GATE).map(|t| t * t * (3.0 - 2.0 * t));
    let corner = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| hash(seed, s.face, GATE, ci.wrapping_add(a), cj.wrapping_add(b), STREAM));
    let mix = |c: [f32; 4]| (c[0] * (1.0 - u) + c[1] * u) * (1.0 - v) + (c[2] * (1.0 - u) + c[3] * u) * v;
    let patch = smooth(mark, mark + 0.2, mix(corner.map(|q| unit(q[0]))));
    if patch <= 0.0 { return 0.0; }
    let mid = (z / STEP).floor() as i32;
    let mut h = 0.0;
    for k in mid - 2..=mid + 2 {
        let w = hash(seed, 0, 0, k as u32, 0, STREAM + 1);
        let main = LEVELS.iter().find(|l| (l[0] / STEP).floor() as i32 == k);
        let at = main.map_or((k as f32 + 0.15 + 0.7 * unit(w[0])) * STEP, |l| l[0]);
        let far = (z - at) / REACH;
        if far.abs() >= 1.0 { continue; }
        // A few strong lines among many faint ones.
        let strength = if main.is_some() { 2.0 } else { let t = unit(w[1]); 0.5 + 1.5 * t * t };
        let c = corner.map(|q| { let m = (q[1 + k as usize % 3] ^ (k as u32).wrapping_mul(0x9E37_79B9)).wrapping_mul(0x2C1B_3C6D); unit(m ^ m >> 15) });
        let gate = patch * smooth(0.2, 0.55, mix(c));
        // Metres. Creep alone would give 5.5 to 6.3 (2 kappa t); the lidar shows wider, so worn benches.
        let wide = 8.0 + 4.0 * unit(w[2]);
        let t = (z - at) / slope / wide;
        // At 1 the tread is level, above that it falls back towards the hill, as behind a beach ridge.
        let cut = (strength * waves * gate).min(1.5) * wide * slope.min(0.14) / 1.6;
        let ridge = unit(w[3]) * (1.0 - smooth(0.12, 0.3, slope));
        let fade = (1.0 - far * far) * (1.0 - far * far);
        // The line, less what the 32 m means already hold of it: the same line spread by SURVEY more.
        let line = |n: f32| { let t = t * n; n * (-0.5 * t * t).exp() * (ridge - 1.6 * t * n * (1.0 - 0.5 * ridge)) };
        h += cut * fade * (line(1.0) - line(wide / wide.hypot(SURVEY)));
    }
    h
}

/// [`raw`] with the mean of the level-18 cell taken out. Says nothing about stones: gravel shows only in
/// cuts (rock-bonneville).
pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose: 0.0, d50: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: [u32; 4] = [7, 11, 13, 17];

    /// Address of a longitude and latitude, degrees (S2 quadratic projection, face 4).
    fn address(lon: f64, lat: f64) -> (f64, f64) {
        let (lo, la) = (lon.to_radians(), lat.to_radians());
        let (x, y, z) = (la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin());
        let st = |u: f64| if u >= 0.0 { 0.5 * (1.0 + 3.0 * u).sqrt() } else { 1.0 - 0.5 * (1.0 - 3.0 * u).sqrt() };
        (st(z / y) * 4_294_967_296.0, st(-x / y) * 4_294_967_296.0)
    }
    fn olympus(elev: f32, grad: [f32; 2]) -> Site {
        let (i, j) = address(-111.7921, 40.6211);
        Site { i: i as u32, j: j as u32, elev, grad, above_channel: 20.0, ..Site::flat(0.0, 0.0, grad, Ground::LakeBeds) }
    }

    #[test]
    fn heights_match_the_survey() {
        let s = olympus(1582.0, [0.3, 0.0]);
        // Middle of 108 lidar profiles below Olympus (rock-bonneville): 1582 m. Provo 1466 to 1478 m.
        assert!((rebound(&s) - 30.0).abs() < 1.5, "rebound {}", rebound(&s));
        assert!((lake_height(1582.0, rebound(&s)) - 1552.0).abs() < 1.5);
        assert!((lake_height(1472.0, rebound(&s)) - 1445.0).abs() < 6.0);
        assert!(weight(&s) > 0.9);
        assert!(weight(&Site { elev: 1700.0, ..s }) == 0.0 && weight(&Site::flat(0.0, 0.0, [0.3, 0.0], Ground::Till)) == 0.0);
    }

    /// Cell means on hillsides facing 60 ways. The lidar's own cells lie 0.07 m (median) off the
    /// interpolated 32 m means on the two fit tiles, so half of that, 0.035 m, does no harm.
    #[test]
    fn mean_is_small_edges_join_same_bits() {
        let (i, j) = address(-111.7921, 40.6211);
        let (i, j) = ((i as u32) >> 17 << 17, (j as u32) >> 17 << 17);
        let (mut means, mut jump, mut size) = (vec![], 0f32, 0f32);
        for c in 0..240u32 {
            let (g, a) = (0.06 + 0.002 * (c % 80) as f32, c as f32 * 0.105);
            let o = Site { i: i + (c << 14), j: j + (c << 14), ..olympus(1420.0 + 0.6 * c as f32, [g * a.cos(), g * a.sin()]) };
            let mut m = 0.0;
            for b in 0..32 { for a in 0..32 {
                let h = raw(&o.moved(a * 512 + 256, b * 512 + 256), SEED);
                m += h;
                size += h * h;
            } }
            means.push((m / 1024.0).abs());
            for b in 0..16 {
                // Two steps of 2.3 mm across the edge, also where the cells of the gate meet.
                let at = |di: i32, dj: i32| raw(&o.moved(di, dj), SEED);
                jump = jump.max((at(-1, b * 1024) - at(0, b * 1024)).abs()).max((at(b * 1024, -1) - at(b * 1024, 0)).abs());
                assert_eq!(at(b, b).to_bits(), at(b, b).to_bits());
            }
        }
        means.sort_by(f32::total_cmp);
        let size = (size / 240.0 / 1024.0).sqrt();
        println!("cell mean: median {} p90 {}, rms relief {size}, jump {jump}", means[120], means[216]);
        assert!(size > 0.05 && means[120] < 0.035 && jump < 0.002);
    }

    /// Held-out lidar (1 km squares with (E + N) % 3 == 0, never fitted), metres. Line relief is the part
    /// that follows the contours, less what the same sum gives on slanting lines. Margin, set before
    /// looking: a factor of 2 (the four fit tiles differ by more than that among themselves), and no
    /// octave above the lidar's. Ground: lake beds.
    #[test]
    fn relief_against_held_out_lidar() {
        // UTM 12N km, mean slope, height, line relief, octaves from 1 m where the lidar has lines.
        let held: [(&str, f32, f32, f32, [f32; 5]); 3] = [
            ("E 422 N 4462", 0.100, 1516.0, 0.073, [0.021, 0.033, 0.054, 0.080, 0.116]),
            ("E 431 N 4438", 0.145, 1456.0, 0.084, [0.051, 0.085, 0.132, 0.165, 0.276]),
            ("E 431 N 4438", 0.210, 1456.0, 0.098, [0.051, 0.085, 0.132, 0.165, 0.276]),
        ];
        for (name, slope, elev, lines, lidar) in held {
            let mut oc = [0f64; 5];
            for w in 0..60u32 {
                let a = w as f32 * 0.7;
                let o = olympus(elev - 40.0 + 1.3 * w as f32, [slope * a.cos(), slope * a.sin()]);
                let o = Site { i: o.i + (w % 8) * 700_000, j: o.j + (w / 8) * 700_000, metric: [[32.0, 0.0], [0.0, 32.0]], ..o };
                let h: Vec<f32> = (0..64 * 64).map(|c| raw(&o.moved(c % 64 * 512, c / 64 * 512), SEED)).collect();
                for (m, v) in oc.iter_mut().zip(site::stats::octaves(&h, 64)) { *m += f64::from(v * v) / 60.0; }
            }
            // Waves under 64 m only: the 32 m means were taken out of the lidar too.
            let (rms, oc) = (oc.iter().sum::<f64>().sqrt() as f32, oc.map(|v| v.sqrt() as f32));
            println!("{name} slope {slope}: {rms:.3} against {lines}, octaves {oc:.3?} against {lidar:?}");
            assert!((0.5..2.0).contains(&(rms / lines)), "{name}: {rms} against {lines}");
            assert!(oc.iter().zip(lidar).all(|(a, b)| *a <= b), "{name}: {oc:?} above {lidar:?}");
        }
    }

    /// Lays the relief on a coarse surface measured from lidar: `STW_BENCHES_GRID` in, `.out` beside it.
    #[test]
    fn lay_on_grid() {
        let Ok(p) = std::env::var("STW_BENCHES_GRID") else { return };
        let b = std::fs::read(&p).unwrap();
        let f = |k: usize| f64::from_le_bytes(b[k * 8..k * 8 + 8].try_into().unwrap());
        // n, ground kind, corner lon and lat, per column and per row (level-32 steps), dx
        let (n, kind) = (f(0) as usize, f(1) as usize);
        let (i0, j0) = address(f(2), f(3));
        let (ie, je) = address(f(4), f(5));
        let (is, js) = address(f(6), f(7));
        let w = f(8) as f32; // metres along a side
        let g = |k: usize, c: usize| f32::from_le_bytes(b[72 + (k * n * n + c) * 4..][..4].try_into().unwrap());
        let ground = [Ground::LakeBeds, Ground::Alluvium][kind];
        // Metric: metres east and north per level-18 cell along i and j, from the corners.
        let (a, bb, c, d) = ((ie - i0) / 16384.0, (is - i0) / 16384.0, (je - j0) / 16384.0, (js - j0) / 16384.0);
        let det = a * d - bb * c;
        let wd = f64::from(w);
        let metric = [[(d / det * wd) as f32, (c / det * wd) as f32], [(-bb / det * wd) as f32, (-a / det * wd) as f32]];
        let out: Vec<u8> = std::thread::scope(|sc| {
            let hs: Vec<_> = (0..4).map(|t| { let g = &g; sc.spawn(move || {
                let mut o = vec![];
                for y in t * n / 4..(t + 1) * n / 4 { for x in 0..n {
                    let (u, v) = ((x as f64 + 0.5) / n as f64, (y as f64 + 0.5) / n as f64);
                    let c = y * n + x;
                    let s = Site { i: (i0 + (ie - i0) * u + (is - i0) * v) as u32, j: (j0 + (je - j0) * u + (js - j0) * v) as u32,
                        metric, elev: g(0, c), grad: [g(1, c), g(2, c)], curv: [g(3, c), g(4, c)], above_channel: 20.0,
                        ..Site::flat(0.0, 0.0, [0.0; 2], ground) };
                    o.extend((raw(&s, SEED) * weight(&s)).to_le_bytes());
                } }
                o }) }).collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        std::fs::write(format!("{p}.out"), out).unwrap();
        println!("metric {metric:?}");
    }
}
