//! growth@4 (trees-conifer-0011): the pinned table grows the trees the climb
//! scored, its new engine switches stay off in growth@1 to growth@3, golden
//! fixture (event log + state hashes at years 10, 40, 80 on 1, 2, 7 and 16
//! threads and in a second process), state encoding through growth@4's
//! decoder, the integer crown-outline summary, and coexistence with growth@1
//! to growth@3.

use rayon::ThreadPoolBuilder;
use std::path::{Path, PathBuf};
use std::process::Command;
use stw_trees_conifer::eval::arch::crown_outline_radius_m;
use stw_trees_conifer::growth::v2::{S5_SEED, Stand, encode_state, square_stand};
use stw_trees_conifer::growth::v4::{self, decode_state, subalpine_fir};
use stw_trees_conifer::sim_v4::outline_and_foliage;
use stw_trees_conifer::{GrowthSim, GrowthSimV2, GrowthSimV3, GrowthSimV4};
use stw_world_state::{B3, Cache, Log, SimRegistry, SimTime, TICKS_PER_YEAR, World};

fn grow(s: &mut Stand, years: u16) {
    while s.year < years {
        s.step();
    }
}

fn on<T: Send>(threads: usize, f: impl FnOnce() -> T + Send) -> T {
    ThreadPoolBuilder::new().num_threads(threads).build().unwrap().install(f)
}

/// `conifer-eval measure p31-g4-table --base growth@4` tree 0 (address 7, 80
/// years); equals the climbed `p30-b6` (`--base growth@3 --set ...`).
const P31_T0: &str = "94a7b228ea6a5fd8f5d67ef4bab52c0ae2baef36be07bdae7b51a600e8a38904";

#[test]
fn pinned_table_grows_the_scored_tree() {
    let mut s = Stand::seeded(S5_SEED, &square_stand(7, 1, 2_500_000), subalpine_fir());
    grow(&mut s, 80);
    assert_eq!(s.spike_hash(), P31_T0);
}

#[test]
fn new_switches_are_off_in_frozen_tables() {
    let g4 = subalpine_fir();
    for t in [stw_trees_conifer::growth::v2::Species::s5(), stw_trees_conifer::growth::v2::subalpine_fir(), stw_trees_conifer::growth::v3::subalpine_fir()] {
        assert_eq!(t.cap_top_pm, 0, "depth-dependent caps off");
        assert!(!t.tip_floor_local, "growth@3 tip floor adds to the stem");
        assert_eq!(t.tau_step_mm, 64);
        assert_eq!(t.neighbor_mass_mm_per_m2, 0);
        assert_eq!(t.voxel_um, g4.voxel_um, "decode_state relies on the same voxel");
    }
    assert_eq!(g4.tau_step_mm, v4::TAU_STEP_MM);
    assert_eq!((g4.cap_top_pm, g4.cap_deep_pm, g4.cap_depth_mm), (v4::CAP_TOP_PM, v4::CAP_DEEP_PM, v4::CAP_DEPTH_MM));
    assert!(g4.tip_floor_local);
    assert_eq!(g4.neighbor_mass_mm_per_m2, v4::NEIGHBOR_MASS_MM_PER_M2);
    assert_eq!(g4.neighbor_r_open, v4::NEIGHBOR_R_OPEN);
    // Needle area per shoot stays the measured value (trees-conifer-0011 criterion 3).
    assert_eq!(g4.needle_area_per_m, stw_trees_conifer::growth::v3::NEEDLE_AREA_PER_M);
}

#[test]
fn encoding_resumes_bit_exactly() {
    let mut a = v4::stand(&[(7, 7, 0, 0), (8, 8, 2_500_000, 0)], Vec::new(), 26);
    grow(&mut a, 18);
    let bytes = encode_state(&a);
    let mut b = decode_state(&bytes).unwrap();
    assert_eq!(encode_state(&b), bytes);
    grow(&mut a, 26);
    grow(&mut b, 26);
    assert_eq!(encode_state(&a), encode_state(&b));
}

#[test]
fn summary_outline_radius_matches_the_evaluation() {
    let mut s = v4::stand(&[(7, 7, 0, 0)], Vec::new(), 40);
    grow(&mut s, 40);
    let t = &s.trees[0];
    let nodes: Vec<([i32; 3], u32, u16, u8)> = t.nodes.iter().map(|n| (n.pos, n.parent, n.born, n.order)).collect();
    let (r_mm, _) = outline_and_foliage(&nodes, s.year, s.sp.needle_years);
    let r_eval = crown_outline_radius_m(t, s.year, &s.sp) * 1000.0;
    // Same definition; only shoots exactly on a sector boundary may fall in a neighbouring sector.
    assert!((r_mm as f64 - r_eval).abs() <= 0.005 * r_eval + 1.0, "integer {r_mm} mm vs evaluation {r_eval:.1} mm");
}

// ------------------------------------------------------------- golden fixture

fn golden() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn registry() -> SimRegistry {
    let mut r = SimRegistry::new();
    stw_trees_conifer::register_all(&mut r);
    r
}

fn parse_lines(text: &str) -> Vec<(String, i64, String)> {
    text.lines()
        .map(|l| {
            let v = stw_world_state::json::parse(l).unwrap();
            let m = v.as_obj().unwrap();
            (m["event"].as_str().unwrap().to_string(), m["year"].as_int().unwrap(), m["state_hash"].as_str().unwrap().to_string())
        })
        .collect()
}

fn expected() -> Vec<(String, i64, String)> {
    parse_lines(&std::fs::read_to_string(golden().join("growth4-expect.jsonl")).unwrap())
}

fn replay_golden(threads: usize) -> Vec<(String, i64, String)> {
    let log = Log::read(&golden().join("growth4.log.jsonl")).unwrap();
    assert!(log.events.iter().all(|e| e.sim == GrowthSimV4::sim_id()));
    let present = SimTime(log.events.iter().map(|e| e.t.0).max().unwrap() + 80 * TICKS_PER_YEAR);
    let world = World::from_events(log.events, present, B3::default()).unwrap();
    let reg = registry();
    let mut out = Vec::new();
    for target in world.targets() {
        let first = world.history(target)[0];
        let cache = Cache::memory();
        for y in [10, 40, 80] {
            let r = on(threads, || world.replay(&reg, &cache, target, SimTime(first.t.0 + y * TICKS_PER_YEAR))).unwrap();
            assert!(r.orphans.is_empty());
            out.push((first.id.to_string(), y, r.state_hash.to_string()));
        }
    }
    out
}

#[test]
fn golden_fixture_identical_on_1_2_7_16_threads() {
    let expect = expected();
    assert_eq!(expect.len(), 6, "2 targets x years 10, 40, 80");
    for threads in [1, 2, 7, 16] {
        assert_eq!(replay_golden(threads), expect, "{threads} threads");
    }
}

#[test]
fn golden_fixture_identical_in_a_second_process() {
    let out = Command::new(env!("CARGO_BIN_EXE_conifer-eval")).args(["golden-check", "--version", "4", "--threads", "5"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(parse_lines(&String::from_utf8(out.stdout).unwrap()), expected());
}

#[test]
fn growth_1_to_4_coexist_in_one_registry() {
    let reg = registry();
    for id in [GrowthSim::sim_id(), GrowthSimV2::sim_id(), GrowthSimV3::sim_id(), GrowthSimV4::sim_id()] {
        assert!(reg.resolve(&id).is_ok(), "{id:?}");
    }
}
