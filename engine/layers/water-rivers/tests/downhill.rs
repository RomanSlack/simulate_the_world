//! ADR 0033 and the README's guarantees 1 and 4 on the baked network (skipped without it): water
//! runs downhill along every channel, and every reach leads to an outlet.

use std::collections::BTreeMap;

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
/// the joint to the next. Heights are ellipsoidal, so a level pool may rise by the geoid's
/// slope: 2 cm in one segment.
#[test]
fn water_never_runs_uphill() {
    let Some(r) = product() else { return };
    let mut chains: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
    for (i, s) in r.segments.iter().enumerate() {
        chains.entry(s.d[2].to_bits()).or_default().push(i);
    }
    let (mut joints, mut worst_rise, mut worst_joint) = (0, 0.0f32, 0.0f32);
    for list in chains.values_mut() {
        list.sort_by(|&p, &q| r.segments[p].d[0].total_cmp(&r.segments[q].d[0]));
        for &i in list.iter() {
            worst_rise = worst_rise.max(r.segments[i].b[1] - r.segments[i].b[0]);
        }
        for w in list.windows(2) {
            let (p, q) = (&r.segments[w[0]], &r.segments[w[1]]);
            if p.a[2..] == q.a[..2] {
                joints += 1;
                worst_joint = worst_joint.max(q.b[0] - p.b[1]);
            }
        }
    }
    println!("{} chains, {joints} joints: largest rise in a segment {worst_rise} m, at a joint {worst_joint} m", chains.len());
    assert!(joints > 100_000, "only {joints} joints found");
    assert!(worst_rise < 0.02 && worst_joint < 0.02, "rises {worst_rise} m in a segment, {worst_joint} m at a joint");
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
