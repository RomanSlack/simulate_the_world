//! Writes a block of liquid cumulus extinction (f32, 1/m, z then y then x) under one uniform weather
//! column, for tools/cloudstats/stats.py, which measures it like solver output.
//!   cu_block OUT.f32 [cover 0.2] [n 512] [nz 64] [dx 40] [seconds 0] [water_sat_m 0] [base_relief_m 420]
use stw_clouds::density::density_at;
use stw_clouds::snapshot::{CloudColumn, LayerColumn};
use stw_clouds::{CloudNoise, CloudParams, NP_WORLD_SEED, layer_seed};
use stw_planet_shape::geodetic_to_ecef;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize, d: f64| a.get(i).map_or(d, |s| s.parse().expect("number"));
    let (cover, n, nz, dx, t) = (num(1, 0.2), num(2, 512.0) as usize, num(3, 64.0) as usize, num(4, 40.0), num(5, 0.0));
    let noise = CloudNoise::new(&layer_seed(NP_WORLD_SEED));
    let p = CloudParams { fine_shapes: true, water_sat_m: num(6, 0.0) as f32, base_relief_m: num(7, 420.0) as f32, ..Default::default() };
    let base = 4200.0;
    let mut col = CloudColumn { land: 1.0, ..Default::default() };
    col.layers[0] = LayerColumn { cover, cover_lod0: cover, base_m: base, top_m: base + 2600.0, water_path_g_m2: 100.0, ..Default::default() };
    let (lat0, lon0) = (40.70_f64.to_radians(), -111.86_f64.to_radians());
    let mut out = vec![0f32; n * n * nz];
    let threads = 6;
    std::thread::scope(|s| {
        for (k0, part) in out.chunks_mut(n * n * nz.div_ceil(threads)).enumerate() {
            let (noise, p, col) = (&noise, &p, &col);
            s.spawn(move || {
                for (i, v) in part.iter_mut().enumerate() {
                    let i = i + k0 * n * n * nz.div_ceil(threads);
                    let (x, y, z) = (i % n, i / n % n, i / (n * n));
                    let h = base + (z as f64 + 0.5) * dx;
                    let (lat, lon) = (lat0 + y as f64 * dx / 6.366e6, lon0 + x as f64 * dx / (6.386e6 * lat0.cos()));
                    *v = density_at(geodetic_to_ecef(lat, lon, h), lat, lon, h, col, t, dx, p, noise).sigma_t_per_m;
                }
            });
        }
    });
    std::fs::write(&a[0], bytemuck::cast_slice::<f32, u8>(&out)).expect("write");
}
