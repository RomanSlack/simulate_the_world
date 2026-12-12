//! Placement: the cover-density inversion, and determinism on the Valley View field when
//! it is present ($STW_DATA/derived/ecology/field/v1/valley; skipped otherwise).
use stw_trees_broadleaf::place::{density_per_ha, place};

#[test]
fn riparian_density_follows_the_cover_inversion() {
    let d = density_per_ha();
    let rip = d.iter().find(|(n, _)| n == "Inter-Mountain Basins Montane Riparian Systems").expect("riparian community");
    // 13.5% cover (8847 / 65536), mean crown area of the riparian mix.
    use stw_trees_broadleaf::species::{SPECIES, community_species};
    let mix = community_species(&rip.0).unwrap();
    let ea: f64 = mix.iter().map(|&(s, w)| SPECIES[s as usize].mean_crown_area() as f64 * w as f64).sum::<f64>() / 1000.0;
    let want = -(1.0 - 8847.0 / 65536.0f64).ln() / ea * 1e4;
    assert!((rip.1 - want).abs() / want < 0.01, "{} vs {want}", rip.1);
}

#[test]
fn valley_placement_is_deterministic() {
    let dir = stw_ecology::CommunityField::default_dir().join("valley");
    let Ok(field) = stw_ecology::CommunityField::load(&dir) else {
        eprintln!("skipped: no field at {}", dir.display());
        return;
    };
    let g = |_: f64, _: f64| 1300.0;
    let a = place(&field, 40.701214, -111.858794, 400.0, &g);
    let b = place(&field, 40.701214, -111.858794, 400.0, &g);
    assert!(!a.is_empty());
    assert_eq!(a, b);
}
