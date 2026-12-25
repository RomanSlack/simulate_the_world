//! Who draws the trees along a stream: trees-broadleaf places them where its level 21 field has the
//! ground, the stand draws a community unless `stand_steps_back` says it leaves it. Counted over
//! the whole mountain field and the loaded tree field; run with `--nocapture` for the areas.
//! Skipped without the ecology fields.
//!
//! The stand fades in from 600 to 1,000 m (`pass::NEAR_FADE_M`): nearer than that, ground that only
//! the stand draws has no tree.
use std::collections::{BTreeMap, BTreeSet};
use stw_ecology::{CommunityField, communities};
use stw_trees_broadleaf::{place::place, species};
use stw_trees_conifer_stand::pass;

const CANYON: &str = "Rocky Mountain Montane Riparian Systems";

fn load(name: &str) -> Option<CommunityField> {
    let dir = CommunityField::default_dir().join(name);
    CommunityField::load(&dir).map_err(|e| eprintln!("skipped: {}: {e}", dir.display())).ok()
}

/// The field trees are placed from, chosen as apps/stw engine.rs does: `STW_TREES_FIELD`, else
/// `valley`, with `dive` added while the groves are on.
fn tree_field() -> Option<CommunityField> {
    let mut f = match std::env::var_os("STW_TREES_FIELD") {
        Some(dir) => CommunityField::load(dir.as_ref()).map_err(|e| eprintln!("skipped: STW_TREES_FIELD: {e}")).ok()?,
        None => load("valley")?,
    };
    if stw_ecology::clones::groves_on() {
        f.merge(load("dive")?);
    }
    Some(f)
}

/// Per community id: does the stand draw it near the camera (its near flag as the shader reads it)?
fn stand_keeps() -> Vec<bool> {
    let forms = pass::forms_table(&species::stand_steps_back, &[], 172.0, true);
    (0..communities().len()).map(|id| forms[id * pass::FORM_STRIDE + 1][3] < 0.5).collect()
}

/// Per riparian community, km2 (level 20 cells): placed trees only, stand only, both, nobody.
/// `everywhere`: as if the tree field had level 21 for all of it.
fn owners(forest: &CommunityField, trees: &CommunityField, everywhere: bool) -> BTreeMap<u32, [f64; 4]> {
    let keeps = stand_keeps();
    let places: Vec<bool> = communities().iter().map(|c| c.cover_q16[0] > 0 && species::community_species(&c.name).is_some()).collect();
    let pages: BTreeSet<_> = [forest, trees].into_iter().filter_map(|f| f.state.get(&20)).flat_map(|s| s.keys.iter().copied()).collect();
    let mut out = BTreeMap::<u32, [f64; 4]>::new();
    for (face, pi, pj) in pages {
        let (x, y, _) = stw_planet_shape::cube::cell_metrics(stw_planet_shape::cube::CellKey::new(face as u8, 20, pi * 64, pj * 64));
        for n in 0..4096 {
            let (i, j) = (pi * 64 + n % 64, pj * 64 + n / 64);
            let far = forest.stored_state(20, face, i, j) & 1023;
            let id = if far == 1023 { trees.stored_state(20, face, i, j) & 1023 } else { far };
            let Some(c) = communities().get(id as usize).filter(|c| c.name.contains("Riparian")) else { continue };
            // Trees need a leaf with data under the cell.
            let leaf = everywhere || (0..4).any(|k| trees.stored_state(21, face, 2 * i + (k & 1), 2 * j + (k >> 1)) & 1023 != 1023);
            if far == 1023 && !leaf {
                continue; // neither layer has this ground (rim of the valley crop, about 0.1 km2)
            }
            let kind = match (leaf && places[c.id as usize], far != 1023 && keeps[c.id as usize]) {
                (true, false) => 0,
                (false, true) => 1,
                (true, true) => 2,
                (false, false) => 3,
            };
            out.entry(id).or_default()[kind] += x * y * 1e-6;
        }
    }
    out
}

fn sums(what: &str, forest: &CommunityField, trees: &CommunityField, everywhere: bool) -> BTreeMap<String, [f64; 4]> {
    println!("{what}, groves {}: km2 placed trees only | stand only | both | nobody", stw_ecology::clones::groves_on());
    let mut out = BTreeMap::<String, [f64; 4]>::new();
    for (id, a) in owners(forest, trees, everywhere) {
        let sum = out.entry(communities()[id as usize].name.clone()).or_default();
        (0..4).for_each(|k| sum[k] += a[k]);
    }
    for (name, a) in &out {
        println!("  {name:62} {:8.3} | {:8.3} | {:8.3} | {:8.3}", a[0], a[1], a[2], a[3]);
    }
    out
}

