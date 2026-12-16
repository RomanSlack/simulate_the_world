//! bench-0007: determinism hashes. The node hash is cross-machine: llvmpipe must
//! reproduce the value pinned in `bench/paths/paths.toml` (pinned from the reference
//! GPU, see bench/README.md "Determinism"), and it must see a one-ulp change in a
//! generator constant.

use stw_bench::det::{fold, node_hash};
use stw_bench::manifest::{self, hash_hex, pose_hash_of};
use stw_bench::play::Scene;
use stw_bench::standin::{AMP0_M, NodeId};
use stw_render_core::{ContextDesc, GpuContext};

fn entry(name: &str) -> manifest::PathEntry {
    manifest::load().path.into_iter().find(|e| e.name == name).expect(name)
}

/// Nodes at every cell size from 1/64 m to 2^30 units, near the track and far from it
/// (relief is masked near the track, so both regimes are covered).
fn sample_nodes() -> Vec<NodeId> {
    let o = 1i64 << 31;
    let mut v = Vec::new();
    for shift in 0..=30u32 {
        for (dx, dy) in [(0i64, 0i64), (5, -3), (-40, 17), (1_000, 2_000)] {
            let cs = 8i64 << shift;
            v.push(NodeId { shift, x: o + dx * cs, y: o + dy * cs });
        }
    }
    v
}

#[test]
fn one_ulp_generator_change_changes_node_hash() {
    let e = entry("dive-orbit-to-valley");
    let p = e.load_path();
    let nodes = sample_nodes();
    let base = node_hash(&nodes, &e.terrain(&p)).0;
    assert_eq!(base, node_hash(&nodes, &e.terrain(&p)).0, "node hash is not repeatable");

    let mut t = e.terrain(&p);
    t.amp0_m = AMP0_M.next_up();
    assert_ne!(base, node_hash(&nodes, &t).0, "one ulp in the octave amplitude did not change the node hash");

    let mut t = e.terrain(&p);
    t.cfg.base_m = t.cfg.base_m.next_up();
    assert_ne!(base, node_hash(&nodes, &t).0, "one ulp in the base height did not change the node hash");

    // Selection is part of the hash: one node more or one node moved changes it.
    let t = e.terrain(&p);
    let mut more = nodes.clone();
    more.push(NodeId { shift: 3, x: (1 << 31) + 64, y: 1 << 31 });
    assert_ne!(base, node_hash(&more, &t).0);
    // Order does not matter (slots are claimed in arbitrary order on the GPU).
    let mut rev = nodes.clone();
    rev.reverse();
    assert_eq!(base, node_hash(&rev, &t).0);
}

/// Node and pose hashes on llvmpipe equal the values pinned from the reference GPU
/// (`node_hash_det`, `pose_hash_det`) on the Dive's three determinism frames at 1080p.
#[test]
fn llvmpipe_matches_pinned_node_and_pose_hashes() {
    let gpu = GpuContext::new(&ContextDesc::software()).expect("software adapter (llvmpipe)");
    let e = entry("dive-orbit-to-valley");
    let p = e.load_path();
    assert_eq!(hash_hex(pose_hash_of(&p, &e.determinism_frames)), e.pose_hash_det);
    let mut scene = Scene::new(&gpu, e.terrain(&p), 1920, 1080, 0.0, 3);
    let mut hashes = Vec::new();
    for &n in &e.determinism_frames {
        let r = scene.render_and_read(&gpu, &p, n);
        assert_eq!(r.dropped, 0, "frame {n}: pool overflow");
        let (h, dups) = node_hash(&r.ids, &scene.standin.terrain);
        assert_eq!(dups, 0, "frame {n}: duplicate node ids");
        hashes.push(h);
    }
    let got = hash_hex(fold(&hashes));
    assert_eq!(Some(&got), e.node_hash_det.as_ref(), "llvmpipe node hash {got} (frames {:?})", hashes.iter().map(|h| hash_hex(*h)).collect::<Vec<_>>());
}
