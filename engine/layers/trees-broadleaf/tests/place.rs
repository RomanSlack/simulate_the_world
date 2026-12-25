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

/// A field with the same two communities, half and half, within `reach_m` of a point.
fn even_field(n0: glam::DVec3, reach_m: f64, names: [&str; 2]) -> stw_ecology::CommunityField {
    let id = |name: &str| stw_ecology::communities().iter().position(|c| c.name.contains(name)).expect(name) as u32;
    let (c, _) = stw_planet_shape::cube::normal_to_key(n0, 21);
    let r = (reach_m / 3.0) as u32;
    let page = |v: u32| v / stw_ecology::PAGE;
    let mut keys = Vec::new();
    for pi in page(c.i - r)..=page(c.i + r) {
        keys.extend((page(c.j - r)..=page(c.j + r)).map(|pj| (c.face as u32, pi, pj)));
    }
    let word = id(names[0]) | id(names[1]) << 10 | 128 << 20;
    let data = vec![word; keys.len() * (stw_ecology::PAGE * stw_ecology::PAGE) as usize];
    let mut f = stw_ecology::CommunityField::default();
    f.state.insert(21, stw_ecology::PageSet { level: 21, words: 1, keys, data });
    f
}

/// A tree is a function of its own address (hard rule 3). Thresholds and grove radii once came
/// from the cell size under the camera, so some trees came and went with every new anchor cell.
#[test]
fn trees_do_not_depend_on_the_centre_of_the_placement() {
    use stw_planet_shape::ellipsoid::{WGS84, normal_from_geodetic};
    let at = |lat: f64| normal_from_geodetic(lat.to_radians(), (-111.86f64).to_radians());
    let field = even_field(at(40.70), 4000.0, ["Inter-Mountain Basins Montane Riparian", "Gambel Oak"]);
    let g = |_: f64, _: f64| 0.0;
    let r = 1500.0;
    let lats = [40.70, 40.711];
    let centres = lats.map(|l| WGS84.surface_from_normal(at(l)));
    let [a, b] = lats.map(|l| {
        let mut t = place(&field, l, -111.86, r, &g);
        t.retain(|t| centres.iter().all(|c| (t.base - *c).length() < r - 1.0));
        t
    });
    let keys = |t: &[stw_trees_broadleaf::place::Tree]| t.iter().map(|t| (t.key.cell.i, t.key.cell.j, t.key.index, t.species, t.look)).collect::<std::collections::BTreeSet<_>>();
    let (ka, kb) = (keys(&a), keys(&b));
    let odd = ka.symmetric_difference(&kb).count();
    eprintln!("{} trees in the overlap, {odd} in only one of the two placements", a.len());
    assert!(a.len() > 5000);
    assert_eq!(odd, 0);
}

/// The window of cells must hold the whole disc also where cells are sheared or not square.
#[test]
fn trees_fill_the_disc_in_every_direction() {
    use stw_planet_shape::cube::finest_to_normal;
    use stw_planet_shape::ellipsoid::{WGS84, geodetic_from_normal, normal_from_geodetic};
    let cell = |s: f64, t: f64| finest_to_normal(4, (s * 4294967296.0) as u64, (t * 4294967296.0) as u64);
    for n0 in [normal_from_geodetic(40.70f64.to_radians(), (-111.86f64).to_radians()), cell(0.11, 0.51), cell(0.05, 0.05)] {
        let (lat, lon) = geodetic_from_normal(n0);
        let r = 1500.0;
        let field = even_field(n0, 2.0 * r, ["Inter-Mountain Basins Montane Riparian"; 2]);
        let trees = place(&field, lat.to_degrees(), lon.to_degrees(), r, &|_: f64, _: f64| 0.0);
        let p0 = WGS84.surface_from_normal(n0);
        let east = glam::DVec3::Z.cross(n0).normalize();
        let north = n0.cross(east);
        let mut far = [0.0f64; 24];
        for t in &trees {
            let d = t.base - p0;
            let k = (d.dot(north).atan2(d.dot(east)) / std::f64::consts::TAU * 24.0).rem_euclid(24.0) as usize % 24;
            far[k] = far[k].max(d.length());
        }
        let least = far.iter().copied().fold(f64::MAX, f64::min);
        eprintln!("{:.2} {:.2}: farthest tree of the poorest direction at {least:.0} of {r} m", lat.to_degrees(), lon.to_degrees());
        assert!(least > r - 80.0);
    }
}
