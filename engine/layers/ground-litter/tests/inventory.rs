//! Does the generator put down what the inventory crews found? And does it do so the same way
//! every time?

use stw_ground_litter::field::{Field, Plant, window_at};
use stw_ground_litter::loads::*;
use stw_ground_litter::mesh::{Shape, VARIANTS};
use stw_ground_litter::place::{Item, Scene, place};
use stw_ground_litter::shed_of;
use stw_procgen_core::pcg4d;

const FACE: u8 = 1;
/// Lake Blanche is on another face; any address will do. 2.2 mm units.
const C: (u32, u32) = (1_700_000_000, 2_300_000_000);

/// A closed stand: one plant per `gap` units on a jittered grid, 300 m across.
fn stand(symbol: &str, gap: u32, crown: u32) -> Vec<Plant> {
    let shed = shed_of(symbol).unwrap();
    let n = 140_000 / gap;
    (0..2 * n)
        .flat_map(|y| (0..2 * n).map(move |x| (x, y)))
        .map(|(x, y)| {
            let h = pcg4d([x, y, 77, 0]);
            Plant { i: C.0 - n * gap + x * gap + h[0] % gap, j: C.1 - n * gap + y * gap + h[1] % gap, crown_r: crown + h[2] % (crown / 2), stem_r: 40 + h[3] % 50, shed }
        })
        .collect()
}

fn run(plants: &[Plant], day: u32, at: (u32, u32)) -> (Field, Vec<Item>) {
    let field = Field::build(FACE, window_at(C.0, C.1), plants, day);
    let ground = |_: u8, i: u64, j: u64| Some(2000.0 + (i as f64 * 1e-3).sin() * 0.2 + j as f64 * 1e-7);
    let (_, items) = place(&Scene { field: &field, plants, ground: &ground, day, leaf_off: false }, at.0 as u64, at.1 as u64);
    (field, items)
}

fn shape(i: &Item) -> u32 {
    i.info[0] / VARIANTS as u32
}
fn is(i: &Item, s: Shape) -> bool {
    shape(i) == s as u32
}
fn within(i: &Item, m: f32) -> bool {
    let a = i.pos;
    let b = [a[0] + i.axis[0] * a[3] * 0.5, a[1] + i.axis[1] * a[3] * 0.5];
    b[0].hypot(b[1]) < m
}

#[test]
fn dead_wood_matches_the_inventory() {
    for (sym, load) in [("PIEN", SPRUCE_FIR), ("PSME", DOUGLAS_FIR), ("POTR5", ASPEN), ("QUGA", GAMBEL_OAK), ("ACGR3", MAPLE)] {
        let plants = stand(sym, 1800, 900);
        let (field, items) = run(&plants, 200, C);
        let drive = field.stand(C.0 as i64, C.1 as i64).min(224) as f32 / 128.0;
        let r = 110.0;
        let ha = std::f32::consts::PI * r * r / 1e4 * drive;
        let logs: Vec<_> = items.iter().filter(|i| shape(i) <= Shape::LogSunken as u32 && within(i, r)).collect();
        let vol = |i: &Item| {
            let (a, b) = (i.axis[3], i.rgb[3]);
            std::f32::consts::PI / 3.0 * (a * a + a * b + b * b) * i.pos[3]
        };
        let l = &LOADS[load];
        let count = logs.len() as f32 / ha;
        let len = logs.iter().map(|i| i.pos[3]).sum::<f32>() / ha;
        let v = logs.iter().map(|i| vol(i)).sum::<f32>() / ha;
        let fine = items.iter().filter(|i| is(i, Shape::Branch) && within(i, 25.0)).map(|i| vol(i)).sum::<f32>() / (std::f32::consts::PI * 625.0 / 1e4 * drive);
        let seed = items.iter().filter(|i| (is(i, Shape::Sapling) || is(i, Shape::Sprout)) && within(i, 40.0)).count() as f32 / (std::f32::consts::PI * 1600.0 / 1e4 * drive);
        let want: f32 = l.logs.iter().sum();
        println!(
            "{:<15} drive {drive:.2}  logs/ha {count:.0} (FIA {want:.0})  m/ha {len:.0} ({:.0})  m3/ha {v:.1} ({:.1})  25-76 mm m3/ha {fine:.1} ({:.1})  seedlings/ha {seed:.0} ({:.0})",
            l.name, l.log_m, l.cwd_m3, l.fine_m3[2], l.seedlings
        );
        let n = logs.len() as f32;
        let noise = 3.0 / n.sqrt();
        assert!((count / want - 1.0).abs() < 0.05 + noise, "{} logs", l.name);
        assert!((len / l.log_m - 1.0).abs() < 0.20 + 1.5 * noise, "{} length", l.name);
        assert!((v / l.cwd_m3 - 1.0).abs() < 0.30 + 2.5 * noise, "{} volume", l.name);
        assert!((fine / l.fine_m3[2] - 1.0).abs() < 0.20, "{} branches", l.name);
        assert!((seed / l.seedlings - 1.0).abs() < 0.25, "{} seedlings", l.name);
        let old = logs.iter().filter(|i| (i.info[2] & 255) >= 102).count() as f32 / n;
        let want: f32 = l.decay[2..].iter().sum();
        assert!((old - want).abs() < 0.05 + noise, "{} decay {old} {want}", l.name);
    }
}

