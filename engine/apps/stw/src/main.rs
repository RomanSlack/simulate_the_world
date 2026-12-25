//! `stw`: The Dive skeleton (render-core-0009). One window, one render-core frame graph,
//! every shipped layer through its published contract, placeholders for the rest.
//! See apps/stw/README.md for what each layer contributes and how to run it.
//!
//! ```text
//! stw [--path NAME|FILE] [--fly] [--once] [--step N] [--frames A:B]
//!     [--size WxH] [--window WxH] [--headless] [--record OUT.mp4] [--record-fps F]
//!     [--stats OUT.jsonl] [--target-px PX]
//!     [--no-placeholders] [--per-pass] [--utc YYYY-MM-DDTHH:MM] [--no-hud]
//!     [--date YYYY-MM-DD [--at sunrise|noon|golden|sunset|civil|nautical|night|midnight|HH:MM]]
//!     [--clock-rate R | --time-lapse END_UTC,SECONDS] [--orbit-ev EV100] [--scene NAME (apps/stw/scenes.toml)]
//!     [--page-uploads N] [--max-seconds S] [--shutter-max S] [--no-sun-vis]
//!     [--sun-vis-debug combined|contact|horizon|near|cloud] [--near-shadows|--no-near-shadows] [--sky-vis|--no-sky-vis] [--no-sky-bounce] [--sky-vis-debug] [--clouds] [--clouds-snapshot ID] [--clouds-profile valley-view]
//!     [--no-albedo] [--micro] [--snow] [--trees] [--grass] [--forest|--no-forest] [--no-lakes] [--rivers]
//!     [--present fifo|fifo-relaxed|mailbox|immediate] [--frame-latency N] [--frame-locked]
//!     [--stand LAT,LON,HEADING[,PITCH]] [--fov DEG] [--eye M]
//!     [--aod A] [--response standin|dorf|phone|camera] [--no-vignetting|--vignetting] [--wb d65|scene]
//!     [--exif N,T,ISO] [--lens-vignetting K1,K2,K3] [--no-shadow-chroma] [--look off|agx|cinematic|wide|balanced|field|photo]
//!     [--photo-camera|--clean-camera] [--lens-psf SIGMA|off] [--chroma-psf SIGMA|off] [--lateral-ca R,B|off] [--glare G|off] [--sharpen A|off]
//!     [--noise-nr B|off] [--lens-falloff K1|off] [--meter light|frame] [--wb-keep 0..1] [--ev-comp STOPS]  (camera-optics-0015: the camera's photo signature, on with `--photo-camera`;
//!     `--clean-camera` is the camera for camera-neutral photo scoring, ADR 0035. `--look photo`:
//!     a photographer's grade for shots to post, never scored)
//! `--photo-camera` (ADR 0116; default if `VIEWING_CAMERA`) is the signature, `--response camera`,
//! `--meter light` and `--ev-comp 0.33`; `--clean-camera` keeps the scoring camera: frame meter, neutral, and with
//! `--stand` `--response dorf`. With `--stand` the Valley View profile defaults to the clean AOD of the month (0.050 in June) and no
//! vignetting (atmosphere-0013), and auto white balance to the light at the camera
//! (`--wb scene`, atmosphere-0014), and the mountain forests (`--forest`, trees-conifer-0015;
//! `--no-forest` turns them off). `--exif` alone also turns auto white balance on.
//! `--lens-vignetting K1,K2,K3`: a measured lens's falloff (lensfun `pa` model, r = 1 at the
//! image half-diagonal) instead of cos^4, for photo-matched views with a known lens
//! (camera-optics-0013). `--no-shadow-chroma` turns off the cameras' deep-shadow chroma
//! reduction (on by default for every camera response). `--look agx|cinematic|wide|balanced|field`: a display
//! look for shots to post (camera-optics-0014): AgX tone mapping of the unclipped signal,
//! `cinematic` adds a grade and `wide` extends its highlight roll-off.
//! `balanced` keeps a gentler shadow curve than `wide`. `field` keeps muted chroma in overcast light. All dither the
//! output. Use the default `off` for the photo-matched camera and reference scoring.
//! `--look-wb A`: fraction of the white-balance gains the look applies (log space; 0 = a
//! camera on the daylight preset, keeps golden-hour warmth; 1 = full white balance).
//!     [--materials analytic|pvt] [--pvt-budget N] [--pop-frames A,B,.. --pop-out FILE.jsonl]
//!
//! `--stand` (Valley View, docs/goals/valley-view.md): start on foot at that spot, eye
//! `--eye` metres (default 1.7) above the terrain. Windowed it starts walking: WASD jog
//! 3.5 m/s, Shift sprint 6.5, Ctrl walk 1.4, Space jump, click to capture the mouse (Esc
//! frees it, Esc twice quits), F flies (wheel sets the speed, Shift x5, Space/E up, C/Q
//! down, B speed grows with height). Headless it renders that still view.
//!     [--input-script FILE] [--pace HZ] [--record-width PX] [--taa on|off] [--sens DEG]
//! `--input-script` replays keys and mouse (src/script.rs) in the window, or with
//! `--headless` offscreen through the same live paths (valley-view-0002).
//! ```
//!
//! Each flag may appear once: a repeated flag (for example a second `--utc` appended by a
//! script) is an error, exit code 2, never a silent first-wins.

#![recursion_limit = "256"] // serde_json::json! of the per-frame stats line

use stw_app::{camera, clock, engine, glue, horizon, overlay, record, script, surface};

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use stw_flight_camera::{CameraMode, CameraState, PathFile};
use stw_render_core::{ContextDesc, FrameTimings, GpuContext, TimingMode, WindowSurface};
use stw_terrain::Terrain;
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

use camera::{Controller, Mode};
use engine::{Engine, EngineDesc, FrameInfo, group_budget};
use overlay::{TextGrid, Tone};
use surface::TerrainSurface;

struct Args {
    path: String,
    fly: bool,
    plane: bool,
    once: bool,
    step: u64,
    frames: Option<(u64, u64)>,
    size: (u32, u32),
    window: Option<(u32, u32)>,
    headless: bool,
    record: Option<PathBuf>,
    record_fps: u32,
    stats: Option<PathBuf>,
    target_px: f64,
    placeholders: bool,
    per_pass: bool,
    utc: Option<(i32, u32, u32, u32, u32, f64)>,
    /// ADR 0039: `--date YYYY-MM-DD` with `--at MOMENT` (sunrise, noon, golden, sunset, civil,
    /// nautical, night, midnight or HH:MM local solar time; default noon) instead of `--utc`.
    date: Option<(i32, u32, u32)>,
    at: Option<String>,
    /// World seconds per real second (`--clock-rate`; default 1 in a window so water and
    /// clouds move, 0 headless so frames stay a pure function of the path; R cycles it live).
    clock_rate: f64,
    time_lapse: Option<TimeLapse>,
    orbit_ev: Option<f64>,
    exif: bool,
    hud: bool,
    /// Longest shutter the exposure program may pick (s); default handheld 1/30.
    shutter_max_s: Option<f64>,
    /// Apply lighting-gi's sun visibility (mountain shadows) to terrain's direct sun.
    sun_vis: bool,
    near_shadows: bool,
    sky_vis: bool,
    sky_bounce: bool,
    sky_vis_debug: bool,
    /// clouds-0006 volumetric clouds (over budget; off by default).
    clouds: bool,
    clouds_snapshot: Option<String>,
    /// terrain-0011 measured land albedo (`--no-albedo`: the neutral grey stand-in).
    albedo: bool,
    /// terrain-micro ground detail (talus grains below data resolution; off by default).
    micro: bool,
    debug_levels: bool,
    /// snow-ice-0001 measured snow for the world date (`--snow`; without `--utc` the world
    /// date becomes `SNOW_SCENE_UTC`, the first clear day after the 2026-12-05/06 storm).
    snow: bool,
    /// materials-0002 surface detail (analytic or page cache; off by default).
    materials: Option<stw_materials::Mode>,
    pvt_budget: usize,
    /// Pop measurement (headless): at these path frames render the same camera twice
    /// (second time with the previous frame's camera as the LOD camera and one more
    /// cache bake) and count pixels whose display luma changed by more than 2 levels.
    pop_frames: Vec<u64>,
    pop_out: Option<PathBuf>,
    /// trees-broadleaf-0001 riparian cottonwoods, box elder, willow and Gambel oak placed
    /// by ecology (`--trees`; off until within the profile budget).
    trees: bool,
    /// Valley-floor grass (grass-0002; off by default until it is in a profile budget).
    grass: bool,
    /// trees-conifer-0015 mountain forests as the stand shader: `--forest` / `--no-forest`;
    /// default on with `--stand` (Valley View profile), off otherwise.
    forest: Option<bool>,
    /// geology-0001 rock exposure: `--rock` / `--no-rock` (default on with `--stand`);
    /// `--rock-debug` shows the cover.
    rock: Option<bool>,
    /// shrubs-0002 shrub thickets and sagebrush (`shrubs.surface`): `--shrubs`, off by default
    /// until its acceptance views are scored.
    shrubs: bool,
    rock_debug: u32,
    /// `--no-rock-material`: rock keeps geology's flat end member (no quartzite material).
    no_rock_material: bool,
    sun_vis_debug: Option<stw_lighting_gi::sun::SunDebugTerm>,
    page_uploads: u32,
    /// Window present mode (default fifo: vsync, no tearing; immediate for GPU timing).
    present: wgpu::PresentMode,
    /// Windowed playback advances one path frame per rendered frame (as headless).
    frame_locked: bool,
    /// Swapchain frames in flight (window).
    frame_latency: u32,
    max_seconds: Option<f64>,
    shots: Vec<u64>,
    planet: String,
    shots_dir: PathBuf,
    warm: u32,
    /// Valley View standpoint: lat, lon, heading, pitch in degrees.
    stand: Option<(f64, f64, f64, f64)>,
    /// Vertical field of view, degrees (default: the path's; 40 with `--stand`).
    fov_deg: Option<f64>,
    /// `--blade-zoom D0[,D1,SECONDS]`: look at one grass blade from D0 metres and zoom to D1
    /// (micro-plant-0002, with `--stand`).
    blade_zoom: Option<stw_micro_plant::Zoom>,
    eye_m: f64,
    /// Window: replay this input script (`script.rs`) instead of the keyboard and mouse.
    input_script: Option<PathBuf>,
    /// Window `--record`: output video width (px).
    record_width: u32,
    /// Offscreen live replay (`--headless --input-script`): present cadence emulated at this
    /// rate (Hz), with one frame in flight as the window's Fifo latency 1.
    pace_hz: f64,
    /// Temporal anti-aliasing (`--taa on|off`; default on in the live Valley View profile).
    taa: Option<bool>,
    /// Mouse look, degrees per raw mouse count (`--sens`).
    sens: f64,
}

impl Args {
    /// The live (interactive, non-deterministic) code paths: the window, or an input script
    /// replayed offscreen.
    fn live(&self) -> bool {
        !self.headless || self.input_script.is_some()
    }
}

fn parse_wh(s: &str) -> (u32, u32) {
    let (a, b) = s.split_once('x').expect("size as WxH");
    (a.parse().expect("width"), b.parse().expect("height"))
}

/// World date of `--snow` without `--utc`: 2026-12-07 20:30 UTC (13:30 MST, the Aqua
/// overpass), one day after 6 to 7 cm fell on the valley floor (snow-ice-0001, ADR 0020).
const SNOW_SCENE_UTC: (i32, u32, u32, u32, u32, f64) = (2026, 12, 7, 20, 30, 0.0);

