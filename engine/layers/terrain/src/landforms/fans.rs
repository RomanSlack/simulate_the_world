//! Alluvial fans, 32 m to 0.5 m (form-fans, hash stream 13 x 256). Measurements, sources and limits:
//! `docs/research/landforms/fans.md`.
//!
//! Streaks laid along the fall sum to a smooth field of ridges and swales. The floors of its swales
//! are the channels: lines down the fan that fork, join and die out. What a channel cuts builds its
//! levees, so it hardly moves the mean of its cell. A field of blunt-nosed streaks lays young rough
//! lobes, rimmed by levees, beside older smooth ground.
#[cfg(not(feature = "in_crate"))]
#[path = "site.rs"]
mod site;
use site::{hash, zero_mean, Ground, Relief, Site};

const STREAM: u32 = 13 * 256;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn bell(t: f32) -> f32 { (-t * t).exp() }

/// A sum of streaks: value, slope and curvature across the fall, a second value drawn from the same
/// streaks. The values have a spread of about 1; slope and curvature are per `wide`.
struct Streaks { v: f32, slope: f32, bend: f32, w: f32 }

/// Four streaks per cell of `level`, `len` metres up the fall, `len * snout` down it and `wide` to
/// either side. Each is a bar with a swale on both sides, as deep as the bar is high, so no streak
/// lifts its surroundings: that work belongs to the coarser level. Waves across the fall are about
/// 1.1 `wide` long. The corner of a streak may not lie farther off than a cell's width: then the
/// 3 x 3 cells hold all that reach here.
fn streaks(s: &Site, seed: [u32; 4], stream: u32, level: u32, len: f32, wide: f32, snout: f32) -> Streaks {
    let (d, m) = (s.down(), s.metric);
    let k = (f64::from(site::COARSE) - f64::from(level)).exp2() as f32;
    let (ci, cj) = s.cell(level);
    let mut o = Streaks { v: 0.0, slope: 0.0, bend: 0.0, w: 0.0 };
    for b in 0..3u32 { for a in 0..3u32 {
        let (x, y) = (ci.wrapping_add(a).wrapping_sub(1), cj.wrapping_add(b).wrapping_sub(1));
        let c = s.from_cell(level, x, y);
        for w in hash(seed, s.face, level, x, y, STREAM + stream) {
            let u = |n: u32| ((w >> n & 255) as f32 + 0.5) / 256.0 - 0.5;
            let (p, q) = (u(0) * k, u(8) * k);
            let e = [c[0] - p * m[0][0] - q * m[1][0], c[1] - p * m[0][1] - q * m[1][1]];
            let (l, r) = ((e[0] * d[0] + e[1] * d[1]) / len, (e[1] * d[0] - e[0] * d[1]) / wide);
            let l = if l > 0.0 { l / snout } else { l };
            let (a, q) = (1.0 - l * l, r * r);
            let t = 1.0 - q;
            if a > 0.0 && t > 0.0 {
                let (h, g) = (2.0 * u(16) * a * a, 2.0 * u(24) * a * a);
                let bar = t * t * t * (1.0 - 9.0 * q);
                o.v += h * bar;
                o.w += g * t * t * t;
                o.slope -= h * 24.0 * r * t * t * (1.0 - 3.0 * q);
                o.bend -= h * 24.0 * t * (1.0 - 14.0 * q + 21.0 * q * q);
            }
        }
    } }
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
    let depth = there * (0.15 + 0.70 * live);
    let half = 4.6 - 1.6 * live;
    let (out, wide) = (half * 2.2, half * 1.4);
    let levee = depth * half / (2.0 * wide);
    0.21 * f.v + levee * (bell((t - out) / wide) + bell((t + out) / wide)) - depth * bell(t / half)
}

fn coarse(s: &Site, seed: [u32; 4]) -> f32 {
    let (young, live, rim) = lobes(s, seed);
    let bars = streaks(s, seed, 2, 18, 28.0, 15.0, 1.0);
    rim + channels(s, seed, live, 3.0 * bars.w) + (0.05 + 0.045 * young) * (bars.v + bars.w)
}

/// Relief of an alluvial fan, 32 m to 0.5 m.
pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    let young = lobes(s, seed).0;
    let (a, b) = (streaks(s, seed, 3, 20, 6.0, 5.0, 1.0), streaks(s, seed, 4, 22, 1.5, 1.3, 1.0));
    let fine = (0.009 + 0.010 * young) * (a.v + 2.2 * a.w) + (0.009 + 0.007 * young) * (b.v + b.w);
    Relief { dh: strength(s) * (zero_mean(s, |p| coarse(p, seed)) + fine), loose: 0.0, d50: 0.0 }
}