#[test]
fn same_things_in_any_order_and_from_any_anchor() {
    let mut plants = stand("POTR5", 2000, 900);
    let (_, a) = run(&plants, 230, C);
    plants.reverse();
    let (_, b) = run(&plants, 230, C);
    assert_eq!(a, b);
    // 9 m further on: the same objects, by their hashes, wherever both reach
    let (_, c) = run(&plants, 230, (C.0 + 4096, C.1));
    for s in [Shape::LogStubbed, Shape::Stump, Shape::Sprout, Shape::Mound] {
        let key = |v: &[Item], x: f32, m: f32| {
            let mut k: Vec<_> = v.iter().filter(|i| is(i, s) && (i.pos[0] - x).hypot(i.pos[1]) < m).map(|i| (i.info, i.pos[3].to_bits(), i.axis[3].to_bits())).collect();
            k.sort_unstable();
            k
        };
        let near = key(&a, 0.0, 20.0);
        let all = key(&c, 0.0, 1e9);
        assert!(!near.is_empty() || s == Shape::Mound, "{s:?}");
        assert!(near.iter().all(|k| all.binary_search(k).is_ok()), "{s:?} depends on the anchor");
    }
}

#[test]
fn nothing_runs_through_a_trunk_and_nothing_grows_where_nothing_stands() {
    let plants = stand("PIEN", 1500, 800);
    let (_, items) = run(&plants, 200, C);
    let unit = 2.18e-3f32; // nominal; the check leaves the 20% the lattice is off by
    let mut near = f32::MAX;
    let local: Vec<_> = {
        // plants in the frame of the items: rebuild with the same map
        let off = stw_planet_shape::offset::OffsetAnchor::enu(FACE, C.0 as u64, C.1 as u64, 2000.0);
        let m = stw_ground_litter::place::unit_to_local(&off);
        plants.iter().map(|p| (m * glam::dvec2(p.i as f64 - C.0 as f64, p.j as f64 - C.1 as f64)).as_vec2()).collect()
    };
    for i in items.iter().filter(|i| shape(i) <= Shape::Branch as u32) {
        let (a, d) = (glam::vec2(i.pos[0], i.pos[1]), glam::vec2(i.axis[0], i.axis[1]) * i.pos[3]);
        for (p, q) in local.iter().zip(&plants) {
            if (*p - a).length_squared() > 30.0 * 30.0 {
                continue;
            }
            let t = ((*p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
            near = near.min((*p - a - d * t).length() - i.axis[3] * 0.75 - q.stem_r as f32 * unit * 0.8);
        }
    }
    println!("closest wood to trunk surface: {near:.3} m");
    assert!(near > 0.0);
    let (_, empty) = run(&[], 200, C);
    assert!(empty.iter().all(|i| is(i, Shape::Stone)), "only stones without plants");
}
