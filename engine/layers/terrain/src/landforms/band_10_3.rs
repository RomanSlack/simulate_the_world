//! Ground at wavelengths of 10 to 3 m: relief and colour from the same feature (band-10-3).
//!
//! Lumps, lobes and hollows of soil, turf and debris, too small for the survey outside the lidar and
//! too large for the soil material. One hashed kernel owns a bump and its colour, so the edge of a
//! patch lies where the ground bends. Rock is left to the `form-*` generators: [`weight`] is 0 there.
//! Measured numbers and limits: `docs/research/bands/band-10-3.md`.
//!
//! The kernel is (1 - r2)^2 (1 - 4 r2). Its integral is zero, so relief and tone have no mean of
//! their own. It is round: at this size the lidar's ground is as long across the fall as along it.
//! Cost of [`field`]: 9 cells with 2 pcg4d each and one square root.

#[path = "site.rs"]
#[cfg(not(feature = "in_crate"))]
mod site;
#[cfg(feature = "in_crate")]
use super::site;
use site::*;

const STREAM: u32 = 34 * 256;
/// Level of the kernels: cells of about 9 m, which draw waves of 5 to 12 m. A second level of 4.5 m cells doubled
/// the cost and moved no number by more than 0.007 m. Longer waves are band-30-10's, shorter ones band-3-1's.
const LEVEL: u32 = 20;
/// Makes the variance of `z` and `kind` 1 (test `unit_variance`).
const UNIT: f32 = 5.13;

/// What the features at a place add up to. Both have mean 0 and variance 1 and do not follow each other.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Field {
    /// Height: positive on lumps, negative in hollows.
    pub z: f32,
    /// What the same features are made of.
    pub kind: f32,
}

/// What a pixel of `fp` metres still shows of cells this wide (ADR 0010): all above 4 pixels, nothing under 2.
fn keep(cell: f32, fp: f32) -> f32 {
    let t = (0.5 * cell / fp.max(1e-6) - 1.0).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn field(s: &Site, seed: [u32; 4], fp: f32) -> Field {
    let [a, b] = s.metric;
    // the largest radius that 3 x 3 cells hold: the smaller height of the cell's parallelogram
    let area = (a[0] * b[1] - a[1] * b[0]).abs();
    let reach = area / (a[0] * a[0] + a[1] * a[1]).max(b[0] * b[0] + b[1] * b[1]).sqrt();
    let cell = 1.0 / (1u32 << (LEVEL - COARSE)) as f32;
    let r = reach * cell;
    let keep = keep(r, fp) * UNIT;
    let mut out = Field::default();
    if keep == 0.0 { return out; }
    for (ci, cj) in s.around(LEVEL) {
        let h = hash(seed, s.face, LEVEL, ci, cj, STREAM);
        let (u, v) = ((unit(h[0]) - 0.5) * cell, (unit(h[1]) - 0.5) * cell); // the centre, in its cell
        let d = s.from_cell(LEVEL, ci, cj);
        let d = [d[0] - u * a[0] - v * b[0], d[1] - u * a[1] - v * b[1]];
        let r2 = (d[0] * d[0] + d[1] * d[1]) / (r * r);
        if r2 < 1.0 {
            let k = keep * (1.0 - r2) * (1.0 - r2) * (1.0 - 4.0 * r2);
            // few strong ones, and lumps stronger than hollows
            let t = 2.0 * unit(h[2]) - 1.0;
            out.z += k * t * t * t * if t > 0.0 { 1.12 } else { 0.88 };
            out.kind += k * (2.0 * unit(h[3]) - 1.0) * 0.65;
        }
    }
    out
}

/// Where this generator speaks: everything but rock and ground over 35 to 42 degrees, where the lidar's
/// relief leaves the line of soil (0.09 m at a slope of 0.65, 0.24 m at 0.85).
pub fn weight(s: &Site) -> f32 {
    let t = ((s.slope() - 0.70) / 0.20).clamp(0.0, 1.0);
    (1.0 - t * t * (3.0 - 2.0 * t)) * (1.0 - s.rock.clamp(0.0, 1.0))
}

fn line(at: &[(f32, f32)], x: f32) -> f32 {
    let k = (1..at.len() - 1).find(|&k| x < at[k].0).unwrap_or(at.len() - 1);
    let ((x0, y0), (x1, y1)) = (at[k - 1], at[k]);
    y0 + (y1 - y0) * ((x - x0) / (x1 - x0)).clamp(0.0, 1.0)
}

/// RMS height of wavelengths from 3.2 to 9.6 m (m) that all ground of this slope has, rock and soil
/// together: medians of 2,777 tiles of 64 m in the fit windows of 1 m lidar. It is not proportional to
/// the slope: soil keeps 0.07 to 0.11 m from 11 to 33 degrees, and rock is five times rougher.
pub fn target(slope: f32) -> f32 {
    line(&[(0.0, 0.022), (0.025, 0.032), (0.075, 0.059), (0.15, 0.091), (0.25, 0.106), (0.35, 0.093), (0.45, 0.073), (0.55, 0.075),
           (0.65, 0.087), (0.75, 0.122), (0.85, 0.236), (0.95, 0.357), (1.1, 0.477), (1.35, 0.632), (1.7, 0.787)], slope)
}

/// The part of [`target`] that soil has. Over 33 degrees the tiles mix with rock: held level (estimate).
pub fn rms(slope: f32) -> f32 { target(slope.min(0.65)) }

/// Height of `z` = 1 that leaves 1 in the band after the filters the lidar went through (test `relief_of_the_test_windows`).
const THROUGH: f32 = 2.07;

/// Height before the cell mean is taken out. That mean is 4 to 5 mm RMS either way: where every vertex counts,
/// use this instead of [`relief`], which costs 65 times as much.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { field(s, seed, 0.0).z * THROUGH * rms(s.slope()) }

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), ..Relief::default() }
}

