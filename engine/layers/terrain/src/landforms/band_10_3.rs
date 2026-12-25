//! Ground at wavelengths of 10 to 3 m: how much relief a slope has there (band-10-3).
//!
//! The lidar's relief hardly changes from a slope of 0.25 to 0.7 and then grows four times to 1.1, where rock begins.
//! Today's `refine_noise` grows evenly with the slope and stops at 35 degrees: up to 1.8 times too rough on steep
//! soil, 2 to 4 times too smooth on rock. [`target`] is the measured amount that landforms and noise should reach
//! together, [`left`] what the noise should add beside the landforms. All of it outside the lidar: inside, the
//! survey holds this band (`held.rs`).
//!
//! No generator and no colour here, on purpose: two generators matched the numbers and looked wrong, and colour
//! does not follow the height at this size. `docs/research/bands/band-10-3.md` has both.

#[cfg(test)]
#[path = "site.rs"]
mod site;

fn line(at: &[(f32, f32)], x: f32) -> f32 {
    let k = (1..at.len() - 1).find(|&k| x < at[k].0).unwrap_or(at.len() - 1);
    let ((x0, y0), (x1, y1)) = (at[k - 1], at[k]);
    y0 + (y1 - y0) * ((x - x0) / (x1 - x0)).clamp(0.0, 1.0)
}

/// RMS height (m) of wavelengths from 3.2 to 9.6 m (difference of Gaussians, sigma = wave / 5) on natural ground
/// of this slope, soil and rock together. Medians of 64 m lidar tiles in the fit windows, averaged over fans,
/// foothills and mountains. Under a slope of 0.2 the kind of ground decides more than the slope: fans have
/// 0.038 m, foothills 0.049, mountain benches 0.087.
pub fn target(slope: f32) -> f32 {
    line(&[(0.025, 0.009), (0.075, 0.024), (0.15, 0.054), (0.25, 0.053), (0.35, 0.075), (0.45, 0.066), (0.55, 0.068), (0.65, 0.082),
           (0.75, 0.103), (0.85, 0.201), (0.95, 0.329), (1.1, 0.498), (1.35, 0.656), (1.7, 0.787)], slope)
}

/// RMS height (m) of the same band that `refine_noise` draws today (terrain.slang, height.rs; test `noise_of_today`).
pub fn today(slope: f32) -> f32 { 0.153 * (slope / 0.7).clamp(0.1, 1.0) }

