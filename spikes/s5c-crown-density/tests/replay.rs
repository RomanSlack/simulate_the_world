//! Replay exactness: the same event grown twice, and on different thread counts, must
//! produce bit-identical structures (same blake3 over every node and bud).

use rayon::ThreadPoolBuilder;
use s5c_crown_density::*;

fn grow_on(threads: usize, ev: &GrowEvent) -> String {
    let pool = ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
    pool.install(|| ev.replay().hash())
}

#[test]
fn replay_is_bit_exact_across_runs_and_thread_counts() {
    // 3x3 stand, 45 years: shading, shedding and thousands of bud decisions, ~1 s.
    let ev = square_stand(11, 3, 2_500_000, 45);
    let bytes = ev.to_bytes();
    let decoded = GrowEvent::from_bytes(&bytes);
    assert_eq!(decoded, ev, "event log entry round trip");

    let reference = grow_on(1, &ev);
    assert_eq!(grow_on(1, &decoded), reference, "second replay from the decoded log entry");
    for threads in [2, 7, 16] {
        assert_eq!(grow_on(threads, &decoded), reference, "replay on {threads} threads");
    }
}

#[test]
fn s5b_features_replay_bit_exact_across_thread_counts() {
    // All growth-affecting S5b switches on: dead wood, reiteration, weather, damage, retention.
    let cfg = Cfg::parse("dead,reit,weather,damage,ret,crown,fol,shade,pipe");
    let ev = square_stand(13, 3, 2_500_000, 45);
    let grow = |threads: usize| {
        let pool = ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| {
            let mut s = Stand::with_cfg(ev.seed, &ev.members, cfg);
            for _ in 0..ev.years {
                s.step();
            }
            s.hash()
        })
    };
    let reference = grow(1);
    for threads in [2, 7, 16] {
        assert_eq!(grow(threads), reference, "S5b replay on {threads} threads");
    }
    let base = ev.replay().hash();
    assert_ne!(base, reference, "features change the tree");
}

#[test]
fn different_seed_or_address_gives_a_different_tree() {
    let a = square_stand(11, 1, 0, 20);
    let mut b = a.clone();
    b.seed ^= 1;
    let mut c = a.clone();
    c.members[0].0 += 1;
    let ha = grow_on(4, &a);
    assert_ne!(ha, grow_on(4, &b));
    assert_ne!(ha, grow_on(4, &c));
}

#[test]
fn deterministic_trig_is_accurate() {
    for deg in [0.0f64, 13.0, 45.0, 72.0, 90.0, 135.0, 200.0, 359.0] {
        let (s, c) = sincos_bam(deg_to_bam(deg));
        let r = deg.to_radians();
        assert!((s - r.sin()).abs() < 1e-8 && (c - r.cos()).abs() < 1e-8, "{deg}");
    }
}
