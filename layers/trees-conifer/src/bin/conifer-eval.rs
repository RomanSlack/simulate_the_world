//! growth@2 evaluation and golden fixture (trees-conifer-0002), headless, CPU only.
//!
//!   conifer-eval measure <tag> [--seeds 1|2 | --addrs a,b,..] [--quick] [--s5c | --base growth@2|growth@3] [--set k=v,...]
//!       grow 4 open-grown 80-year firs (seed set 1: addresses 7-10, set 2: 21-24),
//!       write arch.json and side-view coverage renders to $TC_MEASURE/<tag>
//!       (default $STW_DATA/trees-conifer/measure); score with eval/score.py.
//!       the table is growth@5's unless --base or --s5c;
//!       --set overrides species parameters (exploration only, never replayed);
//!       tables as key=x:y/x:y (cap_table, cap_table_hi, limb_age, needle_table, reach).
//!       Also writes crown.jsonl (the crownprofile rows of the same trees, 0.25 m
//!       bins) for eval/crown_evidence.py (trees-conifer-0014).
//!   conifer-eval golden-author [--version 2|3|4|5]   write tests/golden/growth<N>.log.jsonl and growth<N>-expect.jsonl
//!   conifer-eval golden-check [--version 2|3|4|5] [--threads N]   replay the golden log, one JSON line per (event, year)
//!   conifer-eval cold [--reps N]      cold replay of the golden open-grown tree on one thread
//!   conifer-eval compare [--years N] [--spacing-mm S] [--address A] [--foliage A,B,..] [--capture r95|out] [--base growth@2|growth@3] [--set k=v,...]
//!       world-state open question 3 for growth@2/3/4: centre tree of a 5x5 grow-stand vs the
//!       same tree with the other 24 captured as neighbour cones at each foliage density
//!       (mm of shoot per voxel), plus open grown. One JSON line per run.
//!   conifer-eval crownprofile [--seeds 1|2 | --addrs a,b,..] [--base growth@N] [--bin-mm 250] [--set k=v,...]
//!       trees-conifer-0013: crown profile of the open-grown 80-year measure trees for the
//!       lower-crown evidence: per height bin, foliated shoot length and the 95th
//!       percentile / max horizontal distance of foliated shoot ends from the stem axis
//!       (Ferrarese et al. 2015's crown envelope). One JSON line per tree.

use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::time::Instant;
use stw_procgen_core::{CellKey, ObjectKey};
use stw_trees_conifer::eval::{Optics, arch, render};
use stw_trees_conifer::growth::v2::{Neighbor, S5_SEED, Species, Stand, Tree, s5_key, square_stand, subalpine_fir};
use stw_trees_conifer::{GrowthSimV2, GrowthSimV3, GrowthSimV4, GrowthSimV5};
use stw_world_state::json::{Map, Value};
use stw_world_state::layers::layer_id;
use stw_world_state::{B3, Cache, Event, Inputs, Kind, Log, LogHeader, Sim, SimId, SimRegistry, SimTime, TICKS_PER_YEAR, Target, World};

/// 2020-01-01T12:00 TT (the Two Trees present).
const PRESENT: i64 = 631_152_000_000_000;
const AUTHOR: &str = "claude-agent-trees2";
const YEARS: i64 = 80;
const CHECK_YEARS: [i64; 3] = [10, 40, 80];

fn args() -> Vec<String> {
    std::env::args().collect()
}
fn flag(name: &str) -> Option<String> {
    let a = args();
    a.iter().position(|x| x == name).and_then(|p| a.get(p + 1)).cloned()
}
fn has(name: &str) -> bool {
    args().iter().any(|a| a == name)
}
fn loadavg() -> String {
    std::fs::read_to_string("/proc/loadavg").unwrap_or_default().split_whitespace().take(3).collect::<Vec<_>>().join(" ")
}
/// Growth version of the golden fixture (`--version`, default 2).
fn golden_version() -> u32 {
    flag("--version").map(|v| v.parse().expect("--version 2|3|4|5")).unwrap_or(2)
}
fn golden_sim(v: u32) -> SimId {
    match v {
        5 => GrowthSimV5::sim_id(),
        4 => GrowthSimV4::sim_id(),
        3 => GrowthSimV3::sim_id(),
        _ => GrowthSimV2::sim_id(),
    }
}
fn golden_author_name(v: u32) -> &'static str {
    match v {
        5 => "claude-agent-trees7",
        4 => "claude-agent-trees5",
        3 => "claude-agent-trees3",
        _ => AUTHOR,
    }
}
fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn main() {
    match args().get(1).map(String::as_str) {
        Some("measure") => measure(),
        Some("golden-author") => golden_author(),
        Some("golden-check") => golden_check(),
        Some("cold") => cold(),
        Some("compare") => compare(),
        Some("nbprofile") => nbprofile(),
        Some("crownprofile") => crownprofile(),
        _ => {
            eprintln!("usage: conifer-eval measure|golden-author|golden-check|cold|compare|nbprofile|crownprofile (see source header)");
            std::process::exit(2);
        }
    }
}