#[test]
fn every_canyon_stream_has_an_owner() {
    let (Some(forest), Some(trees)) = (load("wasatch"), tree_field()) else { return };
    let now = sums("the loaded field", &forest, &trees, false)[CANYON];
    assert_eq!(now[3], 0.0, "km2 of canyon streams that nobody draws");
    assert!(now[0] + now[2] > 2.0, "placed trees on {:.2} km2 of canyon streams: the loaded field shrank", now[0] + now[2]);
    // The rule of `stand_steps_back` fits a small tree field: it draws the overlap twice.
    let doubled = "both layers draw most canyon streams: the loaded field is large, let the stand step back again";
    assert!(now[2] < now[1], "{doubled}");
    // While the tree field is missing, the stand still has all it has with it.
    let empty = sums("no field", &forest, &CommunityField::default(), false)[CANYON];
    assert_eq!(empty[3], 0.0);
    assert!((empty[1] - now[1] - now[2]).abs() < 1e-6);
    // With level 21 everywhere nothing is bald, and the check above goes red.
    let full = sums("level 21 everywhere", &forest, &trees, true)[CANYON];
    assert!(full[3] == 0.0 && full[2] > full[1]);
}

/// Trees really stand on streams of the loaded field, no tree there a giant, and the stand has the
/// two streams outside it.
#[test]
fn canyon_streams_have_trees() {
    let (Some(forest), Some(trees)) = (load("wasatch"), tree_field()) else { return };
    let id_at = |f: &CommunityField, lat: f64, lon: f64| {
        let n = stw_planet_shape::ellipsoid::normal_from_geodetic(lat.to_radians(), lon.to_radians());
        let c = stw_planet_shape::cube::normal_to_key(n, 20).0;
        f.stored_state(20, c.face as u32, c.i, c.j) & 1023
    };
    // Little Cottonwood Creek, and a stream outside the valley and dive fields.
    for (lat, lon) in [(40.576_966, -111.796_167), (40.7346, -111.5603)] {
        let id = id_at(&forest, lat, lon) as usize;
        assert_eq!(communities()[id].name, CANYON, "{lat}, {lon}");
        assert!(stand_keeps()[id], "{lat}, {lon}: the stand steps back");
    }
    // The most wooded canyon stream page of the loaded field.
    let canyon: Vec<u32> = communities().iter().filter(|c| c.name == CANYON).map(|c| c.id as u32).collect();
    let set = &trees.state[&21];
    let count = |k: usize| set.data[k * set.page_words()..(k + 1) * set.page_words()].iter().filter(|&w| canyon.contains(&(w & 1023))).count();
    let best = (0..set.keys.len()).max_by_key(|&k| count(k)).unwrap();
    let (face, pi, pj) = set.keys[best];
    let n = stw_planet_shape::cube::finest_to_normal(face as u8, ((pi * 64 + 32) << 11) as u64, ((pj * 64 + 32) << 11) as u64);
    let (lat, lon) = stw_planet_shape::ellipsoid::geodetic_from_normal(n);
    let (lat, lon) = (lat.to_degrees(), lon.to_degrees());
    let found = place(&trees, lat, lon, 130.0, &|_: f64, _: f64| 1500.0);
    let tallest = found.iter().map(|t| t.height_m).fold(0.0, f32::max);
    let over_12 = found.iter().filter(|t| t.height_m > 12.0).count();
    println!("{lat:.5}, {lon:.5}: {} of 4096 cells canyon stream, {} trees within 130 m, {over_12} over 12 m, tallest {tallest:.1} m", count(best), found.len());
    // Water birch is planted in no other community; the oaks around do not count.
    let own = found.iter().filter(|t| t.species == species::WATER_BIRCH).count();
    assert!(own > 20, "{own} birches");
    let cottonwood = found.iter().filter(|t| [species::NARROWLEAF_COTTONWOOD, species::FREMONT_COTTONWOOD].contains(&t.species)).map(|t| t.height_m).fold(0.0, f32::max);
    assert!(cottonwood <= 14.0, "a cottonwood of {cottonwood:.1} m");
    assert!(tallest <= 14.5, "a tree of {tallest:.1} m"); // box elder, measured
}
