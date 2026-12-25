//! procgen-core-0009 (CPU): 3D planet-fixed noise. Analytic derivatives, C1
//! across lattice planes and across the 2^32 wrap of shifted coordinates,
//! the f32 path against the f64 reference, value range, golden digest.

mod common;
use common::*;
use stw_procgen_core::LayerSeed;
use stw_procgen_core::noise3::*;

fn seed(w: u32) -> OctaveSeed3 {
    octave_seed3(&LayerSeed::new(GOLDEN_WORLD, 3, 1, 3), w, 0)
}

/// Unshifted coordinate whose shifted value is `target` (octave seed `s`).
fn unshift(target: [u32; 3], s: &OctaveSeed3) -> [u32; 3] {
    std::array::from_fn(|k| target[k].wrapping_sub(s.off.0[k]))
}

/// Sub-unit offsets that put the point at in-cell fractions `f` (shifted
/// coordinates `cs`), so a probe of +-h stays in one cell.
fn sub_for(cs: [u32; 3], f: [f64; 3], w: u32) -> [f64; 3] {
    let size = (1u64 << w) as f64;
    let mask = (1u64 << w) - 1;
    std::array::from_fn(|k| f[k] * size - ((cs[k] as u64 & mask) ^ (mask + 1) >> 1) as f64)
}

#[test]
fn derivatives_match_central_differences() {
    let mut rng = Rng::new(0xd3_0009);
    let mut worst = 0f64;
    for _ in 0..20_000 {
        let w = 1 + (rng.next() % 32) as u32;
        let s = seed(w);
        let size = (1u64 << w) as f64;
        let c = [rng.next() as u32, rng.next() as u32, rng.next() as u32];
        let f = [0.0; 3].map(|_: f64| 0.05 + 0.9 * rng.f64());
        let sub = sub_for(shifted(c, &s), f, w);
        let h = 1e-3 * size;
        let at = |k: usize, d: f64| {
            let mut q = sub;
            q[k] += d;
            gnoise3_ref(c, q, w, &s).v
        };
        let a = gnoise3_ref(c, sub, w, &s);
        for k in 0..3 {
            let cd = (at(k, h) - at(k, -h)) / (2.0 * h);
            worst = worst.max((a.d[k] - cd).abs() * size);
        }
    }
    println!("noise3 analytic vs central difference, max error per wavelength = {worst:.3e}");
    assert!(worst <= 1e-4, "{worst}");
}

#[test]
fn c1_across_lattice_planes_and_the_wrap() {
    // Each axis, both kinds of boundary: a lattice plane (shifted coordinate
    // (k + 1/2) S, where the cell changes) and the wrap of the shifted
    // coordinate at 2^32 (inside a cell). Limit from below (unit c - 1,
    // sub 1) against the point itself (unit c, sub 0).
    let mut rng = Rng::new(0xc1_0009);
    let (mut dv, mut dd) = (0f64, 0f64);
    for n in 0..30_000 {
        let w = 1 + (rng.next() % 32) as u32;
        let s = seed(w);
        let size = 1u64 << w;
        let axis = n % 3;
        let mut target = [rng.next() as u32, rng.next() as u32, rng.next() as u32];
        target[axis] = if n % 2 == 0 {
            // lattice plane: (k + 1/2) S, k random (mod 2^32)
            ((rng.next() << w) as u32).wrapping_add((size / 2) as u32)
        } else {
            0 // the wrap
        };
        let c = unshift(target, &s);
        let mut below = c;
        below[axis] = below[axis].wrapping_sub(1);
        let mut sub_b = [0.0; 3];
        sub_b[axis] = 1.0;
        let a = gnoise3_ref(below, sub_b, w, &s);
        let b = gnoise3_ref(c, [0.0; 3], w, &s);
        dv = dv.max((a.v - b.v).abs());
        for k in 0..3 {
            dd = dd.max((a.d[k] - b.d[k]).abs() * size as f64);
        }
    }
    println!(
        "noise3 jump across lattice planes and the wrap: value {dv:.3e}, derivative per wavelength {dd:.3e}"
    );
    assert!(dv <= 1e-12, "{dv}");
    assert!(dd <= 1e-9, "{dd}");
}

#[test]
fn f32_matches_f64_reference() {
    let mut rng = Rng::new(0xf3_0009);
    let (mut worst, mut worst_d) = (0f64, 0f64);
    for _ in 0..200_000 {
        let w = 1 + (rng.next() % 32) as u32;
        let s = seed(w);
        let p = LatticePoint3 {
            p: [rng.next() as i32, rng.next() as i32, rng.next() as i32],
            sub: [0; 3].map(|_| (rng.next() & 0xffff) as f32 / 65536.0),
        };
        let a = gnoise3(&p, w, &s);
        let r = gnoise3_ref(p.p.map(lattice_coord), p.sub.map(|x| x as f64), w, &s);
        worst = worst.max((a.v as f64 - r.v).abs());
        for k in 0..3 {
            worst_d = worst_d.max((a.d[k] as f64 - r.d[k]).abs() * (1u64 << w) as f64);
        }
    }
    println!(
        "noise3 CPU f32 vs f64: max value error {worst:.3e}, derivative per wavelength {worst_d:.3e}"
    );
    assert!(worst <= 1e-6, "{worst}");
    assert!(worst_d <= 1e-5, "{worst_d}");
}

