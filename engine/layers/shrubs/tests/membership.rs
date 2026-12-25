//! Hard rule 3: which crowns exist. Near crowns are placed on the CPU (`near.rs`: the patch
//! noise at the crown's own foot), the rest per pixel in `shrubs.slang` (`patch_prob`: the noise
//! of the pixel's point plus its gradient times the offset, used up to 6 m away). Both compare
//! the same hash with their own float, so a crown is in one and not in the other wherever the
//! two floats straddle the hash.

use stw_procgen_core::noise3::{LatticePoint3, OctaveSeed3, gnoise3};
use stw_shrubs::{EDGE_HALF_WIDTH, GNOISE3_RMS};

fn cdf(z: f32) -> f32 {
    0.5 * ((0.851 * z).tanh() + 1.0)
}

/// Patch noise and its gradient per metre, both sides' sum over the octaves at a footprint under
/// 0.5 m (every octave kept in full).
fn patch(p: [f64; 3]) -> [f32; 4] {
    static SEEDS: std::sync::OnceLock<Vec<(u32, f32, OctaveSeed3)>> = std::sync::OnceLock::new();
    let oct = SEEDS.get_or_init(|| stw_shrubs::pass::seeds().0);
    let lp = LatticePoint3::from_metres(p);
    let mut s = [0.0f32; 4];
    for (w, a, sd) in oct {
        let n = gnoise3(&lp, *w, sd);
        s[0] += a * n.v;
        (0..3).for_each(|k| s[k + 1] += a * n.d[k] * 256.0);
    }
    let sd = oct.iter().map(|o| o.1 * o.1).sum::<f32>().sqrt() * GNOISE3_RMS;
    s.map(|v| v / sd)
}

fn rnd(k: u32, stream: u32) -> f64 {
    (stw_procgen_core::pcg4d([k, stream, 0x686e, 1])[0] >> 8) as f64 / 16_777_216.0
}

/// Share of the crowns that the pixel and the CPU disagree on, for feet `reach` m from the
/// pixel's point, on ground half covered by patches (threshold 0).
fn disagree(reach: f64) -> f64 {
    let n = 4_000;
    let bad = (0..n)
        .filter(|&k| {
            // around the valley's foothills, ECEF
            let p = [-1_795_000.0 + 4_000.0 * rnd(k, 0), -4_508_000.0 + 4_000.0 * rnd(k, 1), 4_128_000.0 + 4_000.0 * rnd(k, 2)];
            let (c, a) = (2.0 * rnd(k, 3) - 1.0, std::f64::consts::TAU * rnd(k, 4));
            let s = (1.0 - c * c).sqrt();
            let off = [s * a.cos(), s * a.sin(), c].map(|x| x * reach);
            let z = patch(p);
            let pixel = z[0] + (0..3).map(|i| z[i + 1] * off[i] as f32).sum::<f32>();
            let foot = patch(std::array::from_fn(|i| p[i] + off[i]))[0];
            let hash = rnd(k, 5) as f32;
            (hash < cdf(pixel / EDGE_HALF_WIDTH)) != (hash < cdf(foot / EDGE_HALF_WIDTH))
        })
        .count();
    bad as f64 / n as f64
}

/// One unit in the last place of the noise moves almost no crown: the float itself is not the
/// trouble, the extrapolation is.
#[test]
fn one_ulp_of_the_noise_moves_almost_no_crown() {
    let n = 20_000u32;
    let bad = (0..n)
        .filter(|&k| {
            let p = [-1_795_000.0 + 4_000.0 * rnd(k, 0), -4_508_000.0 + 4_000.0 * rnd(k, 1), 4_128_000.0 + 4_000.0 * rnd(k, 2)];
            let (z, hash) = (patch(p)[0], rnd(k, 5) as f32);
            (hash < cdf(z / EDGE_HALF_WIDTH)) != (hash < cdf(z.next_up() / EDGE_HALF_WIDTH))
        })
        .count();
    println!("one ulp: {bad} of {n} crowns");
    assert!(bad <= 2, "{bad} of {n}");
}

#[test]
#[ignore = "bug: patch_prob extends the pixel's noise by its gradient up to 6 m: 13 % of the crowns differ at 1 m, 30 % at 2 m, 44 % at 6 m (01:02, 20,000 crowns, half cover)"]
fn pixels_and_cpu_agree_on_the_crowns_that_exist() {
    let share = [0.0, 0.5, 1.0, 2.0, 3.0, 4.0, 6.0].map(|r| (r, disagree(r)));
    println!("crowns the pixel and the CPU disagree on, by distance (m): {share:.3?}");
    assert_eq!(share[0].1, 0.0);
    assert!(share.iter().all(|s| s.1 < 0.02), "{share:.3?}");
}
