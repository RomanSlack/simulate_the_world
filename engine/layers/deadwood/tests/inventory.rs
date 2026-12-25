//! Placed dead wood against the inventory, and rule 3: nothing depends on the window or the order
//! of the trees.

use stw_deadwood::loads::LOADS;
use stw_deadwood::mesh::{Shape, VARIANTS};
use stw_deadwood::place::{Item, Kind, Stem, place, unit_m2};
use stw_procgen_core::pcg4d;

const I0: u64 = 2_900_000_000;
const J0: u64 = 1_700_000_000;
const KINDS: [Kind; 7] = [Kind::SpruceFir, Kind::DouglasFir, Kind::WhiteFir, Kind::Aspen, Kind::Cottonwood, Kind::Oak, Kind::Maple];

/// 344 stems per hectare over a square of 800 m, crowns covering half of the ground.
fn stand(kind: Kind) -> Vec<Stem> {
    let side = 366_000u32;
    (0..22_000u32)
        .map(|k| {
            let h = pcg4d([k, 11, 12, 13]);
            Stem { i: I0 as u32 - side / 2 + h[0] % side, j: J0 as u32 - side / 2 + h[1] % side, stem_r: 60, crown_r: 980, kind }
        })
        .collect()
}

fn slope(_: u8, i: u64, j: u64) -> Option<f64> {
    Some(2500.0 + (i as f64 - I0 as f64) * 0.0008 + (j as f64 - J0 as f64) * 0.0003)
}

/// Hills of 60 and 140 m, so the slope is another one under every log: on a plane a height rounded
/// in the window's own frame (a fault fixed on 2026-12-24) goes unnoticed.
fn hills(_: u8, i: u64, j: u64) -> Option<f64> {
    let (x, y) = ((i as f64 - I0 as f64) / 458.0, (j as f64 - J0 as f64) / 458.0);
    Some(2500.0 + 0.2 * x + 6.0 * (x / 22.0 + y / 40.0).sin() + 3.0 * (y / 9.5 - x / 31.0).sin())
}

fn is_log(i: &Item) -> bool {
    (Shape::LogBoughs as usize..=Shape::LogSunken as usize).contains(&i.shape())
}

#[test]
fn pieces_give_back_the_inventory() {
    let ha = unit_m2(4, I0 as i64, J0 as i64) * (458.0f64 * 500.0).powi(2) * 1e-4;
    println!("{ha:.1} ha");
    let mut off = Vec::new();
    for k in KINDS {
        let l = &LOADS[k as usize];
        let (_, items) = place(&slope, &stand(k), 4, I0, J0);
        let logs: Vec<_> = items.iter().filter(|i| is_log(i) && i.pos[0].abs() < 250.0 && i.pos[1].abs() < 250.0).collect();
        let ha = 25.0;
        let n = logs.len() as f32 / ha;
        let m = logs.iter().map(|i| i.pos[3]).sum::<f32>() / ha;
        let m3 = logs.iter().map(|i| { let (a, b) = (i.axis[3], i.side[3]); std::f32::consts::PI / 3.0 * (a * a + a * b + b * b) * i.pos[3] }).sum::<f32>() / ha;
        let count = |s: Shape| items.iter().filter(|i| i.shape() == s as usize).count();
        println!("{:14} logs {n:5.0} ({:4.0})  m {m:5.0} ({:4.0})  m3 {m3:5.1} ({:4.1})  plates {} stumps {} snags {} branches {} all {}", l.name, l.logs, l.log_m, l.cwd_m3, count(Shape::Plate), count(Shape::Stump), count(Shape::SnagAspen) + count(Shape::SnagGnarled), count(Shape::Branch), items.len());
        for (got, want) in [(n, l.logs), (m, l.log_m), (m3, l.cwd_m3)] {
            if (got / want - 1.0f32).abs() > 0.15 {
                off.push(format!("{}: {got:.1} for {want}", l.name));
            }
        }
    }
    assert!(off.is_empty(), "{off:#?}");
}

#[test]
fn windows_and_order_agree() {
    let mut stems = stand(Kind::SpruceFir);
    let (off, a) = place(&hills, &stems, 4, I0, J0);
    stems.reverse();
    let (o2, b) = place(&hills, &stems, 4, I0 + 40_000, J0 - 25_000);
    let world = |o: &stw_planet_shape::offset::OffsetAnchor, i: &Item| o.origin() + o.basis * glam::DVec3::new(i.pos[0] as f64, i.pos[1] as f64, i.pos[2] as f64);
    let key = |i: &Item| i.info;
    let there: std::collections::HashMap<_, _> = b.iter().map(|i| (key(i), world(&o2, i))).collect();
    let mut seen = 0;
    for i in a.iter().filter(|i| is_log(i) && i.pos[0].abs() < 120.0 && i.pos[1].abs() < 120.0) {
        let p = there.get(&key(i)).expect("every log of one window is in the other");
        assert!((*p - world(&off, i)).length() < 0.02);
        seen += 1;
    }
    assert!(seen > 1000, "{seen}");
    assert!(a.iter().all(|i| (i.info[0] as usize) < stw_deadwood::mesh::SHAPES * VARIANTS));
}
