//! `coords-lateral-447` in **GPU-driven mode** (`core-coords-0004`): the GPU
//! selects terrain clusters itself and places their vertices from integer key
//! differences relative to the camera cell; no CPU-computed per-node offset
//! exists anywhere.
//!
//! Per frame the CPU uploads only the camera: `CameraGpu` (with `cell`,
//! `in_cell`, `cell_basis` filled) and `planet-shape`'s `CameraFacesGpu` (one
//! camera anchor per cube face, see `planet-shape/src/camera.rs`). The compute
//! shader `shaders/cell_path_probe.slang` walks the quadtree from the 384
//! level-3 nodes (S1's split rule, frustum and horizon culling, distances
//! from `camera_rel`), then writes the clip position of every vertex of every
//! leaf cluster. The CPU reads back the selected keys and clip positions and
//! scores them against f64 truth (absolute f64 ECEF of each finest vertex
//! minus the camera, an independent computation from the f32 algebra).
//!
//! Modes:
//! - default: the `coords-lateral-447` flight (60 s at 447 m/s, 100 m above
//!   the ellipsoid, due north along 112.52 W across the cube face 4 / face 2
//!   edge at second 30, pitch -15 degrees), camera cell level
//!   `CAMERA_CELL_LEVEL`. Reports the worst vertex error and the worst seam
//!   between the same vertex placed from two faces' anchors.
//! - `--lc-sweep`: static cameras at three places (Salt Lake Valley; 2 m from
//!   the face 4 / face 2 edge; 3 m from the face 2 / 3 / 4 cube corner), at
//!   heights 1,000 m to 0.1 m, for camera cell levels 16 to 31. This is the
//!   measurement behind the choice of Lc.
//!
//! Usage: cargo run --release -p stw-core-coords --example coords-cell-path
//!        [-- --quick] [--every N] [--lc N] [--lc-sweep] [--dump-at FRAME]
//! (run through `tools/gpu-lock --shared`; correctness only, no timings)
//! Output: out/coords-cell-path/{frames.jsonl,summary.json,lc_sweep.json},
//! one scorecard line appended to out/scorecards.jsonl (repo root).

use glam::{DVec3, UVec2, Vec4};
use rustc_hash::FxHashMap;
use std::io::Write;
use std::path::PathBuf;
use stw_core_coords::gpu::{headless_device, load_spirv};
use stw_core_coords::precision::check;
use stw_core_coords::{CameraGpu, CameraState, near_plane, view_proj_rte_f64};
use stw_planet_shape::camera::{CAMERA_CELL_LEVEL, CameraCell, CameraFacesGpu};
use stw_planet_shape::cube::{face_of, finest_to_normal};
use stw_planet_shape::{WGS84, enu_basis, normal_from_geodetic};
use wgpu::util::DeviceExt;

const W: u32 = 1920;
const H: u32 = 1080;
const SPEED: f64 = 447.0;
const ALTITUDE: f64 = 100.0;
const DURATION: f64 = 60.0;
const DT: f64 = 0.01;
const LON_DEG: f64 = -112.52;
const PITCH_DEG: f64 = -15.0;
const SPLIT_PX: f32 = 4.0;
const MAX_LEVEL: u32 = 29;
const ROOT_LEVEL: u8 = 3;
const CAP_NODES: u32 = 1 << 19;
const CAP_LEAVES: u32 = 1 << 16;
const SPV: &[u8] = include_bytes!("../shaders/gen/cell_path_probe.spv");

/// Matches `SelectParams` in `shaders/cell_path_probe.slang` (112 bytes).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct SelectParams {
    planes: [[f32; 4]; 5],
    horizon_m: f32,
    split_px: f32,
    px_per_rad: f32,
    near_m: f32,
    max_level: u32,
    cap_nodes: u32,
    cap_leaves: u32,
    h_rel: f32,
}

struct Probe {
    device: wgpu::Device,
    queue: wgpu::Queue,
    select: wgpu::ComputePipeline,
    verts: wgpu::ComputePipeline,
    bgl: wgpu::BindGroupLayout,
    nodes: [wgpu::Buffer; 2],
    leaves: wgpu::Buffer,
    clips: wgpu::Buffer,
    adapter: String,
    driver: String,
}

