//! Who draws the trees along a stream: trees-broadleaf places them where its level 21 field
//! has the ground, the stand draws them everywhere else. Every riparian cell of the mountain
//! field must have exactly one of the two, with the groves on or off (`STW_ASPEN`), and also when
//! the field east of the valley is not there (missing or not loaded yet).
//! Run with `--nocapture` for the areas. Skipped without the ecology fields.
//!
//! Not covered: the stand fades in from 600 to 1,000 m (`pass::NEAR_FADE_M`), so nearer than that
//! a cell it owns has no tree at all.
use std::collections::BTreeMap;
use stw_ecology::{CommunityField, communities};
use stw_trees_broadleaf::{place::place, species::community_species};
use stw_trees_conifer_stand::pass;

fn load(name: &str) -> Option<CommunityField> {
    let dir = CommunityField::default_dir().join(name);
    CommunityField::load(&dir).map_err(|e| eprintln!("skipped: {}: {e}", dir.display())).ok()
}

/// The field trees-broadleaf places from, chosen as apps/stw engine.rs does: `STW_TREES_FIELD`, else
/// `valley`, with `dive` added while the groves are on.
fn tree_field() -> Option<CommunityField> {
    let mut f = match std::env::var_os("STW_TREES_FIELD") {
        Some(dir) => CommunityField::load(dir.as_ref()).map_err(|e| eprintln!("skipped: STW_TREES_FIELD: {e}")).ok()?,
        None => load("valley")?,
    };
    if stw_ecology::clones::groves_on() && let Some(east) = load("dive") {
        f.merge(east);
    }
    Some(f)
}

/// Communities whose near crowns the stand leaves to trees-broadleaf, as its shader reads them.
fn given_away() -> Vec<bool> {
    let forms = pass::forms_table(&|n: &str| community_species(n).is_some(), &[], 172.0, true);
    (0..communities().len()).map(|id| forms[id * pass::FORM_STRIDE + 1][3] > 0.5).collect()
}

/// Per community: km2 with one owner, with none, with both.
fn owners(forest: &CommunityField, trees: &CommunityField, wanted: &dyn Fn(&str) -> bool) -> BTreeMap<u32, [f64; 3]> {
    let given = given_away();
    let placed: Vec<bool> = communities().iter().map(|c| c.cover_q16[0] > 0 && community_species(&c.name).is_some()).collect();
    let set = &forest.state[&20];
    let mut out = BTreeMap::<u32, [f64; 3]>::new();
    for (key, page) in set.keys.iter().zip(set.data.chunks_exact(set.page_words())) {
        let (x, y, _) = stw_planet_shape::cube::cell_metrics(stw_planet_shape::cube::CellKey::new(key.0 as u8, 20, key.1 * 64, key.2 * 64));
        for (n, word) in page.iter().enumerate() {
            let id = word & 1023;
            let Some(c) = communities().get(id as usize).filter(|c| wanted(&c.name)) else { continue };
            let (i, j) = (key.1 * 64 + n as u32 % 64, key.2 * 64 + n as u32 / 64);
            // trees-broadleaf needs a leaf with data under the cell to place anything in it.
            let field = (0..4).any(|k| trees.stored_state(21, key.0, 2 * i + (k & 1), 2 * j + (k >> 1)) & 1023 != 1023);
            let count = !given[c.id as usize] as usize + (field && placed[c.id as usize]) as usize;
            out.entry(id).or_default()[[1, 0, 2][count]] += x * y * 1e-6;
        }
    }
    out
}

fn check(what: &str, forest: &CommunityField, trees: &CommunityField) -> Vec<String> {
    println!("{what}, groves {}: km2 with one owner | none | both", stw_ecology::clones::groves_on());
    let mut bad = Vec::new();
    for (id, a) in owners(forest, trees, &|n: &str| n.contains("Riparian") || community_species(n).is_some()) {
        let name = &communities()[id as usize].name;
        println!("  {id:3} {name:62} {:9.3} | {:9.3} | {:9.3}", a[0], a[1], a[2]);
        if name.contains("Riparian") && a[1] + a[2] > 0.0 {
            bad.push(format!("{what}: {id} {name}: {:.3} km2 without trees, {:.3} km2 drawn twice", a[1], a[2]));
        }
    }
    bad
}

#[test]
fn every_stream_has_one_owner() {
    let (Some(forest), Some(trees)) = (load("wasatch"), tree_field()) else { return };
    let mut bad = check("the field the app loads", &forest, &trees);
    // Before the field is there, and if the east is missing: the answer must not change.
    if stw_ecology::clones::groves_on() && let Some(valley) = load("valley") {
        bad.extend(check("valley field only", &forest, &valley));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The count above sees a field that shrinks: without its pages every claimed cell is bald.
#[test]
fn a_smaller_field_shows() {
    let (Some(forest), Some(trees)) = (load("wasatch"), tree_field()) else { return };
    let claimed = |n: &str| community_species(n).is_some();
    let sum = |f: &CommunityField| owners(&forest, f, &claimed).values().fold([0.0; 3], |s, a| [s[0] + a[0], s[1] + a[1], s[2] + a[2]]);
    let (full, empty) = (sum(&trees), sum(&CommunityField::default()));
    println!("claimed communities, km2 with one owner, none, both: {full:.1?} with the field, {empty:.1?} without");
    assert!(full[0] > 0.0 && empty[0] == 0.0 && (empty[1] - full[0] - full[1]).abs() < 1e-6);
}

/// The two streams of the audit, with the trees trees-broadleaf really places there.
#[test]
fn audited_streams() {
    let (Some(forest), Some(trees)) = (load("wasatch"), tree_field()) else { return };
    let given = given_away();
    let mut bad = Vec::new();
    for (lat, lon) in [(40.576_966_f64, -111.796_167_f64), (40.7346, -111.5603)] {
        let n = stw_planet_shape::ellipsoid::normal_from_geodetic(lat.to_radians(), lon.to_radians());
        let c = stw_planet_shape::cube::normal_to_key(n, 20).0;
        let id = forest.stored_state(20, c.face as u32, c.i, c.j) & 1023;
        let stand = !given[id as usize];
        let count = place(&trees, lat, lon, 150.0, &|_: f64, _: f64| 1500.0).len();
        println!("{lat}, {lon}: {} ({id}): stand {stand}, {count} trees placed within 150 m", communities()[id as usize].name);
        if stand == (count > 0) {
            bad.push(format!("{lat}, {lon}: stand {stand}, {count} trees placed"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
