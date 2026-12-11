//! Path and input-replay tool.
//!
//! ```text
//! stw-flight-path digest <file.path.toml> [surface]   # name, frames, content hash, pose hash
//! stw-flight-path csv    <file.path.toml> [surface]   # per-frame CSV (surface: see surface::by_name)
//! stw-flight-path replay <file.input>                 # per-frame CSV of a scripted-input replay
//! ```

use std::process::ExitCode;
use std::sync::Arc;
use stw_flight_camera::interactive::InputScript;
use stw_flight_camera::path::evaluate_all;
use stw_flight_camera::surface::by_name;
use stw_flight_camera::{
    CameraMode, CameraState, PathFile, PlanetShape, Sphere, frame_time, pose_hash,
};

fn print_csv(states: &[CameraState]) {
    println!("frame,t_s,segment,d_raw_m,d_eff_m,speed_m_s,v_over_d,band");
    for s in states {
        let seg = match &s.mode {
            CameraMode::Playback { segment, .. } => *segment as i64,
            CameraMode::Interactive => -1,
        };
        println!(
            "{},{},{},{:e},{:e},{:e},{:e},{:?}",
            s.frame_index,
            frame_time(s.frame_index),
            seg,
            s.d_raw_m,
            s.d_eff_m,
            s.speed(),
            s.v_over_d,
            s.band
        );
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let cmd = args.first().map(String::as_str).unwrap_or("");
    let file = args
        .get(1)
        .ok_or("usage: stw-flight-path digest|csv|replay <file> [surface]")?;
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    match cmd {
        "digest" | "csv" => {
            let path = PathFile::parse(&text).map_err(|e| e.to_string())?;
            let sname = args.get(2).map(String::as_str).unwrap_or("planet");
            let surface = by_name(sname, path.planet().clone())
                .ok_or(format!("unknown surface {sname:?}"))?;
            let t0 = std::time::Instant::now();
            let states = evaluate_all(&path, surface.as_ref());
            let el = t0.elapsed();
            if cmd == "digest" {
                println!(
                    "{} frames={} content_hash={:016x} pose_hash={:016x} eval_us_per_frame={:.3}",
                    path.name,
                    states.len(),
                    path.content_hash,
                    pose_hash(&states),
                    el.as_secs_f64() * 1e6 / states.len() as f64
                );
            } else {
                print_csv(&states);
            }
        }
        "replay" => {
            let script = InputScript::parse(&text)?;
            let planet: Arc<dyn PlanetShape> = Arc::new(Sphere::EARTH);
            let surface = by_name(&script.surface, planet.clone())
                .ok_or(format!("unknown surface {:?}", script.surface))?;
            print_csv(&script.replay(planet, surface.as_ref()));
        }
        _ => return Err(format!("unknown command {cmd:?}")),
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
