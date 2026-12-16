//! Density cross-sections over the Wasatch for the gallery: west-east and south-north vertical
//! planes through Twin Peaks (40.66 N, 111.65 W), +-60 km, 0 to 14 km above the ellipsoid, at
//! footprints 100 m, 2 km and 8 km, plus a horizontal slice. Writes little-endian f32 arrays
//! and a JSON header to $STW_DATA/derived/clouds/xsection/ (plotted by
//! pipeline/clouds/plot_xsection.py).
//!
//! cargo run --release -p stw-clouds --example wasatch_xsection -- [snapshot.stwc] [dt_s]

use std::io::Write;

use glam::DVec3;
use stw_clouds::calibrate::calibrate;
use stw_clouds::{CloudNoise, CloudParams, NP_WORLD_SEED, Snapshot, cloud_density, layer_seed};
use stw_planet_shape::ellipsoid::geodetic_to_ecef;

const TP: (f64, f64) = (40.6609, -111.6466);
const HALF_KM: f64 = 60.0;
const NX: usize = 601;
const NZ: usize = 281;
const Z_TOP: f64 = 14_000.0;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let data: std::path::PathBuf =
        std::env::var_os("STW_DATA").map(Into::into).unwrap_or_else(|| "/data/stw".into());
    let path = args
        .get(1)
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| data.join("derived/clouds/snapshots/era5-2012-06-25T18.stwc"));
    let dt_s: f64 = args.get(2).map(|a| a.parse().unwrap()).unwrap_or(0.0);
    let mut s = Snapshot::read_file(&path).expect("read snapshot");
    let noise = CloudNoise::new(&layer_seed(NP_WORLD_SEED));
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(8);
    // Calibrate a 9 x 9 deg block around the Wasatch (rows 36 to 45 N, cols 116 to 107 W).
    let h = calibrate(&mut s, &noise, 180..217, 976..1013, 2, threads);
    println!("calibration (state, per-layer MAE/max/mean): {:.4?}", h.last());
    let p = CloudParams::default();
    let km_lat = 111.195;
    let km_lon = km_lat * TP.0.to_radians().cos();
    let out_dir = data.join("derived/clouds/xsection");
    std::fs::create_dir_all(&out_dir).unwrap();
    let mut header = Vec::new();
    let fps = [100.0, 2000.0, 8000.0];
    for (plane, dlat, dlon) in [("we", 0.0, 1.0), ("sn", 1.0, 0.0)] {
        for fp in fps {
            let mut buf = vec![0f32; NX * NZ];
            let rows_per = NZ.div_ceil(threads);
            std::thread::scope(|sc| {
                for (ci, chunk) in buf.chunks_mut(rows_per * NX).enumerate() {
                    let (s, noise, p) = (&s, &noise, &p);
                    sc.spawn(move || {
                        for (k, v) in chunk.iter_mut().enumerate() {
                            let (x, z) = (k % NX, ci * rows_per + k / NX);
                            let d = -HALF_KM + 2.0 * HALF_KM * x as f64 / (NX - 1) as f64;
                            let lat = TP.0 + dlat * d / km_lat;
                            let lon = TP.1 + dlon * d / km_lon;
                            let hgt = Z_TOP * z as f64 / (NZ - 1) as f64;
                            let pos: DVec3 = geodetic_to_ecef(lat.to_radians(), lon.to_radians(), hgt);
                            *v = cloud_density(pos, dt_s, fp, p, s, noise).sigma_t_per_m;
                        }
                    });
                }
            });
            let name = format!("{}-{plane}-fp{}.f32", s.id, fp as u32);
            let bytes: Vec<u8> = buf.iter().flat_map(|v| v.to_le_bytes()).collect();
            std::fs::write(out_dir.join(&name), bytes).unwrap();
            let max = buf.iter().cloned().fold(0f32, f32::max);
            println!("{name}: max sigma_t {max:.4} /m");
            header.push(format!(
                "{{\"file\":\"{name}\",\"plane\":\"{plane}\",\"footprint_m\":{fp},\"nx\":{NX},\"nz\":{NZ},\"half_km\":{HALF_KM},\"z_top_m\":{Z_TOP}}}"
            ));
        }
    }
    // Horizontal slice at 6,000 m, +-60 km, footprint 100 m.
    let mut buf = vec![0f32; NX * NX];
    let rows_per = NX.div_ceil(threads);
    std::thread::scope(|sc| {
        for (ci, chunk) in buf.chunks_mut(rows_per * NX).enumerate() {
            let (s, noise, p) = (&s, &noise, &p);
            sc.spawn(move || {
                for (k, v) in chunk.iter_mut().enumerate() {
                    let (x, y) = (k % NX, ci * rows_per + k / NX);
                    let de = -HALF_KM + 2.0 * HALF_KM * x as f64 / (NX - 1) as f64;
                    let dn = HALF_KM - 2.0 * HALF_KM * y as f64 / (NX - 1) as f64;
                    let lat = TP.0 + dn / km_lat;
                    let lon = TP.1 + de / km_lon;
                    let pos: DVec3 = geodetic_to_ecef(lat.to_radians(), lon.to_radians(), 6000.0);
                    *v = cloud_density(pos, dt_s, 100.0, p, s, noise).sigma_t_per_m;
                }
            });
        }
    });
    let name = format!("{}-h6000-fp100.f32", s.id);
    let bytes: Vec<u8> = buf.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(out_dir.join(&name), bytes).unwrap();
    header.push(format!(
        "{{\"file\":\"{name}\",\"plane\":\"h6000\",\"footprint_m\":100,\"nx\":{NX},\"nz\":{NX},\"half_km\":{HALF_KM}}}"
    ));
    let col = s.column(TP.0, TP.1);
    let layers: Vec<String> = col
        .layers
        .iter()
        .map(|c| {
            format!(
                "{{\"cover\":{:.3},\"base_m\":{:.0},\"top_m\":{:.0},\"wp_g_m2\":{:.1},\"ice\":{:.2}}}",
                c.cover, c.base_m, c.top_m, c.water_path_g_m2, c.ice_fraction
            )
        })
        .collect();
    let mut f = std::fs::File::create(out_dir.join(format!("{}-xsection.json", s.id))).unwrap();
    writeln!(
        f,
        "{{\"snapshot\":\"{}\",\"dt_s\":{dt_s},\"twin_peaks\":[{},{}],\"column\":[{}],\"arrays\":[{}]}}",
        s.id,
        TP.0,
        TP.1,
        layers.join(","),
        header.join(",")
    )
    .unwrap();
    println!("Twin Peaks column: {}", layers.join(" "));
}