// ------------------------------------------------------------- measure

/// `--base growth@2|growth@3|growth@4|growth@5` (default growth@5).
fn base_name() -> String {
    flag("--base").unwrap_or_else(|| "growth@5".into())
}

/// The pinned table of a growth version.
fn table(base: &str) -> Species {
    match base {
        "growth@2" => subalpine_fir(),
        "growth@3" => stw_trees_conifer::growth::v3::subalpine_fir(),
        "growth@4" => stw_trees_conifer::growth::v4::subalpine_fir(),
        "growth@5" => stw_trees_conifer::growth::v5::subalpine_fir(),
        b => panic!("unknown --base {b}"),
    }
}

/// Open-grown crown-outline radius by age, mm: mean of the 4 growth@3 seed-set-1
/// open-grown firs (`conifer-eval nbprofile --n 1`, trees-conifer-0010). Flat past
/// 80 years (not measured beyond).
const NB_R_OPEN_TC0010: &[(i64, i64)] = &[(0, 0), (10, 84), (20, 284), (30, 687), (40, 1169), (50, 1658), (60, 2136), (70, 2624), (80, 3109)];

/// Exploration-only overrides of the species table (`k=v,...`, integers).
fn apply_set(sp: &mut Species, op: &mut Optics, set: &str) {
    for kv in set.split(',').filter(|x| !x.is_empty()) {
        let (k, v) = kv.split_once('=').expect("--set k=v");
        // trees-conifer-0014 tables: `key=x:y/x:y/...` (integers), leaked for 'static (exploration only).
        if matches!(k, "cap_table" | "cap_table_hi" | "limb_age" | "needle_table" | "reach") {
            let t: Vec<(i64, i64)> = v
                .split('/')
                .map(|p| {
                    let (a, b) = p.split_once(':').expect("table row x:y");
                    (a.parse().expect("integer"), b.parse().expect("integer"))
                })
                .collect();
            let t: &'static [(i64, i64)] = Box::leak(t.into_boxed_slice());
            match k {
                "cap_table" => sp.cap_table = t,
                "cap_table_hi" => sp.cap_table_hi = t,
                "limb_age" => sp.limb_age_table = t,
                "needle_table" => sp.needle_table = t,
                _ => sp.reach_table = t,
            }
            continue;
        }
        let n: i64 = v.parse().expect("integer value");
        match k {
            "shed_pm" => sp.shed_pm = n as u64,
            "min_shoot_um" => sp.min_shoot_um = n,
            "needle_years" => sp.needle_years = n as u16,
            "shade_k_pm" => sp.shade_k_pm = n as u64,
            "whorl_min" => sp.whorl_min = n as u64,
            "whorl_extra" => sp.whorl_extra = n as u64,
            "internodal_max" => sp.internodal_max = n as u64,
            "internodal_min_um" => sp.internodal_min_um = n,
            "break1" => sp.break_pm[1] = n as u64,
            "break2" => sp.break_pm[2] = n as u64,
            "break3" => sp.break_pm[3] = n as u64,
            "cap1" => sp.cap_um[1] = n,
            "cap2" => sp.cap_um[2] = n,
            "cap3" => sp.cap_um[3] = n,
            "fork1_um" => sp.fork1_um = n,
            "fork2_um" => sp.fork2_um = n,
            "lambda_pm" => sp.lambda_pm = n as u128,
            // trees-conifer-0011 exploration: shoot geometry and bud survival.
            "whorl_angle_deg" => sp.whorl_angle_deg = n as f64,
            "fork_angle_deg" => sp.fork_angle_deg = n as f64,
            "jitter1_pm" => sp.jitter[1] = n as f64 / 1000.0,
            "jitter2_pm" => sp.jitter[2] = n as f64 / 1000.0,
            "jitter3_pm" => sp.jitter[3] = n as f64 / 1000.0,
            "droop1_pm" => sp.droop[1] = n as f64 / 1000.0,
            "droop2_pm" => sp.droop[2] = n as f64 / 1000.0,
            "droop3_pm" => sp.droop[3] = n as f64 / 1000.0,
            "max_dormant" => sp.max_dormant = n as u8,
            "cap0" => sp.cap_um[0] = n,
            "cap_top_pm" => sp.cap_top_pm = n,
            "cap_deep_pm" => sp.cap_deep_pm = n,
            "cap_depth_mm" => sp.cap_depth_mm = n.max(1),
            "tip_local" => sp.tip_floor_local = n > 0,
            "cap_table_order1" => sp.cap_table_order1 = n > 0,
            "ground_stop_um" => sp.ground_stop_um = n,
            "la_sa_pm" => sp.la_sa = n as f64 / 1000.0,
            "leader_pm" => sp.leader_pm = n,
            // Shoot widths (evaluation only): terms of the measured ruler, or S5c's ruler.
            "star_proj_pm" => op.star_proj = n as f64 / 1000.0,
            "capsule_pm" => op.capsule_per_silhouette = n as f64 / 1000.0,
            "legacy_star_pm" => op.legacy_star_total = Some(n as f64 / 1000.0),
            // One-sided needle area per metre of shoot in mm^2 per m, for growth and evaluation alike.
            "needle_area_mm2" => {
                sp.needle_area_per_m = n as f64 * 1e-6;
                op.needle_area_per_m = sp.needle_area_per_m;
            }
            "tau_step_mm" => sp.tau_step_mm = n as u64,
            "tip_radius_um" => sp.tip_radius_m = n as f64 * 1e-6,
            "neighbor_foliage_mm" => sp.neighbor_foliage_mm = n as u32,
            // trees-conifer-0010 captured-neighbour candidates.
            "nb_mass" => sp.neighbor_mass_mm_per_m2 = n as u64,
            "nb_ropen" => sp.neighbor_r_open = if n > 0 { NB_R_OPEN_TC0010 } else { &[] },
            "nb_base_pm" => sp.neighbor_crown_base_pm = n,
            "nb_layered" => sp.neighbor_layered = n > 0,
            "nb_c0" => sp.neighbor_base_c0_pm = n,
            "nb_spread" => sp.neighbor_spread_pm = n,
            _ => panic!("unknown --set key {k}"),
        }
    }
}

