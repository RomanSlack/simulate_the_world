//! growth@5 (trees-conifer-0014): the pinned table grows the tree the climb
//! scored, its new engine switches stay off in growth@1 to growth@4, golden
//! fixture (event log + state hashes at years 10, 40, 80 on 1, 2, 7 and 16
//! threads and in a second process), state encoding through growth@5's
//! decoder, and coexistence with growth@1 to growth@4.

use rayon::ThreadPoolBuilder;
use std::path::{Path, PathBuf};
use std::process::Command;
use stw_trees_conifer::growth::v2::{S5_SEED, Species, Stand, encode_state, square_stand};
use stw_trees_conifer::growth::v5::{self, decode_state, subalpine_fir};
use stw_trees_conifer::{GrowthSim, GrowthSimV2, GrowthSimV3, GrowthSimV4, GrowthSimV5};
use stw_world_state::{B3, Cache, Log, SimRegistry, SimTime, TICKS_PER_YEAR, World};

fn grow(s: &mut Stand, years: u16) {
    while s.year < years {
        s.step();
    }
}

fn on<T: Send>(threads: usize, f: impl FnOnce() -> T + Send) -> T {
    ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .unwrap()
        .install(f)
}

/// Seed set 1 tree 0 (address 7, 80 years) of the climb's `s1-d02`
/// (`conifer-eval measure --base growth@4 --set cap_table=0:1300/4000:1800/8000:300,
/// cap_table_order1=1,reach=0:1000/2200:1000/2700:100`).
const D02_T7: &str = "03aa64779142410fb99eae6b67382fc92d78d825d58af8ac6400f77a60c69f6f";

#[test]
fn pinned_table_grows_the_scored_tree() {
    let mut s = Stand::seeded(S5_SEED, &square_stand(7, 1, 2_500_000), subalpine_fir());
    grow(&mut s, 80);
    assert_eq!(s.spike_hash(), D02_T7);
}

#[test]
fn new_switches_are_off_in_frozen_tables() {
    let frozen: [Species; 5] = [
        Species::s5(),
        stw_trees_conifer::growth::v2::subalpine_fir(),
        stw_trees_conifer::growth::v3::subalpine_fir(),
        stw_trees_conifer::growth::v4::subalpine_fir(),
        Species::s5c(),
    ];
    for t in frozen {
        assert!(t.cap_table.is_empty() && !t.cap_table_order1 && t.cap_table_hi.is_empty());
        assert!(
            t.limb_age_table.is_empty() && t.needle_table.is_empty() && t.reach_table.is_empty()
        );
        assert_eq!(t.ground_stop_um, 0);
    }
    let g5 = subalpine_fir();
    let g4 = stw_trees_conifer::growth::v4::subalpine_fir();
    assert_eq!(g5.cap_table, v5::LIMB_CAP_BY_DEPTH);
    assert!(g5.cap_table_order1 && g5.cap_table_hi.is_empty());
    assert_eq!(g5.reach_table, v5::CAP_BY_REACH);
    assert!(g5.limb_age_table.is_empty() && g5.needle_table.is_empty());
    assert_eq!(g5.ground_stop_um, 0);
    // Everything else is growth@4's table.
    assert_eq!(
        (g5.cap_top_pm, g5.cap_deep_pm, g5.cap_depth_mm),
        (g4.cap_top_pm, g4.cap_deep_pm, g4.cap_depth_mm)
    );
    assert_eq!(
        (g5.tau_step_mm, g5.leader_pm, g5.needle_years),
        (g4.tau_step_mm, g4.leader_pm, g4.needle_years)
    );
    assert_eq!(g5.needle_area_per_m, g4.needle_area_per_m);
    assert_eq!(
        g5.voxel_um, g4.voxel_um,
        "decode_state relies on the same voxel"
    );
}

#[test]
fn encoding_resumes_bit_exactly() {
    let mut a = v5::stand(&[(7, 7, 0, 0), (8, 8, 2_500_000, 0)], Vec::new(), 26);
    grow(&mut a, 18);
    let bytes = encode_state(&a);
    let mut b = decode_state(&bytes).unwrap();
    assert_eq!(encode_state(&b), bytes);
    grow(&mut a, 26);
    grow(&mut b, 26);
    assert_eq!(encode_state(&a), encode_state(&b));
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
            (
                m["event"].as_str().unwrap().to_string(),
                m["year"].as_int().unwrap(),
                m["state_hash"].as_str().unwrap().to_string(),
            )
        })
        .collect()
}

fn expected() -> Vec<(String, i64, String)> {
    parse_lines(&std::fs::read_to_string(golden().join("growth5-expect.jsonl")).unwrap())
}

fn replay_golden(threads: usize) -> Vec<(String, i64, String)> {
    let log = Log::read(&golden().join("growth5.log.jsonl")).unwrap();
    assert!(log.events.iter().all(|e| e.sim == GrowthSimV5::sim_id()));
    let present = SimTime(log.events.iter().map(|e| e.t.0).max().unwrap() + 80 * TICKS_PER_YEAR);
    let world = World::from_events(log.events, present, B3::default()).unwrap();
    let reg = registry();
    let mut out = Vec::new();
    for target in world.targets() {
        let first = world.history(target)[0];
        let cache = Cache::memory();
        for y in [10, 40, 80] {
            let r = on(threads, || {
                world.replay(
                    &reg,
                    &cache,
                    target,
                    SimTime(first.t.0 + y * TICKS_PER_YEAR),
                )
            })
            .unwrap();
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
    let out = Command::new(env!("CARGO_BIN_EXE_conifer-eval"))
        .args(["golden-check", "--version", "5", "--threads", "5"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        parse_lines(&String::from_utf8(out.stdout).unwrap()),
        expected()
    );
}

#[test]
fn growth_1_to_5_coexist_in_one_registry() {
    let reg = registry();
    for id in [
        GrowthSim::sim_id(),
        GrowthSimV2::sim_id(),
        GrowthSimV3::sim_id(),
        GrowthSimV4::sim_id(),
        GrowthSimV5::sim_id(),
    ] {
        assert!(reg.resolve(&id).is_ok(), "{id:?}");
    }
}
