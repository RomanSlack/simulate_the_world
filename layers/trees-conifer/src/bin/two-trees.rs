//! Two Trees slice 1 (world-state-0005), headless.
//!
//!   two-trees replay  [--world DIR] [--threads N]   replay_clean, one JSON line per target; exit 1 on mismatch
//!   two-trees author  [--world DIR]                 write the log (with expect), manifest and bookmarks from sites.json
//!   two-trees compare [--quick]                     captured neighbours vs grow-stand for S5's 5x5 centre tree
//!   two-trees calibrate                             neighbour foliage density from S5's open-grown fir
//!   two-trees export  [--world DIR] --out DIR       segments and labels for the gallery plot
//!   two-trees cache-bench [--world DIR]             disk-cache load time of a grown state
//!
//! DIR defaults to bench/worlds/two-trees in the repository.

use std::path::{Path, PathBuf};
use std::time::Instant;
use stw_procgen_core::{CellKey, LayerSeed, ObjectKey, PlacementSpec, candidates};
use stw_trees_conifer::growth::v1::{self, Neighbor, S5_SEED, Stand, encode_segments, square_stand};
use stw_trees_conifer::sim::{GrowthState, summarize};
use stw_trees_conifer::GrowthSim;
use stw_world_state::bookmark::{Bookmark, Pose};
use stw_world_state::json::{Map, Value};
use stw_world_state::layers::layer_id;
use stw_world_state::world::replay_clean;
use stw_world_state::{B3, Cache, Event, Inputs, Kind, Log, LogHeader, Sim, SimRegistry, SimTime, TICKS_PER_YEAR, Target, World};

/// 2020-01-01T12:00 TT: J2000 + 20 Julian years, the end of the Natural Present epoch.
const PRESENT: i64 = 631_152_000_000_000;
const AUTHOR: &str = "claude-agent-ws2";

fn args() -> Vec<String> {
    std::env::args().collect()
}
fn flag(name: &str) -> Option<String> {
    let a = args();
    a.iter().position(|x| x == name).and_then(|p| a.get(p + 1)).cloned()
}
fn world_dir() -> PathBuf {
    flag("--world").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/worlds/two-trees"))
}
fn registry() -> SimRegistry {
    let mut r = SimRegistry::new();
    r.register(Box::new(GrowthSim));
    r
}
fn loadavg() -> String {
    std::fs::read_to_string("/proc/loadavg").unwrap_or_default().split_whitespace().take(3).collect::<Vec<_>>().join(" ")
}

fn main() {
    match args().get(1).map(String::as_str) {
        Some("replay") => replay(),
        Some("author") => author(),
        Some("compare") => compare(),
        Some("calibrate") => calibrate(),
        Some("export") => export(),
        Some("cache-bench") => cache_bench(),
        _ => {
            eprintln!("usage: two-trees replay|author|compare|calibrate|export|cache-bench");
            std::process::exit(2);
        }
    }
}

// ------------------------------------------------------------- replay

fn replay() {
    let threads: usize = flag("--threads").and_then(|t| t.parse().ok()).unwrap_or_else(|| std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1));
    let world = World::open(&world_dir().join("manifest.toml")).unwrap_or_else(|e| panic!("{e}"));
    let reg = registry();
    let t0 = Instant::now();
    let results = replay_clean(&world, &reg, world.targets(), threads);
    let wall = t0.elapsed().as_secs_f64();
    let mut ok = true;
    for (target, r) in results {
        let ev = world.history(&target)[0];
        let mut line = Map::new();
        line.insert("event".into(), Value::str(ev.id.to_string()));
        line.insert("threads".into(), Value::Int(threads as i64));
        match r {
            Ok(r) => {
                let expect = ev.expect_state();
                let pass = expect == Some(r.state_hash);
                ok &= pass;
                line.insert("state_hash".into(), Value::str(r.state_hash.to_string()));
                line.insert("expect_match".into(), Value::Bool(pass));
                line.insert("height_mm".into(), Value::Int(r.summary.height_mm));
                line.insert("segments".into(), Value::Int(r.summary.layer_slots[0] as i64));
            }
            Err(e) => {
                ok = false;
                line.insert("error".into(), Value::str(e.to_string()));
            }
        }
        println!("{}", stw_world_state::json::canonical(&Value::Obj(line)));
    }
    eprintln!("replay_clean: {} targets, {threads} threads, {wall:.2} s wall, loadavg {}", world.targets().len(), loadavg());
    if args().iter().any(|a| a == "--time") {
        // Each tree alone on a fresh cache, on a pool of `threads`.
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        for target in world.targets() {
            let t0 = Instant::now();
            let r = pool.install(|| world.replay(&reg, &Cache::memory(), target, world.present)).unwrap();
            eprintln!("  {} replay {:.2} s ({} steps, {} segments)", world.history(target)[0].id, t0.elapsed().as_secs_f64(), r.steps, r.summary.layer_slots[0]);
        }
    }
    if !ok {
        std::process::exit(1);
    }
}

