//! Integrate an isolated ice layer in a uniform column. Rotate the shear
//! without rotating the planet-fixed noise or the sampling lattice.
mod common;
use stw_clouds::density::{CloudParams, density_at};
use stw_clouds::snapshot::{CloudColumn, LayerColumn};
use stw_planet_shape::ellipsoid::geodetic_to_ecef;

fn sheet(u: f64, v: f64, footprint: f64) -> (f64, f64, f64) {
    let noise = common::noise();
    let p = CloudParams { fine_shapes: true, ..CloudParams::default() };
    let mut col = CloudColumn::default();
    col.layers[2] = LayerColumn {
        cover: 0.35, cover_lod0: 0.35, base_m: 9000.0, top_m: 11000.0,
        water_path_g_m2: 25.0, ice_fraction: 1.0, wind_u: u, wind_v: v,
        ..Default::default()
    };
    const N: usize = 144;
    let mut tau = vec![0.0; N * N];
    for y in 0..N {
        for x in 0..N {
            let lat = 0.35 + y as f64 * 0.00004;
            let lon = 1.0 + x as f64 * 0.00004 / lat.cos();
            for z in 0..32 {
                let h = 9000.0 + (z as f64 + 0.5) * 62.5;
                let pos = geodetic_to_ecef(lat, lon, h);
                let s = density_at(pos, lat, lon, h, &col, 0.0, footprint, &p, noise);
                tau[y*N+x] += f64::from(s.sigma_t_per_m) * 62.5;
            }
        }
    }
    let mut dx = 0.0;
    let mut dy = 0.0;
    for y in 0..N-1 {
        for x in 0..N-1 {
            let k = y*N+x;
            dx += (tau[k+1]-tau[k]).abs();
            dy += (tau[k+N]-tau[k]).abs();
        }
    }
    let n = (N*N) as f64;
    (tau.iter().sum::<f64>() / n, dx/n, dy/n)
}

#[test]
fn ice_structure_follows_vertical_shear() {
    let mut fine = [0.0; 3];
    for footprint in [60.0, 600.0] {
        let calm = sheet(0.0, 0.0, footprint);
        let east = sheet(8.0, 0.0, footprint);
        let north = sheet(0.0, 8.0, footprint);
        println!("{footprint} m optical depth, east and north differences: calm {calm:?}, east {east:?}, north {north:?}");
        assert!(east.1 < east.2 && north.2 < north.1);
        let means = [calm.0, east.0, north.0];
        if footprint == 60.0 {
            fine = means;
        } else {
            for (near, far) in fine.into_iter().zip(means) {
                assert!((near / far - 1.0).abs() < 0.08, "ice path {near} vs {far}");
            }
        }
    }
}

#[test]
fn stationary_low_deck_changes_shape_only_under_shear() {
    let noise = common::noise();
    let p = CloudParams { fine_shapes: true, ..CloudParams::default() };
    let mut col = CloudColumn::default();
    col.layers[0] = LayerColumn {
        cover: 0.92, cover_lod0: 0.92, base_m: 2800.0, top_m: 3800.0,
        water_path_g_m2: 70.0, ice_fraction: 0.5, ..Default::default()
    };
    col.layers[1].base_m = 3800.0;
    col.layers[1].top_m = 5800.0;
    let mut changed = 0;
    for i in 0..64 {
        let lat = 0.71;
        let lon = -1.95 + f64::from(i) * 0.0001;
        let pos = geodetic_to_ecef(lat, lon, 3250.0);
        let sample = |wind, time| {
            let mut c = col;
            c.layers[1].wind_u = wind;
            density_at(pos, lat, lon, 3250.0, &c, time, 20.0, &p, noise)
        };
        let start = sample(0., 0.);
        assert_eq!(start, sample(0., 120.));
        assert_eq!(start, sample(8., 0.));
        let moved = sample(8., 120.);
        assert_eq!(moved, sample(-8., -120.));
        if (moved.sigma_t_per_m - start.sigma_t_per_m).abs() > 1e-5 {
            changed += 1;
        }
    }
    println!("Stationary deck under shear, {changed}/64 samples changed");
    assert!(changed > 16);
}

