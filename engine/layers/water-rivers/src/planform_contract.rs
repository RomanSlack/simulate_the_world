//! ADR 0114, point 1, as tests: the regenerated valley river on a made-up valley, so they need no data.

use super::planform::{CoursePoint, generate};
use super::{Rivers, SegmentGpu};
use glam::DVec3;

/// A plain that falls 0.5 m per km to the north, with dips, swells and a bluff on each side.
fn ground(e: f64, n: f64) -> f64 {
    let bluff = ((e.abs() - 900.0) / 60.0).clamp(0.0, 1.0) * 25.0;
    1300.0 - n * 0.0005 + 0.4 * (e / 310.0).sin() * (n / 270.0).cos() + 0.8 * (n / 1900.0).sin() + bluff
}

/// Reach 0: the valley river, straight, 12 km. Reach 1: a brook that ends on it from the east.
fn rivers() -> Rivers {
    let seg = |a: [f64; 4], h: [f64; 2], hw: f32, reach: u32, chain: f64| SegmentGpu {
        a: a.map(|x| x as f32),
        b: [h[0] as f32, h[1] as f32, hw, 1.0],
        c: [0.6, 0.2, f32::from_bits(reach), 0.0005],
        d: [chain as f32, f32::from_bits(5), f32::from_bits(reach), 0.0],
    };
    let bed = |n: f64| 1298.5 - n * 0.0005;
    let mut segments: Vec<_> = (0..240).map(|i| f64::from(i) * 50.0).map(|n| seg([0.0, n, 0.0, n + 50.0], [bed(n), bed(n + 50.0)], 10.0, 0, n)).collect();
    segments.extend((0..40).map(f64::from).map(|i| seg([800.0 - 20.0 * i, 6000.0, 780.0 - 20.0 * i, 6000.0], [1306.0 - 0.2 * i, 1305.8 - 0.2 * i], 1.0, 1, 20.0 * i)));
    let (cols, rows) = (40, 140);
    let mut r = Rivers {
        anchor_lat_deg: 40.0,
        anchor_lon_deg: -112.0,
        anchor: DVec3::ZERO,
        east: DVec3::X,
        north: DVec3::Y,
        cell_m: 100.0,
        pad_m: 32.0,
        e0: -2000.0,
        n0: -1000.0,
        cols,
        rows,
        segments,
        cell_start: vec![0; cols * rows + 1],
        cell_items: vec![],
        reaches: vec![],
        mouths: vec![],
        natural: Default::default(),
    };
    r.index();
    r
}

fn length(c: &[CoursePoint]) -> f64 {
    c.windows(2).map(|w| (w[1].e - w[0].e).hypot(w[1].n - w[0].n)).sum()
}

/// "a water profile that only falls downstream (a running minimum of the plain, less the bank
/// height)": every step is level or down, and the banks are neither under water nor cliffs.
#[test]
fn the_river_runs_downhill_between_low_banks() {
    let p = generate(&rivers(), &ground).course;
    assert!(p.len() > 1500, "{}", p.len());
    assert!(p.windows(2).all(|w| w[1].h <= w[0].h), "water rises downstream");
    assert!(p[0].h - p.last().unwrap().h > 4.0, "the river falls with its valley");
    let (mut under, mut high) = (0, 0);
    for (i, c) in p.iter().enumerate().skip(3).take(p.len() - 6) {
        let (dx, dy) = (p[i + 3].e - p[i - 3].e, p[i + 3].n - p[i - 3].n);
        for side in [-1.0, 1.0] {
            let o = side * (c.half_width + 12.0) / dx.hypot(dy);
            let bank = ground(c.e - dy * o, c.n + dx * o) - c.h;
            under += usize::from(bank < 0.0);
            high += usize::from(bank > 4.0);
        }
    }
    let n = 2 * p.len();
    assert!(under * 100 < n && high * 20 < n, "of {n} banks {under} lie under the water and {high} stand over 4 m");
}

