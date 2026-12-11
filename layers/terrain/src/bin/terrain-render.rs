//! Renders named views (src/view.rs) of the real terrain to PPM plus a JSON sidecar
//! with the camera and frame statistics.
//!
//! `terrain-render [--view NAME]... [--width W] [--height H] [--target-px PX]
//!                 [--debug-levels] [--out DIR]`
//! Default: every view at 1920 x 1080, 4 px, into `$STW_DATA/derived/terrain/renders`.

use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

use stw_render_core::{FrameGraph, GpuContext};
use stw_terrain::gpu::{Budget, TerrainGpu};
use stw_terrain::view::{by_name, views};
use stw_terrain::{SelectParams, Terrain, select};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let width: u32 = arg("--width").and_then(|s| s.parse().ok()).unwrap_or(1920);
    let height: u32 = arg("--height").and_then(|s| s.parse().ok()).unwrap_or(1080);
    let target_px: f64 = arg("--target-px").and_then(|s| s.parse().ok()).unwrap_or(4.0);
    let debug = args.iter().any(|a| a == "--debug-levels");
    let out = arg("--out").map(PathBuf::from).unwrap_or_else(|| {
        let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
        data.join("derived/terrain/renders")
    });
    std::fs::create_dir_all(&out).unwrap();
    let names: Vec<String> = args.windows(2).filter(|w| w[0] == "--view").map(|w| w[1].clone()).collect();
    let list: Vec<_> = if names.is_empty() { views() } else { names.iter().map(|n| by_name(n).expect("unknown view")).collect() };

    let t0 = Instant::now();
    let t = Terrain::open_default().expect("terrain pages (run tools/build_pages.py)");
    eprintln!("pages: {} levels, {:.0} MB, loaded in {:.1} s", t.store.levels.len(), t.store.bytes() as f64 / 1e6, t0.elapsed().as_secs_f64());
    let gpu = GpuContext::headless().expect("gpu");
    let params = SelectParams { target_px, ..Default::default() };
    for v in list {
        let mut graph = FrameGraph::new(&gpu, 8);
        let mut look = v.look();
        look.debug_levels = debug;
        let mut tg = TerrainGpu::new(&gpu, &mut graph, width, height, 16_384, 131_072, look.clear);
        tg.pin_coarse(&gpu, &graph, &t.store, 9);
        let cam = v.camera(&t, width, height);
        let mut sel = Vec::new();
        let ts = Instant::now();
        let st = select(&t, &cam, &params, &mut sel);
        let select_ms = ts.elapsed().as_secs_f64() * 1e3;
        let mut frames = Vec::new();
        for _ in 0..8 {
            let fs = tg.prepare(&gpu, &graph, &t, &cam, &sel, &look, Budget::default());
            graph.run_frame(&gpu).expect("frame");
            let done = fs.generated == 0 && fs.holes == 0;
            frames.push(fs);
            if done {
                break;
            }
        }
        let rgba = tg.read_color(&gpu, &mut graph);
        for e in gpu.take_errors() {
            eprintln!("wgpu error: {e}");
        }
        let suffix = if debug { "-levels" } else { "" };
        let ppm = out.join(format!("{}{suffix}.ppm", v.name));
        let mut f = std::fs::File::create(&ppm).unwrap();
        write!(f, "P6\n{width} {height}\n255\n").unwrap();
        let rgb: Vec<u8> = rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        f.write_all(&rgb).unwrap();
        let last = frames.last().unwrap();
        let levels: Vec<(usize, u32)> = st.per_level.iter().enumerate().filter(|(_, n)| **n > 0).map(|(l, n)| (l, *n)).collect();
        let mut page_levels = std::collections::BTreeMap::new();
        for s in &sel {
            *page_levels.entry(s.page.level).or_insert(0u32) += 1;
        }
        let q = cam.rot;
        let side = serde_json::json!({
            "view": v.name, "width": width, "height": height, "target_px": target_px,
            "camera": {"eye_ecef": [cam.pos.x, cam.pos.y, cam.pos.z], "rot_xyzw": [q.x, q.y, q.z, q.w],
                        "fov_y_rad": cam.fov_y, "near": cam.near, "eye": v.eye, "target": v.target},
            "sun_ecef": [look.sun.x, look.sun.y, look.sun.z], "haze_sigma0": look.haze_sigma0, "sun_intensity": look.sun_intensity, "ambient": look.ambient, "sky": look.sky,
            "clusters": sel.len(), "triangles": last.triangles, "select_ms": select_ms,
            "visited": st.visited, "culled_frustum": st.culled_frustum, "culled_horizon": st.culled_horizon,
            "cluster_levels": levels, "page_levels": page_levels,
            "generated_first_frame": frames[0].generated, "frames": frames.len(),
        });
        std::fs::write(out.join(format!("{}{suffix}.json", v.name)), serde_json::to_string_pretty(&side).unwrap()).unwrap();
        eprintln!("{}: {} clusters, select {:.0} ms, levels {:?}, pages {:?} -> {}", v.name, sel.len(), select_ms, levels, page_levels, ppm.display());
    }
}