#[test]
fn value_range_and_rms() {
    let mut rng = Rng::new(0xa3_0009);
    let (mut lo, mut hi, mut sum, mut sq) = (0f64, 0f64, 0f64, 0f64);
    let n = 400_000;
    for _ in 0..n {
        let w = 4 + (rng.next() % 20) as u32;
        let s = octave_seed3(&LayerSeed::new(rng.next(), 1, 1, 3), w, 0);
        let c = [rng.next() as u32, rng.next() as u32, rng.next() as u32];
        let sub = [rng.f64(), rng.f64(), rng.f64()];
        let v = gnoise3_ref(c, sub, w, &s).v;
        lo = lo.min(v);
        hi = hi.max(v);
        sum += v;
        sq += v * v;
    }
    let rms = (sq / n as f64).sqrt();
    println!(
        "noise3 range [{lo:.3}, {hi:.3}], mean {:.4}, rms {rms:.4}",
        sum / n as f64
    );
    assert!(lo >= -1.3 && hi <= 1.3 && hi > 0.8 && lo < -0.8);
    assert!((sum / n as f64).abs() < 0.005);
    assert!(
        (rms - 0.305).abs() < 0.005,
        "rms {rms} should match 2D (0.305)"
    );
}

#[test]
fn from_metres_round_trip() {
    let x = [-2_345_678.123_456, 4_567_890.987_654, 3_210_987.5];
    let p = LatticePoint3::from_metres(x);
    for (k, &xk) in x.iter().enumerate() {
        let back = (p.p[k] as f64 + p.sub[k] as f64) * UNIT3_M;
        assert!((back - xk).abs() < 1e-6, "{back} {xk}");
        assert!((0.0..1.0).contains(&p.sub[k]));
    }
}

/// The field repeats every 2^32 units (2^24 m), so any point has a place on the lattice. A
/// camera in orbit is farther out than the i32 range (8,389 km from the centre); its integers
/// anchor the points below it.
#[test]
fn points_beyond_the_i32_range_wrap() {
    let s = seed(14);
    let ground = [-1_795_000.25, -4_486_000.5, 4_147_000.125];
    let there = gnoise3(&LatticePoint3::from_metres(ground), 14, &s);
    for altitude in [1.0e6, 2.5e6, 3.6e7] {
        let r = ground.iter().map(|c| c * c).sum::<f64>().sqrt();
        let camera = ground.map(|c| (c * (1.0 + altitude / r)).round());
        let (cam, _) = split_metres(camera);
        // as the shaders do it: camera integers plus the offset to the point, in units
        let off: [f64; 3] = std::array::from_fn(|k| (ground[k] - camera[k]) / UNIT3_M);
        let p = LatticePoint3 {
            p: std::array::from_fn(|k| cam[k].wrapping_add(off[k].floor() as i64 as i32)),
            sub: off.map(|o| (o - o.floor()) as f32),
        };
        assert_eq!(gnoise3(&p, 14, &s), there, "camera {altitude} m up");
    }
}

#[test]
fn noise3_golden_digest_unchanged() {
    // Bit patterns of gradient indices and quantized f32 values on 10^5 fixed
    // samples: catches any change to the hash, offsets, gradients or seeds
    // (world content).
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/noise3_golden_digest.txt"
    );
    let ls = LayerSeed::new(GOLDEN_WORLD, GOLDEN_LAYER, GOLDEN_VERSION, 3);
    let mut words = Vec::new();
    for g in 0..100_000u32 {
        let p = sample_point3(g);
        let w = 1 + g % 32;
        let s = octave_seed3(&ls, w, 0);
        let r = gnoise3(&p, w, &s);
        words.push((r.v as f64 * 1e5).round() as i64 as u32);
        let gi = cell_grads3(shifted(p.p.map(lattice_coord), &s), w, &s);
        words.push((gi[0] | gi[7] << 4) as u32);
    }
    let line = format!("{:016x}\n", fnv1a64(words));
    if std::env::var("STW_BLESS").is_ok_and(|v| v == "1") {
        std::fs::write(path, &line).unwrap();
    }
    assert_eq!(
        line,
        std::fs::read_to_string(path).expect("run with STW_BLESS=1"),
        "noise3 golden changed"
    );
}
