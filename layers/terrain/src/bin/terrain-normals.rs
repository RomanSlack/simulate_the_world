//! terrain-0026: per-pixel shading normals of the GPU-driven path at one view.
//!
//! `terrain-normals --eye LAT,LON,AGL --target LAT,LON,AGL [--fov DEG] [--width W]
//!                  [--height H] [--out FILE]`
//!
//! Heights are above the rendered ground. Frames at the view repeat until 8 frames in a row
//! report no cluster or page request, fallback or stale cluster (at most 200), then the frame is redrawn showing
//! normals. Writes `FILE` (f32 x 3 per pixel: ECEF unit normal, 0 for sky, rows top
//! down) and `FILE.json` (size, eye, ENU basis at the target, settle frames).
//! `STW_TERRAIN_FINE_NORMALS=0` gives the vertex normals for an A/B.

use std::io::Write;
use std::path::PathBuf;

use stw_planet_shape::normal_from_geodetic;
use stw_render_core::{FrameGraph, GpuContext, ResourceId};
use stw_terrain::gpu::{Budget, COLOR, Look, TerrainGpu};
use stw_terrain::view::{View, by_name};
use stw_terrain::{SelectParams, Terrain};

fn read_target(gpu: &GpuContext, graph: &mut FrameGraph, id: ResourceId, w: u32, h: u32) -> Vec<u8> {
    graph.finish(gpu);
    let row = (w * 4).div_ceil(256) * 256;
    let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("terrain-normals.readback"),
        size: row as u64 * h as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        graph.resources().texture(id).as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &dst, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    gpu.queue.submit([enc.finish()]);
    dst.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let data = dst.slice(..).get_mapped_range().expect("mapped");
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h as usize {
        out.extend_from_slice(&data[y * row as usize..y * row as usize + w as usize * 4]);
    }
    drop(data);
    dst.unmap();
    out
}

fn srgb_to_linear(c: u8) -> f64 {
    let c = c as f64 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn triple(s: &str) -> (f64, f64, f64) {
    let v: Vec<f64> = s.split(',').map(|x| x.trim().parse().expect("LAT,LON,AGL")).collect();
    (v[0], v[1], v[2])
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let eye = triple(&arg("--eye").expect("--eye LAT,LON,AGL"));
    let target = triple(&arg("--target").expect("--target LAT,LON,AGL"));
    let w: u32 = arg("--width").and_then(|s| s.parse().ok()).unwrap_or(1920);
    let h: u32 = arg("--height").and_then(|s| s.parse().ok()).unwrap_or(1080);
    let fov: f64 = arg("--fov").and_then(|s| s.parse().ok()).unwrap_or(40.0);
    let out = PathBuf::from(arg("--out").unwrap_or_else(|| "out/terrain-0026/normals.f32".into()));
    if let Some(d) = out.parent() {
        std::fs::create_dir_all(d).unwrap();
    }

    let t = Terrain::open_default().expect("pages");
    let base = by_name("twin-peaks-5km").unwrap();
    let view = View { name: "terrain-normals", eye, target, fov_deg: fov, agl: true, ..base };
    let cam = view.camera(&t, w, h);
    let mut look: Look = view.look();
    look.clear = [0.0, 0.0, 0.0];
    let gpu = GpuContext::headless().expect("gpu");
    let mut graph = FrameGraph::new(&gpu, 12);
    let mut tg = TerrainGpu::new_gpu_driven(&gpu, &mut graph, w, h, 16_384, 131_072, look.clear);
    tg.pin_coarse(&gpu, &graph, &t.store, 9);
    let params = SelectParams::default();
    let bud = Budget::default();
    let mut frames = 0;
    let mut quiet = 0;
    let mut tiles = 0;
    let mut drawn = 0;
    let mut short = 0;
    for _ in 0..200 {
        let gf = tg.prepare_gpu(&gpu, &graph, &t, &cam, &look, bud, &params);
        tiles = gf.tiles_used;
        short += gf.tiles_short;
        graph.run_frame(&gpu).expect("frame");
        tg.end_frame();
        frames += 1;
        // settled once the newest counters show no requests and no fallback for 8 frames
        if let Some(c) = gf.counters.iter().max_by_key(|c| c.frame) {
            drawn = c.drawn;
            let busy = c.requests + c.page_requests + c.fallback + c.stale > 0;
            quiet = if busy { 0 } else { quiet + 1 };
        }
        if quiet >= 8 {
            break;
        }
    }
    tg.show_normals = true;
    tg.redraw(&gpu, &graph, &cam, &cam, &look);
    graph.run_frame(&gpu).expect("frame");
    let rgba = read_target(&gpu, &mut graph, COLOR, w, h);
    let mut n = Vec::with_capacity((w * h * 3) as usize);
    for p in rgba.chunks_exact(4) {
        if p[0] == 0 && p[1] == 0 && p[2] == 0 {
            n.extend_from_slice(&[0f32; 3]);
            continue;
        }
        let v = glam::DVec3::new(srgb_to_linear(p[0]), srgb_to_linear(p[1]), srgb_to_linear(p[2])) * 2.0 - 1.0;
        let v = v.normalize_or_zero();
        n.extend_from_slice(&[v.x as f32, v.y as f32, v.z as f32]);
    }
    std::fs::File::create(&out).unwrap().write_all(bytemuck::cast_slice(&n)).unwrap();
    let up = normal_from_geodetic(target.0.to_radians(), target.1.to_radians());
    let east = glam::DVec3::Z.cross(up).normalize();
    let north = up.cross(east);
    let meta = serde_json::json!({"width": w, "height": h, "fov_deg": fov, "eye": [eye.0, eye.1, eye.2], "target": [target.0, target.1, target.2],
        "enu": [east.to_array(), north.to_array(), up.to_array()], "settle_frames": frames,
        "fine": !std::env::var("STW_TERRAIN_FINE_NORMALS").is_ok_and(|v| v == "0")});
    std::fs::write(out.with_extension("json"), serde_json::to_string(&meta).unwrap()).unwrap();
    eprintln!("terrain-normals: {} x {} after {frames} frames, {tiles} normal tiles ({short} short), {drawn} drawn -> {}", w, h, out.display());
}
