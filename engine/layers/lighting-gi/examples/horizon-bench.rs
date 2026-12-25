//! Horizon pages bench (lighting-gi-0002).
//!
//! Subcommands (all deterministic; random points come from a fixed splitmix64 seed):
//! - `cpu-err [--levels 23,19] [--points N] [--band K] [--step S]`: the f64 twin of the
//!   GPU kernel against `horizon_ref` at random texel centres (algorithm error, no GPU).
//! - `err [--levels ...] [--points N]`: GPU pages against `horizon_ref`
//!   (`lighting.horizon_err_deg`), plus GPU against the twin (f32 error).
//! - `sunvis [--points N]`: sun-disc visibility from GPU pages (bilinear in texels,
//!   linear in azimuth) against the disc above `horizon_ref` at the exact azimuth.
//! - `arrivals`: terrain page arrivals per frame on `dive-orbit-to-valley` (CPU).
//! - `timing`: GPU generation cost per page and per frame on that arrival pattern.
//! - `render`: the gallery image (Wasatch shadows from horizon pages alone).
//!
//! GPU subcommands must run under `tools/gpu-lock` (`--shared` for err, sunvis and
//! render; exclusive for timing). Output JSON goes to `--json PATH` when given.
//!
//! Heights: `stw_terrain::PageStore` is the stand-in loader of the data-pipeline
//! pyramid (terrain-0005 writes it); the reference surface is terrain's `height_at` at
//! the data level of each point (see `DataSurface`).

use std::time::Instant;

use glam::DVec3;
use rayon::prelude::*;
use stw_lighting_gi::horizon::*;
use stw_lighting_gi::horizon_gpu::{HorizonGpu, HzJob, TEXEL_WORDS, job, needed_pages, unpack_texel};
use stw_render_core::GpuContext;
use stw_planet_shape::{normal_from_geodetic, normal_to_key};
use stw_terrain::{PageKey, PageStore, Terrain};

/// Salt Lake area: the valley, the Wasatch front and the Oquirrhs.
const AOI_LAT: (f64, f64) = (40.40, 40.90);
const AOI_LON: (f64, f64) = (-112.10, -111.50);
/// Evaluation seed: lighting-gi's layer id from procgen-core's table, version 2 (this task).
fn seed() -> u64 {
    let s = stw_procgen_core::LayerSeed::new(0, stw_lighting_gi::samples::LIGHTING_LAYER_ID, 2, 1).seed4(&[0], 0);
    s[0] as u64 | (s[1] as u64) << 32
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// The pyramid stand-in as [`HeightPages`].
struct Pages<'a>(&'a PageStore);
impl HeightPages for Pages<'_> {
    fn page(&self, id: PageId) -> Option<PageData<'_>> {
        let p = self.0.get(PageKey { level: id.level, face: id.face, pi: id.pi, pj: id.pj })?;
        Some(PageData { q: p.q, offset: p.dir.offset, scale: p.dir.scale })
    }
}

/// The level-L data surface: terrain's height function at the deepest data level
/// `P <= L` holding each point, i.e. `height_at(lat, lon, P)` (no refinement octaves,
/// which are sub-data statistical detail, spec Decision 4). Evaluated through
/// `Terrain::eval` with `v = P` to skip `height_at`'s normal; `check_surface` asserts
/// it equals `height_at`'s height.
struct DataSurface<'a> {
    t: &'a Terrain,
    level: u8,
}
impl Surface for DataSurface<'_> {
    fn height(&self, n: DVec3) -> f64 {
        let (k, frac) = normal_to_key(n, 32);
        let (i, j) = (k.i as u64, k.j as u64);
        let key = self.t.store.deepest(k.face, i, j, self.level).expect("global pages");
        let page = self.t.store.get(key).unwrap();
        self.t.eval(&page, 1.0, k.face, i, j, frac, key.level, 0.0).h_rel
    }
}

fn check_surface(t: &Terrain) {
    let mut rng = Rng(seed() ^ 1);
    for _ in 0..200 {
        let lat = AOI_LAT.0 + (AOI_LAT.1 - AOI_LAT.0) * rng.unit();
        let lon = AOI_LON.0 + (AOI_LON.1 - AOI_LON.0) * rng.unit();
        let n = normal_from_geodetic(lat.to_radians(), lon.to_radians());
        let (k, _) = normal_to_key(n, 32);
        for level in [12u8, 19, 23] {
            let p = t.store.deepest(k.face, k.i as u64, k.j as u64, level).unwrap().level;
            let a = DataSurface { t, level }.height(n);
            let b = t.height_at(lat, lon, p).0;
            assert!((a - b).abs() < 1e-9, "DataSurface {a} vs height_at {b} at level {p}");
        }
    }
}

/// A random texel centre of a level-`level` page inside the AOI.
#[derive(Clone, Copy, Debug)]
struct Texel {
    id: PageId,
    tx: u32,
    ty: u32,
}

fn random_texels(store: &PageStore, level: u8, n: usize, seed: u64) -> Vec<Texel> {
    let mut rng = Rng(seed ^ level as u64);
    let mut out = Vec::with_capacity(n);
    let mut tries = 0u64;
    while out.len() < n {
        tries += 1;
        assert!(tries < 1000 * n as u64 + 100_000, "level {level}: no pages in the AOI");
        let lat = AOI_LAT.0 + (AOI_LAT.1 - AOI_LAT.0) * rng.unit();
        let lon = AOI_LON.0 + (AOI_LON.1 - AOI_LON.0) * rng.unit();
        let (k, _) = normal_to_key(normal_from_geodetic(lat.to_radians(), lon.to_radians()), level);
        let id = PageId { level, face: k.face, pi: k.i / PAGE_CELLS, pj: k.j / PAGE_CELLS };
        if store.get(PageKey { level, face: id.face, pi: id.pi, pj: id.pj }).is_some() {
            out.push(Texel { id, tx: k.i % PAGE_CELLS, ty: k.j % PAGE_CELLS });
        }
    }
    out
}

fn page_frame(pages: &Pages, id: PageId) -> PageFrame {
    let p = pages.page(id).unwrap();
    PageFrame::new(id, p.h(34, 34))
}

/// Reference march: steps of 1/16 cell near the observer, then 2.5e-4 of the distance
/// (converged: halving both moves the reference by the amount `ref-conv` prints).
fn ref_params(f: &PageFrame, rel_step: f64) -> RefParams {
    RefParams { r_min: R_H_CELLS as f64 * f.cell_m, r_max: MAX_DIST_M, min_step: f.cell_m / 16.0 * (rel_step / 2.5e-4), rel_step }
}

/// Reference horizons (16 sectors) at a texel centre, observer at the texel's sample.
fn ref_texel(t: &Terrain, pages: &Pages, x: &Texel, rel_step: f64) -> [f64; SECTORS] {
    let f = page_frame(pages, x.id);
    let h_o = pages.page(x.id).unwrap().h((x.tx + PAGE_BORDER) as i64, (x.ty + PAGE_BORDER) as i64);
    let n = texel_normal(x.id, x.tx, x.ty);
    let s = DataSurface { t, level: x.id.level };
    let p = ref_params(&f, rel_step);
    std::array::from_fn(|k| horizon_ref(n, h_o, sector_azimuth(k), &p, &s))
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() as f64 - 1.0) * p).round() as usize]
}

fn arg<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(|s| s.as_str())
}

fn levels_arg(args: &[String], default: &[u8]) -> Vec<u8> {
    arg(args, "--levels").map(|s| s.split(',').map(|x| x.parse().unwrap()).collect()).unwrap_or_else(|| default.to_vec())
}

/// Levels whose band starts within range: r_h = 4 cells < 150 km (levels 9 and finer here).
const ALL_LEVELS: &[u8] = &[9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23];