// ------------------------------------------------------------- author

struct Site {
    name: String,
    lat: f64,
    lon: f64,
    elev_m: f64,
    slope_deg: f64,
    aspect_deg: f64,
}

fn read_sites(dir: &Path) -> Vec<Site> {
    let text = std::fs::read_to_string(dir.join("sites.json")).expect("sites.json (tools/two_trees_sites.py)");
    // The site file has floats (it is pipeline output, not an event); a tiny reader suffices.
    text.split('{')
        .skip(1)
        .map(|obj| {
            let get = |k: &str| -> String {
                let p = obj.find(&format!("\"{k}\":")).unwrap_or_else(|| panic!("sites.json: {k}")) + k.len() + 3;
                obj[p..].trim_start().split([',', '\n', '}']).next().unwrap().trim().trim_matches('"').to_string()
            };
            let f = |k: &str| get(k).parse::<f64>().unwrap();
            Site { name: get("name"), lat: f("lat_deg"), lon: f("lon_deg"), elev_m: f("elev_m_egm2008"), slope_deg: f("slope_deg"), aspect_deg: f("aspect_deg") }
        })
        .collect()
}

fn bam(deg: f64) -> i64 {
    ((deg.rem_euclid(360.0) / 360.0) * 4_294_967_296.0).round() as i64 % 4_294_967_296
}

/// Tree placement: ecology's tree class (level 22) through procgen-core's
/// candidate lattice. PLACEHOLDER constants until ecology-0006 fixes them.
const PLACE_LEVEL: u8 = 22;
const PLACE_LOG2: u32 = 4;
const WORLD_SEED: u64 = 0;
const PLACEMENT_VERSION: u32 = 1;

fn place(site: &Site) -> (ObjectKey, u32, u32) {
    use stw_planet_shape::cube::normal_to_key;
    use stw_planet_shape::ellipsoid::normal_from_geodetic;
    let (leaf, _) = normal_to_key(normal_from_geodetic(site.lat.to_radians(), site.lon.to_radians()), 32);
    let layer = layer_id("ecology").unwrap();
    let spec = PlacementSpec { layer, level: PLACE_LEVEL, log2_count: PLACE_LOG2, stream: 0 };
    let pls = LayerSeed::placement(WORLD_SEED, layer, PLACEMENT_VERSION);
    let sh = 32 - PLACE_LEVEL as u32;
    let cell = CellKey::new(leaf.face, PLACE_LEVEL, leaf.i >> sh, leaf.j >> sh);
    let d2 = |i: u32, j: u32| (i as i64 - leaf.i as i64).pow(2) + (j as i64 - leaf.j as i64).pow(2);
    let c = candidates(&pls, &spec, cell).min_by_key(|c| d2(c.i, c.j)).unwrap();
    (c.key, c.i, c.j)
}

