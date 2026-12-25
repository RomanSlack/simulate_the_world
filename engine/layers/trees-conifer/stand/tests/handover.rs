//! Tree cover on both sides of the broadleaf hand-over (docs/research/handover-audit.md):
//! placed trees up to `RADIUS_M` against the stand's cover beyond it, per community.
//! Prints a table with `--nocapture`; skipped without the June albedo index.
use stw_trees_conifer_stand::{JuneCommunity, pass};

#[test]
fn broadleaf_cover_near_and_far() {
    let root = std::env::var_os("STW_DATA").map_or("/data/stw".into(), std::path::PathBuf::from);
    let Ok(text) = std::fs::read_to_string(root.join("derived/terrain/albedo/v5-june/index.json")) else {
        eprintln!("no June albedo index: skipped");
        return;
    };
    let index: serde_json::Value = serde_json::from_str(&text).unwrap();
    let f = |v: &serde_json::Value| v.as_f64().unwrap() as f32;
    let june: Vec<JuneCommunity> = index["metrics"]["community_june_hls"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| JuneCommunity {
            id: r["id"].as_u64().unwrap() as u16,
            ndvi_p50: f(&r["ndvi_p10_p50_p90"][1]),
            median_rgb: [0, 1, 2].map(|c| f(&r["median_rgb"][c])),
        })
        .collect();
    let near = |n: &str| stw_trees_broadleaf::species::community_species(n).is_some();
    let forms = pass::forms_table(&near, &june, f(&index["centre_doy"]), true);
    println!("community | placed tree cover | stand cover (median pixel) | per pixel");
    let mut drawn = 0;
    for c in stw_ecology::table::communities().iter().filter(|c| near(&c.name)) {
        let row = c.id as usize * pass::FORM_STRIDE;
        let placed = c.cover_q16[stw_ecology::Stratum::Tree as usize] as f32 / 65536.0;
        println!("{:2} {:58} | {placed:.2} | {:.2} | {}", c.id, c.name, forms[row][3], forms[row + 2][3]);
        drawn += (placed > 0.0) as u32;
    }
    assert!(drawn > 0);
}
