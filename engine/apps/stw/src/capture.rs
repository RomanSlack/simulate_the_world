//! Training pairs for the reconstruction network (ADR 0164): `STW_NEURAL_CAPTURE=DIR` with
//! `--headless --stand ... --poses ... --taa on` plays short camera moves at every pose and
//! writes what `render.taau` reads and makes (jittered colour, depth, motion, its result) plus
//! the converged frame at the last camera. Everything comes from the engine; no photo is read.
//!
//! `DIR/<pose>-<move>/`: cur.f16 and taa.f16 (N x H x W x 3, a window of the frame), depth.f32, motion.f16 (N x H x W x 2),
//! ref.f32 (H x W x 3, `SETTLE` frames, then the mean of `SPP` jittered frames, linear light),
//! meta.json last: a folder without it is incomplete, one with it is skipped by a rerun.

use std::io::Write;

use stw_app::{glue, neural::TAP};
use stw_flight_camera::PathFile;
use stw_render_core::{GpuContext, taau::MOTION, vis::VIS_DEPTH};

use super::{Controller, Run, dump_texture, half_to_f32};

const SETTLE: u32 = 32;
const SPP: u64 = 64;

/// One camera move at 50 frames/s: speeds in m/s along the view and to the right, turn rates in
/// degrees/s, the path time it ends, the first captured frame (after path time 1 s) and how many.
struct Move {
    name: &'static str,
    forward: f64,
    right: f64,
    yaw: f64,
    pitch: f64,
    end_s: f64,
    first: u64,
    frames: u64,
    cut: bool,
}

const MOVES: [Move; 7] = [
    Move { name: "rest", forward: 0.0, right: 0.0, yaw: 0.0, pitch: 0.0, end_s: 2.0, first: 2, frames: 8, cut: false },
    Move { name: "cut", forward: 0.0, right: 0.0, yaw: 0.0, pitch: 0.0, end_s: 2.0, first: 0, frames: 4, cut: true },
    Move { name: "walk", forward: 1.4, right: 0.3, yaw: 0.0, pitch: 0.0, end_s: 2.0, first: 12, frames: 10, cut: false },
    Move { name: "strafe", forward: 0.0, right: 2.0, yaw: 0.0, pitch: 0.0, end_s: 2.0, first: 12, frames: 10, cut: false },
    Move { name: "pan", forward: 0.0, right: 0.0, yaw: 5.0, pitch: 1.0, end_s: 2.0, first: 12, frames: 10, cut: false },
    Move { name: "turn", forward: 0.7, right: 0.0, yaw: -30.0, pitch: 0.0, end_s: 2.0, first: 12, frames: 10, cut: false },
    // the first frames after movement: the camera stops 4 frames before the last one
    Move { name: "stop", forward: 1.0, right: -1.5, yaw: 20.0, pitch: 0.0, end_s: 1.4, first: 14, frames: 10, cut: false },
];

/// Path text of a move at a pose (lat, lon, heading, pitch), eye height above the ellipsoid.
fn path_text(p: [f64; 4], h: f64, fov: f64, m: &Move, scale: f64) -> String {
    let mut text = "format = \"stw.path/1\"\nname = \"move\"\nplanet = \"wgs84\"\ndescription = \"neural capture\"\n\n[[segment]]\nkind = \"fly\"\nname = \"move\"\n\n".to_string();
    let (sin, cos) = p[2].to_radians().sin_cos();
    for k in 0..=20 {
        let t = k as f64 * 0.1;
        let s = (t.min(m.end_s) - 1.0).max(0.0);
        let (f, r) = (m.forward * scale * s, m.right * scale * s);
        let lat = p[0] + (f * cos - r * sin) / 111_050.0;
        let lon = p[1] + (f * sin + r * cos) / (111_320.0 * p[0].to_radians().cos());
        text += &format!(
            "[[segment.key]]\nt = {t:.1}\nposition = [{lat:.10}, {lon:.10}, {h}]\nheading_deg = {}\npitch_deg = {}\nroll_deg = 0.0\nfov_y_deg = {fov}\n\n",
            p[2] + m.yaw * s,
            p[3] + m.pitch * s
        );
    }
    text
}

/// The stored window (x, y, w, h) of a 1920 x 1080 frame: lower middle, where the near plants are.
const WINDOW: (usize, usize, usize, usize) = (480, 540, 960, 540);

/// The window of a dumped texture: `keep` of every `px` bytes.
fn window(b: &[u8], full_w: usize, px: usize, keep: usize) -> Vec<u8> {
    let (x, y, w, h) = WINDOW;
    (y..y + h).flat_map(|r| b[(r * full_w + x) * px..(r * full_w + x + w) * px].chunks(px).flat_map(move |c| c[..keep].iter().copied())).collect()
}


