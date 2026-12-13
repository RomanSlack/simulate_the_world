//! Integrate an isolated ice layer in a uniform column. Rotate the shear
//! without rotating the planet-fixed noise or the sampling lattice.
mod common;
use stw_clouds::density::{CloudParams, density_at};
use stw_clouds::snapshot::{CloudColumn, LayerColumn};
use stw_planet_shape::ellipsoid::geodetic_to_ecef;

fn sheet(u: f64, v: f64) -> (f64, f64, f64) {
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
                let s = density_at(pos, lat, lon, h, &col, 0.0, 60.0, &p, noise);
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
    let calm = sheet(0.0, 0.0);
    let east = sheet(8.0, 0.0);
    let north = sheet(0.0, 8.0);
    println!("mean optical depth, east and north differences: calm {calm:?}, east {east:?}, north {north:?}");
    // Across-shear variation should dominate without adding an opaque veil.
    assert!(east.2 > 1.25 * east.1 && north.1 > 1.25 * north.2);
    for sheared in [east, north] {
        assert!((sheared.0 / calm.0 - 1.0).abs() < 0.1);
    }
}
