//! `clouds.cover_vs_source` on a cell block (synthetic snapshot, so it runs without data; the
//! full-globe ERA5 run is `examples/cover_vs_source.rs`), the coverage tables' bias, and the
//! zero-mean band-limiting rule.

mod common;
use common::*;
use stw_clouds::CloudParams;
use stw_clouds::metrics::{cell_cover, mean_extinction};
use stw_clouds::snapshot::{NLON, Snapshot};

/// Interior cells of the calibrated block (one-cell margin, whose neighbours are uncalibrated).
fn interior() -> Vec<(usize, usize)> {
    let mut v = Vec::new();
    for i in BLOCK_ROWS.start + 1..BLOCK_ROWS.end - 1 {
        for j in BLOCK_COLS.start + 1..BLOCK_COLS.end - 1 {
            v.push((i, j));
        }
    }
    v
}

fn cover_errors(s: &Snapshot) -> [(f64, f64, f64); 3] {
    let noise = noise();
    let cells = interior();
    std::array::from_fn(|l| {
        let (mut mae, mut max, mut mae_b) = (0.0f64, 0.0f64, 0.0f64);
        for &(i, j) in &cells {
            let (p, b) = cell_cover(s, noise, l, i, j, 1000.0);
            let src = s.layers[l].cover[i * NLON + j] as f64;
            mae += (p - src).abs();
            max = max.max((p - src).abs());
            mae_b += (b - src).abs();
        }
        let n = cells.len() as f64;
        (mae / n, max, mae_b / n)
    })
}

#[test]
fn cover_vs_source_on_cell_block() {
    let raw = cover_errors(synthetic());
    let cal = cover_errors(synthetic_calibrated());
    for l in 0..3 {
        println!(
            "layer {l}: cover_vs_source over {} cells: uncalibrated MAE {:.4} max {:.4}; \
             calibrated MAE {:.4} max {:.4} (binary p >= 0.5: MAE {:.4})",
            interior().len(),
            raw[l].0,
            raw[l].1,
            cal[l].0,
            cal[l].1,
            cal[l].2
        );
        assert!(cal[l].0 <= 0.03 && cal[l].1 <= 0.10);
    }
}

/// The tables, not the cell sample: over 400,000 independent column points spread over the
/// globe, mean coverage equals the target fraction at every footprint.
#[test]
fn coverage_is_unbiased_over_the_globe() {
    let noise = noise();
    let mut rng = Rng::new(0xb1a5_0005);
    let pts: Vec<[f64; 3]> = (0..400_000)
        .map(|_| {
            let z = 2.0 * rng.f64() - 1.0;
            let t = std::f64::consts::TAU * rng.f64();
            let r = (1.0 - z * z).sqrt();
            [6.371e6 * r * t.cos(), 6.371e6 * r * t.sin(), 6.371e6 * z]
        })
        .collect();
    let mut worst = 0f64;
    for fc in [0.02, 0.1, 0.3, 0.5, 0.7, 0.9, 0.98] {
        for fp in [0.0, 1000.0, 3000.0, 6000.0, 20_000.0] {
            let m = pts.iter().map(|&x| noise.coverage(1, x, fc, fc, [0.0; 2], fp)).sum::<f64>() / pts.len() as f64;
            worst = worst.max((m - fc).abs());
        }
    }
    println!("coverage tables: worst |E[p] - fc| over 7 fractions x 5 footprints = {worst:.4}");
    assert!(worst <= 0.004);
}

