//! Trees of the map stand on the ground at their own stem (ADR 0090).
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use stw_ecology::pages::PageSet;
use stw_ecology::{CommunityField, communities};
use stw_planet_shape::cube::normal_to_key;
use stw_planet_shape::{ecef_to_geodetic, normal_from_geodetic};
use stw_trees_conifer_stand::map::{RockAt, TREE_LEVEL};
use stw_trees_conifer_stand::near::NearPlacement;
use stw_trees_conifer_stand::pass::{forms_table, seeds};

/// Ground with rounded ribs 1.5 m high every 13 m, as on the faces under Mount Olympus.
fn ribs(i: u64) -> f64 {
    2_600.0 + 1.5 * ((i % (1 << 22)) as f64 * 0.0021 / 13.0 * std::f64::consts::TAU).sin()
}

#[test]
fn bases_follow_ribs_narrower_than_two_cells() {
    let (lat, lon) = (40.66f64, -111.78f64);
    let level = 20; // the level the map reads
    let (k, _) = normal_to_key(normal_from_geodetic(lat.to_radians(), lon.to_radians()), level);
    let id = communities().iter().find(|c| c.name.contains("Spruce-Fir")).expect("a spruce-fir community").id as u32;
    let mut keys: Vec<(u32, u32, u32)> = (0..9u32).map(|n| (k.face as u32, k.i / 64 + n % 3 - 1, k.j / 64 + n / 3 - 1)).collect();
    keys.sort_unstable();
    let field = CommunityField {
        state: [(level, PageSet { level, words: 1, data: vec![id | id << 10 | 255 << 20; keys.len() * 4096], keys })].into(),
        cover: Default::default(),
        cover_table: Vec::new(),
    };
    let (octaves, crown_seed) = seeds();
    let place = NearPlacement {
        field: Arc::new(field),
        forms: forms_table(&|_| false, &[], 173.0, true),
        octaves,
        crown_seed,
        height_key: Arc::new(|_, i, _| ribs(i)),
        rock: Some(Arc::new(|_, _, _| Some(RockAt { f: 0.5, on_rock: true, cover: Some(0.4), margin: None }))),
        albedo: Arc::new(|_| None),
        taken: None,
    };
    let trees = place.trees_around(lat, lon, 150.0);
    assert!(trees.len() > 50, "{} trees", trees.len());
    let mut worst = 0f64;
    for (p, _) in &trees {
        let (la, lo, h) = ecef_to_geodetic(*p);
        let (key, _) = normal_to_key(normal_from_geodetic(la, lo), 32);
        worst = worst.max((h - ribs(key.i as u64)).abs());
    }
    eprintln!("{} trees, worst base {worst:.3} m off the ground", trees.len());
    assert!(worst < 0.02, "a base is {worst:.2} m off the ground");
}

/// At a cube face's edge the window reads no ground and grows no trees past the edge: the
/// coordinates there wrapped to the far side of the face, 9,000 km away.
#[test]
fn a_window_at_the_edge_of_a_face_stays_on_it() {
    let (level, side) = (20u8, 1u32 << TREE_LEVEL);
    let id = communities().iter().find(|c| c.name.contains("Spruce-Fir")).expect("a spruce-fir community").id as u32;
    let last = (1u32 << level) / 64 - 1;
    let keys: Vec<(u32, u32, u32)> = [0, 1, last - 1, last].iter().flat_map(|i| [(4, *i, 5_000), (4, *i, 5_001)]).collect();
    let field = CommunityField {
        state: [(level, PageSet { level, words: 1, data: vec![id | id << 10 | 255 << 20; keys.len() * 4096], keys })].into(),
        cover: Default::default(),
        cover_table: Vec::new(),
    };
    let (octaves, crown_seed) = seeds();
    let off = Arc::new(AtomicUsize::new(0));
    let count = off.clone();
    let place = NearPlacement {
        field: Arc::new(field),
        forms: forms_table(&|_| false, &[], 173.0, true),
        octaves,
        crown_seed,
        height_key: Arc::new(move |_, i, j| {
            count.fetch_add((i.max(j) >> 32 != 0) as usize, Relaxed);
            2_600.0
        }),
        rock: Some(Arc::new(|_, _, _| Some(RockAt { f: 0.5, on_rock: true, cover: Some(0.4), margin: None }))),
        albedo: Arc::new(|_| None),
        taken: None,
    };
    let j0 = 5_000 * 128 + 20;
    let low = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| place.trees(4, 0, j0, 64).trees.len())).unwrap_or(0);
    let high = place.trees(4, side - 64, j0, 128);
    let past = high.trees.iter().filter(|t| high.i0 + t.ci >= side).count();
    eprintln!("{low} trees at the low edge, {} at the high one, {past} of them past it, {} heights read off the face", high.trees.len(), off.load(Relaxed));
    assert!(low > 100 && high.trees.len() - past > 100);
    assert_eq!((past, off.load(Relaxed)), (0, 0));
}
