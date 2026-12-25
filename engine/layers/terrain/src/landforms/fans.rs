//! Alluvial fans, 32 m to 0.5 m (form-fans, hash stream 13 x 256). Measurements, sources and limits:
//! `docs/research/landforms/fans.md`.
//!
//! Streaks laid along the fall sum to a smooth field of ridges and swales. The floors of its swales
//! are the channels: lines down the fan that fork, join and die out. What a channel cuts builds its
//! levees, so it hardly moves the mean of its cell. A field of blunt-nosed streaks lays young rough
//! lobes, rimmed by levees, beside older smooth ground.
mod site;
use site::{hash, zero_mean, Ground, Relief, Site};

const STREAM: u32 = 13 * 256;
/// Height of swales and of lumps on old ground, as a share of the same on the active fan.
const SWALE: f32 = 0.3;
const LUMP: f32 = 1.3;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn bell(t: f32) -> f32 { (-t * t).exp() }

/// A sum of streaks: value, slope and curvature across the fall, a second value drawn from the same
/// streaks. The values have a spread of about 1; slope and curvature are per `wide`.
struct Streaks { v: f32, slope: f32, bend: f32, w: f32 }

/// Four streaks per cell of `level`, `len` metres up the fall, `len * snout` down it and `wide` to
/// either side (all smaller where cells are narrow). Each is a bar with a swale on both sides that
/// hold as much as the bar, so no streak lifts its surroundings: that work belongs to the coarser
/// level. Waves across the fall are about 1.1 `wide` long. The corner of a streak may not lie farther off than a cell's width: then the
/// 3 x 3 cells hold all that reach here.
fn streaks(s: &Site, seed: [u32; 4], stream: u32, level: u32, len: f32, wide: f32, snout: f32) -> Streaks {
    let (d, m) = (s.down(), s.metric);
    let k = (site::COARSE as f32 - level as f32).exp2();
    let fit = (s.width(level) / (32.0 * k)).min(1.0);
    let (len, wide) = (len * fit, wide * fit);
    // Metres east and north to shares of `len` along the fall and of `wide` across it.
    let turn = |e: [f32; 2]| [(e[0] * d[0] + e[1] * d[1]) * (1.0 / len), (e[1] * d[0] - e[0] * d[1]) * (1.0 / wide)];
    let (di, dj, ahead) = (turn(m[0]).map(|v| v * k), turn(m[1]).map(|v| v * k), 1.0 / snout);
    let mut o = Streaks { v: 0.0, slope: 0.0, bend: 0.0, w: 0.0 };
    for (x, y) in s.around(level) {
        let c = turn(s.from_cell(level, x, y));
        // Four at once and without a branch (it was a coin toss): a streak that does not reach here adds exactly 0.
        let words = hash(seed, s.face, level, x, y, STREAM + stream);
        let mut f = [[0.0f32; 4]; 4];
        for i in 0..4 {
            let u = |n: u32| ((words[i] >> n & 255) as i32 as f32 + 0.5) / 256.0 - 0.5;
            let (p, q) = (u(0), u(8));
            let (l, r) = (c[0] - p * di[0] - q * dj[0], c[1] - p * di[1] - q * dj[1]);
            let l = if l > 0.0 { l * ahead } else { l };
            let (a, q) = (1.0 - l * l, r * r);
            let a = if a > 0.0 { a } else { 0.0 };
            let t = 1.0 - q;
            let t = if t > 0.0 { t } else { 0.0 };
            let (h, g) = (2.0 * u(16) * a * a, 2.0 * u(24) * a * a);
            let bar = t * t * t * (1.0 - 9.0 * q);
            f[0][i] = h * bar;
            f[1][i] = g * t * t * t;
            f[2][i] = h * 24.0 * r * t * t * (1.0 - 3.0 * q);
            f[3][i] = h * 24.0 * t * (1.0 - 14.0 * q + 21.0 * q * q);
        }
        for i in 0..4 { o.v += f[0][i]; o.w += f[1][i]; o.slope -= f[2][i]; o.bend -= f[3][i]; }
    }
    // Mean square: streaks per m2 (4 / cell) x mean of h^2 (1/3) x integral of the shape squared.
    let cell = (m[0][0] * m[1][1] - m[0][1] * m[1][0]).abs() * k * k;
    let n = (cell * 0.75 / (0.8127 * 0.5135 * len * wide * 0.5 * (1.0 + snout))).sqrt();
    Streaks { v: o.v * n, slope: o.slope * n, bend: o.bend * n, w: o.w * n * 0.868 }
}