/// Mean extinction over a coarse cell (1 x 1 deg, mid layer of the Wasatch cumulus field)
/// as octaves are added by footprint, on the uncalibrated and calibrated snapshot.
///
/// The gated coarse cell is aligned to snapshot cells (4 x 4 cells, 39.875 to 40.875 N,
/// 112.125 to 111.125 W): calibration makes each snapshot cell's mean exact, but a box that
/// cuts cells also sees the sub-cell realization of the 8 km octave, which no coarse
/// representation can know (unaligned box 40 to 41 N, 112.2 to 111.2 W: reported only).
#[test]
fn band_limiting_preserves_mean_extinction() {
    let noise = noise();
    let p = CloudParams::default();
    for (box_name, lat0, lon0, gated) in
        [("aligned", 39.875, -112.125, true), ("unaligned", 40.0, -112.2, false)]
    {
        let mut rng = Rng::new(0xba1d_0005);
        let pts: Vec<(f64, f64, f64)> = (0..200_000)
            .map(|_| (lat0 + rng.f64(), lon0 + rng.f64(), 4600.0 + 2400.0 * rng.f64()))
            .collect();
        for (name, s) in [("uncalibrated", synthetic()), ("calibrated", synthetic_calibrated())] {
            let fine = mean_extinction(s, noise, &p, &pts, 0.0);
            let mut worst = 0f64;
            let mut line = String::new();
            for fp in [100.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 40_000.0] {
                let m = mean_extinction(s, noise, &p, &pts, fp);
                let rel = m / fine - 1.0;
                worst = worst.max(rel.abs());
                line += &format!(" {fp:.0}m:{:+.3}%", 100.0 * rel);
            }
            println!(
                "{box_name} box, {name}: all octaves {fine:.5e} /m;{line}; worst {:.3}%",
                100.0 * worst
            );
            if gated && name == "calibrated" {
                assert!(worst <= 0.01, "band-limiting changed mean extinction by {worst}");
            }
        }
    }
}

/// The gated cumulus field covers the area the snapshot asks for and has fewer small lone clouds.
#[test]
fn cumulus_field_keeps_the_cover_without_lone_scraps() {
    let noise = common::noise();
    let (mut lone_old, mut lone_new) = (0, 0);
    for fc in [0.1, 0.3, 0.6] {
        let (mut old, mut new) = (0, 0);
        let n = 400_000;
        for i in 0..n {
            // golden-angle spiral over the sphere of density.rs R_COV
            let z = 1.0 - (2.0 * f64::from(i) + 1.0) / f64::from(n);
            let (s, c) = (f64::from(i) * 2.399_963_229_728_653).sin_cos();
            let r = (1.0 - z * z).sqrt();
            let x = [r * c, r * s, z].map(|v| v * stw_clouds::density::R_COV);
            let (ex, body) = noise.cumulus_excess(0, x, fc, [0.0; 2]);
            let full = noise.coverage_excess(0, x, fc, [0.0; 2]);
            new += i32::from(ex > 0.0);
            old += i32::from(full > 0.0);
            // cloud far outside the 8 + 4 km field's own outline
            lone_new += i32::from(ex > 0.0 && body < -0.05);
            lone_old += i32::from(full > 0.0 && body < -0.05);
        }
        let (old, new) = (f64::from(old) / f64::from(n), f64::from(new) / f64::from(n));
        println!("cover {fc}: full field {old:.4}, gated {new:.4}");
        assert!((new / fc - 1.0).abs() < 0.05, "cover {fc}: {new}");
    }
    println!("cloudy points outside the coarse outline: {lone_old} before, {lone_new} after");
    assert!(lone_new * 20 < lone_old);
}

/// The march skips every sample farther from a cumulus dome than the largest outward puff push.
#[test]
fn puff_push_stays_within_its_bound() {
    use stw_clouds::noise::{PUFF_AMP_M, PUFF_MAX_M};
    let n = common::noise();
    let push: f64 = PUFF_AMP_M
        .iter()
        .map(|amp| {
            let at = |t: &[u8]| (0..3).map(|c| amp[c] * (f64::from(t[c]) / 255.0 - n.puff_mean[c])).sum::<f64>();
            n.puffs.chunks_exact(4).map(at).fold(0.0, f64::max)
        })
        .sum();
    println!("largest outward puff push {push:.1} m, bound {PUFF_MAX_M} m");
    assert!(push <= PUFF_MAX_M && push > PUFF_MAX_M - 25.0);
}