/// "sine-generated meanders [...] scaled by channel width", "Necks under 48 m are cut through".
#[test]
fn it_meanders_and_never_nearly_touches_itself() {
    let c = generate(&rivers(), &ground).course;
    let sinuosity = length(&c) / (c[0].e - c.last().unwrap().e).hypot(c[0].n - c.last().unwrap().n);
    assert!((1.15..3.0).contains(&sinuosity), "{sinuosity}");
    // two bends of opposite turn per wave; natural rivers: 7 to 20 widths along the channel per wave
    let turns = c.windows(2).filter(|w| (w[0].bend > 0.0) != (w[1].bend > 0.0)).count();
    let width = 2.0 * c.iter().map(|p| p.half_width).sum::<f64>() / c.len() as f64;
    let wave = 2.0 * length(&c) / turns as f64 / width;
    assert!((5.0..25.0).contains(&wave), "{wave:.1} widths per wave");
    for i in 0..c.len() {
        for j in i + 20..c.len() {
            let d = (c[i].e - c[j].e).hypot(c[i].n - c[j].n);
            assert!(d > c[i].half_width + c[j].half_width + 8.0, "arms {d:.1} m apart at {i} and {j}");
        }
    }
}

/// "cut-off loops as oxbows", "Each loop has one level" and none lies in the live river.
#[test]
fn loops_lie_beside_the_river() {
    let p = generate(&rivers(), &ground);
    assert!(p.oxbows.len() > 5, "{}", p.oxbows.len());
    for o in &p.oxbows {
        assert!((0.0..=1.0).contains(&o.fill) && o.h.is_finite());
        let mid = o.pts[o.pts.len() / 2];
        assert!(p.course.iter().all(|c| (c.e - mid.0).hypot(c.n - mid.1) > c.half_width), "the middle of a loop lies in the river");
    }
}

/// "a pure function of the baked course, the terrain heights and integer hashes".
#[test]
fn the_same_bake_gives_the_same_river() {
    let bits = |r: &Rivers| {
        let p = generate(r, &ground);
        p.course.iter().flat_map(|c| [c.e, c.n, c.h, c.half_width, c.bend]).chain(p.oxbows.iter().flat_map(|o| o.pts.iter().flat_map(|q| [q.0, q.1, q.2]))).map(f64::to_bits).collect::<Vec<_>>()
    };
    let one = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
    assert_eq!(bits(&rivers()), one.install(|| bits(&rivers())));
}

/// "Everything that asks `Rivers` for the distance to water sees the new course", and a brook runs on
/// to the new bank, downhill and without a gap.
#[test]
fn distances_and_brooks_follow_the_new_course() {
    let old = rivers();
    let mut r = rivers();
    r.naturalize(&ground);
    let c = &r.natural.course;
    for p in c.iter().step_by(7) {
        assert!(r.distance_to_water_plane(p.e, p.n, 50.0) < -5.0, "the river is water at {:.0} {:.0}", p.e, p.n);
    }
    // the straight bed is dry land again where the new river is far from it
    let far: Vec<f64> = (0..240).map(|i| f64::from(i) * 50.0).filter(|&n| c.iter().all(|p| p.e.hypot(p.n - n) > 60.0)).collect();
    assert!(far.len() > 20 && far.iter().all(|&n| r.distance_to_water_plane(0.0, n, 200.0) > 20.0), "{} places", far.len());
    assert!(far.iter().all(|&n| old.distance_to_water_plane(0.0, n, 200.0) < 0.0));
    // the brook: its own reach, in order
    let brook: Vec<_> = r.segments.iter().filter(|s| s.reach() == 1).collect();
    assert!(brook.len() > 40, "no link to the new river");
    for w in brook.windows(2) {
        assert!((w[0].a[2] - w[1].a[0]).hypot(w[0].a[3] - w[1].a[1]) < 0.01 && (w[0].b[1] - w[1].b[0]).abs() < 0.01, "a gap in the brook");
        assert!(w[1].b[1] <= w[1].b[0], "the brook climbs");
    }
    let end = brook.last().unwrap();
    let mouth = c.iter().min_by(|a, b| apart(a, end).total_cmp(&apart(b, end))).unwrap();
    assert!(apart(mouth, end) < 1.0 && (f64::from(end.b[1]) - mouth.h).abs() < 0.05, "the brook ends {:.2} m over the river", f64::from(end.b[1]) - mouth.h);
}

fn apart(p: &CoursePoint, s: &SegmentGpu) -> f64 {
    (p.e - f64::from(s.a[2])).hypot(p.n - f64::from(s.a[3]))
}
