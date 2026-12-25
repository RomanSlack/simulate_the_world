//! Dry washes (form-washes, stream 17 x 256): a flat gravel floor with braid bars between cut banks
//! that crumble at their foot, side rills that join at the floor's level, and headcuts. 32 m to 1 m.
//! Measurements, sources and limits: docs/research/landforms/washes.md.
//!
//! Where a wash runs: lines down the fall, `LINE` apart, from phase stamps in 128 m cells. The caller's
//! `weight` leaves only those where the drainage area is large. A section is cut into the ground and
//! the same volume is spread over the ground around it, so a cell keeps its mean but for what falls
//! between two cells.
//! Along a line the depth is a saw: it jumps at a headcut and shallows downstream, never so fast that
//! the floor would rise.
#![allow(clippy::approx_constant, clippy::inconsistent_digit_grouping, clippy::manual_is_multiple_of, clippy::manual_range_contains, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]
#![allow(dead_code)]
use super::site;
use site::{Ground, Relief, Site, hash, unit, zero_mean};

const STREAM: u32 = 17 * 256;
/// Level of the stamps (128 m cells), and their reach in cells: jitter +-0.25, so 3 x 3 hold them all.
const TOP: u32 = 16;
const REACH: f32 = 1.25;
/// Metres between washes: about the width of a band of large drainage area.
const LINE: f32 = 42.0;
/// Metres between headcuts, and side rills between two of them.
const CUTS: f32 = 90.0;
/// Directions the lines can take.
const WAYS: f32 = 24.0;
const RILLS: f32 = 4.0;
/// Headcuts of the next wash lie this share of `CUTS` farther on, or they would stand in a row.
const STAGGER: f32 = 0.41;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Value noise, -1 to 1, one lattice step per cell of `level`.
fn noise(s: &Site, seed: [u32; 4], level: u32, stream: u32) -> f32 {
    let (ci, cj) = s.cell(level);
    let [u, v] = s.uv(level).map(|t| t * t * (3.0 - 2.0 * t));
    let at = |a, b| 2.0 * unit(hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), STREAM + stream)[0]) - 1.0;
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    lerp(lerp(at(0, 0), at(1, 0), u), lerp(at(0, 1), at(1, 1), u), v)
}

/// The nearest wash line.
struct Line {
    /// Metres from the middle, positive to the left looking downstream, up to `LINE` / 2.
    across: f32,
    /// Share of the way from one headcut down to the next.
    run: f32,
    /// 1 on a line, 0 where lines end; the same for headcuts.
    there: f32,
    cuts: f32,
}

fn line(s: &Site, seed: [u32; 4]) -> Line {
    let (d, turn) = (s.down(), std::f32::consts::TAU);
    let size = s.width(TOP);
    // A pattern that turned with the fall would shear at the end of a 100 m lever. So the fall only
    // mixes the two nearest of `WAYS` fixed directions.
    let way = d[1].atan2(d[0]) / turn * WAYS;
    let mix = smooth(0.0, 1.0, way - way.floor());
    let way = [way.floor(), way.floor() + 1.0].map(|k| (k * turn / WAYS).sin_cos());
    let (mut c, mut w) = ([0.0f32; 4], 0.0);
    for (i, j) in s.around(TOP) {
        let r = hash(seed, s.face, TOP, i, j, STREAM);
        let e = s.from_cell(TOP, i, j);
        let e = [e[0] + (unit(r[0]) - 0.5) * 0.5 * size, e[1] + (unit(r[1]) - 0.5) * 0.5 * size];
        let t = 1.0 - (e[0] * e[0] + e[1] * e[1]) / (REACH * REACH * size * size);
        if t > 0.0 {
            let t = t * t;
            for (k, (dy, dx)) in way.into_iter().enumerate() {
                let t = t * if k == 0 { 1.0 - mix } else { mix };
                let (sx, cx) = (((e[1] * dx - e[0] * dy) / LINE + unit(r[2])) * turn).sin_cos();
                let (sy, cy) = (((e[0] * dx + e[1] * dy) / CUTS + (e[1] * dx - e[0] * dy) * (STAGGER / LINE) + unit(r[3])) * turn).sin_cos();
                c = [c[0] + t * cx, c[1] + t * sx, c[2] + t * cy, c[3] + t * sy];
            }
            w += t;
        }
    }
    let turn = |s: f32, c: f32| if s == 0.0 && c == 0.0 { 0.0 } else { s.atan2(c) / std::f32::consts::TAU };
    // Bends: the line wanders by a few metres.
    let sway = (5.0 * noise(s, seed, 18, 1) + 2.5 * noise(s, seed, 19, 12) + 2.0 * noise(s, seed, 20, 2)) / LINE;
    let x = turn(c[1], c[0]) + sway;
    let x = x - (x + 0.5).floor();
    let y = turn(c[3], c[2]) + 0.5 - STAGGER * x + 0.12 * noise(s, seed, 17, 13);
    Line {
        across: x * LINE,
        run: y - y.floor(),
        there: smooth(0.05, 0.35, c[0].hypot(c[1]) / w),
        cuts: smooth(0.05, 0.35, c[2].hypot(c[3]) / w),
    }
}