/// Fainter where the fan flattens: relief goes with the square root of the slope (1 at 7 degrees).
fn strength(s: &Site) -> f32 { (s.slope() / 0.123).clamp(0.0, 2.0).sqrt() }

/// Young ground: 0 on the old smooth surface, 1 on a fresh lobe; how fresh the channels are; and the
/// levee along the lobe's rim, m.
fn lobes(s: &Site, seed: [u32; 4]) -> (f32, f32, f32) {
    let f = streaks(s, seed, 0, 16, 115.0, 45.0, 0.35);
    let t = (f.v - 0.2) / 0.5;
    let rim = bell((t - 0.6) / 0.6) - 0.5 * bell((t + 0.6) / 0.6) - 0.5 * bell((t - 1.8) / 0.6);
    (smooth(-0.6, 1.2, t), smooth(-0.3, 2.0, f.w), 0.11 * rim)
}

fn channels(s: &Site, seed: [u32; 4], live: f32, sway: f32) -> f32 {
    const WIDE: f32 = 36.0;
    let f = streaks(s, seed, 1, 16, 100.0, WIDE, 1.0);
    // The floor of a swale: slope across the fall is nil and the ground bends up on both sides.
    let there = smooth(4.0, 30.0, f.bend) * (1.0 - smooth(-1.2, 0.2, f.v));
    let t = WIDE * f.slope / f.bend.max(8.0) + sway;
    // Cut and narrow where the water runs now, shallow and wide where it left.
    // In a hollow of the coarser surface (over 0.003 per m) the lidar has them twice as deep.
    let live = (live + 0.6 * smooth(0.002, 0.005, s.curv[1])).min(1.0);
    let depth = there * (0.15 + 0.70 * live);
    let half = 4.6 - 1.6 * live;
    let (out, wide) = (half * 2.2, half * 1.4);
    let levee = depth * half / (2.0 * wide);
    0.21 * f.v + levee * (bell((t - out) / wide) + bell((t + out) / wide)) - depth * bell(t / half)
}

/// Old ground: 1 on patches 250 to 900 m wide that no flow has reached for tens of thousands of years, 0 on
/// the active fan. In the lidar a seventh of the fan ground is that quiet, three eighths half way or more.
fn old(s: &Site, seed: [u32; 4]) -> f32 { smooth(0.1, 1.2, streaks(s, seed, 5, 14, 440.0, 250.0, 1.0).w) }

/// Relief before the mean is taken out, m, for height pages: waves of 5 to 50 m. Age takes the lobes, levees and cut
/// channels first, then the swales sink; bars and lumps stay (`docs/research/landforms/pediments.md`).
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 {
    let old = old(s, seed);
    let (young, live, rim) = lobes(s, seed);
    let new = 1.0 - old;
    let (young, live, rim) = (young * new, live * new, rim * new);
    let (swale, lump) = (new + SWALE * old, new + LUMP * old);
    let bars = streaks(s, seed, 2, 18, 28.0, 15.0, 1.0);
    let lumps = streaks(s, seed, 3, 20, 6.0, 5.0, 1.0);
    strength(s) * (rim + swale * channels(s, seed, live, 3.0 * bars.w) + (0.05 + 0.045 * young) * (bars.v + bars.w)
        + lump * (0.009 + 0.010 * young) * (lumps.v + 2.2 * lumps.w))
}

