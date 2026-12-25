//! Snapshot decoding (`stw.clouds.snapshot/1`): f16 decoding, and the default-day ERA5 file
//! when it exists under $STW_DATA (pipeline/clouds/build_snapshot.py writes it; its Python
//! reader is the reference decoder).

mod common;
use common::*;
use stw_clouds::snapshot::{NLAT, NLON, Source, f16_to_f32};

#[test]
fn f16_decoding() {
    assert_eq!(f16_to_f32(0x0000), 0.0);
    assert_eq!(f16_to_f32(0x3c00), 1.0);
    assert_eq!(f16_to_f32(0xc000), -2.0);
    assert_eq!(f16_to_f32(0x7bff), 65504.0);
    assert_eq!(f16_to_f32(0x0001), 2f32.powi(-24)); // smallest subnormal
    assert_eq!(f16_to_f32(0x4b00), 14.0);
}

#[test]
fn real_snapshot_decodes_with_plausible_fields() {
    let Some(s) = real_snapshot() else {
        eprintln!("no ERA5 snapshot under $STW_DATA: skipped");
        return;
    };
    assert_eq!(s.source, Source::Era5);
    assert!(s.attribution.contains("Copernicus Climate Change Service"));
    let n = NLAT * NLON;
    let area: Vec<f64> = (0..NLAT)
        .flat_map(|i| std::iter::repeat_n((90.0 - 0.25 * i as f64).to_radians().cos(), NLON))
        .collect();
    let wsum: f64 = area.iter().sum();
    for (l, g) in s.layers.iter().enumerate() {
        assert_eq!(g.cover.len(), n);
        let mean = g.cover.iter().zip(&area).map(|(c, w)| *c as f64 * w).sum::<f64>() / wsum;
        let mut bad_order = 0usize;
        let mut cloudy = 0usize;
        for k in 0..n {
            assert!((0.0..=1.0).contains(&g.cover[k]));
            assert!((0.0..=1.0).contains(&g.ice_fraction[k]));
            assert!(g.water_path_g_m2[k] >= 0.0 && g.water_path_g_m2[k] < 10_001.0);
            assert!(g.wind_u[k].abs() < 150.0 && g.wind_v[k].abs() < 150.0);
            if g.cover[k] > 0.0 {
                cloudy += 1;
                if g.top_m[k] <= g.base_m[k] {
                    bad_order += 1;
                }
            }
        }
        println!("layer {l}: area-weighted cover {mean:.3}, {cloudy} cloudy nodes, {bad_order} with top <= base");
        assert!((0.05..0.8).contains(&mean));
        assert_eq!(bad_order, 0);
    }
    let land = s.land.iter().zip(&area).map(|(c, w)| *c as f64 * w).sum::<f64>() / wsum;
    println!("land fraction {land:.3}");
    assert!((0.25..0.35).contains(&land));
}

/// A copy that stopped early says so, with both lengths.
#[test]
fn a_snapshot_that_was_cut_short_says_so() {
    let mut b = vec![0u8; 90];
    b[..4].copy_from_slice(b"STWC");
    for (at, v) in [(4, 1u16), (6, 90), (8, NLON as u16), (10, NLAT as u16)] {
        b[at..at + 2].copy_from_slice(&v.to_le_bytes());
    }
    b[12..15].copy_from_slice(&[stw_clouds::snapshot::N_LAYERS as u8, 1, 1]);
    b[72..80].copy_from_slice(&100u64.to_le_bytes());
    b.extend([0; 60]);
    let e = stw_clouds::Snapshot::from_bytes(&b).err().unwrap().to_string();
    assert!(e.contains("cut short") && e.contains("150 bytes") && e.contains("190"), "{e}");
}
