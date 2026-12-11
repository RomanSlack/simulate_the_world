//! ecology-0005: community_at and stratum_cover on the GPU against the CPU reference.
//!
//! 10^6 random points at levels 18 to 24 (uniform), on the synthetic field (always) and on the
//! built field (when present). State words and cover words must be bit-identical.

mod common;
use common::{gpu::gpu, *};
use stw_ecology::CommunityField;
use stw_ecology::gpu::GpuField;
use stw_procgen_core::pcg4d;

const SPV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/test_field.spv"));
const POINTS: u32 = 1_000_000;

/// Points uniform over level-21 cell range [i0, i1) x [j0, j1) (with sub-cell offsets), levels
/// uniform in 18..=24.
fn points(i0: u32, i1: u32, j0: u32, j1: u32, salt: u32) -> Vec<u32> {
    let mut q = Vec::with_capacity(POINTS as usize * 4);
    for n in 0..POINTS {
        let r = pcg4d([n, salt, 0xEC05, 21]);
        let i = ((i0 + r[0] % (i1 - i0)) << 11) | (r[1] & 2047);
        let j = ((j0 + r[2] % (j1 - j0)) << 11) | ((r[1] >> 11) & 2047);
        q.extend([4, i, j, 18 + r[3] % 7]);
    }
    q
}

fn compare(name: &str, f: &CommunityField, q: &[u32]) {
    let t = std::time::Instant::now();
    let Some(g) = gpu() else { return };
    eprintln!("{name}: device {:.1} s", t.elapsed().as_secs_f64());
    let b = GpuField::build(f);
    eprintln!(
        "{name}: buffers {} MB, built {:.1} s",
        ((b.tables.len() + b.slots.len() + b.state.len() + b.cover.len()) * 4) >> 20,
        t.elapsed().as_secs_f64()
    );
    let out = g.run(
        SPV,
        "field_main",
        &[&b.tables, &b.slots, &b.state, &b.cover, &b.cover_table, q],
        q.len() / 4 * 6,
        (q.len() as u32 / 4).div_ceil(64),
    );
    eprintln!("{name}: GPU done {:.1} s", t.elapsed().as_secs_f64());
    let (mut state_mismatch, mut cover_mismatch, mut with_data) = (0u64, 0u64, 0u64);
    let mut per_level = [0u64; 33];
    for (k, p) in q.chunks_exact(4).enumerate() {
        let (face, i, j, level) = (p[0], p[1], p[2], p[3] as u8);
        let s = f.state_word(face, i, j, level);
        let c = f.cover_words(face, i, j, level);
        let o = &out[k * 6..k * 6 + 6];
        state_mismatch += (o[0] != s) as u64;
        let gc = (o[1] == 1).then(|| {
            let mut v = [0u16; 8];
            for w in 0..4 {
                v[2 * w] = (o[2 + w] & 0xFFFF) as u16;
                v[2 * w + 1] = (o[2 + w] >> 16) as u16;
            }
            v
        });
        cover_mismatch += (gc != c) as u64;
        with_data += c.is_some() as u64;
        per_level[level as usize] += 1;
    }
    println!(
        "{name} on {}: {} points (levels 18..24: {:?}), {with_data} with data; state mismatches {state_mismatch}, cover mismatches {cover_mismatch}",
        g.name,
        q.len() / 4,
        &per_level[18..25]
    );
    assert!(
        with_data > (q.len() / 4) as u64 / 8,
        "too few points with data to mean anything"
    );
    assert_eq!(state_mismatch + cover_mismatch, 0);
}

#[test]
fn gpu_matches_cpu_on_synthetic_field() {
    let f = synthetic_field();
    // one page of margin around the data, so edges and holes are exercised
    let q = points(
        PI0 * 64 - 64,
        (PI0 + NP) * 64 + 64,
        PJ0 * 64 - 64,
        (PJ0 + NP) * 64 + 64,
        1,
    );
    compare("synthetic field", &f, &q);
}

#[test]
fn gpu_matches_cpu_on_built_field() {
    let Some(dir) = real_field_dir() else { return };
    let f = CommunityField::load(&dir).unwrap();
    let keys = &f.state[&21].keys;
    let i0 = keys.iter().map(|k| k.1).min().unwrap() * 64;
    let i1 = (keys.iter().map(|k| k.1).max().unwrap() + 1) * 64;
    let j0 = keys.iter().map(|k| k.2).min().unwrap() * 64;
    let j1 = (keys.iter().map(|k| k.2).max().unwrap() + 1) * 64;
    compare(
        &format!("built field {}", dir.display()),
        &f,
        &points(i0, i1, j0, j1, 2),
    );
}