fn write_pnm(path: &Path, magic: &str, w: usize, h: usize, data: &[u8]) {
    let mut v = format!("{magic}\n{w} {h}\n255\n").into_bytes();
    v.extend_from_slice(data);
    std::fs::write(path, v).unwrap();
}

/// Box-downsample coverage (fraction of hit samples) by `f`, as u8.
fn down_cov(c: &render::Canvas, f: usize) -> (usize, usize, Vec<u8>) {
    let (w, h) = (c.w / f, c.h / f);
    let mut v = vec![0u8; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut s = 0u32;
            for yy in 0..f {
                for xx in 0..f {
                    s += c.hit[(y * f + yy) * c.w + x * f + xx] as u32;
                }
            }
            v[y * w + x] = (s * 255 / (f * f) as u32) as u8;
        }
    }
    (w, h, v)
}

fn down_col(c: &render::Canvas, f: usize) -> (usize, usize, Vec<u8>) {
    let (w, h) = (c.w / f, c.h / f);
    let mut v = vec![0u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            for k in 0..3 {
                let mut s = 0u32;
                for yy in 0..f {
                    for xx in 0..f {
                        s += c.col[(y * f + yy) * c.w + x * f + xx][k] as u32;
                    }
                }
                v[(y * w + x) * 3 + k] = (s / (f * f) as u32) as u8;
            }
        }
    }
    (w, h, v)
}