/// Bank from foot (0) to top (1): a crumbled lower part, a steeper cut above it, a short lip.
fn bank(x: f32) -> f32 { 0.4 * (x / 0.6).clamp(0.0, 1.0) + 0.6 * smooth(0.45, 1.0, x) }
/// Mean of 1 - bank.
const OPEN: f32 = 0.555;

/// Height, and how much this is the wash's floor (0 to 1).
fn section(s: &Site, seed: [u32; 4]) -> (f32, f32) {
    let l = line(s, seed);
    let big = (s.area / 1e5).clamp(0.3, 100.0);
    let wide = 1.9 * big.powf(0.25) * (0.75 * noise(s, seed, 17, 3)).exp2();
    // Below a headcut the bed lies deep and narrow, then the floor widens and comes up.
    let t = l.across;
    let u = l.run * CUTS - 0.8 * (t / wide).powi(2).min(4.0);
    let saw = l.cuts * smooth(0.0, 2.5, u) * (1.0 - l.run);
    let deep = (1.05 * big.powf(0.2) * (1.3 * noise(s, seed, 17, 4)).exp2()).min(0.5 * s.slope() * CUTS);
    let mean = l.there * deep;
    let deep = mean * (0.35 + 1.35 * saw);
    let half = wide * (1.1 - 0.35 * saw);
    // Faces: 1 in 4 on average over their whole length, steeper on one side than on the other.
    let lean = noise(s, seed, 18, 5);
    let face = |side: f32| deep * 4.2 * (0.7 * side * lean).exp2() + 0.3;
    // What is cut out raises the ground evenly: heaped beside the wash it lost half the 16 m relief. Taken
    // of the mean section, or the ground beside a headcut would step too.
    let raise = mean * (1.94 * wide + OPEN * 8.7 * mean) / LINE;
    // Slumps and scallops move the foot in and out.
    let foot = half * (1.0 + 0.25 * noise(s, seed, 20, 6)) + 0.5 * noise(s, seed, 21, 7);
    let e = t.abs() - foot;
    if e <= 0.0 {
        // Two or three threads that weave between low bars, long down the wash.
        let weave = t + 1.3 * noise(s, seed, 20, 8);
        let bars = (weave * std::f32::consts::TAU / 2.9).cos() * 0.5 + 0.5 * noise(s, seed, 21, 9);
        let bars = 0.10 * smooth(0.0, 1.0, -e) * smooth(1.2, 3.0, foot) * bars;
        return (raise - deep + l.there * bars, l.there);
    }
    let mut rise = deep * bank(e / face(t.signum()));
    // A side rill starts at the floor's level, slants up the wash and climbs to the top of the bank.
    let side = if t > 0.0 { 0.0 } else { 0.5 };
    let p = (l.run + 0.8 * e / CUTS) * RILLS + side + 0.3 * noise(s, seed, 19, 10);
    let off = (p - p.floor() - 0.5).abs() * CUTS / RILLS;
    let long = 15.0 * smooth(-0.3, 0.9, noise(s, seed, 18, 11)) * l.cuts;
    if long > 0.1 { rise = rise.min(deep * (e / long).min(1.0) + 0.25 * (off - 0.4).max(0.0)); }
    (raise - deep + rise, l.there * (1.0 - smooth(0.0, 1.0, e)))
}