fn author() {
    let dir = world_dir();
    let sites = read_sites(&dir);
    let reg = registry();
    let years = [80i64, 65];
    let mut events = Vec::new();
    for (k, s) in sites.iter().enumerate() {
        let (obj, ai, aj) = place(s);
        let mut params = Map::new();
        params.insert("species".into(), Value::str("abies-lasiocarpa"));
        params.insert("years".into(), Value::Int(years[k]));
        params.insert("salt".into(), Value::Int(0));
        params.insert("clear_mm".into(), Value::Int(4000));
        let mut inputs = Inputs::hermetic();
        let f = &mut inputs.fields;
        f.insert("anchor".into(), Value::Arr(vec![Value::Int(obj.cell.face as i64), Value::str(ai.to_string()), Value::str(aj.to_string())]));
        let mut ground = Map::new();
        ground.insert("elev_mm".into(), Value::Int((s.elev_m * 1000.0).round() as i64));
        ground.insert("slope_brad".into(), Value::Int(bam(s.slope_deg)));
        ground.insert("aspect_brad".into(), Value::Int(bam(s.aspect_deg)));
        f.insert("ground".into(), Value::Obj(ground));
        let neighbors: Vec<Value> = if k == 0 {
            Vec::new() // open grown on a rocky west-facing slope
        } else {
            [(3200, 1500, 11800, 2400, "abies-lasiocarpa", 75), (-2600, -2900, 14600, 2900, "picea-engelmannii", 95), (500, -4100, 6200, 1500, "abies-lasiocarpa", 40)]
                .iter()
                .map(|&(e, n, h, r, sp, a)| Value::Arr(vec![Value::Int(e), Value::Int(n), Value::Int(h), Value::Int(r), Value::str(sp), Value::Int(a)]))
                .collect()
        };
        f.insert("neighbors".into(), Value::Arr(neighbors));
        let mut prov = Map::new();
        prov.insert("site".into(), Value::str(s.name.clone()));
        prov.insert("ground".into(), Value::str("measured: GLO-30, EGM2008, Horn 3x3"));
        prov.insert("anchor".into(), Value::str("PLACEHOLDER: nearest candidate, ecology L22 k4 seed 0 v1"));
        prov.insert("neighbors".into(), Value::str(if k == 0 { "none (open grown)" } else { "PLACEHOLDER: invented" }));
        f.insert("provenance".into(), Value::Obj(prov));
        let t = SimTime(PRESENT - years[k] * TICKS_PER_YEAR);
        let mut ev = Event::new(Target::Object(obj), t, Kind::Grow, GrowthSim::sim_id(), params, inputs, vec![], AUTHOR);
        // expect: the author's replay at the end of the process.
        let w = World::from_events(vec![ev.clone()], SimTime(PRESENT), B3::default()).unwrap();
        let r = w.replay(&reg, &Cache::memory(), &ev.target, GrowthSim.process_end(&ev)).unwrap();
        let mut x = Map::new();
        x.insert("state".into(), Value::str(r.state_hash.to_string()));
        let mut sm = Map::new();
        sm.insert("height_mm".into(), Value::Int(r.summary.height_mm));
        sm.insert("crown_radius_mm".into(), Value::Int(r.summary.crown_radius_mm));
        sm.insert("crown_base_mm".into(), Value::Int(r.summary.crown_base_mm));
        x.insert("summary".into(), Value::Obj(sm));
        ev.expect = Some(x);
        eprintln!("{}: {:?} anchor ({}, {}, {}), {} B canonical, state {}", s.name, obj, obj.cell.face, ai, aj, ev.canonical_json().len(), r.state_hash);
        events.push((s.name.clone(), ev, r.summary));
    }
    let log = Log {
        header: LogHeader { log_id: "two-trees".into(), author: AUTHOR.into(), base: "NP-1991-2020@placeholder".into() },
        events: events.iter().map(|e| e.1.clone()).collect(),
    };
    let text = log.to_jsonl();
    std::fs::write(dir.join("two-trees.log.jsonl"), &text).unwrap();
    let manifest = format!(
        "# Two Trees, slice 1 (world-state-0005). Generated by `two-trees author`; edit sites.json and rerun.\n\
         # Ground inputs are measured (Copernicus GLO-30); placement constants and Brighton's neighbours are placeholders.\n\
         schema = \"stw.world/1\"\nname = \"two-trees\"\nbase = \"NP-1991-2020@placeholder\"\n\
         # 2020-01-01T12:00 TT, ticks (microseconds since J2000.0 TT)\npresent = \"{PRESENT}\"\n\n\
         [[logs]]\npath = \"two-trees.log.jsonl\"\nb3 = \"{}\"\n",
        B3::of(text.as_bytes())
    );
    std::fs::write(dir.join("manifest.toml"), manifest).unwrap();
    let world = World::open(&dir.join("manifest.toml")).unwrap();
    let mut marks = String::new();
    for (name, ev, sm) in &events {
        // Camera south-west of the tree at 1.2 tree heights, eye at 0.4 heights, looking at it.
        let h = sm.height_mm.max(1000);
        let (de, dn, up) = (-(h * 85 / 100), -(h * 85 / 100), h * 4 / 10);
        let heading = (de as f64).atan2(dn as f64).to_degrees() + 180.0; // from camera toward the tree, clockwise from north
        let pitch = -((up as f64 - h as f64 / 2.0) / ((de * de + dn * dn) as f64).sqrt()).atan().to_degrees();
        let b = Bookmark {
            name: name.clone(),
            target: ev.target.clone(),
            world: Some(world.id()),
            t: None,
            pose: Pose { frame: "target-enu".into(), offset_mm: [de, dn, up], yaw: bam(heading) as u32, pitch: bam(pitch) as u32, roll: 0 },
            author: AUTHOR.into(),
        };
        marks.push_str(&b.canonical_json());
        marks.push('\n');
    }
    std::fs::write(dir.join("bookmarks.jsonl"), marks).unwrap();
    eprintln!("world {} written to {}", world.id(), dir.display());
}