/// Day of year (1..=366) of a Gregorian date.
fn day_of_year(y: i32, mo: u32, d: u32) -> u32 {
    const CUM: [u32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    CUM[(mo - 1) as usize] + d + u32::from(leap && mo > 2)
}

fn parse_utc(s: &str) -> (i32, u32, u32, u32, u32, f64) {
    // YYYY-MM-DDTHH:MM[:SS]
    let (d, t) = s.split_once('T').expect("utc as YYYY-MM-DDTHH:MM");
    let d: Vec<&str> = d.split('-').collect();
    let t: Vec<&str> = t.split(':').collect();
    assert!(d.len() == 3 && (2..=3).contains(&t.len()), "utc as YYYY-MM-DDTHH:MM[:SS], not {s}");
    let u = (
        d[0].parse().unwrap(),
        d[1].parse().unwrap(),
        d[2].parse().unwrap(),
        t[0].parse().unwrap(),
        t[1].parse().unwrap(),
        t.get(2).map_or(0.0, |x| x.parse().unwrap()),
    );
    assert!(clock::exists(u), "no such date and time: {s}");
    u
}

/// The first `--flag` given more than once. Every flag is read once, at its first
/// occurrence, so a repeat (a script appending `--utc` after one it already passed) would be
/// ignored silently; `parse_args` rejects it instead.
fn repeated_flag(a: &[String]) -> Option<&str> {
    let flags: Vec<&str> = a.iter().skip(1).map(String::as_str).filter(|x| x.starts_with("--")).collect();
    flags.iter().enumerate().find(|(i, f)| flags[..*i].contains(f)).map(|(_, f)| *f)
}

/// The first flag nothing reads: a typo, or a flag of another branch. It would change nothing,
/// so an A/B with it compares two equal images. Known flags are the quoted `--name`s of the
/// files that read the command line, so a new flag needs no second list.
fn unknown_flag(a: &[String]) -> Option<&str> {
    let read_in = concat!(include_str!("main.rs"), "\"", include_str!("engine.rs"));
    let known: Vec<&str> = read_in.split('"').filter(|x| x.starts_with("--") && !x.contains(' ')).collect();
    a.iter().skip(1).map(String::as_str).find(|x| x.starts_with("--") && !known.contains(x))
}

/// A flag that only acts together with another one that is missing.
fn idle_flag(a: &[String]) -> Option<(&'static str, &'static str)> {
    let has = |f: &str| a.iter().any(|x| x == f);
    [("--at", "--date"), ("--look-wb", "--look"), ("--eye", "--stand")].into_iter().find(|&(f, needs)| has(f) && !has(needs))
}

/// The clock rate without `--clock-rate`: real time in a window, so the owner sees water and
/// clouds move; paused headless, so frames stay a pure function of the path (ADR 0039).
fn default_clock_rate(headless: bool) -> f64 {
    if headless { 0.0 } else { 1.0 }
}

/// Headless playback. Drive dated lighting by path time while the chosen weather
/// snapshot drifts at playback speed. Ease the solar motion to a stop on arrival.
#[derive(Clone, Copy, Debug)]
struct TimeLapse {
    start: f64,
    end: f64,
    seconds: f64,
}

impl TimeLapse {
    fn instant(self, frame: u64) -> f64 {
        let u = (frame as f64 * 0.01 / self.seconds).min(1.0);
        self.start + (self.end - self.start) * (u + u * u * (1.0 - u))
    }
}

/// The value after flag `name`, if the flag is there.
fn flag_value(a: &[String], name: &str) -> Option<String> {
    let i = a.iter().position(|x| x == name)?;
    let value = a.get(i + 1).filter(|x| !x.starts_with("--")).unwrap_or_else(|| panic!("{name} needs a value"));
    Some(value.clone())
}

fn parse_args() -> Args {
    let a: Vec<String> = std::env::args().collect();
    if let Some(f) = repeated_flag(&a) {
        eprintln!("stw: {f} is given more than once; each flag may appear only once (remove the duplicate)");
        std::process::exit(2);
    }
    if let Some(f) = unknown_flag(&a) {
        eprintln!("stw: unknown flag {f}");
        std::process::exit(2);
    }
    if let Some((f, needs)) = idle_flag(&a) {
        eprintln!("stw: {f} does nothing without {needs}");
        std::process::exit(2);
    }
    let val = |name: &str| flag_value(&a, name);
    let has = |name: &str| a.iter().any(|x| x == name);
    let headless = has("--headless");
    Args {
        path: val("--path").unwrap_or_else(|| "dive-orbit-to-valley-wgs84".into()),
        fly: has("--fly"),
        plane: has("--plane"),
        once: has("--once") || headless,
        step: val("--step").map_or(1, |s| s.parse().unwrap()),
        frames: val("--frames").map(|s| {
            let (x, y) = s.split_once(':').expect("--frames A:B");
            (x.parse().unwrap(), y.parse().unwrap())
        }),
        size: val("--size").map_or((1920, 1080), |s| parse_wh(&s)),
        window: val("--window").map(|s| parse_wh(&s)),
        headless,
        record: val("--record").map(PathBuf::from),
        record_fps: val("--record-fps").map_or(50, |s| s.parse().unwrap()),
        stats: val("--stats").map(PathBuf::from),
        target_px: val("--target-px").map_or(4.0, |s| s.parse().unwrap()),
        placeholders: !has("--no-placeholders"),
        per_pass: has("--per-pass"),
        utc: val("--utc").map(|s| parse_utc(&s)),
        date: val("--date").map(|s| {
            let v: Vec<u32> = s.split('-').map(|x| x.parse().expect("--date YYYY-MM-DD")).collect();
            assert!(v.len() == 3 && clock::exists((v[0] as i32, v[1], v[2], 0, 0, 0.0)), "--date {s}: no such date");
            (v[0] as i32, v[1], v[2])
        }),
        at: val("--at"),
        clock_rate: val("--clock-rate").map_or(default_clock_rate(headless), |s| s.parse().expect("--clock-rate R")),
        time_lapse: val("--time-lapse").map(|v| {
            assert!(headless && !has("--clock-rate"), "--time-lapse needs --headless and controls the clock rate");
            let (end, duration) = v.split_once(',').expect("--time-lapse END_UTC,SECONDS");
            let start = clock::to_seconds(parse_utc(&val("--utc").expect("--time-lapse requires --utc")));
            let end = clock::to_seconds(parse_utc(end));
            let seconds: f64 = duration.parse().expect("--time-lapse duration in seconds");
            assert!(end > start && seconds.is_finite() && seconds > 0.0);
            TimeLapse { start, end, seconds }
        }),
        exif: has("--exif"),
        orbit_ev: val("--orbit-ev").map(|ev| {
            assert!(!has("--exif"), "--orbit-ev needs auto exposure below orbit");
            ev.parse().expect("--orbit-ev EV100")
        }),
        hud: !has("--no-hud"),
        shutter_max_s: val("--shutter-max").map(|s| s.parse().expect("--shutter-max seconds")),
        sun_vis: !has("--no-sun-vis"),
        // lighting-gi-0010: on in the Valley View profile (--stand), opt-in for the Dive
        // until its 10 ms gate is measured with them
        near_shadows: !has("--no-near-shadows") && (has("--near-shadows") || has("--stand")),
        sky_vis: !has("--no-sky-vis") && (has("--sky-vis") || has("--stand")),
        sky_bounce: !has("--no-sky-bounce"),
        sky_vis_debug: has("--sky-vis-debug"),
        clouds: has("--clouds"),
        // A prescribed storm brings its own sky unless one is named.
        clouds_snapshot: val("--clouds-snapshot").or_else(|| val("--weather").filter(|w| w.starts_with("storm")).map(|_| "wasatch-shower".into())),
        albedo: !has("--no-albedo"),
        micro: has("--micro"),
        debug_levels: has("--debug-levels"),
        snow: has("--snow"),
        materials: val("--materials").map(|s| match s.as_str() {
            "analytic" => stw_materials::Mode::Analytic,
            "pvt" => stw_materials::Mode::Pvt,
            x => panic!("--materials analytic|pvt, not {x}"),
        }),
        pvt_budget: val("--pvt-budget").map_or(stw_materials::PvtConfig::default().budget, |s| s.parse().unwrap()),
        pop_frames: val("--pop-frames").map_or(Vec::new(), |s| s.split(',').map(|x| x.parse().unwrap()).collect()),
        pop_out: val("--pop-out").map(PathBuf::from),
        trees: has("--trees"),
        grass: has("--grass"),
        shrubs: has("--shrubs"),
        rock: if has("--no-rock") { Some(false) } else if has("--rock") || has("--rock-debug") || has("--rock-coverage") { Some(true) } else { None },
        rock_debug: if has("--rock-coverage") { 2 } else { has("--rock-debug") as u32 },
        no_rock_material: has("--no-rock-material"),
        forest: if has("--no-forest") { Some(false) } else if has("--forest") { Some(true) } else { None },
        sun_vis_debug: val("--sun-vis-debug").map(|s| {
            use stw_lighting_gi::sun::SunDebugTerm as T;
            match s.as_str() {
                "combined" => T::Combined,
                "contact" => T::Contact,
                "horizon" => T::Horizon,
                "near" => T::Near,
                "cloud" => T::Cloud,
                x => panic!("--sun-vis-debug combined|contact|horizon|near|cloud, not {x}"),
            }
        }),
        page_uploads: val("--page-uploads").map_or(256, |s| s.parse().unwrap()),
        present: match val("--present").as_deref() {
            None | Some("fifo") => wgpu::PresentMode::Fifo,
            Some("mailbox") => wgpu::PresentMode::Mailbox,
            Some("fifo-relaxed") => wgpu::PresentMode::FifoRelaxed,
            Some("immediate") => wgpu::PresentMode::Immediate,
            Some(x) => panic!("--present fifo|fifo-relaxed|mailbox|immediate, not {x}"),
        },
        frame_locked: has("--frame-locked"),
        frame_latency: val("--frame-latency").map_or(1, |s| s.parse().unwrap()),
        max_seconds: val("--max-seconds").map(|s| s.parse().unwrap()),
        planet: val("--planet").unwrap_or_else(|| "wgs84".into()),
        shots: val("--shots").map_or(Vec::new(), |s| s.split(',').map(|x| x.parse().unwrap()).collect()),
        shots_dir: val("--shots-dir").map_or_else(|| PathBuf::from("out/stw/shots"), PathBuf::from),
        warm: val("--warm").map_or(24, |s| s.parse().unwrap()),
        stand: val("--stand").or_else(|| has("--plane").then(|| "40.676,-111.84182,105,-10".into())).map(|s| {
            let v: Vec<f64> = s.split(',').map(|x| x.trim().parse().expect("--stand LAT,LON,HEADING[,PITCH]")).collect();
            assert!(v.len() == 3 || v.len() == 4, "--stand LAT,LON,HEADING[,PITCH]");
            (v[0], v[1], v[2], v.get(3).copied().unwrap_or(-1.0))
        }),
        blade_zoom: val("--blade-zoom").map(|s| stw_micro_plant::Zoom::parse(&s).unwrap_or_else(|e| panic!("{e}"))),
        fov_deg: val("--fov").map(|s| s.parse().expect("--fov degrees")),
        eye_m: val("--eye").map_or(camera::EYE_M, |s| s.parse().expect("--eye metres")),
        input_script: val("--input-script").map(PathBuf::from),
        record_width: val("--record-width").map_or(960, |s| s.parse().unwrap()),
        pace_hz: val("--pace").map_or(60.0, |s| s.parse().unwrap()),
        sens: val("--sens").map_or(camera::MOUSE_DEG_PER_COUNT, |s| s.parse().expect("--sens degrees per count")),
        taa: val("--taa").map(|s| match s.as_str() {
            "on" => true,
            "off" => false,
            x => panic!("--taa on|off, not {x}"),
        }),
    }
}

/// The calling thread's total time waiting on a run queue (ns), from
/// `/proc/thread-self/schedstat` (Linux; None elsewhere).
fn sched_wait_ns() -> Option<u64> {
    std::fs::read_to_string("/proc/thread-self/schedstat").ok()?.split_whitespace().nth(1)?.parse().ok()
}

/// The calling thread's major page faults (reads from disk), from
/// `/proc/thread-self/stat` field 12 (Linux; None elsewhere). terrain-0021: page IO on
/// the render thread.
fn major_faults() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/thread-self/stat").ok()?;
    s.rsplit_once(')')?.1.split_whitespace().nth(9)?.parse().ok()
}

/// Loads a path. `planet` overrides the file's planet: the bench's dive path names
/// none, so flight-camera evaluates it on the R = 6,371 km sphere, which puts its
/// Twin Peaks target about 1.9 km off the WGS84 terrain; the app defaults to `wgs84`.
fn load_path(name: &str, planet: &str) -> PathFile {
    let file = if name.ends_with(".toml") {
        PathBuf::from(name)
    } else {
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../bench/paths")).join(format!("{name}.path.toml"))
    };
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("read {}: {e}", file.display()));
    let planet = stw_flight_camera::planet::by_name(planet).expect("--planet sphere|wgs84");
    PathFile::parse_with_planet(&text, planet).unwrap_or_else(|e| panic!("parse {}: {e}", file.display()))
}

/// A still path at a Valley View standpoint: one fly segment holding the eye `eye` metres
/// above the terrain at (lat, lon), looking along heading and pitch.
fn stand_path(st: (f64, f64, f64, f64), eye: f64, fov_deg: f64, surface: &TerrainSurface) -> PathFile {
    use stw_flight_camera::SurfaceQuery;
    let (lat, lon, heading, pitch) = st;
    let p0 = stw_planet_shape::geodetic_to_ecef(lat.to_radians(), lon.to_radians(), 0.0);
    let ground = -surface.distance(p0).expect("terrain height").0;
    let h = ground + eye;
    eprintln!("stw: stand at {lat:.5}, {lon:.5}: ground {ground:.2} m ellipsoidal, eye {h:.2} m, heading {heading} deg, pitch {pitch} deg, fov_y {fov_deg} deg");
    let key = |t: f64| {
        format!("[[segment.key]]\nt = {t}\nposition = [{lat}, {lon}, {h}]\nheading_deg = {heading}\npitch_deg = {pitch}\nroll_deg = 0.0\nfov_y_deg = {fov_deg}\n\n")
    };
    let text = format!(
        "format = \"stw.path/1\"\nname = \"stand\"\nplanet = \"wgs84\"\ndescription = \"Valley View standpoint\"\n\n[[segment]]\nkind = \"fly\"\nname = \"stand\"\n\n{}{}",
        key(0.0),
        key(10.0)
    );
    let planet = stw_flight_camera::planet::by_name("wgs84").expect("wgs84");
    PathFile::parse_with_planet(&text, planet).expect("stand path")
}

/// `--stops "lat,lon,heading,pitch,eye,fov;..."` (with `--stand`, which sets the world and the
/// profile): several still poses in one run, so a review set loads the world once. Stop k is
/// held around path frame 1000 k + 500 (`--shots 500,1500,...`).
fn stops_path(stops: &str, surface: &TerrainSurface) -> PathFile {
    use stw_flight_camera::SurfaceQuery;
    let mut text = "format = \"stw.path/1\"\nname = \"stops\"\nplanet = \"wgs84\"\ndescription = \"still poses\"\n\n[[segment]]\nkind = \"fly\"\nname = \"stops\"\n\n".to_string();
    for (k, s) in stops.split(';').enumerate() {
        let v: Vec<f64> = s.split(',').map(|x| x.trim().parse().expect("--stops numbers")).collect();
        let &[lat, lon, heading, pitch, eye, fov] = v.as_slice() else { panic!("--stops lat,lon,heading,pitch,eye,fov;...") };
        let h = eye - surface.distance(stw_planet_shape::geodetic_to_ecef(lat.to_radians(), lon.to_radians(), 0.0)).expect("terrain height").0;
        eprintln!("stw: stop {k} at {lat:.5}, {lon:.5}: eye {h:.2} m");
        // four equal keys: the camera is at rest between the middle two
        for t in [0, 3, 6, 9] {
            text += &format!("[[segment.key]]\nt = {}.0\nposition = [{lat}, {lon}, {h}]\nheading_deg = {heading}\npitch_deg = {pitch}\nroll_deg = 0.0\nfov_y_deg = {fov}\n\n", 10 * k + t);
        }
    }
    let planet = stw_flight_camera::planet::by_name("wgs84").expect("wgs84");
    PathFile::parse_with_planet(&text, planet).expect("stops path")
}

/// One `--poses` entry `NAME:LAT,LON,HEAD,PITCH:EYE:FOV`: name, standpoint, eye, fov.
fn parse_pose(p: &str) -> (&str, (f64, f64, f64, f64), f64, f64) {
    let v: Vec<&str> = p.split(':').collect();
    let n = |s: &str| -> Vec<f64> { s.split(',').map(|x| x.trim().parse().expect("--poses number")).collect() };
    let &[name, at, eye, fov] = v.as_slice() else { panic!("--poses NAME:LAT,LON,HEAD,PITCH:EYE:FOV;..., not {p}") };
    let (&[lat, lon, heading, pitch], &[eye], &[fov]) = (&n(at)[..], &n(eye)[..], &n(fov)[..]) else { panic!("--poses NAME:LAT,LON,HEAD,PITCH:EYE:FOV;..., not {p}") };
    (name, (lat, lon, heading, pitch), eye, fov)
}

/// Live start at a standpoint: from the still path into the interactive camera, on foot
/// at eye height `walk_eye` (or flying, for an aerial standpoint more than 10 m up).
fn enter_stand(ctl: &mut Controller, walk_eye: Option<f64>, fov_deg: Option<f64>, surface: &TerrainSurface) {
    ctl.next(0.0, surface);
    ctl.toggle_mode();
    ctl.walk = walk_eye.filter(|&e| e <= 10.0);
    if let Some(cam) = ctl.fly.as_mut() && (fov_deg.is_some() || walk_eye.is_some()) {
        cam.fov_y_rad = fov_deg.unwrap_or(60.0).to_radians(); // live standpoints start at 60
    }
}

/// Value of `--flag` in a scene's flag list.
fn scene_flag(flags: &[String], flag: &str) -> Option<f64> {
    flags.iter().position(|x| x == flag).and_then(|i| flags.get(i + 1)).and_then(|v| v.parse().ok())
}

/// Why a headless run must stop: any GPU error means some texture, buffer or pass is missing.
/// Out of memory is named first, because one failed allocation is followed by hundreds of
/// validation errors about the resource it left behind.
fn gpu_failure(errors: &[String]) -> Option<String> {
    let first = errors.iter().find(|e| e.contains("Out of Memory")).or(errors.first())?;
    Some(format!("{} GPU errors, first cause: {}", errors.len(), first.lines().next().unwrap_or_default()))
}

/// Everything a run needs besides the window.
struct Run {
    args: Args,
    engine: Engine,
    /// ADR 0039: the world clock, and the season key of the loaded data (albedo window,
    /// lake month, snow date, cloud snapshot); a date step that changes the key rebuilds the
    /// engine for the new date once the keys have been quiet for `SEASON_SETTLE_S`.
    clock: clock::WorldClock,
    season: SeasonKey,
    season_pending: Option<Instant>,
    /// The key whose data could not be loaded in full, so it is not tried again every hour.
    season_failed: Option<SeasonKey>,
    /// Worker loading the season data for (key, instant).
    season_job: Option<(SeasonKey, clock::Utc, Instant, std::thread::JoinHandle<SeasonLoad>)>,
    target_format: wgpu::TextureFormat,
    ctl: Controller,
    surface: TerrainSurface,
    hud: TextGrid,
    flight_guide: bool,
    creative_hint_until: f64,
    wheel_remainder: f64,
    last_info: FrameInfo,
    last_cs: Option<CameraState>,
    stats_out: Option<std::io::BufWriter<std::fs::File>>,
    all_frame_ms: Vec<f64>,
    all_terrain_cpu_ms: Vec<f64>,
    all_gpu: Vec<FrameTimings>,
    started: Instant,
    last_frame: Instant,
    frame_start: Instant,
    /// Camera update this frame (flight steps, path evaluation, distance queries).
    camera_ms: f64,
    /// Window only: waiting for the swapchain image this frame, and presenting the
    /// previous one (vsync and compositor stalls show up here).
    acquire_ms: f64,
    present_ms: f64,
    /// Main thread's total run-queue wait so far (/proc schedstat), ns.
    sched_wait_ns: Option<u64>,
    majflt: Option<u64>,
    frames: u64,
    gpu_name: String,
    /// Pop measurement: the repeated frame keeps exposure still.
    dt_zero: bool,
    /// Headless: why the run stopped early (a failed frame or a GPU error); exit code 1.
    failed: Option<String>,
    pose_log: Option<std::io::BufWriter<std::fs::File>>,
    /// Mouse look active (button held).
    look: bool,
    /// Mouse captured (left click; Esc frees it). The window grabs and hides the cursor.
    captured: bool,
    /// Last Esc that did not quit (a second one within 2 s quits).
    esc_at: Option<Instant>,
    /// `--input-script`: replayed instead of the keyboard and mouse, from the first frame.
    script: Option<script::Script>,
    t0: Option<Instant>,
    t_last: f64,
}

/// One-line key help for the clock (ADR 0039), printed at startup and in the HUD.
const KEY_HELP: &str = "I GUIDE  M CREATIVE  Z ABOVE CLOUDS  X PLANE  Y WEATHER  TIME: T/G +-30 MIN (SHIFT 5)  ./, +-1 DAY (SHIFT MONTH)  R CLOCK SPEED  1 SUNRISE 2 NOON 3 GOLDEN 4 SUNSET 5 CIVIL 6 NAUTICAL 7 NIGHT  F1-F8 SCENES  H HUD";

/// Quiet time after the last date key before the season's data is reloaded (s).
const SEASON_SETTLE_S: f64 = 0.8;
/// Whether season data is reloaded this long after the last date change. Headless playback has
/// no keys to wait for and must not depend on wall time (rule 3).
fn season_settled(quiet_s: f64, live: bool) -> bool {
    !live || quiet_s > SEASON_SETTLE_S
}
/// Where `--at` moments are solved without `--stand`: the Dive's target (Twin Peaks).
const DIVE_TARGET: (f64, f64) = (40.5958, -111.7311);

/// ECEF point and up of a latitude and longitude (degrees) on the ellipsoid surface.
fn place(lat: f64, lon: f64) -> (glam::DVec3, glam::DVec3) {
    let p = stw_planet_shape::ellipsoid::WGS84.geodetic_to_ecef(lat.to_radians(), lon.to_radians(), 0.0);
    (p, stw_planet_shape::ellipsoid::normal_from_geodetic(lat.to_radians(), lon.to_radians()))
}

fn args_place(args: &Args) -> (f64, f64) {
    args.stand.map_or(DIVE_TARGET, |s| (s.0, s.1))
}

/// The world instant at startup (ADR 0039): `--utc`, else `--date` with `--at` (default
/// noon), else the fresh-snow date with `--snow` alone (ADR 0020 scene), else the Dive's
/// default 2026-10-01T22:30.
fn world_start(args: &Args) -> clock::Utc {
    if let Some(u) = args.utc {
        return u;
    }
    if let Some((y, mo, d)) = args.date {
        let (lat, lon) = args_place(args);
        let (p, up) = place(lat, lon);
        let at = args.at.clone().unwrap_or_else(|| "noon".into());
        // a midday instant of that local day, then the moment on it
        let t0 = clock::to_seconds((y, mo, d, 12, 0, 0.0)) - lon / 15.0 * 3600.0;
        let t = clock::moment(&at, t0, lon, p, up).unwrap_or_else(|| panic!("--at {at}: no such moment on {y}-{mo:02}-{d:02} here"));
        return clock::from_seconds(t.round());
    }
    if args.snow {
        eprintln!("stw: --snow without a date: the fresh-snow scene's date (same as --scene fresh-snow)");
        return SNOW_SCENE_UTC;
    }
    (2026, 10, 1, 22, 30, 0.0)
}

