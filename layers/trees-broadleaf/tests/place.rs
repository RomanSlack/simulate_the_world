//! Placement: the cover-density inversion, and determinism on the Valley View field when
//! it is present ($STW_DATA/derived/ecology/field/v2/valley; skipped otherwise).
use stw_trees_broadleaf::place::{WORLD_SEED, density_per_ha, genet_share, in_genet, place};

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
    // 1.5 km: from field v2 (ecology-0009) the standpoint has no oak; Mill Creek riparian is 0.6 to 1 km south.
    let a = place(&field, 40.701214, -111.858794, 1500.0, &g);
    let b = place(&field, 40.701214, -111.858794, 1500.0, &g);
    assert!(!a.is_empty());
    assert_eq!(a, b);
}

/// Oak stems stand only inside genets at a raised density: the share of ground inside
/// genets must match the expectation the density is raised by, or the mean cover drifts.
#[test]
fn genet_share_matches_its_expectation() {
    use stw_planet_shape::cube::{CellKey, cell_metrics, normal_to_key};
    use stw_planet_shape::ellipsoid::normal_from_geodetic;
    let n0 = normal_from_geodetic(40.70f64.to_radians(), (-111.86f64).to_radians());
    let (c, _) = normal_to_key(n0, 22);
    let (dx, dy, _) = cell_metrics(CellKey::new(c.face, 22, c.i, c.j));
    let pls = stw_procgen_core::LayerSeed::placement(WORLD_SEED, stw_procgen_core::layer_id("ecology").unwrap(), 1);
    let unit = dx / 1024.0;
    // 400 x 400 points on a 5 m grid (2 km square).
    let step = (5.0 / unit) as u32;
    let (i0, j0) = ((c.i << 10) - 200 * step, (c.j << 10) - 200 * step);
    let mut inside = 0u32;
    for y in 0..400 {
        for x in 0..400 {
            inside += in_genet(&pls, c.face, i0 + x * step, j0 + y * step, unit) as u32;
        }
    }
    let got = inside as f64 / 160000.0;
    let want = genet_share(dx * dy);
    assert!((got - want).abs() / want < 0.08, "measured {got:.4} vs expected {want:.4}");
}