#[test]
fn ice_sheet_preserves_path_through_layer_depth_and_lift() {
    use stw_clouds::density::sheet_sigma;
    for thickness in [80.0, 600.0, 2000.0, 9000.0] {
        for e in [0.05, 0.25, 1.0] {
            for lift in [-450.0, 0.0, 450.0] {
                for fp in [20.0, 250.0, 490.0] {
                    let step = thickness / 4096.0;
                    let tau: f64 = (0..4096).map(|i| {
                        let h = (f64::from(i) + 0.5) * step;
                        sheet_sigma(e, lift, h, 0.0, thickness, fp, 1.0, 0.0) * step
                    }).sum();
                    assert!((tau - 1.0).abs() < 1e-4, "{thickness} m, lift {lift}, fp {fp}: {tau}");
                }
            }
        }
    }
}

/// Ice layers in the analysis are often 4 to 8 km deep. Close up they hold sheets at most 2 km
/// deep; the unresolved form must not fill the whole layer (walls of cloud on the horizon) and
/// must keep the layer's mean optical depth.
#[test]
fn deep_ice_layers_keep_sheet_depth_far_away() {
    let noise = common::noise();
    let p = CloudParams { fine_shapes: true, ..CloudParams::default() };
    let mut col = CloudColumn::default();
    col.layers[2] = LayerColumn {
        cover: 0.35, cover_lod0: 0.35, base_m: 9000.0, top_m: 15000.0,
        water_path_g_m2: 25.0, ice_fraction: 1.0,
        ..Default::default()
    };
    let mut path = Vec::new();
    for (footprint, deepest) in [(60.0, 2000.0), (400.0, 2000.0), (800.0, 2000.0), (1500.0, 3000.0), (4000.0, 6000.0)] {
        let (mut top, mut tau) = (0f64, 0.0);
        for y in 0..64 {
            for x in 0..64 {
                let (lat, lon) = (0.35 + y as f64 * 0.0002, 1.0 + x as f64 * 0.0002);
                for z in 0..60 {
                    let h = 9000.0 + (z as f64 + 0.5) * 100.0;
                    let s = density_at(geodetic_to_ecef(lat, lon, h), lat, lon, h, &col, 0.0, footprint, &p, noise);
                    if s.sigma_t_per_m > 0.0 { top = top.max(h - 9000.0); }
                    tau += f64::from(s.sigma_t_per_m) * 100.0 / 4096.0;
                }
            }
        }
        println!("footprint {footprint} m: cloud up to {top} m above the base, mean optical depth {tau:.4}");
        assert!(top > 0.0 && top <= deepest, "footprint {footprint} m: cloud {top} m above the base");
        path.push(tau);
    }
    for t in &path {
        assert!((t / path[0] - 1.0).abs() < 0.12, "optical depth by footprint {path:?}");
    }
}

/// Broken high cloud is drawn thinner than its water path close up (ADR 0098). The unresolved form
/// must be as thin: at cover 0.35 it was 9 times thicker. Columns all over the globe, the same at
/// every footprint.
#[test]
fn cirrus_keeps_its_optical_depth_with_distance() {
    let noise = common::noise();
    let p = CloudParams { fine_shapes: true, ..CloudParams::default() };
    for cover in [0.1, 0.2, 0.35, 0.5, 0.6, 0.7, 0.8, 0.95] {
        for path in [6.0, 25.0] {
            let mut col = CloudColumn::default();
            col.layers[2] = LayerColumn {
                cover, cover_lod0: cover, base_m: 9000.0, top_m: 11000.0,
                water_path_g_m2: path, ice_fraction: 1.0, ..Default::default()
            };
            let tau = [20.0, 120.0, 250.0, 350.0, 500.0, 1000.0, 4000.0].map(|footprint| {
                let mut rng = common::Rng::new(7);
                let mut sum = 0.0;
                for _ in 0..6000 {
                    let (lat, lon, z0) = (0.2 + 0.6 * rng.f64(), 6.0 * rng.f64(), rng.f64());
                    for z in 0..40 {
                        let h = 9000.0 + (f64::from(z) + z0) * 50.0;
                        let s = density_at(geodetic_to_ecef(lat, lon, h), lat, lon, h, &col, 0.0, footprint, &p, noise);
                        sum += f64::from(s.sigma_t_per_m) * 50.0 / 6000.0;
                    }
                }
                sum
            });
            println!("cover {cover}, {path} g/m2: mean optical depth by footprint {tau:.4?}");
            for t in &tau {
                assert!((t / tau[0] - 1.0).abs() < 0.12, "cover {cover}, {path} g/m2: {tau:.4?}");
            }
        }
    }
}