/// The Valley View boundary-layer cumulus snapshot of the world hour, if built (clouds-0012).
fn clouds_snapshot_for(args: &Args, world: clock::Utc) -> Option<String> {
    if let Some(s) = &args.clouds_snapshot {
        return Some(s.clone());
    }
    let valley = args.stand.is_some() || std::env::args().skip_while(|a| a != "--clouds-profile").nth(1).is_some_and(|p| p == "valley-view");
    let (y, mo, d, h, _, _) = world;
    let id = format!("era5-{y:04}-{mo:02}-{d:02}T{h:02}-blcu");
    let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
    (valley && data.join(format!("derived/clouds/snapshots/{id}.stwc")).exists()).then_some(id)
}

/// Terrain pages with the land albedo composite of the world date.
fn open_terrain(world: clock::Utc) -> Result<Terrain, String> {
    Terrain::open_for_day(Some(day_of_year(world.0, world.1, world.2)))
}

/// Date-dependent data read on a worker thread before a season reload (time-slider-0004):
/// plain data only, so the old engine keeps rendering while it loads.
struct SeasonPreload {
    terrain: Result<Terrain, String>,
    clouds: Option<Arc<stw_clouds::Snapshot>>,
}

/// What the worker hands over for a new season key.
enum SeasonLoad {
    /// The changed parts, for the engine that runs (ADR 0200).
    Swap(engine::SeasonSwap),
    /// Data for a new engine.
    Rebuild(SeasonPreload),
}

impl SeasonLoad {
    fn start(gpu: &GpuContext, args: &Args, old: &SeasonKey, new: &SeasonKey, world: clock::Utc) -> std::thread::JoinHandle<Self> {
        let snapshot = args.clouds.then(|| clouds_snapshot_for(args, world));
        if !new.needs_new_engine(old) {
            let gpu = gpu.clone();
            let clouds = snapshot.filter(|_| new.clouds != old.clouds);
            let snow = (new.snow != old.snow).then_some((world.0, world.1, world.2, world.3, world.4));
            return std::thread::spawn(move || Self::Swap(engine::SeasonSwap::load(&gpu, clouds, snow)));
        }
        std::thread::spawn(move || {
            Self::Rebuild(SeasonPreload {
                terrain: open_terrain(world),
                clouds: snapshot.and_then(|id| match engine::load_cloud_snapshot(id.as_deref()) {
                    Ok(s) => Some(Arc::new(s)),
                    Err(e) => {
                        eprintln!("stw: {e} (the reload reads it again)");
                        None
                    }
                }),
            })
        })
    }
}

/// Which built data a world instant selects, by part.
#[derive(Clone, Debug, PartialEq)]
struct SeasonKey {
    albedo: String,
    lakes: u32,
    snow: String,
    clouds: String,
}

impl SeasonKey {
    /// Clouds and snow change in the running engine. The land albedo and the lake month are still
    /// built into the stand, the shores and the plants (ADR 0200, steps 2 and 3).
    fn needs_new_engine(&self, old: &Self) -> bool {
        (&self.albedo, self.lakes) != (&old.albedo, old.lakes)
    }

    /// A new engine needs all of its parts, so without a snow field for the date it is not started.
    fn cannot_be_built(&self, old: &Self) -> bool {
        self.needs_new_engine(old) && self.snow == "missing"
    }

    /// The key of the data in the engine after a swap from `old` to this one, where a part that
    /// could not be loaded keeps its old data (and so is asked for again on the way back).
    fn loaded(self, old: &Self, clouds: bool, snow: bool) -> Self {
        Self { clouds: if clouds { self.clouds } else { old.clouds.clone() }, snow: if snow { self.snow } else { old.snow.clone() }, ..self }
    }
}

impl std::fmt::Display for SeasonKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "albedo {}  lakes m{:02}  snow {}  clouds {}", self.albedo, self.lakes, self.snow, self.clouds)
    }
}

/// Which built data a world instant selects (ADR 0039 decision 2): the albedo composite,
/// the lake month, the selected snow field and the cloud snapshot. Equal keys mean the
/// loaded data is already right; time of day alone never changes it (except the hourly
/// cloud snapshots where they are built).
fn season_key(args: &Args, w: clock::Utc) -> SeasonKey {
    let doy = day_of_year(w.0, w.1, w.2);
    let albedo = stw_terrain::albedo::AlbedoStore::dir_for_day(doy).map_or("default".into(), |(_, n, _)| n.to_string());
    // The raster, not the month: the level follows the month in every frame. Only the opt-in
    // inlets and runoff are built for the level of the month.
    let monthly = ["STW_INLETS", "STW_RUNOFF"].iter().any(|v| std::env::var_os(v).is_some());
    let lakes = if std::env::args().any(|a| a == "--no-lakes") { 0 } else if monthly { w.1 } else { engine::lake_raster(w.1).unwrap_or(0) };
    let snow = if args.snow {
        stw_snow_ice::SnowField::path_for_instant((w.0, w.1, w.2, w.3, w.4), engine::SNOW_FIELD_MAX_MINUTES)
            .map(|(p, _)| p.file_name().unwrap_or_default().to_string_lossy().into_owned())
            .unwrap_or_else(|_| "missing".into())
    } else { "off".into() };
    let clouds = if args.clouds { clouds_snapshot_for(args, w).unwrap_or_else(|| "default".into()) } else { "off".into() };
    SeasonKey { albedo, lakes, snow, clouds }
}

/// Whether pictures default to the viewing camera of ADR 0116 (`--photo-camera`) or to the scoring
/// camera (`--clean-camera`).
const VIEWING_CAMERA: bool = false;

impl Run {
    /// Builds the engine for world instant `world` (startup, and again when the date moves
    /// into another season's data, ADR 0039 decision 3).
    fn build_engine(gpu: &GpuContext, args: &Args, world: clock::Utc, target_format: wgpu::TextureFormat, pre: Option<SeasonPreload>) -> Result<(Engine, Arc<Terrain>), String> {
        let t0 = Instant::now();
        // Land albedo set by the world date (terrain-0016, ADR 0020 decisions 3 and 5): the
        // seasonal composite nearest the day of year. A season reload opened it on a worker.
        let (terrain, clouds_preloaded) = match pre {
            Some(p) => (p.terrain, p.clouds),
            None => (open_terrain(world), None),
        };
        let terrain = Arc::new(terrain.map_err(|e| format!("terrain pages ($STW_DATA/derived/terrain/v1, layers/terrain/tools/build_pages.py): {e}"))?);
        eprintln!("stw: terrain pages {} levels, {:.0} MB, {:.1} s", terrain.store.levels.len(), terrain.store.bytes() as f64 / 1e6, t0.elapsed().as_secs_f64());
        if let Some(a) = &terrain.albedo {
            let season = a.index["season"].as_str().unwrap_or("fall");
            let centre = a.index["centre_doy"].as_f64().unwrap_or(274.0);
            eprintln!(
                "stw: land albedo {} ({season}, windows centred on day {centre:.0}); world day {}",
                a.root.display(),
                day_of_year(world.0, world.1, world.2)
            );
        }
        // clouds-0012: the Valley View profile (--stand or --clouds-profile valley-view) uses the
        // boundary-layer cumulus snapshot of the world hour (pipeline/clouds/bl_cumulus.py)
        // when it exists under $STW_DATA, unless --clouds-snapshot names one.
        let valley_clouds = args.stand.is_some() || std::env::args().skip_while(|a| a != "--clouds-profile").nth(1).is_some_and(|p| p == "valley-view");
        let clouds_snapshot = clouds_snapshot_for(args, world);
        if valley_clouds && args.clouds && clouds_snapshot.is_none() {
            eprintln!("stw: no era5-{:04}-{:02}-{:02}T{:02}-blcu under $STW_DATA (pipeline/clouds/bl_cumulus.py); default clouds snapshot", world.0, world.1, world.2, world.3);
        }
        let desc = EngineDesc {
            width: args.size.0,
            height: args.size.1,
            target_format,
            placeholders: args.placeholders,
            target_px: args.target_px,
            timing: if args.per_pass { TimingMode::PerPass } else { TimingMode::Groups },
            page_uploads: args.page_uploads,
            clouds: args.clouds,
            clouds_snapshot,
            clouds_preloaded,
            albedo: args.albedo,
            micro: args.micro,
            snow: args.snow.then(|| {
                let (y, mo, d, h, mi, _) = world;
                (y, mo, d, h, mi)
            }),
            materials: args.materials,
            pvt: stw_materials::PvtConfig { budget: args.pvt_budget, ..Default::default() },
            trees: args.trees,
            grass: args.grass,
            shrubs: args.shrubs,
            flowers: args.grass && !std::env::args().any(|a| a == "--no-flowers"),
            micro_plant: args.blade_zoom.and(args.stand).map(|s| stw_planet_shape::geodetic_to_ecef(s.0.to_radians(), s.1.to_radians(), 0.0)),
            forest: args.forest.unwrap_or(args.stand.is_some()),
            sky_horizon: args.sky_vis,
            // ADR 0024: on in the Valley View profile, live and headless alike, so stills match
            // what the owner sees (headless stills were single-sample until 2026-12-12: blade
            // aliasing, near-black specks; snow-ice-0004). `--taa off` for A/B.
            taa: args.taa.unwrap_or(args.stand.is_some()),
            rock: args.rock.unwrap_or(args.stand.is_some()),
            // water-lakes-0003: on unless --no-lakes; the world month picks the raster
            // (default world date 2026-10-01, engine.rs).
            lakes: (!std::env::args().any(|a| a == "--no-lakes")).then_some(world.1),
            // Creeks and the regenerated Jordan with its marsh: off unless --rivers until loose rock
            // and creek stones draw together (engine.rs: no talus while `blocks` is there; wetland-0002).
            rivers: std::env::args().any(|a| a == "--rivers") && !std::env::args().any(|a| a == "--no-rivers"),
        };
        let mut engine = Engine::new(gpu, &desc, terrain.clone()).map_err(|e| format!("engine: {e}"))?;
        if let Some(t) = &engine.trees {
            // Windowed: never wait for a background placement (headless keeps the
            // deterministic fixed-frame apply).
            t.set_deterministic(!args.live());
        }
        if let Some(g) = &engine.grass {
            g.set_deterministic(!args.live()); // same rule as trees
        }
        if let Some(m) = &engine.materials {
            m.set_deterministic(!args.live());
        }
        if let Some(d) = &engine.deadwood {
            d.set_deterministic(!args.live()); // same rule as trees
        }
        if let Some(t) = &mut engine.talus {
            t.deterministic = !args.live();
        }
        if let Some(f) = &mut engine.forest {
            f.deterministic = !args.live(); // same rule as trees
        }
        if let Some(f) = &engine.flowers {
            f.set_deterministic(!args.live());
        }
        engine.set_utc(world).expect("utc");
        // Scoring keeps the neutral camera below; every other view is developed as the median of 92
        // real cameras develops its own raw files (camera-optics-0016).
        // `VIEWING_CAMERA` false: that camera needs `--photo-camera` (ADR 0116 is Proposed).
        let flag = |f: &str| std::env::args().any(|a| a == f);
        let clean = flag("--clean-camera") || !(VIEWING_CAMERA || flag("--photo-camera"));
        if args.stand.is_some() {
            // Valley View profile (atmosphere-0013): the month's clean aerosol, measured camera
            // response, lens shading corrected like a phone JPEG. Flags below override.
            engine.set_clean_sky();
            engine.exposure.response = stw_camera_optics::CameraResponse::DorfDigitalMedian;
            engine.exposure.vignetting = false;
            engine.exposure.awb = true;
        }
        if !clean {
            engine.exposure.response = stw_camera_optics::CameraResponse::CameraMedian;
            // Where those cameras put sunlit scenes over their own meter (measured, ADR 0116).
            engine.exposure.ev_comp = stw_camera_optics::exposure::SUNLIT_COMPENSATION_EV;
        }
        if let Some(a) = std::env::args().skip_while(|a| a != "--ev-comp").nth(1) {
            engine.exposure.ev_comp = a.parse().expect("--ev-comp <stops, positive = brighter>");
        }
        if let Some(a) = std::env::args().skip_while(|a| a != "--exif").nth(1) {
            let v: Vec<f64> = a.split(',').map(|x| x.parse().expect("--exif N,T,ISO")).collect();
            engine.exposure.fixed = Some(stw_camera_optics::exposure::CameraSettings { f_number: v[0], shutter_s: v[1], iso: v[2] });
            // A photo-matched view: the photo's camera white-balanced to the scene light
            // (camera-optics-0003), also without --stand. `--wb d65` below still overrides.
            engine.exposure.awb = true;
        }
        match std::env::args().skip_while(|a| a != "--wb").nth(1).as_deref() {
            None => {}
            Some("d65") => engine.exposure.awb = false,
            Some("scene") => engine.exposure.awb = true,
            Some(x) => panic!("--wb d65|scene, not {x}"),
        }
        match std::env::args().skip_while(|a| a != "--response").nth(1).as_deref() {
            None => {}
            Some("standin") => engine.exposure.response = stw_camera_optics::CameraResponse::StandIn,
            Some("dorf") => engine.exposure.response = stw_camera_optics::CameraResponse::DorfDigitalMedian,
            Some("phone") => engine.exposure.response = stw_camera_optics::CameraResponse::PhoneHdrPlus,
            Some("camera") => engine.exposure.response = stw_camera_optics::CameraResponse::CameraMedian,
            Some(x) => panic!("--response standin|dorf|phone|camera, not {x}"),
        }
        if std::env::args().any(|a| a == "--no-vignetting") {
            engine.exposure.vignetting = false;
        }
        if std::env::args().any(|a| a == "--vignetting") {
            engine.exposure.vignetting = true;
        }
        if let Some(a) = std::env::args().skip_while(|a| a != "--lens-vignetting").nth(1) {
            let k: Vec<f64> = a.split(',').map(|x| x.trim().parse().expect("--lens-vignetting K1,K2,K3")).collect();
            assert!(k.len() == 3, "--lens-vignetting K1,K2,K3");
            engine.exposure.lens_vignetting = Some([k[0], k[1], k[2]]);
        }
        if std::env::args().any(|a| a == "--no-shadow-chroma") {
            engine.exposure.shadow_chroma = false;
        }
        match std::env::args().skip_while(|a| a != "--look").nth(1).as_deref() {
            None | Some("off") => {}
            Some("agx") => engine.exposure.look = Some(stw_camera_optics::Look::AGX),
            Some("cinematic") => engine.exposure.look = Some(stw_camera_optics::Look::CINEMATIC),
            // Keep the same midtones and extend the shoulder on high-contrast flights.
            Some("wide") => engine.exposure.look = Some(stw_camera_optics::Look { highlight: [1.5, 5.5, 0.72], ..stw_camera_optics::Look::CINEMATIC }),
            // Preserve more of the AgX toe under dense foliage.
            Some("balanced") => engine.exposure.look = Some(stw_camera_optics::Look {
                exposure_stops: 0.55,
                grade_power: 1.22,
                grade_saturation: 1.32,
                highlight: [1.5, 5.5, 0.72],
                ..stw_camera_optics::Look::AGX
            }),
            Some("field") => engine.exposure.look = Some(stw_camera_optics::Look {
                exposure_stops: 0.95,
                grade_power: 1.12,
                grade_saturation: 1.06,
                highlight: [1.5, 5.5, 0.72],
                ..stw_camera_optics::Look::AGX
            }),
            Some("photo") => engine.exposure.look = Some(stw_camera_optics::Look::PHOTO),
            Some(x) => panic!("--look off|agx|cinematic|wide|balanced|field|photo, not {x}"),
        }
        // camera-optics-0015: the camera's photo signature, part of `--photo-camera`; each part has its own
        // flag, `--clean-camera` turns all of them off (photo-matched scoring, ADR 0035).
        if clean {
            engine.exposure.photo = stw_camera_optics::PhotoCamera::CLEAN;
            engine.exposure.light_meter = false;
        }
        // The scoring camera is neutral (ADR 0116); the default camera keeps part of the light's colour.
        if flag("--clean-camera") {
            engine.exposure.wb_keep = 0.0;
        }
        if let Some(a) = std::env::args().skip_while(|a| a != "--wb-keep").nth(1) {
            engine.exposure.wb_keep = a.parse().expect("--wb-keep <0..1>");
        }
        match std::env::args().skip_while(|a| a != "--meter").nth(1).as_deref() {
            None => {}
            Some("light") => engine.exposure.light_meter = true,
            Some("frame") => engine.exposure.light_meter = false,
            Some(x) => panic!("--meter light|frame, not {x}"),
        }
        let num = |flag: &str| -> Option<Vec<f64>> {
            let a = std::env::args().skip_while(|a| a != flag).nth(1)?;
            Some(if a == "off" { vec![0.0, 0.0] } else { a.split(',').map(|x| x.trim().parse().unwrap_or_else(|_| panic!("{flag} <number>|off"))).collect() })
        };
        if let Some(v) = num("--lens-psf") {
            engine.exposure.photo.lens_sigma_px = v[0];
        }
        if let Some(v) = num("--chroma-psf") {
            engine.exposure.photo.chroma_sigma_px = v[0];
        }
        if let Some(v) = num("--lateral-ca") {
            assert!(v.len() == 2, "--lateral-ca R,B|off");
            engine.exposure.photo.lateral_ca = [v[0], v[1]];
        }
        if let Some(v) = num("--glare") {
            engine.exposure.photo.veiling_glare = v[0];
        }
        if let Some(v) = num("--sharpen") {
            engine.exposure.photo.sharpen = v[0];
        }
        if let Some(v) = num("--noise-nr") {
            engine.exposure.photo.noise_chroma = v[0];
        }
        if let Some(v) = num("--lens-falloff") {
            engine.exposure.photo.lens_falloff = (v[0] != 0.0).then_some([v[0], 0.0, 0.0]);
        }
        if let Some(a) = std::env::args().skip_while(|a| a != "--look-wb").nth(1) {
            // Fraction of the white-balance gains the look applies (0 = daylight preset).
            if let Some(l) = engine.exposure.look.as_mut() {
                l.wb_adaptation = a.parse().expect("--look-wb <0..1>");
            }
        }
        if let Some(a) = std::env::args().skip_while(|a| a != "--aod").nth(1) {
            engine.set_aod550(a.parse().expect("--aod <aerosol optical depth at 550 nm>"));
        }
        match std::env::args().skip_while(|a| a != "--observer").nth(1).as_deref() {
            None => {}
            Some("auto") => engine.exposure.observer_mode = engine::ObserverMode::Auto,
            Some("camera") => engine.exposure.observer_mode = engine::ObserverMode::Camera,
            Some("eye") => engine.exposure.observer_mode = engine::ObserverMode::Eye,
            Some(x) => panic!("--observer auto|camera|eye, not {x}"),
        }
        engine.moonlight = !std::env::args().any(|a| a == "--no-moonlight");
        if let Some(t) = args.shutter_max_s {
            // A tripod: camera-optics' handheld program with a longer shutter limit.
            engine.exposure.program.shutter_max_s = t;
        }
        engine.sun_vis = args.sun_vis;
        engine.near_terrain = args.near_shadows;
        engine.sky_vis = args.sky_vis;
        engine.sky_bounce = args.sky_bounce;
        engine.sky_vis_debug = args.sky_vis_debug;
        engine.sun_vis_debug = args.sun_vis_debug;
        engine.rock_debug = args.rock_debug;
        if let Some(g) = engine.geology.as_mut() {
            g.material = !args.no_rock_material;
        }
        engine.debug_levels = args.debug_levels;
        engine.overlay_on.set(args.hud);
        eprintln!("stw: frame graph order: {}", engine.execution_order(gpu).join(", "));
        for s in glue::SLOTS {
            eprintln!("stw: placeholder {:<22} {:5.2} ms ({}), owners {}: {}", s.name, s.budget_ms, s.source, s.owners, s.status);
        }
        let a: Vec<String> = std::env::args().collect();
        let clouds_profile = a.iter().position(|x| x == "--clouds-profile").and_then(|i| a.get(i + 1));
        if args.stand.is_some() || clouds_profile.is_some_and(|p| p == "valley-view") {
            engine.clouds_valley_view_profile();
        }
        Ok((engine, terrain))
    }

