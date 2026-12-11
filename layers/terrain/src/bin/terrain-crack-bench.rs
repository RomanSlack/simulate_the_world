//! terrain-0004: cracks and pops on the GPU-driven path (`terrain/crack_px_max`,
//! `terrain/pop_px_p99`).
//!
//! `terrain-crack-bench --path NAME [--from F] [--to F] [--every K] [--warm N]
//!                      [--width W] [--height H] [--no-morph] [--json OUT] [--dump F]...`
//!
//! Paths: `s1` (S1's path at Twin Peaks, `view::path`), `face-edge` (`terrain-face-edge`,
//! `view::face_edge_path`), and the Dive paths in `bench/paths` by name
//! (`dive-orbit-to-summit`, `dive-orbit-to-valley`, `stress-1000mph-100m`; cameras kept
//! at least 1 m above the rendered ground, near plane from the height above it).
//!
//! Every frame of [from, to) runs in order as a real frame (selection, residency,
//! generation, draw), after `warm` frames at the first camera. At every K-th frame:
//! - **Cracks.** The background is pure magenta. The frame is drawn three times with
//!   the same clusters: with skirts (the shipped configuration), without skirts, and
//!   with skirts 50 x deeper (the reference: covers every crack). A crack pixel is
//!   background in a render but covered in the reference, on a ray that hits the
//!   occluder sphere (seen from orbit the 50 x skirts stick out above the limb).
//! - **Pops.** Before the frame, the previous frame's clusters and morph factors are
//!   drawn from this frame's camera (depth A); then the frame itself (depth B and
//!   normals). Per pixel covered in both: the surface moved along the ray by
//!   dr = |r_A - r_B|, which on screen is dr |n.v| sqrt(1 - (n.v)^2) / r_B px per radian
//!   (a surface displaced by dn along its normal n moves by dn sin(angle) / r).
//!   Camera motion is not in it: both draws use the same projection.
//!   `pop_px_p99` is over every pixel covered in both draws; `moved_pop_px_*` over the
//!   pixels that moved by more than 0.01 px. A depth change above 2 % is not a pop
//!   but a visibility change: a silhouette that moved (counted as `silhouette_px` when
//!   a pixel within 1 px of the current frame has the old depth), or clusters the
//!   previous frame culled outside its own frustum (`jump_px`, at the image border).
//! - `--converge`: the previous and the current frame are each repeated until no
//!   cluster or page request and no fallback is left, so pops from residency (a parent
//!   drawn for missing children, clusters regenerated from a finer page) are excluded
//!   and only level changes remain.
//!
//! Blocks on the GPU at every K-th frame (readbacks), so residency feedback arrives
//! sooner than in a real frame loop: a correctness run, not a timing run.

use std::io::Write;
use std::path::PathBuf;

use glam::{DVec3, UVec2};
use stw_core_coords::{CameraState, near_plane};
use stw_planet_shape::ecef_to_geodetic;
use stw_render_core::{FrameGraph, GpuContext, ResourceId};
use stw_terrain::gpu::{Budget, COLOR, DEPTH, Look, TerrainGpu};
use stw_terrain::view::{by_name, camera, camera_heading, face_edge_path, path};
use stw_terrain::select::OCCLUDER_R;
use stw_terrain::{SelectParams, Terrain};

const MAGENTA: [u8; 3] = [255, 0, 255];
const REF_SKIRT: f32 = 50.0;

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() as f64 - 1.0) * p).round() as usize]
}