// ------------------------------------------------------------- compare (spec open question 3)

fn calibrate() {
    let mut s = Stand::s5(S5_SEED, &square_stand(7, 1, 2_500_000));
    while s.year < 80 {
        s.step();
    }
    let sm = summarize(&s);
    let total = s.grid.total_count();
    let (h, r) = (sm.height_mm * 1000, sm.crown_radius_mm * 1000);
    let vox = s.grid.cone_voxels(0, 0, h / 10, h, r);
    println!("open-grown fir at 80: h {} mm, crown r {} mm; year-80 foliage {total} mm in {vox} cone voxels: {} mm per voxel", sm.height_mm, sm.crown_radius_mm, total / vox.max(1));
}

struct TreeNums {
    height_mm: i64,
    crown_r_mm: i64,
    segments: usize,
    secs: f64,
}

fn nums(s: &Stand, k: usize, secs: f64) -> TreeNums {
    let t = &s.trees[k];
    let base = t.nodes[0].pos;
    let mut h = 0i64;
    let mut r2 = 0i64;
    for n in &t.nodes {
        if n.order == 0 {
            h = h.max((n.pos[2] - base[2]) as i64);
        }
        let (dx, dy) = ((n.pos[0] - base[0]) as i64, (n.pos[1] - base[1]) as i64);
        r2 = r2.max(dx * dx + dy * dy);
    }
    TreeNums { height_mm: h / 1000, crown_r_mm: r2.isqrt() / 1000, segments: t.nodes.len() - 1, secs }
}

fn compare() {
    let quick = args().iter().any(|a| a == "--quick");
    let years: u16 = if quick { 40 } else { 80 };
    let members = square_stand(7, 5, 2_500_000);
    let t0 = Instant::now();
    let mut stand = Stand::s5(S5_SEED, &members);
    while stand.year < years {
        stand.step();
    }
    let t_stand = t0.elapsed().as_secs_f64();
    let c = 12; // centre of 5x5
    let stand_n = nums(&stand, c, t_stand);
    let (_, cx, cy) = members[c];
    let key = v1::s5_key(S5_SEED, members[c].0);
    let captured: Vec<Neighbor> = (0..25)
        .filter(|&k| k != c)
        .map(|k| {
            let n = nums(&stand, k, 0.0);
            Neighbor {
                de_um: ((members[k].1 - cx) as i64 / 1000) * 1000,
                dn_um: ((members[k].2 - cy) as i64 / 1000) * 1000,
                height_mm: n.height_mm,
                crown_r_mm: n.crown_r_mm,
                species: 0,
                age_yr: years as u32,
            }
        })
        .collect();
    let run = |nb: Vec<Neighbor>| {
        let t0 = Instant::now();
        let mut s = Stand::new(&[(members[c].0, key, 0, 0)], nb, years);
        while s.year < years {
            s.step();
        }
        let secs = t0.elapsed().as_secs_f64();
        nums(&s, 0, secs)
    };
    let hermetic = run(captured);
    let open = run(Vec::new());
    let row = |name: &str, n: &TreeNums| {
        println!("{name:>22}: height {:6} mm  crown r {:5} mm  segments {:7}  replay {:.2} s", n.height_mm, n.crown_r_mm, n.segments, n.secs)
    };
    println!("S5 5x5 stand at 2.5 m, centre tree, {years} years, neighbour foliage {} mm/voxel, loadavg {}", v1::NEIGHBOR_FOLIAGE_MM, loadavg());
    row("grow-stand (25 trees)", &stand_n);
    row("captured neighbours", &hermetic);
    row("open grown", &open);
    let pct = |a: i64, b: i64| 100.0 * (a - b) as f64 / b as f64;
    println!(
        "captured vs stand: height {:+.1}%, crown r {:+.1}%, segments {:+.1}%",
        pct(hermetic.height_mm, stand_n.height_mm),
        pct(hermetic.crown_r_mm, stand_n.crown_r_mm),
        pct(hermetic.segments as i64, stand_n.segments as i64)
    );
}

// ------------------------------------------------------------- export and cache bench