    fn new(gpu: &GpuContext, args: Args, target_format: wgpu::TextureFormat) -> Run {
        let world = world_start(&args);
        let clock = clock::WorldClock::new(world, args.clock_rate);
        let season = season_key(&args, world);
        let (mut engine, terrain) = Run::build_engine(gpu, &args, world, target_format, None).unwrap_or_else(|e| panic!("{e}"));
        let surface = TerrainSurface(terrain.clone());
        let stops = flag_value(&std::env::args().collect::<Vec<_>>(), "--stops");
        let path = match args.stand {
            Some(_) if stops.is_some() => stops_path(&stops.unwrap(), &surface),
            Some(mut st) => {
                let mut eye = args.eye_m;
                if args.plane {
                    eye = eye.max(1200.);
                    st.3 = -10.;
                }
                stand_path(st, eye, args.fov_deg.unwrap_or(40.0), &surface)
            }
            None => load_path(&args.path, &args.planet),
        };
        let (first, end) = args.frames.unwrap_or((0, path.frame_count()));
        let mut ctl = Controller::new(path, first, end, args.step, !args.once);
        ctl.realtime = args.live() && !args.frame_locked;
        ctl.sens = args.sens;
        if args.plane || args.fly || (args.stand.is_some() && args.live()) {
            enter_stand(&mut ctl, args.stand.is_some().then_some(args.eye_m), args.fov_deg, &surface);
            if args.plane { ctl.toggle_plane(&surface); }
            // Scripted check of interactive flight without injecting input on the desktop.
            ctl.held.forward = std::env::args().any(|a| a == "--fly-forward");
        }
        // Settle the first view before playback or a live walk. Both start
        // at the first path pose, before input advances the camera. Keep the path,
        // world and presentation clocks stationary during loading.
        if (ctl.realtime || args.record.is_some() || std::env::var_os("STW_MOTION_DUMP").is_some()) && std::env::var("STW_WARM_START").as_deref() == Ok("1") {
            let start = Instant::now();
            let (w, h) = args.size;
            let target = glue::texture(gpu, "stw.preload", w, h, target_format, wgpu::TextureUsages::RENDER_ATTACHMENT);
            let first = stw_flight_camera::evaluate_path_with(&ctl.path, first, &surface);
            let empty = TextGrid::default();
            for i in 0..32 {
                let view = target.create_view(&Default::default());
                engine.render(gpu, &first, 0.0, &empty, (view, w, h)).expect("initial scene preload");
                // Once the first pages arrive, settle the meter without advancing scene time.
                if i >= 10 {
                    engine.exposure.update(None, 0.1);
                }
            }
            gpu.device.poll(wgpu::PollType::wait_indefinitely()).expect("scene preload");
            eprintln!("stw: first view preload {:.1} ms", start.elapsed().as_secs_f64() * 1000.0);
        }
        let script = args.input_script.as_ref().map(|p| {
            let text = std::fs::read_to_string(p).unwrap_or_else(|e| panic!("--input-script {}: {e}", p.display()));
            script::Script::parse(&text).unwrap_or_else(|e| panic!("{e}"))
        });
        let stats_out = args.stats.as_ref().map(|p| {
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d).ok();
            }
            std::io::BufWriter::new(std::fs::File::create(p).expect("stats file"))
        });
        Run {
            args,
            engine,
            clock,
            season,
            season_pending: None,
            season_failed: None,
            season_job: None,
            target_format,
            ctl,
            surface,
            hud: TextGrid::default(),
            flight_guide: false,
            creative_hint_until: 0.,
            wheel_remainder: 0.,
            last_info: FrameInfo::default(),
            last_cs: None,
            stats_out,
            all_frame_ms: Vec::new(),
            all_terrain_cpu_ms: Vec::new(),
            all_gpu: Vec::new(),
            started: Instant::now(),
            last_frame: Instant::now(),
            frame_start: Instant::now(),
            camera_ms: 0.0,
            acquire_ms: 0.0,
            present_ms: 0.0,
            sched_wait_ns: sched_wait_ns(),
            majflt: major_faults(),
            frames: 0,
            gpu_name: gpu.adapter_info.name.clone(),
            dt_zero: false,
            failed: None,
            pose_log: std::env::var("STW_POSE_LOG").ok().map(|p| std::io::BufWriter::new(std::fs::File::create(p).expect("pose log"))),
            look: false,
            captured: false,
            esc_at: None,
            script,
            t0: None,
            t_last: 0.0,
        }
    }

    /// ADR 0039: runs the world clock, hands its instant to the engine, and rebuilds the
    /// engine for the new date when the season key changed and the keys have settled.
    fn tick_clock(&mut self, gpu: &GpuContext, wall_dt: f64) {
        if self.clock.rate != 0.0 {
            self.clock.advance(wall_dt);
        }
        // A jump of more than 10 minutes (keys, not the running clock): the observer has been
        // standing in the new light, so the eye starts adapted to it.
        let jump = (self.clock.t - clock::to_seconds(self.engine.utc)).abs() > 600.0 + self.clock.rate * wall_dt;
        if jump {
            self.engine.reset_light_history();
        }
        let u = self.clock.utc();
        let last = self.engine.utc;
        if u != last {
            if let Err(e) = self.engine.set_utc(u) {
                eprintln!("stw: clock {u:?}: {e}");
            }
            // The finest dataset time key is hourly. Avoid filesystem probes
            // for every simulated minute when accelerating through a day.
            if (u.0, u.1, u.2, u.3) != (last.0, last.1, last.2, last.3)
                && (jump || self.season_pending.is_none()) // keys: wait for the last one
            {
                let key = season_key(&self.args, u);
                if key != self.season && self.season_failed.as_ref() != Some(&key) {
                    self.season_pending = Some(Instant::now());
                }
            }
        }
        // clouds drift with the world clock when it runs faster than real time
        self.engine.clock_rate = self.clock.rate;
        self.engine.world_t = self.clock.t;
        let live = self.args.live();
        if let Some(t) = self.season_pending
            && season_settled(t.elapsed().as_secs_f64(), live)
        {
            self.season_pending = None;
            let key = season_key(&self.args, u);
            if key.cannot_be_built(&self.season) {
                eprintln!("stw: no snow field within {} min of {}-{:02}-{:02}: keeping the old season data", engine::SNOW_FIELD_MAX_MINUTES, u.0, u.1, u.2);
                self.season_failed = Some(key);
            } else if key != self.season && self.season_job.as_ref().is_none_or(|j| j.0 != key) {
                eprintln!("stw: season data {} -> {} for {}-{:02}-{:02}: loading", self.season, key, u.0, u.1, u.2);
                // a job for an older key finishes on its own and is dropped
                self.season_job = Some((key.clone(), u, Instant::now(), SeasonLoad::start(gpu, &self.args, &self.season, &key, u)));
            }
        }
        // The worker's data is in: put it into the engine, or build a new one on this thread (the
        // hitch). Playback waits for it, so the frame that switches does not depend on how fast
        // the disk is.
        if self.season_job.as_ref().is_some_and(|j| !live || j.3.is_finished()) {
            let (key, at, started, job) = self.season_job.take().unwrap();
            let load = job.join().expect("season loader");
            if key == season_key(&self.args, self.clock.utc()) {
                let t0 = Instant::now();
                let pre = match load {
                    SeasonLoad::Rebuild(pre) => pre,
                    SeasonLoad::Swap(new) => {
                        let got = key.clone().loaded(&self.season, new.clouds.is_some(), new.snow.is_some());
                        self.engine.swap_season(new);
                        self.season_failed = (got != key).then_some(key);
                        self.season = got;
                        eprintln!(
                            "stw: season data swapped: loaded on a worker in {:.1} s, main thread {:.2} ms",
                            (t0 - started).as_secs_f64(),
                            t0.elapsed().as_secs_f64() * 1e3
                        );
                        return;
                    }
                };
                // the old engine is dropped after the new one exists: peak memory is two engines
                match Run::build_engine(gpu, &self.args, at, self.target_format, Some(pre)) {
                    Ok((mut engine, terrain)) => {
                        engine.set_utc(self.clock.utc()).ok();
                        engine.carry_on(&mut self.engine);
                        self.engine = engine;
                        self.surface = TerrainSurface(terrain);
                        self.season = key;
                        self.season_failed = None;
                    }
                    // e.g. no snow field for the new date: keep drawing the old data
                    Err(e) => {
                        eprintln!("stw: season data for {}-{:02}-{:02} not loaded, keeping the old: {e}", at.0, at.1, at.2);
                        self.season_failed = Some(key);
                    }
                }
                eprintln!(
                    "stw: season data reloaded: loaded on a worker in {:.1} s, main-thread build {:.2} s",
                    (t0 - started).as_secs_f64(),
                    t0.elapsed().as_secs_f64()
                );
            }
        }
    }

    /// Clock keys (ADR 0039). `shift`: Shift held.
    fn clock_key(&mut self, code: KeyCode, shift: bool) {
        const H: f64 = 3600.0;
        let c = &mut self.clock;
        match code {
            KeyCode::KeyT => c.t += if shift { 300.0 } else { 0.5 * H },
            KeyCode::KeyG => c.t -= if shift { 300.0 } else { 0.5 * H },
            KeyCode::Period if shift => c.t = clock::to_seconds(clock::add_months(c.utc(), 1)),
            KeyCode::Comma if shift => c.t = clock::to_seconds(clock::add_months(c.utc(), -1)),
            KeyCode::Period => c.t += 24.0 * H,
            KeyCode::Comma => c.t -= 24.0 * H,
            KeyCode::KeyR => c.next_rate(),
            KeyCode::Digit1 | KeyCode::Digit2 | KeyCode::Digit3 | KeyCode::Digit4 | KeyCode::Digit5 | KeyCode::Digit6 | KeyCode::Digit7 => {
                let i = match code {
                    KeyCode::Digit1 => 0,
                    KeyCode::Digit2 => 1,
                    KeyCode::Digit3 => 2,
                    KeyCode::Digit4 => 3,
                    KeyCode::Digit5 => 4,
                    KeyCode::Digit6 => 5,
                    _ => 6,
                };
                let (lat, lon) = match &self.last_cs {
                    Some(cs) => {
                        let (la, lo, _) = stw_planet_shape::ecef_to_geodetic(cs.position);
                        (la.to_degrees(), lo.to_degrees())
                    }
                    None => args_place(&self.args),
                };
                let (p, up) = place(lat, lon);
                match clock::moment(clock::MOMENTS[i], c.t, lon, p, up) {
                    Some(t) => c.t = t.round(),
                    None => eprintln!("stw: no {} today here", clock::MOMENTS[i]),
                }
            }
            _ => {}
        }
    }

    /// F1 to F8 (ADR 0039, hero scenes): jump to the k-th scene of `apps/stw/scenes.toml`:
    /// its instant and standpoint (eye height and field of view from its flags). Other
    /// scene flags (`--snow`) need a restart with `--scene`.
    fn jump_scene(&mut self, k: usize) {
        let scenes = match clock::load_scenes() {
            Ok(s) => s,
            Err(e) => return eprintln!("stw: {e}"),
        };
        let Some(sc) = scenes.get(k) else { return };
        eprintln!("stw: scene {} ({})", sc.name, sc.note);
        self.clock.t = clock::to_seconds(parse_utc(&sc.utc));
        self.engine.exposure.eye_reset = true;
        let Some(st) = &sc.stand else { return };
        let v: Vec<f64> = st.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if v.len() < 3 {
            return eprintln!("stw: scene {}: bad stand {st}", sc.name);
        }
        let st = (v[0], v[1], v[2], v.get(3).copied().unwrap_or(-1.0));
        let eye = scene_flag(&sc.flags, "--eye").unwrap_or(camera::EYE_M);
        let fov = scene_flag(&sc.flags, "--fov");
        let path = stand_path(st, eye, fov.unwrap_or(40.0), &self.surface);
        let end = path.frame_count();
        let mut ctl = Controller::new(path, 0, end, self.args.step, true);
        ctl.realtime = self.ctl.realtime;
        ctl.sens = self.ctl.sens;
        enter_stand(&mut ctl, Some(eye), fov, &self.surface);
        self.ctl = ctl;
        self.args.stand = Some(st);
        self.args.eye_m = eye;
        self.args.fov_deg = fov;
        self.engine.taa_reset = true;
    }

    /// One frame into `target`. Returns false when the run is over.
    fn frame(&mut self, gpu: &GpuContext, target: (wgpu::TextureView, u32, u32)) -> bool {
        if self.failed.is_some() {
            return false;
        }
        let now = Instant::now();
        self.frame_start = now;
        let wall_dt = (now - self.last_frame).as_secs_f64();
        self.last_frame = now;
        if self.frames > 0 {
            self.engine.stats.frame_ms.push(wall_dt * 1e3);
            self.all_frame_ms.push(wall_dt * 1e3);
        }
        if self.args.max_seconds.is_some_and(|m| self.started.elapsed().as_secs_f64() > m) {
            return false;
        }
        let tc = Instant::now();
        // pop measurement: the repeated frame replays the last camera exactly, no exposure change
        if self.ctl.body.creative && self.ctl.scroll != 0 {
            self.creative_hint_until = self.t_last + 1.5;
        }
        let next = if self.dt_zero { self.last_cs.clone().map(|c| (c, 0.0)) } else { self.ctl.next(wall_dt, &self.surface) };
        let Some((mut cs, sim_dt)) = next else { return false };
        if let (Some(z), Some(m)) = (self.args.blade_zoom, &self.engine.micro_plant) {
            use stw_flight_camera::SurfaceQuery;
            let d = z.distance(cs.frame_index as f64 * 0.01);
            (cs.position, cs.orientation) = m.blade.view(d);
            cs.near_m = stw_core_coords::near_plane(d);
            cs.d_raw_m = self.surface.distance(cs.position).map_or(d, |h| h.0);
        }
        self.camera_ms = tc.elapsed().as_secs_f64() * 1e3;
        if let Some(log) = self.pose_log.as_mut()
            && !self.dt_zero
        {
            // STW_POSE_LOG (render-core-0012): the drawn camera per frame, for replaying the
            // controller's exact motion as a path (apps/stw/tools/poses_to_path.py).
            let (lat, lon, h) = stw_planet_shape::ecef_to_geodetic(cs.position);
            let (hd, pt) = camera::heading_pitch(&cs);
            let _ = writeln!(log, "{:.10} {:.10} {:.4} {:.6} {:.6} {:.4}", lat.to_degrees(), lon.to_degrees(), h, hd.to_degrees(), pt.to_degrees(), (cs.fov_y_rad as f64).to_degrees());
        }
        if !self.dt_zero {
            // the frame's simulated time: wall time live, the path's fixed step in playback, so
            // a headless run with a rate is still a pure function of the path (rule 3)
            let previous = self.clock.t;
            if let Some(lapse) = self.args.time_lapse {
                self.clock.t = lapse.instant(cs.frame_index);
            }
            self.tick_clock(gpu, sim_dt);
            // Scripted time lapses set instants directly, bypassing clock.rate.
            if self.args.time_lapse.is_some() && sim_dt > 0. {
                self.engine.clock_rate = (self.clock.t - previous) / sim_dt;
            }
        }
        if !self.args.exif {
            self.engine.meter_orbit(self.args.orbit_ev, cs.position, cs.d_raw_m);
        }
        self.engine.walk_contact = self.ctl.mode == Mode::Fly && self.ctl.walk.is_some() && self.ctl.body.grounded;
        let hud = self.engine.overlay_on.get();
        let shown = hud || self.flight_guide || self.creative_hint();
        self.engine.overlay_on.set(shown);
        if shown {
            self.build_hud(&cs);
        }
        let frame = self.engine.render(gpu, &cs, sim_dt, &self.hud, target);
        self.engine.overlay_on.set(hud);
        let info = match frame {
            Ok(i) => i,
            Err(e) => {
                eprintln!("stw: frame failed: {e}");
                self.failed = Some(format!("frame failed: {e}"));
                return false;
            }
        };
        let errors = gpu.take_errors();
        for e in &errors {
            eprintln!("stw: wgpu error: {e}");
        }
        if self.args.headless && let Some(why) = gpu_failure(&errors) {
            // Resources are missing from here on: the image would be black or wrong.
            self.failed = Some(why);
            return false;
        }
        for (pass, id) in &info.report.undeclared {
            eprintln!("stw: WARNING pass {pass} uses {id:?} without declaring it: its order against the writers is luck");
        }
        let timings = self.engine.drain_timings();
        self.all_terrain_cpu_ms.push(info.terrain_cpu_ms);
        self.write_stats(&cs, &info, wall_dt, &timings);
        self.all_gpu.extend(timings);
        self.last_info = info;
        self.last_cs = Some(cs);
        self.frames += 1;
        true
    }

    fn write_stats(&mut self, cs: &CameraState, info: &FrameInfo, wall_dt: f64, timings: &[FrameTimings]) {
        let Some(out) = self.stats_out.as_mut() else { return };
        let (path_id, seg) = match &cs.mode {
            CameraMode::Playback { path_id, segment } => (path_id.as_str(), *segment as i64),
            CameraMode::Interactive => ("interactive", -1),
        };
        // Camera motion since the previous rendered frame against the camera's own speed
        // (smoothness: moved_m / (speed x wall dt) should stay near 1 in steady flight).
        let moved_m = self.last_cs.as_ref().map_or(0.0, |p| (cs.position - p.position).length());
        // Where a slow frame went: this frame's CPU on the render thread, and the time the
        // thread waited for a CPU (scheduler, e.g. nice 19 under load) since the last one.
        let frame_cpu_ms = self.frame_start.elapsed().as_secs_f64() * 1e3;
        let w = sched_wait_ns();
        let sched_wait_ms = match (w, self.sched_wait_ns) {
            (Some(a), Some(b)) => a.saturating_sub(b) as f64 * 1e-6,
            _ => f64::NAN,
        };
        self.sched_wait_ns = w;
        let mf = major_faults();
        let majflt = match (mf, self.majflt) {
            (Some(a), Some(b)) => a.saturating_sub(b) as i64,
            _ => -1,
        };
        self.majflt = mf;
        let ld = info.terrain.loader;
        let hz = [info.horizon.finest as u32, info.horizon.wanted, info.horizon.descs, info.horizon.uploads, info.horizon.generated, info.horizon.near_wanted, info.horizon.near_resident, info.horizon.near_finest as u32, info.horizon.targets];
        let rec = serde_json::json!({
            "moved_m": moved_m, "speed_m_s": cs.speed(), "camera_ms": self.camera_ms, "acquire_ms": self.acquire_ms, "present_ms": self.present_ms, "frame_cpu_ms": frame_cpu_ms, "sched_wait_ms": sched_wait_ms,
            "type": "frame", "graph_frame": info.report.frame_index, "path": path_id, "path_frame": cs.frame_index, "segment": seg,
            "wall_ms": wall_dt * 1e3, "cpu_record_ms": info.report.cpu_ms_record, "engine_cpu_ms": info.engine_cpu_ms, "grass_cpu_ms": info.grass_cpu_ms,
            "terrain_cpu_ms": info.terrain_cpu_ms, "terrain_residency_ms": info.terrain.cpu_residency_ms, "terrain_select_cpu_ms": info.terrain.cpu_select_ms,
            "generated": info.terrain.generated, "page_uploads": info.terrain.page_uploads, "evicted": info.terrain.evicted, "resident": info.terrain.resident,
            "sel_frame": info.sel.frame, "clusters": info.sel.drawn, "leaves": info.sel.leaves, "fallback": info.sel.fallback, "stale": info.sel.stale,
            "missing": info.sel.missing, "capped": info.sel.capped, "overflow": info.sel.overflow, "near_missing": info.sel.near_missing, "near_fallback": info.sel.near_fallback,
            "majflt": majflt, "page_loaded": ld.loaded, "page_pending": ld.pending, "page_warm_q": ld.warm_queued, "page_load_max_ms": ld.max_ms, "res_parts": info.terrain.res_parts,
            "height_m": info.height_m, "d_m": cs.d_raw_m, "band": format!("{:?}", cs.band), "ev100": info.ev100, "e_sun_g": info.e_sun_g, "e_sky_g": info.e_sky_g, "wb": info.white_balance, "ground_albedo": info.ground_albedo, "celestial": [info.celestial.discs, info.celestial.milky_way, info.celestial.stars], "lut_recomputes": info.lut_recomputes, "horizon": hz,
            "guard_violations": info.report.guard_violations.len(),
        });
        let mut rec = rec;
        rec["cpu_parts"] = serde_json::json!(info.cpu_parts);
        rec["moon_key"] = serde_json::json!(info.moon_key);
        rec["observer"] = serde_json::json!({"eye": self.engine.exposure.eye_active, "eye_adapt_cd_m2": self.engine.exposure.eye.adapt_luminance(), "metered_cd_m2": self.engine.exposure.metered});
        rec["pvt"] = serde_json::json!([info.pvt.baked, info.pvt.queued, info.pvt.resident, info.pvt.requested, info.pvt.evicted, info.pvt.atlas_full]);
        let _ = writeln!(out, "{rec}");
        for t in timings {
            let passes: serde_json::Map<String, serde_json::Value> = t.passes.iter().map(|(n, ms)| (n.to_string(), (*ms).into())).collect();
            let rec = serde_json::json!({"type": "gpu", "graph_frame": t.frame_index, "gpu_ms_total": t.gpu_ms_total, "cpu_ms_frame": t.cpu_ms_frame, "cpu_ms_record": t.cpu_ms_record, "passes": passes});
            let _ = writeln!(out, "{rec}");
        }
        let _ = out.flush();
    }

    fn creative_hint(&self) -> bool {
        self.ctl.body.creative && self.t_last < self.creative_hint_until && !self.engine.overlay_on.get()
    }

    fn build_hud(&mut self, cs: &CameraState) {
        let hint = self.creative_hint();
        let h = &mut self.hud;
        h.clear();
        if self.flight_guide || hint {
            let line = |grid: &mut TextGrid, key: &str, action: &str| {
                grid.spans(&[(Tone::Yellow, &format!(" {key:<13}")), (Tone::White, &format!("{action:<24}"))]);
            };
            if self.ctl.body.creative {
                line(h, "CREATIVE", &format!("{}   I HELP", fmt_speed(self.ctl.creative_target())));
                if self.flight_guide {
                    for (key, action) in [
                        ("WASD", "MOVE LEVEL"), ("SPACE", "RISE"), ("SHIFT", "DESCEND"),
                        ("WHEEL OR +/-", "CHANGE SPEED"), ("CTRL", "DOUBLE SPEED"),
                        ("M / 2X SPACE", "RESUME GRAVITY"), ("F", "LAND NOW"),
                        ("X", "PLANE"), ("Z", "ABOVE CLOUDS"), ("I", "CLOSE GUIDE"),
                    ] { line(h, key, action); }
                }
                return;
            }
            line(h, "FLIGHT", "I  CLOSE GUIDE");
            line(h, "M", "CREATIVE FLIGHT");
            if let Some(p) = self.ctl.body.plane {
                line(h, &format!("{:.0} M/S", p.speed), &format!("SET {:.0}   {:.0} M AGL", p.target_speed(self.ctl.held.run), cs.d_raw_m));
            }
            for (key, action) in [
                ("X", "PLANE / HOVER"), ("Z", "ABOVE CLOUDS"), ("F", "LAND / FREE CAMERA"),
                ("W / S", "CLIMB / DIVE"), ("A / D", "BANK LEFT / RIGHT"),
                ("E / Q", "FASTER / SLOWER"), ("WHEEL OR +/-", "ADJUST CRUISE SPEED"),
                ("HOLD SHIFT", "BOOST UP TO 600 M/S"), ("CLICK + MOVE", "LOOK AROUND"),
                ("SPACE", "CENTER VIEW"), ("Y", "WEATHER"), ("1 - 7", "TIME OF DAY"),
            ] { line(h, key, action); }
            return;
        }
        let s = &self.engine.stats;
        let i = &self.last_info;
        let fps = 1e3 / s.frame_ms.mean();
        h.line(Tone::Cyan, "SIMULATE THE WORLD - DIVE (RENDER-CORE-0010)   TAB FLY/PLAYBACK  H HUD  P PAUSE  T/G TIME  L LEVELS  ESC ESC QUIT");
        h.line(
            Tone::White,
            &format!(
                "FPS {:5.1}   FRAME P50 {:6.2} P99 {:6.2} MS   GPU {:5.2} MS   CPU RECORD {:4.2} MS   {}X{}  {}",
                fps,
                s.frame_ms.pct(0.5),
                s.frame_ms.pct(0.99),
                s.gpu_total.pct(0.5),
                s.cpu_record.pct(0.5),
                self.engine.width,
                self.engine.height,
                self.gpu_name
            ),
        );
        let mode = match self.ctl.mode {
            Mode::Playback => {
                let seg = match &cs.mode {
                    CameraMode::Playback { segment, .. } => self.ctl.path.segments[*segment as usize].name.clone(),
                    _ => String::new(),
                };
                format!(
                    "PLAYBACK {}  FRAME {}/{}  SEG {}  STEP {}{}",
                    self.ctl.path.name,
                    cs.frame_index,
                    self.ctl.path.frame_count(),
                    seg,
                    self.ctl.step,
                    if self.ctl.paused { "  PAUSED" } else { "" }
                )
            }
            Mode::Fly => {
                let esc = if self.esc_at.is_some_and(|t| t.elapsed().as_secs_f64() < 2.0) { "   ESC AGAIN TO QUIT" } else { "" };
                let look = if self.captured { "MOUSE LOOK (ESC FREES)" } else { "CLICK TO LOOK" };
                match (self.ctl.walk, self.ctl.body.plane) {
                    (Some(_), _) => format!(
                        "WALK {:.1} M/S  WASD  SHIFT SPRINT {:.1}  CTRL WALK {:.1}  SPACE JUMP  F FLY  {look}{esc}",
                        self.ctl.body.vel.length(),
                        camera::SPRINT_M_S,
                        camera::WALK_M_S
                    ),
                    (None, Some(p)) => format!(
                        "PLANE {:.0} M/S SET {:.0}  A/D BANK  W/S CLIMB/DIVE  E/Q SPEED  SHIFT BOOST  I HELP  X HOVER  F LAND",
                        p.speed, p.target_speed(self.ctl.held.run)
                    ),
                    (None, None) if self.ctl.body.creative => format!(
                        "CREATIVE {}  WASD MOVE  SPACE UP  SHIFT DOWN  CTRL X2  WHEEL SPEED  M GRAVITY  F LAND  I HELP",
                        fmt_speed(self.ctl.creative_target())
                    ),
                    (None, None) => format!(
                        "FLY {} (SET {}{})  WASD  SPACE/E UP  C/Q DOWN  WHEEL SPEED  SHIFT X5  CTRL X0.2  B HEIGHT-SPEED  F WALK  {look}{esc}",
                        fmt_speed(self.ctl.body.vel.length()),
                        fmt_speed(self.ctl.fly_speed),
                        if self.ctl.fly_auto { ", AUTO" } else { "" }
                    ),
                }
            }
        };
        h.line(Tone::White, &mode);
        let (y, mo, d, hh, mi, _) = self.engine.utc;
        h.line(
            Tone::White,
            &format!(
                "HEIGHT {} GROUND {:.1} M  D {}  BAND {:?}  V {}  EV100 {:.1}  {}",
                fmt_m(i.height_m),
                i.ground_m,
                fmt_m(cs.d_raw_m),
                cs.band,
                fmt_speed(cs.speed()),
                i.ev100,
                if self.engine.exposure.eye_active { format!("EYE ADAPTED TO {:.2e} CD/M2", self.engine.exposure.eye.adapt_luminance()) } else { "CAMERA".to_string() }
            ),
        );
        let (lt, zone) = clock::mountain_time(self.clock.t);
        let (moon_el, moon_lit) = clock::sky(self.clock.t).map_or((0.0, 0.0), |k| {
            let p = cs.position;
            let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(p);
            let up = stw_planet_shape::normal_from_geodetic(lat, lon);
            (k.moon_dir_from(p).dot(up).clamp(-1.0, 1.0).asin().to_degrees(), k.moon_phase(p).1)
        });
        let rate = match self.clock.rate {
            0.0 => "PAUSED".to_string(),
            r => format!("X{r:.0}"),
        };
        h.line(
            Tone::White,
            &format!(
                "{:04}-{:02}-{:02} {:02}:{:02} {zone} ({y}-{mo:02}-{d:02} {hh:02}:{mi:02} UTC)  CLOCK {rate}  SUN EL {:.1} AZ {:.1}  MOON EL {:.1} {:.0}% LIT{}  GROUND LIGHT: KEY {:.1} SKY {:.2} W/M2",
                lt.0, lt.1, lt.2, lt.3, lt.4, i.sun_el_deg, i.sun_az_deg, moon_el, moon_lit * 100.0, if i.moon_key { " (THE LIGHT)" } else { "" }, i.e_sun_g, i.e_sky_g
            ),
        );
        h.line(Tone::Grey, &format!("DATA {}{}", self.season.to_string().to_uppercase(), if self.season_pending.is_some() || self.season_job.is_some() { "  (LOADING NEW SEASON)" } else { "" }));
        h.line(Tone::Grey, &format!("WEATHER {}  {KEY_HELP}", engine::WEATHER[self.engine.weather.preset]));
        let yn = |b: bool| if b { "YES" } else { "NO" };
        h.line(
            Tone::White,
            &format!(
                "CELESTIAL.SKY ({} STARS)  DISCS {}  MILKY WAY {}  STARS {}",
                self.engine.star_profile.to_uppercase(),
                yn(i.celestial.discs),
                yn(i.celestial.milky_way),
                yn(i.celestial.stars)
            ),
        );
        h.line(
            Tone::White,
            &format!(
                "LIGHTING.SUN {}  HORIZON PAGES {} OF {} (L{} TO L{})  +{} THIS FRAME",
                if self.engine.sun_vis { "ON" } else { "OFF" },
                i.horizon.descs,
                i.horizon.wanted,
                i.horizon.finest.saturating_sub(horizon::LEVELS - 1),
                i.horizon.finest,
                i.horizon.generated
            ),
        );
        h.blank();
        h.line(Tone::Cyan, "GPU PASS GROUP            P50 MS  P99 MS  BUDGET  OWNER");
        let groups: Vec<(&'static str, f64, f64)> = s.groups.iter().map(|(n, r)| (*n, r.pct(0.5), r.pct(0.99))).collect();
        for (name, p50, p99) in groups {
            let (budget, owner) = group_budget(name).map_or((f64::NAN, ""), |(b, src)| (b, src));
            let tone = if !budget.is_finite() {
                Tone::White
            } else if p99 <= budget {
                Tone::Green
            } else if p99 <= budget * 1.25 {
                Tone::Yellow
            } else {
                Tone::Red
            };
            let b = if budget.is_finite() { format!("{budget:6.2}") } else { "     -".into() };
            h.line(tone, &format!("{name:<24} {p50:7.3} {p99:7.3}  {b}  {owner}"));
        }
        h.blank();
        let c = &i.sel;
        h.line(
            if s.terrain_cpu_ms.pct(0.99) <= 0.2 { Tone::Green } else { Tone::Yellow },
            &format!(
                "TERRAIN CPU {:.2} P99 {:.2} MS (0.2)  DRAWN {} LEAF {} ANC {} STALE {} CAP {} NEW {} PG {} RES {}{}",
                i.terrain_cpu_ms,
                s.terrain_cpu_ms.pct(0.99),
                c.drawn,
                c.leaves,
                c.fallback,
                c.stale,
                c.capped,
                i.terrain.generated,
                i.terrain.page_uploads,
                i.terrain.resident,
                if c.overflow != 0 { format!(" OVF {:#x}", c.overflow) } else { String::new() }
            ),
        );
        h.blank();
        h.line(Tone::Cyan, "PLACEHOLDER SLOTS (IN THE GRAPH, EMPTY)      BUDGET  OWNERS / STATUS");
        for slot in glue::SLOTS {
            h.line(Tone::Grey, &format!("  {:<28} {:9.2}  {} - {}", slot.name, slot.budget_ms, slot.owners, slot.status));
        }
        h.line(Tone::Grey, "  materials: app.surface_resolve stands in   streaming (M0): no slot, CPU residency lives in terrain");
    }

    fn summary(&mut self) -> serde_json::Value {
        let pct = |v: &mut Vec<f64>, p: f64| {
            if v.is_empty() {
                return f64::NAN;
            }
            v.sort_by(|a, b| a.total_cmp(b));
            v[((v.len() - 1) as f64 * p).round() as usize]
        };
        let mut groups: std::collections::BTreeMap<&str, Vec<f64>> = Default::default();
        let mut total = Vec::new();
        for t in &self.all_gpu {
            total.push(t.gpu_ms_total);
            for (n, ms) in &t.passes {
                groups.entry(n).or_default().push(*ms);
            }
        }
        let mut fm = self.all_frame_ms.clone();
        let mut tc = self.all_terrain_cpu_ms.clone();
        let mut g = serde_json::Map::new();
        for (n, v) in groups.iter_mut() {
            g.insert(n.to_string(), serde_json::json!({"min": pct(v, 0.0), "p50": pct(v, 0.5), "p99": pct(v, 0.99), "max": pct(v, 1.0)}));
        }
        serde_json::json!({
            "frames": self.frames, "gpu_frames": self.all_gpu.len(), "wall_s": self.started.elapsed().as_secs_f64(),
            "frame_ms": {"p50": pct(&mut fm, 0.5), "p99": pct(&mut fm, 0.99), "max": pct(&mut fm, 1.0)},
            "fps_mean": self.all_frame_ms.len() as f64 / (self.all_frame_ms.iter().sum::<f64>() / 1e3),
            "gpu_ms_total": {"p50": pct(&mut total, 0.5), "p99": pct(&mut total, 0.99), "max": pct(&mut total, 1.0)},
            "groups": g,
            "terrain_cpu_ms": {"p50": pct(&mut tc, 0.5), "p99": pct(&mut tc, 0.99), "max": pct(&mut tc, 1.0)},
            "gpu": self.gpu_name, "size": [self.engine.width, self.engine.height],
            "path": self.ctl.path.name, "step": self.ctl.step,
        })
    }

    fn finish(&mut self, gpu: &GpuContext) {
        self.engine.finish(gpu);
        let t = self.engine.drain_timings();
        self.all_gpu.extend(t);
        let mut s = self.summary();
        if let Some(m) = stw_render_core::memory::MemoryReport::new(&gpu.device) {
            s["gpu_mem_mb"] = serde_json::json!({"allocated": m.allocated >> 20, "reserved": m.reserved >> 20});
            // STW_GPU_MEM=N: the table by layer and the N largest allocations
            if let Some(n) = std::env::var("STW_GPU_MEM").ok().and_then(|v| v.parse().ok()) {
                eprintln!("stw: {}", m.table(n));
            }
            if m.over_budget() {
                eprintln!("stw: WARNING GPU memory over budget: {} MB reserved", m.reserved >> 20);
            }
        }
        eprintln!("stw: summary {}", serde_json::to_string_pretty(&s).unwrap());
        if let Some(p) = &self.args.stats {
            let _ = std::fs::write(p.with_extension("summary.json"), serde_json::to_string_pretty(&s).unwrap());
        }
    }

    /// Left click captures the mouse (look without holding a button, as in games); the
    /// right button looks while held.
    fn mouse_button(&mut self, right: bool, down: bool) {
        if !right && down {
            self.captured = true;
        }
        self.look = self.captured || (right && down);
    }

    fn mouse_motion(&mut self, dx: f64, dy: f64) {
        if self.look {
            self.ctl.mouse.0 += dx;
            self.ctl.mouse.1 += dy;
        }
    }

    /// Applies the input script's events due now (wall clock from the first frame).
    /// False when the run should end.
    fn replay(&mut self) -> bool {
        let now = Instant::now();
        let t = (now - *self.t0.get_or_insert(now)).as_secs_f64();
        self.t_last = t;
        let Some(sc) = self.script.as_mut() else { return true };
        let due = sc.due(t);
        let (dx, dy) = sc.mouse(self.ctl.sens);
        for a in due {
            let go = match a {
                script::Action::Key(k, d) => self.key(k, d),
                script::Action::Wheel(n) => {
                    self.ctl.scroll += n;
                    true
                }
                script::Action::Button(r, d) => {
                    self.mouse_button(r, d);
                    true
                }
                script::Action::Look(..) => true,
                script::Action::Quit => false,
            };
            if !go {
                return false;
            }
        }
        self.mouse_motion(dx, dy);
        true
    }

    fn key(&mut self, code: KeyCode, down: bool) -> bool {
        let fly = self.ctl.mode == Mode::Fly;
        let h = &mut self.ctl.held;
        match code {
            KeyCode::KeyW => h.forward = down,
            KeyCode::KeyS => h.back = down,
            KeyCode::KeyA => h.left = down,
            KeyCode::KeyD => h.right = down,
            KeyCode::KeyE => h.up = down,
            KeyCode::KeyQ | KeyCode::KeyC => h.down = down,
            KeyCode::ShiftLeft | KeyCode::ShiftRight => h.run = down,
            KeyCode::ControlLeft | KeyCode::ControlRight => {
                h.slow = down;
                if self.ctl.body.creative { self.creative_hint_until = self.t_last + 1.5; }
            }
            KeyCode::Space if fly => {
                let before = self.ctl.body.creative;
                self.ctl.space(down, self.t_last);
                if before != self.ctl.body.creative { self.creative_hint_until = self.t_last + 2.; }
            }
            KeyCode::ArrowLeft => h.turn_left = down,
            KeyCode::ArrowRight => h.turn_right = down,
            KeyCode::ArrowUp => h.turn_up = down,
            KeyCode::ArrowDown => h.turn_down = down,
            _ if !down => {}
            // Esc frees a captured mouse; quitting takes a second Esc within 2 s (players
            // press Esc to get the mouse back, valley-view-0002).
            KeyCode::Escape => {
                if self.captured {
                    self.captured = false;
                    self.look = false;
                } else if self.esc_at.is_some_and(|t| t.elapsed().as_secs_f64() < 2.0) {
                    return false;
                } else {
                    self.esc_at = Some(Instant::now());
                }
            }
            // A standpoint has no path to play back (Tab used to freeze the view there).
            KeyCode::Tab if self.args.stand.is_none() => self.ctl.toggle_mode(),
            KeyCode::KeyM => {
                self.ctl.toggle_creative();
                self.creative_hint_until = self.t_last + 2.;
                self.engine.taa_reset = true;
            }
            KeyCode::KeyI => self.flight_guide = !self.flight_guide,
            KeyCode::KeyZ => {
                if let Some(cs) = &self.ctl.last {
                    let height = self.engine.cruise_height(cs.position);
                    self.ctl.over_clouds(&self.surface, height);
                    self.engine.reset_light_history();
                }
            }
            KeyCode::KeyX => {
                self.ctl.toggle_plane(&self.surface);
                self.engine.taa_reset = true;
            }
            KeyCode::KeyY => {
                let w = &mut self.engine.weather;
                w.preset = (w.preset + 1) % engine::WEATHER.len();
                eprintln!("stw: weather {}", w.preset);
            }
            KeyCode::KeyV | KeyCode::KeyF if fly => {
                self.ctl.clear_tap();
                if self.ctl.walk.is_some() {
                    self.ctl.walk = None;
                } else {
                    let eye = if self.args.eye_m <= 10.0 { self.args.eye_m } else { camera::EYE_M };
                    self.ctl.land(&self.surface, eye);
                    self.engine.taa_reset = true;
                }
            }
            KeyCode::KeyB => self.ctl.fly_auto = !self.ctl.fly_auto,
            KeyCode::KeyH => self.engine.overlay_on.set(!self.engine.overlay_on.get()),
            KeyCode::Space | KeyCode::KeyP => self.ctl.paused = !self.ctl.paused,
            KeyCode::KeyT | KeyCode::KeyG | KeyCode::Period | KeyCode::Comma | KeyCode::KeyR | KeyCode::Digit1 | KeyCode::Digit2 | KeyCode::Digit3 | KeyCode::Digit4 | KeyCode::Digit5 | KeyCode::Digit6 | KeyCode::Digit7 => {
                let shift = self.ctl.held.run;
                self.clock_key(code, shift)
            }
            KeyCode::F1 | KeyCode::F2 | KeyCode::F3 | KeyCode::F4 | KeyCode::F5 | KeyCode::F6 | KeyCode::F7 | KeyCode::F8 if down => {
                let k = [KeyCode::F1, KeyCode::F2, KeyCode::F3, KeyCode::F4, KeyCode::F5, KeyCode::F6, KeyCode::F7, KeyCode::F8].iter().position(|&c| c == code).unwrap_or(0);
                self.jump_scene(k)
            }
            KeyCode::KeyL => self.engine.debug_levels = !self.engine.debug_levels,
            KeyCode::Equal => self.ctl.scroll += 1,
            KeyCode::Minus => self.ctl.scroll -= 1,
            KeyCode::BracketRight => self.ctl.step = (self.ctl.step * 2).min(64),
            KeyCode::BracketLeft => self.ctl.step = (self.ctl.step / 2).max(1),
            _ => {}
        }
        true
    }
}