pub fn capture(run: &mut Run, gpu: &GpuContext, target: &wgpu::Texture, dir: &std::path::Path, poses: &str) -> Result<(), String> {
    use stw_flight_camera::SurfaceQuery;
    let (w, h) = run.args.size;
    assert_eq!((w, h), (1920, 1080), "neural capture is made for 1080p");
    let only = std::env::var("STW_NEURAL_MOVES").ok();
    let draw = |run: &mut Run| {
        if run.frame(gpu, (target.create_view(&Default::default()), w, h)) { Ok(()) } else { Err(run.failed.clone().unwrap_or("neural capture: the run ended".into())) }
    };
    for pose in poses.split(';').filter(|p| !p.is_empty()) {
        let v: Vec<&str> = pose.split(':').collect();
        let n = |s: &str| -> Vec<f64> { s.split(',').map(|x| x.trim().parse().expect("--poses number")).collect() };
        let (at, eye, fov) = (n(v[1]), n(v[2])[0], n(v[3])[0]);
        let p0 = stw_planet_shape::geodetic_to_ecef(at[0].to_radians(), at[1].to_radians(), 0.0);
        let height = eye - run.surface.distance(p0).expect("terrain height").0;
        for m in MOVES.iter().filter(|m| only.as_ref().is_none_or(|o| o.split(',').any(|x| x == m.name))) {
            let out = dir.join(format!("{}-{}", v[0], m.name));
            if out.join("meta.json").exists() {
                continue;
            }
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            let planet = stw_flight_camera::planet::by_name("wgs84").expect("wgs84");
            let path = PathFile::parse_with_planet(&path_text([at[0], at[1], at[2], at[3]], height, fov, m, (eye / 5.0).max(1.0)), planet).expect("capture path");
            let end = path.frame_count();
            run.ctl = Controller::new(path, 100, end, 2, false);
            run.ctl.path_frame = 100;
            run.engine.restart_scene();
            run.engine.ref_spp = 0;
            run.ctl.paused = true;
            for _ in 0..run.args.warm {
                draw(run)?;
            }
            run.ctl.paused = false;
            for _ in 0..m.first {
                draw(run)?;
            }
            if m.cut {
                run.engine.taa_reset = true;
            }
            let file = |n: &str| std::fs::File::create(out.join(n)).map(std::io::BufWriter::new).map_err(|e| e.to_string());
            let (mut cur, mut taa, mut depth, mut motion) = (file("cur.f16")?, file("taa.f16")?, file("depth.f32")?, file("motion.f16")?);
            let mut frames = Vec::new();
            let all = wgpu::TextureAspect::All;
            let mut prev = run.engine.taa_prev;
            for _ in 0..m.frames {
                draw(run)?;
                let res = run.engine.graph.resources();
                let put = |f: &mut std::io::BufWriter<std::fs::File>, b: &[u8]| f.write_all(b).map_err(|e| e.to_string());
                put(&mut cur, &window(&dump_texture(gpu, res.texture(TAP), 8, all), w as usize, 8, 6))?;
                put(&mut taa, &window(&dump_texture(gpu, res.texture(glue::COLOR_HDR), 8, all), w as usize, 8, 6))?;
                put(&mut depth, &window(&dump_texture(gpu, res.texture(VIS_DEPTH), 4, wgpu::TextureAspect::DepthOnly), w as usize, 4, 4))?;
                put(&mut motion, &window(&dump_texture(gpu, res.texture(MOTION), 4, all), w as usize, 4, 4))?;
                let (cam, vp_jit, _) = run.engine.last_view;
                let (vp, _, _) = run.engine.taa_prev.expect("neural capture needs --taa on");
                let (vp_prev, cam_prev) = prev.map_or((vp, cam), |p| (p.0, p.1));
                prev = run.engine.taa_prev;
                frames.push(serde_json::json!({"vp": vp.to_cols_array(), "vp_jit": vp_jit.to_cols_array(), "vp_prev": vp_prev.to_cols_array(),
                    "delta": (cam - cam_prev).to_array(), "pre": run.last_info.pre_exposure}));
            }
            // the converged frame at the last camera: time stands still, the jitter goes on
            run.dt_zero = true;
            let mut acc = vec![0f32; WINDOW.2 * WINDOW.3 * 3];
            for i in 0..u64::from(SETTLE) + SPP {
                run.engine.ref_spp = SPP;
                draw(run)?;
                if i >= u64::from(SETTLE) {
                    let b = window(&dump_texture(gpu, run.engine.graph.resources().texture(TAP), 8, all), w as usize, 8, 8);
                    for (a, c) in acc.chunks_mut(3).zip(b.chunks(8)) {
                        for k in 0..3 {
                            a[k] += half_to_f32(u16::from_le_bytes([c[2 * k], c[2 * k + 1]])) / SPP as f32;
                        }
                    }
                }
            }
            run.dt_zero = false;
            run.engine.ref_spp = 0;
            for f in [&mut cur, &mut taa, &mut depth, &mut motion] {
                f.flush().map_err(|e| e.to_string())?;
            }
            std::fs::write(out.join("ref.f32"), bytemuck::cast_slice::<f32, u8>(&acc)).map_err(|e| e.to_string())?;
            let meta = serde_json::json!({"x0": WINDOW.0, "y0": WINDOW.1, "w": WINDOW.2, "h": WINDOW.3, "full_w": w, "full_h": h, "cut": m.cut, "pre_ref": run.last_info.pre_exposure, "frames": frames});
            std::fs::write(out.join("meta.json"), meta.to_string()).map_err(|e| e.to_string())?;
            eprintln!("stw: neural capture {}", out.display());
        }
    }
    Ok(())
}

