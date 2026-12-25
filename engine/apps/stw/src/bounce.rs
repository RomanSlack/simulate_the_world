//! Landscape bounce light (ADR 0171): keeps `lighting-gi`'s probe clipmap around the camera.
//! A worker thread reads terrain's height and ground-colour pages (and the snow field), traces
//! and solves; the frame only uploads a finished result.

use std::sync::Arc;
use std::thread::JoinHandle;

use glam::DVec3;
use stw_lighting_gi::Lighting;
use stw_lighting_gi::bounce::{Clip, Ground, N, Place, Probe};
use stw_lighting_gi::horizon::surface_height;
use stw_lighting_gi::sun::BounceFrame;
use stw_planet_shape::{ecef_to_geodetic, finest_to_normal, geodetic_from_normal, normal_from_geodetic};
use stw_snow_ice::SnowField;
use stw_terrain::Terrain;

/// Finest and coarsest choice of the finest level (19 m and 1.2 km cells).
const FINEST: (u8, u8) = (13, 19);
/// No probes above this height over the ground: the land is far smaller than a pixel's error.
const MAX_AGL_M: f64 = 60_000.0;
/// The sun moves this far (cosine) before the light is solved again: 0.25 degrees.
const SUN_COS: f64 = 0.999_990_5;
const THREADS: usize = 4;

struct Land {
    terrain: Arc<Terrain>,
    snow: Option<Arc<SnowField>>,
}

impl Ground for Land {
    fn height(&self, face: u8, level: u8, x: f64, y: f64) -> f32 {
        surface_height(&crate::horizon::Pages(&self.terrain.store), face, level, x, y) as f32
    }
    fn albedo(&self, face: u8, level: u8, x: f64, y: f64) -> [f32; 3] {
        let s = (1u64 << (32 - level)) as f64;
        let n = finest_to_normal(face, (x * s) as u64, (y * s) as u64);
        let ground = self.terrain.albedo.as_ref().and_then(|a| a.at_normal(n, level)).filter(|a| a.1 > 0.0);
        let a = ground.map_or([0.06; 3], |(c, land)| c.map(|v| v * land + 0.06 * (1.0 - land)));
        let Some(field) = &self.snow else { return a };
        let (lat, lon) = geodetic_from_normal(n);
        let f = field.sample(lat.to_degrees(), lon.to_degrees());
        let (c, snow) = (f.f_ground * f.vis, stw_snow_ice::albedo(f.age_days.unwrap_or(12.0)));
        std::array::from_fn(|k| a[k] + (snow[k] - a[k]) * c)
    }
}

struct Traced {
    clip: Clip,
    rho: Vec<[f32; 3]>,
}

struct Solved {
    land: Arc<Traced>,
    sun: DVec3,
    probes: Vec<Probe>,
}

pub struct BounceFeed {
    land: Arc<Land>,
    now: Option<(Arc<Traced>, DVec3)>,
    job: Option<JoinHandle<Solved>>,
    /// Wait for the worker (headless images must not depend on its speed).
    pub wait: bool,
}

impl BounceFeed {
    pub fn new(terrain: Arc<Terrain>, snow: Option<Arc<SnowField>>) -> Self {
        Self { land: Arc::new(Land { terrain, snow }), now: None, job: None, wait: false }
    }

    /// Starts and collects work; returns the probes' place for a camera at `camera`, `agl`
    /// metres over the ground, under `sun_over_sky` (beam over open-sky irradiance).
    pub fn update(&mut self, gpu: &stw_render_core::GpuContext, lighting: &Lighting, camera: DVec3, agl: f64, sun: DVec3, sun_over_sky: [f32; 3]) -> Option<BounceFrame> {
        if agl > MAX_AGL_M {
            return None;
        }
        let (lat, lon, _) = ecef_to_geodetic(camera);
        let up = normal_from_geodetic(lat, lon);
        let reach = std::f64::consts::FRAC_PI_2 * 6.371e6 * (N / 2) as f64 / (4.0 * agl.max(1.0));
        let place = Place::around(up, (reach.log2().floor() as i64).clamp(FINEST.0 as i64, FINEST.1 as i64) as u8);
        if self.job.is_none() {
            let same = self.now.as_ref().filter(|(t, _)| t.clip.place == place).map(|(t, s)| (t.clone(), *s));
            if same.as_ref().is_none_or(|(_, s)| s.dot(sun) < SUN_COS) {
                let (land, old) = (self.land.clone(), same.map(|s| s.0));
                self.job = Some(std::thread::spawn(move || {
                    let land = old.unwrap_or_else(|| {
                        let clip = Clip::trace(place, &*land, THREADS);
                        let rho = clip.albedo(&*land, THREADS);
                        Arc::new(Traced { clip, rho })
                    });
                    let probes = land.clip.solve(sun, &land.rho, THREADS);
                    Solved { land, sun, probes }
                }));
            }
        }
        if let Some(j) = self.job.take_if(|j| self.wait || j.is_finished()) {
            match j.join() {
                Ok(s) => {
                    lighting.set_bounce(gpu, &s.probes);
                    self.now = Some((s.land, s.sun));
                }
                Err(_) => eprintln!("stw: the bounce worker failed; the last probes stay"),
            }
        }
        let clip = &self.now.as_ref()?.0.clip;
        Some(BounceFrame { uv: clip.uv_map(camera), off: clip.level_offsets(), sun_over_sky, up })
    }
}