fn fmt_m(m: f64) -> String {
    if m.abs() >= 10_000.0 { format!("{:.1} KM", m / 1e3) } else { format!("{m:.1} M") }
}

fn fmt_speed(v: f64) -> String {
    if v >= 1_000.0 { format!("{:.2} KM/S", v / 1e3) } else { format!("{v:.1} M/S") }
}

// ------------------------------------------------------------------ window

struct Windowed {
    window: Arc<Window>,
    gpu: GpuContext,
    surface: WindowSurface<'static>,
    run: Run,
    /// `--record` in the window: the presented images as a screen recording.
    rec: Option<record::Recorder>,
    /// Cursor grabbed and hidden (follows `run.captured`).
    grabbed: bool,
    commands: Option<std::sync::mpsc::Receiver<String>>,
    clips: Option<PathBuf>,
    clip_id: u32,
}

impl Windowed {
    /// Grabs and hides the cursor while the mouse is captured (X11 offers Confined, Wayland
    /// Locked); raw device motion keeps arriving either way.
    fn sync_cursor(&mut self) {
        if self.run.captured == self.grabbed {
            return;
        }
        self.grabbed = self.run.captured;
        if self.grabbed {
            let _ = self.window.set_cursor_grab(CursorGrabMode::Confined).or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Locked));
        } else {
            let _ = self.window.set_cursor_grab(CursorGrabMode::None);
        }
        self.window.set_cursor_visible(!self.grabbed);
    }

    fn stop_recording(&mut self) {
        if let Some(mut r) = self.rec.take() {
            let saved = r.finish(&self.gpu);
            if self.commands.is_some() {
                self.window.set_title("Simulate the World");
                eprintln!("stw: clip {}", if saved { "saved" } else { "failed" });
            }
            eprintln!("stw: recording closed ({} captures dropped: ring busy)", r.dropped);
        }
    }

    fn toggle_clip(&mut self) {
        if self.rec.is_some() {
            self.stop_recording();
            return;
        }
        let Some(dir) = &self.clips else {
            eprintln!("stw: clip unavailable");
            return;
        };
        self.clip_id += 1;
        let path = dir.join(format!("clip-{:03}.mp4", self.clip_id));
        let w = self.surface.config.width & !1;
        self.rec = Some(record::Recorder::new(&path, self.surface.config.format, self.run.args.record_fps, w.max(2)));
        self.window.set_title("REC   •   Simulate the World");
        eprintln!("stw: clip started");
    }

    fn report_view(&self) {
        let view = if self.run.ctl.body.creative { "creative" } else if self.run.ctl.body.plane.is_some() { "plane" } else if self.run.ctl.walk.is_some() { "walk" } else { "fly" };
        eprintln!("stw: view {view} {}", self.run.engine.overlay_on.get());
    }

    fn finish(&mut self) {
        self.stop_recording();
        self.run.finish(&self.gpu);
    }
}