/// RMS height (m) the noise should add where the landforms already have `forms` in this band. Scale the octaves of
/// 4 to 10 m by `left / today`, at most 1: over a slope of 0.8 the rest is rock, which stronger noise turns into lumps.
pub fn left(slope: f32, forms: f32) -> f32 {
    let t = target(slope);
    (t * t - forms * forms).max(0.0).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::site::{hash, unit};
    const N: usize = 384;

    /// The octaves of `refine_noise` over a level-19 page (cells of 16.4 m) at full amplitude, on a 1 m grid. The same
    /// amplitudes and the same kind of noise (quintic, unit gradients), other seeds.
    fn noise(run: u32) -> Vec<f32> {
        let grad = |i: i64, j: i64, k: u32| { let a = unit(hash([7, 8, 9, run], 0, k, i as u32, j as u32, 0)[0]) * std::f32::consts::TAU; [a.cos(), a.sin()] };
        let fade = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
        let mut h = vec![0.0f32; N * N];
        for k in 0..6u32 {
            let lam = 16.4 / (1u32 << k) as f32;
            let amp = 0.047 * (lam / 1.41).powf(1.07) / 0.2157; // RMS of this noise; the engine divides its own by its own, 0.305
            for (c, h) in h.iter_mut().enumerate() {
                let (x, y) = ((c % N) as f32 / lam + 0.37, (c / N) as f32 / lam + 0.71);
                let (i, j) = (x.floor(), y.floor());
                let (x, y) = (x - i, y - j);
                let d = |a: i64, b: i64| { let g = grad(i as i64 + a, j as i64 + b, k); g[0] * (x - a as f32) + g[1] * (y - b as f32) };
                let (u, v) = (fade(x), fade(y));
                *h += amp * ((d(0, 0) * (1.0 - u) + d(1, 0) * u) * (1.0 - v) + (d(0, 1) * (1.0 - u) + d(1, 1) * u) * v);
            }
        }
        h
    }
    fn blur(h: &[f32], s: f32) -> Vec<f32> {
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
    /// Away from the rim: RMS of the bands under 3.2 m, 3.2 to 5.5, 5.5 to 9.6, 3.2 to 9.6 and 9.6 to 28.8 m. Differences of Gaussians (sigma = wave / 5), the filters of the lidar's numbers.
    fn bands(h: &[f32]) -> [f32; 5] {
        let g = [3.2f32, 5.5, 9.6, 28.8].map(|w| blur(h, w / 5.0));
        let q = N / 6..N - N / 6;
        let (mut e, mut n) = ([0.0f64; 5], 0.0);
        for y in q.clone() { for x in q.clone() {
            let c = y * N + x;
            let b = [h[c] - g[0][c], g[0][c] - g[1][c], g[1][c] - g[2][c], g[0][c] - g[2][c], g[2][c] - g[3][c]];
            for k in 0..5 { e[k] += f64::from(b[k]).powi(2); }
            n += 1.0;
        } }
        e.map(|v| (v / n).sqrt() as f32)
    }

    /// Bands of the noise at full amplitude, over four seeds.
    fn full() -> [f32; 5] {
        let b: Vec<[f32; 5]> = (0..4).map(|k| bands(&noise(k))).collect();
        std::array::from_fn(|i| (b.iter().map(|v| v[i] * v[i]).sum::<f32>() / 4.0).sqrt())
    }

    /// Test windows ((E_km + N_km) % 3 == 0, never fitted): slope, tiles of 64 m, RMS (m) of the first five `bands`. Natural ground
    /// only: 0.5 m lidar (UGRC 2013) and 1 m lidar above 1,750 m (USGS). Rows from 0.85 on are all mountain.
    const TEST: [(f32, u32, [f32; 5]); 10] = [
        (0.25, 195, [0.018, 0.020, 0.036, 0.055, 0.200]), (0.35, 260, [0.023, 0.024, 0.042, 0.064, 0.271]), (0.45, 250, [0.024, 0.025, 0.042, 0.064, 0.260]),
        (0.55, 316, [0.027, 0.030, 0.052, 0.078, 0.271]), (0.65, 522, [0.031, 0.031, 0.051, 0.079, 0.228]), (0.75, 465, [0.041, 0.046, 0.082, 0.123, 0.396]),
        (0.85, 210, [0.063, 0.078, 0.147, 0.218, 0.681]), (0.95, 119, [0.101, 0.127, 0.248, 0.365, 1.086]), (1.1, 137, [0.132, 0.167, 0.322, 0.477, 1.464]),
        (1.35, 60, [0.185, 0.248, 0.464, 0.697, 1.937])];

    /// 20%: the fit and the test windows differ by up to 18% themselves. Gentler ground is left out because the law
    /// fails there: 1.26 times the test windows at a slope of 0.15 and 0.6 times at 0.075.
    #[test]
    fn law_holds_on_the_test_windows() {
        for (slope, _, want) in TEST {
            println!("slope {slope}: law {:.3}, lidar {:.3}", target(slope), want[3]);
            assert!((target(slope) / want[3] - 1.0).abs() < 0.20, "slope {slope}");
        }
    }

    #[test]
    fn noise_of_today() {
        let n = full();
        println!("noise at its full amplitude: {n:.3?}");
        for (slope, _, want) in TEST {
            let f = (slope / 0.7).clamp(0.1, 1.0);
            println!("slope {slope}: today over lidar {:.2?}", [0, 1, 2, 3, 4].map(|i| f * n[i] / want[i]));
            assert!((today(slope) / (f * n[3]) - 1.0).abs() < 0.05);
            if (0.4..0.7).contains(&slope) { assert!(today(slope) > 1.4 * want[3], "steep soil, slope {slope}"); }
            if slope > 0.9 { assert!(today(slope) < 0.5 * want[3], "rock, slope {slope}"); }
        }
    }

    #[test]
    fn landforms_and_noise_add_up() {
        for slope in [0.1, 0.4, 1.0] { for share in [0.0, 0.3, 0.9] {
            let forms = share * target(slope);
            assert!((forms.hypot(left(slope, forms)) / target(slope) - 1.0).abs() < 1e-3);
        } }
        assert_eq!(left(0.3, 1.0), 0.0);
        assert!((1..200).all(|k| (target(k as f32 * 0.01) - target((k - 1) as f32 * 0.01)).abs() < 0.013), "a jump in the law");
    }
}
