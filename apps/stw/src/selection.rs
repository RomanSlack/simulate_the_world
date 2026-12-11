//! Terrain glue that stays outside the terrain crate: the distance query the camera
//! needs, and running terrain's CPU cluster selection off the frame thread.
//!
//! Selection is `stw_terrain::select` (terrain-0002, CPU). It costs 100 to 700 ms per
//! frame on a loaded machine, so in the default `Async` mode a worker thread selects
//! for the newest camera while frames keep drawing the last finished selection with the
//! current camera (positions are rebuilt per frame from each cluster's anchor, so an
//! older selection is still placed correctly; only its LOD and frustum lag). To keep
//! the lag from opening holes at the screen edge, the worker selects with a field of
//! view widened by `margin` in tangent space at the same pixel density. `Sync` selects
//! every frame on the frame thread (honest CPU cost, deterministic, slow). terrain-0003
//! (GPU selection) replaces this whole module.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;

use glam::{DVec3, UVec2};
use stw_core_coords::CameraState;
use stw_flight_camera::{DistanceSource, SurfaceQuery};
use stw_terrain::{SelectParams, Selected, Terrain, select};

/// Distance from a point to the terrain, for the flight camera: ellipsoidal height of
/// the point minus terrain's `height_at` at the same latitude and longitude (vertex
/// level 20, about 19 m cells). A vertical height, so not 1-Lipschitz at cliffs
/// (flight-camera spec); good enough for the speed model and the near plane at M2.
pub struct TerrainSurface(pub Arc<Terrain>);

pub const SURFACE_LEVEL: u8 = 20;

impl SurfaceQuery for TerrainSurface {
    fn distance(&self, p: DVec3) -> Option<(f64, DistanceSource)> {
        let (lat, lon, h) = stw_planet_shape::ecef_to_geodetic(p);
        let ground = self.0.height_at(lat.to_degrees(), lon.to_degrees(), SURFACE_LEVEL).0;
        Some((h - ground, DistanceSource::Terrain))
    }
}

/// The camera used for selection: same pose and pixel density, field of view widened
/// so that `tan(fov/2)` grows by `margin`.
pub fn widened(cam: &CameraState, margin: f64) -> CameraState {
    if margin <= 1.0 {
        return *cam;
    }
    let t = (cam.fov_y * 0.5).tan() * margin;
    let fov_y = (2.0 * t.atan()).min(170f64.to_radians());
    let scale = (fov_y * 0.5).tan() / (cam.fov_y * 0.5).tan();
    let viewport = UVec2::new((cam.viewport.x as f64 * scale).round() as u32, (cam.viewport.y as f64 * scale).round() as u32);
    CameraState { fov_y, viewport, ..*cam }
}

/// One finished selection.
pub struct Selection {
    /// Frame whose camera it was made for.
    pub frame: u64,
    pub clusters: Vec<Selected>,
    pub select_ms: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectMode {
    Async,
    Sync,
}

struct Shared {
    request: Mutex<Option<(u64, CameraState)>>,
    wake: Condvar,
    result: Mutex<Option<Selection>>,
    stop: AtomicBool,
}

pub struct Selector {
    pub mode: SelectMode,
    pub params: SelectParams,
    pub margin: f64,
    terrain: Arc<Terrain>,
    shared: Arc<Shared>,
    worker: Option<JoinHandle<()>>,
    /// What frames draw now.
    pub current: Selection,
    /// Selections finished so far (worker or sync).
    pub completed: u64,
}

impl Selector {
    pub fn new(terrain: Arc<Terrain>, mode: SelectMode, params: SelectParams, margin: f64) -> Self {
        let shared = Arc::new(Shared { request: Mutex::new(None), wake: Condvar::new(), result: Mutex::new(None), stop: AtomicBool::new(false) });
        let worker = (mode == SelectMode::Async).then(|| {
            let (sh, t) = (shared.clone(), terrain.clone());
            std::thread::Builder::new()
                .name("stw-terrain-select".into())
                .spawn(move || worker_loop(&sh, &t, params, margin))
                .expect("spawn selection worker")
        });
        let margin = if mode == SelectMode::Sync { 1.0 } else { margin };
        Selector {
            mode,
            params,
            margin,
            terrain,
            shared,
            worker,
            current: Selection { frame: 0, clusters: Vec::new(), select_ms: 0.0 },
            completed: 0,
        }
    }

    /// Hands this frame's camera to selection and returns what to draw now. In `Async`
    /// mode, the first call waits for the first selection (no empty first frame).
    pub fn update(&mut self, frame: u64, cam: &CameraState) -> &Selection {
        match self.mode {
            SelectMode::Sync => {
                let t0 = Instant::now();
                let mut out = std::mem::take(&mut self.current.clusters);
                select(&self.terrain, cam, &self.params, &mut out);
                self.current = Selection { frame, clusters: out, select_ms: t0.elapsed().as_secs_f64() * 1e3 };
                self.completed += 1;
            }
            SelectMode::Async => {
                *self.shared.request.lock().unwrap() = Some((frame, *cam));
                self.shared.wake.notify_one();
                let first = self.completed == 0;
                loop {
                    if let Some(s) = self.shared.result.lock().unwrap().take() {
                        self.current = s;
                        self.completed += 1;
                        break;
                    }
                    if !first {
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
            }
        }
        &self.current
    }
}

impl Drop for Selector {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        self.shared.wake.notify_all();
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}

fn worker_loop(sh: &Shared, t: &Terrain, params: SelectParams, margin: f64) {
    let mut buf = Vec::new();
    loop {
        let (frame, cam) = {
            let mut req = sh.request.lock().unwrap();
            loop {
                if sh.stop.load(Ordering::SeqCst) {
                    return;
                }
                if let Some(r) = req.take() {
                    break r;
                }
                req = sh.wake.wait(req).unwrap();
            }
        };
        let t0 = Instant::now();
        select(t, &widened(&cam, margin), &params, &mut buf);
        let select_ms = t0.elapsed().as_secs_f64() * 1e3;
        let done = Selection { frame, clusters: buf.clone(), select_ms };
        *sh.result.lock().unwrap() = Some(done);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DQuat;

    #[test]
    fn widened_keeps_pixel_density() {
        let cam = CameraState {
            pos: DVec3::new(6.4e6, 0.0, 0.0),
            rot: DQuat::IDENTITY,
            fov_y: 60f64.to_radians(),
            viewport: UVec2::new(1920, 1080),
            near: 1.0,
            cell: [0; 3],
            in_cell: DVec3::ZERO,
        };
        let w = widened(&cam, 1.25);
        assert!((w.px_per_rad() - cam.px_per_rad()).abs() / cam.px_per_rad() < 2e-3);
        assert!(((w.fov_y * 0.5).tan() / (cam.fov_y * 0.5).tan() - 1.25).abs() < 1e-9);
        assert!((w.aspect() - cam.aspect()).abs() < 1e-3);
        assert_eq!(widened(&cam, 1.0).viewport, cam.viewport);
    }
}