struct App {
    args: Option<Args>,
    state: Option<Windowed>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let args = self.args.take().unwrap();
        let (ww, wh) = args.window.unwrap_or(args.size);
        let scripted = args.input_script.is_some();
        // The launcher stays responsive while the synchronous preload owns this thread.
        let launching = std::env::var_os("STW_LAUNCHER").is_some();
        let attrs = Window::default_attributes()
            .with_visible(!launching)
            .with_title(if launching { "Simulate the World" } else { "Simulate the World: Dive skeleton" })
            .with_inner_size(winit::dpi::PhysicalSize::new(ww, wh))
            // A scripted run must not take the keyboard from whoever is at the desktop.
            .with_active(!scripted);
        let window = Arc::new(el.create_window(attrs).expect("window"));
        let size = window.inner_size();
        let (gpu, mut surface) = GpuContext::windowed(window.clone(), size.width, size.height, &ContextDesc::reference()).expect("device");
        // render-core picks Immediate (no vsync) for timing; a window people watch wants
        // vsync: ~600 uncapped fps tear on the desktop's monitors (render-core-0011).
        let caps = surface.surface.get_capabilities(&gpu.adapter);
        let modes = caps.present_modes;
        eprintln!("stw: present modes {modes:?}, asked {:?}", args.present);
        if modes.contains(&args.present) {
            surface.config.present_mode = args.present;
        }
        let clips = std::env::var_os("STW_CLIP_DIR").map(PathBuf::from)
            .filter(|_| launching && caps.usages.contains(wgpu::TextureUsages::COPY_SRC));
        if args.record.is_some() || clips.is_some() {
            assert!(caps.usages.contains(wgpu::TextureUsages::COPY_SRC), "--record: the swapchain cannot be copied");
            surface.config.usage |= wgpu::TextureUsages::COPY_SRC;
        }
        // Fifo with 1 frame of latency: on the reference desktop (X11, four 60 Hz monitors)
        // latency 2 stalled `present` for 4 vsyncs on 23 of 852 frames, 1 on 3 of 681.
        surface.config.desired_maximum_frame_latency = args.frame_latency;
        surface.surface.configure(&gpu.device, &surface.config);
        eprintln!(
            "stw: {} ({:?}), surface {:?} {}x{} {:?}",
            gpu.adapter_info.name, gpu.adapter_info.backend, surface.config.format, surface.config.width, surface.config.height, surface.config.present_mode
        );
        let rec = args.record.as_ref().map(|p| {
            record::Recorder::new(p, surface.config.format, args.record_fps, args.record_width)
        });
        let run = Run::new(&gpu, args, surface.config.format);
        if launching {
            window.set_visible(true);
        }
        eprintln!("stw: keys: {}", KEY_HELP.to_lowercase());
        el.set_control_flow(ControlFlow::Poll);
        window.request_redraw();
        let commands = launching.then(|| {
            let (tx, rx) = std::sync::mpsc::sync_channel(16);
            std::thread::spawn(move || {
                for line in std::io::stdin().lines().map_while(Result::ok) {
                    if tx.send(line).is_err() {
                        break;
                    }
                }
            });
            rx
        });
        self.state = Some(Windowed { window, gpu, surface, run, rec, grabbed: false, commands, clips, clip_id: 0 });
    }

    fn device_event(&mut self, _el: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        let Some(s) = self.state.as_mut() else { return };
        if s.run.script.is_some() {
            return;
        }
        if let DeviceEvent::MouseMotion { delta } = event {
            s.run.mouse_motion(delta.0, delta.1);
        }
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(s) = self.state.as_mut() else { return };
        let scripted = s.run.script.is_some();
        match event {
            WindowEvent::CloseRequested => {
                s.finish();
                el.exit();
            }
            WindowEvent::Resized(sz) if sz.width > 0 && sz.height > 0 => {
                if s.clips.is_some() && (sz.width, sz.height) != (s.surface.config.width, s.surface.config.height) {
                    // The encoder's raw input dimensions are fixed for each clip.
                    s.stop_recording();
                }
                s.surface.config.width = sz.width;
                s.surface.config.height = sz.height;
                s.surface.surface.configure(&s.gpu.device, &s.surface.config);
            }
            WindowEvent::KeyboardInput { event, .. } if !scripted => {
                if event.repeat && matches!(event.physical_key, PhysicalKey::Code(KeyCode::KeyM | KeyCode::Space | KeyCode::KeyI | KeyCode::KeyZ | KeyCode::KeyX | KeyCode::KeyY | KeyCode::KeyF | KeyCode::KeyV)) {
                    return;
                }
                if s.commands.is_some() && event.physical_key == PhysicalKey::Code(KeyCode::F9) {
                    if event.state == ElementState::Pressed && !event.repeat {
                        s.toggle_clip();
                    }
                    return;
                }
                if let PhysicalKey::Code(code) = event.physical_key
                    && !s.run.key(code, event.state == ElementState::Pressed)
                {
                    s.finish();
                    el.exit();
                }
                if s.commands.is_some() && event.state == ElementState::Pressed {
                    s.report_view();
                }
                s.sync_cursor();
            }
            WindowEvent::MouseInput { state, button: b @ (MouseButton::Right | MouseButton::Left), .. } if !scripted => {
                s.run.mouse_button(b == MouseButton::Right, state == ElementState::Pressed);
                s.sync_cursor();
            }
            WindowEvent::Focused(false) if !scripted => {
                s.run.captured = false;
                s.run.look = false;
                s.run.ctl.held = camera::Held::default();
                s.run.ctl.clear_tap();
                s.run.wheel_remainder = 0.;
                s.sync_cursor();
            }
            WindowEvent::MouseWheel { delta, .. } if !scripted => {
                // Preserve fractional wheel events from high-resolution mice and trackpads.
                s.run.wheel_remainder += match delta {
                    MouseScrollDelta::LineDelta(_, y) => f64::from(y),
                    MouseScrollDelta::PixelDelta(p) => p.y / 40.0,
                };
                let steps = s.run.wheel_remainder.trunc() as i32;
                s.run.wheel_remainder -= f64::from(steps);
                s.run.ctl.scroll += steps;
            }
            WindowEvent::RedrawRequested => {
                while let Some(cmd) = s.commands.as_ref().and_then(|rx| rx.try_recv().ok()) {
                    match cmd.as_str() {
                        "quit" => {
                            s.finish();
                            el.exit();
                            return;
                        }
                        "record" => s.toggle_clip(),
                        "hud" => { s.run.key(KeyCode::KeyH, true); }
                        "creative" => { s.run.key(KeyCode::KeyM, true); }
                        "guide" => { s.run.key(KeyCode::KeyI, true); }
                        "cloudtop" => { s.run.key(KeyCode::KeyZ, true); }
                        "plane" => { s.run.key(KeyCode::KeyX, true); }
                        cmd if cmd.starts_with("weather ") => {
                            if let Ok(i) = cmd[8..].parse::<usize>() && i < engine::WEATHER.len() {
                                s.run.engine.weather.preset = i;
                            }
                        }
                        cmd if cmd.starts_with("time ") => {
                            let keys = [KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7];
                            if let Ok(i) = cmd[5..].parse::<usize>() && let Some(&key) = keys.get(i) {
                                s.run.clock_key(key, false);
                            }
                        }
                        "view" => { s.run.key(KeyCode::KeyF, true); }
                        _ => continue,
                    }
                    s.report_view();
                }
                if !s.run.replay() {
                    s.finish();
                    el.exit();
                    return;
                }
                let ta = Instant::now();
                let acquired = s.surface.surface.get_current_texture();
                s.run.acquire_ms = ta.elapsed().as_secs_f64() * 1e3;
                let frame = match acquired {
                    wgpu::CurrentSurfaceTexture::Success(t) | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
                    other => {
                        eprintln!("stw: skipping frame: {other:?}");
                        s.surface.surface.configure(&s.gpu.device, &s.surface.config);
                        s.window.request_redraw();
                        return;
                    }
                };
                let view = frame.texture.create_view(&Default::default());
                let (w, h) = (frame.texture.width(), frame.texture.height());
                let go = s.run.frame(&s.gpu, (view, w, h));
                if let Some(r) = s.rec.as_mut() {
                    r.capture(&s.gpu, &frame.texture, s.run.t_last);
                }
                let tp = Instant::now();
                s.gpu.queue.present(frame);
                s.run.present_ms = tp.elapsed().as_secs_f64() * 1e3;
                if s.run.frames == 1 {
                    eprintln!("stw: first frame presented");
                    eprintln!("stw: weather {}", s.run.engine.weather.preset);
                    if s.commands.is_some() {
                        s.report_view();
                    }
                }
                if go {
                    s.window.request_redraw();
                } else {
                    s.finish();
                    el.exit();
                }
            }
            _ => {}
        }
    }
}

