//! One render-core frame graph with every shipped layer, fed per frame through the
//! layers' published contracts. Frame anatomy (ARCHITECTURE.md section 6, ADR 0011),
//! as registered here and ordered by the graph from declared resources:
//!
//! ```text
//! terrain.page_bounds, terrain.select,        terrain (GPU-driven selection, terrain-0003,
//! terrain.sel_readback, terrain.generate,       and forward Lambert stand-in)
//! terrain.draw_forward
//! app.terrain_bridge                          glue: terrain targets -> vis.depth
//! vegetation.envelope, terrain_micro.raster   placeholders (geometry)
//! lighting.inputs                             placeholder (lighting-gi)
//! app.surface_resolve                         material-resolve placeholder -> color.hdr
//! water.surface                               placeholder
//! atmosphere.lut, atmosphere.sky, atmosphere.composite   atmosphere (sky pixels)
//! atmosphere.aerial, clouds.march, celestial.sky, render.taau   placeholders
//! camera_optics.* (6 passes)                  exposure, sensor, sRGB -> color.display
//! app.present                                 to the window, with the overlay
//! ```

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use glam::{DVec3, UVec2};
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::{self, LutPass};
use stw_atmosphere::sky_pass::{self, SharedSkyState};
use stw_camera_optics::exposure::{CameraSettings, ExposureProgram, metered_luminance};
use stw_camera_optics::{CameraObserver, CameraOptics, Observer, ViewParams};
use stw_celestial::{EarthOrientation, SkyState, Tt};
use stw_core_coords::{CameraState as CoreCamera, view_proj_rte_f64};
use stw_flight_camera::CameraState;
use stw_planet_shape::{ecef_to_geodetic, normal_from_geodetic};
use stw_render_core::{FrameGraph, FrameReport, FrameTimings, GpuContext, TimingMode, vis};
use stw_terrain::gpu::{Budget, Look, TerrainGpu};
use stw_terrain::gpu_select::{GpuFrame, SelCounters};
use stw_terrain::{SelectParams, Terrain};

use crate::glue::{self, PLACEHOLDER_GROUP, Placeholder, Present, PresentTarget, SLOTS, SurfaceResolve, TerrainBridge};
use crate::overlay::TextGrid;

/// Terrain's shading constants for the M2 stand-in, in units of the sun's irradiance
/// at the ground over pi (so `app.surface_resolve` can turn the shade into radiance).
/// Sky light on a horizontal surface is about 0.12 of the direct beam in clear air at
/// mid sun elevations; the haze colour is a horizon sky about 0.35 of E/pi. Both are
/// placeholders for lighting-gi's sky inputs and atmosphere-0005's aerial perspective.
const SKY_TINT: [f32; 3] = [0.30, 0.36, 0.45];
const SKY_AMBIENT: f32 = 0.33;
const HAZE_SIGMA0: f32 = 1.0 / 60_000.0;
const HAZE_SCALE_H: f32 = 8_000.0;
/// Below this sun elevation the ground irradiance fades out (crude night).
const SUN_FADE_DEG: (f64, f64) = (-6.0, 2.0);

#[derive(Clone, Debug)]
pub struct EngineDesc {
    pub width: u32,
    pub height: u32,
    pub target_format: wgpu::TextureFormat,
    pub placeholders: bool,
    pub target_px: f64,
    pub timing: TimingMode,
    pub page_uploads: u32,
}

/// Budget lines (GPU ms) shown next to each timing group, with their source.
pub fn group_budget(group: &str) -> Option<(f64, &'static str)> {
    Some(match group {
        "terrain" => (1.2, "terrain README: generation 0.3 + select 0.2 + raster 0.7"),
        "atmosphere" => (0.5, "ARCHITECTURE 6: atmosphere + aerial perspective"),
        "camera_optics" => (0.4, "camera-optics README: post 0.7 minus TAAU 0.3"),
        "app.surface_resolve" => (0.3, "ADR 0017: terrain/soil/rock share of material resolve 1.5"),
        "app.terrain_bridge" => (0.05, "glue, from headroom 0.3"),
        "app.present" => (0.05, "UI, from headroom 0.3"),
        PLACEHOLDER_GROUP => (0.03, "empty slots: timestamp overhead only"),
        _ => return None,
    })
}

