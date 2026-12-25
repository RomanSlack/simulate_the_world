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
    let (dx, dy, angle) = cell_metrics(CellKey::new(c.face, 22, c.i, c.j));
    let area = dx * dy * angle.sin();
    let pls = stw_procgen_core::LayerSeed::placement(WORLD_SEED, stw_procgen_core::layer_id("ecology").unwrap(), 1);
    let unit = area.sqrt() / 1024.0;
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
    let want = genet_share(area);
    assert!((got - want).abs() / want < 0.08, "measured {got:.4} vs expected {want:.4}");
}

fn valley() -> Option<stw_ecology::CommunityField> {
    let dir = stw_ecology::CommunityField::default_dir().join("valley");
    let f = stw_ecology::CommunityField::load(&dir).ok();
    if f.is_none() {
        eprintln!("skipped: no field at {}", dir.display());
    }
    f
}

/// Trees of `place` around (lat, lon) that lie within `r` of (lat, lon) of `about`.
fn near(trees: &[stw_trees_broadleaf::place::Tree], about: (f64, f64), r: f64) -> Vec<(stw_procgen_core::ObjectKey, u8)> {
    use stw_planet_shape::ellipsoid::{WGS84, normal_from_geodetic};
    let p = WGS84.surface_from_normal(normal_from_geodetic(about.0.to_radians(), about.1.to_radians()));
    // Aspen stems also thin with the distance to the anchor, on purpose.
    let keep = |t: &&stw_trees_broadleaf::place::Tree| t.species != stw_trees_broadleaf::species::QUAKING_ASPEN && (t.base - p).length() < r;
    trees.iter().filter(keep).map(|t| (t.key, t.species)).collect()
}

/// The lattice axes meet at 104.5 degrees and one step is shorter than the other: the block
/// of cells must still hold the whole disc, or trees are missing at its edge in two directions.
#[test]
fn the_disc_is_complete_to_its_edge() {
    let Some(field) = valley() else { return };
    let at = (40.701214, -111.858794);
    let g = |_: f64, _: f64| 0.0;
    let r = 3000.0;
    let got = near(&place(&field, at.0, at.1, r, &g), at, r - 1.0);
    let want = near(&place(&field, at.0, at.1, r + 400.0, &g), at, r - 1.0);
    assert!(want.len() > 1000);
    assert_eq!(got.len(), want.len(), "trees missing at the edge of the disc");
}

/// Rule 3: which trees stand at a spot does not depend on where the camera's anchor is.
#[test]
fn trees_do_not_depend_on_the_anchor() {
    let Some(field) = valley() else { return };
    let (a, b) = ((40.701214, -111.858794), (40.701214, -111.835));
    let mid = (40.701214, -111.8469);
    let g = |_: f64, _: f64| 0.0;
    let (ta, tb) = (place(&field, a.0, a.1, 2600.0, &g), place(&field, b.0, b.1, 2600.0, &g));
    let (na, nb) = (near(&ta, mid, 1400.0), near(&tb, mid, 1400.0));
    assert!(na.len() > 300, "{}", na.len());
    let gone = na.iter().filter(|t| !nb.contains(t)).count() + nb.iter().filter(|t| !na.contains(t)).count();
    assert_eq!(gone, 0, "of {} trees differ between two anchors 2 km apart", na.len());
}
