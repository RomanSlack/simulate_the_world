//! growth@2 evaluation and golden fixture (trees-conifer-0002), headless, CPU only.
//!
//!   conifer-eval measure <tag> [--seeds 1|2] [--quick] [--s5c] [--set k=v,...]
//!       grow 4 open-grown 80-year firs (seed set 1: addresses 7-10, set 2: 21-24),
//!       write arch.json and side-view coverage renders to $TC_MEASURE/<tag>
//!       (default $STW_DATA/trees-conifer/measure); score with eval/score.py.
//!       --s5c starts from spike S5c's final table instead of growth@2's;
//!       --set overrides species parameters (exploration only, never replayed).
//!   conifer-eval golden-author        write tests/golden/growth2.log.jsonl and growth2-expect.jsonl
//!   conifer-eval golden-check [--threads N]   replay the golden log, one JSON line per (event, year)
//!   conifer-eval cold [--reps N]      cold replay of the golden open-grown tree on one thread

use rayon::prelude::*;
use std::path::{Path, PathBuf};
use std::time::Instant;
use stw_procgen_core::{CellKey, ObjectKey};
use stw_trees_conifer::eval::{Optics, arch, render};
use stw_trees_conifer::growth::v2::{S5_SEED, Species, Stand, square_stand, subalpine_fir};
use stw_trees_conifer::GrowthSimV2;
use stw_world_state::json::{Map, Value};
use stw_world_state::layers::layer_id;
use stw_world_state::{B3, Cache, Event, Inputs, Kind, Log, LogHeader, Sim, SimRegistry, SimTime, TICKS_PER_YEAR, Target, World};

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
fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn main() {
    match args().get(1).map(String::as_str) {
        Some("measure") => measure(),
        Some("golden-author") => golden_author(),
        Some("golden-check") => golden_check(),
        Some("cold") => cold(),
        _ => {
            eprintln!("usage: conifer-eval measure|golden-author|golden-check|cold (see source header)");
            std::process::exit(2);
        }
    }
}

// ------------------------------------------------------------- measure

/// Exploration-only overrides of the species table (`k=v,...`, integers).
fn apply_set(sp: &mut Species, op: &mut Optics, set: &str) {
    for kv in set.split(',').filter(|x| !x.is_empty()) {
        let (k, v) = kv.split_once('=').expect("--set k=v");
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
            "la_sa_pm" => sp.la_sa = n as f64 / 1000.0,
            "leader_pm" => sp.leader_pm = n,
            "star_sun_pm" => op.star_sun = n as f64 / 1000.0,
            "star_shade_pm" => op.star_shade = n as f64 / 1000.0,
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
    let base = if has("--s5c") { "s5c" } else { "growth@2" };
    let addrs: Vec<u64> = if quick { vec![7, 8] } else if alt { vec![21, 22, 23, 24] } else { vec![7, 8, 9, 10] };
    let root = std::env::var("TC_MEASURE").map(PathBuf::from).unwrap_or_else(|_| {
        PathBuf::from(std::env::var("STW_DATA").unwrap_or_else(|_| "/data/stw".into())).join("trees-conifer/measure")
    });
    let dir = root.join(&tag);
    std::fs::create_dir_all(&dir).unwrap();
    let la0 = loadavg();
    let years = YEARS as u16;
    // Trees grow in parallel (each also uses the pool inside); results in address order.
    let rows: Vec<(String, f64, String)> = addrs
        .par_iter()
        .enumerate()
        .map(|(k, &addr)| {
            let mut sp = if base == "s5c" { Species::s5c() } else { subalpine_fir() };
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
            (a.to_json(), secs, s.spike_hash())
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

fn grow_event(target: Target, salt: i64, neighbors: &[(i64, i64, i64, i64, &str, i64)]) -> Event {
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
    Event::new(target, SimTime(PRESENT - YEARS * TICKS_PER_YEAR), Kind::Grow, GrowthSimV2::sim_id(), params, inputs, vec![], AUTHOR)
}

/// Tree A open grown with limb 1 of whorl 40 broken at year 52; tree B with three captured neighbours.
fn golden_events() -> Vec<Event> {
    let a = grow_event(object(123_604, 1_086_898, 70), 0, &[]);
    let mut p = Map::new();
    p.insert("whorl".into(), Value::Int(40));
    p.insert("limb".into(), Value::Int(1));
    let brk = Event::new(a.target.clone(), SimTime(a.t.0 + 52 * TICKS_PER_YEAR), Kind::BreakLimb, GrowthSimV2::sim_id(), p, Inputs::hermetic(), vec![a.id], AUTHOR);
    let b = grow_event(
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

fn golden_world() -> World {
    let log = Log::read(&golden_dir().join("growth2.log.jsonl")).unwrap();
    World::from_events(log.events, SimTime(PRESENT), B3::default()).unwrap()
}

fn golden_author() {
    let events = golden_events();
    let reg = registry();
    for e in &events {
        reg.resolve(&e.sim).unwrap().validate(e).unwrap();
        assert!(e.canonical_json().len() <= 1024);
    }
    let log = Log { header: LogHeader { log_id: "trees-conifer-golden-growth2".into(), author: AUTHOR.into(), base: "NP-1991-2020@placeholder".into() }, events };
    std::fs::create_dir_all(golden_dir()).unwrap();
    std::fs::write(golden_dir().join("growth2.log.jsonl"), log.to_jsonl()).unwrap();
    let world = golden_world();
    let mut text = String::new();
    for (ev, y, h) in golden_hashes(&world, std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)) {
        let mut m = Map::new();
        m.insert("event".into(), Value::str(ev));
        m.insert("year".into(), Value::Int(y));
        m.insert("state_hash".into(), Value::str(h));
        text.push_str(&stw_world_state::json::canonical(&Value::Obj(m)));
        text.push('\n');
    }
    std::fs::write(golden_dir().join("growth2-expect.jsonl"), &text).unwrap();
    print!("{text}");
}

fn golden_check() {
    let threads: usize = flag("--threads").and_then(|t| t.parse().ok()).unwrap_or(1);
    for (ev, y, h) in golden_hashes(&golden_world(), threads) {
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
    let ev = golden_events().remove(0);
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
