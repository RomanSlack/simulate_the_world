//! S5 driver.
//!   s5 grow  [years] [n]        grow an n x n stand, print stats per decade, export segments
//!   s5 bench [--quick]           timings, sizes, event log entry, cost per year -> out/results.json

use rayon::ThreadPoolBuilder;
use s5b_conifer_realism::*;
use std::fmt::Write as _;
use std::time::Instant;

const SPACING_UM: i32 = 2_500_000;

fn out_dir() -> std::path::PathBuf {
    let p = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("out");
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn loadavg() -> String {
    std::fs::read_to_string("/proc/loadavg").unwrap_or_default().trim().to_string()
}

fn pool(threads: usize) -> rayon::ThreadPool {
    ThreadPoolBuilder::new().num_threads(threads).build().unwrap()
}

fn print_stats(s: &Stand) {
    let c = s.trees.len() / 2;
    let st = s.trees[c].stats(s.year, &s.sp);
    let total: usize = s.trees.iter().map(|t| t.nodes.len()).sum();
    println!(
        "year {:3}  centre tree: h {:5.2} m  crown r {:4.2} m  dbh {:5.1} cm  nodes {:8}  buds {:7}  foliage {:7} | stand nodes {:9}  shed {}",
        s.year, st.height_m, st.crown_radius_m, st.dbh_cm, st.nodes, st.buds, st.foliage_nodes, total, s.shed_total
    );
}

fn export(s: &Stand, tag: &str) {
    let mut all = Vec::new();
    for t in &s.trees {
        all.extend(encode_segments(t, s.year));
    }
    std::fs::write(out_dir().join(format!("seg-{tag}.bin")), all).unwrap();
}

fn cmd_grow(years: u16, n: i32) {
    let ev = square_stand(7, n, SPACING_UM, years);
    let mut s = Stand::new(ev.seed, &ev.members);
    let t0 = Instant::now();
    for _ in 0..years {
        s.step();
        if s.year.is_multiple_of(10) || s.year == years {
            print_stats(&s);
            export(&s, &format!("n{n}-y{}", s.year));
        }
    }
    println!("{:.2} s, hash {}", t0.elapsed().as_secs_f64(), s.hash());
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

fn zstd_size(path: &std::path::Path, level: i32) -> u64 {
    let out = path.with_extension(format!("l{level}.zst"));
    let st = std::process::Command::new("zstd")
        .args([format!("-{level}"), "-q".into(), "-f".into(), "--ultra".into(), "-o".into()])
        .arg(&out)
        .arg(path)
        .status()
        .expect("zstd CLI");
    assert!(st.success());
    std::fs::metadata(&out).unwrap().len()
}

fn cmd_bench(quick: bool) {
    // 16 logical cores on the reference machine (i7-11700); std reports 12 under this session's cgroup.
    let threads_max = 16;
    let ages: Vec<u16> = if quick { vec![10, 40] } else { vec![10, 40, 80] };
    let reps = if quick { 1 } else { 5 };
    let mut json = String::from("{\n");
    writeln!(json, "  \"loadavg_start\": \"{}\",", loadavg()).unwrap();
    writeln!(json, "  \"threads_max\": {threads_max},").unwrap();

    // 1. Wall time to grow a single open-grown tree to each age.
    json.push_str("  \"single\": [\n");
    let mut rows = Vec::new();
    for &age in &ages {
        for &th in &[1usize, threads_max] {
            let p = pool(th);
            let mut times = Vec::new();
            let mut hash = String::new();
            let mut st = TreeStats::default();
            for _ in 0..reps {
                let ev = square_stand(7, 1, SPACING_UM, age);
                let t0 = Instant::now();
                let s = p.install(|| ev.replay());
                times.push(t0.elapsed().as_secs_f64());
                hash = s.hash();
                st = s.trees[0].stats(s.year, &s.sp);
            }
            let t = median(&mut times);
            println!("single  age {age:3}  threads {th:2}  {t:8.3} s  nodes {:8}  h {:.2} m  {}", st.nodes, st.height_m, &hash[..16]);
            rows.push(format!(
                "    {{\"age\": {age}, \"threads\": {th}, \"seconds\": {t:.4}, \"nodes\": {}, \"height_m\": {:.3}, \"crown_radius_m\": {:.3}, \"dbh_cm\": {:.2}, \"buds\": {}, \"foliage_nodes\": {}, \"hash\": \"{hash}\", \"loadavg\": \"{}\"}}",
                st.nodes, st.height_m, st.crown_radius_m, st.dbh_cm, st.buds, st.foliage_nodes, loadavg()
            ));
        }
    }
    json.push_str(&rows.join(",\n"));
    json.push_str("\n  ],\n");

    // 2. Cost per year (single tree, 1 thread and max threads; 5x5 stand max threads).
    let last = *ages.last().unwrap();
    json.push_str("  \"per_year\": {\n");
    let mut series = Vec::new();
    let mut stand_final = None;
    let mut single_final = None;
    for (name, n, th) in [("single_t1", 1, 1usize), ("single_tmax", 1, threads_max), ("stand5_tmax", 5, threads_max), ("stand5_t1", 5, 1)] {
        let p = pool(th);
        let ev = square_stand(7, n, SPACING_UM, last);
        let mut s = Stand::new(ev.seed, &ev.members);
        let mut ms = Vec::new();
        let mut nodes = Vec::new();
        p.install(|| {
            for _ in 0..last {
                let t0 = Instant::now();
                s.step();
                ms.push(t0.elapsed().as_secs_f64() * 1000.0);
                nodes.push(s.trees.iter().map(|t| t.nodes.len()).sum::<usize>());
            }
        });
        let total: f64 = ms.iter().sum::<f64>() / 1000.0;
        println!(
            "{name:12} {last} years  {total:8.3} s (light grid {:.3} s, trees {:.3} s)  final nodes {}  hash {}",
            s.secs_grid,
            s.secs_trees,
            nodes.last().unwrap(),
            &s.hash()[..16]
        );
        let msj: Vec<String> = ms.iter().map(|x| format!("{x:.3}")).collect();
        let nj: Vec<String> = nodes.iter().map(|x| x.to_string()).collect();
        series.push(format!(
            "    \"{name}\": {{\"threads\": {th}, \"trees\": {}, \"total_s\": {total:.4}, \"grid_s\": {:.4}, \"trees_s\": {:.4}, \"ms\": [{}], \"nodes\": [{}], \"loadavg\": \"{}\"}}",
            n * n,
            s.secs_grid,
            s.secs_trees,
            msj.join(","),
            nj.join(","),
            loadavg()
        ));
        if name == "stand5_tmax" {
            stand_final = Some(s);
        } else if name == "single_tmax" {
            single_final = Some(s);
        }
    }
    json.push_str(&series.join(",\n"));
    json.push_str("\n  },\n");

    // 3. Stand: per-tree stats (centre vs edge vs open grown).
    let stand = stand_final.unwrap();
    let single = single_final.unwrap();
    export(&stand, &format!("bench-stand5-y{last}"));
    export(&single, &format!("bench-single-y{last}"));
    let mut trees = Vec::new();
    for t in &stand.trees {
        let st = t.stats(stand.year, &stand.sp);
        trees.push(format!(
            "{{\"nodes\": {}, \"height_m\": {:.3}, \"crown_radius_m\": {:.3}, \"dbh_cm\": {:.2}}}",
            st.nodes, st.height_m, st.crown_radius_m, st.dbh_cm
        ));
    }
    writeln!(json, "  \"stand5_trees\": [{}],", trees.join(", ")).unwrap();
    writeln!(json, "  \"stand5_grid_cells\": {}, \"single_grid_cells\": {},", stand.grid.cells(), single.grid.cells()).unwrap();

    // 4. Sizes: grown structure raw and compressed, single tree at final age.
    let t = &single.trees[0];
    let raw = encode_raw(t);
    let compact = encode_compact(t);
    let dir = out_dir();
    let raw_p = dir.join(format!("tree-y{last}.raw"));
    let cmp_p = dir.join(format!("tree-y{last}.compact"));
    std::fs::write(&raw_p, &raw).unwrap();
    std::fs::write(&cmp_p, &compact).unwrap();
    let sizes = [
        ("raw", raw.len() as u64),
        ("raw_zstd3", zstd_size(&raw_p, 3)),
        ("raw_zstd19", zstd_size(&raw_p, 19)),
        ("compact", compact.len() as u64),
        ("compact_zstd3", zstd_size(&cmp_p, 3)),
        ("compact_zstd19", zstd_size(&cmp_p, 19)),
    ];
    let sj: Vec<String> = sizes.iter().map(|(k, v)| format!("\"{k}\": {v}")).collect();
    println!("sizes (bytes, {} nodes): {}", t.nodes.len(), sj.join(", "));
    writeln!(json, "  \"size_nodes\": {}, \"sizes\": {{{}}},", t.nodes.len(), sj.join(", ")).unwrap();

    // 5. Event log entries.
    let e1 = square_stand(7, 1, SPACING_UM, last);
    let e25 = square_stand(7, 5, SPACING_UM, last);
    println!("event json: {}", e1.to_json());
    writeln!(
        json,
        "  \"event\": {{\"single_json\": {}, \"single_bin\": {}, \"stand5_json\": {}, \"stand5_bin\": {}, \"example\": {:?}}},",
        e1.to_json().len(),
        e1.to_bytes().len(),
        e25.to_json().len(),
        e25.to_bytes().len(),
        e1.to_json()
    )
    .unwrap();
    writeln!(json, "  \"loadavg_end\": \"{}\"", loadavg()).unwrap();
    json.push_str("}\n");
    let name = if quick { "results-quick.json" } else { "results.json" };
    std::fs::write(dir.join(name), json).unwrap();
    println!("wrote out/{name}");
}

/// Box-downsample a canvas: coverage (fraction of hit samples) at `f`x smaller, as u8.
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

fn write_pnm(path: &std::path::Path, magic: &str, w: usize, h: usize, data: &[u8]) {
    let mut v = format!("{magic}\n{w} {h}\n255\n").into_bytes();
    v.extend_from_slice(data);
    std::fs::write(path, v).unwrap();
}

/// Grow open-grown trees with a feature set, measure architecture, render two side views.
/// Writes out/measure/<tag>/{arch.json, t<k>-v<view>-cov.pgm, t<k>-v<view>-col.ppm}.
fn cmd_eval(cfg: Cfg, tag: &str, quick: bool, years: u16) {
    // S5B_SEEDS=2 selects a second, disjoint set of trees (noise estimate).
    let alt = std::env::var("S5B_SEEDS").map(|v| v == "2").unwrap_or(false);
    let addrs: &[u64] = if quick { &[7, 8] } else if alt { &[21, 22, 23, 24] } else { &[7, 8, 9, 10] };
    let dir = out_dir().join("measure").join(tag);
    std::fs::create_dir_all(&dir).unwrap();
    let mut trees = Vec::new();
    let mut grow_s = Vec::new();
    let mut hashes = Vec::new();
    let la0 = loadavg();
    for (k, &addr) in addrs.iter().enumerate() {
        let ev = square_stand(addr, 1, SPACING_UM, years);
        let t0 = Instant::now();
        let mut s = Stand::with_cfg(ev.seed, &ev.members, cfg);
        for _ in 0..years {
            s.step();
        }
        grow_s.push(t0.elapsed().as_secs_f64());
        hashes.push(s.hash());
        let t = &s.trees[0];
        let a = arch::measure(t, s.year, &s.sp);
        for view in 0..2u8 {
            let c = render::render_tree(t, s.year, &s.sp, view, 2048, a.height_m);
            let (w, h, cov) = down_cov(&c, 4);
            write_pnm(&dir.join(format!("t{k}-v{view}-cov.pgm")), "P5", w, h, &cov);
            let (w, h, col) = down_col(&c, 2);
            write_pnm(&dir.join(format!("t{k}-v{view}-col.ppm")), "P6", w, h, &col);
        }
        println!(
            "{tag} tree {k}: h {:.2} m dbh {:.1} cm crown r95 {:.2} m nodes {} grow {:.2} s",
            a.height_m,
            a.dbh_cm,
            a.crown_radius95_m,
            a.nodes,
            grow_s[k]
        );
        trees.push(a.to_json());
    }
    let gs: Vec<String> = grow_s.iter().map(|x| format!("{x:.3}")).collect();
    let hs: Vec<String> = hashes.iter().map(|x| format!("\"{x}\"")).collect();
    let json = format!(
        "{{\"cfg\":\"{}\",\"tag\":\"{tag}\",\"years\":{years},\"addresses\":{:?},\"grow_s\":[{}],\"hashes\":[{}],\"loadavg_start\":\"{la0}\",\"loadavg_end\":\"{}\",\"trees\":[{}]}}\n",
        cfg.name(),
        addrs,
        gs.join(","),
        hs.join(","),
        loadavg(),
        trees.join(",")
    );
    std::fs::write(dir.join("arch.json"), json).unwrap();
    println!("wrote {}", dir.display());
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("measure") => {
            let cfg = Cfg::parse(args.get(2).map(|s| s.as_str()).unwrap_or("base"));
            let tag = args.get(3).cloned().unwrap_or_else(|| cfg.name());
            let quick = args.iter().any(|a| a == "--quick");
            cmd_eval(cfg, &tag, quick, 80);
        }
        Some("grow") => {
            let years = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(80);
            let n = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(1);
            cmd_grow(years, n);
        }
        Some("bench") => cmd_bench(args.iter().any(|a| a == "--quick")),
        _ => eprintln!("usage: s5b grow [years] [n] | s5b bench [--quick] | s5b measure <features|base> [tag] [--quick]"),
    }
}