/// Auto exposure through camera-optics' camera observer: the GPU meter histogram
/// (absolute luminance) arrives a few frames late; its 5 to 95% geometric mean drives
/// an aperture-priority handheld program, smoothed in log space.
pub struct Exposure {
    pub program: ExposureProgram,
    pub metered: f64,
    log_l: f64,
    pub settings: CameraSettings,
    pub observer: Observer,
    pub tau_s: f64,
}

impl Exposure {
    pub fn new(start_luminance: f64) -> Self {
        let program = ExposureProgram::handheld();
        let settings = program.settings_for(start_luminance);
        Self {
            program,
            metered: start_luminance,
            log_l: start_luminance.ln(),
            settings,
            observer: Observer::Camera(CameraObserver::new(settings)),
            tau_s: 0.4,
        }
    }

    pub fn update(&mut self, hist: Option<&[u32]>, dt_s: f64) {
        if let Some(m) = hist.and_then(|h| metered_luminance(h, 0.05, 0.95)) {
            self.metered = m;
        }
        let a = 1.0 - (-dt_s.max(0.0) / self.tau_s).exp();
        self.log_l += (self.metered.max(1e-9).ln() - self.log_l) * a;
        self.settings = self.program.settings_for(self.log_l.exp());
        self.observer = Observer::Camera(CameraObserver::new(self.settings));
    }

    pub fn pre_exposure(&self) -> f64 {
        self.observer.pre_exposure()
    }
}

/// Ring of recent values with percentiles.
#[derive(Clone, Debug, Default)]
pub struct Ring {
    v: Vec<f64>,
    next: usize,
}

impl Ring {
    const N: usize = 240;
    pub fn push(&mut self, x: f64) {
        if !x.is_finite() {
            return;
        }
        if self.v.len() < Self::N {
            self.v.push(x);
        } else {
            self.v[self.next] = x;
        }
        self.next = (self.next + 1) % Self::N;
    }
    pub fn pct(&self, p: f64) -> f64 {
        if self.v.is_empty() {
            return f64::NAN;
        }
        let mut s = self.v.clone();
        s.sort_by(|a, b| a.total_cmp(b));
        s[((s.len() - 1) as f64 * p).round() as usize]
    }
    pub fn mean(&self) -> f64 {
        if self.v.is_empty() { f64::NAN } else { self.v.iter().sum::<f64>() / self.v.len() as f64 }
    }
}

/// Rolling statistics for the overlay.
#[derive(Default)]
pub struct Stats {
    pub frame_ms: Ring,
    pub gpu_total: Ring,
    pub cpu_record: Ring,
    pub groups: BTreeMap<&'static str, Ring>,
    /// Terrain CPU per frame: `prepare_gpu` (residency, jobs, camera records).
    pub terrain_cpu_ms: Ring,
}

impl Stats {
    pub fn add_timings(&mut self, t: &FrameTimings) {
        self.gpu_total.push(t.gpu_ms_total);
        self.cpu_record.push(t.cpu_ms_record);
        for (name, ms) in &t.passes {
            self.groups.entry(name).or_default().push(*ms);
        }
    }
}

/// Per-frame facts for the overlay and the stats file.
#[derive(Clone, Debug, Default)]
pub struct FrameInfo {
    pub report: FrameReport,
    /// What `prepare_gpu` did on the CPU this frame.
    pub terrain: GpuFrame,
    /// Latest GPU selection counters (they arrive 1 to 3 frames late).
    pub sel: SelCounters,
    /// Terrain CPU this frame (`prepare_gpu` wall time).
    pub terrain_cpu_ms: f64,
    pub engine_cpu_ms: f64,
    pub sun_el_deg: f64,
    pub sun_az_deg: f64,
    pub ground_m: f64,
    pub height_m: f64,
    pub pre_exposure: f64,
    pub ev100: f64,
}

