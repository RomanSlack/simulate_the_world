//! Creek water lies in its channel on the real ground (skipped without the river product and
//! the terrain pages).

use stw_terrain::Terrain;
use stw_water_rivers::{Rivers, SegmentGpu, default_dir, seat::slack};

const ACROSS: i32 = 12;

#[derive(Default)]
struct Stats {
    climb: Vec<f64>,
    width: Vec<f64>,
    offset: Vec<f64>,
}

/// Middle of the segment: how far the drawn water climbs above its level, and the share of the
/// width it covers. `slack(x)`: ground that far above the level still takes water.
fn section(s: &SegmentGpu, ground: &dyn Fn(f64, f64, f64) -> f64, slack: &dyn Fn(f64) -> f64, out: &mut Stats) {
    let [x, y, u, v] = s.a.map(f64::from);
    let l = (u - x).hypot(v - y).max(1e-6);
    let h = f64::from(s.b[0] + s.b[1]) / 2.0;
    let mut inner = Vec::new();
    let (mut wet, mut climb) = (0, f64::MIN);
    for k in -ACROSS..=ACROSS {
        let a = f64::from(k) / f64::from(ACROSS);
        let o = a * f64::from(s.b[2]);
        let over = ground((x + u) / 2.0 - (v - y) / l * o, (y + v) / 2.0 + (u - x) / l * o, h) - h;
        if a.abs() <= 0.5 {
            inner.push(over);
        }
        if over < 1.5 * slack(a) {
            wet += 1;
            climb = climb.max(over);
        }
    }
    inner.sort_by(f64::total_cmp);
    out.offset.push(inner[inner.len() / 2]);
    out.width.push(f64::from(wet) / f64::from(2 * ACROSS + 1));
    if wet > 0 {
        out.climb.push(climb.max(0.0));
    }
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p) as usize]
}

fn falls(s: &SegmentGpu) -> bool {
    let (drop, run) = (s.b[0] - s.b[1], (s.a[2] - s.a[0]).hypot(s.a[3] - s.a[1]));
    drop >= 0.8 && drop >= 0.55 * run
}

#[test]
fn creek_water_lies_in_its_channel() {
    let (Ok(mut r), Ok(t)) = (Rivers::open(&default_dir()), Terrain::open_default()) else {
        eprintln!("skipped: no river product or terrain");
        return;
    };
    let plane = r.plane_axes();
    let ground = |e: f64, n: f64, h: f64| {
        let (lat, lon) = plane.geodetic_at(e, n, h);
        t.height_at(lat, lon, 24).0
    };
    let before = r.segments.clone();
    let t0 = std::time::Instant::now();
    r.seat(&ground);
    eprintln!("seated {} segments in {:.0} ms", before.len(), t0.elapsed().as_secs_f64() * 1e3);
    let count = |s: &[SegmentGpu]| s.iter().filter(|s| falls(s)).count();
    eprintln!("falls: {} before, {} after", count(&before), count(&r.segments));
    for (name, lo, hi) in [("under 1.5 m half width", 0.0, 1.5), ("1.5 to 3 m", 1.5, 3.0), ("over 3 m", 3.0, 8.5)] {
        let pick: Vec<usize> = (0..before.len()).filter(|&i| (lo..hi).contains(&before[i].b[2]) && !falls(&before[i])).step_by(23).collect();
        let (mut old, mut line, mut new) = (Stats::default(), Stats::default(), Stats::default());
        for &i in &pick {
            section(&before[i], &ground, &|_| 0.3, &mut old);
            section(&before[i], &ground, &slack, &mut line);
            section(&r.segments[i], &ground, &slack, &mut new);
        }
        let (mut last, mut dry_before) = ([0.0; 3], 0.0);
        for (what, s) in [("before", &mut old), ("slack only", &mut line), ("seated", &mut new)] {
            let dry = s.width.iter().filter(|w| **w < 0.2).count() as f64 / s.width.len() as f64;
            let width = s.width.iter().sum::<f64>() / s.width.len() as f64;
            let off = s.offset.iter().filter(|o| o.abs() > 0.1).count() as f64 / s.offset.len() as f64;
            last = [pct(&mut s.climb, 0.5), pct(&mut s.climb, 0.9), dry];
            if what == "before" {
                dry_before = dry;
            }
            eprintln!(
                "{name}, {what}: climb median {:.2} p90 {:.2} m, dry {:.1}%, water on {:.2} of its width, level over 0.1 m off {:.0}%",
                last[0], last[1], 100.0 * dry, width, 100.0 * off
            );
        }
        assert!(last[0] < 0.10 && last[1] < 0.35 && last[2] <= dry_before, "{name}: {last:?}, dry before {dry_before}");
    }
    for (i, s) in r.segments.iter().enumerate() {
        assert!(s.b[1] <= s.b[0] + 0.02, "segment {i} runs uphill: {} to {}", s.b[0], s.b[1]);
    }
}
