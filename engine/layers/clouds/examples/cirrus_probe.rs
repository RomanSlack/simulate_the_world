//! Mean optical depth of broken high cloud by cover and footprint, over random places: the table behind
//! `CIRRUS_MEAN` (density.rs), which lets the far sheet carry what the near one shows (rule 4).
use stw_clouds::density::{CIRRUS_TAU, CloudParams, density_at, layer_tau};
use stw_clouds::snapshot::{CloudColumn, LayerColumn};
use stw_clouds::{CloudNoise, NP_WORLD_SEED, layer_seed};
use stw_planet_shape::ellipsoid::geodetic_to_ecef;

fn main() {
    let noise = CloudNoise::new(&layer_seed(NP_WORLD_SEED));
    let p = CloudParams { fine_shapes: true, ..CloudParams::default() };
    const N: u32 = 30_000;
    for cover in [0.03, 0.06, 0.1, 0.15, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9] {
        for path in [6.0, 25.0, 90.0] {
            let mut col = CloudColumn::default();
            col.layers[2] = LayerColumn { cover, cover_lod0: cover, base_m: 9000.0, top_m: 11000.0, water_path_g_m2: path, ice_fraction: 1.0, ..Default::default() };
            let tau = layer_tau(&col.layers[2], 0.0, &p);
            let mean = |fp: f64| -> f64 {
                (0..N).map(|i| {
                    // golden-angle spiral
                    let lat = (1.0 - (2.0 * f64::from(i) + 1.0) / f64::from(N)).asin();
                    let lon = (f64::from(i) * 2.399_963_229_728_653).rem_euclid(std::f64::consts::TAU);
                    (0..40).map(|k| {
                        let h = 9000.0 + (f64::from(k) + 0.5) * 50.0;
                        f64::from(density_at(geodetic_to_ecef(lat, lon, h), lat, lon, h, &col, 0.0, fp, &p, &noise).sigma_t_per_m) * 50.0
                    }).sum::<f64>()
                }).sum::<f64>() / f64::from(N)
            };
            let m = [60.0, 240.0, 600.0, 2000.0].map(mean);
            let thin_path = CIRRUS_TAU * (1.0 - (-tau / CIRRUS_TAU).exp());
            println!("cover {cover:.2} tau {tau:.2}: {m:.4?}  near over far {:.3}  near / (cover x thin path) {:.3}", m[0] / m[2], m[0] / (cover * thin_path));
        }
    }
}