/// How much a place belongs to a fan: gravel ground that falls 1.5 to 12 degrees.
pub fn weight(s: &Site) -> f32 {
    let g = match s.ground { Ground::Alluvium => 1.0, Ground::Colluvium => 0.4, _ => 0.0 };
    g * smooth(0.02, 0.05, s.slope()) * (1.0 - smooth(0.16, 0.24, s.slope())) * (1.0 - s.rock.clamp(0.0, 1.0))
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

    /// dh on a square of `n` points, `dx` m apart, and the same laid on a plane of slope `g`.
    fn patch(x0: f64, y0: f64, g: [f32; 2], n: usize, dx: f64) -> (Vec<f32>, Vec<f32>) {
        (0..n * n).map(|c| {
            let (x, y) = (((c % n) as f64 + 0.5) * dx, ((c / n) as f64 + 0.5) * dx);
            let h = relief(&Site::flat(x0 + x, y0 + y, g, Ground::Alluvium), SEED).dh;
            (h, h + x as f32 * g[0] + y as f32 * g[1])
        }).unzip()
    }
    /// Uphill gradient for a fall of `deg` degrees toward `way` radians.
    fn fall(deg: f32, way: f32) -> [f32; 2] { let s = deg.to_radians().tan(); [-s * way.cos(), -s * way.sin()] }
    fn median(mut v: Vec<f32>) -> f32 { v.sort_by(f32::total_cmp); v[v.len() / 2] }
    fn side_by_side<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
        let mut out = vec![];
        std::thread::scope(|t| for a in (0..n).step_by(4) {
            let f = &f;
            let run: Vec<_> = (a..n.min(a + 4)).map(|k| t.spawn(move || f(k))).collect();
            out.extend(run.into_iter().map(|r| r.join().unwrap()));
        });
        out
    }

    /// Margins set before the first run: a quarter in relief, 1 degree in slope (2.5 at the 99th
    /// percentile). The five windows differ among themselves by a factor of 2 to 5 in relief.
    /// Blocks of 16 m are left out: relief longer than 32 m belongs to the level above (contract).
    #[test]
    fn relief_and_slopes_as_in_the_test_windows() {
        let all = side_by_side(20, |k| {
            let g = fall(FALL[k % 5], k as f32 * 2.4);
            let (h, z) = patch(k as f64 * 1024.0, 512.0, g, 128, 0.5);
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

    /// Water finds its way out: ground that would hold a pool deeper than 5 cm stays under 0.5 %
    /// (lidar of a natural fan: 0.09 %).
    #[test]
    fn channels_never_run_uphill() {
        const N: usize = 128;
        for (k, share) in side_by_side(6, |k| {
            let (_, z) = patch(k as f64 * 700.0, 9000.0, fall([3.0, 5.0, 8.0][k % 3], k as f32 * 1.1), N, 1.0);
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

    /// Margin 2 cm, a tenth of the relief: the shared 8 x 8 lattice is coarser than a channel.
    #[test]
    fn mean_is_kept_and_edges_join() {
        for (k, (mean, step)) in side_by_side(24, |k| {
            let (x, y, g) = (k as f64 * 320.0, 3200.0, fall(7.0, k as f32));
            let mean = patch(x, y, g, 32, 1.0).0.iter().sum::<f32>() / 1024.0;
            let at = |x: f64, y: f64| relief(&Site::flat(x, y, g, Ground::Alluvium), SEED).dh;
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
    fn same_address_same_bits_and_the_weight_is_smooth() {
        let s = |x: f64, g: f32| Site::flat(x, 77.7, [g, 0.02], Ground::Alluvium);
        let there = relief(&s(1234.5, 0.1), SEED);
        assert_eq!(there.dh.to_bits(), std::thread::spawn(move || relief(&s(1234.5, 0.1), SEED)).join().unwrap().dh.to_bits());
        assert_ne!(there.dh, relief(&s(1234.5, 0.1), [1, 2, 3, 4]).dh);
        assert_eq!(relief(&Site::flat(5.0, 5.0, [0.0; 2], Ground::Alluvium), SEED).dh, 0.0);
        let w = |k: i32| weight(&s(0.0, k as f32 * 1e-3));
        assert!((0..400).all(|k| (w(k + 1) - w(k)).abs() < 0.06));
        assert!(w(0) == 0.0 && w(100) == 1.0 && w(300) == 0.0);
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
        let mut out = vec![0f32; n * n];
        let rows = n.div_ceil(4);
        std::thread::scope(|t| for (k, part) in out.chunks_mut(rows * n).enumerate() {
            let g = &g;
            t.spawn(move || for (c, o) in part.iter_mut().enumerate() {
                let (x, y) = (c % n, c / n + k * rows);
                let at = |a: f64| (a + 0.5) * dx;
                let i = (y * n + x) * 2;
                *o = relief(&Site::flat(x0 + at(x as f64), y0 - at(y as f64), [g[i], g[i + 1]], Ground::Alluvium), SEED).dh;
            });
        });
        std::fs::write(v("FANS_OUT"), out.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>()).unwrap();
    }
}
