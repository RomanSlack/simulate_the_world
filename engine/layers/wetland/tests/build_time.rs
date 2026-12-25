//! Start-up cost of the course and the field on the real ground, and a fingerprint of both.

use std::time::Instant;
use stw_terrain::Terrain;
use stw_water_rivers::{Rivers, default_dir};
use stw_wetland::field::WetField;

#[test]
fn the_field_is_built_quickly_and_always_the_same() {
    let (Ok(mut r), Ok(t)) = (Rivers::open(&default_dir()), Terrain::open_default()) else {
        eprintln!("skipped: no river product or terrain");
        return;
    };
    let plane = r.plane_axes();
    let ground = |e: f64, n: f64| {
        let (lat, lon) = plane.geodetic(e, n);
        t.height_at(lat, lon, 20).0
    };
    let t0 = Instant::now();
    r.naturalize(&ground);
    let t1 = Instant::now();
    let f = WetField::build(&r, &ground);
    let t2 = Instant::now();
    let g = WetField::build(&r, &ground);
    let print = |f: &WetField| f.a.iter().chain(&f.b).flatten().fold(0xcbf2_9ce4_8422_2325u64, |h, v| (h ^ u64::from(v.to_bits())).wrapping_mul(0x100_0000_01b3));
    eprintln!(
        "course {:.0} ms, field {:.0} ms, again {:.0} ms, {} tiles, fingerprint {:016x}, {} threads",
        (t1 - t0).as_secs_f64() * 1e3, (t2 - t1).as_secs_f64() * 1e3, t2.elapsed().as_secs_f64() * 1e3, f.base.len(), print(&f), rayon::current_num_threads()
    );
    assert_eq!(print(&f), print(&g));
}

/// Where to stand to see the sharpest cut banks of the course: on the bar across the river.
#[test]
fn prints_views_of_cut_banks() {
    let (Ok(mut r), Ok(t)) = (Rivers::open(&default_dir()), Terrain::open_default()) else { return };
    let plane = r.plane_axes();
    r.naturalize(&|e: f64, n: f64| {
        let (lat, lon) = plane.geodetic(e, n);
        t.height_at(lat, lon, 20).0
    });
    let c = &r.natural.course;
    let mut best: Vec<usize> = (20..c.len() - 20).filter(|&i| c[i].bend.abs() >= c[i - 20..i + 20].iter().map(|p| p.bend.abs()).fold(0.0, f64::max)).collect();
    best.sort_by(|&a, &b| c[b].bend.abs().total_cmp(&c[a].bend.abs()));
    for &i in best.iter().step_by(3).take(14) {
        let (p, q) = (&c[i], &c[i + 1]);
        let l = (q.e - p.e).hypot(q.n - p.n);
        let side = p.bend.signum(); // inside of the bend is left of the flow for a left turn
        let inside = [-(q.n - p.n) / l * side, (q.e - p.e) / l * side];
        let d = p.half_width + 1.5;
        let (lat, lon) = plane.geodetic(p.e + inside[0] * d, p.n + inside[1] * d);
        eprintln!("bank view: {lat:.6},{lon:.6},{:.0},-6 bend {:.2} half width {:.1}", (-inside[0]).atan2(-inside[1]).to_degrees().rem_euclid(360.0), p.bend, p.half_width);
    }
}
