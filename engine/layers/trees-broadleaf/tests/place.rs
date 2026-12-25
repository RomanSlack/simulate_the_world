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

/// Aspen stems gather: counts of an inventory plot's four subplots vary more than chance (1.0).
/// Utah plots give 3.28 (360 plots, ecology README "Stands"). Plots here also cross glades and
/// grove edges, which raises the value, so this is a lower bound only.
#[test]
fn aspen_stems_gather_like_the_inventory() {
    if !stw_ecology::clones::groves_on() {
        return; // STW_ASPEN=0 plants none
    }
    use stw_ecology::stand::pattern::{Pt, plot_dispersion};
    let dir = stw_ecology::CommunityField::default_dir().join("dive");
    let Ok(field) = stw_ecology::CommunityField::load(&dir) else {
        eprintln!("skipped: no field at {}", dir.display());
        return;
    };
    // Butler Fork groves; every stem is kept within 460 + 230 m.
    let (lat, lon) = (40.632404, -111.642418);
    let trees = place(&field, lat, lon, 650.0, &|_: f64, _: f64| 2500.0);
    let n = stw_planet_shape::ellipsoid::normal_from_geodetic(lat.to_radians(), lon.to_radians());
    let east = glam::DVec3::new(-n.y, n.x, 0.0).normalize();
    let north = n.cross(east);
    let mid = stw_planet_shape::ellipsoid::WGS84.surface_from_normal(n);
    let pts: Vec<Pt> = trees
        .iter()
        .filter(|t| t.species == stw_trees_broadleaf::species::QUAKING_ASPEN && t.height_m >= 7.0)
        .map(|t| ((t.base - mid).dot(east) + 650.0, (t.base - mid).dot(north) + 650.0, t.height_m))
        .map(|(x, y, h)| Pt { x: x as f32, y: y as f32, h })
        .collect();
    let d = plot_dispersion(&pts, 1300.0, 1300.0);
    let mean_h = pts.iter().map(|p| p.h as f64).sum::<f64>() / pts.len() as f64;
    eprintln!("{} stems over 7 m, mean height {mean_h:.1} m, dispersion {d:.2}", pts.len());
    assert!(d > 2.5, "dispersion {d:.2}");
}

/// The camera's anchor cell moves by some 600 m at a time; no aspen of a stand (key index 4)
/// may move with it. The older single trees still differ, about one in ten thousand (their
/// density takes the cell area at the anchor).
#[test]
fn aspen_stems_do_not_depend_on_the_anchor() {
    let dir = stw_ecology::CommunityField::default_dir().join("dive");
    if !stw_ecology::clones::groves_on() {
        return; // STW_ASPEN=0 plants none
    }
    let Ok(field) = stw_ecology::CommunityField::load(&dir) else {
        eprintln!("skipped: no ecology field at {}", dir.display());
        return;
    };
    let flat = |_: f64, _: f64| 2500.0;
    let (a, b) = ((40.6290, -111.6420), (40.6335, -111.6405));
    let at = |(la, lo): (f64, f64)| stw_planet_shape::geodetic_to_ecef(la.to_radians(), lo.to_radians(), 2500.0);
    // Every stem stands within 690 m of the anchor (CLONE_THIN_M + ANCHOR_REACH_M).
    let shared = |c: (f64, f64)| -> std::collections::BTreeSet<_> {
        let trees = place(&field, c.0, c.1, 680.0, &flat);
        trees.iter().filter(|t| t.species == stw_trees_broadleaf::species::QUAKING_ASPEN && t.key.index == 4 && (t.base - at(a)).length() < 660.0 && (t.base - at(b)).length() < 660.0).map(|t| (t.key.words(), t.height_m.to_bits(), t.look)).collect()
    };
    let (x, y) = (shared(a), shared(b));
    eprintln!("{} aspens seen from both anchors", x.len());
    assert!(x.len() > 1000);
    let (gone, new): (Vec<_>, Vec<_>) = (x.difference(&y).collect(), y.difference(&x).collect());
    assert!(gone.is_empty() && new.is_empty(), "{} leave, {} come: {:?} {:?}", gone.len(), new.len(), &gone[..gone.len().min(4)], &new[..new.len().min(4)]);
}

/// The forest stand gives up its crowns near the camera in every community that
/// `community_species` claims, over the whole mountain field. This layer places trees only
/// where a level 21 field is loaded, so a claim it does not honour leaves a bald stream.
#[test]
fn canyon_streams_outside_the_valley_field_keep_their_crowns() {
    use stw_ecology::CommunityField;
    let dir = CommunityField::default_dir();
    let (Ok(mut trees), Ok(forest)) = (CommunityField::load(&dir.join("valley")), CommunityField::load(&dir.join("wasatch"))) else {
        eprintln!("skipped: no field at {}", dir.display());
        return;
    };
    // as the app loads them
    if stw_ecology::clones::groves_on() {
        trees.merge(CommunityField::load(&dir.join("dive")).unwrap());
    }
    // Little Cottonwood Creek in its canyon, and a stream outside both fields
    for (lat, lon) in [(40.576_966_f64, -111.796_167_f64), (40.7346, -111.5603)] {
        let n = stw_planet_shape::ellipsoid::normal_from_geodetic(lat.to_radians(), lon.to_radians());
        let c = stw_planet_shape::cube::normal_to_key(n, 20).0;
        let id = forest.stored_state(20, c.face as u32, c.i as u32, c.j as u32) & 1023;
        let name = &stw_ecology::communities()[id as usize].name;
        assert_eq!(name, "Rocky Mountain Montane Riparian Systems", "{lat}, {lon}");
        let claimed = stw_trees_broadleaf::species::community_species(name).is_some();
        let placed = place(&trees, lat, lon, 150.0, &|_: f64, _: f64| 1500.0).len();
        eprintln!("{lat}, {lon}: claimed {claimed}, {placed} trees placed");
        assert!(!claimed || placed > 0, "{lat}, {lon}: the stand gives up {name}, and no tree is placed");
    }
}