// ------------------------------------------------------------------ headless

/// Offscreen live replay (valley-view-0002, `--headless --input-script`): the window's
/// code paths without a window. The script drives the interactive controller on the wall
/// clock, streaming runs non-deterministic (trees apply background placements when ready),
/// and the window's present is emulated: Fifo with one frame in flight, so each frame
/// starts after the previous one's GPU work has finished and at the next vblank of a
/// `--pace` Hz display (default 60). `--record` writes a screen recording (`record.rs`).
fn headless_live(args: Args) -> Result<(), String> {
    let gpu = GpuContext::headless().expect("gpu");
    eprintln!("stw: offscreen live replay on {} ({:?}), {} Hz present emulated", gpu.adapter_info.name, gpu.adapter_info.backend, args.pace_hz);
    let (w, h) = args.window.unwrap_or(args.size);
    let fmt = wgpu::TextureFormat::Rgba8Unorm;
    let target = glue::texture(&gpu, "app.offscreen", w, h, fmt, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
    let mut rec = args.record.as_ref().map(|p| record::Recorder::new(p, fmt, args.record_fps, args.record_width));
    let tick = 1.0 / args.pace_hz;
    let mut run = Run::new(&gpu, args, fmt);
    let start = Instant::now();
    loop {
        if !run.replay() {
            break;
        }
        let view = target.create_view(&Default::default());
        if !run.frame(&gpu, (view, w, h)) {
            break;
        }
        if let Some(r) = rec.as_mut() {
            r.capture(&gpu, &target, run.t_last);
        }
        let tp = Instant::now();
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let t = start.elapsed().as_secs_f64();
        let vblank = (t / tick).ceil() * tick;
        std::thread::sleep(std::time::Duration::from_secs_f64((vblank - t).max(0.0)));
        run.present_ms = tp.elapsed().as_secs_f64() * 1e3;
    }
    run.finish(&gpu);
    if let Some(r) = rec.as_mut() {
        let saved = r.finish(&gpu);
        eprintln!("stw: recording closed ({} captures dropped: ring busy)", r.dropped);
        if !saved {
            return Err("recording not saved (ffmpeg)".into());
        }
    }
    run.failed.map_or(Ok(()), Err)
}

/// Renders the path offscreen (no window); with `--record`, pipes frames to ffmpeg.
/// Recording reads every frame back and blocks on it, so its timings are not valid.
/// `STW_DUMP_LIGHT` (lighting-gi-0014): raw bytes of a graph texture (tightly packed rows).
fn dump_texture(gpu: &stw_render_core::GpuContext, tex: &wgpu::Texture, px_bytes: u32, aspect: wgpu::TextureAspect) -> Vec<u8> {
    let (w, h) = (tex.width(), tex.height());
    let row = (w * px_bytes).div_ceil(256) * 256;
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("app.dump"),
        size: row as u64 * h as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect },
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    gpu.queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let data = buf.slice(..).get_mapped_range().expect("mapped");
    let mut out = Vec::with_capacity((w * h * px_bytes) as usize);
    for y in 0..h as usize {
        out.extend_from_slice(&data[y * row as usize..y * row as usize + (w * px_bytes) as usize]);
    }
    out
}

fn half_to_f32(h: u16) -> f32 {
    let (s, e, m) = ((h >> 15) as u32, ((h >> 10) & 0x1f) as u32, (h & 0x3ff) as u32);
    let v = if e == 0 { m as f32 * 2f32.powi(-24) } else if e == 31 { f32::INFINITY } else { (1.0 + m as f32 / 1024.0) * 2f32.powi(e as i32 - 15) };
    if s == 1 { -v } else { v }
}

