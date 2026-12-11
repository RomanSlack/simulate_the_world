//! growth@2 (trees-conifer-0002): port fidelity against spikes S5 and S5c,
//! golden fixture (event log + state hashes at years 10, 40, 80 on 1, 2, 7
//! and 16 threads and in a second process), state encoding, break-limb and
//! remove, and the numeric discipline (no `mul_add`, no libm).

use rayon::ThreadPoolBuilder;
use std::path::{Path, PathBuf};
use std::process::Command;
use stw_procgen_core::{CellKey, ObjectKey};
use stw_trees_conifer::GrowthSimV2;
use stw_trees_conifer::growth::v2::{S5_SEED, Species, Stand, decode_state, encode_state, square_stand};
use stw_world_state::json::{Map, Value};
use stw_world_state::{B3, Cache, Event, Inputs, Kind, Log, SimRegistry, SimTime, TICKS_PER_YEAR, Target, World};

fn grow(s: &mut Stand, years: u16) {
    while s.year < years {
        s.step();
    }
}

fn on<T: Send>(threads: usize, f: impl FnOnce() -> T + Send) -> T {
    ThreadPoolBuilder::new().num_threads(threads).build().unwrap().install(f)
}

/// Spike S5c `measure ret,shade,star,fol` tree 0 (address 7, 80 years), out/measure/s5c-final/arch.json
/// rerun 2026-12-11 at commit 2adc354; S5c README: "Tree 0 hash is ae20e45e80772085".
const S5C_FINAL_T0: &str = "ae20e45e80772085";
/// `s5-tree-growth grow 80 1` (also growth@1's port test).
const S5_1X1_80: &str = "b509713fe0ef19dd6e090206f3f51c0216d4cf2410d8046e4baa5af07c840c8b";

#[test]
fn s5c_table_reproduces_spike_s5c() {
    let mut s = Stand::seeded(S5_SEED, &square_stand(7, 1, 2_500_000), Species::s5c());
    grow(&mut s, 80);
    assert_eq!(&s.spike_hash()[..16], S5C_FINAL_T0);
}

#[test]
fn all_changes_off_reproduces_s5() {
    let mut s = Stand::seeded(S5_SEED, &square_stand(7, 1, 2_500_000), Species::s5());
    grow(&mut s, 80);
    assert_eq!(s.spike_hash(), S5_1X1_80);
}

#[test]
fn stand_replay_bit_exact_across_thread_counts() {
    // 3x3 stand, 30 years: shading between trees, shedding, fol and shade active.
    let run = || {
        let mut s = Stand::seeded(S5_SEED, &square_stand(11, 3, 2_500_000), stw_trees_conifer::growth::v2::subalpine_fir());
        grow(&mut s, 30);
        s.spike_hash()
    };
    let reference = on(1, run);
    for threads in [2, 7, 16] {
        assert_eq!(on(threads, run), reference, "{threads} threads");
    }
}

#[test]
fn encoding_resumes_bit_exactly() {
    let mut a = Stand::seeded(S5_SEED, &square_stand(7, 2, 2_500_000), stw_trees_conifer::growth::v2::subalpine_fir());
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

/// (event, year, state_hash) lines of growth2-expect.jsonl.
fn expected() -> Vec<(String, i64, String)> {
    std::fs::read_to_string(golden().join("growth2-expect.jsonl"))
        .unwrap()
        .lines()
        .map(|l| {
            let v = stw_world_state::json::parse(l).unwrap();
            let m = v.as_obj().unwrap();
            (m["event"].as_str().unwrap().to_string(), m["year"].as_int().unwrap(), m["state_hash"].as_str().unwrap().to_string())
        })
        .collect()
}

fn replay_golden(threads: usize) -> Vec<(String, i64, String)> {
    let log = Log::read(&golden().join("growth2.log.jsonl")).unwrap();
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
    let out = Command::new(env!("CARGO_BIN_EXE_conifer-eval")).args(["golden-check", "--threads", "5"]).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let got: Vec<(String, i64, String)> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| {
            let v = stw_world_state::json::parse(l).unwrap();
            let m = v.as_obj().unwrap();
            (m["event"].as_str().unwrap().to_string(), m["year"].as_int().unwrap(), m["state_hash"].as_str().unwrap().to_string())
        })
        .collect();
    assert_eq!(got, expected());
}

// ------------------------------------------------------------- break-limb and remove

