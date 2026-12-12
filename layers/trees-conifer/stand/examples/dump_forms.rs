//! Per community: ecology cover vs June NDVI cover, and the gap reflectance the rule-4 solve
//! leaves at the reference geometry (needs `$STW_DATA/derived/terrain/albedo/v3-june`).
use stw_trees_conifer_stand::*;
fn main() {
    let dir = std::env::var("STW_DATA").unwrap_or_else(|_| "/data/stw".into());
    let idx: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(format!("{dir}/derived/terrain/albedo/v3-june/index.json")).unwrap()).unwrap();
    let table = stw_ecology::table::cover_table();
    for row in idx["metrics"]["community_june_hls"].as_array().unwrap() {
        let id = row["id"].as_u64().unwrap() as usize;
        let name = row["name"].as_str().unwrap();
        if name == "water" { continue; }
        let ndvi = row["ndvi_p50"].as_f64().unwrap_or_else(|| row["ndvi_p10_p50_p90"][1].as_f64().unwrap()) as f32;
        let a: [f32; 3] = std::array::from_fn(|c| row["median_rgb"][c].as_f64().unwrap() as f32);
        let (f, thicket) = form_of(name);
        let c_eco = table.get(id).map_or(0.0, |q| woody_cover(q, thicket));
        let c_new = cover_from_ndvi(ndvi);
        let lat = 40.65f32.to_radians();
        let (g_old, k_old) = reference_gap(a, c_eco, &f, lat, 173.0);
        let (g_new, k_new) = reference_gap(a, c_new, &f, lat, 173.0);
        let rho = fit_crown_reflectance(a, c_new, &f, 173.0);
        let c_mix = unmix_cover(a, crown_reflectance(&f), &f, 173.0);
        let (g_mix, k_mix) = reference_gap(a, c_mix, &f, lat, 173.0);
        let fmt = |g: [f32; 3], k: bool| format!("[{:.3} {:.3} {:.3}]{}{}", g[0], g[1], g[2], if k { "K" } else { "" }, if gap_plausible(g) && !k { "" } else { " !" });
        println!("{id:>2} {:<40} {:<8} ndvi {ndvi:.2} a [{:.3} {:.3} {:.3}] eco c {c_eco:.2} gap {} | june c {c_new:.2} gap {} | rho [{:.3} {:.3} {:.3}] | unmix c {c_mix:.2} gap {}", &name[..name.len().min(40)], f.name, a[0], a[1], a[2], fmt(g_old, k_old), fmt(g_new, k_new), rho[0], rho[1], rho[2], fmt(g_mix, k_mix));
    }
}