/// One GPU frame's output.
struct Frame {
    /// (face, level, i, j) of each leaf cluster.
    leaves: Vec<(u8, u8, u32, u32)>,
    /// 81 clip positions per leaf.
    clips: Vec<Vec4>,
}

impl Probe {
    fn new() -> Result<Self, String> {
        let (device, queue, adapter, driver) = headless_device()?;
        let module = load_spirv(&device, "cell_path_probe.slang", SPV);
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let rw = wgpu::BufferBindingType::Storage { read_only: false };
        let uni = wgpu::BufferBindingType::Uniform;
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cell path bgl"),
            entries: &[
                entry(0, uni),
                entry(1, uni),
                entry(2, uni),
                entry(3, rw),
                entry(4, rw),
                entry(5, rw),
                entry(6, rw),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("cell path layout"),
            bind_group_layouts: &[Some(&bgl)],
            ..Default::default()
        });
        let pipe = |name: &str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(name),
                layout: Some(&layout),
                module: &module,
                entry_point: Some(name),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let (select, verts) = (pipe("cs_select"), pipe("cs_vertices"));
        let storage = |label, words: u64| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: words * 4,
                usage: wgpu::BufferUsages::STORAGE
                    | wgpu::BufferUsages::COPY_DST
                    | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            })
        };
        let nodes = [
            storage("nodes a", 4 + 4 * CAP_NODES as u64),
            storage("nodes b", 4 + 4 * CAP_NODES as u64),
        ];
        let leaves = storage("leaves", 4 + 4 * CAP_LEAVES as u64);
        let clips = storage("clips", CAP_LEAVES as u64 * 81 * 4);
        Ok(Probe {
            device,
            queue,
            select,
            verts,
            bgl,
            nodes,
            leaves,
            clips,
            adapter,
            driver,
        })
    }

    fn read(&self, src: &wgpu::Buffer, bytes: u64) -> Vec<u8> {
        let d = &self.device;
        let rb = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = d.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(src, 0, &rb, 0, bytes);
        self.queue.submit([enc.finish()]);
        rb.slice(..)
            .map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        d.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        })
        .expect("poll");
        let v = rb.slice(..).get_mapped_range().expect("mapped").to_vec();
        rb.unmap();
        v
    }

    fn run(&self, cam: &CameraGpu, faces: &CameraFacesGpu, params: &SelectParams) -> Frame {
        let d = &self.device;
        let uni = |data: &[u8], label| {
            d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents: data,
                usage: wgpu::BufferUsages::UNIFORM,
            })
        };
        let cam_b = uni(bytemuck::bytes_of(cam), "camera");
        let faces_b = uni(bytemuck::bytes_of(faces), "faces");
        let par_b = uni(bytemuck::bytes_of(params), "params");
        // Roots: the 6 x 64 level-3 nodes (camera independent).
        let mut roots = vec![0u32; 4];
        for f in 0..6u32 {
            for j in 0..8u32 {
                for i in 0..8u32 {
                    roots.extend_from_slice(&[f << 8 | ROOT_LEVEL as u32, i, j, 0]);
                }
            }
        }
        roots[0] = 6 * 64;
        self.queue
            .write_buffer(&self.nodes[0], 0, bytemuck::cast_slice(&roots));
        self.queue.write_buffer(&self.leaves, 0, &[0u8; 16]);
        fn e(binding: u32, buf: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
            wgpu::BindGroupEntry {
                binding,
                resource: buf.as_entire_binding(),
            }
        }
        let bg = |a: usize, b: usize| {
            d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("cell path bg"),
                layout: &self.bgl,
                entries: &[
                    e(0, &cam_b),
                    e(1, &faces_b),
                    e(2, &par_b),
                    e(3, &self.nodes[a]),
                    e(4, &self.nodes[b]),
                    e(5, &self.leaves),
                    e(6, &self.clips),
                ],
            })
        };
        let bgs = [bg(0, 1), bg(1, 0)];
        let mut enc = d.create_command_encoder(&Default::default());
        for pass in 0..(MAX_LEVEL + 1 - ROOT_LEVEL as u32) as usize {
            let out = &self.nodes[(pass + 1) % 2];
            enc.clear_buffer(out, 0, Some(16));
            let mut cp = enc.begin_compute_pass(&Default::default());
            cp.set_pipeline(&self.select);
            cp.set_bind_group(0, &bgs[pass % 2], &[]);
            cp.dispatch_workgroups(CAP_NODES / 64, 1, 1);
        }
        {
            let mut cp = enc.begin_compute_pass(&Default::default());
            cp.set_pipeline(&self.verts);
            cp.set_bind_group(0, &bgs[0], &[]);
            cp.dispatch_workgroups(CAP_LEAVES / 64, 1, 1);
        }
        self.queue.submit([enc.finish()]);
        let lw = self.read(&self.leaves, (4 + 4 * CAP_LEAVES as u64) * 4);
        let lw: &[u32] = bytemuck::cast_slice(&lw);
        assert_eq!(lw[2], 0, "node or leaf buffer overflow");
        let n = lw[0].min(CAP_LEAVES) as usize;
        assert!(lw[0] <= CAP_LEAVES, "leaf overflow: {}", lw[0]);
        let leaves = (0..n)
            .map(|k| {
                let o = 4 + 4 * k;
                ((lw[o] >> 8) as u8, (lw[o] & 255) as u8, lw[o + 1], lw[o + 2])
            })
            .collect();
        let cw = self.read(&self.clips, (n as u64 * 81 * 16).max(16));
        let clips: Vec<Vec4> = bytemuck::cast_slice::<u8, [f32; 4]>(&cw)[..n * 81]
            .iter()
            .map(|c| Vec4::from_array(*c))
            .collect();
        Frame { leaves, clips }
    }
}

