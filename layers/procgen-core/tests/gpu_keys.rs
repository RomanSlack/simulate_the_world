//! procgen-core-0003: GPU key topology is bit-identical to the CPU on 10^6
//! keys, including every corner and edge cell of every face at every level.

mod common;
use common::{Rng, gpu::gpu, random_key};
use stw_procgen_core::{CellKey, Dir};

const SPV: &[u8] = include_bytes!("../shaders/gen/test_keys.spv");

fn cpu_row(k: &CellKey) -> [u32; 30] {
    let mut r = [0u32; 30];
    r[0..3].copy_from_slice(&k.parent().pack_gpu());
    for q in 0..4u8 {
        let b = 3 + 3 * q as usize;
        r[b..b + 3].copy_from_slice(&k.child(q).pack_gpu());
    }
    let mut rots = 0u32;
    for d in Dir::ALL {
        let nb = k.neighbor(d);
        let b = 15 + 3 * d as usize;
        r[b..b + 3].copy_from_slice(&nb.key.pack_gpu());
        rots |= (nb.rot as u32) << (2 * d as u32);
    }
    r[27] = rots;
    let (_, i0, j0, _) = k.footprint();
    r[28] = i0 as u32;
    r[29] = j0 as u32;
    r
}

fn test_keys() -> Vec<CellKey> {
    let mut keys = Vec::new();
    // Every corner cell and edge-midpoint cell of every face at every level.
    for face in 0..6u8 {
        for level in 0..=32u8 {
            let m = ((1u64 << level) - 1) as u32;
            let h = m / 2;
            for (i, j) in [
                (0, 0),
                (m, 0),
                (0, m),
                (m, m),
                (h, 0),
                (h, m),
                (0, h),
                (m, h),
                (h, h),
            ] {
                keys.push(CellKey::new(face, level, i, j));
            }
        }
    }
    let mut rng = Rng::new(0x9e0_0003);
    while keys.len() < 1_000_000 {
        let level = (rng.next() % 33) as u8;
        keys.push(random_key(&mut rng, level));
    }
    keys
}

#[test]
fn gpu_key_topology_matches_cpu() {
    let Some(g) = gpu() else { return };
    let keys = test_keys();
    let input: Vec<u32> = keys.iter().flat_map(|k| k.pack_gpu()).collect();
    let out = g.run(
        SPV,
        "keys_main",
        &[&input],
        keys.len() * 30,
        (keys.len() as u32).div_ceil(64),
    );
    let mut mismatched_keys = 0usize;
    for (n, k) in keys.iter().enumerate() {
        if out[n * 30..n * 30 + 30] != cpu_row(k) {
            if mismatched_keys < 5 {
                eprintln!(
                    "mismatch {k:?}: gpu {:?} cpu {:?}",
                    &out[n * 30..n * 30 + 30],
                    cpu_row(k)
                );
            }
            mismatched_keys += 1;
        }
    }
    println!(
        "procgen-core/key_gpu_mismatch on {} ({} keys) = {mismatched_keys}",
        g.name,
        keys.len()
    );
    assert_eq!(mismatched_keys, 0);
}
