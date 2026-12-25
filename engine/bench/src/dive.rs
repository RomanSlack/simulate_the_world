//! The Dive engine under the bench (bench-0012): `apps/stw`'s `Engine` (the same frame
//! graph the window shows) rendering offscreen, uncapped, with the ballast pass, played
//! by `play` like the stand-in. Paths and determinism frames: `bench/paths/engine.toml`.
//!
//! CPU half (rule 8) of an engine frame: path evaluation with the terrain distance
//! query, `Engine::render`'s work before submit (exposure, sun and sky light, terrain
//! residency and camera records, horizon pages, uniform writes; `engine_cpu_ms`) and
//! render-core's record plus submit (`cpu_ms_record`). Not counted: the frame-pacing
//! wait and the few bookkeeping calls after submit (`end_frame`, readback ring steps).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use serde::Deserialize;
use serde_json::{Value, json};
use stw_app::engine::{Engine, EngineDesc, group_budget};
use stw_app::glue;
use stw_app::overlay::TextGrid;
use stw_app::surface::TerrainSurface;
use stw_flight_camera::{CameraState, DT, PathFile, evaluate_path_with};
use stw_render_core::{FrameGraph, FrameReport, GpuContext, TimingMode};
use stw_terrain::Terrain;

use crate::manifest::bench_dir;
use crate::play::{Player, add_ballast};

/// `terrain_source` of engine scorecards.
pub const SOURCE: &str = "apps/stw engine (terrain pages: GLO-30 + 1 m lidar)";

/// `bench/paths/engine.toml`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineManifest {
    pub paths_version: String,
    pub path: Vec<EnginePath>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnginePath {
    /// Name in the scorecard (the file's own `name` may differ, see engine.toml).
    pub name: String,
    pub file: String,
    pub warm_segment: String,
    /// Segments played unscored after the warm segment and before the scored blocks
    /// (so terrain streaming reaches the scored stretch as in a real flight).
    #[serde(default)]
    pub lead_segments: Vec<String>,
    /// Segment `bench quick` measures (twice); `full` measures every segment but warm.
    pub quick_segment: Option<String>,
    pub determinism_frames: Vec<u64>,
    /// Frames each determinism pose is held before the selection is read back.
    pub hold_frames: u32,
    /// `pose_hash` over the determinism frames (CPU, every machine).
    pub pose_hash_det: Option<String>,
    /// p99 gate for this path, ms: 10.0 for the Dive (ADR 0005), 41.7 for the Valley
    /// View profile (ADR 0019).
    #[serde(default = "default_gate_ms")]
    pub gate_ms: f64,
    /// Profile label in the scorecard ("dive" or "valley-view").
    #[serde(default = "default_profile")]
    pub profile: String,
    /// UTC the sun is computed for, `YYYY-MM-DDTHH:MM` (default: the app's).
    pub utc: Option<String>,
}

fn default_gate_ms() -> f64 {
    10.0
}

fn default_profile() -> String {
    "dive".into()
}

/// `YYYY-MM-DDTHH:MM[:SS]` as the engine's UTC tuple.
pub fn parse_utc(s: &str) -> Result<(i32, u32, u32, u32, u32, f64), String> {
    let bad = || format!("utc {s:?}: want YYYY-MM-DDTHH:MM[:SS]");
    let (d, t) = s.split_once('T').ok_or_else(bad)?;
    let d: Vec<&str> = d.split('-').collect();
    let t: Vec<&str> = t.split(':').collect();
    if d.len() != 3 || t.len() < 2 {
        return Err(bad());
    }
    Ok((
        d[0].parse().map_err(|_| bad())?,
        d[1].parse().map_err(|_| bad())?,
        d[2].parse().map_err(|_| bad())?,
        t[0].parse().map_err(|_| bad())?,
        t[1].parse().map_err(|_| bad())?,
        t.get(2).map_or(Ok(0.0), |x| x.parse()).map_err(|_| bad())?,
    ))
}