/// Frustum planes through the camera (inward unit normals, ECEF axes, offset).
fn frustum(cam: &CameraState) -> [(DVec3, f64); 5] {
    let r = cam.rot;
    let (right, up, fwd) = (r * DVec3::X, r * DVec3::Y, -(r * DVec3::Z));
    let ty = (cam.fov_y * 0.5).tan();
    let tx = ty * cam.aspect();
    [
        (up.cross(fwd + right * tx).normalize(), 0.0),
        ((fwd - right * tx).cross(up).normalize(), 0.0),
        ((fwd + up * ty).cross(right).normalize(), 0.0),
        (right.cross(fwd - up * ty).normalize(), 0.0),
        (fwd, cam.near),
    ]
}

/// Builds the GPU inputs for a camera; fills `cam.cell`, `cam.in_cell`.
fn gpu_inputs(
    cam: &mut CameraState,
    lc: u8,
    height: f64,
    frame: u32,
) -> (CameraCell, CameraGpu, CameraFacesGpu, SelectParams) {
    let cc = CameraCell::new(cam.pos, lc, 0.0);
    cc.apply(cam);
    let cg = CameraGpu::new(cam, cc.basis, 0.0, frame);
    let bt = cc.basis.transpose();
    let planes = frustum(cam).map(|(n, d)| {
        let n = (bt * n).as_vec3();
        [n.x, n.y, n.z, d as f32]
    });
    let params = SelectParams {
        planes,
        horizon_m: ((2.0 * WGS84.a * height).sqrt() + 1_000.0) as f32,
        split_px: SPLIT_PX,
        px_per_rad: cam.px_per_rad() as f32,
        near_m: cam.near as f32,
        max_level: MAX_LEVEL,
        cap_nodes: CAP_NODES,
        cap_leaves: CAP_LEAVES,
        h_rel: 0.0,
    };
    (cc, cg, cc.gpu(), params)
}

/// Scores one frame: worst vertex error against f64 truth, and the worst
/// screen distance between the same vertex placed from two different faces.
struct Score {
    max_px: f64,
    p99_px: f64,
    n: usize,
    seam_face_px: f64,
    seam_pairs_face: usize,
    clusters: usize,
    max_level: u8,
    faces: Vec<u8>,
}

