//! ADR 0009 on the whole planet: the 3D noise has no seam where longitude, latitude or a cube
//! face wraps, and no direction of its own. (Lattice planes and the 2^32 wrap: noise3.rs. Normals
//! across the 12 cube edges: face_seams.rs.)

mod common;
use common::*;
use stw_procgen_core::LayerSeed;
use stw_procgen_core::noise3::*;

const R: f64 = 6_371_000.0;

fn noise(x: [f64; 3], w: u32, s: &OctaveSeed3) -> f64 {
    gnoise3(&LatticePoint3::from_metres(x), w, s).v as f64
}

fn on_sphere(lat: f64, lon: f64) -> [f64; 3] {
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    [R * la.cos() * lo.cos(), R * la.cos() * lo.sin(), R * la.sin()]
}

/// Largest jump of the noise over 1 mm steps, every octave from 1 m to 260 km.
fn jump(steps: impl Fn(f64) -> [f64; 3]) -> f64 {
    let ls = LayerSeed::new(GOLDEN_WORLD, 3, 1, 3);
    let mut worst = 0f64;
    for w in 8..=26 {
        let s = octave_seed3(&ls, w, 0);
        for k in -3..3 {
            worst = worst.max((noise(steps(k as f64), w, &s) - noise(steps(k as f64 + 1.0), w, &s)).abs());
        }
    }
    worst
}

#[test]
fn no_seam_at_the_date_line_the_poles_and_the_axes() {
    let mm = 1e-3f64;
    let mut worst = 0f64;
    // The date line and Greenwich (y changes sign), 90 E and 90 W (x), the equator (z).
    for lat in [-89.9, -61.0, -0.000_01, 0.0, 40.6, 75.0] {
        let step = (mm / (R * (lat as f64).to_radians().cos())).to_degrees();
        for lon in [180.0, 0.0, 90.0, -90.0] {
            worst = worst.max(jump(|k| {
                let l = lon + k * step;
                on_sphere(lat, if l > 180.0 { l - 360.0 } else { l })
            }));
        }
    }
    let step = (mm / R).to_degrees();
    for lon in [-180.0, -111.7, 0.0, 77.0] {
        worst = worst.max(jump(|k| on_sphere(k * step, lon)));
        // over the pole and down the far side
        for pole in [90.0, -90.0f64] {
            worst = worst.max(jump(|k| {
                let past = k * step;
                let lat = pole - pole.signum() * past.abs();
                on_sphere(lat, if past < 0.0 { lon } else { lon + 180.0 })
            }));
        }
    }
    println!("largest step over 1 mm at the wraps: {worst:.2e}");
    // 1 mm on the 1 m octave: slope at most about 5 per wavelength, so 0.005.
    assert!(worst < 0.006, "{worst}");
    // +180 and -180 are one meridian although y is +-1e-9 m there.
    let ls = LayerSeed::new(GOLDEN_WORLD, 3, 1, 3);
    for w in 1..=26 {
        let s = octave_seed3(&ls, w, 0);
        for lat in [-61.0, 0.0, 40.6] {
            let (a, b) = (noise(on_sphere(lat, 180.0), w, &s), noise(on_sphere(lat, -180.0), w, &s));
            assert!((a - b).abs() < 1e-6, "octave {w} at {lat}: {a} and {b}");
        }
    }
}

/// Mean squared difference over `d` wavelengths along a direction, relative to the variance.
fn structure(dir: [f64; 3], d: f64) -> f64 {
    let l = dir.iter().map(|x| x * x).sum::<f64>().sqrt();
    let (mut sum, n) = (0.0, 60_000);
    let mut rng = Rng::new(0xa15);
    for k in 0..n {
        let w = 6 + k % 16;
        let s = octave_seed3(&LayerSeed::new(k as u64, 5, 1, 3), w, 0);
        let p = [0.0; 3].map(|_: f64| (rng.f64() - 0.5) * 2.0 * R);
        let step = d * (1u64 << w) as f64 * UNIT3_M / l;
        sum += (noise(p, w, &s) - noise(std::array::from_fn(|i| p[i] + dir[i] * step), w, &s)).powi(2);
    }
    sum / n as f64 / (0.305 * 0.305)
}

#[test]
fn no_axis_or_sign_is_favoured() {
    let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let faces = [[1.0, 1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 0.0, 1.0], [1.0, 0.0, -1.0], [0.0, 1.0, 1.0], [0.0, 1.0, -1.0]];
    let bodies = [[1.0, 1.0, 1.0], [1.0, 1.0, -1.0], [1.0, -1.0, 1.0], [-1.0, 1.0, 1.0]];
    for d in [0.1, 0.25, 0.5, 1.0] {
        let run = |v: &[[f64; 3]]| v.iter().map(|&x| structure(x, d)).collect::<Vec<_>>();
        let (a, f, b) = (run(&axes), run(&faces), run(&bodies));
        println!("lag {d}: axes {a:.3?}\n  face diagonals {f:.3?}\n  body diagonals {b:.3?}");
        // Directions the cube's symmetry makes equal must be equal: no axis, no sign.
        for v in [&a, &f, &b] {
            let (lo, hi) = (v.iter().cloned().fold(f64::MAX, f64::min), v.iter().cloned().fold(0.0, f64::max));
            assert!(hi / lo < 1.05, "lag {d}: {v:.3?}");
        }
        // Between the kinds the cubic lattice may show, but little.
        let m = [&a, &f, &b].map(|v| v.iter().sum::<f64>() / v.len() as f64);
        let (lo, hi) = (m.iter().cloned().fold(f64::MAX, f64::min), m.iter().cloned().fold(0.0, f64::max));
        assert!(hi / lo < 1.35, "lag {d}: axes, face and body diagonals {m:.3?}");
    }
}

/// One point after another or on many threads in any order: the same bits.
#[test]
fn thread_count_and_order_change_nothing() {
    let ls = LayerSeed::new(GOLDEN_WORLD, 9, 2, 3);
    let n = 24_000u32;
    let at = |k: u32| gnoise3(&sample_point3(k), 1 + k % 32, &octave_seed3(&ls, 1 + k % 32, k % 3)).v.to_bits();
    let one: Vec<u32> = (0..n).map(at).collect();
    for threads in [2u32, 5, 16] {
        let parts: Vec<Vec<(u32, u32)>> = std::thread::scope(|s| {
            let jobs: Vec<_> = (0..threads).map(|t| s.spawn(move || (0..n).rev().filter(|k| k % threads == t).map(|k| (k, at(k))).collect())).collect();
            jobs.into_iter().map(|j| j.join().unwrap()).collect()
        });
        for (k, v) in parts.into_iter().flatten() {
            assert_eq!(v, one[k as usize], "point {k} on {threads} threads");
        }
    }
}