fn kernel_args(args: &[String]) -> KernelParams {
    let d = KernelParams::default();
    let f = |name: &str, v: f64| arg(args, name).map(|s| s.parse().unwrap()).unwrap_or(v);
    KernelParams {
        band: f("--band", d.band as f64) as u32,
        step_cells: f("--step", d.step_cells),
        fine_step: f("--fine-step", d.fine_step),
        deconv: f("--deconv", d.deconv),
        gc_from_m: f("--gc-from", d.gc_from_m),
        near_cells: f("--near", d.near_cells),
        sweep_min_level: f("--sweep-min-level", d.sweep_min_level as f64) as u8,
        line_spacing: f("--spacing", d.line_spacing),
    }
}

fn cpu_err(t: &Terrain, args: &[String]) -> serde_json::Value {
    let pages = Pages(&t.store);
    let n: usize = arg(args, "--points").map(|s| s.parse().unwrap()).unwrap_or(200);
    let kp = kernel_args(args);
    let rel_step: f64 = arg(args, "--rel-step").map(|s| s.parse().unwrap()).unwrap_or(2.5e-4);
    // `--near-list 0,8,16`: several near distances (0 = per-texel march) against one
    // reference computation.
    let nears: Vec<f64> = arg(args, "--near-list").map(|s| s.split(',').map(|x| x.parse().unwrap()).collect()).unwrap_or_else(|| vec![kp.near_cells]);
    let mut out = serde_json::Map::new();
    for level in levels_arg(args, &[23, 21, 19, 17, 15, 13, 11]) {
        let texels = random_texels(&t.store, level, n, seed());
        let t0 = Instant::now();
        let refs: Vec<[f64; SECTORS]> = texels.par_iter().map(|x| ref_texel(t, &pages, x, rel_step)).collect();
        let secs = t0.elapsed().as_secs_f64();
        let mut per = serde_json::Map::new();
        for &near in &nears {
            let kp = KernelParams { near_cells: near, ..kp };
            let t1 = Instant::now();
            let twins: Vec<[f64; SECTORS]> = texels.par_iter().map(|x| twin_texel(&pages, &page_frame(&pages, x.id), x.tx, x.ty, &kp)).collect();
            let tsecs = t1.elapsed().as_secs_f64();
            let mut err: Vec<f64> = refs.iter().zip(&twins).flat_map(|(r, w)| (0..SECTORS).map(move |k| (w[k] - r[k]).to_degrees())).collect();
            let mut abs: Vec<f64> = err.iter().map(|e| e.abs()).collect();
            let bias = err.iter().sum::<f64>() / err.len() as f64;
            let (p50, p99, max) = (pct(&mut abs, 0.5), pct(&mut abs, 0.99), pct(&mut abs, 1.0));
            let low = pct(&mut err, 0.01);
            println!(
                "level {level:2} near {near:>4}: twin vs ref |err| p50 {p50:.4} p99 {p99:.4} max {max:.3} deg, bias {bias:+.4}, p1 {low:+.3} ({} texels, ref {secs:.1} s, twin {tsecs:.1} s)",
                texels.len()
            );
            per.insert(format!("{near}"), serde_json::json!({"p50": p50, "p99": p99, "max": max, "bias": bias, "n": err.len()}));
        }
        out.insert(level.to_string(), serde_json::Value::Object(per));
    }
    serde_json::json!({"cmd": "cpu-err", "kernel": format!("{kp:?}"), "near_list": nears, "rel_step": rel_step, "points": n, "levels": out})
}

/// `far-diag --levels L`: the sweep's f32 horizons as `cs_sweep` writes them (before
/// packing) against the f64 twin's `sweep_texel`, one texel per dispatch.
fn far_diag(t: &Terrain, args: &[String]) -> serde_json::Value {
    let pages = Pages(&t.store);
    let n: usize = arg(args, "--points").map(|s| s.parse().unwrap()).unwrap_or(20);
    let kp = kernel_args(args);
    let level = levels_arg(args, &[23])[0];
    let texels = random_texels(&t.store, level, n, seed());
    let gpu = GpuContext::headless().expect("gpu");
    let mut hz = HorizonGpu::new(&gpu, 60_000, 8, 64, 0);
    let mut all = Vec::new();
    for x in &texels {
        gpu_texels(&gpu, &mut hz, t, std::slice::from_ref(x), &kp);
        let g = hz.read_far(&gpu, ((x.ty * 64 + x.tx) * 16) as u64, 16);
        let f = page_frame(&pages, x.id);
        let w = sweep_texel(&pages, &f, x.tx, x.ty, &kp);
        let d: Vec<f64> = (0..SECTORS).map(|k| (g[k] as f64 - w[k]).to_degrees()).collect();
        println!("{x:?}: gpu - twin far (deg) {:?}", d.iter().map(|v| (v * 1000.0).round() / 1000.0).collect::<Vec<_>>());
        all.extend(d);
    }
    let mut a: Vec<f64> = all.iter().map(|v| v.abs()).collect();
    let bias = all.iter().sum::<f64>() / all.len() as f64;
    println!("far: |gpu - twin| p50 {:.4} p99 {:.4} max {:.4} bias {bias:+.4} deg", pct(&mut a, 0.5), pct(&mut a, 0.99), pct(&mut a, 1.0));
    serde_json::json!({"cmd": "far-diag"})
}

/// Convergence of the reference: default step against half of it.
fn ref_conv(t: &Terrain, args: &[String]) -> serde_json::Value {
    let pages = Pages(&t.store);
    let n: usize = arg(args, "--points").map(|s| s.parse().unwrap()).unwrap_or(100);
    let mut out = serde_json::Map::new();
    for level in levels_arg(args, &[23, 19, 15, 12]) {
        let texels = random_texels(&t.store, level, n, seed());
        let rows: Vec<([f64; SECTORS], [f64; SECTORS])> =
            texels.par_iter().map(|x| (ref_texel(t, &pages, x, 2.5e-4), ref_texel(t, &pages, x, 1.25e-4))).collect();
        let mut d: Vec<f64> = rows.iter().flat_map(|(a, b)| (0..SECTORS).map(move |k| (a[k] - b[k]).abs().to_degrees())).collect();
        let (p99, max) = (pct(&mut d, 0.99), pct(&mut d, 1.0));
        println!("level {level:2}: reference step halved moves it by p99 {p99:.5} max {max:.4} deg");
        out.insert(level.to_string(), serde_json::json!({"p99": p99, "max": max}));
    }
    serde_json::json!({"cmd": "ref-conv", "levels": out})
}