pub fn load_manifest() -> EngineManifest {
    let p = bench_dir().join("paths/engine.toml");
    let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    toml::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

impl EnginePath {
    pub fn load_path(&self) -> PathFile {
        let p: PathBuf = bench_dir().join("paths").join(&self.file);
        let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        PathFile::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
    }
}

/// Engine options the bench passes through (the app's `--clouds`, `--micro`).
#[derive(Clone, Copy, Debug, Default)]
pub struct Flags {
    pub clouds: bool,
    pub micro: bool,
    pub trees: bool,
    pub grass: bool,
}

impl Flags {
    pub fn json(&self) -> Value {
        json!({"clouds": self.clouds, "micro": self.micro, "trees": self.trees, "grass": self.grass, "albedo": true, "placeholders": true, "hud": false,
               "target_px": 4.0, "page_uploads": 256, "sun_vis": true, "timing": "groups"})
    }
}

/// The engine as a bench scene. Defaults are the app's (`stw` with no flags), except the
/// HUD, which is off (a debug overlay, not part of the shipped frame).
pub struct DiveScene {
    pub engine: Engine,
    surface: TerrainSurface,
    target: wgpu::Texture,
    hud: TextGrid,
    detail: Vec<(&'static str, f64)>,
}

impl DiveScene {
    #[allow(clippy::too_many_arguments)]
    pub fn new(gpu: &GpuContext, terrain: Arc<Terrain>, flags: Flags, utc: Option<&str>, width: u32, height: u32, ballast_ms: f64, frames_in_flight: usize) -> Result<DiveScene, String> {
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let desc = EngineDesc {
            width,
            height,
            target_format: format,
            placeholders: true,
            target_px: 4.0,
            timing: TimingMode::Groups,
            page_uploads: 256,
            clouds: flags.clouds,
            clouds_snapshot: None,
            clouds_preloaded: None,
            albedo: true,
            micro: flags.micro,
            snow: None,
            materials: None,
            pvt: Default::default(),
            trees: flags.trees,
            grass: flags.grass,
            flowers: flags.grass,
            micro_plant: None,
            taa: false,
            rock: false,
            forest: false,
            shrubs: false,
            flowers: false,
            micro_plant: None,
            sky_horizon: false,
            // water-lakes-0003: on, month of the bench's world date (default October).
            lakes: Some(utc.and_then(|u| u.get(5..7)).and_then(|m| m.parse().ok()).unwrap_or(10)),
            rivers: false,
        };
        let mut engine = Engine::new(gpu, &desc, terrain.clone())?;
        engine.overlay_on.set(false);
        if let Some(u) = utc {
            engine.set_utc(parse_utc(u)?)?;
        }
        engine.graph.max_frames_in_flight = frames_in_flight;
        add_ballast(&mut engine.graph, gpu, ballast_ms);
        let target = glue::texture(gpu, "bench.offscreen", width, height, format, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
        Ok(DiveScene { engine, surface: TerrainSurface(terrain), target, hud: TextGrid::default(), detail: Vec::new() })
    }

    /// Holds path frame `n` for `hold` frames, then reads the GPU terrain selection back
    /// (blocking). Returns (desired-leaf hash, drawn-cluster hash, leaves, drawn).
    pub fn hold_and_select(&mut self, gpu: &GpuContext, path: &PathFile, n: u64, hold: u32) -> (u64, u64, usize, usize) {
        for _ in 0..hold.max(1) {
            self.submit(gpu, path, n, 0.0);
            self.engine.graph.drain_timings();
        }
        let (leaves, drawn) = self.engine.read_selection(gpu);
        self.engine.graph.drain_timings();
        let mut l: Vec<(u8, u8, u32, u32, u8)> = leaves.iter().map(|x| (x.key.face, x.key.level, x.key.i, x.key.j, x.page_level)).collect();
        l.sort_unstable();
        let mut d = drawn;
        d.sort_unstable();
        let fnv = |bytes: &mut dyn Iterator<Item = u8>| bytes.fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3));
        let lh = fnv(&mut l.iter().flat_map(|x| [x.0, x.1, x.4].into_iter().chain(x.2.to_le_bytes()).chain(x.3.to_le_bytes())));
        let dh = fnv(&mut d.iter().flat_map(|x| [x.0, x.1].into_iter().chain(x.2.to_le_bytes()).chain(x.3.to_le_bytes())));
        (lh, dh, l.len(), d.len())
    }
}

impl Player for DiveScene {
    fn submit(&mut self, gpu: &GpuContext, path: &PathFile, n: u64, starve_ms: f64) -> (CameraState, FrameReport, f64) {
        let t = Instant::now();
        let cs = evaluate_path_with(path, n, &self.surface);
        let eval_ms = t.elapsed().as_secs_f64() * 1e3;
        if starve_ms > 0.0 {
            std::thread::sleep(std::time::Duration::from_secs_f64(starve_ms * 1e-3));
        }
        let view = self.target.create_view(&Default::default());
        let (w, h) = (self.target.width(), self.target.height());
        let before_ms = t.elapsed().as_secs_f64() * 1e3;
        let info = self.engine.render(gpu, &cs, DT, &self.hud, (view, w, h)).expect("engine frame");
        self.detail = vec![
            ("path_eval", eval_ms),
            ("terrain_prepare", info.terrain_cpu_ms),
            ("terrain_residency", info.terrain.cpu_residency_ms),
            ("terrain_select", info.terrain.cpu_select_ms),
            ("engine_other", info.engine_cpu_ms - info.terrain_cpu_ms),
            ("horizon_generated", info.horizon.generated as f64),
            ("terrain_generated", info.terrain.generated as f64),
            ("terrain_page_uploads", info.terrain.page_uploads as f64),
        ];
        (cs, info.report, before_ms + info.engine_cpu_ms)
    }
    fn graph(&mut self) -> &mut FrameGraph {
        &mut self.engine.graph
    }
    fn cpu_detail(&self) -> Vec<(&'static str, f64)> {
        self.detail.clone()
    }
}

/// Budget line of an engine timing group (the app's HUD table), for the scorecard.
pub fn budget_of(group: &str) -> Option<(f64, &'static str)> {
    group_budget(group)
}