fn measure() {
    let tag = args().get(2).cloned().expect("measure <tag>");
    let alt = flag("--seeds").as_deref() == Some("2");
    let quick = has("--quick");
    let set = flag("--set").unwrap_or_default();
    let base = if has("--s5c") { "s5c".to_string() } else { base_name() };
    let addrs: Vec<u64> = if let Some(a) = flag("--addrs") {
        // Any address list (trees-conifer-0011 climb set: 16 trees, 101-116, to average out chaotic growth).
        a.split(',').map(|x| x.parse().expect("--addrs a,b,..")).collect()
    } else if quick {
        vec![7, 8]
    } else if alt {
        vec![21, 22, 23, 24]
    } else {
        vec![7, 8, 9, 10]
    };
    let root = std::env::var("TC_MEASURE").map(PathBuf::from).unwrap_or_else(|_| {
        PathBuf::from(std::env::var("STW_DATA").unwrap_or_else(|_| "/data/stw".into())).join("trees-conifer/measure")
    });
    let dir = root.join(&tag);
    std::fs::create_dir_all(&dir).unwrap();
    let la0 = loadavg();
    let years = YEARS as u16;
    // Trees grow in parallel (each also uses the pool inside); results in address order.
    let rows: Vec<(String, f64, String, String)> = addrs
        .par_iter()
        .enumerate()
        .map(|(k, &addr)| {
            let mut sp = if base == "s5c" { Species::s5c() } else { table(&base) };
            let mut op = Optics::default();
            apply_set(&mut sp, &mut op, &set);
            let t0 = Instant::now();
            let mut s = Stand::seeded(S5_SEED, &square_stand(addr, 1, 2_500_000), sp);
            while s.year < years {
                s.step();
            }
            let secs = t0.elapsed().as_secs_f64();
            let t = &s.trees[0];
            let a = arch::measure(t, s.year, &s.sp, &op);
            for view in 0..2u8 {
                let c = render::render_tree(t, s.year, &s.sp, &op, view, 2048, a.height_m);
                let (w, h, cov) = down_cov(&c, 4);
                write_pnm(&dir.join(format!("t{k}-v{view}-cov.pgm")), "P5", w, h, &cov);
                let (w, h, col) = down_col(&c, 2);
                write_pnm(&dir.join(format!("t{k}-v{view}-col.ppm")), "P6", w, h, &col);
            }
            eprintln!("{tag} tree {k}: h {:.2} m dbh {:.1} cm crown r95 {:.2} m nodes {} grow {:.2} s", a.height_m, a.dbh_cm, a.crown_radius95_m, a.nodes, secs);
            let hash = s.spike_hash();
            let crown = crown_row(t, s.year, &s.sp, addr, &base, 250_000, &hash);
            (a.to_json(), secs, hash, crown)
        })
        .collect();
    let json = format!(
        "{{\"cfg\":\"{base}{}{}\",\"tag\":\"{tag}\",\"years\":{years},\"addresses\":{:?},\"grow_s\":[{}],\"hashes\":[{}],\"loadavg_start\":\"{la0}\",\"loadavg_end\":\"{}\",\"trees\":[{}]}}\n",
        if set.is_empty() { "" } else { "+" },
        set,
        addrs,
        rows.iter().map(|r| format!("{:.3}", r.1)).collect::<Vec<_>>().join(","),
        rows.iter().map(|r| format!("\"{}\"", r.2)).collect::<Vec<_>>().join(","),
        loadavg(),
        rows.iter().map(|r| r.0.clone()).collect::<Vec<_>>().join(",")
    );
    std::fs::write(dir.join("arch.json"), json).unwrap();
    std::fs::write(dir.join("crown.jsonl"), rows.iter().map(|r| r.3.clone() + "\n").collect::<String>()).unwrap();
    eprintln!("wrote {}", dir.display());
}

// ------------------------------------------------------------- golden fixture

fn registry() -> SimRegistry {
    let mut r = SimRegistry::new();
    stw_trees_conifer::register_all(&mut r);
    r
}

fn object(i: u32, j: u32, index: u32) -> Target {
    Target::Object(ObjectKey { cell: CellKey::new(4, 22, i, j), layer: layer_id("ecology").unwrap(), index })
}

fn grow_event(v: u32, target: Target, salt: i64, neighbors: &[(i64, i64, i64, i64, &str, i64)]) -> Event {
    let mut params = Map::new();
    params.insert("species".into(), Value::str("abies-lasiocarpa"));
    params.insert("years".into(), Value::Int(YEARS));
    params.insert("salt".into(), Value::Int(salt));
    let mut inputs = Inputs::hermetic();
    let nb: Vec<Value> = neighbors
        .iter()
        .map(|&(e, n, h, r, sp, a)| Value::Arr(vec![Value::Int(e), Value::Int(n), Value::Int(h), Value::Int(r), Value::str(sp), Value::Int(a)]))
        .collect();
    inputs.fields.insert("neighbors".into(), Value::Arr(nb));
    let mut prov = Map::new();
    prov.insert("fixture".into(), Value::str("trees-conifer-0002 golden: invented site, not a real tree"));
    inputs.fields.insert("provenance".into(), Value::Obj(prov));
    Event::new(target, SimTime(PRESENT - YEARS * TICKS_PER_YEAR), Kind::Grow, golden_sim(v), params, inputs, vec![], golden_author_name(v))
}