fn headless(args: Args) -> Result<(), String> {
    let gpu = GpuContext::headless().expect("gpu");
    eprintln!("stw: headless on {} ({:?})", gpu.adapter_info.name, gpu.adapter_info.backend);
    // Replay the window's presentation pass for movies. Shot dumps use render dimensions.
    let (w, h) = if args.shots.is_empty() { args.window.unwrap_or(args.size) } else { args.size };
    let fmt = wgpu::TextureFormat::Rgba8Unorm;
    let target = glue::texture(&gpu, "app.offscreen", w, h, fmt, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
    let record = args.record.clone();
    let fps = args.record_fps;
    let mut run = Run::new(&gpu, args, fmt);
    // STW_RECORD_CRF=0: lossless luma for temporal measurements (grass flicker metric)
    let crf = std::env::var("STW_RECORD_CRF").unwrap_or_else(|_| "23".into());
    let mut ff = record.map(|out| {
        std::process::Command::new("nice")
            .args(["-n", "19", "ffmpeg", "-loglevel", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s"])
            .arg(format!("{w}x{h}"))
            .args(["-r", &fps.to_string(), "-i", "-"])
            // STW_RECORD_DOWNSCALE=W: area-filtered to W wide (supersampled references)
            .args(std::env::var("STW_RECORD_DOWNSCALE").map_or(vec![], |v| vec!["-vf".to_string(), format!("scale={v}:-2:flags=area")]))
            .args(["-c:v", "libx264", "-preset", "medium", "-crf", &crf, "-pix_fmt", "yuv420p", "-threads", "4"])
            .arg(out)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("ffmpeg")
    });
    let row = (w * 4).div_ceil(256) * 256;
    let readback = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("app.readback"),
        size: row as u64 * h as u64,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let read = |pixels: &mut Vec<u8>| {
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &readback, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        gpu.queue.submit([enc.finish()]);
        readback.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        {
            let data = readback.slice(..).get_mapped_range().expect("mapped");
            for y in 0..h as usize {
                pixels[y * w as usize * 4..(y + 1) * w as usize * 4].copy_from_slice(&data[y * row as usize..y * row as usize + w as usize * 4]);
            }
        }
        readback.unmap();
    };
    if !run.args.shots.is_empty() {
        // Stills: hold each listed path frame for `warm` frames (selection, pages and
        // exposure settle), then write the presented image as PPM.
        std::fs::create_dir_all(&run.args.shots_dir).expect("shots dir");
        if let Some(f) = run.args.shots.iter().find(|&&f| f >= run.ctl.end_frame) {
            // looping would render the first frame under this frame's name
            return Err(format!("--shots {f}: the path ends at frame {}", run.ctl.end_frame - 1));
        }
        if run.args.warm == 0 {
            return Err("--warm 0 renders nothing".into());
        }
        run.ctl.looping = true;
        // `--poses NAME:LAT,LON,HEAD,PITCH:EYE:FOV;...` (with --stand, which sets the profile):
        // the same shots at each pose, NAME-shot-FFFFF.ppm, for one start-up and one GPU slot.
        let poses = flag_value(&std::env::args().collect::<Vec<_>>(), "--poses").unwrap_or_default();
        let poses: Vec<&str> = poses.split(';').filter(|p| !p.is_empty()).collect();
        let stills: Vec<(Option<&str>, u64)> = if poses.is_empty() {
            run.args.shots.iter().map(|&f| (None, f)).collect()
        } else {
            poses.iter().flat_map(|&p| run.args.shots.iter().map(move |&f| (Some(p), f))).collect()
        };
        let start_t = run.clock.t;
        for (pose, f) in stills {
            let mut name = String::new();
            if let Some(p) = pose {
                let (label, at, eye, fov) = parse_pose(p);
                let path = stand_path(at, eye, fov, &run.surface);
                let end = path.frame_count();
                run.ctl = Controller::new(path, 0, end, run.args.step, true);
                name = format!("{label}-");
            }
            run.ctl.looping = true;
            run.ctl.path_frame = f;
            run.clock.t = start_t;
            // without this the next still keeps the last one's exposure (0.24 s of adaptation in
            // 24 frames), cloud drift and TAA history, so images depend on the list's order
            run.engine.restart_scene();
            // STW_RUN_UP=N (lighting-gi-0016): fly the N path frames before the shot first, to
            // see what a moving camera has not finished yet.
            let run_up: u64 = std::env::var("STW_RUN_UP").map_or(0, |v| v.parse().expect("STW_RUN_UP frames"));
            run.ctl.path_frame = f.saturating_sub(run_up * run.args.step.max(1));
            run.ctl.paused = false;
            while run.ctl.path_frame < f {
                let view = target.create_view(&Default::default());
                if !run.frame(&gpu, (view, w, h)) {
                    return Err(format!("shot {f}: the run-up ended early"));
                }
            }
            run.ctl.path_frame = f;
            run.ctl.paused = true;
            // STW_DUMP_LIGHT=K (lighting-gi-0014): light.sun_vis averaged over the last K
            // warm frames (the per-frame jitter TAA would average), plus the last frame's
            // vis.depth, light.sky_vis, color.hdr and camera, next to the shot.
            let dump_k: u32 = std::env::var("STW_DUMP_LIGHT").map_or(0, |v| v.parse::<u32>().expect("STW_DUMP_LIGHT frames")).min(run.args.warm);
            let mut sun_acc = vec![0f32; (w * h) as usize];
            let dump_every: Option<u32> = std::env::var("STW_DUMP_EVERY").ok().map(|v| v.parse().expect("STW_DUMP_EVERY frames"));
            for wi in 0..run.args.warm {
                // STW_GATE=FILE (ADR 0111): 400 frames before the end, write FILE.ready and wait,
                // idle, for FILE.go, so loading and warm-up stay outside a timing run's GPU lock.
                if let Ok(gate) = std::env::var("STW_GATE")
                    && wi + 400 == run.args.warm
                {
                    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
                    std::fs::write(format!("{gate}.ready"), "").expect("STW_GATE");
                    while !std::path::Path::new(&format!("{gate}.go")).exists() {
                        std::thread::sleep(std::time::Duration::from_millis(20));
                    }
                    run.last_frame = Instant::now();
                }
                let view = target.create_view(&Default::default());
                if !run.frame(&gpu, (view, w, h)) {
                    return Err(run.failed.unwrap_or_else(|| format!("shot {f}: the run ended before it was rendered")));
                }
                // STW_DUMP_EVERY=N (lighting-gi-0016): light.sun_vis of every Nth warm frame
                // (raw R16Float), to measure how fast shadows fill in.
                if let Some(n) = dump_every
                    && (wi == 0 || (wi + 1) % n == 0)
                {
                    let raw = dump_texture(&gpu, run.engine.graph.resources().texture(stw_lighting_gi::resources::LIGHT_SUN_VIS), 2, wgpu::TextureAspect::All);
                    std::fs::write(run.args.shots_dir.join(format!("shot-{f:05}.sunvis.w{:04}.f16", wi + 1)), raw).unwrap();
                }
                if dump_k > 0 && wi + dump_k >= run.args.warm {
                    let res = run.engine.graph.resources();
                    let raw = dump_texture(&gpu, res.texture(stw_lighting_gi::resources::LIGHT_SUN_VIS), 2, wgpu::TextureAspect::All);
                    for (a, c) in sun_acc.iter_mut().zip(raw.chunks(2)) {
                        *a += half_to_f32(u16::from_le_bytes([c[0], c[1]])) / dump_k as f32;
                    }
                }
            }
            if dump_k > 0 {
                let stem = run.args.shots_dir.join(format!("{name}shot-{f:05}"));
                let res = run.engine.graph.resources();
                let sv: Vec<u8> = sun_acc.iter().flat_map(|v| v.to_le_bytes()).collect();
                std::fs::write(stem.with_extension("sunvis.f32"), sv).unwrap();
                std::fs::write(stem.with_extension("depth.f32"), dump_texture(&gpu, res.texture(stw_render_core::vis::VIS_DEPTH), 4, wgpu::TextureAspect::DepthOnly)).unwrap();
                std::fs::write(stem.with_extension("skyvis.u8x4"), dump_texture(&gpu, res.texture(stw_lighting_gi::resources::LIGHT_SKY_VIS), 4, wgpu::TextureAspect::All)).unwrap();
                std::fs::write(stem.with_extension("hdr.f16x4"), dump_texture(&gpu, res.texture(stw_render_core::ResourceId::Shared("color.hdr")), 8, wgpu::TextureAspect::All)).unwrap();
                // shading normals (lighting-gi-0014 relief at range): terrain's and the rock's
                for (id, ext, px) in [("terrain.normal", "tnormal.rgb10a2", 4), ("geology.rock_normal", "rnormal.f16x4", 8), ("geology.rock", "rock.u8x4", 4)] {
                    let rid = stw_render_core::ResourceId::Shared(id);
                    std::fs::write(stem.with_extension(ext), dump_texture(&gpu, res.texture(rid), px, wgpu::TextureAspect::All)).unwrap();
                }
                let (cam, vp, sun) = run.engine.last_view;
                let j = serde_json::json!({"w": w, "h": h, "camera_ecef": cam.to_array(), "view_proj_rte_cols": vp.to_cols_array(), "sun_dir": sun.to_array(), "frames_averaged": dump_k});
                std::fs::write(stem.with_extension("view.json"), j.to_string()).unwrap();
            }
            read(&mut pixels);
            let p = run.args.shots_dir.join(format!("{name}shot-{f:05}.ppm"));
            let mut out = std::io::BufWriter::new(std::fs::File::create(&p).expect("ppm"));
            write!(out, "P6\n{w} {h}\n255\n").unwrap();
            for px in pixels.chunks(4) {
                out.write_all(&px[..3]).unwrap();
            }
            let i = &run.last_info;
            eprintln!("stw: shot {} -> {} (height {:.2} m, d {:.3} m, drawn {}, ancestor {}, capped {}, ev100 {:.1})", f, p.display(), i.height_m, run.last_cs.as_ref().map_or(0.0, |c| c.d_raw_m), i.sel.drawn, i.sel.fallback, i.sel.capped, i.ev100);
            eprintln!("stw: light e_sun {:.2} e_sky {:.2} W m^-2 (green), sun_el {:.2} deg, pre_exposure {:.4e}, wb {:?}", i.e_sun_g, i.e_sky_g, i.sun_el_deg, i.pre_exposure, i.white_balance);
            let x = &run.engine.exposure;
            eprintln!("stw: meter frame {:.0} light {:.0} cd/m^2, light share {:.2}, used {:.0}", x.metered, x.light.0, x.light.1, x.observer.adapt_luminance());
            if run.args.debug_levels {
                let pl: Vec<String> = (0..32).filter(|&l| i.sel.per_level[l] > 0).map(|l| format!("{l}:{}", i.sel.per_level[l])).collect();
                eprintln!("stw: per_level {} cap {} missing {} stale {} overflow {}", pl.join(" "), i.sel.cap, i.sel.missing, i.sel.stale, i.sel.overflow);
            }
        }
    }
    let mut pop_out = run.args.pop_out.as_ref().map(|p| std::io::BufWriter::new(std::fs::File::create(p).expect("pop out")));
    let mut pixels_b = vec![0u8; (w * h * 4) as usize];
    let ref_spp: u64 = std::env::var("STW_REF_SPP").map_or(0, |v| v.parse().expect("STW_REF_SPP samples"));
    run.engine.ref_spp = ref_spp;
    // STW_MOTION_DUMP=PREFIX (bench/motion): every frame's luma (u8), half-resolution
    // `vis.depth` (f32) and unjittered camera, for motion-compensated pop and shimmer checks.
    let mut motion = std::env::var("STW_MOTION_DUMP").ok().map(|p| {
        ["luma", "depth", "jsonl"].map(|e| std::io::BufWriter::new(std::fs::File::create(format!("{p}.{e}")).expect("motion dump")))
    });
    while run.args.shots.is_empty() {
        let view = target.create_view(&Default::default());
        let prev_pos = run.last_cs.as_ref().map(|c| c.position);
        if !run.frame(&gpu, (view, w, h)) {
            break;
        }
        let pf = run.last_cs.as_ref().map_or(0, |c| c.frame_index);
        if run.args.pop_frames.contains(&pf) {
            // A: this frame. B: same camera (path paused, no exposure change), LOD from the
            // previous frame's camera, one more round of cache bakes.
            read(&mut pixels);
            run.engine.materials_lod = prev_pos;
            run.dt_zero = true;
            // same frame index: per-frame jitter elsewhere (lighting.sun) must not count
            run.engine.frame -= 1;
            let view = target.create_view(&Default::default());
            run.frame(&gpu, (view, w, h));
            run.dt_zero = false;
            std::mem::swap(&mut pixels, &mut pixels_b);
            read(&mut pixels);
            std::mem::swap(&mut pixels, &mut pixels_b);
            let luma = |p: &[u8]| 0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64;
            let (mut n2, mut maxd, mut sum) = (0u64, 0.0f64, 0.0f64);
            for (a, b) in pixels.chunks(4).zip(pixels_b.chunks(4)) {
                let d = (luma(a) - luma(b)).abs();
                if d > 2.0 {
                    n2 += 1;
                }
                maxd = maxd.max(d);
                sum += d;
            }
            let np = (w * h) as f64;
            let rec = serde_json::json!({"path_frame": pf, "pop_share": n2 as f64 / np, "pixels_over_2": n2, "max_levels": maxd, "mean_abs_levels": sum / np, "d_m": run.last_cs.as_ref().map_or(0.0, |c| c.d_raw_m), "pvt": [run.last_info.pvt.baked, run.last_info.pvt.queued, run.last_info.pvt.resident]});
            eprintln!("stw: pop {rec}");
            if let Some(o) = pop_out.as_mut() {
                let _ = writeln!(o, "{rec}");
                let _ = o.flush();
            }
        }
        if let Some(ff) = ff.as_mut() {
            read(&mut pixels);
            if ref_spp > 1 {
                // STW_REF_SPP=K reference (render-core-0012): the same frame K times with
                // time frozen and K Halton jitters (TAA off), averaged in linear light.
                let lin: Vec<f32> = (0..256).map(|c| {
                    let c = c as f32 / 255.0;
                    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
                }).collect();
                let mut acc: Vec<f32> = pixels.iter().map(|&v| lin[v as usize]).collect();
                run.dt_zero = true;
                for _ in 1..ref_spp {
                    let view = target.create_view(&Default::default());
                    run.frame(&gpu, (view, w, h));
                    read(&mut pixels_b);
                    for (a, &b) in acc.iter_mut().zip(&pixels_b) {
                        *a += lin[b as usize];
                    }
                }
                run.dt_zero = false;
                for (i, (p, a)) in pixels.iter_mut().zip(&acc).enumerate() {
                    let v = a / ref_spp as f32;
                    // alpha (every 4th byte) is linear already
                    let e = if i % 4 == 3 { v } else if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
                    *p = (e * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
                }
            }
            ff.stdin.as_mut().unwrap().write_all(&pixels).expect("ffmpeg stdin");
        }
        if let Some([luma, depth, pose]) = motion.as_mut() {
            read(&mut pixels);
            let l: Vec<u8> = pixels.chunks(4).map(|p| (0.2126 * p[0] as f32 + 0.7152 * p[1] as f32 + 0.0722 * p[2] as f32 + 0.5) as u8).collect();
            luma.write_all(&l).expect("motion dump");
            let (rw, rh) = run.args.size;
            let d = dump_texture(&gpu, run.engine.graph.resources().texture(stw_render_core::vis::VIS_DEPTH), 4, wgpu::TextureAspect::DepthOnly);
            for y in (0..rh as usize).step_by(2) {
                for x in (0..rw as usize).step_by(2) {
                    let o = (y * rw as usize + x) * 4;
                    depth.write_all(&d[o..o + 4]).expect("motion dump");
                }
            }
            let (cam, vp, _) = run.engine.last_view;
            let vp = run.engine.taa_prev.map_or(vp, |(v, _, _)| v);
            let i = &run.last_info;
            let j = serde_json::json!({"path_frame": pf, "size": [rw, rh], "cam": cam.to_array(), "vp_cols": vp.to_cols_array(), "d_m": run.last_cs.as_ref().map_or(0.0, |c| c.d_raw_m),
                "fallback": i.sel.fallback, "near_fallback": i.sel.near_fallback, "missing": i.sel.missing, "near_missing": i.sel.near_missing, "stale": i.sel.stale, "generated": i.terrain.generated, "ev100": i.ev100});
            writeln!(pose, "{j}").expect("motion dump");
        }
        if run.frames.is_multiple_of(200) {
            eprintln!("stw: frame {} path frame {}", run.frames, run.ctl.path_frame);
        }
    }
    if let (Ok(out), Some(m)) = (std::env::var("STW_MAT_HASH"), run.engine.materials.as_ref())
        && m.mode == stw_materials::Mode::Pvt
    {
        // materials-0002 determinism: per-page content hashes keyed by page address
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let hs = m.page_hashes(&gpu, &run.engine.graph);
        let mut f = std::io::BufWriter::new(std::fs::File::create(&out).expect("hash out"));
        for (k, hsh) in &hs {
            let _ = writeln!(f, "{} {} {} {hsh:016x}", k[0], k[1], k[2]);
        }
        eprintln!("stw: {} page hashes -> {out}", hs.len());
    }
    run.finish(&gpu);
    if let Some(mut ff) = ff {
        drop(ff.stdin.take());
        let status = ff.wait().map_err(|e| format!("ffmpeg: {e}"))?;
        if !status.success() {
            return Err(format!("ffmpeg: {status}"));
        }
    }
    run.failed.map_or(Ok(()), Err)
}

/// The command line `given` plus the scene's flags it does not already set.
fn with_scene_flags(mut given: Vec<String>, utc: &str, stand: Option<&str>, flags: &[String]) -> Vec<String> {
    let mut scene: Vec<String> = Vec::new();
    if !given.iter().any(|x| x == "--date") {
        scene.extend(["--utc".to_string(), utc.to_string()]);
    }
    if let Some(st) = stand {
        scene.extend(["--stand".to_string(), st.to_string()]);
    }
    scene.extend(flags.iter().cloned());
    // each flag with its values (everything up to the next flag)
    let mut keep = false;
    for x in scene {
        if x.starts_with("--") {
            keep = !given.contains(&x);
        }
        if keep {
            given.push(x);
        }
    }
    given
}

/// `--scene NAME` (ADR 0039): re-runs stw with the scene's flags from `apps/stw/scenes.toml`
/// appended, except those given on the command line, which win (a repeated flag is an error).
fn apply_scene() {
    let a: Vec<String> = std::env::args().collect();
    let Some(i) = a.iter().position(|x| x == "--scene") else { return };
    let name = a.get(i + 1).expect("--scene NAME");
    let scenes = clock::load_scenes().unwrap_or_else(|e| panic!("{e}"));
    let Some(sc) = scenes.iter().find(|s| &s.name == name) else {
        let names: Vec<&str> = scenes.iter().map(|s| s.name.as_str()).collect();
        panic!("--scene {name}: not in {} (have: {})", clock::scenes_file().display(), names.join(", "));
    };
    let given: Vec<String> = a[1..].iter().enumerate().filter(|&(k, _)| k + 1 != i && k + 1 != i + 1).map(|(_, x)| x.clone()).collect();
    let rest = with_scene_flags(given, &sc.utc, sc.stand.as_deref(), &sc.flags);
    eprintln!("stw: scene {} ({}): {}", sc.name, sc.note, rest.join(" "));
    use std::os::unix::process::CommandExt;
    let err = std::process::Command::new(std::env::current_exe().expect("exe")).args(&rest).exec();
    panic!("re-run for --scene: {err}");
}

fn main() {
    apply_scene();
    let args = parse_args();
    if args.headless {
        let run = if args.input_script.is_some() { headless_live(args) } else { headless(args) };
        if let Err(e) = run {
            eprintln!("stw: FAILED: {e}");
            std::process::exit(1);
        }
        return;
    }
    let event_loop = EventLoop::new().expect("event loop");
    let mut app = App { args: Some(args), state: None };
    event_loop.run_app(&mut app).expect("run");
}

#[cfg(test)]
mod tests {
    use super::{SeasonKey, SeasonLoad, default_clock_rate, repeated_flag};

    #[test]
    fn time_lapse_stops_at_arrival() {
        let lapse = super::TimeLapse { start: 0.0, end: 58500.0, seconds: 24.0 };
        assert_eq!(lapse.instant(0), 0.0);
        assert!((0..2400).all(|i| lapse.instant(i) < lapse.instant(i + 1)));
        assert_eq!(lapse.instant(2400), 58500.0);
        assert_eq!(lapse.instant(5400), 58500.0);
    }

    #[test]
    fn a_crescent_from_orbit_keeps_the_daylight_exposure() {
        let day = |el: f64, d| super::engine::visible_day(el.to_radians().sin(), d);
        // 10,000 km up the horizon is 67 deg away: half the globe in view is still sunlit.
        assert_eq!(day(-40.0, 1e7), 1.0);
        assert_eq!(day(-80.0, 1e7), 0.0); // nothing sunlit in view
        assert_eq!(day(30.0, 1e7), 1.0);
        // Low down only the sun overhead counts.
        assert_eq!(day(-10.0, 1e3), 0.0);
    }

    #[test]
    fn orbit_exposure_releases_the_meter() {
        let mut camera = super::engine::Exposure::new(3000.0);
        camera.meter_orbit(14.8, 4.0e6, 1.0);
        assert!((camera.fixed.unwrap().ev100() - 14.8).abs() < 1e-8);
        let normal = camera.program.settings_for(3000.0).ev100();
        camera.meter_orbit(14.8, (1.5e5f64 * 3.0e6).sqrt(), 1.0);
        assert!((camera.fixed.unwrap().ev100() - (14.8 + normal) * 0.5).abs() < 1e-8);
        camera.meter_orbit(14.8, 1.5e5, 1.0);
        assert!(camera.fixed.is_none());
        camera.meter_orbit(14.8, 4.0e6, 0.0); // night side: metered
        assert!(camera.fixed.is_none());
    }

    #[test]
    fn command_line_flags_win_over_the_scenes() {
        let scene = v(&["--eye", "500", "--fov", "40", "--snow"]);
        let run = |a: &[&str]| super::with_scene_flags(v(a), "2026-10-01T00:40", Some("40.6,-111.7,148,-6"), &scene);
        assert_eq!(run(&["--grass"]), v(&["--grass", "--utc", "2026-10-01T00:40", "--stand", "40.6,-111.7,148,-6", "--eye", "500", "--fov", "40", "--snow"]));
        let r = run(&["--eye", "3", "--stand", "40,-111,90", "--snow"]);
        assert_eq!(r, v(&["--eye", "3", "--stand", "40,-111,90", "--snow", "--utc", "2026-10-01T00:40", "--fov", "40"]));
        assert_eq!(repeated_flag(&[v(&["stw"]), r].concat()), None);
        assert!(!run(&["--date", "2026-06-21"]).contains(&"--utc".to_string()));
    }

    #[test]
    fn flags_that_would_be_ignored_are_errors() {
        use super::{idle_flag, unknown_flag};
        assert_eq!(unknown_flag(&v(&["stw", "--stand", "40.7,-111.8,156,2", "--no-lakes", "--clouds-profile", "valley-view"])), None);
        let typo = format!("--{}", "near-shadow"); // built here: a quoted literal would make it known
        assert_eq!(unknown_flag(&v(&["stw", "--grass", &typo])), Some(typo.as_str()));
        assert_eq!(idle_flag(&v(&["stw", "--at", "golden", "--utc", "2012-06-25T21:00"])), Some(("--at", "--date")));
        assert_eq!(idle_flag(&v(&["stw", "--at", "golden", "--date", "2012-06-25"])), None);
        assert_eq!(idle_flag(&v(&["stw", "--eye", "3"])), Some(("--eye", "--stand")));
    }

    #[test]
    fn a_new_hour_or_snow_day_keeps_the_engine() {
        let key = |albedo: &str, lakes, snow: &str, clouds: &str| SeasonKey { albedo: albedo.into(), lakes, snow: snow.into(), clouds: clouds.into() };
        let june = key("v5-june", 6, "off", "default");
        assert!(!key("v5-june", 6, "off", "era5-2012-06-25T18-blcu").needs_new_engine(&june));
        assert!(!key("v5-june", 6, "20130201T1800", "default").needs_new_engine(&june));
        assert!(key("v5-june", 7, "off", "default").needs_new_engine(&june));
        assert!(key("v5-july", 6, "off", "default").needs_new_engine(&june));
        // the worker makes GPU objects for the thread that draws
        fn sent<T: Send>() {}
        sent::<SeasonLoad>();
    }

    #[test]
    fn a_part_that_failed_to_load_keeps_its_old_key() {
        let old = SeasonKey { albedo: "v1".into(), lakes: 12, snow: "a".into(), clouds: "x".into() };
        let new = SeasonKey { snow: "missing".into(), clouds: "y".into(), ..old.clone() };
        assert_eq!(new.clone().loaded(&old, true, false), SeasonKey { clouds: "y".into(), ..old.clone() });
        assert_eq!(new.clone().loaded(&old, false, false), old);
        // no snow field: a new engine for that date would fail after building for seconds
        assert!(SeasonKey { lakes: 1, ..new.clone() }.cannot_be_built(&old));
        assert!(!new.cannot_be_built(&old), "the clouds of that date can still be swapped in");
    }

    #[test]
    fn playback_changes_season_on_the_frame_the_date_does() {
        assert!(super::season_settled(0.0, false));
        assert!(!super::season_settled(0.0, true) && super::season_settled(1.0, true));
    }

    #[test]
    fn a_gpu_error_fails_a_headless_run() {
        assert_eq!(super::gpu_failure(&[]), None);
        let e = ["Validation Error\n\nCaused by: x".to_string(), "Out of Memory".to_string()];
        assert_eq!(super::gpu_failure(&e).unwrap(), "2 GPU errors, first cause: Out of Memory");
        assert_eq!(super::gpu_failure(&e[..1]).unwrap(), "1 GPU errors, first cause: Validation Error");
    }

    #[test]
    fn live_clock_runs_in_real_time() {
        assert_eq!(default_clock_rate(false), 1.0);
        assert_eq!(default_clock_rate(true), 0.0);
    }

    fn rejects<T>(f: impl FnOnce() -> T + std::panic::UnwindSafe) -> bool {
        std::panic::catch_unwind(f).is_err()
    }

    /// A date or time that does not exist used to roll over in silence (February 31 rendered
    /// March 3), so the picture showed another day than the one asked for.
    #[test]
    fn impossible_dates_are_rejected() {
        assert_eq!(super::parse_utc("2028-02-29T23:59:30"), (2028, 2, 29, 23, 59, 30.0));
        for bad in ["2026-02-31T10:00", "2026-13-01T10:00", "2026-06-21T24:30", "2026-06-21T10:75", "2026-06-21T10:00:61", "2026-06-21T10:00:00:9", "2026-06-21-3T10:00"] {
            assert!(rejects(|| super::parse_utc(bad)), "{bad} accepted");
        }
    }

    /// `--stand ... --fov` with the number lost rendered the default 40 degrees, and
    /// `--record --headless` recorded to a file called `--headless`.
    #[test]
    fn a_flag_without_its_value_is_rejected() {
        let a = v(&["stw", "--stand", "40.6,-111.7,148", "--eye", "-1", "--record", "--headless", "--fov"]);
        assert_eq!(super::flag_value(&a, "--eye").as_deref(), Some("-1"));
        assert_eq!(super::flag_value(&a, "--utc"), None);
        assert!(rejects(|| super::flag_value(&a, "--record")));
        assert!(rejects(|| super::flag_value(&a, "--fov")));
    }

    #[test]
    fn poses_need_exactly_their_fields() {
        assert_eq!(super::parse_pose("a:40.6,-111.7,148,-6:1.7:40"), ("a", (40.6, -111.7, 148.0, -6.0), 1.7, 40.0));
        for bad in ["a:40.6,-111.7,148:1.7:40", "a:40.6,-111.7,148,-6,9:1.7:40", "a:40.6,-111.7,148,-6:1.7,2:40", "a:40.6,-111.7,148,-6:1.7:40:24", "a:40.6,-111.7,148,-6:1.7"] {
            assert!(rejects(|| super::parse_pose(bad)), "{bad} accepted");
        }
    }

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn repeated_flags_are_found() {
        assert_eq!(repeated_flag(&v(&["stw", "--utc", "2008-06-12T00:52", "--aod", "0.07"])), None);
        assert_eq!(repeated_flag(&v(&["stw", "--utc", "a", "--rock", "--utc", "b"])), Some("--utc"));
        assert_eq!(repeated_flag(&v(&["stw", "--no-rock", "--no-rock"])), Some("--no-rock"));
        // negative numeric values are values, not flags
        assert_eq!(repeated_flag(&v(&["stw", "--lens-vignetting", "-0.8,0.6,-0.2", "--eye", "-1"])), None);
    }
}
