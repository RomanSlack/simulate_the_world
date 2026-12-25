//! Placement: the cover-density inversion, and determinism on the Valley View field when
//! it is present ($STW_DATA/derived/ecology/field/v2/valley; skipped otherwise).
use stw_trees_broadleaf::place::{GROVE_COVER, WORLD_SEED, density_per_ha, genet_share, in_genet, place};

#[test]
fn grove_density_follows_the_cover_inversion() {
    let d = density_per_ha();
    let rip = d.iter().find(|(n, _)| n == "Inter-Mountain Basins Montane Riparian Systems").expect("riparian community");
    use stw_trees_broadleaf::species::{SPECIES, community_species};
    let mix = community_species(&rip.0).unwrap();
    let ea: f64 = mix.iter().map(|&(s, w)| SPECIES[s as usize].mean_crown_area() as f64 * w as f64).sum::<f64>() / 1000.0;
    let want = -(1.0 - GROVE_COVER).ln() / ea * 1e4;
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

/// The forest stand gives up its crowns near the camera in every community that
/// `community_species` claims, over the whole mountain field. This layer places trees only
/// where a level 21 field is loaded, so a claim it does not honour leaves a bald stream.
#[test]
fn canyon_streams_outside_the_valley_field_keep_their_crowns() {
    use stw_ecology::CommunityField;
    let dir = CommunityField::default_dir();
    let (Ok(trees), Ok(forest)) = (CommunityField::load(&dir.join("valley")), CommunityField::load(&dir.join("wasatch"))) else {
        eprintln!("skipped: no field at {}", dir.display());
        return;
    };
    // Big Cottonwood Creek at the mouth of its canyon
    let (lat, lon) = (40.610_687_f64, -111.834_501_f64);
    let n = stw_planet_shape::ellipsoid::normal_from_geodetic(lat.to_radians(), lon.to_radians());
    let c = stw_planet_shape::cube::normal_to_key(n, 20).0;
    let id = forest.stored_state(20, c.face as u32, c.i as u32, c.j as u32) & 1023;
    let name = &stw_ecology::communities()[id as usize].name;
    assert_eq!(name, "Rocky Mountain Montane Riparian Systems");
    let claimed = stw_trees_broadleaf::species::community_species(name).is_some();
    let placed = place(&trees, lat, lon, 150.0, &|_: f64, _: f64| 1500.0).len();
    assert!(!claimed || placed > 0, "the stand gives up {name}, and no tree is placed");
}