/// Tree A open grown with limb 1 of whorl 40 broken at year 52; tree B with three captured neighbours.
fn golden_events(v: u32) -> Vec<Event> {
    let a = grow_event(v, object(123_604, 1_086_898, 70), 0, &[]);
    let mut p = Map::new();
    p.insert("whorl".into(), Value::Int(40));
    p.insert("limb".into(), Value::Int(1));
    let brk = Event::new(a.target.clone(), SimTime(a.t.0 + 52 * TICKS_PER_YEAR), Kind::BreakLimb, golden_sim(v), p, Inputs::hermetic(), vec![a.id], golden_author_name(v));
    let b = grow_event(
        v,
        object(125_694, 1_092_945, 80),
        3,
        &[(3200, 1500, 11800, 2400, "abies-lasiocarpa", 75), (-2600, -2900, 14600, 2900, "picea-engelmannii", 95), (500, -4100, 6200, 1500, "abies-lasiocarpa", 40)],
    );
    vec![a, brk, b]
}

/// (genesis event id, year, state hash) for every golden target and check year, replayed
/// in increasing year order on one cache per target, on a pool of `threads`.
pub fn golden_hashes(world: &World, threads: usize) -> Vec<(String, i64, String)> {
    let reg = registry();
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
    let mut out = Vec::new();
    for target in world.targets() {
        let first = world.history(target)[0];
        let cache = Cache::memory();
        for y in CHECK_YEARS {
            let r = pool.install(|| world.replay(&reg, &cache, target, SimTime(first.t.0 + y * TICKS_PER_YEAR))).unwrap();
            assert!(r.orphans.is_empty(), "golden fixture has an orphan: {:?}", r.orphans);
            out.push((first.id.to_string(), y, r.state_hash.to_string()));
        }
    }
    out
}

fn golden_world(v: u32) -> World {
    let log = Log::read(&golden_dir().join(format!("growth{v}.log.jsonl"))).unwrap();
    World::from_events(log.events, SimTime(PRESENT), B3::default()).unwrap()
}

fn golden_author() {
    let v = golden_version();
    let events = golden_events(v);
    let reg = registry();
    for e in &events {
        reg.resolve(&e.sim).unwrap().validate(e).unwrap();
        assert!(e.canonical_json().len() <= 1024);
    }
    let log = Log { header: LogHeader { log_id: format!("trees-conifer-golden-growth{v}"), author: golden_author_name(v).into(), base: "NP-1991-2020@placeholder".into() }, events };
    std::fs::create_dir_all(golden_dir()).unwrap();
    std::fs::write(golden_dir().join(format!("growth{v}.log.jsonl")), log.to_jsonl()).unwrap();
    let world = golden_world(v);
    let mut text = String::new();
    for (ev, y, h) in golden_hashes(&world, std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)) {
        let mut m = Map::new();
        m.insert("event".into(), Value::str(ev));
        m.insert("year".into(), Value::Int(y));
        m.insert("state_hash".into(), Value::str(h));
        text.push_str(&stw_world_state::json::canonical(&Value::Obj(m)));
        text.push('\n');
    }
    std::fs::write(golden_dir().join(format!("growth{v}-expect.jsonl")), &text).unwrap();
    print!("{text}");
}

fn golden_check() {
    let threads: usize = flag("--threads").and_then(|t| t.parse().ok()).unwrap_or(1);
    for (ev, y, h) in golden_hashes(&golden_world(golden_version()), threads) {
        let mut m = Map::new();
        m.insert("event".into(), Value::str(ev));
        m.insert("year".into(), Value::Int(y));
        m.insert("state_hash".into(), Value::str(h));
        println!("{}", stw_world_state::json::canonical(&Value::Obj(m)));
    }
}

