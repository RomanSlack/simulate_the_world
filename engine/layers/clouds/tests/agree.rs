//! Rule 4 for clouds: one cloud keeps its optical depth and its shadow in every form
//! (docs/research/agree-clouds-2026-12-25.md; the full tables come from examples/agree.rs).
mod common;
use stw_clouds::density::{CloudParams, density_at};
use stw_clouds::shadow::{MAX_FP_M, MAX_WIDEN, HALF_M, SIZE};
use stw_clouds::snapshot::{CloudColumn, LayerColumn};
use stw_planet_shape::ellipsoid::geodetic_to_ecef;

/// Mean optical depth and mean light lost straight down over 48 km.
fn field(cover: f64, base: f64, thick: f64, land: f64, fp: f64) -> (f64, f64) {
    let noise = common::noise();
    let p = CloudParams { fine_shapes: true, ..CloudParams::default() };
    let mut col = CloudColumn { land, ..CloudColumn::default() };
    col.layers[0] = LayerColumn {
        cover, cover_lod0: cover, base_m: base, top_m: base + thick, water_path_g_m2: 80.0,
        ..Default::default()
    };
    const N: usize = 40;
    const M: usize = 40;
    let (mut depth, mut lost) = (0.0, 0.0);
    for i in 0..N * N {
        let lat = 0.7086 + ((i / N) as f64 + 0.5) * 48_000.0 / N as f64 / 6.37e6;
        let lon = -1.9513 + ((i % N) as f64 + 0.5) * 48_000.0 / N as f64 / 6.37e6 / lat.cos();
        let mut tau = 0.0;
        for k in 0..M {
            let h = base + (k as f64 + 0.5) * thick / M as f64;
            let s = density_at(geodetic_to_ecef(lat, lon, h), lat, lon, h, &col, 0.0, fp, &p, noise);
            tau += f64::from(s.sigma_t_per_m) * thick / M as f64;
        }
        depth += tau;
        lost += 1.0 - (-tau).exp();
    }
    (depth / (N * N) as f64, lost / (N * N) as f64)
}

/// The map keeps no gaps inside a footprint, so its footprint has to stay below the clouds' size.
#[test]
fn shadow_is_as_dark_from_high_cameras() {
    let widest = (2.0 * HALF_M / f64::from(SIZE) * MAX_WIDEN).min(MAX_FP_M);
    for cover in [0.15, 0.35] {
        let near = field(cover, 2700.0, 2500.0, 1.0, 12.0).1;
        let map = field(cover, 2700.0, 2500.0, 1.0, widest).1;
        println!("cover {cover}: light lost {near:.3} near, {map:.3} in the widest map");
        assert!((near - map).abs() < 0.05, "cover {cover}: light lost {near:.3} near, {map:.3} in the widest map");
    }
}