/// Spread of ln reflectance at these wavelengths, and how far it follows the height (-1 to 1).
pub const TONE_SD: f32 = 0.12;
pub const FOLLOWS: f32 = -0.3;

/// Factor on the ground's reflectance, mean 1 at every footprint `fp` (m). `z` is the height pattern in
/// units of its own RMS: `field().z` where this generator made the ground, the page's own band where the
/// lidar did.
pub fn tone(z: f32, kind: f32, sd: f32) -> f32 {
    let x = sd * (FOLLOWS * z + (1.0 - FOLLOWS * FOLLOWS).sqrt() * kind);
    (x - 0.5 * sd * sd).exp()
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: [u32; 4] = [11, 22, 33, 44];
    const N: usize = 384;
    const DX: f64 = 0.5;

    /// The generator on an even slope, 192 m square, from `x0`.
    fn grid(x0: f64, slope: f32, f: impl Fn(&Site) -> f32) -> Vec<f32> {
        (0..N * N).map(|c| f(&Site::flat(x0 + (c % N) as f64 * DX, (c / N) as f64 * DX, [0.6 * slope, 0.8 * slope], Ground::Till))).collect()
    }
    fn blur(h: &[f32], sigma_m: f32) -> Vec<f32> {
        let s = sigma_m / DX as f32;
        let r = (3.0 * s).ceil() as i32;
        let w: Vec<f32> = (-r..=r).map(|k| (-0.5 * (k as f32 / s).powi(2)).exp()).collect();
        let t: f32 = w.iter().sum();
        let pass = |h: &[f32]| -> Vec<f32> { // along x, then turned: twice gives both directions
            let mut o = vec![0.0; N * N];
            for y in 0..N { for x in 0..N {
                let mut a = 0.0;
                for k in -r..=r { a += w[(k + r) as usize] * h[y * N + (x as i32 + k).clamp(0, N as i32 - 1) as usize]; }
                o[x * N + y] = a / t;
            } }
            o
        };
        pass(&pass(h))
    }
    /// Away from the rim: RMS of the bands under 3.2 m, 3.2 to 5.5, 5.5 to 9.6, 3.2 to 9.6 and 9.6 to 28.8 m, then kurtosis and
    /// skewness of 3.2 to 9.6. Differences of Gaussians (sigma = wave / 5), the filters of the lidar's numbers.
    fn bands(h: &[f32]) -> [f32; 7] {
        let g = [3.2f32, 5.5, 9.6, 28.8].map(|w| blur(h, w / 5.0));
        let q = N / 6..N - N / 6;
        let (mut e, mut m3, mut m4, mut n) = ([0.0f64; 5], 0.0, 0.0, 0.0);
        for y in q.clone() { for x in q.clone() {
            let c = y * N + x;
            let b = [h[c] - g[0][c], g[0][c] - g[1][c], g[1][c] - g[2][c], g[0][c] - g[2][c], g[2][c] - g[3][c]].map(f64::from);
            for k in 0..5 { e[k] += b[k] * b[k]; }
            m3 += b[3].powi(3); m4 += b[3].powi(4); n += 1.0;
        } }
        let r = e.map(|v| (v / n).sqrt());
        let o = |k: usize| r[k] as f32;
        [o(0), o(1), o(2), o(3), o(4), (m4 / n / r[3].powi(4)) as f32, (m3 / n / r[3].powi(3)) as f32]
    }
    fn mean_of(x: impl Iterator<Item = f32>) -> f32 { let v: Vec<f32> = x.collect(); v.iter().sum::<f32>() / v.len() as f32 }

    #[test]
    fn same_place_same_bits_and_another_seed_another_ground() {
        let s = Site::flat(1234.5, 678.9, [0.2, 0.3], Ground::Colluvium);
        assert_eq!(raw(&s, SEED).to_bits(), raw(&s, SEED).to_bits());
        assert_ne!(raw(&s, SEED), raw(&s, [11, 22, 33, 45]));
    }

    #[test]
    fn cell_mean_is_zero_and_edges_join() {
        let (mut wrapped, mut plain) = (0.0f32, 0.0f32);
        for c in 0..40 {
            let at = |x: f64, y: f64| relief(&Site::flat(f64::from(c) * 32.0 + x, y, [0.3, 0.2], Ground::Till), SEED).dh;
            let m = mean_of((0..1024).map(|k| at(f64::from(k % 32) + 0.5, f64::from(k / 32) + 0.5)));
            let p = mean_of((0..1024).map(|k| raw(&Site::flat(f64::from(c) * 32.0 + f64::from(k % 32) + 0.5, f64::from(k / 32) + 0.5, [0.3, 0.2], Ground::Till), SEED)));
            wrapped += m * m / 40.0;
            plain += p * p / 40.0;
            for y in 0..32 {
                let y = f64::from(y) + 0.3;
                assert!((at(31.999, y) - at(32.001, y)).abs() < 0.002, "cell {c}, {y}");
            }
        }
        println!("cell means, RMS: {:.4} m with zero_mean, {:.4} without", wrapped.sqrt(), plain.sqrt());
    }

    /// The real cells are neither square nor even: no kernel may end outside the 3 x 3 cells.
    #[test]
    fn joins_on_a_skewed_metric() {
        let at = |x: f64, y: f64| raw(&Site { metric: [[36.0, 9.0], [-7.0, 33.0]], ..Site::flat(x, y, [0.3, 0.2], Ground::Till) }, SEED);
        for c in 0..400 { for y in 0..20 {
            let (e, y) = (f64::from(c) * 8.0, f64::from(y) * 1.7 + 0.1);
            assert!((at(e - 0.001, y) - at(e + 0.001, y)).abs() < 0.002, "edge {c}, {y}");
            assert!((at(y, e - 0.001) - at(y, e + 0.001)).abs() < 0.002, "edge {c}, {y}");
        } }
    }

    #[test]
    fn unit_variance() {
        let f: Vec<Field> = (0..60_000).map(|k| field(&Site::flat(f64::from(k % 300) * 1.7, f64::from(k / 300) * 1.7, [0.2, 0.0], Ground::Till), SEED, 0.0)).collect();
        let v = |g: &dyn Fn(&Field) -> f32| mean_of(f.iter().map(g));
        let (z, k, zk) = (v(&|f| f.z * f.z).sqrt(), v(&|f| f.kind * f.kind).sqrt(), v(&|f| f.z * f.kind));
        println!("z {z:.3} kind {k:.3} both {zk:.3} means {:.3} {:.3}", v(&|f| f.z), v(&|f| f.kind));
        assert!((z - 1.0).abs() < 0.06 && (k - 1.0).abs() < 0.06 && zk.abs() < 0.06);
        assert!(v(&|f| f.z).abs() < 0.03 && v(&|f| f.kind).abs() < 0.03);
    }

    /// Test windows of the 1 m lidar ((E_km + N_km) % 3 == 0, never fitted): slope, then median RMS (m) of the first five
    /// `bands`. 604 tiles of 64 m in 36 windows, `docs/research/bands/band-10-3.windows.json`.
    const TEST: [(f32, [f32; 5]); 8] = [
        (0.025, [0.011, 0.013, 0.024, 0.036, 0.082]), (0.075, [0.015, 0.020, 0.036, 0.055, 0.135]), (0.15, [0.021, 0.030, 0.062, 0.091, 0.307]),
        (0.25, [0.025, 0.034, 0.067, 0.100, 0.308]), (0.35, [0.028, 0.037, 0.076, 0.110, 0.366]), (0.45, [0.022, 0.027, 0.049, 0.073, 0.287]),
        (0.55, [0.025, 0.028, 0.054, 0.080, 0.289]), (0.65, [0.028, 0.033, 0.060, 0.092, 0.322])];

    /// Within 20% (25% for the halves): the fit and the test windows differ by up to 18% between themselves.
    /// The neighbours keep their bands: under a third of the power from 9.6 to 28.8 m. Under 3.2 m the filter lets a
    /// part of this band through, in the lidar too, so the bound there is the lidar's own number.
    #[test]
    fn relief_of_the_test_windows() {
        let mut bad = vec![];
        for (slope, want) in TEST {
            let b: Vec<[f32; 7]> = (0..4).map(|k| bands(&grid(f64::from(k) * 1000.0, slope, |s| raw(s, SEED)))).collect();
            let m = |i: usize| (b.iter().map(|v| v[i] * v[i]).sum::<f32>() / 4.0).sqrt();
            println!("slope {slope}: {:.3?} lidar {want:.3?} kurtosis {:.1} skew {:.2}", [0, 1, 2, 3, 4].map(m), mean_of(b.iter().map(|v| v[5])), mean_of(b.iter().map(|v| v[6])));
            for (i, off) in [(1, 0.25), (2, 0.25), (3, 0.20)] {
                if (m(i) / want[i] - 1.0).abs() > off { bad.push((slope, i, m(i), want[i])); }
            }
            if m(0) > want[0] { bad.push((slope, 0, m(0), want[0])); }
            if m(4) > 0.58 * want[4] { bad.push((slope, 4, m(4), want[4])); }
        }
        assert!(bad.is_empty(), "(slope, band, generator, lidar): {bad:?}");
    }

    #[test]
    fn tone_keeps_the_mean_at_every_distance() {
        for fp in [0.0, 0.5, 1.0, 1.5, 2.5, 5.0] {
            let m = mean_of((0..90_000).map(|k| {
                let f = field(&Site::flat(f64::from(k % 300) * 1.3, f64::from(k / 300) * 1.3, [0.3, 0.0], Ground::Till), SEED, fp);
                tone(f.z, f.kind, TONE_SD)
            }));
            assert!((m - 1.0).abs() < 0.01, "footprint {fp}: mean {m}");
        }
        assert_eq!(field(&Site::flat(3.0, 4.0, [0.3, 0.0], Ground::Till), SEED, 5.0), Field::default());
    }
}
