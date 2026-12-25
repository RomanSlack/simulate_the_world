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