fn grown(world: &World, target: &Target) -> (Event, Stand, B3) {
    let reg = registry();
    let r = world.replay(&reg, &Cache::memory(), target, world.present).unwrap();
    let st = GrowthSim.decode(target, &r.bytes).unwrap();
    let g = st.downcast::<GrowthState>().unwrap();
    (world.history(target)[0].clone(), g.stand.unwrap(), r.state_hash)
}

fn export() {
    let out = PathBuf::from(flag("--out").expect("--out DIR"));
    std::fs::create_dir_all(&out).unwrap();
    let dir = world_dir();
    let world = World::open(&dir.join("manifest.toml")).unwrap();
    let marks = stw_world_state::bookmark::load(&dir.join("bookmarks.jsonl")).unwrap();
    let mut labels = Vec::new();
    for b in &marks {
        let (ev, stand, hash) = grown(&world, &b.target);
        let seg = encode_segments(&stand.trees[0], stand.year);
        std::fs::write(out.join(format!("seg-{}.bin", b.name)), seg).unwrap();
        let Target::Object(o) = &ev.target else { unreachable!() };
        let sm = summarize(&stand);
        let a = ev.inputs.anchor().unwrap().unwrap();
        let g = ev.inputs.fields["ground"].as_obj().unwrap();
        labels.push(format!(
            "{{\"name\":\"{}\",\"object\":\"face {} level {} i {} j {} index {}\",\"anchor\":\"({}, {}, {})\",\"years\":{},\"elev_mm\":{},\"state_hash\":\"{}\",\"event\":\"{}\",\"height_mm\":{},\"crown_radius_mm\":{},\"segments\":{},\"neighbors\":{}}}",
            b.name,
            o.cell.face,
            o.cell.level,
            o.cell.i,
            o.cell.j,
            o.index,
            a.face,
            a.i,
            a.j,
            ev.param_int("years").unwrap(),
            g["elev_mm"].as_int().unwrap(),
            hash,
            ev.id,
            sm.height_mm,
            sm.crown_radius_mm,
            sm.layer_slots[0],
            stand.neighbors.len()
        ));
    }
    std::fs::write(out.join("labels.json"), format!("[{}]\n", labels.join(",\n"))).unwrap();
    eprintln!("exported {} trees to {}", marks.len(), out.display());
}

fn cache_bench() {
    use stw_world_state::cache::{Entry, decode_file, write_file};
    let world = World::open(&world_dir().join("manifest.toml")).unwrap();
    let target = world.targets()[0].clone();
    let reg = registry();
    let r = world.replay(&reg, &Cache::memory(), &target, world.present).unwrap();
    let dir = std::env::temp_dir().join(format!("stw-ws-cache-bench-{}", std::process::id()));
    let path = Cache::path_of(&dir, &r.state_id);
    let entry = Entry { state_hash: r.state_hash, sim: GrowthSim::sim_id().to_string(), orphans: vec![], bytes: r.bytes.clone() };
    let tw = Instant::now();
    write_file(&path, &r.state_id, &entry).unwrap();
    let write_ms = tw.elapsed().as_secs_f64() * 1e3;
    let file_bytes = std::fs::metadata(&path).unwrap().len();
    let n = if args().iter().any(|a| a == "--quick") { 30 } else { 200 };
    let (mut load, mut decode) = (Vec::new(), Vec::new());
    for _ in 0..n {
        let t = Instant::now();
        let b = std::fs::read(&path).unwrap();
        let e = decode_file(&b, &r.state_id).unwrap();
        load.push(t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        let s = GrowthSim.decode(&target, &e.bytes).unwrap();
        decode.push(t.elapsed().as_secs_f64() * 1e3);
        std::hint::black_box(s);
    }
    let pct = |v: &mut Vec<f64>, p: f64| {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v[((v.len() - 1) as f64 * p).round() as usize]
    };
    println!(
        "state {} B raw, {} B on disk (zstd {}), write {:.1} ms; load = read + zstd decode + BLAKE3 verify: p50 {:.2} ms, p99 {:.2} ms; state decode p50 {:.2} ms; {n} loads, warm page cache, loadavg {}",
        r.bytes.len(),
        file_bytes,
        stw_world_state::cache::ZSTD_LEVEL,
        write_ms,
        pct(&mut load, 0.5),
        pct(&mut load, 0.99),
        pct(&mut decode, 0.5),
        loadavg()
    );
    let _ = std::fs::remove_dir_all(&dir);
}