fn cold() {
    let reps: usize = flag("--reps").and_then(|t| t.parse().ok()).unwrap_or(3);
    // The golden open-grown tree alone (no break), replayed to the end of its grow.
    let ev = golden_events(2).remove(0);
    let end = GrowthSimV2.process_end(&ev);
    let world = World::from_events(vec![ev.clone()], SimTime(PRESENT), B3::default()).unwrap();
    let reg = registry();
    let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
    let mut times = Vec::new();
    for _ in 0..reps {
        let la = loadavg();
        let t0 = Instant::now();
        let r = pool.install(|| world.replay(&reg, &Cache::memory(), &ev.target, end)).unwrap();
        let secs = t0.elapsed().as_secs_f64();
        eprintln!("cold replay {secs:.3} s on 1 thread ({} steps, {} segments, height {} mm), loadavg before {la}", r.steps, r.summary.layer_slots[0], r.summary.height_mm);
        times.push(secs);
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    println!("{{\"cold_replay_s_median\":{:.3},\"cold_replay_s_min\":{:.3},\"reps\":{reps},\"loadavg_end\":\"{}\"}}", times[times.len() / 2], times[0], loadavg());
}

// ------------------------------------------------------------- crownprofile (trees-conifer-0013)

/// Crown envelope and foliage by height of the `measure` trees (same addresses, same
/// table, year 80), for comparison with published crown profiles (Ferrarese et al.
/// 2015, terrestrial lidar: 95th percentile distance from the bole per 0.25 m bin) and
/// crown bulk density by section (Brown 1978). Evaluation only; growth is untouched.
fn crownprofile() {
    let alt = flag("--seeds").as_deref() == Some("2");
    let addrs: Vec<u64> = if let Some(a) = flag("--addrs") {
        a.split(',').map(|x| x.parse().expect("--addrs a,b,..")).collect()
    } else if alt {
        vec![21, 22, 23, 24]
    } else {
        vec![7, 8, 9, 10]
    };
    let bin_um: i64 = flag("--bin-mm").and_then(|b| b.parse::<i64>().ok()).unwrap_or(250) * 1000;
    let base_name = base_name();
    let rows: Vec<String> = addrs
        .par_iter()
        .map(|&addr| {
            let mut sp = table(&base_name);
            apply_set(&mut sp, &mut Optics::default(), &flag("--set").unwrap_or_default());
            let mut s = Stand::seeded(S5_SEED, &square_stand(addr, 1, 2_500_000), sp);
            while s.year < YEARS as u16 {
                s.step();
            }
            crown_row(&s.trees[0], s.year, &s.sp, addr, &base_name, bin_um, &s.spike_hash())
        })
        .collect();
    for r in rows {
        println!("{r}");
    }
}

/// One `crownprofile` JSON line for a grown tree (shared with `measure`, which writes
/// `crown.jsonl` beside `arch.json`, trees-conifer-0014).
fn crown_row(t: &Tree, y: u16, sp: &Species, addr: u64, base_name: &str, bin_um: i64, hash: &str) -> String {
    let a = arch::measure(t, y, sp, &Optics::default());
    let base = t.nodes[0].pos;
    let nb = ((a.height_m * 1e6) as i64 / bin_um + 1) as usize;
    // Stem axis per bin: mean xy of order-0 node ends in the bin (base xy if none).
    let mut axis = vec![(0f64, 0f64, 0u32); nb];
    for nd in &t.nodes {
        if nd.order == 0 {
            let k = (((nd.pos[2] - base[2]) as i64).max(0) / bin_um) as usize;
            if k < nb {
                axis[k].0 += (nd.pos[0] - base[0]) as f64 / 1e6;
                axis[k].1 += (nd.pos[1] - base[1]) as f64 / 1e6;
                axis[k].2 += 1;
            }
        }
    }
    let mut d: Vec<Vec<f64>> = vec![Vec::new(); nb];
    let mut len = vec![0f64; nb];
    let tz = t.top_z() as i64;
    for nd in t.nodes.iter().skip(1) {
        if !arch::foliated(nd, y, sp, tz) {
            continue;
        }
        let z = ((nd.pos[2] - base[2]) as i64).max(0);
        let k = ((z / bin_um) as usize).min(nb - 1);
        let (ax, ay) = if axis[k].2 > 0 { (axis[k].0 / axis[k].2 as f64, axis[k].1 / axis[k].2 as f64) } else { (0.0, 0.0) };
        let (x, yy) = ((nd.pos[0] - base[0]) as f64 / 1e6 - ax, (nd.pos[1] - base[1]) as f64 / 1e6 - ay);
        d[k].push((x * x + yy * yy).sqrt());
        let p = t.nodes[nd.parent as usize].pos;
        let (dx, dy, dz) = ((nd.pos[0] - p[0]) as f64, (nd.pos[1] - p[1]) as f64, (nd.pos[2] - p[2]) as f64);
        len[k] += (dx * dx + dy * dy + dz * dz).sqrt() / 1e6;
    }
    let mut r95 = Vec::with_capacity(nb);
    let mut rmax = Vec::with_capacity(nb);
    let mut n = Vec::with_capacity(nb);
    for v in d.iter_mut() {
        v.sort_by(|p, q| p.partial_cmp(q).unwrap());
        n.push(v.len());
        r95.push(if v.is_empty() { 0.0 } else { v[(v.len() * 95 / 100).min(v.len() - 1)] });
        rmax.push(v.last().copied().unwrap_or(0.0));
    }
    let f = |x: &[f64]| x.iter().map(|v| format!("{v:.4}")).collect::<Vec<_>>().join(",");
    format!(
        "{{\"base\":\"{base_name}\",\"address\":{addr},\"year\":{y},\"height_m\":{:.4},\"dbh_cm\":{:.3},\"crown_radius95_m\":{:.4},\"hash\":\"{}\",\"bin_m\":{},\"r95_m\":[{}],\"rmax_m\":[{}],\"shoot_len_m\":[{}],\"n_ends\":{:?}}}",
        a.height_m,
        a.dbh_cm,
        a.crown_radius95_m,
        hash,
        bin_um as f64 / 1e6,
        f(&r95),
        f(&rmax),
        f(&len),
        n
    )
}

// ------------------------------------------------------------- nbprofile (trees-conifer-0010)

/// Foliage of every member of a 5x5 grow-stand as the light grid sees it
/// (mm of shoot, the deposit rule) every 10 years, with the crown radius under
/// three definitions and the mass a uniform cone would deposit. One JSON line
/// per (year, tree). Ground truth for the captured-neighbour shape.
/// `--n 1 --address A` grows one open-grown tree instead of the 5x5 stand.
fn nbprofile() {
    let spacing: i32 = flag("--spacing-mm").and_then(|y| y.parse().ok()).unwrap_or(2500);
    let years: u16 = flag("--years").and_then(|y| y.parse().ok()).unwrap_or(80);
    let n: i32 = flag("--n").and_then(|y| y.parse().ok()).unwrap_or(5);
    let address: u64 = flag("--address").and_then(|y| y.parse().ok()).unwrap_or(7);
    let mut sp = table(&base_name());
    apply_set(&mut sp, &mut Optics::default(), &flag("--set").unwrap_or_default());
    let members = square_stand(address, n, spacing * 1000);
    let mut stand = Stand::seeded(S5_SEED, &members, sp);
    while stand.year < years {
        stand.step();
        let y = stand.year;
        if !y.is_multiple_of(10) {
            continue;
        }
        let oldest = y.saturating_sub(stand.sp.needle_years);
        for (k, t) in stand.trees.iter().enumerate() {
            let (i, j) = (k as i32 % n - (n - 1) / 2, k as i32 / n - (n - 1) / 2);
            let ring = i.abs().max(j.abs());
            let base = t.nodes[0].pos;
            let (h_mm, rmax_mm, _) = tree_nums(t);
            let r95 = arch::measure(t, y, &stand.sp, &Optics::default()).crown_radius95_m;
            let rout = arch::crown_outline_radius_m(t, y, &stand.sp);
            // Foliage by radius relative to the outline radius (bins of 0.25) and by height decile.
            let mut radial = [0u64; 8];
            let mut vert = [0u64; 10];
            let mut total = 0u64;
            let mut zmin = i64::MAX;
            for nd in &t.nodes[1..] {
                if nd.born < oldest {
                    continue;
                }
                let p = t.nodes[nd.parent as usize].pos;
                let mm = (((nd.pos[0] - p[0]).unsigned_abs() + (nd.pos[1] - p[1]).unsigned_abs() + (nd.pos[2] - p[2]).unsigned_abs()) / 1000).max(1) as u64;
                total += mm;
                let (dx, dy, dz) = ((nd.pos[0] - base[0]) as f64 / 1e3, (nd.pos[1] - base[1]) as f64 / 1e3, (nd.pos[2] - base[2]) as i64);
                let rho = (dx * dx + dy * dy).sqrt() / (rout * 1000.0).max(1.0);
                radial[((rho / 0.25) as usize).min(7)] += mm;
                vert[((dz as f64 / 1000.0 / h_mm.max(1) as f64 * 10.0) as usize).min(9)] += mm;
                if dz > 100_000 {
                    zmin = zmin.min(dz);
                }
            }
            let h_um = h_mm * 1000;
            let zb = h_um * stand.sp.neighbor_crown_base_pm / 1000;
            let cone_max = stand.grid.cone_voxels(0, 0, zb, h_um, rmax_mm * 1000);
            let cone_out = stand.grid.cone_voxels(0, 0, zb, h_um, (rout * 1e6) as i64);
            println!(
                "{{\"spacing_mm\":{spacing},\"year\":{y},\"k\":{k},\"ring\":{ring},\"height_mm\":{h_mm},\"rmax_mm\":{rmax_mm},\"r95_mm\":{:.0},\"rout_mm\":{:.0},\"crown_base_mm\":{},\"foliage_mm\":{total},\"cone_vox_rmax\":{cone_max},\"cone_vox_rout\":{cone_out},\"radial_q25\":{:?},\"vert_dec\":{:?}}}",
                r95 * 1000.0,
                rout * 1000.0,
                if zmin == i64::MAX { 0 } else { zmin / 1000 },
                radial,
                vert
            );
        }
    }
}

// ------------------------------------------------------------- compare (world-state open question 3)

fn tree_nums(t: &Tree) -> (i64, i64, usize) {
    let base = t.nodes[0].pos;
    let (mut h, mut r2) = (0i64, 0i64);
    for n in &t.nodes {
        if n.order == 0 {
            h = h.max((n.pos[2] - base[2]) as i64);
        }
        let (dx, dy) = ((n.pos[0] - base[0]) as i64, (n.pos[1] - base[1]) as i64);
        r2 = r2.max(dx * dx + dy * dy);
    }
    (h / 1000, r2.isqrt() / 1000, t.nodes.len() - 1)
}

fn compare() {
    let years: u16 = flag("--years").and_then(|y| y.parse().ok()).unwrap_or(80);
    let spacing: i32 = flag("--spacing-mm").and_then(|y| y.parse().ok()).unwrap_or(2500);
    let foliage: Vec<u32> = flag("--foliage").unwrap_or_else(|| "306".into()).split(',').map(|x| x.parse().expect("foliage mm")).collect();
    let set = flag("--set").unwrap_or_default();
    let base = base_name();
    let table = || {
        let mut sp = table(&base);
        apply_set(&mut sp, &mut Optics::default(), &set);
        sp
    };
    let address: u64 = flag("--address").and_then(|y| y.parse().ok()).unwrap_or(7);
    let members = square_stand(address, 5, spacing * 1000);
    let c = 12; // centre of 5x5
    let la = loadavg();
    let t0 = Instant::now();
    let mut stand = Stand::seeded(S5_SEED, &members, table());
    while stand.year < years {
        stand.step();
    }
    let (sh, sr, ss) = tree_nums(&stand.trees[c]);
    println!(
        "{{\"run\":\"grow-stand\",\"base\":\"{base}\",\"set\":\"{set}\",\"spacing_mm\":{spacing},\"years\":{years},\"height_mm\":{sh},\"crown_r_mm\":{sr},\"segments\":{ss},\"secs\":{:.1},\"loadavg\":\"{la}\"}}",
        t0.elapsed().as_secs_f64()
    );
    let (_, cx, cy) = members[c];
    let key = s5_key(S5_SEED, members[c].0);
    // Captured crown radius: the farthest node (growth@1's compare), with
    // `--capture r95` the 95th percentile foliage radius, with `--capture out`
    // the crown-outline radius (trees-conifer-0010's proposed `crown_r_mm`).
    let capture = flag("--capture").unwrap_or_default();
    let captured: Vec<Neighbor> = (0..25)
        .filter(|&k| k != c)
        .map(|k| {
            let (h, rmax, _) = tree_nums(&stand.trees[k]);
            let r = match capture.as_str() {
                "r95" => (arch::measure(&stand.trees[k], stand.year, &stand.sp, &Optics::default()).crown_radius95_m * 1000.0) as i64,
                "out" => (arch::crown_outline_radius_m(&stand.trees[k], stand.year, &stand.sp) * 1000.0) as i64,
                _ => rmax,
            };
            Neighbor { de_um: ((members[k].1 - cx) as i64 / 1000) * 1000, dn_um: ((members[k].2 - cy) as i64 / 1000) * 1000, height_mm: h, crown_r_mm: r, species: 0, age_yr: years as u32 }
        })
        .collect();
    let mut runs: Vec<(String, Vec<Neighbor>, u32)> = foliage.iter().map(|&f| (format!("captured-{f}"), captured.clone(), f)).collect();
    runs.push(("open".into(), Vec::new(), 0));
    for (name, nb, f) in runs {
        let mut sp = table();
        if f > 0 {
            sp.neighbor_foliage_mm = f;
        }
        let t0 = Instant::now();
        let mut s = Stand::with_species(&[(members[c].0, key, 0, 0)], nb, years, sp);
        while s.year < years {
            s.step();
        }
        let (h, r, n) = tree_nums(&s.trees[0]);
        let pct = |a: i64, b: i64| 100.0 * (a - b) as f64 / b as f64;
        println!(
            "{{\"run\":\"{name}\",\"height_mm\":{h},\"crown_r_mm\":{r},\"segments\":{n},\"d_height_pct\":{:.1},\"d_crown_r_pct\":{:.1},\"d_segments_pct\":{:.1},\"secs\":{:.1},\"loadavg\":\"{}\"}}",
            pct(h, sh),
            pct(r, sr),
            pct(n as i64, ss as i64),
            t0.elapsed().as_secs_f64(),
            loadavg()
        );
    }
}
