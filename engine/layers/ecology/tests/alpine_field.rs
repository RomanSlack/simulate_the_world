//! ADR 0107, where each class lies: the landform field over made-up mountains, by height, aspect
//! and shape, and without a trace of the 32 m and 64 m blocks it is baked in.

use std::sync::Arc;

use stw_ecology::alpine::{Field, N, STEP_M, ZONE_M, anchor, anchor_deg};

const M_PER_DEG: f64 = 111_050.0;
const ROCK: usize = 0;
const SNOW: usize = 2;
const WET: usize = 3;
const ZONE: usize = 4;
const PLANTS: usize = 7;

/// The field of a mountain given in metres east and north of an anchor near 40.6 N. Every test
/// has its own anchor, `k` of them apart, because the crate keeps one field per anchor.
fn field(k: i32, h: impl Fn(f64, f64) -> f64 + Sync, plants: impl Fn(f64, f64) -> f64 + Sync) -> Arc<Field> {
    let a = (anchor(40.6, 0.0).0, anchor(40.6, -111.7).1 + 4 * k);
    let (la, lo) = anchor_deg(a);
    let xy = move |lat: f64, lon: f64| ((lon - lo) * 84_500.0, (lat - la) * M_PER_DEG);
    let height = |lat: f64, lon: f64| { let (x, y) = xy(lat, lon); h(x, y) as f32 };
    let cover = |lat: f64, lon: f64| { let (x, y) = xy(lat, lon); plants(x, y) as f32 };
    Field::shared(&height, &cover, &|_, _| None, a)
}

/// Channel `c` of the cell `x`, `y` metres from the anchor.
fn read(f: &Field, x: f64, y: f64, c: usize) -> f64 {
    let cell = |m: f64| (m / STEP_M + N as f64 / 2.0) as usize;
    raw(f, cell(x), cell(y), c)
}

fn raw(f: &Field, i: usize, j: usize, c: usize) -> f64 {
    let d = f.data.as_ref().expect("the scene reaches the zone");
    d[c / 4 * (d.len() / 2) + (j * N + i) * 4 + c % 4] as f64 / 255.0
}

/// Largest difference between neighbouring cells of a channel, away from the grid's rim.
fn largest_step(f: &Field, c: usize) -> f64 {
    let mut worst = 0.0f64;
    for j in 48..N - 48 {
        for i in 48..N - 48 {
            let v = raw(f, i, j, c);
            worst = worst.max((v - raw(f, i + 1, j, c)).abs()).max((v - raw(f, i, j + 1, c)).abs());
        }
    }
    worst
}

#[test]
fn the_zone_fades_in_with_height_over_160_metres() {
    // A long 10 % ramp to the east, too gentle for ice to reach far below the zone.
    let h = |x: f64| 2_850.0 + 0.1 * x;
    let f = field(0, |x, _| h(x), |_, _| 0.5);
    let mut last = 0.0;
    for x in (-3_900..3_900).step_by(8) {
        let (x, zone) = (x as f64 + 2.0, read(&f, x as f64 + 2.0, 0.0, ZONE));
        assert!(zone >= last - 1e-9, "the zone falls at {:.0} m", h(x));
        last = zone;
        let (lo, hi) = (ZONE_M.0 as f64, ZONE_M.1 as f64);
        // 4 m of height: the cells are 4 m within 4 % and the grid reaches 4 km
        if h(x) < lo - 16.0 { assert_eq!(zone, 0.0, "{:.0} m", h(x)) }
        if h(x) > hi + 16.0 { assert!(zone > 0.99, "{:.0} m: {zone}", h(x)) }
        if (h(x) - 0.5 * (lo + hi)).abs() < 1.0 { assert!((0.35..0.85).contains(&zone), "{zone}") }
    }
    assert!(largest_step(&f, ZONE) < 0.02, "a cut of {}", largest_step(&f, ZONE));
}

#[test]
fn snow_keeps_to_the_north_side_and_the_hollows() {
    // Ridges along the parallel, 300 m high and 1,600 m apart: the same slope to both sides.
    let ridge = |y: f64| 3_000.0 + 150.0 * (y * std::f64::consts::TAU / 1_600.0).cos();
    let f = field(1, |_, y| ridge(y), |_, _| 0.5);
    let (north, south) = (read(&f, 0.0, 400.0, SNOW), read(&f, 0.0, -400.0, SNOW));
    println!("snow score: north side {north:.2}, south side {south:.2}");
    assert!(north > south + 0.15);
    // Humps and hollows 5 m high, 200 m apart.
    let f = field(2, |x, y| 3_000.0 + 2.5 * ((x * std::f64::consts::TAU / 200.0).cos() + (y * std::f64::consts::TAU / 200.0).cos()), |_, _| 0.5);
    let (hump, hollow) = (|c| read(&f, 2.0, 2.0, c), |c| read(&f, 102.0, 102.0, c));
    println!("hump, hollow: snow {:.2} {:.2}, wet {:.2} {:.2}, rock {:.2} {:.2}", hump(SNOW), hollow(SNOW), hump(WET), hollow(WET), hump(ROCK), hollow(ROCK));
    assert!(hollow(SNOW) > hump(SNOW) + 0.2 && hollow(WET) > hump(WET) + 0.4 && hump(ROCK) > hollow(ROCK) + 0.1);
}

#[test]
fn the_blocks_of_the_bake_do_not_show() {
    // The hardest 30 m albedo there is, bare and covered pixels side by side, and a mountain whose
    // ice reaches a basin floor (64 m blocks).
    let pixel = |v: f64| (v / 30.0).floor() as i64;
    let plants = |x: f64, y: f64| ((pixel(x).wrapping_mul(7_919) ^ pixel(y).wrapping_mul(104_729)) >> 3 & 1) as f64;
    let peak = |x: f64, y: f64| 2_690.0 + 440.0 * (-(x * x + y * y) / (2.0 * 900.0f64.powi(2))).exp();
    let f = field(3, peak, plants);
    for (name, c, most) in [("plants", PLANTS, 0.12), ("zone", ZONE, 0.05)] {
        let step = largest_step(&f, c);
        println!("{name}: largest step from cell to cell {step:.3}");
        assert!(step > 0.0 && step < most, "{name} steps by {step}");
    }
    // On the lattice of the blocks the steps are no larger than between its lines.
    let mean = |on: bool| {
        let (mut s, mut n) = (0.0, 0);
        for j in 48..N - 48 {
            for i in 48..N - 48 {
                if ((i + 1) % 8 == 0) == on {
                    s += (raw(&f, i, j, PLANTS) - raw(&f, i + 1, j, PLANTS)).abs();
                    n += 1;
                }
            }
        }
        s / n as f64
    };
    println!("plants: mean step on the 32 m lines {:.4}, between them {:.4}", mean(true), mean(false));
    assert!(mean(true) < 1.35 * mean(false));
}