fn score(cam: &CameraState, fr: &Frame) -> Score {
    let n = fr.leaves.len();
    // f64 truth: absolute ECEF of each finest vertex (h = 0) minus the camera.
    let mut truth = vec![DVec3::ZERO; n * 81];
    let mut ids = vec![[0u64; 3]; n * 81];
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));
    let chunk = n.div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for ((lc, tc), ic) in fr
            .leaves
            .chunks(chunk)
            .zip(truth.chunks_mut(chunk * 81))
            .zip(ids.chunks_mut(chunk * 81))
        {
            s.spawn(move || {
                for (k, &(face, level, i, j)) in lc.iter().enumerate() {
                    let sh = 32 - level as u32;
                    let (i0, j0) = ((i as u64) << sh, (j as u64) << sh);
                    let step = 1u64 << (sh - 3);
                    for gy in 0..9u64 {
                        for gx in 0..9u64 {
                            let nrm = finest_to_normal(face, i0 + gx * step, j0 + gy * step);
                            let v = k * 81 + (gy * 9 + gx) as usize;
                            tc[v] = WGS84.point_from_normal(nrm, 0.0) - cam.pos;
                            ic[v] = [nrm.x.to_bits(), nrm.y.to_bits(), nrm.z.to_bits()];
                        }
                    }
                }
            });
        }
    });
    let e = check("gpu_cell_path", &truth, &fr.clips, cam);
    let vp = view_proj_rte_f64(cam);
    let to_px = |c: Vec4| {
        let c = c.as_dvec4();
        glam::DVec2::new(c.x / c.w * W as f64 * 0.5, c.y / c.w * H as f64 * 0.5)
    };
    let mut first: FxHashMap<[u64; 3], usize> = FxHashMap::default();
    let (mut seam, mut pairs) = (0.0f64, 0usize);
    for (s, id) in ids.iter().enumerate() {
        match first.get(id) {
            None => {
                first.insert(*id, s);
            }
            Some(&f) => {
                if fr.leaves[f / 81].0 == fr.leaves[s / 81].0 {
                    continue; // same face: same integers, bit-identical by construction
                }
                let tc = vp * truth[s].extend(1.0);
                if tc.w <= 0.0 || (tc.x / tc.w).abs() > 1.0 || (tc.y / tc.w).abs() > 1.0 {
                    continue;
                }
                seam = seam.max((to_px(fr.clips[s]) - to_px(fr.clips[f])).length());
                pairs += 1;
            }
        }
    }
    let mut faces: Vec<u8> = fr.leaves.iter().map(|l| l.0).collect();
    faces.sort_unstable();
    faces.dedup();
    Score {
        max_px: e.max_px,
        p99_px: e.p99_px,
        n: e.n,
        seam_face_px: seam,
        seam_pairs_face: pairs,
        clusters: n,
        max_level: fr.leaves.iter().map(|l| l.1).max().unwrap_or(0),
        faces,
    }
}

fn camera_at(lat: f64, lon: f64, height: f64, heading_deg: f64) -> CameraState {
    let n = normal_from_geodetic(lat, lon);
    let pos = WGS84.point_from_normal(n, height);
    let b = enu_basis(n);
    let (h, p) = (heading_deg.to_radians(), PITCH_DEG.to_radians());
    let horiz = b.y_axis * h.cos() + b.x_axis * h.sin();
    let dir = horiz * p.cos() + b.z_axis * p.sin();
    CameraState::look_to(
        pos,
        dir,
        b.z_axis,
        60f64.to_radians(),
        UVec2::new(W, H),
        near_plane(height),
    )
}

