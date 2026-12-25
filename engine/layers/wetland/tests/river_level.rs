//! The regenerated Jordan runs below its banks on the real ground.

use stw_terrain::Terrain;
use stw_water_rivers::{Rivers, default_dir};

#[test]
fn the_river_does_not_stand_above_its_banks() {
    let (Ok(mut r), Ok(t)) = (Rivers::open(&default_dir()), Terrain::open_default()) else {
        eprintln!("skipped: no river product or terrain");
        return;
    };
    let plane = r.plane_axes();
    let ground = |e: f64, n: f64| {
        let (lat, lon) = plane.geodetic(e, n);
        t.height_at(lat, lon, 20).0
    };
    r.naturalize(&ground);
    let c = &r.natural.course;
    // Pools and riffles run on across the joints, or the water shows a seam at each.
    let river = &r.segments[r.segments.len() - (c.len() - 1)..];
    for w in river.windows(2) {
        let len = (w[0].a[2] - w[0].a[0]).hypot(w[0].a[3] - w[0].a[1]);
        let gap = (w[0].d[3] + len / (12.0 * w[0].b[2]) - w[1].d[3]).rem_euclid(4096.0);
        assert!(gap.min(4096.0 - gap) < 0.01, "step coordinate jumps by {gap} cycles");
    }
    assert!(c.windows(2).all(|w| w[1].h <= w[0].h), "water never rises downstream");
    let (mut banks, mut under) = (0usize, 0usize);
    for i in (3..c.len() - 3).step_by(5) {
        let (dx, dy) = (c[i + 3].e - c[i - 3].e, c[i + 3].n - c[i - 3].n);
        let l = dx.hypot(dy);
        for side in [-1.0, 1.0] {
            let o = side * (c[i].half_width + 16.0) / l;
            banks += 1;
            under += usize::from(ground(c[i].e - dy * o, c[i].n + dx * o) < c[i].h);
        }
    }
    let share = under as f64 / banks as f64;
    eprintln!("banks 16 m from the edge that lie under the water level: {:.1}%", 100.0 * share);
    assert!(share < 0.1, "{under} of {banks} banks lie under the river's level");
}
