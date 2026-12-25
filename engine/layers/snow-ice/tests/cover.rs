//! Rule 4 for the sub-data cover: over a footprint-sized patch, the mean cover equals the
//! cell's ground fraction F at every footprint (the coarse view and the fine view agree).

use stw_procgen_core::noise3::{LatticePoint3, gnoise3};
use stw_snow_ice::{GNOISE3_RMS, Octaves, SHED, SLOPE_FULL_DEG, SLOPE_START_DEG, cover_fine};

/// Points on a 2 km patch of a horizontal plane near Twin Peaks (ECEF metres).
fn patch(n: usize, size_m: f64, salt: u64) -> Vec<[f64; 3]> {
    let base = [-1_862_000.0f64, -4_552_000.0, 4_134_000.0];
    let (lat, lon) = (40.58f64.to_radians(), -111.65f64.to_radians());
    let east = [-lon.sin(), lon.cos(), 0.0];
    let north = [-lat.sin() * lon.cos(), -lat.sin() * lon.sin(), lat.cos()];
    let mut s = 0x9e37_79b9_7f4a_7c15u64 ^ salt;
    let mut r = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s >> 11) as f64 / (1u64 << 53) as f64
    };
    (0..n)
        .map(|_| {
            let (a, b) = (r() * size_m, r() * size_m);
            std::array::from_fn(|k| base[k] + east[k] * a + north[k] * b)
        })
        .collect()
}

#[test]
fn gnoise3_rms() {
    let o = Octaves::new();
    let pts = patch(200_000, 5_000.0, 1);
    let w = 12; // 16 m cells: thousands of cells over the patch
    let ms: f64 = pts.iter().map(|p| (gnoise3(&LatticePoint3::from_metres(*p), w, &o.seed[6]).v as f64).powi(2)).sum::<f64>() / pts.len() as f64;
    let rms = ms.sqrt() as f32;
    eprintln!("gnoise3 rms {rms}");
    assert!((rms / GNOISE3_RMS - 1.0).abs() < 0.03, "measured {rms}, constant {GNOISE3_RMS}");
}

#[test]
fn mean_cover_equals_the_cell_fraction_at_every_footprint() {
    let o = Octaves::new();
    let pts = patch(60_000, 20_000.0, 2);
    let mut worst = 0.0f32;
    for foot in [0.02f32, 0.2, 1.0, 5.0, 30.0, 150.0, 1000.0] {
        let zs: Vec<(f32, f32)> = pts.iter().map(|p| o.z(&LatticePoint3::from_metres(*p), foot)).collect();
        for f in [0.1f32, 0.3, 0.5, 0.7, 0.9] {
            let mean = zs.iter().map(|&(z, k)| cover_fine(f, z, k, 1.0)).sum::<f32>() / zs.len() as f32;
            let err = mean - f;
            worst = worst.max(err.abs());
            eprintln!("foot {foot:7.2} m  F {f:.1}  mean {mean:.4}  err {err:+.4}");
        }
    }
    eprintln!("worst |mean - F| {worst:.4}");
    assert!(worst < 0.02, "{worst}");
}

/// snow-ice-0002: on steep ground the footprint mean is the shed expectation f (1 - SHED steep),
/// including fully covered cells (F = 1), which used to stay white on cliffs.
#[test]
fn steep_ground_mean_is_the_shed_expectation() {
    let o = Octaves::new();
    let pts = patch(40_000, 20_000.0, 3);
    let slope = 0.5 * (SLOPE_START_DEG + SLOPE_FULL_DEG);
    let cs = slope.to_radians().cos();
    let (c0, c1) = (SLOPE_START_DEG.to_radians().cos(), SLOPE_FULL_DEG.to_radians().cos());
    let steep = (c0 - cs) / (c0 - c1);
    let mut worst = 0.0f32;
    for foot in [0.2f32, 5.0, 150.0] {
        let zs: Vec<(f32, f32)> = pts.iter().map(|p| o.z(&LatticePoint3::from_metres(*p), foot)).collect();
        for f in [0.5f32, 1.0] {
            let want = f * (1.0 - SHED * steep);
            let mean = zs.iter().map(|&(z, k)| cover_fine(f, z, k, cs)).sum::<f32>() / zs.len() as f32;
            worst = worst.max((mean - want).abs());
            eprintln!("steep {steep:.2} foot {foot:6.1} F {f:.1} mean {mean:.4} want {want:.4}");
        }
    }
    assert!(worst < 0.02, "{worst}");
}

/// Snow does not lie on the underside of an overhang, however much the cell holds.
#[test]
fn overhangs_hold_no_snow() {
    for f in [0.3f32, 1.0] {
        for cs in [-1.0f32, -0.5, -0.05, 0.0] {
            for z in [-1.0f32, 0.0, 1.0] {
                assert_eq!(cover_fine(f, z, 1.0, cs), 0.0, "F {f} n.up {cs} z {z}");
            }
        }
    }
    // Ledges on faces up to 80 degrees keep their share.
    let c80 = 80f32.to_radians().cos();
    assert!((cover_fine(1.0, 0.0, 0.0, c80) - (1.0 - SHED)).abs() < 1e-3);
}

/// Trees and lakes read the ground's own share: nothing is added without a storm, a storm only
/// whitens what was bare, and the shader's storm uses the same depth scale.
#[test]
fn the_share_others_read_is_the_grounds() {
    use stw_snow_ice::{STORM_COVER_M, ground_share};
    for f in [0.0f32, 0.37, 0.8, 1.0] {
        assert!((ground_share(f, 0.0) - f).abs() < 1e-6);
        let mut last = f;
        for mm in 1..200 {
            let s = ground_share(f, mm as f32 * 1e-3);
            assert!(s >= last && s <= 1.0);
            last = s;
        }
        assert!(last > 0.99);
    }
    assert!(include_str!("../shaders/snow.slang").contains(&format!("exp(-h / {STORM_COVER_M})")));
}
