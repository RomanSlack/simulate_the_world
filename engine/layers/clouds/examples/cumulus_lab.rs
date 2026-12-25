//! scout-clouds: writes the exact noise volumes, octave transforms, tables and snapshot nodes
//! around the Valley View standpoint, for offline (CPU) study of the cumulus shape.
//!
//! ```text
//! cumulus_lab dump OUT_DIR
//! ```

use std::path::Path;

use glam::DVec3;
use serde_json::json;
use stw_celestial::{EarthOrientation, SkyState, Tt};
use stw_clouds::noise::OctaveXf;
use stw_clouds::{CloudNoise, NP_WORLD_SEED, Snapshot, layer_seed};
use stw_planet_shape::geodetic_to_ecef;

const STAND: (f64, f64) = (40.701214, -111.858794);

fn oct(o: &OctaveXf) -> serde_json::Value {
    json!({"rot": o.rot, "ip": o.inv_period_m, "off": o.offset, "ch": o.channel, "amp": o.amp, "lam": o.lambda_m})
}

fn dump(out: &Path) {
    std::fs::create_dir_all(out).unwrap();
    let noise = CloudNoise::new(&layer_seed(NP_WORLD_SEED));
    std::fs::write(out.join("texels.bin"), &noise.texels).unwrap();
    std::fs::write(out.join("puffs.bin"), &noise.puffs).unwrap();
    let data = std::env::var("STW_DATA").unwrap_or_else(|_| "/data/stw".into());
    let root = Path::new(&data).join("derived/clouds/snapshots");
    let s = Snapshot::read_file(&root.join("era5-2012-06-25T21-blcu.stwc")).expect("snapshot");
    let (i0, j0, n) = (180usize, 980usize, 40usize);
    let pick = |v: &[f32]| -> Vec<f32> { (0..n * n).map(|k| v[(i0 + k / n) * 1440 + j0 + k % n]).collect() };
    let layers: Vec<_> = s
        .layers
        .iter()
        .map(|g| {
            json!({"cover": pick(&g.cover), "cover_lod0": pick(&g.cover_lod0), "off1": pick(&g.noise_offset[0]),
                "off2": pick(&g.noise_offset[1]), "base": pick(&g.base_m), "top": pick(&g.top_m),
                "wp": pick(&g.water_path_g_m2), "ice": pick(&g.ice_fraction), "u": pick(&g.wind_u), "v": pick(&g.wind_v)})
        })
        .collect();
    let pos = geodetic_to_ecef(STAND.0.to_radians(), STAND.1.to_radians(), 1300.0);
    let sun = |d: u32, h: u32, mi: u32| -> DVec3 {
        let t = Tt::from_utc(2012, 6, d, h, mi, 0.0);
        SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).expect("ephemeris").sun_dir_from(pos)
    };
    let meta = json!({
        "channel_mean": noise.channel_mean, "puff_mean": noise.puff_mean,
        "cover": noise.cover.iter().map(|l| l.iter().map(oct).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "erosion": noise.erosion.iter().map(|l| l.iter().map(oct).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "puff": noise.puff.iter().map(|l| l.iter().map(oct).collect::<Vec<_>>()).collect::<Vec<_>>(),
        "cdf_r": noise.cdf.iter().map(|c| c.r).collect::<Vec<_>>(),
        "cdf_v": noise.cdf.iter().map(|c| c.v.clone()).collect::<Vec<_>>(),
        "inv": noise.inv_cdf0,
        "win": {"i0": i0, "j0": j0, "n": n}, "land": pick(&s.land), "layers": layers,
        "pos": pos.to_array(), "sun21": sun(25, 21, 0).to_array(), "sun0145": sun(26, 1, 45).to_array(),
        "sun0115": sun(26, 1, 15).to_array(),
    });
    std::fs::write(out.join("meta.json"), meta.to_string()).unwrap();
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(String::as_str) {
        Some("dump") => dump(Path::new(&a[1])),
        _ => eprintln!("cumulus_lab dump OUT_DIR"),
    }
}
