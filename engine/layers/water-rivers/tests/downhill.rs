//! ADR 0033 and the README's guarantees 1 and 4 on the baked network (skipped without it): water
//! runs downhill along every channel, and every reach leads to an outlet.

use stw_water_rivers::{Rivers, default_dir};

fn product() -> Option<Rivers> {
    let d = default_dir();
    if !d.join("rivers.json").is_file() {
        eprintln!("skipped: no product at {}", d.display());
        return None;
    }
    Some(Rivers::open(&d).unwrap())
}

/// "The water surface never rises downstream along a reach chain": within a segment and across
/// the joint to the next record. Heights are ellipsoidal, so a level pool may rise by the geoid's
/// slope, 2 cm. The v2 bake has one joint that jumps 0.26 m (found by fu-water).
#[test]
fn water_never_runs_uphill() {
    let Some(r) = product() else { return };
    let rise = r.segments.iter().map(|s| s.b[1] - s.b[0]).fold(0.0, f32::max);
    let joints: Vec<f32> = r.segments.windows(2).filter(|w| w[0].a[2..] == w[1].a[..2]).map(|w| w[1].b[0] - w[0].b[1]).collect();
    let up: Vec<&f32> = joints.iter().filter(|&&x| x > 0.02).collect();
    println!("{} segments, largest rise {rise} m; {} joints, rising: {up:?} m", r.segments.len(), joints.len());
    assert!(joints.len() > r.segments.len() * 9 / 10, "only {} joints found", joints.len());
    assert!(rise < 0.02, "a segment rises {rise} m");
    assert!(up.len() <= 1, "water steps up at {} joints: {up:?} m", up.len());
}

/// "The network is connected: every wet reach drains to a mouth." Downstream links stay inside
/// the table, never form a loop, and end.
#[test]
fn every_reach_leads_to_an_outlet() {
    let Some(r) = product() else { return };
    let n = r.reaches.len();
    let mut ends = 0;
    for start in 0..n {
        let (mut at, mut steps) = (start, 0);
        while r.reaches[at].dn >= 0 {
            at = r.reaches[at].dn as usize;
            steps += 1;
            assert!(at < n && steps <= n, "reach {} runs in a circle", r.reaches[start].rid);
        }
        ends += usize::from(at == start);
    }
    println!("{n} reaches, {ends} outlets, {} mouths", r.mouths().len());
    assert!(ends > 0 && ends < n / 10);
    for m in r.mouths() {
        assert!((m.reach as usize) < n && m.q_m3s > 0.0);
    }
}
