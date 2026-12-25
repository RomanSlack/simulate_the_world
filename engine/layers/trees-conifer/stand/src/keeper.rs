//! When the tree map (ADR 0090, [`crate::map`]) is built, uploaded and swapped in. Knows nothing
//! of the GPU, so that a test can fly a camera through it.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use glam::{DMat3, DVec3};

use crate::map::GpuMap;
use crate::near::NearPlacement;

/// Frame of the uploaded tree map.
pub struct MapFrame {
    pub anchor: DVec3,
    pub enu: DMat3,
    pub h0: f64,
    pub cell_i: [f32; 6],
    pub cell_j: [f32; 6],
    pub origin: [u32; 2],
}

/// The map is rebuilt around the camera when it has moved this far from the map's middle (m),
/// taken from its thread this many frames later (a fixed count, so a replay repeats) and
/// uploaded over [`MAP_UPLOAD_FRAMES`] (53 MB in one frame would be a hitch).
pub const MAP_SHIFT_M: f64 = 700.0;
pub const MAP_AFTER_FRAMES: u64 = 480;
pub const MAP_UPLOAD_FRAMES: usize = 50;
/// No map is built above this height (m).
pub const MAP_BELOW_M: f64 = 60_000.0;

/// Builds the map around (lat, lon), radians.
pub trait MapSource: Send + Sync + 'static {
    fn build(&self, lat: f64, lon: f64) -> GpuMap;
}

impl MapSource for NearPlacement {
    fn build(&self, lat: f64, lon: f64) -> GpuMap {
        self.gpu_map(lat, lon)
    }
}

/// The map drawn, the one being built and the one on its way to the GPU.
pub struct MapKeeper {
    /// Take a new map after a fixed number of frames, waiting if it is late (replays repeat);
    /// off in live flight, which takes it when it is ready and never waits.
    pub deterministic: bool,
    map: Option<MapFrame>,
    building: Option<(u64, Receiver<GpuMap>)>,
    /// A finished map on its way to the GPU, and the words already there.
    uploading: Option<(GpuMap, usize)>,
    frame: u64,
    front: usize,
}

impl Default for MapKeeper {
    fn default() -> Self {
        MapKeeper { deterministic: true, map: None, building: None, uploading: None, frame: 0, front: 0 }
    }
}

impl MapKeeper {
    /// The map drawn, if there is one.
    pub fn map(&self) -> Option<&MapFrame> {
        self.map.as_ref()
    }

    /// Index of the buffer that holds [`Self::map`].
    pub fn front(&self) -> usize {
        self.front
    }

    /// Drops the tree map: the next frame builds one around the camera in place, as at startup.
    pub fn restart(&mut self) {
        (self.map, self.building, self.uploading) = (None, None, None);
        self.frame = 0; // `step` builds in place on frame 1 only
    }

    /// Keeps a tree map around the camera: the first in place, later ones on a thread. Call once a
    /// frame. `write` puts words into a buffer: (buffer index, first word, words).
    pub fn step(&mut self, source: &Arc<impl MapSource>, camera: DVec3, mut write: impl FnMut(usize, usize, &[[u32; 2]])) {
        self.frame += 1;
        let (lat, lon, h) = stw_planet_shape::ecef_to_geodetic(camera);
        let far = |m: &MapFrame| {
            let d = m.enu.transpose() * (camera - m.anchor);
            d.x.hypot(d.y) > MAP_SHIFT_M
        };
        let mut chunk = 0;
        if let Some((m, _)) = &self.uploading {
            chunk = m.words.len().div_ceil(MAP_UPLOAD_FRAMES);
        } else if let Some((since, rx)) = &self.building {
            let map = if !self.deterministic {
                match rx.try_recv() {
                    Err(TryRecvError::Disconnected) => panic!("tree map thread"),
                    m => m.ok(),
                }
            } else if self.frame >= since + MAP_AFTER_FRAMES {
                Some(rx.recv().expect("tree map thread"))
            } else {
                None
            };
            if let Some(m) = map {
                self.building = None;
                self.uploading = Some((m, 0));
            }
        } else if h < MAP_BELOW_M {
            // In place only on the very first frame, where nothing is moving yet.
            if self.frame == 1 {
                let t = std::time::Instant::now();
                let m = source.build(lat, lon);
                eprintln!("trees-conifer: tree map of {} trees in {:.0} ms", m.count, t.elapsed().as_secs_f64() * 1e3);
                chunk = m.words.len();
                self.uploading = Some((m, 0));
            } else if self.map.as_ref().is_none_or(far) {
                let (tx, rx) = channel();
                let source = source.clone();
                std::thread::spawn(move || {
                    let _ = tx.send(source.build(lat, lon));
                });
                self.building = Some((self.frame, rx));
            }
        }
        if chunk == 0 {
            return;
        }
        let back = 1 - self.front;
        if let Some((m, done)) = &mut self.uploading {
            let end = (*done + chunk).min(m.words.len());
            write(back, *done, &m.words[*done..end]);
            *done = end;
        }
        if let Some((m, _)) = self.uploading.take_if(|(m, done)| *done == m.words.len()) {
            self.front = back;
            if self.map.is_some() {
                eprintln!("trees-conifer: tree map of {} trees swapped in at frame {}", m.count, self.frame);
            }
            self.map = Some(MapFrame { anchor: m.anchor, enu: m.enu, h0: m.h0, cell_i: m.cell_i, cell_j: m.cell_j, origin: m.origin });
        }
    }
}