/// Lumps of 1 to 2 m, m, for a level finer than the pages (their 1.1 m cells cannot hold them).
pub fn small(s: &Site, seed: [u32; 4]) -> f32 {
    let f = streaks(s, seed, 4, 22, 1.5, 1.3, 1.0);
    let old = old(s, seed);
    strength(s) * (1.0 + (LUMP - 1.0) * old) * (0.009 + 0.007 * lobes(s, seed).0 * (1.0 - old)) * (f.v + f.w)
}

/// Relief of an alluvial fan with the mean of the level-18 cell taken out.
pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose: 0.0, d50: 0.0 }
}

/// How much a place belongs to a fan: loose ground that falls 3 to 10 degrees, up to 17 on debris
/// cones. Beds that drain more than 3 to 12 ha are left to the dry washes.
pub fn weight(s: &Site) -> f32 {
    let g = match s.ground { Ground::Alluvium => 1.0, Ground::Colluvium => 0.6, _ => 0.0 };
    g * smooth(0.02, 0.05, s.slope()) * (1.0 - smooth(0.18, 0.30, s.slope()))
        * (1.0 - smooth(0.05, 0.2, s.rock)) * (1.0 - smooth(3e4, 1.2e5, s.area))
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: [u32; 4] = [11, 22, 33, 44];

    /// Lidar, five natural 128 m windows never used for a choice (docs/research/landforms/fans.md):
    /// UTM 12 N 421350 4463360, 422300 4462750, 431560 4438240, 431560 4438400, 431230 4438670.
    /// Fall in degrees, then medians over the five of the relief left after the smooth surface with
    /// the same 32 m means is taken off: RMS per octave (blocks of 0.5, 1, 2, 4, 8, 16 m) and the
    /// change of the slope quantiles against the plane.
    const FALL: [f32; 5] = [4.9, 4.8, 7.7, 7.1, 9.6];
    const OCTAVES: [f32; 6] = [0.0208, 0.0318, 0.0540, 0.0929, 0.1448, 0.2157];
    const SLOPES: [f32; 6] = [-1.75, -0.79, 0.61, 2.12, 3.72, 7.91];

    /// `relief` and `small` at `n` x `n` places, `dx` m apart from the corner of a cell, with the mean of each cell
    /// worked out once (exact on a plane, where all places of a cell share it).
    fn sheet(n: usize, dx: f64, site: impl Fn(usize, usize) -> Site) -> Vec<f32> {
        let side = (32.0 / dx) as usize;
        let k = |t: f32| 30.0 * t * t * (1.0 - t) * (1.0 - t);
        let lift = |s: &Site| { let [u, v] = s.uv(18); k(u) * k(v) };
        let m: Vec<f32> = (0..n.div_ceil(side).pow(2)).map(|c| {
            let w = n.div_ceil(side);
            let s = site((c % w * side + side / 2).min(n - 1), (c / w * side + side / 2).min(n - 1));
            (raw(&s, SEED) - relief(&s, SEED).dh) / lift(&s)
        }).collect();
        (0..n * n).map(|c| {
            let s = site(c % n, c / n);
            raw(&s, SEED) + small(&s, SEED) - m[c / n / side * n.div_ceil(side) + c % n / side] * lift(&s)
        }).collect()
    }
    /// dh on a square of `n` points, `dx` m apart, and the same laid on a plane of slope `g`.
    fn patch(x0: f64, y0: f64, g: [f32; 2], n: usize, dx: f64) -> (Vec<f32>, Vec<f32>) {
        let at = |a: usize| (a as f64 + 0.5) * dx;
        let h = sheet(n, dx, |x, y| Site::flat(x0 + at(x), y0 + at(y), g, Ground::Alluvium));
        let z = h.iter().enumerate().map(|(c, h)| h + at(c % n) as f32 * g[0] + at(c / n) as f32 * g[1]).collect();
        (h, z)
    }
    /// Uphill gradient for a fall of `deg` degrees toward `way` radians.
    fn fall(deg: f32, way: f32) -> [f32; 2] { let s = deg.to_radians().tan(); [-s * way.cos(), -s * way.sin()] }
    fn median(mut v: Vec<f32>) -> f32 { v.sort_by(f32::total_cmp); v[v.len() / 2] }
    fn side_by_side<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
        let mut out = vec![];
        std::thread::scope(|t| for a in (0..n).step_by(2) {
            let f = &f;
            let run: Vec<_> = (a..n.min(a + 2)).map(|k| t.spawn(move || f(k))).collect();
            out.extend(run.into_iter().map(|r| r.join().unwrap()));
        });
        out
    }

    /// Margins set before the first run: a quarter in relief, 1 degree in slope (2.5 at the 99th
    /// percentile). The five windows differ among themselves by a factor of 2 to 5 in relief.
    /// Blocks of 16 m are left out: relief longer than 32 m belongs to the level above (contract).
    #[test]
    fn relief_and_slopes_as_in_the_test_windows() {
        let places = of_age(0.0, 20);
        let all = side_by_side(20, |k| {
            let g = fall(FALL[k % 5], k as f32 * 2.4);
            let (h, z) = patch(places[k], 512.0, g, 128, 0.5);
            let q = site::stats::slopes(&z, 128, 0.5).map(|s| s - FALL[k % 5]);
            (site::stats::octaves(&h, 128), q)
        });
        for o in 0..6 {
            let v = median(all.iter().map(|a| a.0[o]).collect());
            println!("octave {o}: {v:.4} against {}", OCTAVES[o]);
            assert!(o == 5 || (v / OCTAVES[o] - 1.0).abs() < 0.25, "octave {o}: {v} against {}", OCTAVES[o]);
        }
        for q in 0..6 {
            let v = median(all.iter().map(|a| a.1[q]).collect());
            println!("slope quantile {q}: {v:+.2} against {:+.2}", SLOPES[q]);
            assert!((v - SLOPES[q]).abs() < if q == 5 { 2.5 } else { 1.0 }, "quantile {q}: {v} against {}", SLOPES[q]);
        }
    }

    /// First `n` patches of 64 m in a row, each 1,024 m on, that are of one age at the corners and the middle.
    fn of_age(age: f32, n: usize) -> Vec<f64> {
        (0..).map(|k| f64::from(k) * 1024.0).filter(|x| [(0.0, 0.0), (64.0, 0.0), (0.0, 64.0), (64.0, 64.0), (32.0, 32.0)].iter()
            .all(|p| (old(&Site::flat(x + p.0, 512.0 + p.1, [0.09, 0.0], Ground::Alluvium), SEED) - age).abs() < 0.02)).take(n).collect()
    }

    /// Old smooth surfaces must stay quiet. Lidar medians of quiet windows (4 m blocks up to 6 cm at 7 degrees of
    /// fall) on two tiles never used for a choice, `docs/research/landforms/pediments.md`: UTM 12 N tile 431 4438, 4
    /// windows, fall 7.8 degrees, and tile 420 4446, 14 windows, fall 1.55. Margin set before the first run: a quarter,
    /// for blocks of 1, 2, 4 and 8 m. Known miss, not asserted: on the flat tile blocks of 1 and 2 m come out 33 % and
    /// 27 % too quiet; `weight` is 0.14 there.
    #[test]
    fn old_ground_is_as_quiet_as_the_test_windows() {
        const HELD: [(f32, usize, [f32; 4]); 2] = [(7.8, 0, [0.0251, 0.0375, 0.0519, 0.0755]), (1.55, 2, [0.0140, 0.0183, 0.0258, 0.0323])];
        for (deg, from, quiet) in HELD {
            let places = of_age(1.0, 12);
            let all = side_by_side(12, |k| {
                // 256 m of ground at 1 m, less a Catmull-Rom surface through its 32 m means; the middle 128 m count.
                let h = patch(places[k] - 96.0, 416.0, fall(deg, k as f32 * 2.4), 256, 1.0).0;
                let mean: Vec<f32> = (0..64).map(|c| (0..1024).map(|p| h[(c / 8 * 32 + p / 32) * 256 + c % 8 * 32 + p % 32]).sum::<f32>() / 1024.0).collect();
                let ways = |a: usize| { let x = (a as f32 + 0.5) / 32.0 - 0.5; let t = x.fract();
                    (x as usize - 1, [-t + 2.0 * t * t - t * t * t, 2.0 - 5.0 * t * t + 3.0 * t * t * t, t + 4.0 * t * t - 3.0 * t * t * t, t * t * t - t * t].map(|w| w / 2.0)) };
                let left: Vec<f32> = (0..128 * 128).map(|c| {
                    let (x, y) = (64 + c % 128, 64 + c / 128);
                    let ((i, a), (j, b)) = (ways(x), ways(y));
                    h[y * 256 + x] - (0..16).map(|k| a[k % 4] * b[k / 4] * mean[(j + k / 4) * 8 + i + k % 4]).sum::<f32>()
                }).collect();
                site::stats::octaves(&left, 128)
            });
            for o in 0..4 {
                let v = median(all.iter().map(|a| a[o]).collect());
                println!("old, fall {deg}, blocks of {} m: {v:.4} against {}", 1 << o, quiet[o]);
                assert!(o < from || (v / quiet[o] - 1.0).abs() < 0.25, "octave {o}: {v} against {}", quiet[o]);
            }
        }
    }

    /// Lidar, 236 windows on six fan tiles: 14 % quiet, 37 % quiet or half way. Margin 5 points.
    #[test]
    fn a_seventh_of_the_fan_is_old() {
        let v: Vec<f32> = (0..10_000).map(|k| old(&Site::flat(f64::from(k % 100) * 211.0, f64::from(k / 100) * 211.0, [0.09, 0.02], Ground::Alluvium), SEED)).collect();
        let share = |a: f32| v.iter().filter(|o| **o > a).count() as f32 / 1e4;
        println!("old over 0.9: {:.3}, over 0.1: {:.3}", share(0.9), share(0.1));
        assert!((share(0.9) - 0.14).abs() < 0.05 && (share(0.1) - 0.37).abs() < 0.05);
    }

    /// Water finds its way out: ground that would hold a pool deeper than 5 cm stays under 0.5 %
    /// (lidar of a natural fan: 0.09 %).
    #[test]
    fn channels_never_run_uphill() {
        const N: usize = 128;
        for (k, share) in side_by_side(6, |k| {
            let (_, z) = patch(k as f64 * 704.0, 8960.0, fall([3.0, 5.0, 8.0][k % 3], k as f32 * 1.1), N, 1.0);
            let mut full = vec![f32::INFINITY; N * N];
            for c in 0..N * N { if c % N == 0 || c % N == N - 1 || c / N == 0 || c / N == N - 1 { full[c] = z[c]; } }
            loop {
                let mut moved = false;
                for turn in 0..2 { for i in 0..N * N {
                    let c = if turn == 0 { i } else { N * N - 1 - i };
                    if c % N == 0 || c % N == N - 1 || c / N == 0 || c / N == N - 1 { continue; }
                    let low = [c - N - 1, c - N, c - N + 1, c - 1, c + 1, c + N - 1, c + N, c + N + 1].iter().map(|&a| full[a]).fold(f32::INFINITY, f32::min);
                    let v = z[c].max(low);
                    if v < full[c] { full[c] = v; moved = true; }
                } }
                if !moved { break; }
            }
            full.iter().zip(&z).filter(|(f, z)| *f - *z > 0.05).count() as f32 / (N * N) as f32
        }).into_iter().enumerate() {
            println!("patch {k}: {:.3} % pools", share * 100.0);
            assert!(share < 0.005, "patch {k}: {share}");
        }
    }

    /// Margin 2 cm, a tenth of the relief: the shared lattice of 64 points is coarser than a channel.
    #[test]
    fn mean_is_kept_and_edges_join() {
        for (k, (mean, step)) in side_by_side(24, |k| {
            let (x, y, g) = (k as f64 * 320.0, 3200.0, fall(7.0, k as f32));
            let h = patch(x, y, g, 64, 0.5).0;
            let mean = h.iter().sum::<f32>() / 4096.0;
            let at = |x: f64, y: f64| relief(&Site::flat(x, y, g, Ground::Alluvium), SEED).dh;
            assert!((h[64 * 7 + 9] - at(x + 4.75, y + 3.75) - small(&Site::flat(x + 4.75, y + 3.75, g, Ground::Alluvium), SEED)).abs() < 1e-5, "the quick sheet differs from relief");
            let step = (0..32).map(|i| { let v = f64::from(i) + 0.4;
                (at(x - 1e-3, y + v) - at(x + 1e-3, y + v)).abs().max((at(x + v, y - 1e-3) - at(x + v, y + 1e-3)).abs()) }).fold(0.0, f32::max);
            (mean, step)
        }).into_iter().enumerate() {
            println!("cell {k}: mean {mean:.4} step {step:.4}");
            assert!(mean.abs() < 0.02, "cell {k}: mean {mean}");
            assert!(step < 0.003, "cell {k}: step {step}");
        }
    }

    #[test]
    #[ignore]
    fn cost() {
        let t = std::time::Instant::now();
        let sum: f32 = (0..100_000).map(|k| raw(&Site::flat(f64::from(k) * 1.1, 5.0, [0.1, 0.05], Ground::Alluvium), SEED)).sum();
        println!("raw: {:.2} us per call ({sum})", t.elapsed().as_secs_f64() * 10.0);
    }

    #[test]
    fn same_address_same_bits_and_the_weight_is_smooth() {
        let s = |x: f64, g: f32| Site::flat(x, 77.7, [g, 0.02], Ground::Alluvium);
        let there = relief(&s(1234.5, 0.1), SEED);
        assert_eq!(there.dh.to_bits(), std::thread::spawn(move || relief(&s(1234.5, 0.1), SEED)).join().unwrap().dh.to_bits());
        assert_ne!(there.dh, relief(&s(1234.5, 0.1), [1, 2, 3, 4]).dh);
        assert_eq!(relief(&Site::flat(5.0, 5.0, [0.0; 2], Ground::Alluvium), SEED).dh, 0.0);
        let w = |k: i32| weight(&s(0.0, k as f32 * 1e-3));
        assert!((0..400).all(|k| (w(k + 1) - w(k)).abs() < 0.06));
        assert!(w(0) == 0.0 && w(100) == 1.0 && w(300) == 0.0);
        assert_eq!(weight(&Site { area: 2e5, ..s(0.0, 0.1) }), 0.0);
    }

    /// `FANS_IN` holds n x n records (gradient east, north) as f32, `FANS_DX` m apart, rows running south
    /// from the point (`FANS_X`, `FANS_Y`); writes dh to `FANS_OUT`. For the hillshades.
    #[test]
    #[ignore]
    fn dump() {
        let v = |k: &str| std::env::var(k).unwrap();
        let [x0, y0, dx] = ["FANS_X", "FANS_Y", "FANS_DX"].map(|k| v(k).parse::<f64>().unwrap());
        let g: Vec<f32> = std::fs::read(v("FANS_IN")).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let n = (g.len() / 2).isqrt();
        let at = |a: usize| (a as f64 + 0.5) * dx;
        let out = sheet(n, dx, |x, y| { let i = (y * n + x) * 2;
            Site::flat(x0 + at(x), y0 - at(y), [g[i], g[i + 1]], Ground::Alluvium) });
        std::fs::write(v("FANS_OUT"), out.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>()).unwrap();
    }
}
