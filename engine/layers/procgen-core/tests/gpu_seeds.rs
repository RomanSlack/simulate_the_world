//! procgen-core-0004: GPU seed4 is bit-identical to the CPU.
//! Metric: `procgen-core/hash_cpu_gpu_mismatch` on the 10^7-key golden run,
//! plus object and part keys. Run on llvmpipe with `STW_GPU=llvmpipe`.

mod common;
use common::{gpu::gpu, *};
use stw_procgen_core::{LayerSeed, rand01};

const SPV: &[u8] = include_bytes!("../shaders/gen/test_seeds.spv");
const CHUNK: usize = 64 * 65535;

/// Run `items` keys of `nw` words; returns mismatching items.
fn run_and_compare(
    g: &gpu::Gpu,
    world: u64,
    layer: u16,
    version: u32,
    nw: usize,
    words: &[u32],
) -> usize {
    let ls = LayerSeed::new(world, layer, version, nw);
    let items = words.len() / nw;
    let mut bad = 0;
    let mut start = 0;
    while start < items {
        let n = CHUNK.min(items - start);
        // stream = stream_base + (local idx & 7); choose base so it equals global idx & 7.
        let params = [
            world as u32,
            (world >> 32) as u32,
            version,
            layer as u32,
            nw as u32,
            0,
        ];
        let out = g.run(
            SPV,
            "seeds_main",
            &[&params, &words[start * nw..(start + n) * nw]],
            n * 5,
            (n as u32).div_ceil(64),
        );
        for t in 0..n {
            let w = &words[(start + t) * nw..(start + t + 1) * nw];
            let s = ls.seed4(w, (t & 7) as u32);
            let expect = [s[0], s[1], s[2], s[3], rand01(s[0]).to_bits()];
            if out[t * 5..t * 5 + 5] != expect {
                bad += 1;
            }
        }
        start += n;
    }
    bad
}

#[test]
fn gpu_seed4_matches_cpu() {
    let Some(g) = gpu() else { return };
    assert_eq!(CHUNK % 8, 0);
    let keys = golden_cell_keys();
    let words: Vec<u32> = keys.iter().flat_map(|k| k.words()).collect();
    let bad_cells = run_and_compare(&g, GOLDEN_WORLD, GOLDEN_LAYER, GOLDEN_VERSION, 3, &words);

    // Object keys (two chunks) and part keys (generic loop, three chunks).
    let cases = golden_seed_cases();
    let mut bad_long = 0;
    for nw in [5usize, 10] {
        for c in cases.iter().filter(|c| c.words.len() == nw).take(1) {
            // Group by one (world, layer, version); vary the key words.
            let mut rng = Rng::new(nw as u64);
            let mut words = Vec::new();
            for _ in 0..1_000_000 / nw {
                words.extend(c.words.iter().map(|w| w ^ rng.next() as u32));
            }
            bad_long += run_and_compare(&g, c.world, c.layer, c.version, nw, &words);
        }
    }
    println!(
        "procgen-core/hash_cpu_gpu_mismatch on {}: {bad_cells} of {} cell keys, {bad_long} of 300,000 object/part keys",
        g.name,
        keys.len()
    );
    assert_eq!(bad_cells + bad_long, 0);
}