pub struct Engine {
    pub width: u32,
    pub height: u32,
    pub graph: FrameGraph,
    pub terrain: Arc<Terrain>,
    tg: TerrainGpu,
    pub sel_params: SelectParams,
    /// Latest selection counters read back from the GPU.
    pub sel: SelCounters,
    sky: SharedSkyState,
    params: AtmosphereParams,
    optics: CameraOptics,
    pub exposure: Exposure,
    resolve_params: wgpu::Buffer,
    pub present_target: PresentTarget,
    pub overlay_on: Rc<Cell<bool>>,
    celestial: SkyState,
    pub utc: (i32, u32, u32, u32, u32, f64),
    sun_cache: Option<(DVec3, DVec3, [f64; 3])>,
    pub debug_levels: bool,
    pub budget: Budget,
    pub frame: u64,
    pub stats: Stats,
}

pub fn to_core(cs: &CameraState, w: u32, h: u32) -> CoreCamera {
    CoreCamera {
        pos: cs.position,
        rot: cs.orientation,
        fov_y: cs.fov_y_rad as f64,
        viewport: UVec2::new(w, h),
        near: cs.near_m,
        cell: [0; 3],
        in_cell: DVec3::ZERO,
    }
}

impl Engine {
    pub fn new(gpu: &GpuContext, d: &EngineDesc, terrain: Arc<Terrain>) -> Result<Self, String> {
        let (w, h) = (d.width, d.height);
        let mut graph = FrameGraph::new(gpu, 64);
        graph.timing = d.timing;
        vis::create_resources(&mut graph, gpu, w, h);
        glue::import_resources(&mut graph, gpu, w, h);
        let module = gpu.shader_module("stw-app", glue::SPIRV);

        // Terrain: pools, targets, GPU-driven selection (terrain-0003: page bounds,
        // select, readback), terrain.generate and terrain.draw_forward.
        let mut tg = TerrainGpu::new_gpu_driven(gpu, &mut graph, w, h, 16_384, 131_072, [0.0; 3]);
        tg.pin_coarse(gpu, &graph, &terrain.store, 9);
        for p in ["terrain.page_bounds", "terrain.select", "terrain.sel_readback", "terrain.generate", "terrain.draw_forward"] {
            graph.set_timing_group(p, "terrain");
        }
        graph.add_pass(Box::new(TerrainBridge));

        let slot = |name: &str| SLOTS.iter().find(|s| s.name == name).unwrap();
        let add_slot = |graph: &mut FrameGraph, name: &str| {
            if d.placeholders {
                graph.add_pass(Box::new(Placeholder(slot(name))));
                graph.set_timing_group(slot(name).name, PLACEHOLDER_GROUP);
            }
        };
        add_slot(&mut graph, "vegetation.envelope");
        add_slot(&mut graph, "terrain_micro.raster");
        add_slot(&mut graph, "lighting.inputs");
        let resolve = SurfaceResolve::new(gpu, &module);
        let resolve_params = resolve.params.clone();
        graph.add_pass(Box::new(resolve));
        add_slot(&mut graph, "water.surface");

        // Atmosphere: LUTs (rebuilt only when params change), sky-view LUT, sky pixels.
        let params = AtmosphereParams::natural_present_slc();
        lut_pass::import_luts(&mut graph, gpu);
        sky_pass::import_sky(&mut graph, gpu);
        let lut = lut_pass::shared_state(params);
        graph.add_pass(Box::new(LutPass::new(gpu, lut.clone())));
        let sky = sky_pass::shared_sky_state(lut);
        let (sv, comp) = sky_pass::sky_passes(gpu, sky.clone());
        graph.add_pass(Box::new(sv));
        graph.add_pass(Box::new(comp));
        for p in [lut_pass::PASS_NAME, sky_pass::SKY_PASS, sky_pass::COMPOSITE_PASS] {
            graph.set_timing_group(p, "atmosphere");
        }
        add_slot(&mut graph, "atmosphere.aerial");
        add_slot(&mut graph, "clouds.march");
        add_slot(&mut graph, "celestial.sky");
        add_slot(&mut graph, "render.taau");

        // Camera optics: meter, observe, blur, finish -> color.display.
        let optics = CameraOptics::new(gpu, &mut graph, w, h);
        for p in [
            "camera_optics.meter_clear",
            "camera_optics.meter",
            "camera_optics.meter_readback",
            "camera_optics.observe",
            "camera_optics.blur_h",
            "camera_optics.finish",
        ] {
            graph.set_timing_group(p, "camera_optics");
        }

        let present = Present::new(gpu, &module, d.target_format, (w, h));
        let present_target = present.target.clone();
        let overlay_on = present.overlay.clone();
        graph.add_pass(Box::new(present));
        graph.compile(gpu)?;

        let sel_params = SelectParams { target_px: d.target_px, ..Default::default() };
        let utc = (2026, 10, 1, 22, 30, 0.0);
        let celestial = sky_at(utc)?;
        Ok(Self {
            width: w,
            height: h,
            graph,
            terrain,
            tg,
            sel_params,
            sel: SelCounters::default(),
            sky,
            params,
            optics,
            exposure: Exposure::new(3_000.0),
            resolve_params,
            present_target,
            overlay_on,
            celestial,
            utc,
            sun_cache: None,
            debug_levels: false,
            budget: Budget { page_uploads: Some(d.page_uploads), generations: None },
            frame: 0,
            stats: Stats::default(),
        })
    }

