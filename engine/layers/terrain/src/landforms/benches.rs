//! Shorelines of Lake Bonneville between 32 m and 0.5 m: worn risers, treads and beach ridges.
//! Measurements, sources and what is estimated: `docs/research/landforms/benches.md`.
//!
//! A shore line is level when it forms, and rebound has bent it since. So a line has a number: its
//! height in the old lake, [`lake_height`], and the same number belongs to the same line all around
//! the basin. The wide benches are in the survey already. What is added here is the part the 32 m
//! means lose, after 14 to 18 thousand years of creep, so nothing here is sharp.
#[cfg(not(feature = "in_crate"))]
#[path = "site.rs"]
mod site;
#[cfg(feature = "in_crate")]
use super::site;
use site::{Ground, Relief, Site, hash, unit};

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
    [(q(s.i) + 0.920_959_8) / 0.05, (q(s.j) + 0.423_445_3) / 0.035]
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
    let r = rebound.max(0.0);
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
        * smooth(0.03, 0.08, slope) * (1.0 - smooth(0.55, 0.8, slope)) * (1.0 - smooth(0.5, 0.9, s.rock))
        * smooth(0.3, 1.5, s.above_channel)
}

/// Metres. It does not use `site::zero_mean`: on lines that hump draws a quilt of 32 m pillows (seen in
/// hillshades). The mean over a cell is small instead, because each line comes without its broad part.
/// Costs 9 hashes, 10 exponentials and 6 square roots.
pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    let slope = s.slope();
    // Later fans have buried the shore: hardly a line is left on two of the three fan tiles.
    let kept = match s.ground { Ground::Alluvium => 0.25, Ground::Playa => 0.0, Ground::Sand => 0.3, _ => 1.0 };
    // Waves cut little on gentle ground (measured); on steep ground creep has taken most (estimate).
    let waves = 1.5 * kept * smooth(0.045, 0.16, slope) * (1.0 - 0.7 * smooth(0.35, 0.6, slope));
    if waves <= 0.0 { return Relief::default(); }
    let z = lake_height(s.elev, rebound(s));
    // How well each line is kept along the shore: four corner words, stirred with the line number.
    let (ci, cj) = s.cell(GATE);
    let [u, v] = s.uv(GATE).map(|t| t * t * (3.0 - 2.0 * t));
    let corner = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| hash(seed, s.face, GATE, ci + a, cj + b, STREAM));
    let mid = (z / STEP).floor() as i32;
    let mut h = 0.0;
    for k in mid - 2..=mid + 2 {
        let w = hash(seed, 0, 0, k as u32, 0, STREAM + 1);
        let main = LEVELS.iter().find(|l| (l[0] / STEP).floor() as i32 == k);
        let at = main.map_or((k as f32 + 0.15 + 0.7 * unit(w[0])) * STEP, |l| l[0]);
        let far = (z - at) / REACH;
        if far.abs() >= 1.0 { continue; }
        // A few strong lines among many faint ones.
        let strength = if main.is_some() { 1.5 } else { let t = unit(w[1]); 0.3 + 1.4 * t * t };
        let c = corner.map(|q| { let m = (q[k as usize & 3] ^ (k as u32).wrapping_mul(0x9E37_79B9)).wrapping_mul(0x2C1B_3C6D); unit(m ^ m >> 15) });
        let gate = smooth(0.25, 0.75, (c[0] * (1.0 - u) + c[1] * u) * (1.0 - v) + (c[2] * (1.0 - u) + c[3] * u) * v);
        // Metres. Creep alone would give 5.5 to 6.3 (2 kappa t); the lidar shows wider, so worn benches.
        let wide = 8.0 + 4.0 * unit(w[2]);
        let t = (z - at) / slope / wide;
        // At 1 the tread is level, above that it falls back towards the hill, as behind a beach ridge.
        let cut = (strength * waves * gate).min(1.5) * wide * slope / 1.6;
        let ridge = unit(w[3]) * (1.0 - smooth(0.12, 0.3, slope));
        let fade = (1.0 - far * far) * (1.0 - far * far);
        // The line, less what the 32 m means already hold of it: the same line spread by SURVEY more.
        let line = |n: f32| { let t = t * n; n * (-0.5 * t * t).exp() * (ridge - 1.6 * t * n * (1.0 - 0.5 * ridge)) };
        h += cut * fade * (line(1.0) - line(wide / wide.hypot(SURVEY)));
    }
    Relief { dh: h, loose: 0.0, d50: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: [u32; 4] = [7, 11, 13, 17];

    /// The place `d` metres (east, north) away on the same coarse surface. `Site::moved` alone keeps the
    /// height, and then the mean over a cell would be the mean of one height, not of the hillside.
    fn beside(s: &Site, di: i32, dj: i32) -> Site {
        let [a, b] = [di, dj].map(|v| v as f32 / 16_384.0);
        let d = [a * s.metric[0][0] + b * s.metric[1][0], a * s.metric[0][1] + b * s.metric[1][1]];
        let n = s.down();
        let (al, ac) = (d[0] * n[0] + d[1] * n[1], d[1] * n[0] - d[0] * n[1]);
        let (ga, gc) = (s.curv[0] * al, s.curv[1] * ac);
        Site {
            elev: s.elev + s.grad[0] * d[0] + s.grad[1] * d[1] + 0.5 * (ga * al + gc * ac),
            grad: [s.grad[0] + ga * n[0] - gc * n[1], s.grad[1] + ga * n[1] + gc * n[0]],
            ..s.moved(di, dj)
        }
    }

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
            let o = Site { i: i + (c << 14), j, ..olympus(1420.0 + 0.6 * c as f32, [g * a.cos(), g * a.sin()]) };
            let mut m = 0.0;
            for b in 0..32 { for a in 0..32 {
                let h = relief(&beside(&o, a * 512 + 256, b * 512 + 256), SEED).dh;
                m += h;
                size += h * h;
            } }
            means.push((m / 1024.0).abs());
            for b in 0..16 {
                // Two steps of 2.3 mm across the edge, also where the cells of the gate meet.
                let at = |di: i32| relief(&beside(&o, di, b * 1024), SEED).dh;
                jump = jump.max((at(-1) - at(0)).abs());
                assert_eq!(at(0).to_bits(), at(0).to_bits());
            }
        }
        means.sort_by(f32::total_cmp);
        let size = (size / 240.0 / 1024.0).sqrt();
        println!("cell mean: median {} p90 {}, rms relief {size}, jump {jump}", means[120], means[216]);
        assert!(size > 0.05 && means[120] < 0.035 && jump < 0.002);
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
                    o.extend((relief(&s, SEED).dh * weight(&s)).to_le_bytes());
                } }
                o }) }).collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        std::fs::write(format!("{p}.out"), out).unwrap();
        println!("metric {metric:?}");
    }
}