/// Reads a 4-byte-per-texel target (RGBA8 colour or Depth32Float) as rows of `w` texels.
fn read_target(gpu: &GpuContext, graph: &mut FrameGraph, id: ResourceId, w: u32, h: u32, depth: bool) -> Vec<u8> {
    graph.finish(gpu);
    let row = (w * 4).div_ceil(256) * 256;
    let dst = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("crack-bench.readback"),
        size: row as u64 * h as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    let mut src = graph.resources().texture(id).as_image_copy();
    if depth {
        src.aspect = wgpu::TextureAspect::DepthOnly;
    }
    enc.copy_texture_to_buffer(
        src,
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

fn background(rgba: &[u8]) -> Vec<bool> {
    rgba.chunks(4).map(|p| p[..3] == MAGENTA).collect()
}

fn depths(raw: &[u8]) -> Vec<f32> {
    bytemuck::cast_slice::<u8, f32>(raw).to_vec()
}

fn srgb_to_linear(c: u8) -> f64 {
    let c = c as f64 / 255.0;
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

fn write_ppm(path: &PathBuf, rgba: &[u8], w: u32, h: u32) {
    let mut f = std::fs::File::create(path).unwrap();
    write!(f, "P6\n{w} {h}\n255\n").unwrap();
    let rgb: Vec<u8> = rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    f.write_all(&rgb).unwrap();
}

/// Cameras of a named path at w x h.
fn cameras(t: &Terrain, name: &str, w: u32, h: u32) -> Vec<CameraState> {
    match name {
        "s1" => path(t)
            .iter()
            .map(|p| {
                let agl = p.alt - t.height_at(p.lat, p.lon, 32).0;
                camera(p, agl.max(0.5), w, h)
            })
            .collect(),
        "face-edge" => face_edge_path(t)
            .iter()
            .map(|p| {
                let agl = p.alt - t.height_at(p.lat, p.lon, 32).0;
                camera_heading(p, 0.0, agl.max(0.5), w, h)
            })
            .collect(),
        _ => {
            let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../bench/paths");
            let text = std::fs::read_to_string(root.join(format!("{name}.path.toml"))).unwrap_or_else(|e| panic!("path {name}: {e}"));
            let pf = stw_flight_camera::PathFile::parse(&text).expect("stw.path/1");
            (0..pf.frame_count())
                .map(|n| {
                    let cs = stw_flight_camera::evaluate_path(&pf, n);
                    // keep the camera above the rendered ground; near plane from that height
                    let (lat, lon, h_e) = ecef_to_geodetic(cs.position);
                    let (lat, lon) = (lat.to_degrees(), lon.to_degrees());
                    let ground = if h_e < 100_000.0 { t.height_at(lat, lon, 32).0 } else { -1e9 };
                    let mut pos = cs.position;
                    if h_e < ground + 1.0 {
                        pos += cs.position.normalize() * (ground + 1.0 - h_e);
                    }
                    let agl = (h_e.max(ground + 1.0) - ground).min(1e7);
                    CameraState { pos, rot: cs.orientation, fov_y: cs.fov_y_rad as f64, viewport: UVec2::new(w, h), near: near_plane(agl), cell: [0; 3], in_cell: DVec3::ZERO }
                })
                .collect()
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let name = arg("--path").unwrap_or_else(|| "s1".into());
    let w: u32 = arg("--width").and_then(|s| s.parse().ok()).unwrap_or(1920);
    let h: u32 = arg("--height").and_then(|s| s.parse().ok()).unwrap_or(1080);
    let every: usize = arg("--every").and_then(|s| s.parse().ok()).unwrap_or(10);
    let warm: usize = arg("--warm").and_then(|s| s.parse().ok()).unwrap_or(30);
    let morph = !args.iter().any(|a| a == "--no-morph");
    let converge = args.iter().any(|a| a == "--converge");
    let dumps: Vec<usize> = args.windows(2).filter(|x| x[0] == "--dump").filter_map(|x| x[1].parse().ok()).collect();
    let out_dir = PathBuf::from(arg("--out").unwrap_or_else(|| "out/terrain-0004".into()));
    std::fs::create_dir_all(&out_dir).unwrap();

    let t = Terrain::open_default().expect("pages");
    let cams = cameras(&t, &name, w, h);
    let from: usize = arg("--from").and_then(|s| s.parse().ok()).unwrap_or(0);
    let to: usize = arg("--to").and_then(|s| s.parse().ok()).unwrap_or(cams.len()).min(cams.len());
    let gpu = GpuContext::headless().expect("gpu");
    let mut graph = FrameGraph::new(&gpu, 12);
    let mut look: Look = by_name("twin-peaks-5km").unwrap().look();
    look.clear = [1.0, 0.0, 1.0];
    let mut tg = TerrainGpu::new_gpu_driven(&gpu, &mut graph, w, h, 16_384, 131_072, look.clear);
    tg.pin_coarse(&gpu, &graph, &t.store, 9);
    tg.morph = morph;
    let params = SelectParams::default();
    let bud = Budget::default();

    let frame = |tg: &mut TerrainGpu, graph: &mut FrameGraph, cam: &CameraState| -> serde_json::Value {
        let gf = tg.prepare_gpu(&gpu, graph, &t, cam, &look, bud, &params);
        graph.run_frame(&gpu).expect("frame");
        tg.end_frame();
        gf.counters.iter().max_by_key(|c| c.frame).map_or(serde_json::Value::Null, |c| {
            serde_json::json!({"drawn": c.drawn, "fallback": c.fallback, "stale": c.stale, "missing": c.missing, "requests": c.requests,
                "page_requests": c.page_requests, "overflow": c.overflow, "capped": c.capped, "cap": c.cap, "unreachable": c.unreachable})
        })
    };
    // repeats a camera until no request and no fallback is left (at most 40 frames)
    let settle = |tg: &mut TerrainGpu, graph: &mut FrameGraph, cam: &CameraState| {
        for _ in 0..40 {
            frame(tg, graph, cam);
            let c = tg.read_selection(&gpu, graph).2;
            // requests, fallback, page requests, stale clusters
            if c[32] == 0 && c[35] == 0 && c[38] == 0 && c[39] == 0 {
                break;
            }
        }
    };
    for _ in 0..warm {
        frame(&mut tg, &mut graph, &cams[from]);
    }
    let mut rows = Vec::new();
    let (mut crack_on_max, mut crack_off_max, mut crack_off_sum) = (0usize, 0usize, 0usize);
    let mut frames_with_off_cracks = 0usize;
    let mut pops_all: Vec<f64> = Vec::new();
    for fi in from..to {
        let measure = (fi - from) % every == every - 1 || dumps.contains(&fi);
        if !measure || fi == from {
            frame(&mut tg, &mut graph, &cams[fi]);
            continue;
        }
        let cam = cams[fi];
        let prev = cams[fi - 1];
        if converge {
            settle(&mut tg, &mut graph, &prev);
        }
        // pops: the previous frame's clusters from this camera
        tg.redraw(&gpu, &graph, &cam, &prev, &look);
        graph.run_frame(&gpu).expect("frame");
        let da = depths(&read_target(&gpu, &mut graph, DEPTH, w, h, true));
        // the frame itself (shipped configuration: skirts)
        let last_fb = frame(&mut tg, &mut graph, &cam);
        if converge {
            settle(&mut tg, &mut graph, &cam);
        }
        let col_on = read_target(&gpu, &mut graph, COLOR, w, h, false);
        let db = depths(&read_target(&gpu, &mut graph, DEPTH, w, h, true));
        tg.show_normals = true;
        tg.redraw(&gpu, &graph, &cam, &cam, &look);
        graph.run_frame(&gpu).expect("frame");
        let nrm = read_target(&gpu, &mut graph, COLOR, w, h, false);
        tg.show_normals = false;
        tg.skirt_scale = 0.0;
        tg.redraw(&gpu, &graph, &cam, &cam, &look);
        graph.run_frame(&gpu).expect("frame");
        let col_off = read_target(&gpu, &mut graph, COLOR, w, h, false);
        tg.skirt_scale = REF_SKIRT;
        tg.redraw(&gpu, &graph, &cam, &cam, &look);
        graph.run_frame(&gpu).expect("frame");
        let col_ref = read_target(&gpu, &mut graph, COLOR, w, h, false);
        tg.skirt_scale = 1.0;
        tg.redraw(&gpu, &graph, &cam, &cam, &look);

        let (bg_on, bg_off, mut bg_ref) = (background(&col_on), background(&col_off), background(&col_ref));
        // only rays that hit the occluder sphere (polar radius - 11 km) can show a crack:
        // the reference's 50x skirts stick out above the limb seen from orbit
        {
            let tan = (cam.fov_y * 0.5).tan();
            let aspect = w as f64 / h as f64;
            let r2 = OCCLUDER_R * OCCLUDER_R;
            for y in 0..h as usize {
                for x in 0..w as usize {
                    let dir = DVec3::new((2.0 * (x as f64 + 0.5) / w as f64 - 1.0) * tan * aspect, (1.0 - 2.0 * (y as f64 + 0.5) / h as f64) * tan, -1.0);
                    let v = cam.rot * dir.normalize();
                    let b = cam.pos.dot(v);
                    let disc = b * b - (cam.pos.length_squared() - r2);
                    if disc < 0.0 || -b + disc.sqrt() < 0.0 {
                        bg_ref[y * w as usize + x] = true;
                    }
                }
            }
        }
        let crack_on = bg_on.iter().zip(&bg_ref).filter(|(a, r)| **a && !**r).count();
        let crack_off = bg_off.iter().zip(&bg_ref).filter(|(a, r)| **a && !**r).count();
        crack_on_max = crack_on_max.max(crack_on);
        crack_off_max = crack_off_max.max(crack_off);
        crack_off_sum += crack_off;
        frames_with_off_cracks += (crack_off > 0) as usize;

        // pops
        let tan = (cam.fov_y * 0.5).tan();
        let aspect = w as f64 / h as f64;
        let mut pmap = vec![f64::NAN; (w * h) as usize];
        let mut coverage_changed = 0usize;
        let (mut silhouette, mut jump) = (0usize, 0usize);
        for y in 0..h as usize {
            for x in 0..w as usize {
                let k = y * w as usize + x;
                let (za, zb) = (da[k] as f64, db[k] as f64);
                if (za > 0.0) != (zb > 0.0) {
                    coverage_changed += 1;
                    continue;
                }
                if za <= 0.0 {
                    continue;
                }
                if za == zb {
                    pmap[k] = 0.0;
                    continue;
                }
                let dir = DVec3::new((2.0 * (x as f64 + 0.5) / w as f64 - 1.0) * tan * aspect, (1.0 - 2.0 * (y as f64 + 0.5) / h as f64) * tan, -1.0);
                let len = dir.length();
                let (ra, rb) = (cam.near / za * len, cam.near / zb * len);
                if (ra - rb).abs() > 0.02 * ra.min(rb) {
                    let near_match = (y.saturating_sub(1)..(y + 2).min(h as usize))
                        .any(|y2| (x.saturating_sub(1)..(x + 2).min(w as usize)).any(|x2| ((db[y2 * w as usize + x2] as f64) - za).abs() <= 0.02 * za));
                    if near_match {
                        silhouette += 1;
                    } else {
                        jump += 1;
                    }
                    continue;
                }
                let v = cam.rot * (dir / len);
                let n = DVec3::new(srgb_to_linear(nrm[4 * k]), srgb_to_linear(nrm[4 * k + 1]), srgb_to_linear(nrm[4 * k + 2])) * 2.0 - DVec3::ONE;
                let nv = (n.normalize_or_zero().dot(v)).abs().min(1.0);
                pmap[k] = (ra - rb).abs() * nv * (1.0 - nv * nv).sqrt() / rb * cam.px_per_rad();
            }
        }
        let mut pop: Vec<f64> = pmap.iter().copied().filter(|p| !p.is_nan()).collect();
        let mut moved: Vec<f64> = pop.iter().copied().filter(|p| *p > 0.01).collect();
        let over_half = pop.iter().filter(|p| **p > 0.5).count();
        pops_all.extend_from_slice(&pop);
        let (p50, p99, pmax) = (pct(&mut pop, 0.5), pct(&mut pop, 0.99), pct(&mut pop, 1.0));
        let (n_moved, m99) = (moved.len(), pct(&mut moved, 0.99));
        let covered = db.iter().filter(|z| **z > 0.0).count();
        if dumps.contains(&fi) || (crack_on > 0 && rows.iter().filter(|r: &&serde_json::Value| r["crack_px_skirts"].as_u64().unwrap_or(0) > 0).count() < 3) {
            let tag = format!("{}{}", if morph { "morph" } else { "nomorph" }, if converge { "-conv" } else { "" });
            write_ppm(&out_dir.join(format!("{name}-{fi}-{tag}-skirts.ppm")), &col_on, w, h);
            write_ppm(&out_dir.join(format!("{name}-{fi}-{tag}-noskirts.ppm")), &col_off, w, h);
            // crack mask: white where background shows only without skirts, red with skirts
            let mask: Vec<u8> = (0..(w * h) as usize)
                .flat_map(|k| {
                    if bg_on[k] && !bg_ref[k] {
                        [255, 0, 0, 255]
                    } else if bg_off[k] && !bg_ref[k] {
                        [255, 255, 255, 255]
                    } else {
                        let c = &col_on[4 * k..4 * k + 3];
                        [c[0] / 3, c[1] / 3, c[2] / 3, 255]
                    }
                })
                .collect();
            write_ppm(&out_dir.join(format!("{name}-{fi}-{tag}-cracks.ppm")), &mask, w, h);
            // pop map: red from 0.05 px (dark) to 0.5 px and above (full); yellow above 2 px
            let mut pm = vec![0u8; (w * h * 4) as usize];
            for k in 0..(w * h) as usize {
                let c = &col_on[4 * k..4 * k + 3];
                pm[4 * k..4 * k + 4].copy_from_slice(&[c[0] / 3, c[1] / 3, c[2] / 3, 255]);
                let p = pmap[k];
                if p > 2.0 {
                    pm[4 * k..4 * k + 3].copy_from_slice(&[255, 255, 0]);
                } else if p > 0.05 {
                    pm[4 * k] = (90.0 + 165.0 * ((p - 0.05) / 0.45).min(1.0)) as u8;
                }
            }
            write_ppm(&out_dir.join(format!("{name}-{fi}-{tag}-popmap.ppm")), &pm, w, h);
        }
        let row = serde_json::json!({
            "frame": fi, "crack_px_skirts": crack_on, "crack_px_no_skirts": crack_off,
            "covered_px": covered, "pop_px_p50": p50, "pop_px_p99": p99, "pop_px_max": pmax, "moved_px": n_moved, "moved_pop_px_p99": m99,
            "pop_px_over_0_5": over_half, "coverage_changed_px": coverage_changed, "silhouette_px": silhouette, "jump_px": jump,
            "sel": last_fb,
            "eye_alt_m": ecef_to_geodetic(cam.pos).2,
        });
        eprintln!("{row}");
        rows.push(row);
    }
    for e in gpu.take_errors() {
        eprintln!("wgpu error: {e}");
    }
    let n_px = pops_all.len();
    let over = pops_all.iter().filter(|p| **p > 0.5).count();
    let mut moved_all: Vec<f64> = pops_all.iter().copied().filter(|p| *p > 0.01).collect();
    let res = serde_json::json!({
        "bench": "terrain-crack-bench", "path": name, "from": from, "to": to, "every": every, "resolution": [w, h], "morph": morph, "converge": converge,
        "gpu": gpu.adapter_info.name, "measured_frames": rows.len(),
        "crack_px_max_skirts": crack_on_max, "crack_px_max_no_skirts": crack_off_max,
        "crack_px_mean_no_skirts": crack_off_sum as f64 / rows.len().max(1) as f64, "frames_with_cracks_no_skirts": frames_with_off_cracks,
        "pop_covered_px_total": n_px, "pop_px_over_0_5_total": over, "pop_px_over_0_5_fraction": over as f64 / n_px.max(1) as f64,
        "pop_px_p50": pct(&mut pops_all, 0.5), "pop_px_p99": pct(&mut pops_all, 0.99), "pop_px_p999": pct(&mut pops_all, 0.999), "pop_px_max": pct(&mut pops_all, 1.0),
        "moved_px_total": moved_all.len(), "moved_pop_px_p50": pct(&mut moved_all, 0.5), "moved_pop_px_p99": pct(&mut moved_all, 0.99),
        "rows": rows,
    });
    let text = serde_json::to_string_pretty(&res).unwrap();
    if let Some(p) = arg("--json") {
        std::fs::write(p, &text).unwrap();
    }
    let short: serde_json::Map<String, serde_json::Value> = res.as_object().unwrap().iter().filter(|(k, _)| *k != "rows").map(|(k, v)| (k.clone(), v.clone())).collect();
    println!("{}", serde_json::to_string_pretty(&short).unwrap());
}