    pub fn execution_order(&mut self, gpu: &GpuContext) -> Vec<&'static str> {
        self.graph.execution_order(gpu).unwrap_or_default()
    }

    /// Sets the UTC time the Sun is computed for (celestial `SkyState`).
    pub fn set_utc(&mut self, utc: (i32, u32, u32, u32, u32, f64)) -> Result<(), String> {
        self.celestial = sky_at(utc)?;
        self.utc = utc;
        self.sun_cache = None;
        Ok(())
    }

    /// Shifts the time of day by `minutes` (wraps within the day).
    pub fn shift_minutes(&mut self, minutes: i64) {
        let (y, mo, d, h, mi, s) = self.utc;
        let total = (h as i64 * 60 + mi as i64 + minutes).rem_euclid(24 * 60);
        let _ = self.set_utc((y, mo, d, (total / 60) as u32, (total % 60) as u32, s));
    }

    /// Sun irradiance at the ground under the camera (atmosphere CPU transmittance times
    /// celestial's top-of-atmosphere irradiance), faded out below the horizon. Cached.
    fn ground_irradiance(&mut self, up: DVec3, sun: DVec3) -> [f64; 3] {
        if let Some((u, s, e)) = self.sun_cache
            && (u - up).length() < 1e-3
            && (s - sun).length() < 1e-4
        {
            return e;
        }
        let el = sun.dot(up).clamp(-1.0, 1.0).asin().to_degrees();
        let min = SUN_FADE_DEG.1.to_radians();
        let s = if el < SUN_FADE_DEG.1 {
            let hz = (sun - up * sun.dot(up)).try_normalize().unwrap_or_else(|| up.any_orthonormal_vector());
            hz * min.cos() + up * min.sin()
        } else {
            sun
        };
        let pos = up * (self.params.bottom_radius_m as f64 + 1.0);
        let e = stw_atmosphere::sun_irradiance_at(pos.to_array(), s.to_array(), self.celestial.sun_irradiance_toa, &self.params);
        let t = ((el - SUN_FADE_DEG.0) / (SUN_FADE_DEG.1 - SUN_FADE_DEG.0)).clamp(0.0, 1.0);
        let fade = t * t * (3.0 - 2.0 * t);
        let e = e.map(|x| x as f64 * fade);
        self.sun_cache = Some((up, sun, e));
        e
    }

    /// Renders one frame for camera `cs` into `target` (view, width, height).
    /// `dt_s` is the simulated time since the previous frame (exposure adaptation).
    pub fn render(&mut self, gpu: &GpuContext, cs: &CameraState, dt_s: f64, hud: &TextGrid, target: (wgpu::TextureView, u32, u32)) -> Result<FrameInfo, String> {
        let t0 = Instant::now();
        let cam = to_core(cs, self.width, self.height);
        let mut info = FrameInfo::default();

        let frame = self.frame;

        // Sun from celestial at the camera; exposure from last frames' histogram.
        let (lat, lon, h) = ecef_to_geodetic(cam.pos);
        let up = normal_from_geodetic(lat, lon);
        let sun = self.celestial.sun_dir_from(cam.pos);
        let (az, el) = stw_celestial::az_el(lat, lon, cam.pos, self.celestial.sun.pos_ecef);
        info.sun_az_deg = az.to_degrees();
        info.sun_el_deg = el.to_degrees();
        info.height_m = h;
        info.ground_m = h - cs.d_raw_m;
        let hist = self.optics.poll_histogram(gpu).map(|(_, v)| v);
        self.exposure.update(hist.as_deref(), dt_s);
        let pre = self.exposure.pre_exposure();
        info.pre_exposure = pre;
        info.ev100 = self.exposure.settings.ev100();

        let look = Look {
            sun,
            sun_intensity: 1.0,
            sky: SKY_TINT,
            ambient: SKY_AMBIENT,
            haze_sigma0: HAZE_SIGMA0,
            haze_scale_h: HAZE_SCALE_H,
            clear: [0.0; 3],
            debug_levels: self.debug_levels,
        };
        // Terrain: feedback from earlier frames (pages, slots, generation jobs) and this
        // frame's camera records; selection runs on the GPU inside the graph.
        let tp = Instant::now();
        info.terrain = self.tg.prepare_gpu(gpu, &self.graph, &self.terrain, &cam, &look, self.budget, &self.sel_params);
        info.terrain_cpu_ms = tp.elapsed().as_secs_f64() * 1e3;
        self.stats.terrain_cpu_ms.push(info.terrain_cpu_ms);
        if let Some(c) = info.terrain.counters.last() {
            self.sel = c.clone();
        }
        info.sel = self.sel.clone();

        // Material-resolve placeholder: terrain shade x E_sun / pi x pre_exposure.
        let e = self.ground_irradiance(up, sun);
        let k = pre / std::f64::consts::PI;
        let rp = glue::ResolveParams { scale: [(e[0] * k) as f32, (e[1] * k) as f32, (e[2] * k) as f32, 0.0] };
        gpu.queue.write_buffer(&self.resolve_params, 0, bytemuck::bytes_of(&rp));

        // Atmosphere sky input.
        {
            let mut st = self.sky.lock().unwrap();
            st.frame.view_proj = view_proj_rte_f64(&cam);
            st.frame.up = up;
            st.frame.height_m = (h - self.params.ground_altitude_m as f64).max(1.0);
            st.frame.sun_dir = sun;
            st.frame.solar_irradiance = self.celestial.sun_irradiance_toa.map(|x| x as f64);
            st.frame.pre_exposure = pre;
            st.frame.width = self.width;
            st.frame.height = self.height;
        }

        // Observer.
        let r = cam.rot;
        let view = ViewParams {
            forward: (r * -DVec3::Z).to_array(),
            right: (r * DVec3::X).to_array(),
            up: (r * DVec3::Y).to_array(),
            fov_y_deg: cam.fov_y.to_degrees(),
        };
        self.optics.set_frame(gpu, &self.exposure.observer, &view, pre, frame);

        gpu.queue.write_buffer(self.graph.resources().buffer(glue::OVERLAY_TEXT), 0, bytemuck::cast_slice(&hud.cells));
        *self.present_target.borrow_mut() = Some(target);
        info.engine_cpu_ms = t0.elapsed().as_secs_f64() * 1e3;
        info.report = self.graph.run_frame(gpu)?;
        self.tg.end_frame();
        self.optics.after_frame();
        self.frame += 1;
        Ok(info)
    }

    /// GPU timings that arrived since the last call (also folded into `stats`).
    pub fn drain_timings(&mut self) -> Vec<FrameTimings> {
        let t = self.graph.drain_timings();
        for x in &t {
            self.stats.add_timings(x);
        }
        t
    }

    pub fn finish(&mut self, gpu: &GpuContext) {
        self.graph.finish(gpu);
    }
}

fn sky_at(utc: (i32, u32, u32, u32, u32, f64)) -> Result<SkyState, String> {
    let (y, mo, d, h, mi, s) = utc;
    let t = Tt::from_utc(y, mo, d, h, mi, s);
    SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).map_err(|e| e.to_string())
}
