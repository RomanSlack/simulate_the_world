//! `bench/paths/paths.toml`: the golden paths, how each is scored, its stand-in
//! terrain, and its expected pose hashes.

use std::path::PathBuf;
use std::sync::Arc;

use serde::Deserialize;
use stw_flight_camera::{CameraState, FPS, PathFile, evaluate_path, pose_hash};

use crate::standin::{Terrain, TerrainConfig};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub paths_version: String,
    pub path: Vec<PathEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathEntry {
    pub name: String,
    pub file: String,
    /// Unscored segment played until the clocks are warm (rule 3).
    pub warm_segment: String,
    /// Segment `bench quick` measures (only the stress path has one).
    pub quick_segment: Option<String>,
    /// Frames used for the 3-frame determinism hash.
    pub determinism_frames: Vec<u64>,
    /// `pose_hash` (FNV-64, hex) over every played frame, and over the determinism frames.
    pub pose_hash_all: String,
    pub pose_hash_det: String,
    /// Node hash (bench-0007, `det::node_hash`, folded over the determinism frames at
    /// 1920x1080). Cross-machine: the same on every GPU and on llvmpipe.
    pub node_hash_det: Option<String>,
    pub terrain: TerrainConfig,
}

/// `bench/paths/image-hashes.toml`: image hashes pinned per (path, GPU model, driver),
/// because GPU float results are not bit-identical across devices (S2).
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImagePins {
    #[serde(default)]
    pub pin: Vec<ImagePin>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImagePin {
    pub path: String,
    pub gpu: String,
    pub driver: String,
    pub image_hash: String,
}

impl ImagePins {
    /// Missing file: no pins.
    pub fn load() -> ImagePins {
        let p = bench_dir().join("paths/image-hashes.toml");
        match std::fs::read_to_string(&p) {
            Ok(text) => toml::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display())),
            Err(_) => ImagePins::default(),
        }
    }
    pub fn get(&self, path: &str, gpu: &str, driver: &str) -> Option<&str> {
        self.pin.iter().find(|p| p.path == path && p.gpu == gpu && p.driver == driver).map(|p| p.image_hash.as_str())
    }
}

/// `bench/` in the source tree (overridable with `STW_BENCH_DIR`).
pub fn bench_dir() -> PathBuf {
    std::env::var_os("STW_BENCH_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")))
}

pub fn load() -> Manifest {
    let p = bench_dir().join("paths/paths.toml");
    let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    toml::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

impl PathEntry {
    pub fn load_path(&self) -> PathFile {
        let p = bench_dir().join("paths").join(&self.file);
        let text = std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        let path = PathFile::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        assert_eq!(path.name, self.name, "{}: name does not match paths.toml", p.display());
        path
    }

    pub fn terrain(&self, path: &PathFile) -> Terrain {
        Terrain::new(self.terrain.clone(), Arc::clone(path.planet()))
    }
}

/// Frames the bench plays: 0 .. duration * 100 (the terminal pose at t = duration is not
/// a frame, so the stress path has frames 0 to 2,599 as its spec table says).
pub fn played_frames(path: &PathFile) -> u64 {
    (path.duration() * FPS as f64).round() as u64
}

/// The frames of segment `name`, in order.
pub fn segment_frames(path: &PathFile, name: &str) -> Vec<u64> {
    let idx = path.segments.iter().position(|s| s.name == name).unwrap_or_else(|| panic!("{}: no segment {name:?}", path.name));
    (0..played_frames(path)).filter(|&n| path.segment_at(n as f64 / FPS as f64) == idx).collect()
}

pub fn hash_hex(h: u64) -> String {
    format!("{h:016x}")
}

/// Pose hash over `frames` (the surface does not enter the hash).
pub fn pose_hash_of(path: &PathFile, frames: &[u64]) -> u64 {
    let states: Vec<CameraState> = frames.iter().map(|&n| evaluate_path(path, n)).collect();
    pose_hash(&states)
}