/// Where GPU results are parked between the locked GPU stage and the CPU comparison.
fn out_dir() -> std::path::PathBuf {
    let data = std::env::var_os("STW_DATA").map(std::path::PathBuf::from).unwrap_or_else(|| "/data/stw".into());
    let d = data.join("derived/lighting/horizon");
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// GPU horizons (16 sectors) at the given texels, through the item path, in chunks that
/// fit the page pool.
fn gpu_texels(gpu: &GpuContext, hz: &mut HorizonGpu, t: &Terrain, texels: &[Texel], kp: &KernelParams) -> Vec<[f64; SECTORS]> {
    let pages = Pages(&t.store);
    let exists = |p: PageId| t.store.get(PageKey { level: p.level, face: p.face, pi: p.pi, pj: p.pj }).is_some();
    let mut order: Vec<usize> = (0..texels.len()).collect();
    order.sort_by_key(|&i| (texels[i].id, texels[i].ty, texels[i].tx));
    let mut out = vec![[0.0; SECTORS]; texels.len()];
    let mut need_cache: std::collections::HashMap<PageId, Vec<PageId>> = Default::default();
    let mut start = 0;
    while start < order.len() {
        // Grow the chunk while the union of needed pages fits the pool.
        let mut set: std::collections::HashSet<PageId> = Default::default();
        let mut ids_in: std::collections::HashSet<PageId> = Default::default();
        let mut end = start;
        while end < order.len() && end - start < hz.max_items as usize {
            let id = texels[order[end]].id;
            if !ids_in.contains(&id) && ids_in.len() >= hz.max_jobs as usize {
                break;
            }
            let need = need_cache.entry(id).or_insert_with(|| needed_pages(id, page_frame(&pages, id).cell_m, kp, &exists));
            let extra = need.iter().filter(|p| !set.contains(p)).count();
            if set.len() + extra > hz.page_slots as usize && end > start {
                break;
            }
            ids_in.insert(id);
            set.extend(need.iter().copied());
            end += 1;
        }
        hz.clear_pages();
        let ids: Vec<PageId> = set.into_iter().collect();
        hz.upload(gpu, &pages, &ids).unwrap();
        let mut jobs: Vec<HzJob> = Vec::new();
        let mut job_of: std::collections::HashMap<PageId, u32> = Default::default();
        let items: Vec<[u32; 2]> = order[start..end]
            .iter()
            .map(|&i| {
                let x = texels[i];
                let j = *job_of.entry(x.id).or_insert_with(|| {
                    jobs.push(job(&page_frame(&pages, x.id), 0));
                    jobs.len() as u32 - 1
                });
                [j, x.ty * PAGE_CELLS + x.tx]
            })
            .collect();
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        hz.dispatch_items(gpu, &mut enc, &jobs, &items, kp);
        gpu.queue.submit([enc.finish()]);
        let words = hz.read_out(gpu, 0, items.len() as u64 * TEXEL_WORDS as u64);
        for (n, &i) in order[start..end].iter().enumerate() {
            out[i] = unpack_texel(&words[n * TEXEL_WORDS..(n + 1) * TEXEL_WORDS]);
        }
        let errs = gpu.take_errors();
        assert!(errs.is_empty(), "wgpu errors: {errs:?}");
        start = end;
    }
    out
}

/// `err --stage gpu`: GPU horizons at the random texels of each level, saved to disk.
/// `err --stage cmp` (no GPU): against `horizon_ref` and the f64 twin.
fn err_cmd(t: &Terrain, args: &[String]) -> serde_json::Value {
    let n: usize = arg(args, "--points").map(|s| s.parse().unwrap()).unwrap_or(10_000);
    let n_twin: usize = arg(args, "--twin").map(|s| s.parse().unwrap()).unwrap_or(200);
    let kp = kernel_args(args);
    let stage = arg(args, "--stage").unwrap_or("gpu");
    let levels = levels_arg(args, ALL_LEVELS);
    let pages = Pages(&t.store);
    let mut res = serde_json::Map::new();
    if stage == "gpu" {
        let gpu = GpuContext::headless().expect("gpu");
        let mut hz = HorizonGpu::new(&gpu, 60_000, 512, 10_000, 0);
        for &level in &levels {
            let texels = random_texels(&t.store, level, n, seed());
            let t0 = Instant::now();
            let h = gpu_texels(&gpu, &mut hz, t, &texels, &kp);
            let flat: Vec<f64> = h.iter().flatten().copied().collect();
            std::fs::write(out_dir().join(format!("err_gpu_L{level:02}.json")), serde_json::to_string(&flat).unwrap()).unwrap();
            println!("level {level:2}: {} texels on the GPU in {:.1} s", texels.len(), t0.elapsed().as_secs_f64());
        }
        return serde_json::json!({"cmd": "err", "stage": "gpu"});
    }
    for &level in &levels {
        let texels = random_texels(&t.store, level, n, seed());
        let flat: Vec<f64> = serde_json::from_str(&std::fs::read_to_string(out_dir().join(format!("err_gpu_L{level:02}.json"))).unwrap()).unwrap();
        let t0 = Instant::now();
        let refs: Vec<[f64; SECTORS]> = texels.par_iter().map(|x| ref_texel(t, &pages, x, 2.5e-4)).collect();
        let twins: Vec<[f64; SECTORS]> = texels[..n_twin.min(texels.len())].par_iter().map(|x| twin_texel(&pages, &page_frame(&pages, x.id), x.tx, x.ty, &kp)).collect();
        let g = |i: usize, k: usize| flat[i * SECTORS + k];
        let mut e: Vec<f64> = (0..texels.len()).flat_map(|i| (0..SECTORS).map(move |k| i * SECTORS + k)).map(|ik| (flat[ik] - refs[ik / SECTORS][ik % SECTORS]).to_degrees()).collect();
        let bias = e.iter().sum::<f64>() / e.len() as f64;
        let mut a: Vec<f64> = e.iter().map(|x| x.abs()).collect();
        let (p50, p99, max) = (pct(&mut a, 0.5), pct(&mut a, 0.99), pct(&mut a, 1.0));
        let p1 = pct(&mut e, 0.01);
        let mut f32e: Vec<f64> = (0..twins.len()).flat_map(|i| (0..SECTORS).map(move |k| (i, k))).map(|(i, k)| (g(i, k) - twins[i][k]).abs().to_degrees()).collect();
        let (t99, tmax) = (pct(&mut f32e, 0.99), pct(&mut f32e, 1.0));
        println!(
            "level {level:2}: GPU vs ref |err| p50 {p50:.4} p99 {p99:.4} max {max:.3} deg, bias {bias:+.4}, p1 {p1:+.3}; GPU vs f64 twin p99 {t99:.4} max {tmax:.4} ({} texels, {:.0} s)",
            texels.len(),
            t0.elapsed().as_secs_f64()
        );
        res.insert(level.to_string(), serde_json::json!({"p50": p50, "p99": p99, "max": max, "bias": bias, "p1": p1, "n": e.len(), "gpu_vs_twin_p99": t99, "gpu_vs_twin_max": tmax, "twin_texels": twins.len()}));
    }
    serde_json::json!({"cmd": "err", "kernel": format!("{kp:?}"), "points": n, "levels": res})
}

/// Horizon cache capacity (spec Budgets: 512 pages of 64^2 texels x 32 B = 64 MB).
const CACHE_PAGES: usize = 512;
/// Horizon pages exist for levels whose band starts inside 150 km (r_h = 4 cells).
const MIN_HORIZON_LEVEL: u8 = 9;

/// `arrivals [--every N]`: terrain page arrivals on `dive-orbit-to-valley` (CPU only).
/// The camera comes from flight-camera's evaluator on WGS84 (the file's default sphere
/// would put the end of the dive 21 km from Twin Peaks in terrain coordinates); the
/// pages are those terrain's CPU selection references (`Selected::page`, the deepest
/// data page under each cluster). A page arrives when it is referenced and not in the
/// 512-page horizon cache (LRU by last reference).
fn arrivals_cmd(t: &Terrain, args: &[String]) -> serde_json::Value {
    use stw_flight_camera::{PathFile, Wgs84, evaluate_path};
    let every: u64 = arg(args, "--every").map(|s| s.parse().unwrap()).unwrap_or(1);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bench/paths/dive-orbit-to-valley.path.toml");
    let text = std::fs::read_to_string(&root).unwrap();
    let path = PathFile::parse_with_planet(&text, std::sync::Arc::new(Wgs84)).unwrap();
    let frames: Vec<u64> = (0..path.frame_count()).step_by(every as usize).collect();
    let t0 = Instant::now();
    let refs: Vec<Vec<PageId>> = frames
        .par_iter()
        .map(|&n| {
            let c = evaluate_path(&path, n);
            let cam = stw_core_coords::CameraState::look_to(
                c.position,
                c.orientation * DVec3::NEG_Z,
                c.orientation * DVec3::Y,
                c.fov_y_rad as f64,
                glam::UVec2::new(1920, 1080),
                c.near_m,
            );
            let mut sel = Vec::new();
            stw_terrain::select(t, &cam, &stw_terrain::SelectParams::default(), &mut sel);
            let mut p: Vec<PageId> = sel.iter().map(|s| PageId { level: s.page.level, face: s.page.face, pi: s.page.pi, pj: s.page.pj }).collect();
            p.sort();
            p.dedup();
            p
        })
        .collect();
    eprintln!("selection over {} frames in {:.0} s", frames.len(), t0.elapsed().as_secs_f64());
    let mut last_used: std::collections::HashMap<PageId, usize> = Default::default();
    let mut arrivals: Vec<Vec<PageId>> = Vec::new();
    let mut referenced = Vec::new();
    for (fi, pages) in refs.iter().enumerate() {
        let mut arr = Vec::new();
        for &p in pages.iter().filter(|p| p.level >= MIN_HORIZON_LEVEL) {
            if !last_used.contains_key(&p) {
                arr.push(p);
            }
            last_used.insert(p, fi);
        }
        while last_used.len() > CACHE_PAGES {
            let (&old, _) = last_used.iter().min_by_key(|(k, v)| (**v, **k)).unwrap();
            last_used.remove(&old);
        }
        referenced.push(pages.iter().filter(|p| p.level >= MIN_HORIZON_LEVEL).count());
        arrivals.push(arr);
    }
    let counts: Vec<f64> = arrivals.iter().map(|a| a.len() as f64).collect();
    let total: usize = arrivals.iter().map(|a| a.len()).sum();
    let mut c = counts.clone();
    let mut by_level = [0usize; 33];
    for a in arrivals.iter().flatten() {
        by_level[a.level as usize] += 1;
    }
    let summary = serde_json::json!({
        "cmd": "arrivals", "path": "dive-orbit-to-valley (WGS84)", "every": every, "frames": frames.len(),
        "total_arrivals": total, "first_frame": counts[0],
        "per_frame_p50": pct(&mut c, 0.5), "per_frame_p99": pct(&mut c, 0.99), "per_frame_max": pct(&mut c, 1.0),
        "per_frame_mean_after_first": (total as f64 - counts[0]) / (frames.len() as f64 - 1.0),
        "referenced_p50": pct(&mut referenced.iter().map(|&x| x as f64).collect::<Vec<_>>(), 0.5),
        "by_level": (MIN_HORIZON_LEVEL..=23).map(|l| (l.to_string(), serde_json::json!(by_level[l as usize]))).collect::<serde_json::Map<_, _>>(),
    });
    println!("{}", serde_json::to_string_pretty(&summary).unwrap());
    let list: Vec<Vec<[u32; 4]>> = arrivals.iter().map(|a| a.iter().map(|p| [p.level as u32, p.face as u32, p.pi, p.pj]).collect()).collect();
    std::fs::write(out_dir().join("arrivals.json"), serde_json::to_string(&serde_json::json!({"frames": frames, "arrivals": list})).unwrap()).unwrap();
    summary
}

/// Apparent solar radius at 1 AU, radians.
fn sun_radius() -> f64 {
    (stw_celestial::SUN_RADIUS_M / stw_celestial::AU_M).asin()
}

/// A random observer inside a page: continuous texel coordinates (texel centres at
/// k + 0.5), kept between centres so its 4 bilinear texels are in the same page.
#[derive(Clone, Copy)]
struct Point {
    id: PageId,
    u: f64,
    v: f64,
    sun_az: f64,
}

fn random_points(store: &PageStore, level: u8, n: usize, seed: u64) -> Vec<Point> {
    let mut rng = Rng(seed ^ 0x5157 ^ level as u64);
    random_texels(store, level, n, seed ^ 0x5157)
        .into_iter()
        .map(|x| Point { id: x.id, u: 0.5 + 63.0 * rng.unit(), v: 0.5 + 63.0 * rng.unit(), sun_az: std::f64::consts::TAU * rng.unit() })
        .collect()
}

/// The 4 texels of a point and their bilinear weights.
fn corners(p: &Point) -> [(Texel, f64); 4] {
    let (x, y) = (p.u - 0.5, p.v - 0.5);
    let (x0, y0) = (x.floor().min(62.0), y.floor().min(62.0));
    let (fx, fy) = (x - x0, y - y0);
    let t = |dx: u32, dy: u32| Texel { id: p.id, tx: x0 as u32 + dx, ty: y0 as u32 + dy };
    [(t(0, 0), (1.0 - fx) * (1.0 - fy)), (t(1, 0), fx * (1.0 - fy)), (t(0, 1), (1.0 - fx) * fy), (t(1, 1), fx * fy)]
}

fn point_normal(p: &Point) -> DVec3 {
    let sh = 32 - p.id.level as u32;
    let s = (1u64 << sh) as f64;
    let i = ((p.id.pi * PAGE_CELLS) as f64 * s + p.u * s) as u64;
    let j = ((p.id.pj * PAGE_CELLS) as f64 * s + p.v * s) as u64;
    stw_planet_shape::finest_to_normal(p.id.face, i, j)
}

const SUN_ELS: [f64; 4] = [2.0, 5.0, 10.0, 20.0];
const SUNVIS_LEVELS: &[u8] = &[11, 14, 17, 20, 23];

/// `sunvis --stage gpu|cmp`: sun-disc visibility from bilinearly interpolated page
/// horizons (linear in azimuth) vs `sun_visibility` over `horizon_ref` at the exact point
/// and sun azimuth (observer on the data surface).
fn sunvis_cmd(t: &Terrain, args: &[String]) -> serde_json::Value {
    let n: usize = arg(args, "--points").map(|s| s.parse().unwrap()).unwrap_or(2000);
    let kp = kernel_args(args);
    let stage = arg(args, "--stage").unwrap_or("gpu");
    let levels = levels_arg(args, SUNVIS_LEVELS);
    let pages = Pages(&t.store);
    let r = sun_radius();
    let mut res = serde_json::Map::new();
    let gpu = if stage == "gpu" { Some(GpuContext::headless().expect("gpu")) } else { None };
    let mut hz = gpu.as_ref().map(|g| HorizonGpu::new(g, 60_000, 512, 10_000, 0));
    for &level in &levels {
        let pts = random_points(&t.store, level, n, seed());
        let texels: Vec<Texel> = pts.iter().flat_map(|p| corners(p).map(|c| c.0)).collect();
        let file = out_dir().join(format!("sunvis_gpu_L{level:02}.json"));
        if let (Some(g), Some(h)) = (gpu.as_ref(), hz.as_mut()) {
            let flat: Vec<f64> = gpu_texels(g, h, t, &texels, &kp).iter().flatten().copied().collect();
            std::fs::write(&file, serde_json::to_string(&flat).unwrap()).unwrap();
            println!("level {level:2}: {} texels on the GPU", texels.len());
            continue;
        }
        let flat: Vec<f64> = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let t0 = Instant::now();
        let s = DataSurface { t, level };
        let rows: Vec<(f64, f64)> = pts
            .par_iter()
            .enumerate()
            .map(|(pi, p)| {
                let f = page_frame(&pages, p.id);
                let hp: f64 = corners(p)
                    .iter()
                    .enumerate()
                    .map(|(c, (_, w))| {
                        let i = pi * 4 + c;
                        let h: [f64; SECTORS] = std::array::from_fn(|k| flat[i * SECTORS + k]);
                        w * interp_sectors(&h, p.sun_az)
                    })
                    .sum();
                let nrm = point_normal(p);
                let href = horizon_ref(nrm, s.height(nrm), p.sun_az, &ref_params(&f, 2.5e-4), &s);
                (hp, href)
            })
            .collect();
        if let Some(nd) = arg(args, "--diag").map(|s| s.parse::<usize>().unwrap()) {
            // Error budget of the first nd points: spatial interpolation alone (reference
            // at the 4 texels, exact azimuth, bilinear), azimuth interpolation alone
            // (reference at the point at the two bracketing sector azimuths, linear), and
            // the pages at the 4 texels (sector azimuths) vs the reference there.
            let diag: Vec<(f64, f64, f64)> = pts[..nd.min(pts.len())]
                .par_iter()
                .enumerate()
                .map(|(pi, p)| {
                    let f = page_frame(&pages, p.id);
                    let rp = ref_params(&f, 2.5e-4);
                    let x = p.sun_az.rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * SECTORS as f64;
                    let k0 = x.floor() as usize % SECTORS;
                    let fk = x - x.floor();
                    let mut spatial = 0.0;
                    let mut pages_vs_ref = 0.0;
                    for (c, (tx, w)) in corners(p).iter().enumerate() {
                        let h_o = pages.page(tx.id).unwrap().h((tx.tx + PAGE_BORDER) as i64, (tx.ty + PAGE_BORDER) as i64);
                        let n = texel_normal(tx.id, tx.tx, tx.ty);
                        spatial += w * horizon_ref(n, h_o, p.sun_az, &rp, &s);
                        let i = pi * 4 + c;
                        let r0 = horizon_ref(n, h_o, sector_azimuth(k0), &rp, &s);
                        let r1 = horizon_ref(n, h_o, sector_azimuth((k0 + 1) % SECTORS), &rp, &s);
                        let g = flat[i * SECTORS + k0] * (1.0 - fk) + flat[i * SECTORS + (k0 + 1) % SECTORS] * fk;
                        pages_vs_ref += w * (g - (r0 * (1.0 - fk) + r1 * fk));
                    }
                    let nrm = point_normal(p);
                    let ho = s.height(nrm);
                    let ns: usize = arg(args, "--diag-sectors").map(|s| s.parse().unwrap()).unwrap_or(SECTORS);
                    let xs = p.sun_az.rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * ns as f64;
                    let (ks, fs) = (xs.floor() as usize % ns, xs - xs.floor());
                    let saz = |k: usize| k as f64 * std::f64::consts::TAU / ns as f64;
                    let az = horizon_ref(nrm, ho, saz(ks), &rp, &s) * (1.0 - fs) + horizon_ref(nrm, ho, saz((ks + 1) % ns), &rp, &s) * fs;
                    (spatial, az, pages_vs_ref)
                })
                .collect();
            for el in SUN_ELS {
                let e = el.to_radians();
                let m = |f: &dyn Fn(usize) -> f64| (0..diag.len()).map(f).sum::<f64>() / diag.len() as f64;
                let vr = |i: usize| sun_visibility(e, rows[i].1, r);
                let sp = m(&|i| (sun_visibility(e, diag[i].0, r) - vr(i)).abs());
                let az = m(&|i| (sun_visibility(e, diag[i].1, r) - vr(i)).abs());
                let pg = m(&|i| (sun_visibility(e, rows[i].0, r) - sun_visibility(e, rows[i].0 - diag[i].2, r)).abs());
                let all = m(&|i| (sun_visibility(e, rows[i].0, r) - vr(i)).abs());
                println!("  diag L{level} {el:>2} deg ({} pts): all {all:.4} | spatial interp {sp:.4} | azimuth interp {az:.4} | page error {pg:.4}", diag.len());
            }
        }
        let mut per = serde_json::Map::new();
        let mut line = format!("level {level:2}:");
        for el in SUN_ELS {
            let e = el.to_radians();
            let mut d: Vec<f64> = rows.iter().map(|(hp, hr)| (sun_visibility(e, *hp, r) - sun_visibility(e, *hr, r)).abs()).collect();
            let mean = d.iter().sum::<f64>() / d.len() as f64;
            let partial = rows.iter().filter(|(_, hr)| (e - hr).abs() < r).count();
            let (p95, p99, max) = (pct(&mut d, 0.95), pct(&mut d, 0.99), pct(&mut d, 1.0));
            let over = d.iter().filter(|&&x| x > 0.05).count() as f64 / d.len() as f64;
            line += &format!(" {el:>2} deg mean {mean:.4} p95 {p95:.3} p99 {p99:.3} max {max:.2} (>0.05: {:.2}%)", 100.0 * over);
            per.insert(format!("{el}"), serde_json::json!({"mean": mean, "p95": p95, "p99": p99, "max": max, "frac_over_0.05": over, "ref_partial_points": partial}));
        }
        println!("{line} ({} points, {:.0} s)", pts.len(), t0.elapsed().as_secs_f64());
        res.insert(level.to_string(), serde_json::Value::Object(per));
    }
    serde_json::json!({"cmd": "sunvis", "stage": stage, "kernel": format!("{kp:?}"), "points": n, "sun_radius_deg": r.to_degrees(), "levels": res})
}

/// GPU timestamp pair readback helper: `pairs` (begin, end) query results in ms.
fn read_timestamps(gpu: &GpuContext, qs: &wgpu::QuerySet, n: u32) -> Vec<f64> {
    let size = n as u64 * 8;
    let resolve = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ts.resolve"),
        size,
        usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let rb = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("ts.read"),
        size,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.resolve_query_set(qs, 0..n, &resolve, 0);
    enc.copy_buffer_to_buffer(&resolve, 0, &rb, 0, size);
    gpu.queue.submit([enc.finish()]);
    let slice = rb.slice(..);
    slice.map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let ticks: Vec<u64> = bytemuck::cast_slice(&slice.get_mapped_range().expect("mapped")).to_vec();
    rb.unmap();
    let period = gpu.queue.get_timestamp_period() as f64 * 1e-6;
    ticks.chunks(2).map(|c| c[1].wrapping_sub(c[0]) as f64 * period).collect()
}

/// Starts an `nvidia-smi` sampler (100 ms); returns the child and its sample buffer.
fn smi_start() -> (Option<std::process::Child>, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::BufRead;
    let samples: std::sync::Arc<std::sync::Mutex<Vec<String>>> = Default::default();
    let mut smi = std::process::Command::new("stdbuf")
        .args(["-oL", "nvidia-smi", "--query-gpu=pstate,clocks.gr,clocks.max.gr,utilization.gpu", "--format=csv,noheader,nounits", "-lms", "100"])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .ok();
    if let Some(out) = smi.as_mut().and_then(|c| c.stdout.take()) {
        let sm = samples.clone();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                sm.lock().unwrap().push(line);
            }
        });
    }
    (smi, samples)
}

