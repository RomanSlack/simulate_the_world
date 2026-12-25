//! `shaders/stand.slang` against `src/stand`: cohorts, patches and splits, bit for bit.

mod common;
use common::gpu::gpu;
use stw_ecology::stand::{CONIFER, cohort, patch, quota::split};
use stw_procgen_core::pcg4d;

const SPV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/test_stand.spv"));

#[test]
fn gpu_matches_cpu() {
    let Some(g) = gpu() else { return };
    let q: Vec<u32> = (0..200_000u32)
        .flat_map(|k| {
            let (a, b) = (pcg4d([k, 1, 2, 3]), pcg4d([k, 4, 5, 6]));
            let cap = b[0];
            let room: u32 = (0..4).map(|s| cap >> (8 * s) & 255).sum();
            // half the points near a face's edge, where the lattice wraps
            let i = if k & 1 == 0 { a[0] } else { a[0] & 0xffff };
            [a[2] % 6, i, a[1], b[1] % (room + 1), cap, b[2], b[3], 0]
        })
        .collect();
    let out = g.run(SPV, "stand_main", &[&q], q.len(), (q.len() as u32 / 8).div_ceil(64));
    for (c, o) in q.chunks_exact(8).zip(out.chunks_exact(8)) {
        let z = cohort(&CONIFER, 77, c[0], c[1], c[2]);
        let p = patch(77, c[0], c[1], c[2], 19);
        let cap: [u32; 4] = std::array::from_fn(|s| c[4] >> (8 * s) & 255);
        let s = split(c[3], pcg4d([c[5], 1, 2, 3]).map(|v| v >> 10), cap, c[6]);
        assert_eq!(o, [z[0] as u32, z[1] as u32, p[1], p[3], s[0], s[1], s[2], s[3]], "case {c:?}");
    }
    println!("{} cases agree on {}", q.len() / 8, g.name);
}