/// Height before the mean is taken out, m.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { section(s, seed).0 }

/// How much a trunk wash belongs here: large drainage area on loose ground that falls 0.5 to 14 degrees.
/// Where a creek flows (river product, `wet_june`) the caller takes it back.
pub fn weight(s: &Site) -> f32 {
    let ground = if s.ground == Ground::Playa { 0.0 } else { 1.0 - s.rock.clamp(0.0, 1.0) };
    ground * smooth(3e4, 1.2e5, s.area) * smooth(0.008, 0.015, s.slope()) * (1.0 - smooth(0.14, 0.30, s.slope()))
}

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    let floor = section(s, seed).1;
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose: 0.5 * floor, d50: 0.16 * s.slope() * smooth(0.0, 0.6, weight(s)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use site::stats;
    const SEED: [u32; 4] = [11, 22, 33, 44];

    /// `W_IN` holds n x n records (gradient east, north, log2 area, curvature across the fall) as f32, 0.5 m apart, rows running
    /// south from (`W_X`, `W_Y`), whole multiples of 32 m; writes weight x raw without the cells'
    /// means, as form-sum does it, to `W_OUT`. For the hillshades.
    #[test]
    #[ignore]
    fn dump() {
        let v = |k: &str| std::env::var(k).unwrap();
        let (x0, y0): (f64, f64) = (v("W_X").parse().unwrap(), v("W_Y").parse().unwrap());
        let g: Vec<f32> = std::fs::read(v("W_IN")).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let n = (g.len() / 4).isqrt();
        let mut out = vec![0f32; n * n];
        let rows = n.div_ceil(4);
        std::thread::scope(|t| for (k, part) in out.chunks_mut(rows * n).enumerate() {
            let g = &g;
            t.spawn(move || for (c, o) in part.iter_mut().enumerate() {
                let (x, y) = (c % n, c / n + k * rows);
                let at = |a: usize| (a as f64 + 0.5) * 0.5;
                let i = (y * n + x) * 4;
                let s = Site { area: g[i + 2].exp2(), curv: [0.0, g[i + 3]], ..Site::flat(x0 + at(x), y0 - at(y), [g[i], g[i + 1]], Ground::Alluvium) };
                *o = weight(&s) * raw(&s, SEED);
            });
        });
        for b in 0..n / 64 { for a in 0..n / 64 {
            let cells = || (0..64 * 64).map(move |c| (c / 64, c % 64));
            let m = cells().map(|(y, x)| out[(b * 64 + y) * n + a * 64 + x]).sum::<f32>() / 4096.0;
            let k = |t: usize| { let t = (t as f32 + 0.5) / 64.0; 30.0 * t * t * (1.0 - t) * (1.0 - t) };
            for (y, x) in cells() { out[(b * 64 + y) * n + a * 64 + x] -= m * k(x) * k(y); }
        } }
        std::fs::write(v("W_OUT"), out.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>()).unwrap();
    }

    fn plane(x: f64, y: f64, slope: f32) -> Site { Site { area: 2e5, ..Site::flat(x, y, [-slope, 0.0], Ground::Alluvium) } }

    #[test]
    fn mean_is_kept_and_edges_join() {
        let (mut worst, mut take) = (0.0f32, vec![]);
        for c in 0..60 {
            let (x0, y0) = (f64::from(c) * 32.0, f64::from(c * 7 % 11) * 32.0);
            let (mut m, mut r) = (0.0, 0.0);
            for y in 0..32 { for x in 0..32 {
                let s = plane(x0 + f64::from(x) + 0.5, y0 + f64::from(y) + 0.5, 0.09);
                m += relief(&s, SEED).dh / 1024.0;
                r += raw(&s, SEED) / 1024.0;
            } }
            worst = worst.max(m.abs());
            take.push(r.abs());
            for q in 0..16 {
                let y = y0 + f64::from(q) * 2.0 + 0.7;
                let (a, b) = (relief(&plane(x0 - 0.002, y, 0.09), SEED).dh, relief(&plane(x0 + 0.002, y, 0.09), SEED).dh);
                assert!((a - b).abs() < 0.02, "cell {c}: {a} {b}");
            }
        }
        take.sort_by(f32::total_cmp);
        println!("cell mean {worst:.4}, mean taken out: median {:.3} p90 {:.3} max {:.3}", take[30], take[54], take[59]);
        assert!(worst < 0.05, "cell mean {worst}");
    }

    #[test]
    fn numbers_of_the_test_windows() {
        // Lidar, medians per test tile (19 to 50 windows of 64 m on washes; UTM km in the name; 0.5 m): slope
        // of the ground, slope quantiles, relief of 0.5 to 16 m blocks about a 13 m Gaussian.
        // One size of wash stands for all, so their mean is what counts. Margins: the tiles
        // themselves lie up to 40% from their mean. Not tested: quantiles under 0.9, which on a wash
        // are the ground beside it (here a plane).
        // Depth and bank width were set while looking at the first four (test squares), so those are no
        // blind check. The last three (fit squares) were measured before and never tuned on.
        let tiles: [(&str, f32, [f32; 6], [f32; 6]); 7] = [
            ("421_4463", 0.0745, [2.9, 4.2, 6.1, 8.9, 14.7, 24.05], [0.036, 0.064, 0.116, 0.190, 0.248, 0.270]),
            ("422_4462", 0.093, [3.7, 5.3, 7.5, 12.6, 18.6, 28.4], [0.042, 0.076, 0.132, 0.227, 0.362, 0.415]),
            ("431_4438", 0.132, [5.2, 6.75, 8.5, 10.25, 13.45, 18.95], [0.028, 0.048, 0.085, 0.137, 0.176, 0.148]),
            ("420_4446", 0.027, [1.1, 1.8, 2.9, 4.9, 11.1, 22.7], [0.032, 0.056, 0.096, 0.135, 0.175, 0.120]),
            ("427_4437", 0.126, [5.2, 6.9, 8.7, 11.4, 18.1, 28.5], [0.045, 0.081, 0.135, 0.218, 0.279, 0.220]),
            ("427_4438", 0.118, [5.2, 6.5, 8.5, 10.8, 14.7, 24.1], [0.032, 0.057, 0.093, 0.158, 0.206, 0.202]),
            ("419_4473", 0.0595, [3.2, 4.75, 7.1, 9.7, 13.55, 22.6], [0.030, 0.051, 0.089, 0.138, 0.238, 0.270]),
        ];
        for tiles in [&tiles[..4], &tiles[4..]] {
        let (mut sum, share) = ([[0.0f32; 12]; 2], 1.0 / tiles.len() as f32);
        for &(name, slope, want_s, want_o) in tiles {
            let (sl, oc) = windows(slope);
            for k in 0..6 { sum[0][k] += want_s[k] * share; sum[1][k] += sl[k] * share; sum[0][k + 6] += want_o[k] * share; sum[1][k + 6] += oc[k] * share; }
            println!("{name}\n  slopes {want_s:6.2?}\n  ours   {sl:6.2?}\n  octave {want_o:6.3?}\n  ours   {oc:6.3?}");
        }
        println!("mean\n  lidar {:6.3?}\n  ours  {:6.3?}", sum[0], sum[1]);
        for (k, margin) in [(4, 0.30), (5, 0.30), (6, 0.35), (7, 0.35), (8, 0.35), (9, 0.35), (10, 0.35), (11, 0.35)] {
            let r = sum[1][k] / sum[0][k];
            assert!((r - 1.0).abs() < margin, "number {k}: {r}");
        }
        }
    }

    /// Walks down the middle of washes: how high does the bed climb over its lowest point so far?
    #[test]
    fn floor_falls() {
        for slope in [0.02f32, 0.05, 0.10] {
            let mut dams = vec![];
            for w in 0..60 {
                let (mut x, mut y) = (f64::from(w) * 171.0, f64::from(w * 13 % 37) * 53.0);
                let (mut low, mut dam) = (f32::MAX, 0.0f32);
                for k in 0..300 {
                    let s = plane(x, y, slope);
                    let l = line(&s, SEED);
                    if l.there < 0.9 { break; }
                    y -= f64::from(l.across.clamp(-2.0, 2.0)) * 0.7;
                    x += 0.5;
                    if k < 40 || l.across.abs() > 0.7 { continue; }
                    let h = raw(&s, SEED) - slope * (x - f64::from(w) * 171.0) as f32;
                    low = low.min(h);
                    dam = dam.max(h - low);
                }
                if low < f32::MAX { dams.push(dam); }
            }
            dams.sort_by(f32::total_cmp);
            let q = |p: usize| dams[(dams.len() - 1) * p / 100];
            println!("slope {slope}: {} walks, climb median {:.2} p90 {:.2} max {:.2} m", dams.len(), q(50), q(90), q(100));
            assert!(dams.len() > 15 && q(50) < 0.3, "climb {}", q(50));
        }
    }

    /// Medians over 64 m windows centred on a wash with banks over 0.3 m, about a smooth 13 m Gaussian.
    fn windows(slope: f32) -> (Vec<f32>, Vec<f32>) {
        let (n, pad) = (128usize, 64usize);
        let full = n + 2 * pad;
        let (mut a, mut b) = (vec![], vec![]);
        let k: Vec<f32> = (-(pad as i32)..=pad as i32).map(|d| (-0.5 * (d as f32 * 0.5 / 13.0).powi(2)).exp()).collect();
        for w in 0..400 {
            if a.len() == 10 { break; }
            let (x0, y0) = (f64::from(w) * 71.0, f64::from(w * 13 % 37) * 53.0);
            let mid = plane(x0 + 64.0, y0 + 64.0, slope);
            let l = line(&mid, SEED);
            if l.across.abs() > 4.0 || l.there < 0.5 { continue; }
            let h: Vec<f32> = (0..full * full).map(|c| {
                raw(&plane(x0 + (c % full) as f64 * 0.5, y0 + (c / full) as f64 * 0.5, slope), SEED)
            }).collect();
            let row = |v: &dyn Fn(usize) -> f32, x: usize| { let (mut s, mut t) = (0.0, 0.0);
                for (q, g) in k.iter().enumerate() { let p = x + q; if p >= pad && p - pad < full { s += g * v(p - pad); t += g; } } s / t };
            let mut g1 = vec![0.0; full * full];
            for y in 0..full { for x in pad..pad + n { g1[y * full + x] = row(&|q| h[y * full + q], x); } }
            let (mut z, mut r) = (vec![0.0; n * n], vec![0.0; n * n]);
            for y in 0..n { for x in 0..n {
                let c = (y + pad) * full + x + pad;
                z[y * n + x] = h[c] - slope * x as f32 * 0.5;
                r[y * n + x] = h[c] - row(&|q| g1[q * full + x + pad], y + pad);
            } }
            a.push(stats::slopes(&z, n, 0.5).to_vec());
            b.push(stats::octaves(&r, n)[..6].to_vec());
        }
        let med = |v: &[Vec<f32>]| (0..6).map(|q| { let mut c: Vec<f32> = v.iter().map(|r| r[q]).collect(); c.sort_by(f32::total_cmp); c[c.len() / 2] }).collect();
        assert!(a.len() == 10, "only {} windows", a.len());
        (med(&a), med(&b))
    }
}