/// Clock summary of the sampler: (samples, min, median, max MHz, max clock, P0 share).
fn smi_stop(smi: Option<std::process::Child>, s: &std::sync::Mutex<Vec<String>>) -> serde_json::Value {
    if let Some(mut c) = smi {
        let _ = c.kill();
        let _ = c.wait();
    }
    let lines = s.lock().unwrap();
    let rows: Vec<Vec<String>> = lines.iter().map(|l| l.split(',').map(|x| x.trim().to_string()).collect()).filter(|r: &Vec<String>| r.len() == 4).collect();
    let mut clk: Vec<f64> = rows.iter().filter_map(|r| r[1].parse().ok()).collect();
    let max_clk: f64 = rows.iter().filter_map(|r| r[2].parse().ok()).fold(0.0, f64::max);
    let p0 = rows.iter().filter(|r| r[0] == "P0").count() as f64 / rows.len().max(1) as f64;
    let n = clk.len();
    serde_json::json!({"samples": n, "clock_min": pct(&mut clk, 0.0), "clock_p50": pct(&mut clk, 0.5), "clock_max": pct(&mut clk, 1.0), "clock_max_rated": max_clk, "p0_share": p0})
}

/// `timing`: exclusive-lock run. (1) Per-page cost by level: batches of 32 pages of one
/// level, timed with GPU timestamps, after a warm-up. (2) Replay of the arrival
/// pattern (`arrivals` output): each frame's arrivals in one dispatch, preceded by an
/// untimed 32-page warm dispatch so the GPU never idles. Part (1) also times one page
/// alone in slices of 1, 2, 4 and 8 sector pairs (latency, not throughput). (3) Amortized
/// replay (lighting-gi-0009): arrivals join a queue; each frame generates one slice of
/// the head page, as many pairs as part (1) says fit `--budget-ms` (at least one);
/// reports frame time and latency in frames from arrival to the page's last pair.
fn timing_cmd(t: &Terrain, args: &[String]) -> serde_json::Value {
    let kp = kernel_args(args);
    let reps: usize = arg(args, "--reps").map(|s| s.parse().unwrap()).unwrap_or(5);
    let max_frames: usize = arg(args, "--frames").map(|s| s.parse().unwrap()).unwrap_or(usize::MAX);
    let pages = Pages(&t.store);
    let exists = |p: PageId| t.store.get(PageKey { level: p.level, face: p.face, pi: p.pi, pj: p.pj }).is_some();
    let arr: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(out_dir().join("arrivals.json")).unwrap()).unwrap();
    let arrivals: Vec<Vec<PageId>> = arr["arrivals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_array().unwrap().iter().map(|p| PageId { level: p[0].as_u64().unwrap() as u8, face: p[1].as_u64().unwrap() as u8, pi: p[2].as_u64().unwrap() as u32, pj: p[3].as_u64().unwrap() as u32 }).collect())
        .collect();
    let arrivals = &arrivals[..arrivals.len().min(max_frames)];
    let mut all: Vec<PageId> = arrivals.iter().flatten().copied().collect();
    all.sort();
    all.dedup();
    let t0 = Instant::now();
    let frames: Vec<PageFrame> = all.iter().map(|&id| page_frame(&pages, id)).collect();
    let mut need: Vec<PageId> = all.par_iter().zip(&frames).flat_map(|(&id, f)| needed_pages(id, f.cell_m, &kp, &exists)).collect();
    need.sort();
    need.dedup();
    eprintln!("{} arriving pages need {} data pages ({:.0} s)", all.len(), need.len(), t0.elapsed().as_secs_f64());
    let frame_of: std::collections::HashMap<PageId, &PageFrame> = all.iter().copied().zip(&frames).collect();
    let gpu = GpuContext::headless().expect("gpu");
    assert!(gpu.has_timestamps());
    let mut hz = HorizonGpu::new(&gpu, need.len() as u32 + 16, 64, 1, 64);
    hz.upload(&gpu, &pages, &need).unwrap();
    let qs = gpu.device.create_query_set(&wgpu::QuerySetDescriptor { label: Some("hz.ts"), ty: wgpu::QueryType::Timestamp, count: 4096 });
    let ts = |i: u32| Some(wgpu::ComputePassTimestampWrites { query_set: &qs, beginning_of_pass_write_index: Some(2 * i), end_of_pass_write_index: Some(2 * i + 1) });
    let jobs_of = |ids: &[PageId]| -> Vec<HzJob> { ids.iter().enumerate().map(|(i, id)| job(frame_of[id], i as u32)).collect() };
    let warm: Vec<HzJob> = jobs_of(&all.iter().copied().filter(|p| p.level == 17).take(32).collect::<Vec<_>>());
    let submit = |jobs: &[HzJob], w: Option<wgpu::ComputePassTimestampWrites>| {
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        hz.dispatch_pages(&gpu, &mut enc, jobs, &kp, w);
        gpu.queue.submit([enc.finish()]);
    };
    let (smi, samples) = smi_start();
    for _ in 0..20 {
        submit(&warm, None);
    }
    // (1) per-page cost by level.
    let mut per_level = serde_json::Map::new();
    let mut page_ms = [f64::NAN; 33];
    // One page alone, median ms for slices of 1, 2, 4 and 8 sector pairs.
    let mut slice_ms = [[f64::NAN; 4]; 33];
    for l in MIN_HORIZON_LEVEL..=23 {
        let ids: Vec<PageId> = all.iter().copied().filter(|p| p.level == l).take(32).collect();
        if ids.is_empty() {
            continue;
        }
        let jobs = jobs_of(&ids);
        for r in 0..reps as u32 {
            submit(&warm, None);
            submit(&jobs, ts(r));
        }
        let mut ms = read_timestamps(&gpu, &qs, 2 * reps as u32);
        let med = pct(&mut ms, 0.5);
        page_ms[l as usize] = med / ids.len() as f64;
        println!("level {l:2}: {:.3} ms per page (median of {reps} x {} pages: {med:.3} ms)", page_ms[l as usize], ids.len());
        // One page alone, as the app generates it: slices of 1, 2, 4 and 8 sector pairs.
        let one = job(frame_of[&ids[0]], 0);
        let mut slice = serde_json::Map::new();
        for p in [1u32, 2, 4, 8] {
            for r in 0..reps as u32 {
                submit(&warm, None);
                submit(&[one.slice(0, p)], ts(r));
            }
            let mut ms = read_timestamps(&gpu, &qs, 2 * reps as u32);
            slice_ms[l as usize][p.trailing_zeros() as usize] = pct(&mut ms, 0.5);
            slice.insert(p.to_string(), serde_json::json!(slice_ms[l as usize][p.trailing_zeros() as usize]));
        }
        println!("level {l:2}: one page, 1/2/4/8 pairs: {slice:?} ms");
        per_level.insert(l.to_string(), serde_json::json!({"ms_per_page": page_ms[l as usize], "batch": ids.len(), "batch_ms_median": med, "one_page_slice_ms": slice}));
    }
    // (2) replay: frames with arrivals in chunks of 2048 query pairs.
    let busy: Vec<usize> = (0..arrivals.len()).filter(|&f| !arrivals[f].is_empty()).collect();
    let mut frame_ms = vec![0.0; arrivals.len()];
    for chunk in busy.chunks(2048) {
        for (q, &f) in chunk.iter().enumerate() {
            submit(&warm, None);
            for part in arrivals[f].chunks(64) {
                submit(&jobs_of(part), ts(q as u32));
                assert!(arrivals[f].len() <= 64, "frame {f}: more than 64 arrivals");
            }
        }
        let ms = read_timestamps(&gpu, &qs, 2 * chunk.len() as u32);
        for (q, &f) in chunk.iter().enumerate() {
            frame_ms[f] = ms[q];
        }
    }
    // (3) amortized replay, as the app generates pages: arrivals queue up; each frame
    // generates one slice of the queue head, the most sector pairs (8, 4, 2, else 1)
    // whose one-page latency from part (1) fits `--budget-ms`.
    let budget: f64 = arg(args, "--budget-ms").map(|s| s.parse().unwrap()).unwrap_or(0.08);
    let pairs_for = |level: u8| -> u32 { [8u32, 4, 2].into_iter().find(|&p| slice_ms[level as usize][p.trailing_zeros() as usize] <= budget).unwrap_or(1) };
    let pairs_per_level: serde_json::Map<String, serde_json::Value> =
        (MIN_HORIZON_LEVEL..=23).filter(|&l| slice_ms[l as usize][0].is_finite()).map(|l| (l.to_string(), serde_json::json!(pairs_for(l)))).collect();
    let mut queue: std::collections::VecDeque<(PageId, u32, usize)> = Default::default();
    let mut plan: Vec<Vec<HzJob>> = Vec::with_capacity(arrivals.len());
    let mut latency: Vec<f64> = Vec::new();
    for (f, arr) in arrivals.iter().enumerate() {
        queue.extend(arr.iter().map(|&p| (p, 0u32, f)));
        let mut jobs: Vec<HzJob> = Vec::new();
        if let Some(front) = queue.front_mut() {
            let take = pairs_for(front.0.level).min(TEXEL_WORDS as u32 - front.1);
            jobs.push(job(frame_of[&front.0], 0).slice(front.1, take));
            front.1 += take;
            if front.1 == TEXEL_WORDS as u32 {
                latency.push((f - front.2 + 1) as f64);
                queue.pop_front();
            }
        }
        plan.push(jobs);
    }
    let am_busy: Vec<usize> = (0..plan.len()).filter(|&f| !plan[f].is_empty()).collect();
    let mut am_ms = vec![0.0; arrivals.len()];
    for chunk in am_busy.chunks(2048) {
        for (q, &f) in chunk.iter().enumerate() {
            submit(&warm, None);
            submit(&plan[f], ts(q as u32));
        }
        let ms = read_timestamps(&gpu, &qs, 2 * chunk.len() as u32);
        for (q, &f) in chunk.iter().enumerate() {
            am_ms[f] = ms[q];
        }
    }
    let clocks = smi_stop(smi, &samples);
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "wgpu errors: {errs:?}");
    let mut fm = frame_ms.clone();
    let mut bz: Vec<f64> = busy.iter().map(|&f| frame_ms[f]).collect();
    let total: f64 = frame_ms.iter().sum();
    let mut am = am_ms.clone();
    let am_total: f64 = am_ms.iter().sum();
    let mut lat = latency.clone();
    let summary = serde_json::json!({
        "cmd": "timing", "kernel": format!("{kp:?}"), "frames": arrivals.len(), "frames_with_arrivals": busy.len(),
        "pages": all.len(), "data_pages_resident": need.len(),
        "frame_ms_p50": pct(&mut fm, 0.5), "frame_ms_p99": pct(&mut fm, 0.99), "frame_ms_max": pct(&mut fm, 1.0),
        "busy_frame_ms_p50": pct(&mut bz, 0.5), "busy_frame_ms_p99": pct(&mut bz, 0.99),
        "total_ms": total, "mean_ms_per_frame": total / arrivals.len() as f64,
        "amortized": {
            "budget_ms": budget, "pairs_per_frame": pairs_per_level, "frames_working": am_busy.len(), "pages_done": latency.len(), "pages_left": queue.len(),
            "frame_ms_p50": pct(&mut am, 0.5), "frame_ms_p99": pct(&mut am, 0.99), "frame_ms_max": pct(&mut am, 1.0),
            "mean_ms_per_frame": am_total / arrivals.len() as f64,
            "latency_frames_p50": pct(&mut lat, 0.5), "latency_frames_p99": pct(&mut lat, 0.99), "latency_frames_max": pct(&mut lat, 1.0),
        },
        "per_level": per_level, "clocks": clocks,
    });
    println!("{}", serde_json::to_string_pretty(&summary).unwrap());
    std::fs::write(out_dir().join("timing_frames.json"), serde_json::to_string(&frame_ms).unwrap()).unwrap();
    // Amortized frames: (frame, ms, level, sector pairs).
    let am_rows: Vec<(usize, f64, u32, u32)> = am_busy.iter().map(|&f| (f, am_ms[f], plan[f][0].page[0], plan[f][0].out[2])).collect();
    std::fs::write(out_dir().join("timing_amortized.json"), serde_json::to_string(&am_rows).unwrap()).unwrap();
    summary
}

