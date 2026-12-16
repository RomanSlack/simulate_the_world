//! procgen-core-0005 (CPU): analytic derivatives, continuity across lattice
//! cell boundaries, the f32 path against the f64 reference, golden digest.

mod common;
use common::*;
use stw_procgen_core::LayerSeed;
use stw_procgen_core::noise::*;

fn seed(_face: u8, w: u32) -> OctaveSeed {
    octave_seed(&LayerSeed::new(GOLDEN_WORLD, 3, 1, 3), w, 0)
}

#[test]
fn derivatives_match_central_differences() {
    // Error normalized by the derivative scale 2^-w per unit (i.e. measured
    // per wavelength): |d_analytic - d_cd| * 2^w <= 1e-4.
    let mut rng = Rng::new(0xd0_0005);
    let mut worst = 0f64;
    for _ in 0..20_000 {
        let w = 1 + (rng.next() % 32) as u32;
        let size = (1u64 << w) as f64;
        let (i, j) = (rng.next() as u32, rng.next() as u32);
        // Keep the probe inside one lattice cell: fraction in [0.05, 0.95].
        let fx = 0.05 + 0.9 * rng.f64();
        let fy = 0.05 + 0.9 * rng.f64();
        let mask = (1u64 << w) - 1;
        let sub = [
            fx * size - ((i as u64 & mask) ^ (mask + 1) >> 1) as f64,
            fy * size - ((j as u64 & mask) ^ (mask + 1) >> 1) as f64,
        ];
        let s = seed(2, w);
        let h = 1e-3 * size;
        let at = |dx: f64, dy: f64| gnoise_ref(2, i, j, [sub[0] + dx, sub[1] + dy], w, s).v;
        let cdx = (at(h, 0.0) - at(-h, 0.0)) / (2.0 * h);
        let cdy = (at(0.0, h) - at(0.0, -h)) / (2.0 * h);
        let a = gnoise_ref(2, i, j, sub, w, s);
        worst = worst
            .max((a.d_di - cdx).abs() * size)
            .max((a.d_dj - cdy).abs() * size);
    }
    println!("max |analytic - central difference| per wavelength = {worst:.3e}");
    assert!(worst <= 1e-4, "{worst}");
}

#[test]
fn continuous_across_lattice_cell_boundaries() {
    let mut rng = Rng::new(0xc0_0005);
    let (mut worst64, mut worst32) = (0f64, 0f64);
    for _ in 0..20_000 {
        let w = 1 + (rng.next() % 31) as u32; // w = 32 has a single cell per face
        let k = 1 + rng.next() % ((1u64 << (32 - w)) - 1); // interior boundary index
        let b = ((k << w) - (1u64 << (w - 1))) as u32; // dual-lattice line in finest units
        let j = rng.next() as u32;
        let s = seed(1, w);
        // f64: the left cell evaluated exactly at its right edge (fraction 1)
        // equals the right cell at fraction 0.
        let left = gnoise_ref(1, b - 1, j, [1.0, 0.0], w, s);
        let right = gnoise_ref(1, b, j, [0.0, 0.0], w, s);
        worst64 = worst64.max((left.v - right.v).abs());
        // f32: just left of the boundary (sub = 1 - 2^-20, distance d = 2^-20
        // units) and exactly on it. The true change is at most |slope| x d.
        let d = 2f32.powi(-20);
        let l32 = gnoise(
            &LatticePoint {
                face: 1,
                i: b - 1,
                j,
                sub: [1.0 - d, 0.0],
            },
            w,
            s,
        );
        let r32 = gnoise(
            &LatticePoint {
                face: 1,
                i: b,
                j,
                sub: [0.0; 2],
            },
            w,
            s,
        );
        let slope = (l32.d_di.abs()).max(r32.d_di.abs()) as f64;
        worst32 = worst32.max(((l32.v - r32.v).abs() as f64 - slope * d as f64).max(0.0));
    }
    println!("boundary jump: f64 {worst64:.3e}, f32 beyond slope {worst32:.3e}");
    assert!(worst64 <= 1e-12);
    assert!(worst32 <= 1e-6);
}

#[test]
fn f32_path_matches_reference_on_cpu() {
    let mut rng = Rng::new(0xf3_0005);
    let mut worst = 0f64;
    for n in 0..200_000u64 {
        let w = 1 + (n % 32) as u32;
        let p = LatticePoint {
            face: (rng.next() % 6) as u8,
            i: rng.next() as u32,
            j: rng.next() as u32,
            sub: [
                (rng.next() & 0xffff) as f32 / 65536.0,
                (rng.next() & 0xffff) as f32 / 65536.0,
            ],
        };
        let s = seed(p.face, w);
        let a = gnoise(&p, w, s);
        let r = gnoise_ref(p.face, p.i, p.j, [p.sub[0] as f64, p.sub[1] as f64], w, s);
        worst = worst.max((a.v as f64 - r.v).abs());
    }
    println!("CPU f32 vs f64 max error = {worst:.3e} (amplitude 1)");
    assert!(worst <= 1e-6);
}

#[test]
fn value_range_and_zero_mean_plain() {
    let mut rng = Rng::new(0xa0_0005);
    let (mut lo, mut hi, mut sum) = (0f64, 0f64, 0f64);
    let n = 200_000;
    for _ in 0..n {
        let w = 4 + (rng.next() % 20) as u32;
        let s = octave_seed(&LayerSeed::new(rng.next(), 1, 1, 3), w, 0);
        let v = gnoise_ref(0, rng.next() as u32, rng.next() as u32, [0.0; 2], w, s).v;
        lo = lo.min(v);
        hi = hi.max(v);
        sum += v;
    }
    println!("range [{lo:.3}, {hi:.3}], mean {:.4}", sum / n as f64);
    assert!(lo >= -1.0001 && hi <= 1.0001 && hi > 0.8 && lo < -0.8);
    assert!((sum / n as f64).abs() < 0.005);
}

#[test]
fn noise_golden_digest_unchanged() {
    // Bit patterns of the f32 path on 10^5 fixed samples: catches any change
    // to the lattice hash, gradients or seeds (world content).
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/noise_golden_digest.txt"
    );
    let ls = LayerSeed::new(GOLDEN_WORLD, GOLDEN_LAYER, GOLDEN_VERSION, 3);
    let mut words = Vec::new();
    for g in 0..100_000u32 {
        let p = sample_point(g);
        let w = 1 + g % 32;
        let r = gnoise(&p, w, octave_seed(&ls, w, 0));
        // Hash only the gradient indices and rounded values so the digest is
        // independent of FMA contraction: quantize to 1e-5.
        words.push((r.v as f64 * 1e5).round() as i64 as u32);
        let cell = octave_cell(p.face, p.i, p.j, w, octave_seed(&ls, w, 0));
        words.push(cell.grad[3] as u32 | (cell.missing.map_or(4, |m| m) as u32) << 8);
    }
    let line = format!("{:016x}\n", fnv1a64(words));
    if std::env::var("STW_BLESS").is_ok_and(|v| v == "1") {
        std::fs::write(path, &line).unwrap();
    }
    assert_eq!(
        line,
        std::fs::read_to_string(path).expect("run with STW_BLESS=1"),
        "noise golden changed"
    );
}