/// Latitude (radians) on the flight meridian where the face changes from 4 to 2.
fn face_edge_lat() -> f64 {
    let lon = LON_DEG.to_radians();
    let (mut lo, mut hi) = (40f64.to_radians(), 46f64.to_radians());
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if face_of(normal_from_geodetic(mid, lon)) == 4 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

fn git_commit() -> String {
    std::process::Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn append_scorecard(root: &std::path::Path, v: &serde_json::Value) {
    let mut sc = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join("out/scorecards.jsonl"))
        .expect("scorecards.jsonl");
    writeln!(sc, "{v}").expect("append scorecard");
}

fn lc_sweep(probe: &Probe, out: &std::path::Path, quick: bool) {
    let edge = face_edge_lat();
    let m = WGS84.meridian_radius(edge);
    // Corner of faces 2, 3, 4: direction (-1, -1, 1), read as the geodetic normal.
    let corner = DVec3::new(-1.0, -1.0, 1.0).normalize();
    let (clat, clon) = (corner.z.asin(), corner.y.atan2(corner.x));
    let places: [(&str, f64, f64, f64); 3] = [
        ("valley", 40.700f64.to_radians(), (-111.960f64).to_radians(), 180.0),
        ("face-edge-2m", edge - 2.0 / m, LON_DEG.to_radians(), 0.0),
        ("corner-3m", clat - 3.0 / m, clon, 45.0),
    ];
    let heights: &[f64] = if quick {
        &[100.0, 1.0]
    } else {
        &[1000.0, 100.0, 10.0, 1.0, 0.1]
    };
    let lcs: &[u8] = if quick {
        &[16, 30]
    } else {
        &[16, 20, 24, 28, 30, 31]
    };
    let mut rows = Vec::new();
    for &(name, lat, lon, heading) in &places {
        for &h in heights {
            for &lc in lcs {
                let mut cam = camera_at(lat, lon, h, heading);
                let (cc, cg, fg, params) = gpu_inputs(&mut cam, lc, h, 0);
                let fr = probe.run(&cg, &fg, &params);
                let s = score(&cam, &fr);
                let in_cell = cc.faces[cc.key.face as usize].in_cell.length();
                eprintln!(
                    "{name:13} h {h:7.1} m Lc {lc:2}: max {:.2e} px p99 {:.2e} seam(face) {:.2e} px, |in_cell| {in_cell:.3e} m, {} clusters, faces {:?}",
                    s.max_px, s.p99_px, s.seam_face_px, s.clusters, s.faces
                );
                rows.push(serde_json::json!({
                    "place": name, "height_m": h, "lc": lc, "max_px": s.max_px, "p99_px": s.p99_px,
                    "seam_face_px": s.seam_face_px, "seam_pairs_face": s.seam_pairs_face,
                    "in_cell_m": in_cell, "clusters": s.clusters, "vertices": s.n,
                    "max_level": s.max_level, "faces": s.faces,
                }));
            }
        }
    }
    let v = serde_json::json!({
        "schema": "stw.lc_sweep/0", "commit": git_commit(), "adapter": probe.adapter,
        "driver": probe.driver, "mode": if quick { "quick" } else { "full" }, "rows": rows,
    });
    std::fs::write(
        out.join("lc_sweep.json"),
        serde_json::to_string_pretty(&v).unwrap(),
    )
    .expect("lc_sweep.json");
}

/// Writes one frame of the flight for the debug view
/// (`tools/plot_cell_path.py`): cluster footprints, levels and per-cluster
/// worst error, the camera cell and the six face anchors.
fn dump_frame(probe: &Probe, out: &std::path::Path, lc: u8, fi: usize) {
    let lat_edge = face_edge_lat();
    let m_edge = WGS84.meridian_radius(lat_edge);
    let mut lat = lat_edge - 0.5 * SPEED * DURATION / (m_edge + ALTITUDE);
    for _ in 0..fi {
        lat += SPEED * DT / (WGS84.meridian_radius(lat) + ALTITUDE);
    }
    let mut cam = camera_at(lat, LON_DEG.to_radians(), ALTITUDE, 0.0);
    let (cc, cg, fg, params) = gpu_inputs(&mut cam, lc, ALTITUDE, fi as u32);
    let fr = probe.run(&cg, &fg, &params);
    let s = score(&cam, &fr);
    let vp = view_proj_rte_f64(&cam);
    let geo = |n: DVec3| {
        [
            n.z.atan2(n.x.hypot(n.y)).to_degrees(),
            n.y.atan2(n.x).to_degrees(),
        ]
    };
    let quad = |face: u8, i0: u64, j0: u64, size: u64| -> Vec<[f64; 2]> {
        [(0, 0), (size, 0), (size, size), (0, size)]
            .iter()
            .map(|&(a, b)| geo(finest_to_normal(face, i0 + a, j0 + b)))
            .collect()
    };
    let clusters: Vec<serde_json::Value> = fr
        .leaves
        .iter()
        .enumerate()
        .map(|(k, &(face, level, i, j))| {
            let sh = 32 - level as u32;
            let (i0, j0, size) = ((i as u64) << sh, (j as u64) << sh, 1u64 << sh);
            let mut e = 0.0f64;
            for v in 0..81u64 {
                let nrm = finest_to_normal(face, i0 + (v % 9) * size / 8, j0 + (v / 9) * size / 8);
                let tc = vp * (WGS84.point_from_normal(nrm, 0.0) - cam.pos).extend(1.0);
                let gc = fr.clips[k * 81 + v as usize].as_dvec4();
                let (tx, ty) = (tc.x / tc.w, tc.y / tc.w);
                if tc.w > 0.0 && gc.w > 0.0 && tx.abs() <= 2.0 && ty.abs() <= 2.0 {
                    let dx = (tx - gc.x / gc.w) * W as f64 * 0.5;
                    let dy = (ty - gc.y / gc.w) * H as f64 * 0.5;
                    e = e.max(dx.hypot(dy));
                }
            }
            serde_json::json!({"face": face, "level": level, "corners": quad(face, i0, j0, size), "max_px": e})
        })
        .collect();
    let anchors: Vec<serde_json::Value> = cc
        .faces
        .iter()
        .map(|f| {
            serde_json::json!({"face": f.anchor.face, "valid": f.valid, "latlon": geo(f.anchor.normal()),
                               "i0": f.anchor.i0, "j0": f.anchor.j0, "in_cell_m": f.in_cell.length()})
        })
        .collect();
    let (ki, kj, ks) = cc.key.footprint();
    let v = serde_json::json!({
        "frame": fi, "lc": lc, "camera_latlon": [lat.to_degrees(), LON_DEG], "altitude_m": ALTITUDE,
        "face_edge_lat_deg": lat_edge.to_degrees(), "cell": cam.cell,
        "cell_corners": quad(cc.key.face, ki, kj, ks), "anchors": anchors, "clusters": clusters,
        "max_px": s.max_px, "seam_face_px": s.seam_face_px,
    });
    let name = format!("debug_frame_{fi}_lc{lc}.json");
    std::fs::write(out.join(name), v.to_string()).expect("debug frame");
    eprintln!(
        "frame {fi}: {} clusters, max {:.2e} px, face seam {:.2e} px",
        s.clusters, s.max_px, s.seam_face_px
    );
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let quick = args.iter().any(|a| a == "--quick");
    let arg = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .and_then(|s| s.parse::<u64>().ok())
    };
    let every = arg("--every").unwrap_or(if quick { 100 } else { 10 }) as usize;
    let lc = arg("--lc").map_or(CAMERA_CELL_LEVEL, |v| v as u8);
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let out = root.join("out/coords-cell-path");
    std::fs::create_dir_all(&out).expect("out dir");
    let probe = Probe::new().expect("GPU required");
    eprintln!("adapter: {} (driver {})", probe.adapter, probe.driver);
    if let Some(fi) = arg("--dump-at") {
        dump_frame(&probe, &out, lc, fi as usize);
        return;
    }
    if args.iter().any(|a| a == "--lc-sweep") {
        lc_sweep(&probe, &out, quick);
        return;
    }

    let lon = LON_DEG.to_radians();
    let lat_edge = face_edge_lat();
    let m_edge = WGS84.meridian_radius(lat_edge);
    let mut lat = lat_edge - 0.5 * SPEED * DURATION / (m_edge + ALTITUDE);
    let frames = (DURATION / DT).round() as usize;
    let mut jsonl = std::fs::File::create(out.join("frames.jsonl")).expect("frames.jsonl");
    let (mut worst_px, mut worst_p99, mut worst_seam) = (0.0f64, 0.0f64, 0.0f64);
    let (mut samples, mut measured, mut seam_pairs, mut clusters_max) = (0usize, 0, 0usize, 0);
    let mut distinct = rustc_hash::FxHashSet::default();
    let mut max_level = 0u8;
    let (mut cells_seen, mut last_face) = (Vec::new(), 255u8);
    for fi in 0..frames {
        if fi > 0 {
            lat += SPEED * DT / (WGS84.meridian_radius(lat) + ALTITUDE);
        }
        if fi % every != 0 {
            continue;
        }
        let t = fi as f64 * DT;
        let mut cam = camera_at(lat, lon, ALTITUDE, 0.0);
        let (cc, cg, fg, params) = gpu_inputs(&mut cam, lc, ALTITUDE, fi as u32);
        if cc.key.face != last_face {
            cells_seen.push(serde_json::json!({"t_s": t, "cell": cam.cell, "in_cell": cam.in_cell.to_array()}));
            last_face = cc.key.face;
        }
        let fr = probe.run(&cg, &fg, &params);
        for l in &fr.leaves {
            distinct.insert(*l);
        }
        let s = score(&cam, &fr);
        worst_px = worst_px.max(s.max_px);
        worst_p99 = worst_p99.max(s.p99_px);
        worst_seam = worst_seam.max(s.seam_face_px);
        samples += s.n;
        seam_pairs += s.seam_pairs_face;
        clusters_max = clusters_max.max(s.clusters);
        max_level = max_level.max(s.max_level);
        measured += 1;
        let line = serde_json::json!({
            "frame": fi, "t_s": t, "lat_deg": lat.to_degrees(), "clusters": s.clusters,
            "max_px": s.max_px, "p99_px": s.p99_px, "seam_face_px": s.seam_face_px,
            "seam_pairs_face": s.seam_pairs_face, "faces": s.faces, "cell": cam.cell,
            "in_cell": cam.in_cell.to_array(),
        });
        writeln!(jsonl, "{line}").expect("frames.jsonl");
        if measured % 10 == 1 {
            eprintln!(
                "t {t:5.2} s lat {:.5}: {} clusters, faces {:?}, max {:.2e} px, face seam {:.2e} px",
                lat.to_degrees(),
                s.clusters,
                s.faces,
                s.max_px,
                s.seam_face_px
            );
        }
    }
    let metric = worst_px.max(worst_seam);
    let summary = serde_json::json!({
        "schema": "stw.scorecard/0",
        "scene": "coords-lateral-447",
        "layer": "core-coords",
        "path_mode": "gpu-driven camera cell",
        "commit": git_commit(),
        "mode": if quick { "quick" } else { "full" },
        "frames_measured": measured, "every_nth_frame": every,
        "adapter": probe.adapter, "driver": probe.driver,
        "resolution": [W, H], "fov_y_deg": 60, "camera_cell_level": lc,
        "flight": {"speed_m_s": SPEED, "altitude_m": ALTITUDE, "duration_s": DURATION, "lon_deg": LON_DEG,
                   "face_edge_lat_deg": lat_edge.to_degrees(), "pitch_deg": PITCH_DEG},
        "distinct_clusters": distinct.len(), "clusters_per_frame_max": clusters_max,
        "samples_checked": samples, "face_seam_pairs": seam_pairs, "max_cluster_level": max_level,
        "camera_cell_changes": cells_seen,
        "metrics": {
            "core-coords/precision_px_max_lateral": metric,
            "precision_px_max_vs_truth": worst_px,
            "precision_px_frame_p99_max": worst_p99,
            "seam_px_max_across_face_edge": worst_seam,
        },
        "target": {"core-coords/precision_px_max_lateral": 0.01},
        "pass": metric <= 0.01,
    });
    std::fs::write(
        out.join("summary.json"),
        serde_json::to_string_pretty(&summary).unwrap(),
    )
    .expect("summary");
    append_scorecard(&root, &summary);
    eprintln!("{}", serde_json::to_string_pretty(&summary).unwrap());
}