/// Render window over the valley and the Wasatch front (lat, lon degrees).
const RENDER_LAT: (f64, f64) = (40.45, 40.80);
const RENDER_LON: (f64, f64) = (-112.05, -111.60);

/// `render --stage gpu|ref|png --level L --sun-el deg --sun-az deg`: whole horizon pages
/// over the render window on the GPU (page mode), the reference at the same texels on the
/// CPU (every `--ref-every` texel), and a PNG of sun visibility (pages, reference, error).
fn render_cmd(t: &Terrain, args: &[String]) -> serde_json::Value {
    let level: u8 = arg(args, "--level").map(|s| s.parse().unwrap()).unwrap_or(16);
    let sun_el: f64 = arg(args, "--sun-el").map(|s| s.parse().unwrap()).unwrap_or(10.0);
    let sun_az: f64 = arg(args, "--sun-az").map(|s| s.parse().unwrap()).unwrap_or(115.0);
    let every: u32 = arg(args, "--ref-every").map(|s| s.parse().unwrap()).unwrap_or(2);
    let stage = arg(args, "--stage").unwrap_or("gpu");
    let kp = kernel_args(args);
    let pages = Pages(&t.store);
    let exists = |p: PageId| t.store.get(PageKey { level: p.level, face: p.face, pi: p.pi, pj: p.pj }).is_some();
    // Pages covering the window (corners and centre on one face).
    let key = |lat: f64, lon: f64| normal_to_key(normal_from_geodetic(lat.to_radians(), lon.to_radians()), level).0;
    let ks = [key(RENDER_LAT.0, RENDER_LON.0), key(RENDER_LAT.0, RENDER_LON.1), key(RENDER_LAT.1, RENDER_LON.0), key(RENDER_LAT.1, RENDER_LON.1)];
    let face = ks[0].face;
    assert!(ks.iter().all(|k| k.face == face), "render window crosses a face edge");
    let (i0, i1) = (ks.iter().map(|k| k.i).min().unwrap(), ks.iter().map(|k| k.i).max().unwrap());
    let (j0, j1) = (ks.iter().map(|k| k.j).min().unwrap(), ks.iter().map(|k| k.j).max().unwrap());
    let (pi0, pi1, pj0, pj1) = (i0 / PAGE_CELLS, i1 / PAGE_CELLS, j0 / PAGE_CELLS, j1 / PAGE_CELLS);
    let ids: Vec<PageId> = (pj0..=pj1).flat_map(|pj| (pi0..=pi1).map(move |pi| PageId { level, face, pi, pj })).collect();
    assert!(ids.iter().all(|&p| exists(p)), "render window not covered by level {level} pages");
    let (w, h) = ((pi1 - pi0 + 1) * PAGE_CELLS, (pj1 - pj0 + 1) * PAGE_CELLS);
    let tag = format!("L{level:02}");
    let gpu_file = out_dir().join(format!("render_gpu_{tag}.bin"));
    let ref_file = out_dir().join(format!("render_ref_{tag}_az{sun_az}_e{every}.json"));
    match stage {
        "gpu" => {
            let gpu = GpuContext::headless().expect("gpu");
            let frames: Vec<PageFrame> = ids.iter().map(|&id| page_frame(&pages, id)).collect();
            let mut need: Vec<PageId> = ids.par_iter().zip(&frames).flat_map(|(&id, f)| needed_pages(id, f.cell_m, &kp, &exists)).collect();
            need.sort();
            need.dedup();
            let mut hz = HorizonGpu::new(&gpu, need.len() as u32 + 16, 64, 1, ids.len() as u32);
            hz.upload(&gpu, &pages, &need).unwrap();
            let jobs: Vec<HzJob> = frames.iter().enumerate().map(|(i, f)| job(f, i as u32)).collect();
            let t0 = Instant::now();
            for js in jobs.chunks(64) {
                // Out slots are absolute; the dispatch indexes jobs from 0.
                let mut enc = gpu.device.create_command_encoder(&Default::default());
                hz.dispatch_pages(&gpu, &mut enc, js, &kp, None);
                gpu.queue.submit([enc.finish()]);
                gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            }
            let words = hz.read_out(&gpu, 0, ids.len() as u64 * 4096 * TEXEL_WORDS as u64);
            let errs = gpu.take_errors();
            assert!(errs.is_empty(), "wgpu errors: {errs:?}");
            std::fs::write(&gpu_file, bytemuck::cast_slice(&words)).unwrap();
            println!("{} level-{level} pages ({w} x {h} texels, {} data pages) in {:.1} s", ids.len(), need.len(), t0.elapsed().as_secs_f64());
            serde_json::json!({"cmd": "render", "stage": "gpu", "pages": ids.len(), "data_pages": need.len()})
        }
        "ref" => {
            let s = DataSurface { t, level };
            let az = sun_az.to_radians();
            let t0 = Instant::now();
            let coords: Vec<(u32, u32)> = (0..h).step_by(every as usize).flat_map(|y| (0..w).step_by(every as usize).map(move |x| (x, y))).collect();
            let refs: Vec<f64> = coords
                .par_iter()
                .map(|&(x, y)| {
                    let id = PageId { level, face, pi: pi0 + x / PAGE_CELLS, pj: pj0 + y / PAGE_CELLS };
                    let (tx, ty) = (x % PAGE_CELLS, y % PAGE_CELLS);
                    let f = page_frame(&pages, id);
                    let h_o = pages.page(id).unwrap().h((tx + PAGE_BORDER) as i64, (ty + PAGE_BORDER) as i64);
                    horizon_ref(texel_normal(id, tx, ty), h_o, az, &ref_params(&f, 2.5e-4), &s)
                })
                .collect();
            std::fs::write(&ref_file, serde_json::to_string(&refs).unwrap()).unwrap();
            println!("reference at {} texels in {:.0} s", refs.len(), t0.elapsed().as_secs_f64());
            serde_json::json!({"cmd": "render", "stage": "ref", "texels": refs.len()})
        }
        _ => {
            let words: Vec<u32> = bytemuck::cast_slice(&std::fs::read(&gpu_file).unwrap()).to_vec();
            let refs: Option<Vec<f64>> = std::fs::read_to_string(&ref_file).ok().map(|s| serde_json::from_str(&s).unwrap());
            let (az, el, r) = (sun_az.to_radians(), sun_el.to_radians(), sun_radius());
            let pidx = |x: u32, y: u32| (((y / PAGE_CELLS) * (pi1 - pi0 + 1) + x / PAGE_CELLS) * 4096 + (y % PAGE_CELLS) * 64 + x % PAGE_CELLS) as usize;
            let vis_pages = |x: u32, y: u32| {
                let i = pidx(x, y);
                sun_visibility(el, interp_sectors(&unpack_texel(&words[i * TEXEL_WORDS..(i + 1) * TEXEL_WORDS]), az), r)
            };
            // Display: j grows north on this face? Orient by geography: north up, east right.
            let nrm = |x: u32, y: u32| texel_normal(PageId { level, face, pi: pi0 + x / PAGE_CELLS, pj: pj0 + y / PAGE_CELLS }, x % PAGE_CELLS, y % PAGE_CELLS);
            let geo = |n: DVec3| (n.z.atan2(n.x.hypot(n.y)).to_degrees(), n.y.atan2(n.x).to_degrees());
            let (la00, lo00) = geo(nrm(0, 0));
            let (la10, lo10) = geo(nrm(w - 1, 0));
            let (la01, lo01) = geo(nrm(0, h - 1));
            eprintln!("corners: (0,0) {la00:.3},{lo00:.3}  (w,0) {la10:.3},{lo10:.3}  (0,h) {la01:.3},{lo01:.3}");
            let shade = args.iter().any(|a| a == "--shade");
            let pos = |x: u32, y: u32| {
                let (x, y) = (x.min(w - 1), y.min(h - 1));
                let id = PageId { level, face, pi: pi0 + x / PAGE_CELLS, pj: pj0 + y / PAGE_CELLS };
                let (tx, ty) = (x % PAGE_CELLS, y % PAGE_CELLS);
                let hh = pages.page(id).unwrap().h((tx + PAGE_BORDER) as i64, (ty + PAGE_BORDER) as i64);
                stw_planet_shape::WGS84.point_from_normal(texel_normal(id, tx, ty), hh)
            };
            let lambert = |x: u32, y: u32| {
                let n0 = nrm(x, y);
                let e = stw_planet_shape::enu_basis(n0);
                let s = e.x_axis * (az.sin() * el.cos()) + e.y_axis * (az.cos() * el.cos()) + e.z_axis * el.sin();
                let mut nn = (pos(x + 1, y) - pos(x.saturating_sub(1), y)).cross(pos(x, y + 1) - pos(x, y.saturating_sub(1))).normalize();
                if nn.dot(n0) < 0.0 {
                    nn = -nn;
                }
                nn.dot(s).max(0.0)
            };
            let (ww, hh) = (w / every, h / every);
            // North up, east right: transpose when i runs north-south.
            let tr = (la10 - la00).abs() > (lo10 - lo00).abs();
            let (pw, ph) = if tr { (hh, ww) } else { (ww, hh) };
            let panels = if refs.is_some() { 3 } else { 1 };
            let gap = 8;
            let stride = pw * panels + gap * (panels - 1);
            let mut img = vec![[255u8; 3]; (stride * ph) as usize];
            let mut errs = Vec::new();
            let mut mism = 0usize;
            for yy in 0..hh {
                for xx in 0..ww {
                    let (x, y) = (xx * every, yy * every);
                    let vp = vis_pages(x, y);
                    // --shade: sky ambient plus sun x visibility x cos(incidence) from the
                    // data-sample normal; otherwise visibility alone.
                    let lam = if shade { lambert(x, y) } else { 1.0 };
                    let grey = |v: f64| {
                        let l = if shade { 0.18 + 0.82 * v * lam } else { v };
                        [(40.0 + 215.0 * l) as u8, (45.0 + 205.0 * l) as u8, (60.0 + 170.0 * l) as u8]
                    };
                    let mut put = |panel: u32, c: [u8; 3]| {
                        let (col, row) = if tr {
                            (if lo01 > lo00 { yy } else { hh - 1 - yy }, if la10 > la00 { ww - 1 - xx } else { xx })
                        } else {
                            (if lo10 > lo00 { xx } else { ww - 1 - xx }, if la01 > la00 { hh - 1 - yy } else { yy })
                        };
                        img[(row * stride + panel * (pw + gap) + col) as usize] = c;
                    };
                    put(0, grey(vp));
                    if let Some(rf) = &refs {
                        let vr = sun_visibility(el, rf[(yy * ww + xx) as usize], r);
                        put(1, grey(vr));
                        let d = vp - vr;
                        errs.push(d.abs());
                        if d.abs() > 0.05 {
                            mism += 1;
                        }
                        let a = (d.abs() * 4.0).min(1.0);
                        put(2, if d > 0.0 { [255, (255.0 * (1.0 - a)) as u8, (255.0 * (1.0 - a)) as u8] } else { [(255.0 * (1.0 - a)) as u8, (255.0 * (1.0 - a)) as u8, 255] });
                    }
                }
            }
            let out = arg(args, "--out").map(std::path::PathBuf::from).unwrap_or_else(|| out_dir().join(format!("render_{tag}.png")));
            let rgb: Vec<u8> = img.iter().flatten().copied().collect();
            write_png(&out, stride, ph, &rgb);
            let mean = errs.iter().sum::<f64>() / errs.len().max(1) as f64;
            println!("{} ({stride} x {ph}); vs reference: mean |d vis| {mean:.4}, {:.2}% of texels > 0.05", out.display(), 100.0 * mism as f64 / errs.len().max(1) as f64);
            serde_json::json!({"cmd": "render", "stage": "png", "level": level, "sun_el": sun_el, "sun_az": sun_az, "mean_abs_dvis": mean, "frac_over_0.05": mism as f64 / errs.len().max(1) as f64})
        }
    }
}

