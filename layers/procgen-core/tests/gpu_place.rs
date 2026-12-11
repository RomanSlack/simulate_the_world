//! procgen-core-0008: placement on the GPU against the CPU.
//!
//! 1,024,000 level-22 cells x 4 candidates. Positions, seeds and integer
//! survivals must be bit-identical. Survival on a float density field
//! (p = 0.5 + 6 plain noise octaves, evaluated on each device) is subject to
//! the flip caveat (spec, Open questions 3): counted, not required to be 0.

mod common;
use common::{gpu::gpu, *};
use stw_procgen_core::noise::{LatticePoint, OctaveSpec, Transform, fbm, fbm_ref};
use stw_procgen_core::placement::*;
use stw_procgen_core::{CellKey, LayerSeed, ObjectKey};

const SPV: &[u8] = include_bytes!("../shaders/gen/test_place.spv");
const ROW: u32 = 256;
const CELLS: u32 = 1_024_000;

#[test]
fn gpu_placement_matches_cpu() {
    let Some(g) = gpu() else { return };
    let spec = PlacementSpec {
        layer: 30,
        level: 22,
        log2_count: 2,
        stream: 0,
    };
    let pls = LayerSeed::placement(GOLDEN_WORLD, spec.layer, 1);
    let nls = LayerSeed::new(GOLDEN_WORLD, 12, 1, 3);
    let table: Vec<OctaveSpec> = (0..6)
        .map(|o| OctaveSpec {
            w: 26 - o,
            amp: 0.3 * 0.5f32.powi(o as i32),
            transform: Transform::Plain,
        })
        .collect();
    let (face, bi, bj) = (4u32, 1_200_000u32, 2_300_000u32);
    let mut params = vec![
        pls.state[0],
        pls.state[1],
        pls.state[2],
        pls.state[3],
        nls.state[0],
        nls.state[1],
        nls.state[2],
        nls.state[3],
        spec.layer as u32,
        spec.level as u32,
        spec.log2_count,
        face,
        bi,
        bj,
        ROW,
        table.len() as u32,
    ];
    for o in &table {
        params.extend([o.w, o.amp.to_bits()]);
    }
    let n = CELLS * spec.count();
    let out = g.run(
        SPV,
        "place_main",
        &[&params],
        n as usize * 6,
        n.div_ceil(64),
    );
    let (mut pos_mismatch, mut seed_mismatch, mut q_mismatch) = (0u64, 0u64, 0u64);
    let (mut flips32, mut flips64, mut p_err) = (0u64, 0u64, 0f64);
    let mut survivors = 0u64;
    for gi in 0..n {
        let c = gi >> spec.log2_count;
        let index = gi & (spec.count() - 1);
        let cell = CellKey::new(face as u8, spec.level, bi + c % ROW, bj + c / ROW);
        let cand = candidate(
            &pls,
            &spec,
            ObjectKey {
                cell,
                layer: spec.layer,
                index,
            },
        );
        let o = &out[gi as usize * 6..gi as usize * 6 + 6];
        pos_mismatch += ((o[0], o[1]) != (cand.i, cand.j)) as u64;
        seed_mismatch += ((o[2], o[3]) != (cand.seed[2], cand.seed[3])) as u64;
        let t24 = ((c % ROW) << 24) / ROW;
        q_mismatch += ((o[4] & 1 == 1) != survives_q(cand.seed[2], t24)) as u64;
        let lp = LatticePoint {
            face: face as u8,
            i: cand.i,
            j: cand.j,
            sub: [0.0; 2],
        };
        let p32 = (0.5 + fbm(&lp, &table, 0, 1.0, &nls, 0).v).clamp(0.0, 1.0);
        let p64 = (0.5 + fbm_ref(&lp, &table, 0, 1.0, &nls, 0).v).clamp(0.0, 1.0);
        let pg = f32::from_bits(o[5]);
        p_err = p_err.max((pg as f64 - p64).abs());
        let sg = o[4] & 2 == 2;
        survivors += sg as u64;
        flips32 += (sg != survives(cand.seed[2], p32)) as u64;
        flips64 += (sg != ((cand.seed[2] >> 8) as f64 / 16_777_216.0 < p64)) as u64;
    }
    println!(
        "placement on {} ({n} candidates): position mismatches {pos_mismatch}, seed mismatches {seed_mismatch}, integer-survival mismatches {q_mismatch}",
        g.name
    );
    println!(
        "  float-density survival ({survivors} survivors): flips GPU vs CPU f32 {flips32}, GPU vs f64 reference {flips64}; max |p_gpu - p_f64| = {p_err:.2e}"
    );
    assert_eq!(pos_mismatch + seed_mismatch + q_mismatch, 0);
    assert!(p_err <= 1e-6);
}
