//! No conifer of the tree map stands in a mountain lake or on ground its high stand reaches.
//! The map feeds the near and the far drawing, so both agree. Real terrain, lakes and rock.

use std::sync::Arc;

use stw_ecology::CommunityField;
use stw_terrain::Terrain;
use stw_trees_conifer_stand::{map::RockAt, near::{NearPlacement, TakenFn}, pass};
use stw_water_lakes::{Region, default_dir};

#[test]
fn no_conifer_stands_in_a_tarn() {
    let (Ok(lakes), Ok(terrain), Ok(field)) = (
        Region::open(&default_dir().join("m06")),
        Terrain::open_default(),
        CommunityField::load(&CommunityField::default_dir().join("wasatch")),
    ) else {
        eprintln!("skipped: no lakes, terrain or communities");
        return;
    };
    let (lakes, terrain, field) = (Arc::new(lakes), Arc::new(terrain), Arc::new(field));
    let count = |rule: bool, rock: bool, b: &stw_water_lakes::LakeBody| {
        let t = terrain.clone();
        let (octaves, crown_seed) = pass::seeds();
        let l = lakes.clone();
        let keep: TakenFn = Arc::new(move |p| {
            let (la, lo, h) = stw_planet_shape::ecef_to_geodetic(p);
            l.reaches(la.to_degrees(), lo.to_degrees(), h, 0.7)
        });
        let p = NearPlacement {
            field: field.clone(),
            forms: pass::forms_table(&|_| false, &[], 173.0, true),
            octaves,
            crown_seed,
            height_key: Arc::new(move |f, i, j| t.height_at_key(f, i, j, glam::DVec2::ZERO, 22).0),
            albedo: Arc::new(|_| None),
            // Slabs around a tarn are rock cells, which `taken` does not ask.
            rock: rock.then(|| Arc::new(|_, _, _| Some(RockAt { f: 0.4, on_rock: true, cover: Some(0.35), margin: Some(-3.0) })) as _),
            taken: None,
            keep_out: rule.then_some(keep),
        };
        let cells: Vec<usize> = (0..lakes.body.len()).filter(|&k| lakes.body[k] == b.id).collect();
        let mid = |f: &dyn Fn(usize) -> usize| cells.iter().map(|&k| f(k) as f64 + 0.5).sum::<f64>() / cells.len() as f64;
        let (lat, lon) = (lakes.north - mid(&|k| k / lakes.cols) * lakes.step_deg, lakes.west + mid(&|k| k % lakes.cols) * lakes.step_deg);
        let trees = p.trees_around(lat, lon, 300.0);
        let above = |month: u32| {
            trees
                .iter()
                .filter(|(q, _)| {
                    let (la, lo, h) = stw_planet_shape::ecef_to_geodetic(*q);
                    let (la, lo) = (la.to_degrees(), lo.to_degrees());
                    lakes.body_at(la, lo).is_some_and(|b| {
                        let s = b.surface_h(la, lo, month);
                        h < s && !b.is_spill(s - h, month)
                    })
                })
                .count()
        };
        (trees.len(), above(6), above(10))
    };
    let mut before = 0;
    for rock in [false, true] {
        for b in lakes.bodies.iter().filter(|b| b.grid.is_none() && b.bed_slope > 0.05) {
            let (all, june, october) = count(false, rock, b);
            let (kept, wet, _) = count(true, rock, b);
            eprintln!("{:<16} {} {all:>6} trees within 300 m, {june:>5} in the water in June, {october:>5} in October; with the rule {kept:>6} and {wet}", b.name, if rock { "rock" } else { "soil" });
            before += june;
            assert_eq!(wet, 0, "{}", b.name);
            assert!(kept > 0 && kept <= all);
        }
    }
    assert!(before > 0, "no tree near any tarn: the test proves nothing");
}