/// Minimal PNG writer (stored zlib blocks, no compression dependency).
fn write_png(path: &std::path::Path, w: u32, h: u32, rgb: &[u8]) {
    fn crc(data: &[u8]) -> u32 {
        let mut c = !0u32;
        for &b in data {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    let mut raw = Vec::with_capacity((w * 3 + 1) as usize * h as usize);
    for y in 0..h as usize {
        raw.push(0);
        raw.extend_from_slice(&rgb[y * w as usize * 3..(y + 1) * w as usize * 3]);
    }
    let mut z = vec![0x78, 0x01];
    for (i, c) in raw.chunks(65_535).enumerate() {
        let last = (i + 1) * 65_535 >= raw.len();
        z.push(last as u8);
        z.extend_from_slice(&(c.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(c.len() as u16)).to_le_bytes());
        z.extend_from_slice(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |ty: &[u8], data: &[u8]| {
        png.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut c = ty.to_vec();
        c.extend_from_slice(data);
        png.extend_from_slice(&c);
        png.extend_from_slice(&crc(&c).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    std::fs::write(path, png).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("");
    let t0 = Instant::now();
    let t = Terrain::open_default().expect("terrain pages (terrain-0005 build_pages.py)");
    eprintln!("pages loaded in {:.1} s ({:.2} GB)", t0.elapsed().as_secs_f64(), t.store.bytes() as f64 / 1e9);
    check_surface(&t);
    let result = match cmd {
        "cpu-err" => cpu_err(&t, &args),
        "far-diag" => far_diag(&t, &args),
        "ref-conv" => ref_conv(&t, &args),
        "err" => err_cmd(&t, &args),
        "arrivals" => arrivals_cmd(&t, &args),
        "sunvis" => sunvis_cmd(&t, &args),
        "timing" => timing_cmd(&t, &args),
        "render" => render_cmd(&t, &args),
        _ => {
            eprintln!("usage: horizon-bench cpu-err|err|sunvis|arrivals|timing|render [options]");
            std::process::exit(2);
        }
    };
    if let Some(p) = arg(&args, "--json") {
        std::fs::write(p, serde_json::to_string_pretty(&result).unwrap()).unwrap();
    }
}