fn small_world(extra: impl Fn(&Event) -> Vec<Event>) -> (World, Event) {
    let target = Target::Object(ObjectKey { cell: CellKey::new(4, 22, 1000, 2000), layer: 3, index: 1 });
    let mut p = Map::new();
    p.insert("species".into(), Value::str("abies-lasiocarpa"));
    p.insert("years".into(), Value::Int(24));
    p.insert("salt".into(), Value::Int(0));
    let g = Event::new(target, SimTime(0), Kind::Grow, GrowthSimV2::sim_id(), p, Inputs::hermetic(), vec![], "test");
    let mut ev = vec![g.clone()];
    ev.extend(extra(&g));
    (World::from_events(ev, SimTime(30 * TICKS_PER_YEAR), B3::default()).unwrap(), g)
}

fn at(g: &Event, year: i64, kind: Kind, params: &[(&str, i64)]) -> Event {
    let mut p = Map::new();
    for &(k, v) in params {
        p.insert(k.into(), Value::Int(v));
    }
    Event::new(g.target.clone(), SimTime(year * TICKS_PER_YEAR), kind, GrowthSimV2::sim_id(), p, Inputs::hermetic(), vec![g.id], "test")
}

#[test]
fn break_limb_removes_the_limb_and_growth_continues() {
    let reg = registry();
    let (plain, g) = small_world(|_| vec![]);
    let (broken, _) = small_world(|g| vec![at(g, 16, Kind::BreakLimb, &[("whorl", 8), ("limb", 0)])]);
    let a = plain.replay(&reg, &Cache::memory(), &g.target, plain.present).unwrap();
    let b = broken.replay(&reg, &Cache::memory(), &g.target, broken.present).unwrap();
    assert!(b.orphans.is_empty(), "{:?}", b.orphans);
    assert_ne!(a.state_hash, b.state_hash);
    assert!(b.summary.layer_slots[0] < a.summary.layer_slots[0], "fewer segments after the break");
    // Before the break the two histories agree.
    let a15 = plain.replay(&reg, &Cache::memory(), &g.target, SimTime(15 * TICKS_PER_YEAR)).unwrap();
    let b15 = broken.replay(&reg, &Cache::memory(), &g.target, SimTime(15 * TICKS_PER_YEAR)).unwrap();
    assert_eq!(a15.state_hash, b15.state_hash);
    // A limb that does not exist is an orphan; the tree is unchanged.
    let (missing, _) = small_world(|g| vec![at(g, 16, Kind::BreakLimb, &[("whorl", 8), ("limb", 63)])]);
    let c = missing.replay(&reg, &Cache::memory(), &g.target, missing.present).unwrap();
    assert_eq!(c.orphans.len(), 1);
    assert_eq!(c.state_hash, a.state_hash);
}

#[test]
fn remove_ends_the_tree() {
    let reg = registry();
    let (w, g) = small_world(|g| vec![at(g, 12, Kind::Remove, &[]), at(g, 14, Kind::BreakLimb, &[("whorl", 5), ("limb", 0)])]);
    let r = w.replay(&reg, &Cache::memory(), &g.target, w.present).unwrap();
    assert_eq!(r.summary.height_mm, 0);
    // Since world-state-0006 the merge may exclude the event before replay (conflict or
    // rejection) instead of replay orphaning it; either way it must be accounted once.
    assert_eq!(r.orphans.len() + w.merge.excluded.len(), 1, "an event after remove is orphaned or excluded");
    let early = w.replay(&reg, &Cache::memory(), &g.target, SimTime(11 * TICKS_PER_YEAR)).unwrap();
    assert!(early.summary.height_mm > 0);
}

#[test]
fn growth1_and_growth2_coexist_in_one_registry() {
    let reg = registry();
    assert!(reg.resolve(&stw_trees_conifer::GrowthSim::sim_id()).is_ok());
    assert!(reg.resolve(&GrowthSimV2::sim_id()).is_ok());
}

// ------------------------------------------------------------- numeric discipline

#[test]
fn growth_code_uses_only_basic_ieee_ops() {
    // Growth must be bit-exact on any IEEE-754 machine: + - * / sqrt and our own
    // polynomial sin/cos only. Fused multiply-add and platform libm calls differ
    // between machines and compilers.
    let forbidden = [
        "mul_add", ".sin(", ".cos(", ".tan(", ".exp(", ".exp2(", ".ln(", ".log(", ".log2(", ".log10(", ".powf(", ".powi(", ".atan(", ".atan2(", ".asin(",
        ".acos(", ".hypot(", ".cbrt(", ".sinh(", ".cosh(", ".tanh(", ".sin_cos(", ".exp_m1(", ".ln_1p(", "libm::", "f64::sin", "f64::exp",
    ];
    for f in ["src/growth/v1.rs", "src/growth/v2.rs", "src/growth/v3.rs", "src/growth/v4.rs", "src/sim_v4.rs"] {
        let src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(f)).unwrap();
        // Code only: comments may name what is avoided.
        let code: String = src.lines().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
        for bad in forbidden {
            assert!(!code.contains(bad), "{f} contains {bad}");
        }
    }
}
