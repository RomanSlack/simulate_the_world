//! One render-core frame graph with every shipped layer, fed per frame through the
//! layers' published contracts. Frame anatomy (ARCHITECTURE.md section 6, ADR 0011),
//! as registered here and ordered by the graph from declared resources:
//!
//! ```text
//! terrain.page_bounds, terrain.select,        terrain (GPU-driven selection, terrain-0003,
//! terrain.sel_readback, terrain.generate,       and forward Lambert stand-in)
//! terrain.draw_forward
//! app.terrain_bridge                          glue: terrain targets -> vis.depth
//! vegetation.envelope, terrain_micro.raster   placeholders (geometry); with `--micro`
//!                                             terrain_micro.detail (terrain-micro-0003)
//! app.horizon_pages, lighting.sun             lighting-gi-0004: horizon pages fed by the app
//!                                             (src/horizon.rs), sun visibility; four stubs
//! app.surface_resolve                         material-resolve placeholder -> color.hdr
//! water.surface                               placeholder
//! atmosphere.lut, atmosphere.sky, atmosphere.composite   atmosphere (sky pixels and
//!                                             aerial perspective on geometry, 0005/0007)
//! app.sky_sh9_readback                        glue: atmosphere.sky_sh9 to the CPU
//! celestial.sky                               celestial (discs, stars, Milky Way, 0007)
//! clouds.march, clouds.reconstruct,           clouds-0006 with `--clouds` (over budget, off
//!   clouds.composite                          by default: else the clouds.march placeholder)
//! render.taau                                 placeholder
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
use stw_atmosphere::lut_pass::{self, LutPass, SharedLutState};
use stw_atmosphere::nadir::nadir_sphere;
use stw_atmosphere::sky_pass::{self, SharedSkyState};
use stw_camera_optics::exposure::{CameraSettings, ExposureProgram, hist_bin, incident_luminance, metered_luminance, steady_metered};
use stw_camera_optics::eye::EyeState;
use stw_camera_optics::{CameraObserver, CameraOptics, CameraResponse, EyeObserver, Observer, ViewParams};
use stw_clouds::pass::{self as clouds_pass, CloudFrameInput, SharedCloudState};
use stw_celestial::sky_pass::{self as celestial_pass, AtmosphereLink, CelestialFrame, Drawn, SharedCelestialState, SkyData, moon_irradiance_interim};
use stw_celestial::{EarthOrientation, SkyState, Tt};
use stw_core_coords::{CameraState as CoreCamera, view_proj_rte_f64};
use stw_flight_camera::CameraState;
use stw_lighting_gi::resources::LIGHT_HORIZON_PAGES;
use stw_lighting_gi::sun::{CloudMapping, SunDebugTerm, SunDesc, SunFrame, KeyBodyKind, body_view};
use stw_lighting_gi::{self as lighting_gi, LightingDesc, LightingMode};
use stw_planet_shape::{ecef_to_geodetic, normal_from_geodetic};
use stw_render_core::{FrameGraph, FrameReport, FrameTimings, GpuContext, TimingMode, vis};
use stw_terrain::gpu::{Budget, Look, TerrainGpu};
use stw_terrain::gpu_select::{GpuFrame, SelCounters};
use stw_terrain::{AlbedoStore, SelectParams, Terrain};
use stw_snow_ice::{SnowField, SnowFrameInput, SnowIce};
use stw_trees_broadleaf::{TreeFrameInput, TreesBroadleaf};
use stw_terrain_micro::{FrameOpts, GroundRecipe, TerrainMicro};

use crate::glue::{self, PLACEHOLDER_GROUP, Placeholder, Present, PresentTarget, SLOTS, Sh9Readback, Sh9Ring, SurfaceResolve, TerrainBridge};
use crate::horizon::{HorizonFeed, HorizonPass, HorizonStats, SharedHorizon};
use crate::overlay::TextGrid;

/// Sun colour terrain's forward shade multiplies its direct term by (`fs_main` in
/// layers/terrain/shaders/terrain.slang). The resolve divides it out: the sun's colour
/// comes from the atmosphere's transmittance instead.
const TERRAIN_SUN_TINT: [f64; 3] = [1.0, 0.96, 0.90];
/// Largest albedo terrain shades with, for 8-bit headroom: 1.0 since terrain-0011's
/// measured albedo (snow and salt flats reach 0.6 to 0.9; the neutral stand-in was 0.30).
const TERRAIN_ALBEDO_MAX: f64 = 1.0;
/// Lowest sun elevation of the reference beam `e_ref` that the direct and sky weights are
/// normalised by. Below it the beam sets height by height (`sunset_by_height`, ADR 0108).
const SUN_LIFT_DEG: f64 = 0.5;

/// Neutral night floor, W m^-2 per channel (green as lux / 683): starlight and airglow on a
/// moonless clear night, 0.002 lx (Schlyter, "Radiometry and photometry in astronomy",
/// as tabulated in Wikipedia "Lux"). Added to the sky light on the ground and to the white
/// balance's reference light; the sky dome itself does not draw it yet.
const NIGHT_FLOOR: f64 = 0.002 / 683.0;

// Keep solar scattering while the Moon lights the ground. Fade only
// the final residual sky, well past the end of nautical twilight.
fn twilight_weight(elevation_deg: f64) -> f64 {
    let f = ((elevation_deg + 15.) / 3.).clamp(0., 1.);
    f * f * (3. - 2. * f)
}

/// The direct beam by height for one light direction (`Engine::ground_irradiance`).
#[derive(Clone, Copy)]
struct SunBeam {
    up: DVec3,
    dir: DVec3,
    toa: [f32; 3],
    /// `day` is of the lifted sun, by height.
    lifted: bool,
    day: [[f32; 3]; glue::SUN_H_N],
    /// Irradiance normal to the beam at the ground, the sun lifted to `SUN_LIFT_DEG`.
    e_ref: [f64; 3],
    /// Frame weight of the direct light: the largest share of `e_ref` any height still gets.
    fade: f64,
    /// Share of `e_ref` left at the ground.
    ground: f64,
    /// Colour by height over `e_ref` (the resolve) and share of `fade` by height (`light.sun_vis`).
    colour: [[f32; 4]; glue::SUN_H_N],
    share: [[f32; 4]; 4],
}

/// How terrain's 8-bit forward shade is set up and turned back into radiance.
///
/// terrain shades `albedo x (sun_intensity x tint x max(n.l, 0) + sky x (0.6 + 0.4 n.up))`
/// into an sRGB byte. With `sun_intensity = a x fade` and `sky = a x tint x E_sky / E_ref`
/// that is `a x tint x albedo x (fade x max(n.l, 0) + E_sky / E_ref x f(n))`, and
/// `scale = E_ref / (pi a tint)` turns it into `albedo / pi x (E_sun max(n.l, 0) +
/// E_sky f(n))`: exactly `sun_radiance x cos + sky_irradiance(up)` on a horizontal
/// surface (the atmosphere's ground-irradiance test), with `0.6 + 0.4 n.up` standing in
/// for the SH9 lobe on tilted ground. `a` keeps the brightest albedo near 0.9 of the
/// byte range. Contract request 2 (linear shading inputs) replaces all of this with a
/// per-pixel `sun_radiance` and `sky_irradiance(n)` in the resolve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lighting {
    pub sun_intensity: f32,
    pub sky: [f32; 3],
    /// Radiance per unit of shade (before `pre_exposure`).
    pub scale: [f64; 3],
}

impl Lighting {
    /// `e_ref`: sun irradiance normal to the beam at the ground, with the sun lifted to at
    /// least `SUN_LIFT_DEG` (never 0); `fade`: how much of it reaches the ground (0..1);
    /// `e_sky`: sky irradiance on a horizontal surface. All per channel, W m^-2.
    pub fn new(e_ref: [f64; 3], fade: f64, e_sky: [f64; 3]) -> Self {
        let ratio: [f64; 3] = std::array::from_fn(|c| TERRAIN_SUN_TINT[c] * e_sky[c] / e_ref[c].max(1e-12));
        let m = ratio.iter().fold(0.0f64, |a, &b| a.max(b));
        // With the Sun below the horizon the normalizing beam is still
        // daylight strength. Allow the tiny diffuse term to use the byte range.
        let a = 0.9 / (TERRAIN_ALBEDO_MAX * (fade + m).max(1e-12));
        Self {
            sun_intensity: (a * fade) as f32,
            sky: ratio.map(|r| (a * r) as f32),
            scale: std::array::from_fn(|c| e_ref[c] / (std::f64::consts::PI * a * TERRAIN_SUN_TINT[c])),
        }
    }
}

/// Single scattering between the camera and the ground, missing from the eye's
/// sky SH. Approximate the outgoing beam with the same air mass as the incident
/// beam. The two transmittances then multiply to the existing ground beam, and
/// the slant factor cancels its horizontal projection. Half the Rayleigh lobe
/// points down. Split aerosol into a forward fraction g and an isotropic rest.
fn below_eye_sky(p: &AtmosphereParams, height_m: f64, ground_m: f64, direct: [f64; 3]) -> [f64; 3] {
    use stw_atmosphere::params::{PROFILE_NODES, PROFILE_STEP_KM, column_nodes};
    let columns = column_nodes(&p.density_nodes());
    let at = |h: f64, i: usize| {
        let x = (h * 1e-3 / PROFILE_STEP_KM).clamp(0.0, (PROFILE_NODES - 1) as f64);
        let k = (x as usize).min(PROFILE_NODES - 2);
        1e3 * (columns[k][i] as f64 + (x - k as f64) * (columns[k + 1][i] - columns[k][i]) as f64)
    };
    let metres = |i| (at(height_m, i) - at(ground_m, i)).max(0.0);
    std::array::from_fn(|c| {
        let ray = metres(0) * (p.rayleigh_scattering[c] * p.scattering_band[0][c]) as f64;
        let mie = metres(1) * (p.mie_scattering[c] * p.scattering_band[1][c]) as f64;
        0.5 * direct[c] * (ray + (1.0 + p.mie_g as f64) * mie)
    })
}

/// The eye sky probe misses cloud layers between it and the ground. Use the
/// measured in-cloud water path with the cloud march's two-stream slab source
/// for those layers. Random overlap, with upper layers intercepting the beam
/// before lower ones. Only diffuse transmission enters the sky term.
fn below_eye_cloud(column: &stw_clouds::CloudColumn, params: &stw_clouds::CloudParams, eye: f64, ground: f64, mu: f64) -> f64 {
    let mut beam = mu.max(0.0);
    let mut diffuse = 0.0;
    for l in column.layers.iter().rev() {
        let overlap = eye.min(l.top_m) - ground.max(l.base_m);
        if overlap <= 0.0 || l.cover <= 0.0 { continue; }
        let cover = l.cover * overlap / (l.top_m - l.base_m);
        let tau = stw_clouds::density::layer_tau(l, column.land, params);
        let m = mu.max(0.02);
        let tr = (-tau / m).exp();
        let r = ((0.15 * tau + (2.0 / 3.0 - m) * (1.0 - tr)) / (4.0 / 3.0 + 0.15 * tau)).clamp(0.0, 1.0);
        diffuse = diffuse * (1.0 - cover * r) + beam * cover * (1.0 - r - tr).max(0.0);
        beam *= 1.0 - cover * (1.0 - tr);
    }
    diffuse
}

/// Project the current sunlight ray onto the published atlas via its cloud
/// plane. At the representative cloud height this leaves the sample fixed.
/// On the ground the shadow travels with the sun between atlas refreshes.
fn project_cloud_map(m: stw_clouds::shadow::SunMapping, up: DVec3, sun: DVec3, anchor: DVec3) -> CloudMapping {
    let old_sun = m.axis_u.cross(m.axis_v);
    let mu = sun.dot(up);
    let old_mu = old_sun.dot(up);
    if mu.min(old_mu) < 0.05 {
        return CloudMapping { centre: m.centre, axis_u: m.axis_u, axis_v: m.axis_v, half_m: m.half_m };
    }
    let project = |axis: DVec3| axis - up * (sun.dot(axis) / mu);
    let centre = m.centre + old_sun * ((anchor - m.centre).dot(up) / old_mu);
    CloudMapping { centre, axis_u: project(m.axis_u), axis_v: project(m.axis_v), half_m: m.half_m }
}

#[derive(Clone, Debug)]
pub struct EngineDesc {
    pub width: u32,
    pub height: u32,
    pub target_format: wgpu::TextureFormat,
    pub placeholders: bool,
    pub target_px: f64,
    pub timing: TimingMode,
    pub page_uploads: u32,
    /// Volumetric clouds (clouds-0006): 1.5 ms budget, 3.6 ms p99 measured, so off by
    /// default until clouds-0010.
    pub clouds: bool,
    /// Weather snapshot id for `clouds` (default era5-2012-06-25T18; clouds-0012).
    pub clouds_snapshot: Option<String>,
    /// That snapshot already read and calibrated on a worker thread (`load_cloud_snapshot`,
    /// time-slider-0004): the engine only uploads it.
    pub clouds_preloaded: Option<Arc<stw_clouds::Snapshot>>,
    /// Terrain's measured land albedo (terrain-0011); off keeps the neutral grey stand-in.
    pub albedo: bool,
    /// Ground detail (terrain-micro-0003): talus grains on the terrain, off by default.
    pub micro: bool,
    /// Snow cover (snow-ice-0001, `--snow`): the world date (UTC y, mo, d, h, mi) whose
    /// measured snow field is drawn (ADR 0020, proposed: one world date for every layer).
    pub snow: Option<(i32, u32, u32, u32, u32)>,
    /// Surface detail (materials-0002 spike): analytic or page cache; off by default.
    pub materials: Option<stw_materials::Mode>,
    /// Page-cache configuration (`--materials pvt`).
    pub pvt: stw_materials::PvtConfig,
    /// Broadleaf trees (trees-broadleaf-0001, `--trees`): placed by ecology's community
    /// field (`$STW_TREES_FIELD`, default the Valley View crop of ecology's field).
    pub trees: bool,
    /// Valley-floor grass (grass-0002): `grass.place`, `grass.canopy`, `grass.draw` in the
    /// vegetation.envelope slot; off by default.
    pub grass: bool,
    /// Mountain forests as the stand shader (trees-conifer-0015, `--forest`): ecology's
    /// community field (`$STW_FOREST_FIELD`, default the `wasatch` crop of ecology's field).
    pub forest: bool,
    /// Shrub thickets and sagebrush (shrubs-0002, `--shrubs`): `shrubs.surface` from the lidar
    /// cover grid (`$STW_SHRUBS_COVER`) and ecology's field (as `--forest`'s).
    pub shrubs: bool,
    /// Wildflowers (flowers-0002), on with `--grass` (`--no-flowers` for A/B).
    pub flowers: bool,
    /// Ground point (ECEF) of the close-up blade (micro-plant-0002), with `--blade-zoom`.
    pub micro_plant: Option<DVec3>,
    /// Temporal anti-aliasing (`app.taa`, ADR 0024): rotation jitter for every layer and a
    /// camera-motion reprojected history in the `render.taau` slot.
    pub taa: bool,
    /// Rock exposure (geology-0001, `--rock`): `geology.rock` from the measured rock field,
    /// terrain's albedo unmixed into rock and the rest in the resolve.
    pub rock: bool,
    /// `light.sky_vis` from the horizons in `lighting.sun` (lighting-gi-0010; `--no-sky-vis`).
    pub sky_horizon: bool,
    /// Lakes in `water.surface` (water-lakes-0003, ocean-0005): the Great Salt Lake, Utah
    /// Lake and the Twin Peaks tarns from `$STW_DATA/derived/water-lakes/v1` (`--no-lakes`).
    /// The value is the world month (the coverage raster built nearest to it is loaded).
    pub lakes: Option<u32>,
    /// Rivers (water-rivers-0004, `--rivers`): the baked creeks and the Jordan from
    /// `$STW_DATA/derived/water-rivers/bake/v2`, drawn by `water.rivers` after the lakes.
    pub rivers: bool,
}

type WetGround = (Arc<stw_wetland::field::WetField>, stw_water_rivers::planform::Plane);

/// The river product. wetland-0001: the valley river takes a natural course before anything
/// reads it, and the marsh is laid out around it (`STW_WETLAND=0` keeps the baked course).
fn load_rivers(terrain: &Terrain) -> (Result<stw_water_rivers::Rivers, String>, Option<WetGround>) {
    let mut r = match stw_water_rivers::Rivers::open(&stw_water_rivers::default_dir()) {
        Ok(r) if std::env::var("STW_WETLAND").as_deref() != Ok("0") => r,
        r => return (r, None),
    };
    let t0 = Instant::now();
    let plane = r.plane_axes();
    let ground = |e: f64, n: f64| {
        let (lat, lon) = plane.geodetic(e, n);
        terrain.height_at(lat, lon, 20).0
    };
    r.naturalize(&ground);
    let f = Arc::new(stw_wetland::field::WetField::build(&r, &ground));
    eprintln!("stw: wetland {} river points, {} loops, {} tiles ({:.0} ms)", r.natural.course.len(), r.natural.oxbows.len(), f.base.len(), t0.elapsed().as_secs_f64() * 1e3);
    let map = f.clone();
    r.natural.marsh = Some(stw_water_rivers::planform::MarshMap(Arc::new(move |e, n| map.at(e, n).map(|w| (w.still, w.cover())))));
    (Ok(r), Some((f, plane)))
}

/// The river product and its pass (`water.rivers`, timing group `water`); `None` with a
/// notice when the product is missing (`tools/bake_segments.py`).
fn open_rivers(terrain: &Terrain, gpu: &GpuContext, graph: &mut FrameGraph, data: Result<Arc<stw_water_rivers::Rivers>, String>, stones: bool, scene: Option<stw_render_core::ResourceId>) -> Option<stw_water_rivers::pass::RiversGpu> {
    let mask = stones.then_some(crate::blocks::STONE);
    match data.and_then(|r| stw_water_rivers::pass::RiversGpu::new_with_profile(gpu, graph, r, mask, scene, Some(&|lat, lon| terrain.height_at(lat, lon, 22).0))) {
        Ok(r) => {
            graph.set_timing_group(stw_water_rivers::pass::PASS_NAME, "water");
            eprintln!("stw: rivers from {} ({} segments)", stw_water_rivers::default_dir().display(), r.rivers.segments.len());
            Some(r)
        }
        Err(e) => {
            eprintln!("stw: WARNING rivers disabled: {e}");
            None
        }
    }
}

/// Month of the lake raster that world month `month` draws; `None` without any.
pub fn lake_raster(month: u32) -> Option<u32> {
    crate::data::lake_month(&stw_water_lakes::default_dir(), month).map(|m| m.0)
}

/// Lake raster for the world month: `m{MM}` if built, else the nearest built month
/// (the per-pixel level still takes the world month's anomaly). `None` when nothing is built
/// (`water-build`); a set that does not open is an error.
fn open_region(month: u32) -> Result<Option<stw_water_lakes::Region>, String> {
    let root = stw_water_lakes::default_dir();
    let Some((m, _)) = crate::data::lake_month(&root, month) else { return Ok(None) };
    let dir = root.join(format!("m{m:02}"));
    crate::data::optional(stw_water_lakes::Region::open(&dir), &dir, "its lakes", LAKES_BUILD)
}

const LAKES_BUILD: &str = "cargo run --release -p stw-water-lakes --bin water-build -- --month M";

/// Month of high water in the mountain lakes: what grows on a shore roots above it in every month.
const HIGH_WATER_MONTH: u32 = 6;

/// High water by place, for the layers that place plants and stones along shores. Not the level
/// of the world month: shrubs do not walk down the shore as the lake falls (ADR 0200). Opens the
/// rasters first, so it also says what is wrong with that of world month `month`.
fn lake_level(month: u32) -> Result<Option<crate::alpine::LakeLevelFn>, String> {
    let root = stw_water_lakes::default_dir();
    match crate::data::lake_month(&root, month) {
        None => eprintln!("stw: WARNING: the picture lacks its lakes: no lake raster under {}. To get it: {LAKES_BUILD}", root.display()),
        // January, June and October are built: never more than two months off
        Some((m, off)) if off > 2 => eprintln!("stw: WARNING: lake shorelines are those of month {m}, not {month}: nothing nearer under {}. To get it: {LAKES_BUILD}", root.display()),
        _ => {}
    }
    if lake_raster(month) != lake_raster(HIGH_WATER_MONTH) {
        open_region(month)?;
    }
    let Some(r) = open_region(HIGH_WATER_MONTH)? else { return Ok(None) };
    Ok(Some(Arc::new(move |la, lo| r.texel(la, lo).and_then(|(x, y)| r.body(r.body[y * r.cols + x])).map(|b| b.surface_h(la, lo, HIGH_WATER_MONTH)))))
}

fn open_lakes(gpu: &GpuContext, graph: &mut FrameGraph, month: u32) -> Option<stw_water_lakes::pass::Lakes> {
    match stw_water_lakes::pass::Lakes::prepare(gpu, graph, open_region(month).ok().flatten()?) {
        Ok(l) => {
            graph.set_timing_group(stw_water_lakes::pass::PASS_NAME, "water");
            graph.set_timing_group(stw_water_lakes::wave_pass::PASS_NAME, "water.waves");
            eprintln!("stw: lakes from {}", stw_water_lakes::default_dir().display());
            Some(l)
        }
        Err(e) => {
            eprintln!("stw: WARNING lakes disabled: {e}");
            None
        }
    }
}

/// Largest offset between the world date and the snow field built for it (ADR 0020).
pub const SNOW_FIELD_MAX_MINUTES: i64 = 12 * 60;

/// Budget lines (GPU ms) shown next to each timing group, with their source.
pub fn group_budget(group: &str) -> Option<(f64, &'static str)> {
    Some(match group {
        "terrain" => (1.2, "terrain README: generation 0.3 + select 0.2 + raster 0.7"),
        "atmosphere" => (0.5, "ARCHITECTURE 6: atmosphere + aerial perspective"),
        "celestial" => (celestial_pass::BUDGET_MS, "celestial README (0.08 from headroom, proposed)"),
        "lighting.sun" => (0.80, "lighting-gi README: lighting.sun"),
        "lighting.horizon" => (0.10, "lighting-gi README: lighting.horizon"),
        "clouds" => (1.5, "ARCHITECTURE 6 (0.6 below 1 km proposed)"),
        "terrain_micro" => (1.5, "terrain-micro README: S10b target, no ADR 0017 line yet"),
        "snow_ice" => (0.15, "snow-ice README (proposed, from material resolve 1.5)"),
        "water" => (0.4, "ocean README: pass.water 0.4 inside material resolve 1.5 (proposed)"),
        "water.waves" => (0.1, "ocean README: explicit-wave cascades 0.1, counted inside pass.water 0.4"),
        "geology" => (0.15, "geology-0001 proposal: rock placement 0.15"),
        "geology.material" => (0.20, "ADR 0017 amendment 1 (proposed): rock material 0.20 until the page bake"),
        "materials" => (0.3, "ADR 0017: terrain/soil/rock materials 0.3 (ADR 0018 proposes 0.5 lookup)"),
        "materials.bake" => (0.3, "ADR 0018 proposal: page bake 0.3"),
        "trees_conifer_stand" => (1.0, "trees-conifer README (proposed: Valley View profile, ADR 0019)"),
        "shrubs" => (3.13, "shrubs README: ADR 0017 shrubs T 0.75 ms at B2 x 4.17 (Valley View profile, ADR 0019)"),
        "trees_broadleaf" => (2.0, "trees-broadleaf README (proposed: Valley View profile, ADR 0019)"),
        "flowers" => (1.0, "flowers README (proposed: Valley View profile, ADR 0019)"),
        "micro_plant" => (1.0, "micro-plant README (proposed; grass and flowers draw little at this range)"),
        "grass" => (2.75, "ADR 0017: grass cap when it fills the view (x 4.17 in the Valley View profile, ADR 0019)"),
        "camera_optics" => (0.4, "camera-optics README: post 0.7 minus TAAU 0.3"),
        "app.surface_resolve" => (0.3, "ADR 0017: terrain/soil/rock share of material resolve 1.5"),
        "app.terrain_bridge" => (0.05, "glue, from headroom 0.3"),
        "app.present" => (0.05, "UI, from headroom 0.3"),
        "taa" => (0.3, "ARCHITECTURE 6: render-core TAAU 0.3 of post 0.7 (app.taa stands in)"),
        PLACEHOLDER_GROUP => (0.03, "empty slots: timestamp overhead only"),
        _ => return None,
    })
}

/// Below this luminance (cd m^-2) a pixel counts as black space for metering: the
/// darkest natural ground or sky the Dive shows in daylight is far brighter, and the
/// star field and Milky Way are about 1e-4 to 1e-3.
const SPACE_LUMINANCE: f64 = 0.01;
/// Share of the frame that must be brighter than `SPACE_LUMINANCE` for the meter to
/// leave the darker pixels out (else the whole frame is metered: night scenes).
const SPACE_METER_MIN_SHARE: f64 = 0.02;

/// What the meter reads from camera-optics' histogram: the 5 to 95% geometric mean of
/// the pixels brighter than black space, so a sunlit Earth seen from orbit is exposed
/// like an astronaut's photo instead of being blown out by the black around it
/// (atmosphere-0006 made space exactly black). When almost nothing is that bright
/// (night) the whole frame is metered, as before. Not without `space`: on the ground dusk
/// passes through the cut and leaving the darker half out made the exposure jump.
pub fn meter(hist: &[u32], space: bool) -> Option<f64> {
    let cut = hist_bin(SPACE_LUMINANCE);
    let total: u64 = hist.iter().map(|&c| c as u64).sum();
    let lit: u64 = hist[cut..].iter().map(|&c| c as u64).sum();
    if space && total > 0 && lit as f64 >= SPACE_METER_MIN_SHARE * total as f64 && lit < total {
        let mut h = hist.to_vec();
        h[..cut].fill(0);
        return metered_luminance(&h, 0.05, 0.95);
    }
    metered_luminance(hist, 0.05, 0.95)
}

/// Exposure of a daylit Earth from orbit. Metering a clear disc against space opens up
/// until the ocean (6% reflectance with the air above it) turns pale grey; a photographer
/// holds sunlit cloud instead: sunny 16, EV100 14.6 (camera-optics README). A blind review
/// found 15.3 about a stop too dark (terrain-0038).
pub const ORBIT_EV100: f64 = 14.6;
/// White balance of a camera's daylight setting: gains that neutralise a level card at clear noon
/// (sun 64 deg up over the valley: this engine's own light, `stw: light` line).
const WB_DAYLIGHT: [f64; 3] = [0.8917, 1.0, 1.0918];

/// Auto exposure through camera-optics' camera observer: the GPU meter histogram
/// (absolute luminance) arrives a few frames late; `meter` reads it and drives an
/// aperture-priority handheld program, smoothed in log space.
/// Who looks at the scene (time-slider-0003, lead decision 2026-12-12): `Auto` is the camera
/// while it can expose the scene and a dark-adapting human eye once the camera runs out of
/// exposure (night); `Camera` keeps the camera (with `--shutter-max S` a tripod long
/// exposure); `Eye` is the eye always.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObserverMode {
    Auto,
    Camera,
    Eye,
}

/// Exposure compensation (EV) by metered luminance (cd/m^2): 0 in daylight, easing to -1.5
/// over dusk. A meter that puts every scene at the same grey turns blue hour and moonlight into
/// an overcast noon; cameras and photographers keep dark scenes dark. The amount is a choice
/// (ADR 0108): the auto-key fit of Krawczyk et al. 2005 falls by 2 stops from 1000 to 1 cd/m^2.
pub fn dusk_compensation(l: f64) -> f64 {
    let t = ((2.0 - l.max(1e-9).log10()) / 3.0).clamp(0.0, 1.0);
    -1.5 * t * t * (3.0 - 2.0 * t)
}

/// Metered luminance over the glow's when the glow sits at white (just under 2 stops over the meter's grey).
const GLOW_KEY: f64 = 0.28;

/// White-balance gains (green 1) for a horizontal light `g`. Cameras balance automatically only
/// down to a limit on the blue side (Canon states 3000 to 7000 K for its ambience-priority AWB):
/// past it the gains stay at those of 7000 K daylight (linear Rec.709 0.958, 1, 1.071), so the
/// blue hour stays blue instead of being pulled to grey with yellow ground. They also stay near
/// the daylight line, where red x blue is 0.97 or more: a low red sun or moon under a blue sky is
/// off it on the magenta side, and full correction turned the haze green.
pub fn awb_gains(g: [f64; 3]) -> [f64; 3] {
    let full = [g[1] / g[0], 1.0, g[1] / g[2]];
    let t = ((g[2] / g[1] - 1.071) / 0.25).clamp(0.0, 1.0);
    let w = t * t * (3.0 - 2.0 * t);
    let limit = [1.0 / 0.958, 1.0, 1.0 / 1.071];
    let k: [f64; 3] = std::array::from_fn(|c| full[c] * (limit[c] / full[c]).powf(w));
    let tint = (0.97 / (k[0] * k[2])).sqrt().max(1.0);
    [k[0] * tint, 1.0, k[2] * tint]
}

pub struct Exposure {
    pub observer_mode: ObserverMode,
    /// The eye's adaptation state (camera-optics `EyeState`), stepped every frame so a
    /// switch to the eye finds it adapted.
    pub eye: EyeState,
    /// Set the eye to the steady state of the next metered scene (startup and clock jumps:
    /// the observer has been standing there, not walking in from daylight).
    pub eye_reset: bool,
    /// True while the eye is the observer.
    pub eye_active: bool,
    pub program: ExposureProgram,
    pub metered: f64,
    log_l: f64,
    pub settings: CameraSettings,
    pub observer: Observer,
    pub tau_s: f64,
    /// Black space may be in view: by day at any height, at night only above 80 km.
    pub space: bool,
    /// Weight of exposing for the brightest part of the sky: 0 by day, 1 once the Sun has set.
    pub glow: f64,
    /// Sensor pixels averaged into one image pixel (a 24 megapixel camera): a photo shown at
    /// this size has that much less noise.
    pub binning: f64,
    protect_highlights: bool,
    /// Camera response curve (`--response`; atmosphere-0013).
    pub response: CameraResponse,
    /// cos^4 vignetting (`--no-vignetting`: phones correct lens shading in the JPEG).
    pub vignetting: bool,
    /// Measured lens vignetting, lensfun `pa` k1, k2, k3 (`--lens-vignetting`,
    /// camera-optics-0013; photo-matched views with a known lens). Replaces cos^4.
    pub lens_vignetting: Option<[f64; 3]>,
    /// Deep-shadow chroma reduction of camera JPEGs (camera-optics-0013; `--no-shadow-chroma`).
    pub shadow_chroma: bool,
    /// Cinematic look (camera-optics-0014; `--look agx|cinematic|photo`). Never for photo scoring.
    pub look: Option<stw_camera_optics::Look>,
    /// The real camera's photo signature (camera-optics-0015): lens PSF, lateral CA, veiling
    /// glare, sharpening, demosaic-correlated noise. `--clean-camera` turns it off (scoring).
    pub photo: stw_camera_optics::PhotoCamera,
    /// Auto white balance to the light on a horizontal grey card at the camera (sun plus
    /// sky; `--wb scene`, atmosphere-0014); off = D65 white (gains 1).
    pub awb: bool,
    /// Current white-balance gains (green 1), set by the engine from last frame's light.
    pub white_balance: [f64; 3],
    /// Share of the light's departure from noon daylight that white balance leaves in the picture
    /// (`--wb-keep`, 0 = neutral grey card, 1 = daylight setting).
    pub wb_keep: f64,
    /// Fixed camera settings instead of auto exposure (`--exif N,T,ISO`: a reference
    /// photo's exposure, atmosphere-0014).
    pub fixed: Option<CameraSettings>,
    /// Meter the light on the scene instead of the frame alone, so the exposure holds still
    /// while looking around (`--meter light|frame`; scoring meters the frame).
    pub light_meter: bool,
    /// Last frame's incident-light reading (cd/m^2 equivalent) and its share, 0 at night and in space.
    pub light: (f64, f64),
    /// Stops over the meter at any light (`--ev-comp`); `dusk_compensation` comes on top.
    pub ev_comp: f64,
}

/// Weight of the daylight exposure from height: 1 while the highest sun over the ground in view
/// is up. From `distance_m` the horizon lies acos(R / (R + d)) round the globe, so a sunlit
/// crescent stays in view long after the point below the camera went dark.
pub fn visible_day(sin_el: f64, distance_m: f64) -> f64 {
    let round = (6.371e6 / (6.371e6 + distance_m.max(0.0))).acos();
    let highest = (sin_el.clamp(-1.0, 1.0).asin() + round).min(std::f64::consts::FRAC_PI_2);
    let day = ((highest.sin() + 0.05) / 0.25).clamp(0.0, 1.0);
    day * day * (3.0 - 2.0 * day)
}

impl Exposure {
    pub fn new(start_luminance: f64) -> Self {
        // Handheld by day; as the light goes the shutter opens on to a 15 s tripod exposure, so
        // one camera covers sunset to starlight without a switch (ADR 0108).
        let program = ExposureProgram { shutter_max_s: 15.0, ..ExposureProgram::handheld() };
        let settings = program.settings_for(start_luminance);
        Self {
            // Auto becomes the default once the eye's twilight and night look are tuned and
            // the night has a light floor (time-slider-0003, celestial-0006); `--observer auto`.
            observer_mode: ObserverMode::Camera,
            eye: EyeState::steady(start_luminance),
            eye_reset: true,
            eye_active: false,
            program,
            metered: start_luminance,
            log_l: start_luminance.ln(),
            settings,
            observer: Observer::Camera(CameraObserver::new(settings)),
            tau_s: 0.4,
            space: false,
            glow: 0.0,
            binning: 1.0,
            protect_highlights: std::env::var("STW_PROTECT_HIGHLIGHTS").as_deref() == Ok("1"),
            response: CameraResponse::StandIn,
            vignetting: true,
            lens_vignetting: None,
            shadow_chroma: true,
            look: None,
            photo: stw_camera_optics::PhotoCamera::MEASURED,
            awb: false,
            white_balance: [1.0; 3],
            // Low sun stays warm and shade does not turn navy: at 5 deg of sun this takes half of the
            // correction to neutral, where a blind critic put it (light-07, camera-optics-0018).
            wb_keep: 0.7,
            fixed: None,
            light_meter: true,
            light: (1.0, 0.0),
            ev_comp: 0.0,
        }
    }

    /// Lock the daylight exposure above the planet, where black space dominates
    /// the histogram. Hand back to the continuously adapting meter on descent, in log
    /// distance (the frame fills with haze-lit ground by degrees). `day` 0 keeps the meter.
    pub fn meter_orbit(&mut self, ev: f64, distance_m: f64, day: f64) {
        let u = ((distance_m / 1.5e5).ln() / 20f64.ln()).clamp(0.0, 1.0);
        let u = u * u * (3.0 - 2.0 * u) * day;
        self.fixed = (u > 0.0).then(|| {
            let metered = self.program.settings_for(self.log_l.exp()).ev100();
            let stops = metered + u * (ev - metered);
            CameraSettings { f_number: 8.0, shutter_s: 64.0 / stops.exp2(), iso: 100.0 }
        });
    }

    pub fn update(&mut self, hist: Option<&[u32]>, dt_s: f64) {
        if let Some(h) = hist && let Some(m) = meter(h, self.space) {
            self.metered = if self.protect_highlights {
                // Keep sunlit ground within two stops of the meter as the
                // field fills with shade. Discount small specular glints.
                m.max(0.25 * metered_luminance(h, 0.88, 0.98).unwrap_or(m))
            } else { m };
            // At sunset and later the glow is 100 times brighter than the ground. Expose for it, as
            // a photographer does: its brightest tenth stays at white after `dusk_compensation`.
            if self.glow > 0.0 && let Some(hi) = metered_luminance(h, 0.90, 0.99) {
                // Blended in stops, so the exposure has no corner where the glow takes over.
                let g = GLOW_KEY * hi * self.program.compensation_ev.exp2();
                self.metered *= (g / self.metered).max(1.0).powf(self.glow);
            }
        }
        let a = if self.eye_reset && hist.is_some() { 1.0 } else { 1.0 - (-dt_s.max(0.0) / self.tau_s).exp() };
        // The light meter steps aside while the glow is metered: only one of the two sets a dusk frame.
        let share = if self.light_meter { self.light.1 * (1.0 - self.glow.clamp(0.0, 1.0)) } else { 0.0 };
        self.log_l += (steady_metered(self.light.0, self.metered.max(1e-9), share).ln() - self.log_l) * a;
        self.program.compensation_ev = dusk_compensation(self.log_l.exp()) + self.ev_comp;
        self.settings = self.fixed.unwrap_or_else(|| self.program.settings_for(self.log_l.exp()));
        if self.eye_reset && hist.is_some() {
            self.eye = EyeState::steady(self.metered);
            self.eye_reset = false;
        } else {
            self.eye.step(self.metered, dt_s.max(0.0));
        }
        // Auto: the eye takes over below the luminance where the program runs out of
        // shutter and ISO (0.47 cd/m^2 handheld; lower with a tripod `--shutter-max`), back
        // to the camera above twice that.
        let p = &self.program;
        let floor = p.f_number * p.f_number * stw_camera_optics::exposure::METER_K / (p.shutter_max_s * p.iso_max);
        let l = self.log_l.exp();
        self.eye_active = match self.observer_mode {
            ObserverMode::Eye => true,
            ObserverMode::Camera => false,
            ObserverMode::Auto => self.fixed.is_none() && if self.eye_active { l < 2.0 * floor } else { l < floor },
        };
        if self.eye_active {
            self.observer = Observer::Eye(EyeObserver::new(self.eye));
            return;
        }
        let white_balance = if self.awb { self.white_balance } else { [1.0; 3] };
        self.observer =
            Observer::Camera({
                let mut c = CameraObserver {
                    response: self.response,
                    vignetting: self.vignetting,
                    lens_vignetting: self.lens_vignetting,
                    shadow_chroma: self.shadow_chroma,
                    look: self.look,
                    white_balance,
                    ..CameraObserver::new(self.settings)
                }
                .with_photo_signature(&self.photo);
                c.full_well_iso100 *= self.binning;
                c.read_noise_e *= self.binning.sqrt();
                c
            });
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
        let k = ((s.len() - 1) as f64 * p).round() as usize;
        *s.select_nth_unstable_by(k, f64::total_cmp).1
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
    /// The Moon is the light this frame (time-slider-0005).
    pub moon_key: bool,
    /// What `prepare_gpu` did on the CPU this frame.
    pub terrain: GpuFrame,
    /// Latest GPU selection counters (they arrive 1 to 3 frames late).
    pub sel: SelCounters,
    /// Terrain CPU this frame (`prepare_gpu` wall time).
    pub terrain_cpu_ms: f64,
    /// Grass CPU this frame (`Grass::set_frame` wall time; window builds run on workers).
    pub grass_cpu_ms: f64,
    pub engine_cpu_ms: f64,
    pub sun_el_deg: f64,
    pub sun_az_deg: f64,
    pub ground_m: f64,
    pub height_m: f64,
    /// Direct sun on a surface facing it, and sky light on a horizontal surface, at the
    /// ground under the camera (W m^-2, green channel).
    pub e_sun_g: f64,
    pub e_sky_g: f64,
    /// Auto white-balance gains from this frame's light (used when `Exposure::awb`).
    pub white_balance: [f64; 3],
    /// Ground albedo given to the atmosphere this frame (ADR 0016; terrain-0011 regional mean).
    pub ground_albedo: [f32; 3],
    /// What `celestial.sky` drew in its last recorded frame (one frame behind).
    pub celestial: Drawn,
    /// Frames so far on which the atmosphere LUTs were rebuilt (nadir radius changes).
    pub lut_recomputes: u64,
    /// Horizon pages fed to `lighting.sun` this frame.
    pub horizon: HorizonStats,
    pub pre_exposure: f64,
    pub ev100: f64,
    /// materials page cache this frame (`--materials pvt`).
    pub pvt: stw_materials::PvtStats,
    /// CPU ms of the engine's per-frame feeds (valley-view-0002 hitch hunt): histogram and
    /// SH9 polls, horizon pages, trees, grass, materials, sky and the rest.
    pub cpu_parts: [f64; 6],
}

/// A drawn terrain cluster by stable identity: (face, level, i, j).
pub type DrawnKey = (u8, u8, u32, u32);

// Evaluation mix for valley grassland. Keep the fine earth distribution
// and replace the summit blocks with sparse, partially buried gravel.
fn grassland_soil() -> GroundRecipe {
    let mut recipe = GroundRecipe::talus_broads_fork();
    recipe.name = "field_soil";
    recipe.octaves.retain(|o| o.d <= 0.0625);
    for (o, cover) in recipe.octaves.iter_mut().zip([0.014, 0.055, 0.10, 0.16]) {
        o.cover = cover;
        o.bury = [0.25, 0.64];
    }
    recipe.lichen = 0.;
    recipe
}

const RAIN_MM_H: f32 = 6.0;

// The low front layer is already falling water. The middle layer
// supplies it. Fade the local drops inside that shelf during ascent.
fn below_shelf(h: f64, base: f64, top: f64) -> f32 {
    let t = ((h - base) / (top - base).clamp(1., 650.)).clamp(0., 1.) as f32;
    1. - t * t * (3. - 2. * t)
}
pub const WEATHER: [&str; 5] = ["Forecast", "Clear", "Broken clouds", "Snow", "Rain"];

#[derive(Clone, Copy, Default)]
pub struct LiveWeather {
    pub preset: usize,
    // Forecast weight, deck override, snowfall and rain in mm/h.
    mix: Option<[f32; 4]>,
    wetness: f32,
}

impl LiveWeather {
    // Optical wetness for live weather. Absorption is faster than drying.
    fn wet_ground(&mut self, dt: f64, rain: f32) -> f32 {
        let target = (rain / 2.5).clamp(0., 1.);
        let tau = if target > self.wetness { 3. } else { 38. };
        self.wetness += (target - self.wetness) * (1. - (-dt / tau).exp() as f32);
        if self.wetness < 0.001 && target == 0. { self.wetness = 0.; }
        self.wetness
    }

    fn advance(&mut self, dt: f64) -> [f32; 4] {
        let forecast = [1., 0., 0., 0.];
        let target = match self.preset {
            1 => [0., 0., 0., 0.],
            2 => [0., 0.52, 0., 0.],
            3 => [0., 1., 0.55, 0.],
            4 => [0., 1., 0., RAIN_MM_H],
            _ => forecast,
        };
        if self.preset == 0 && self.mix.is_none() {
            return forecast;
        }
        let mut mix = self.mix.unwrap_or(forecast);
        let alpha = 1. - (-dt / 0.65).exp() as f32;
        for (x, goal) in mix.iter_mut().zip(target) {
            *x += (goal - *x) * alpha;
            if (*x - goal).abs() < 0.001 { *x = goal; }
        }
        self.mix = (mix != forecast).then_some(mix);
        mix
    }
}

pub struct Engine {
    pub weather: LiveWeather,
    /// `cloud_time_s` and `weather` at startup (`restart_scene`).
    scene_start: (f64, LiveWeather),
    blocks: Option<crate::blocks::Blocks>,
    ground_grain: bool,
    forest_floor: bool,
    floor: Option<crate::duff::Floor>,
    pub width: u32,
    pub height: u32,
    pub graph: FrameGraph,
    pub terrain: Arc<Terrain>,
    tg: TerrainGpu,
    pub sel_params: SelectParams,
    /// Latest selection counters read back from the GPU.
    pub sel: SelCounters,
    sky: SharedSkyState,
    /// Preset parameters, and this frame's copy on the nadir sphere (atmosphere-0006:
    /// `bottom_radius_m` is the Gaussian radius under the camera, whole km).
    params: AtmosphereParams,
    /// The aerosol amount follows the world date (`set_clean_sky`; `--aod` ends it).
    seasonal_aerosol: bool,
    frame_params: AtmosphereParams,
    lut: SharedLutState,
    optics: CameraOptics,
    pub exposure: Exposure,
    runoff: Option<crate::runoff::Runoff>,
    entrances: Vec<stw_water_lakes::pass::Inflow>,
    resolve_params: wgpu::Buffer,
    local_params: wgpu::Buffer,
    pub present_target: PresentTarget,
    pub overlay_on: Rc<Cell<bool>>,
    celestial: SkyState,
    celestial_pass: SharedCelestialState,
    lighting: lighting_gi::Lighting,
    horizon: SharedHorizon,
    /// Apply `light.sun_vis` to terrain's direct sun (`--no-sun-vis` turns it off).
    pub sun_vis: bool,
    /// Plan and upload data pages for `lighting.sun`'s near-terrain march (lighting-gi-0010;
    /// `--no-near-shadows` turns it off; the shader then finds no pages beyond the
    /// generator's own and marches those).
    pub near_terrain: bool,
    near_pool_set: bool,
    /// Apply `light.sky_vis` to terrain's sky term (lighting-gi-0010; `--no-sky-vis`), with
    /// terrain bounce for the occluded part (`--no-sky-bounce`), and its debug view.
    pub sky_vis: bool,
    pub sky_bounce: bool,
    pub sky_vis_debug: bool,
    /// Show one `lighting.sun` term as grey instead of the shaded terrain
    /// (`--sun-vis-debug combined|contact|horizon`).
    pub sun_vis_debug: Option<SunDebugTerm>,
    /// clouds-0006 state when `--clouds`; seconds since the weather snapshot (advects
    /// the noise; runs with the frames' `dt`), and the last camera for history resets.
    clouds: Option<SharedCloudState>,
    snowfall: Option<crate::snowfall::Snowfall>,
    /// Fog, mist and rain shafts (stw-weather), and the `--weather` value.
    local_air: Option<stw_weather::air::LocalAir>,
    weather_spec: String,
    wind_override: Option<[f32; 2]>,
    wind_heights: stw_wind::Heights,
    wind_ridges: stw_wind::Heights,
    wind_epoch: Option<(f64, DVec3)>,
    /// The plants' wind field of the last frame (motion vectors).
    wind_before: Option<stw_wind::Instant>,
    cloud_columns: Option<Arc<stw_clouds::Snapshot>>,
    cloud_time_s: f64,
    /// World clock rate (world s per real s), set by the app each frame (ADR 0039).
    pub clock_rate: f64,
    /// Enable lunar direct light after sunset.
    pub moonlight: bool,
    /// True when the Moon casts the direct shadows.
    pub moon_key: bool,
    cloud_last_pos: Option<DVec3>,
    /// terrain-micro-0003 ground detail when `--micro`.
    micro: Option<TerrainMicro>,
    coarse_talus: bool,
    field_soil: bool,
    /// snow-ice-0001 snow cover when `--snow`.
    pub walk_contact: bool,
    snow: Option<SnowIce>,
    storm: Option<stw_snow_ice::storm::Storm>,
    /// materials-0002 surface detail when `--materials`.
    pub materials: Option<stw_materials::Materials>,
    /// geology-0001 rock placement when `--rock`.
    pub geology: Option<stw_geology::Geology>,
    /// Loose rock as geometry (ADR 0112) with `--rock`; `STW_TALUS=0` for A/B.
    pub talus: Option<stw_terrain_micro::TalusGpu>,
    /// Debug: 1 the resolve shows the rock cover (`--rock-debug`), 2 dithered cover and
    /// fraction for counting (`--rock-coverage`).
    pub rock_debug: u32,
    rock_lift: f32,
    substrate: f32,
    /// Alpine ground above the closed forest (ADR 0107); `STW_ALPINE=0` turns it off.
    alpine: crate::alpine::Alpine,
    alpine_on: bool,
    /// Camera footprints are computed from for the next frame (pop measurement); None: the camera.
    pub materials_lod: Option<DVec3>,
    /// trees-broadleaf-0001 broadleaf trees when `--trees`.
    pub trees: Option<TreesBroadleaf>,
    /// Twigs and needles of the near conifers (ADR 0106).
    shoots: Option<stw_trees_conifer_stand::shoots::Shoots>,
    pub deadwood: Option<crate::deadwood::DeadWood>,
    /// grass-0002 valley-floor grass when `--grass`, and its wind clock (s).
    pub grass: Option<stw_grass::Grass>,
    grass_time_s: f64,
    /// water-lakes-0003 lakes in `water.surface` (default on when the raster exists).
    lakes: Option<stw_water_lakes::pass::Lakes>,
    /// water-rivers-0004 rivers when `--rivers`, using the same clock as waves.
    rivers: Option<stw_water_rivers::pass::RiversGpu>,
    /// wetland-0001: marsh and carved banks, with `--rivers` (`STW_WETLAND=0` turns it off).
    wetland: Option<stw_wetland::Wetland>,
    /// trees-conifer-0015 stand shader when `--forest`.
    pub forest: Option<stw_trees_conifer_stand::Stand>,
    /// shrubs-0002 shrub pass when `--shrubs`.
    pub shrubs: Option<stw_shrubs::Shrubs>,
    season: Option<stw_ecology::season::Season>,
    /// Their crowns near the camera as leaves (ADR 0095), with `--trees`.
    near_shrubs: Option<stw_shrubs::near::NearShrubs>,
    /// flowers-0002, after grass in the near-vegetation surface (ADR 0101).
    pub flowers: Option<stw_flowers::Flowers>,
    /// micro-plant-0002: the blade the camera zooms into (B5, B6).
    pub micro_plant: Option<stw_micro_plant::MicroPlant>,
    /// Which star data `celestial.sky` runs with ("research", or "none": discs only).
    pub star_profile: String,
    pub utc: (i32, u32, u32, u32, u32, f64),
    /// The world clock's instant (s since 1970-01-01 UTC), set by the app every frame (ADR 0039);
    /// `utc` follows it only to the minute. Waves are a pure function of it (water-lakes-0005).
    pub world_t: f64,
    sun_cache: Option<SunBeam>,
    /// atmosphere-0017: terrain and rock lit by the sun at their own height (STW_SUN_HEIGHT=0: off)
    sun_height: bool,
    /// Regional ground albedo for the atmosphere (ADR 0016): (nadir normal, radius m, rgb).
    albedo_cache: Option<(DVec3, f64, [f32; 3])>,
    albedo_on: bool,
    sh9: Rc<Sh9Ring>,
    /// Latest `atmosphere.sky_sh9` (rgb per coefficient), 1 to 3 frames old.
    sky_sh: Option<[[f32; 3]; 9]>,
    pub debug_levels: bool,
    pub budget: Budget,
    pub frame: u64,
    pub stats: Stats,
    /// `app.taa` parameters (None: no TAA), last frame's unjittered view-projection and
    /// camera position, and a pending history reset.
    taa: Option<(wgpu::Buffer, stw_render_core::taau::TaauOutput)>,
    /// The TAA need not copy its result back on frames without snowfall.
    taa_direct: bool,
    pub taa_prev: Option<(glam::DMat4, DVec3, f64)>,
    pub taa_reset: bool,
    meter_after: Option<u64>,
    /// `app.taa` weights: current frame at rest, at speed; clip sigma; speed (px/frame) of
    /// full weight. `STW_TAA=a,a_fast,gamma,speed` overrides (research knob).
    taa_tune: [f32; 4],
    /// Clip near rest (`taau::REST`); `STW_TAA_REST=gamma,px` overrides.
    taa_rest: [f32; 2],
    /// Reference renders (`STW_REF_SPP`): jitter over this many Halton samples without the
    /// TAA pass (0: off).
    pub ref_spp: u64,
    /// Last frame's camera (ECEF), relative-to-eye view-projection and key-light direction,
    /// for `STW_DUMP_LIGHT` buffer dumps (lighting-gi-0014).
    pub last_view: (DVec3, glam::DMat4, DVec3),
}

pub use stw_render_core::taau::{halton_jitter, taa_jitter};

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

/// The rock field at a point (finest cube units), for the conifers' tree map (ADR 0090).
fn rock_at(f: &stw_geology::RockField, face: u32, i: u32, j: u32) -> Option<stw_trees_conifer_stand::map::RockAt> {
    let level = (12..=18usize).rev().find(|&l| f.word(l, face, i >> (32 - l), j >> (32 - l)).is_some())?;
    let sh = 32 - level;
    let c = stw_geology::decode(f.word(level, face, i >> sh, j >> sh)?);
    // 4-bit margin of the 2.4 m sub-cell, 2 degrees a step (geology MASK_WORDS)
    let margin = c.mask.and_then(|m| {
        let l = f.levels[level].as_ref()?;
        let slot = l.slots[(((j >> sh) / 64 - l.pj0) * l.npi + ((i >> sh) / 64 - l.pi0)) as usize];
        let base = f.mask_base[slot as usize];
        let (x, y) = ((i >> (sh - 4)) & 15, (j >> (sh - 4)) & 15);
        let k = y * 16 + x;
        let word = f.masks.get(base as usize + m as usize * stw_geology::MASK_WORDS + (k >> 3) as usize).filter(|_| base != u32::MAX)?;
        Some((((word >> ((k & 7) * 4)) & 15) as f32 - 7.5) * 2.0)
    });
    Some(stw_trees_conifer_stand::map::RockAt { f: c.f, on_rock: c.stand_on_rock, cover: f.cover(level, face, i >> sh, j >> sh), margin })
}

fn forest_calibration(store: Option<&AlbedoStore>) -> (Vec<stw_trees_conifer_stand::JuneCommunity>, f32) {
    let idx = store.map(|a| &a.index);
    let centre_doy = idx.and_then(|i| i["centre_doy"].as_f64()).unwrap_or(274.0) as f32;
    let june: Vec<stw_trees_conifer_stand::JuneCommunity> = idx
        .and_then(|i| i["metrics"]["community_june_hls"].as_array())
        .map(|rows| {
            rows.iter()
                .filter_map(|r| {
                    Some(stw_trees_conifer_stand::JuneCommunity {
                        id: r["id"].as_u64()? as u16,
                        ndvi_p50: r["ndvi_p10_p50_p90"][1].as_f64()? as f32,
                        median_rgb: [r["median_rgb"][0].as_f64()? as f32, r["median_rgb"][1].as_f64()? as f32, r["median_rgb"][2].as_f64()? as f32],
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    (june, centre_doy)
}

// Placement uses the same leaf-on reference across season reloads (ADR 0082).
// Reuse the active pages when they already match the reference.
fn placement_pages(active: Option<&AlbedoStore>, reference: Option<&std::path::Path>) -> Result<Option<AlbedoStore>, String> {
    match reference {
        Some(path) if active.is_none_or(|a| a.root != path) => AlbedoStore::open(path).map(Some),
        _ => Ok(None),
    }
}

impl Engine {
    /// Aerosol optical depth at 550 nm for the sky (`--aod`; atmosphere-0013). Keeps the
    /// current scattering band factors (atmosphere-0014). The LUTs rebuild on the next frame.
    pub fn set_aod550(&mut self, aod550: f32) {
        let scattering_band = self.params.scattering_band;
        self.params = AtmosphereParams { scattering_band, ..AtmosphereParams::natural_present_slc().with_aod550(aod550) };
        self.seasonal_aerosol = false;
    }

    /// The clean-summer Natural Present aerosol (AOD 0.050; ADR 0021 Proposed), the
    /// Valley View profile's default, with the measured amount of the world date's month
    /// (`stw_atmosphere::season`; 0.050 from mid-May to mid-July).
    pub fn set_clean_sky(&mut self) {
        self.params = AtmosphereParams::natural_present_slc_clean_summer();
        self.set_aod550(self.season_aod550());
        self.seasonal_aerosol = true;
    }

    fn season_aod550(&self) -> f32 {
        stw_atmosphere::season::clear_day_aod550(day_of_year(self.utc.0, self.utc.1, self.utc.2))
    }

    pub fn new(gpu: &GpuContext, d: &EngineDesc, terrain: Arc<Terrain>) -> Result<Self, String> {
        let (w, h) = (d.width, d.height);
        let river_job = d.rivers.then(|| {
            let terrain = terrain.clone();
            std::thread::spawn(move || load_rivers(&terrain))
        });
        let mut graph = FrameGraph::new(gpu, 64);
        graph.timing = d.timing;
        vis::create_resources(&mut graph, gpu, w, h);
        glue::import_resources(&mut graph, gpu, w, h);
        let module = gpu.shader_module("stw-app", glue::SPIRV);

        // Terrain: pools, targets, GPU-driven selection (terrain-0003: page bounds,
        // select, readback), terrain.generate and terrain.draw_forward.
        let mut tg = TerrainGpu::new_gpu_driven(gpu, &mut graph, w, h, 16_384, 131_072, [0.0; 3]);
        tg.pin_coarse(gpu, &graph, &terrain.store, 9);
        if d.albedo {
            tg.upload_albedo(gpu, &mut graph, &terrain);
        }
        for p in ["terrain.page_bounds", "terrain.select", "terrain.sel_readback", "terrain.generate", "terrain.draw_forward"] {
            graph.set_timing_group(p, "terrain");
        }
        let river_dir = stw_water_rivers::default_dir();
        let (river_data, wet_field) = match river_job.map(|j| j.join().expect("river worker")) {
            Some((r, f)) => (crate::data::optional(r, &river_dir, "its rivers, creeks and wetland",
                "layers/water-rivers/tools/bake_segments.py")?.map(|r| Ok(Arc::new(r))), f),
            None => (None, None),
        };
        // No plant roots in a creek, the river or a marsh pool (`margin` m around it).
        let in_water = river_data.as_ref().and_then(|r| r.as_ref().ok()).map(|r| {
            let r = r.clone();
            Arc::new(move |p: DVec3, margin: f32| r.distance_to_water_m(p, 4.0) < margin)
        });
        crate::blocks::set_creek(d.rivers);
        let mut blocks = crate::blocks::enabled().then(|| crate::blocks::Blocks::new(gpu, &mut graph, &module, &terrain,
            river_data.as_ref().and_then(|r| r.as_deref().ok()))).transpose()?;
        // The rock field feeds the loose blocks drawn into terrain's targets and geology.rock.
        let rock_dir = stw_geology::RockField::default_dir();
        let rock_field = d.rock.then(|| crate::data::optional(stw_geology::RockField::open(&rock_dir), &rock_dir,
            "bare rock (cliffs, talus and slabs stay plain ground)", "layers/geology/tools/build_rock.py")).transpose()?.flatten().map(Arc::new);
        let talus = match &rock_field {
            Some(f) if blocks.is_none() && std::env::var("STW_TALUS").as_deref() != Ok("0") => {
                let (t, f) = (terrain.clone(), f.clone());
                Some(stw_terrain_micro::TalusGpu::new(gpu, &mut graph, Arc::new(move |face, i, j, level| t.height_at_key(face, i, j, glam::DVec2::ZERO, level)),
                    Arc::new(move |face, i, j| f.share_at(face, i, j)), stw_terrain::gpu::COLOR_FORMAT, stw_terrain::gpu::NORMAL_FORMAT))
            }
            _ => None,
        };
        for p in [stw_terrain_micro::TALUS_PASS, stw_terrain_micro::talus_pass::TALUS_SUN_PASS] {
            if talus.is_some() { graph.set_timing_group(p, "talus"); }
        }
        graph.add_pass(Box::new(TerrainBridge));
        let wetland = wet_field.clone().map(|(f, plane)| stw_wetland::Wetland::new(gpu, &mut graph, w, h, f, plane, stw_terrain::gpu::DEPTH));

        let slot = |name: &str| SLOTS.iter().find(|s| s.name == name).unwrap();
        let add_slot = |graph: &mut FrameGraph, name: &str| {
            if d.placeholders {
                graph.add_pass(Box::new(Placeholder(slot(name))));
                graph.set_timing_group(slot(name).name, PLACEHOLDER_GROUP);
            }
        };
        // Mountain forests (trees-conifer-0015): after the terrain bridge and `lighting.sun`,
        // writes `trees_conifer.stand`, which the resolve mixes over its own shading.
        let forest_dir = std::env::var_os("STW_FOREST_FIELD").map(std::path::PathBuf::from).unwrap_or_else(|| stw_ecology::CommunityField::default_dir().join("wasatch"));
        // Without the field the frame runs on, with a warning that names what it lacks. The
        // stand, the shrubs and the tree map read levels 12 to 20.
        let mountain_field = |lost: &str| {
            crate::data::optional(stw_ecology::CommunityField::load_to(&forest_dir, 20), &forest_dir, lost,
                "copy it from a pod with STW_PULL_DATA=derived/ecology/field/v2/wasatch tools/remote true, or set $STW_FOREST_FIELD")
                .map(|f| f.map(Arc::new))
        };
        let forest_field = if d.forest { mountain_field("its conifer forest")? } else { None };
        // Communities trees-broadleaf draws as instances within its radius fade in beyond it.
        let near = |name: &str| d.trees && stw_trees_broadleaf::species::community_species(name).is_some();
        // Per-community June statistics (terrain-0017's albedo index) set the woody cover
        // (trees-conifer-0018); absent (fall set, no table) the ecology cover table does.
        let (june, centre_doy) = forest_calibration(terrain.albedo.as_ref());
        // Near conifers (trees-conifer-0020, ADR 0026): the stand's mixed-conifer and spruce-fir
        // crowns inside about 1 km, drawn by trees-broadleaf's instancing pass.
        // The near conifers' applied placement, from trees-broadleaf to the stand (ADR 0026).
        let hand_slot: stw_trees_conifer_stand::pass::HandoverSlot = Default::default();
        let near_conifers = match (&forest_field, d.trees) {
            (Some(field), true) => {
                let (octaves, crown_seed) = stw_trees_conifer_stand::pass::seeds();
                let th = terrain.clone();
                let ta = terrain.clone();
                let reference = AlbedoStore::dir_for_day(173).map(|(path, _, _)| path);
                let pages = placement_pages(ta.albedo.as_ref(), reference.as_deref())?;
                let (cover, cover_day) = forest_calibration(pages.as_ref().or(ta.albedo.as_ref()));
                // The rock field's word at a tree (ADR 0090): the finest cell that has one.
                let rock_field = if d.rock { stw_geology::RockField::open(&stw_geology::RockField::default_dir()).ok() } else { None };
                Some(Arc::new(stw_trees_conifer_stand::near::NearPlacement {
                    field: field.clone(),
                    forms: stw_trees_conifer_stand::pass::forms_table(&near, &cover, cover_day, true),
                    octaves,
                    crown_seed,
                    height_key: Arc::new(move |face, i, j| th.height_at_key(face, i, j, glam::DVec2::ZERO, 22).0),
                    // ADR 0095: no conifers inside the foothill thickets `shrubs` draws, near or far.
                    taken: {
                        let cover = d.shrubs.then(|| stw_shrubs::ShrubCover::open(&stw_shrubs::ShrubCover::default_dir()).ok()).flatten();
                        let water = in_water.clone();
                        (cover.is_some() || water.is_some()).then(|| {
                            Arc::new(move |p| cover.as_ref().is_some_and(|c| c.owns(p)) || water.as_ref().is_some_and(|w| w(p, 0.8))) as stw_trees_conifer_stand::near::TakenFn
                        })
                    },
                    rock: rock_field.map(|f| Arc::new(move |face, i, j| rock_at(&f, face, i, j)) as stw_trees_conifer_stand::map::RockFn),
                    albedo: Arc::new(move |n| {
                        let (rgb, land) = pages.as_ref().or(ta.albedo.as_ref())?.at_normal(n, 32)?;
                        (land > 0.0).then_some(rgb)
                    }),
                }))
            }
            _ => None,
        };
        let level = d.lakes.map(lake_level).transpose()?.flatten();
        // Broadleaf trees (trees-broadleaf-0001): load `vis.depth`, write
        // `trees_broadleaf.surface`, which the resolve turns into radiance.
        let mut shoots = None;
        let mut deadwood = None;
        let trees = if d.trees {
            let dir = std::env::var_os("STW_TREES_FIELD").map(std::path::PathBuf::from).unwrap_or_else(|| stw_ecology::CommunityField::default_dir().join("valley"));
            let mut field = stw_ecology::CommunityField::load_to(&dir, 21).map_err(|e| format!("--trees: ecology field {}: {e} (layers/ecology/tools/build_field.py)", dir.display()))?;
            // The mountains east of the valley crop (aspen groves, ADR 0113).
            if stw_ecology::clones::groves_on() {
                let dive = stw_ecology::CommunityField::default_dir().join("dive");
                if let Some(east) = crate::data::optional(stw_ecology::CommunityField::load_to(&dive, 21), &dive,
                    "its aspen groves east of the valley", "layers/ecology/tools/build_field.py")? {
                    field.merge(east);
                }
            }
            if let Some((wet, plane)) = &wet_field {
                stw_wetland::riparian::plant(&mut field, wet, plane);
            }
            let t = terrain.clone();
            let mut rock: Option<crate::alpine::RockFn> = None;
            let ground: stw_trees_broadleaf::pass::GroundFn = {
                let water = in_water.clone();
                Arc::new(move |lat, lon| {
                    let h = t.height_at(lat, lon, 22).0;
                    let p = stw_planet_shape::ellipsoid::geodetic_to_ecef(lat.to_radians(), lon.to_radians(), h);
                    if water.as_ref().is_some_and(|w| w(p, 1.5)) { f64::NAN } else { h }
                })
            };
            let extra = near_conifers.clone().map(|p| {
                let mut x = p.extra_trees(stw_trees_conifer_stand::near::PLACE_RADIUS_M, stw_trees_conifer_stand::pass::handover_m());
                x.applied = Some(stw_trees_conifer_stand::pass::handover_applied(hand_slot.clone()));
                if crate::alpine::enabled() {
                    rock = Some(crate::alpine::add_islands(&mut x, terrain.clone(), level.clone()));
                }
                x
            });
            // Aspens and maples root in soil: the rock field's word, as for the conifers above.
            let soil = d.rock.then(|| stw_geology::RockField::open(&stw_geology::RockField::default_dir()).ok()).flatten().map(|f| {
                Arc::new(move |face, i, j| rock_at(&f, face, i, j).is_none_or(|r| !r.on_rock && r.f < 0.3 && r.margin.is_none_or(|m| m < 0.0))) as stw_trees_broadleaf::pass::SoilFn
            });
            let tb = TreesBroadleaf::new(gpu, &mut graph, w, h, Arc::new(field), stw_trees_broadleaf::pass::Site { height: ground, soil }, extra);
            graph.set_timing_group(stw_trees_broadleaf::PASS_NAME, "trees_broadleaf");
            if let Some(l) = level.clone() {
                // no shrub roots on polished slab or boulders
                tb.set_lakes(Arc::new(move |la, lo| l(la, lo).filter(|_| !rock.as_ref().is_some_and(|f| f(la, lo)))));
            }
            if d.shrubs {
                tb.leave(stw_trees_broadleaf::species::GAMBEL_OAK);
            }
            shoots = near_conifers.is_some().then(|| stw_trees_conifer_stand::shoots::Shoots::new(gpu, &mut graph));
            // Dead wood after all trees, before grass (ADR 0142); it draws the snags of the conifers' map.
            if std::env::var("STW_DEADWOOD").as_deref() != Ok("0") {
                deadwood = Some(crate::deadwood::DeadWood::new(gpu, &mut graph, terrain.clone()));
                shoots.iter_mut().for_each(|s| s.draw_snags = false);
            }
            Some(tb)
        } else {
            None
        };
        // Shrub crowns near the camera as leaves, into the trees' surface (ADR 0095).
        let near_shrubs = match (&forest_field, d.trees && d.shrubs) {
            (Some(field), true) => stw_shrubs::ShrubCover::open(&stw_shrubs::ShrubCover::default_dir()).ok().map(|cover| {
                let t = terrain.clone();
                let ground: stw_shrubs::near::HeightFn = Arc::new(move |lat, lon| t.height_at(lat, lon, 22).0);
                let mut place = stw_shrubs::near::NearPlacement::new(cover, field.clone(), ground);
                place.keep_out = in_water.clone().map(|w| Arc::new(move |p| w(p, 0.6)) as _);
                let n = stw_shrubs::near::NearShrubs::new(gpu, &mut graph, place, stw_trees_broadleaf::pass::tree_shadows());
                graph.set_timing_group(stw_shrubs::near::SUN_PASS, "shrubs_near");
                graph.set_timing_group(stw_shrubs::near::SUN_FINE_PASS, "shrubs_near");
                graph.set_timing_group(stw_shrubs::near::NEAR_PASS, "shrubs_near");
                n
            }),
            _ => None,
        };
        // Grass (grass-0002, `--grass`): after the bridge, on `app.surface_ldr` and `vis.depth`,
        // in place of the vegetation.envelope placeholder.
        let grass = if d.grass {
            let pages = stw_ecology::CommunityField::default_dir().join("S19.pages");
            let field = crate::data::optional(stw_grass::load_field(), &pages,
                "its grass communities (steppe grass everywhere)", "layers/ecology/tools/build_field.py")?;
            Some(stw_grass::Grass::new(gpu, &mut graph, w, h, terrain.clone(), field, stw_grass::GrassOpts::default()))
        } else {
            None
        };
        // Wildflowers (flowers-0002): after grass, whose surface contract they share (ADR 0101).
        let flowers = if d.flowers && grass.is_some() {
            forest_field.clone().map_or_else(|| mountain_field("its wildflowers"), |f| Ok(Some(f)))?
                .map(|field| stw_flowers::Flowers::new(gpu, &mut graph, terrain.clone(), field, trees.is_some()))
        } else {
            None
        };
        let micro_plant = d.micro_plant.filter(|_| grass.is_some()).map(|p| stw_micro_plant::MicroPlant::new(gpu, &mut graph, stw_micro_plant::Blade::at(&terrain, p)));
        if trees.is_none() && grass.is_none() {
            add_slot(&mut graph, "vegetation.envelope");
        }
        // Ground detail (terrain-micro-0003, layer README integration note): reads
        // `vis.depth`, writes `terrain_micro.surface` and `terrain_micro.material`, which
        // the resolve applies. Use the selected study mix until soil maps supply recipes.
        let coarse_talus = d.micro && std::env::var_os("STW_COARSE_TALUS").is_some();
        let field_soil = d.micro && !coarse_talus && std::env::var("STW_FIELD_SOIL").as_deref() == Ok("1");
        let micro = if d.micro {
            let mut recipe = if field_soil { grassland_soil() } else { GroundRecipe::talus_broads_fork() };
            if coarse_talus {
                recipe.lichen = 0.06;
                recipe.rock_var = 0.26;
                for (lith, p) in recipe.lith.iter_mut().zip([0.18, 0.06, 0.06, 0.70]) {
                    lith.p = p;
                }
                // Evaluation only. Hypothesis from Olympus ascent 18, no measured sieve curve.
                for (o, cover) in recipe.octaves.iter_mut().zip([0.30, 0.44, 0.38, 0.28]) {
                    o.cover = cover;
                    o.h_ratio = 0.42;
                    o.angular = 0.94;
                }
                // Sparse partially buried slabs. Keep the smaller fragment octaves.
                let mut slab = recipe.octaves[0];
                slab.d = 2.0;
                slab.cover = 0.18;
                slab.h_ratio = 0.26;
                slab.bury = [0.20, 0.55];
                slab.elong = [0.42, 0.86];
                recipe.octaves.insert(0, slab);
            }
            let m = TerrainMicro::new(gpu, &mut graph, w, h, recipe, None);
            graph.set_timing_group(stw_terrain_micro::PASS_NAME, "terrain_micro");
            Some(m)
        } else {
            add_slot(&mut graph, "terrain_micro.raster");
            None
        };
        // Lighting (lighting-gi-0004): the real `lighting.sun` without cascades (no caster
        // geometry in render-core's pools yet), so contact, horizon and cloud terms from
        // `vis.depth`; the other four lighting passes are the layer's stubs. Horizon pages
        // come from the app's feed (src/horizon.rs) into the generator's own output
        // buffer, imported as `light.horizon_pages`.
        let lighting = lighting_gi::add_lighting(
            &mut graph,
            gpu,
            &LightingDesc {
                width: w,
                height: h,
                mode: LightingMode::Live,
                world_seed: 0,
                horizon_pages: 1,
                sky_sh9: lighting_gi::constant_sky_sh9([0.0; 3]),
                sun: Some(SunDesc {
                    cascades: None,
                    // lighting-gi-0010: no per-pixel near march for sky light; view-targeted
                    // horizon pages carry it (vv014: 0.39 vs 0.75 codes mean sky error against
                    // the 8-step march, lighting.sun 0.61 vs 1.17 ms). `STW_SKY_NEAR_STEPS=8` for A/B.
                    params: lighting_gi::sun::SunParams {
                        sky_from_horizon: d.sky_horizon,
                        sky_near_steps: std::env::var("STW_SKY_NEAR_STEPS").ok().and_then(|v| v.parse().ok()).unwrap_or(0),
                        near_steps: crate::horizon::hzk(3, 40.0) as u32,
                        near_range_texels: crate::horizon::hzk(4, 4.4) as f32,
                        near_max_levels: crate::horizon::hzk(5, 7.0) as u32,
                        near_footprint: crate::horizon::hzk(9, 1.0) as f32,
                        near_start_footprints: crate::horizon::hzk(11, 1.0) as f32,
                        ..Default::default()
                    },
                    ..Default::default()
                }),
            },
        );
        let horizon = HorizonFeed::new(gpu);
        graph.import_buffer(LIGHT_HORIZON_PAGES, horizon.borrow().hz.out.clone());

        graph.add_pass(Box::new(HorizonPass(horizon.clone())));
        graph.set_timing_group("app.horizon_pages", "lighting.horizon");
        graph.set_timing_group("lighting.sun", "lighting.sun");
        for p in ["lighting.horizon", "lighting.sky", "lighting.env", "lighting.reflect"] {
            graph.set_timing_group(p, PLACEHOLDER_GROUP);
        }
        // Snow cover (snow-ice-0001): reads `vis.depth`, writes `snow_ice.surface`, which the
        // resolve mixes over terrain's shade. The field is the one built for the world date.
        let storm = std::env::var_os("STW_SNOW_EVENT")
            .map(|path| stw_snow_ice::storm::Storm::read(std::path::Path::new(&path))).transpose()?;
        if storm.is_some() && d.snow.is_none() {
            return Err("STW_SNOW_EVENT needs --snow and a dated snow field".into());
        }
        let snow = match d.snow {
            Some(utc) => {
                let (field, off) = SnowField::for_instant(utc, SNOW_FIELD_MAX_MINUTES)?;
                eprintln!("stw: snow field {} ({off:+} min from the world date)", field.key);
                let s = SnowIce::new(gpu, &mut graph, w, h, field, grass.is_some());
                let t = terrain.clone();
                s.set_ground(std::sync::Arc::new(move |la, lo, cell: f64| t.height_at(la, lo, (10_007_543.0 / cell).log2().round() as u8).0 as f32));
                graph.set_timing_group(stw_snow_ice::PASS_NAME, "snow_ice");
                Some(s)
            }
            None => None,
        };
        // What the resolve shows without reading materials, the shrubs or the stand.
        let hiders: Vec<_> = [trees.as_ref().map(|_| stw_trees_broadleaf::pass::SURFACE), grass.as_ref().map(|_| stw_grass::GRASS_SURFACE)].into_iter().flatten().collect();
        // Surface detail (materials-0002): after terrain-micro (evaluated on its grains),
        // before the resolve, which applies it through `materials_detail` in app.slang.
        let materials = d.materials.map(|mode| {
            let m = stw_materials::Materials::new(gpu, &mut graph, w, h, d.micro, mode, d.pvt, &hiders);
            if grass.is_some() {
                m.steppe_near.set((15.0, 32.0)); // the blades thin out from about 30 m
            }
            let t = terrain.clone();
            m.set_ground(Arc::new(move |f, i, j, v| t.height_at_key(f, i, j, glam::DVec2::ZERO, v)));
            graph.set_timing_group(stw_materials::DETAIL_PASS, "materials");
            if mode == stw_materials::Mode::Pvt {
                graph.set_timing_group(stw_materials::FEEDBACK_PASS, "materials");
                graph.set_timing_group(stw_materials::BAKE_PASS, "materials.bake");
            }
            m
        });
        // Rock exposure (geology-0001): reads only the depth, written before the resolve.
        let mut runoff_field = None;
        let geology = rock_field.map(|field| {
            let g = stw_geology::Geology::new(gpu, &mut graph, w, h, &field);
            graph.set_timing_group(stw_geology::ROCK_PASS, "geology");
            graph.set_timing_group(stw_geology::MATERIAL_PASS, "geology.material");
            if std::env::var_os("STW_RUNOFF").is_some() { runoff_field = Some(field); }
            g
        });
        // Autumn of plants and ground (proposed ADR 0130): read by shrubs, the stand and the resolve.
        let season_field = if d.shrubs || forest_field.is_some() {
            forest_field.clone().map_or_else(|| mountain_field("its shrubs and the plants' season"), |f| Ok(Some(f)))?
        } else {
            None
        };
        let season = season_field.as_ref().map(|field| {
            graph.set_timing_group(stw_ecology::season::PASS_NAME, "ecology.season");
            stw_ecology::season::Season::new(gpu, &mut graph, w, h, field)
        });
        // Shrubs (shrubs-0002): after geology, before the stand; the resolve mixes
        // `shrubs.surface` over the rest before the stand's.
        let shrubs = if d.shrubs {
            let field = season_field.clone();
            let dir = stw_shrubs::ShrubCover::default_dir();
            let cover = crate::data::optional(stw_shrubs::ShrubCover::open(&dir), &dir,
                "its shrubs and oak thickets, near and far (conifers stand in their place)", "layers/shrubs/tools/build_cover.py")?;
            match (field, cover) {
                (Some(field), Some(cover)) => {
                    let s = stw_shrubs::Shrubs::new(gpu, &mut graph, w, h, &field, &cover, geology.as_ref().map(|g| g.end_members), grass.is_some());
                    graph.set_timing_group(stw_shrubs::PASS_NAME, "shrubs");
                    Some(s)
                }
                _ => None,
            }
        } else {
            None
        };
        let forest = if let Some(field) = forest_field {
            let mut s = stw_trees_conifer_stand::Stand::new(gpu, &mut graph, w, h, &field, &near, &june, centre_doy, near_conifers.is_some(), geology.as_ref().map(|g| g.end_members), snow.is_some());
            if near_conifers.is_some() {
                s.placement = near_conifers.clone();
            }
            graph.set_timing_group(stw_trees_conifer_stand::PASS_NAME, "trees_conifer_stand");
            if shrubs.is_some() {
                s.leave_to(gpu, &stw_shrubs::draws_canopy);
            }
            Some(s)
        } else {
            None
        };
        let runoff_map = crate::runoff::Runoff::texture(gpu);
        let alpine = crate::alpine::Alpine::new(gpu, terrain.clone(), level);
        let resolve = SurfaceResolve::new(gpu, &module, runoff_map.as_ref(), alpine.view(), d.micro, snow.is_some(), materials.is_some(), trees.is_some(), grass.is_some(), forest.is_some(), geology.is_some(), shrubs.is_some(), season.is_some());
        let resolve_params = resolve.params.clone();
        graph.add_pass(Box::new(resolve));
        let tree_maps = (trees.is_some() && stw_trees_broadleaf::pass::tree_shadows()).then_some([stw_trees_broadleaf::pass::SUN_DEPTH, stw_trees_broadleaf::pass::SUN_NEAR]);
        if let Some(x) = &wetland {
            x.add_ground(&mut graph, tree_maps);
        }
        // ADR 0115: near-field sky visibility and bounce, on the shaded surface before water and air.
        let local = stw_lighting_gi::local::LocalLight::new(gpu, stw_terrain::gpu::NORMAL, w, h);
        let local_params = local.params.clone();
        graph.add_pass(Box::new(local));
        // ADR 0049. Both passes sample the same dry scene. The lake
        // covers channels flooded by the seasonal water level.
        let mut lakes = d.lakes.and_then(|m| open_lakes(gpu, &mut graph, m));
        if let Some(l) = &mut lakes { l.set_terrain(terrain.clone()); }
        let dry = lakes.as_ref().and_then(|l| l.dry_scene());
        let rivers = river_data.and_then(|r| open_rivers(&terrain, gpu, &mut graph, r, blocks.is_some(), dry));
        // Reconstruct cloud radiance before water for same-frame sky reflections.
        // Composite the visible sky after atmospheric perspective as before.
        let (clouds, cloud_columns, cloud_composite) = if d.clouds {
            let snapshot = match &d.clouds_preloaded {
                Some(s) => s.clone(),
                None => Arc::new(load_cloud_snapshot(d.clouds_snapshot.as_deref())?),
            };
            let (state, composite) = add_clouds(&mut graph, gpu, w, h, &snapshot)?;
            (Some(state), Some(snapshot), Some(composite))
        } else { (None, None, None) };
        if let Some(l) = &lakes {
            l.register_surface(&mut graph, d.clouds.then_some(clouds_pass::RADIANCE));
        } else {
            add_slot(&mut graph, "water.surface");
        }
        if let Some(x) = &wetland {
            x.add_plants(&mut graph, tree_maps);
            for p in [stw_wetland::pass::GEOMETRY, stw_wetland::pass::GROUND, stw_wetland::pass::PLANTS] {
                graph.set_timing_group(p, "wetland");
            }
        }
        let entrances = match (&lakes, &rivers) {
            (Some(l), Some(r)) if std::env::var("STW_INLETS").as_deref() == Ok("1") =>
                crate::runoff::entrances(&terrain, &l.region, &r.rivers, d.lakes.unwrap_or(6)),
            _ => Vec::new(),
        };
        let runoff = crate::runoff::Runoff::new(runoff_map, &terrain, runoff_field.as_deref(), lakes.as_ref().map(|l| l.region.as_ref()),
            rivers.as_ref().map(|r| r.rivers.as_ref()), d.lakes.unwrap_or(6))?;
        if let (Some(r), Some(b)) = (&rivers, &mut blocks) {
            b.follow(terrain.clone(), r.rivers.clone());
            r.set_obstacles(gpu, b.obstacles(), &r.rivers.wakes(b.obstacles()));
        }
        if let (Some(g), Some(l)) = (&grass, &lakes) {
            g.set_lakes(l.region.clone());
        }
        if let (Some(g), true) = (&grass, crate::alpine::enabled()) {
            g.set_alpine(alpine.ground_fn());
        }
        if let (Some(f), Some(l)) = (&flowers, &lakes) {
            f.set_lakes(l.region.clone());
        }
        // grass-0003 (ADR 0033 point 2, draft for the grass owner): no grass roots in the
        // wetted channel, not with --no-rivers
        if let (Some(g), Some(r)) = (&grass, &rivers) {
            g.set_rivers(Some(r.rivers.clone()));
        }
        if let (Some(f), Some(w)) = (&flowers, in_water) {
            f.set_keep_out(Arc::new(move |n, h| {
                let (lat, lon) = stw_planet_shape::geodetic_from_normal(n);
                w(stw_planet_shape::ellipsoid::geodetic_to_ecef(lat, lon, h), 0.0)
            }));
        }

        // Atmosphere: LUTs (rebuilt only when params change), sky-view LUT, sky pixels.
        let params = AtmosphereParams::natural_present_slc();
        lut_pass::import_luts(&mut graph, gpu);
        sky_pass::import_sky(&mut graph, gpu);
        let lut = lut_pass::shared_state(params);
        graph.add_pass(Box::new(LutPass::new(gpu, lut.clone())));
        let sky = sky_pass::shared_sky_state(lut.clone());
        let (sv, comp) = sky_pass::sky_passes(gpu, sky.clone());
        graph.add_pass(Box::new(sv));
        // Between the sky pass and the composite: after the composite's raster pass the
        // copy's timestamps absorbed the wait for it (p99 0.33 ms for 144 bytes).
        let sh9 = Sh9Ring::new(gpu);
        graph.add_pass(Box::new(Sh9Readback(sh9.clone())));
        graph.add_pass(Box::new(comp));
        for p in [lut_pass::PASS_NAME, sky_pass::SKY_PASS, sky_pass::COMPOSITE_PASS] {
            graph.set_timing_group(p, "atmosphere");
        }

        // Celestial (celestial-0007): Sun and Moon discs, stars and the Milky Way added
        // into sky pixels after `atmosphere.composite`, attenuated by the atmosphere's own
        // transmittance LUT through its published consumer bind group. Star data is the
        // research profile from $STW_DATA (never in git); without it, discs only.
        let link = AtmosphereLink {
            layout: sky_pass::consumer_layout(&gpu.device),
            reads: sky_pass::CONSUMER_READS,
            bind_group: sky_pass::consumer_bind_group,
        };
        let star_dir = SkyData::default_dir();
        let star_data = crate::data::optional(SkyData::load(&star_dir, "research"), &star_dir.join("stars_v8_research.bin"),
            "its stars and Milky Way (Sun and Moon only)", "layers/celestial/tools/build_stars.py")?.unwrap_or_else(SkyData::none);
        let star_profile = star_data.profile.clone();
        let celestial_pass = celestial_pass::add_sky_pass(&mut graph, gpu, &star_data, link);
        drop(star_data);
        graph.set_timing_group(celestial_pass::SKY_PASS, "celestial");
        if let Some(composite) = cloud_composite {
            graph.add_pass(composite);
        } else {
            add_slot(&mut graph, "clouds.march");
        }
        if let Some(l) = &lakes { l.register_environment(&mut graph); }
        let local_air = clouds.as_ref().map(|c| stw_weather::air::LocalAir::register(gpu, &mut graph, c.clone(), terrain.clone(), w, h));
        let taa = if d.taa {
            let t = stw_render_core::taau::Taau::new(gpu, glue::COLOR_HDR, w, h);
            let params = (t.params.clone(), t.output.clone());
            graph.add_pass(Box::new(t));
            graph.set_timing_group(stw_render_core::taau::TAAU_PASS, "taa");
            Some(params)
        } else {
            add_slot(&mut graph, "render.taau");
            None
        };

        let snowfall = crate::snowfall::Snowfall::register(gpu, &mut graph, &module)?;

        // Camera optics: meter, observe, blur, finish -> color.display.
        let optics = if std::env::var("STW_FOCUS").as_deref() == Ok("1") {
            CameraOptics::with_depth(gpu, &mut graph, w, h)
        } else {
            CameraOptics::new(gpu, &mut graph, w, h)
        };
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
        // Camera optics can read the TAA's own result, which saves the copy back to color.hdr on
        // every frame without snowfall (which draws over it). Any other later user, or
        // STW_DUMP_LIGHT (reads color.hdr after the frame), keeps the copy.
        let mut taa_direct = false;
        if let Some((_, resolved)) = &taa {
            let later = graph.users_after(gpu, stw_render_core::taau::TAAU_PASS, glue::COLOR_HDR)?;
            taa_direct = std::env::var("STW_TAA_DIRECT").as_deref() != Ok("0")
                && std::env::var_os("STW_DUMP_LIGHT").is_none()
                && later.iter().all(|p| p.starts_with("camera_optics.") || *p == crate::snowfall::NAME);
            optics.read_resolved(resolved.clone());
        }

        let sel_params = SelectParams { target_px: d.target_px, ..Default::default() };
        let utc = (2026, 10, 1, 22, 30, 0.0);
        let celestial = sky_at(utc)?;
        let start_rain = std::env::var("STW_START_RAIN").as_deref() == Ok("1");
        // A wet start places the advancing shelf over the valley, while
        // the forecast walk still begins ahead of the front.
        let wet_front = start_rain && cloud_columns.as_ref().is_some_and(|s| s.id == "wasatch-east");
        let scene_start = (
            if wet_front { 900. } else { 0. },
            if start_rain {
                LiveWeather { preset: 4, mix: Some([0., 1., 0., RAIN_MM_H]), wetness: 1. }
            } else { LiveWeather::default() },
        );
        Ok(Self {
            width: w,
            height: h,
            graph,
            blocks,
            ground_grain: std::env::var("STW_GROUND_GRAIN").as_deref() == Ok("1"),
            forest_floor: std::env::var("STW_FOREST_FLOOR").as_deref() == Ok("1"),
            floor: (std::env::var("STW_FLOOR_DENSITY").as_deref() == Ok("1")).then(|| crate::duff::Floor::new(hand_slot)),
            terrain,
            tg,
            sel_params,
            sel: SelCounters::default(),
            sky,
            params,
            seasonal_aerosol: false,
            frame_params: params,
            lut,
            optics,
            exposure: Exposure::new(3_000.0),
            runoff,
            entrances,
            resolve_params,
            local_params,
            present_target,
            overlay_on,
            celestial,
            celestial_pass,
            lighting,
            horizon,
            sun_vis: true,
            near_terrain: false,
            near_pool_set: false,
            sky_vis: false,
            sky_bounce: true,
            sky_vis_debug: false,
            sun_vis_debug: None,
            clouds,
            snowfall,
            local_air,
            weather_spec: std::env::args().skip_while(|a| a != "--weather").nth(1).unwrap_or_else(|| "auto".into()),
            wind_override: std::env::var("STW_WIND").ok().as_deref().map(stw_wind::parse).transpose()?,
            wind_epoch: None,
            wind_before: None,
            wind_heights: Default::default(),
            wind_ridges: Default::default(),
            cloud_columns,
            cloud_time_s: scene_start.0,
            clock_rate: 0.0,
            moonlight: true,
            moon_key: false,
            cloud_last_pos: None,
            micro,
            coarse_talus,
            field_soil,
            walk_contact: false,
            snow,
            storm,
            weather: scene_start.1,
            scene_start,
            materials,
            geology,
            talus,
            rock_debug: 0,
            alpine,
            alpine_on: crate::alpine::enabled(),
            substrate: if std::env::var_os("STW_OLYMPUS_SUBSTRATE").is_some() {
                std::env::var("STW_COLLUVIAL").ok().and_then(|s| s.parse::<f32>().ok()).filter(|x| *x >= 0.0).unwrap_or(1.0)
            } else if std::env::var_os("STW_SUNDIAL").is_some() {
                -1.0
            } else { 0.0 },
            rock_lift: std::env::var("STW_OLYMPUS_LIFT").ok()
                .and_then(|s| s.parse::<f32>().ok()).filter(|x| (0.0..=1.0).contains(x)).unwrap_or(0.0),
            materials_lod: None,
            trees,
            shoots,
            deadwood,
            grass,
            grass_time_s: 0.0,
            lakes,
            rivers,
            wetland,
            forest,
            shrubs,
            season,
            near_shrubs,
            flowers,
            micro_plant,
            star_profile,
            utc,
            world_t: crate::clock::to_seconds(utc),
            sun_cache: None,
            sun_height: std::env::var("STW_SUN_HEIGHT").as_deref() != Ok("0"),
            albedo_cache: None,
            albedo_on: d.albedo,
            sh9,
            sky_sh: None,
            debug_levels: false,
            budget: Budget { page_uploads: Some(d.page_uploads), generations: None },
            frame: 0,
            stats: Stats::default(),
            taa,
            taa_direct,
            taa_prev: None,
            taa_reset: true,
            meter_after: None,
            ref_spp: 0,
            last_view: (DVec3::ZERO, glam::DMat4::IDENTITY, DVec3::ZERO),
            taa_tune: std::env::var("STW_TAA").map_or([0.1, 0.4, 1.0, 24.0], |s| {
                let v: Vec<f32> = s.split(',').map(|x| x.trim().parse().expect("STW_TAA a,a_fast,gamma,speed")).collect();
                [v[0], v[1], v[2], v[3]]
            }),
            taa_rest: std::env::var("STW_TAA_REST").map_or(stw_render_core::taau::REST, |s| {
                let v: Vec<f32> = s.split(',').map(|x| x.trim().parse().expect("STW_TAA_REST gamma,px")).collect();
                [v[0], v[1]]
            }),
        })
    }

    pub fn execution_order(&mut self, gpu: &GpuContext) -> Vec<&'static str> {
        self.graph.execution_order(gpu).unwrap_or_default()
    }

    /// Sets the UTC time the Sun is computed for (celestial `SkyState`).
    pub fn set_utc(&mut self, utc: (i32, u32, u32, u32, u32, f64)) -> Result<(), String> {
        self.celestial = sky_at(utc)?;
        self.utc = utc;
        self.world_t = crate::clock::to_seconds(utc);
        self.sun_cache = None;
        if self.seasonal_aerosol {
            self.set_aod550(self.season_aod550());
            self.seasonal_aerosol = true;
        }
        Ok(())
    }

    /// The direct beam under the camera: atmosphere CPU transmittance times celestial's
    /// top-of-atmosphere irradiance, by height, through sunset. Cached.
    fn ground_irradiance(&mut self, up: DVec3, sun: DVec3, toa: [f32; 3]) -> SunBeam {
        if let Some(b) = self.sun_cache
            && (b.up - up).length() < 1e-4 // 640 m of flight; 1e-3 made a 1 deg sun pop every 6.4 km
            && (b.dir - sun).length() < 1e-4
            && b.toa == toa
        {
            return b;
        }
        let el = sun.dot(up).clamp(-1.0, 1.0).asin().to_degrees();
        let lifted = if el < SUN_LIFT_DEG {
            let min = SUN_LIFT_DEG.to_radians();
            let hz = (sun - up * sun.dot(up)).try_normalize().unwrap_or_else(|| up.any_orthonormal_vector());
            hz * min.cos() + up * min.sin()
        } else {
            sun
        };
        let y = |e: [f32; 3]| 0.2126 * f64::from(e[0]) + 0.7152 * f64::from(e[1]) + 0.0722 * f64::from(e[2]);
        // atmosphere-0017: the sun at the pixel's height over the sun at the ground (the
        // summits see 1.7 km less air at last light); STW_SUN_HEIGHT=0 keeps the ground's
        // The lifted table stays valid while the sun sinks (same elevation, any azimuth).
        let kept = self.sun_cache.filter(|b| el < SUN_LIFT_DEG && b.lifted && b.toa == toa && (b.up - up).length() < 1e-4);
        let day = kept.map_or_else(|| stw_atmosphere::sun_by_height(up.to_array(), lifted.to_array(), toa, &self.frame_params, glue::SUN_H_STEP_M, glue::SUN_H_N), |b| b.day.to_vec());
        let e_ref = day[0].map(f64::from);
        let mut colour: [[f32; 4]; glue::SUN_H_N] = std::array::from_fn(|i| {
            let k: [f32; 3] = std::array::from_fn(|c| (day[i][c] / day[0][c].max(1e-12)).clamp(0.0, 16.0));
            [k[0], k[1], k[2], 0.0]
        });
        let mut share = [1.0f64; glue::SUN_H_N];
        let mut fade = 1.0;
        if el < SUN_LIFT_DEG {
            // The disc leaves the valley floor first and the crests up to 1.5 degrees later.
            let set = stw_atmosphere::sunset_by_height(up.to_array(), sun.to_array(), toa, &self.frame_params, glue::SUN_H_STEP_M, glue::SUN_H_N);
            for i in 0..glue::SUN_H_N {
                share[i] = (y(set[i]) / y(day[i]).max(1e-12)).min(1.0);
                if share[i] > 1e-4 {
                    for c in 0..3 {
                        colour[i][c] = (f64::from(set[i][c]) / (e_ref[c].max(1e-12) * share[i])).clamp(0.0, 16.0) as f32;
                    }
                }
            }
            // Highest ground that matters here: 2.5 km above the camera's (4 km above the sea).
            fade = share[..=(2500.0 / glue::SUN_H_STEP_M) as usize].iter().fold(0.0f64, |a, &b| a.max(b));
            if fade < 1e-4 {
                fade = 0.0;
            }
        }
        let ground = if fade > 0.0 { share[0] } else { 0.0 };
        let table = std::array::from_fn(|j| std::array::from_fn(|i| if fade > 0.0 { (share[4 * j + i] / fade).min(1.0) as f32 } else { 1.0 }));
        let b = SunBeam { up, dir: sun, toa, lifted: el < SUN_LIFT_DEG, day: std::array::from_fn(|i| day[i]), e_ref, fade, ground, colour, share: table };
        self.sun_cache = Some(b);
        b
    }

    /// Mean ground albedo under the camera for the atmosphere's multiple scattering (ADR
    /// 0016 decision 5): terrain's albedo pages over land, water 0.06 elsewhere, over a disc
    /// of radius `clamp(height above ground, 20 km, 3,000 km)`. Recomputed when the nadir
    /// moves a tenth of the radius or the radius changes by 10%. `None` without albedo pages.
    fn ground_albedo(&mut self, up: DVec3, height_m: f64) -> Option<[f32; 3]> {
        if !self.albedo_on {
            return None;
        }
        let a = self.terrain.albedo.as_ref()?;
        let r = height_m.clamp(20_000.0, 3_000_000.0);
        if let Some((u, r0, v)) = self.albedo_cache
            && (u - up).length() * 6.371e6 < 0.1 * r0
            && (r / r0 - 1.0).abs() < 0.1
        {
            return Some(v);
        }
        let (lat, lon) = stw_planet_shape::geodetic_from_normal(up);
        let (mut v, _) = a.regional_mean(lat, lon, r);
        if let Some(s) = &self.snow {
            // Snow over the snow-free composite: (1 - c) bg + c snow, c the mean visible
            // cover of the same disc (ignores the cover-background covariance).
            let (c, sa) = s.field.regional(lat.to_degrees(), lon.to_degrees(), r);
            v = std::array::from_fn(|k| (1.0 - c) * v[k] + c * sa[k]);
        }
        self.albedo_cache = Some((up, r, v));
        Some(v)
    }

    /// Height above the optically dominant deck, allowing thin cirrus overhead.
    pub fn cruise_height(&self, pos: DVec3) -> f64 {
        let Some(snapshot) = &self.cloud_columns else { return 6000. };
        stw_clouds::cloud_column(pos, snapshot).layers.into_iter()
            .filter(|l| l.cover > 0. && l.water_path_g_m2 > 0.)
            .max_by(|a, b| (a.cover * a.water_path_g_m2).total_cmp(&(b.cover * b.water_path_g_m2)))
            .map_or(6000., |l| l.top_m + 250.)
    }

    /// The orbital exposure at `pos` (`ev`, default [`ORBIT_EV100`]), on the day side only.
    pub fn meter_orbit(&mut self, ev: Option<f64>, pos: DVec3, distance_m: f64) {
        let sin_el = self.celestial.sun_dir_from(pos).dot(pos.normalize());
        self.exposure.meter_orbit(ev.unwrap_or(ORBIT_EV100), distance_m, visible_day(sin_el, distance_m));
    }

    /// Reject delayed meter samples from before a time jump.
    pub fn reset_light_history(&mut self) {
        self.meter_after = Some(self.frame);
        self.taa_reset = true;
    }

    /// Takes over what runs on from `old`, the engine this one replaces (season reload): the
    /// clouds stay where they drifted and the exposure stays adapted.
    pub fn carry_on(&mut self, old: &mut Engine) {
        std::mem::swap(&mut self.exposure, &mut old.exposure);
        self.weather = old.weather;
        self.cloud_time_s = old.cloud_time_s;
        self.grass_time_s = old.grass_time_s;
        self.wind_epoch = old.wind_epoch;
        self.wind_before = old.wind_before;
        // else the sky lights nothing until the first readback, one to three black-shadowed frames
        self.sky_sh = old.sky_sh;
        self.debug_levels = old.debug_levels;
        self.ref_spp = old.ref_spp;
        self.overlay_on.set(old.overlay_on.get());
    }

    /// Puts the data of another date into the running engine, between two frames (ADR 0200).
    pub fn swap_season(&mut self, new: SeasonSwap) {
        if let (Some(state), Some((snapshot, field))) = (&self.clouds, new.clouds) {
            state.lock().unwrap().set_field(field);
            self.cloud_columns = Some(snapshot);
        }
        if let (Some(snow), Some(field)) = (&mut self.snow, new.snow) {
            snow.set_field(field);
            self.albedo_cache = None;
        }
    }

    /// Everything that carries over from earlier frames back to its state at startup, so each
    /// still of a list (`--shots A,B`) is the image it would be on its own.
    pub fn restart_scene(&mut self) {
        self.reset_light_history();
        self.exposure.eye_active = false;
        self.sun_cache = None;
        self.albedo_cache = None;
        self.wind_epoch = None;
        self.wind_before = None;
        self.grass_time_s = 0.0;
        (self.cloud_time_s, self.weather) = self.scene_start;
        if let Some(f) = &mut self.forest {
            f.restart_map();
        }
        if let Some(s) = &self.snow {
            s.restart();
        }
    }

    /// Renders one frame for camera `cs` into `target` (view, width, height).
    /// `dt_s` is the simulated time since the previous frame (exposure adaptation).
    pub fn render(&mut self, gpu: &GpuContext, cs: &CameraState, dt_s: f64, hud: &TextGrid, target: (wgpu::TextureView, u32, u32)) -> Result<FrameInfo, String> {
        let t0 = Instant::now();
        let mut cam = to_core(cs, self.width, self.height);
        // TAA (ADR 0024): every layer draws with the camera turned by a sub-pixel Halton
        // offset; `app.taa` resolves it back to the unjittered frame.
        let vp_unjit = view_proj_rte_f64(&cam);
        if self.taa.is_some() || self.ref_spp > 0 {
            let (jx, jy) = if self.ref_spp > 0 { halton_jitter(self.frame % self.ref_spp + 1) } else { taa_jitter(self.frame) };
            let k = 1.0 / cam.px_per_rad();
            cam.rot = cam.rot * glam::DQuat::from_rotation_y(-jx * k) * glam::DQuat::from_rotation_x(-jy * k);
        }
        let mut info = FrameInfo::default();

        let frame = self.frame;

        // Sun from celestial at the camera; exposure from last frames' histogram.
        let (lat, lon, h) = ecef_to_geodetic(cam.pos);
        let up = normal_from_geodetic(lat, lon);
        let sun = self.celestial.sun_dir_from(cam.pos);
        let (az, el) = stw_celestial::az_el(lat, lon, cam.pos, self.celestial.sun.pos_ecef);
        info.sun_az_deg = az.to_degrees();
        info.sun_el_deg = el.to_degrees();
        // Below civil twilight the Moon can light the slopes while
        // residual sunlight still dominates the diffuse sky.
        let moon = self.celestial.moon_dir_from(cam.pos);
        // From 3 deg below the horizon on: the crests see it first, and the sunset table brings its
        // beam in from zero (at 0 deg it is already 3 to 14 times starlight).
        self.moon_key = self.moonlight && moon.dot(up) > (-3f64).to_radians().sin() && el.to_degrees() < -6. && h < 80_000.;
        let weight = twilight_weight(el.to_degrees());
        let twilight = (self.moon_key && weight > 0.).then(|| {
            (sun, self.celestial.sun_irradiance_toa.map(|x| f64::from(x) * weight))
        });
        let (sun, light_toa) = if self.moon_key {
            (moon, moon_irradiance_interim(&self.celestial, cam.pos).map(|x| x as f32))
        } else {
            (sun, self.celestial.sun_irradiance_toa)
        };
        info.moon_key = self.moon_key;
        info.height_m = h;
        info.ground_m = h - cs.d_raw_m;
        let tq = Instant::now();
        let hist = self.optics.poll_histogram(gpu)
            .filter(|(frame, _)| self.meter_after.is_none_or(|first| *frame >= first))
            .map(|(_, v)| v);
        // The atmosphere and pre-exposed HDR buffers need several frames to
        // settle after a jump between daylight and starlight.
        if let Some(first) = self.meter_after && hist.is_some() {
            self.exposure.eye_reset = true;
            if self.frame >= first + 8 {
                self.meter_after = None;
            }
        }
        self.exposure.binning = (24e6 / (f64::from(self.width) * f64::from(self.height))).max(1.0);
        let set = ((1.5 - el.to_degrees()) / 2.0).clamp(0.0, 1.0);
        self.exposure.glow = if h < 80_000.0 { set * set * (3.0 - 2.0 * set) } else { 0.0 };
        self.exposure.space = el.to_degrees() > -3.0 || h > 80_000.0;
        self.exposure.update(hist.as_deref(), dt_s * self.clock_rate.abs().max(1.));
        let pre = self.exposure.pre_exposure();
        info.pre_exposure = pre;
        info.ev100 = self.exposure.settings.ev100();

        // Sun and sky light at the ground under the camera: atmosphere's transmittance
        // (CPU twin of `sun_radiance`) and `atmosphere.sky_sh9` (read back, evaluated as
        // `sky_irradiance(up)`). Haze is off in terrain: `atmosphere.composite` applies
        // the aerial perspective to every geometry pixel.
        if let Some(sh) = self.sh9.poll(gpu) {
            self.sky_sh = Some(sh);
        }
        // Atmosphere on the nadir sphere (atmosphere-0006 integration note): the LUT pass
        // rebuilds only when the km-quantised radius changes; `up` is the same geodetic
        // normal, `ns.height_m` the height above the atmosphere's ground.
        let ns = nadir_sphere(cam.pos, self.params.ground_altitude_m as f64);
        self.frame_params = ns.apply(self.params);
        {
            let mut l = self.lut.lock().unwrap();
            l.params = self.frame_params;
            info.lut_recomputes = l.recomputes;
        }
        info.cpu_parts[0] = tq.elapsed().as_secs_f64() * 1e3;
        let beam = self.ground_irradiance(up, sun, light_toa);
        let (e_ref, fade, ground_beam) = (beam.e_ref, beam.fade, beam.ground);
        let e_sky_clear = self.sky_sh.map_or([0.0; 3], |sh| stw_atmosphere::sh9::irradiance(&sh, up.to_array()));
        // clouds-0016: the sky as it is, clouds included (clouds.sky's cloudy over clear ratio;
        // the sun term alone carries the cloud shadow). STW_NO_CLOUD_SKY: clear sky, for A/B.
        let event = self.storm.as_ref().and_then(|storm| storm.at(self.world_t).map(|q| (q, storm.domain)));
        let storm_weight = self.storm.as_ref().map_or(0., |s| s.weight(up));
        let mut column = self.cloud_columns.as_ref().map(|snapshot| stw_clouds::cloud_column(cam.pos, snapshot));
        let timed_deck = self.storm.as_ref().is_some_and(|s| s.modulate_clouds);
        let local = stw_weather::day::at(self.world_t, lat.to_degrees(), lon.to_degrees(), info.sun_el_deg, &self.weather_spec);
        let adjusting = self.weather.preset != 0 || self.weather.mix.is_some() || local.deck.is_some();
        let [forecast, coverage, snow, rain] = self.weather.advance(dt_s);
        let forecast = forecast * local.deck.unwrap_or(1.);
        let front = self.cloud_columns.as_ref().is_some_and(|s| s.id == "wasatch-east");
        let region = if front { stw_clouds::snapshot::front_weight(up) as f32 } else { 1. };
        // A prescribed storm has the same sky at every visit to an instant.
        let cloud_time = if local.deck.is_some() {
            stw_weather::day::storm_clock(self.world_t, lon.to_degrees())
        } else {
            self.cloud_time_s + dt_s * self.clock_rate.max(1.)
        };
        let rain_edge = if front && region > 0. && (rain > 0. || self.weather.wetness > 0.) {
            column.as_ref().map_or(1., |col| stw_clouds::density::front_rain_edge(cam.pos, col, cloud_time, &cloud_noise()))
        } else { 1. };
        // Drops at the eye come from the same cloud as the shaft around it.
        let shower = self.cloud_columns.as_ref().zip(self.clouds.as_ref()).filter(|_| local.deck.is_some() && local.rain > 0.).map_or(0., |(s, c)| {
            stw_weather::air::rain_mm_h(cam.pos, cloud_time, &local, s, &c.lock().unwrap().params, &cloud_noise())
        });
        // Snow falls at a third of the water rate of the same cloud's rain.
        let frozen = stw_weather::day::snow_share(self.world_t, lat.to_degrees(), h);
        let (rain, snow) = ((rain * region * rain_edge).max(shower * (1. - frozen)), (snow * region).max(shower * frozen / 3.));
        if let (Some(state), Some(col)) = (&self.clouds, &mut column)
            && (timed_deck || adjusting)
        {
            let base = if timed_deck { event.map_or(1., |(q, _)| 1. - storm_weight * q.solar_fraction) } else { 1. };
            let deck = forecast * base + coverage;
            let mut st = state.lock().unwrap();
            // A static density cache cannot follow changing coverage.
            st.settings.clip.enabled = false;
            st.params.deck_fraction = deck;
            let deck = 1. + (deck - 1.) * region;
            for layer in &mut col.layers {
                layer.cover *= f64::from(deck);
                layer.cover_lod0 *= f64::from(deck);
                layer.water_path_g_m2 *= f64::from(deck);
            }
        }
        let mut water_sky = None;
        let (sky_ratio, td) = if let Some((clouds, col)) = self.clouds.as_ref().zip(column.as_ref()).filter(|_| std::env::var_os("STW_NO_CLOUD_SKY").is_none()) {
            let st = clouds.lock().unwrap();
            if (self.lakes.is_some() || self.rivers.is_some()) && std::env::var_os("STW_CLEAR_WATER_SKY").is_none() {
                water_sky = st.sky_directions.as_deref().copied();
            }
            (st.sky_ratio.unwrap_or([1.0; 3]), below_eye_cloud(col, &st.params, h, info.ground_m, sun.dot(up)))
        } else { ([1.0; 3], 0.0) };
        let below = below_eye_sky(&self.frame_params, ns.height_m, ns.height_m - cs.d_raw_m, e_ref.map(|e| e * ground_beam));
        let e_sky: [f64; 3] = std::array::from_fn(|c| e_sky_clear[c] * sky_ratio[c] as f64 + below[c] + e_ref[c] * ground_beam * td + NIGHT_FLOOR);
        // The sliced shadow atlas spans several forecast hours during
        // accelerated forcing. Use the current column for the surface beam.
        let fade = if timed_deck {
            let transmission = self.clouds.as_ref().zip(column.as_ref()).map_or(1., |(state,col)| {
                crate::snowfall::sun_beam(col, &state.lock().unwrap().params, info.ground_m, sun.dot(up))
            });
            fade * f64::from(transmission)
        } else { fade };
        // Match the rain column extinction in the airborne pass. Cap the
        // slant path so a distant shower need not cover the whole valley.
        let fade = if rain > 0. {
            let path = (900. / sun.dot(up).max(0.15)).min(4000.);
            fade * (-0.000086 * f64::from(rain).powf(0.84) * path).exp()
        } else { fade };
        // The shade is 8 bits a channel, and the low sun it is normalised by has almost no blue: blue
        // sky light then took the range and left red 1 to 3 codes. Once the ground has lost the Sun,
        // normalise by the sky; the colour by height below puts the crests' beam back.
        let e_norm: [f64; 3] = std::array::from_fn(|c| if fade <= 0.0 { e_sky[c] } else if ground_beam <= 0.0 { e_ref[c].max(0.5 * e_sky[c]) } else { e_ref[c] });
        let light = Lighting::new(e_norm, fade, e_sky);
        // What is left of it at the ground under the camera (weather included).
        let ground_fade = if beam.fade > 0.0 { fade * ground_beam / beam.fade } else { 0.0 };
        info.e_sun_g = e_ref[1] * ground_fade;
        info.e_sky_g = e_sky[1];
        // Auto white balance (next frame's camera): gains that make the global horizontal
        // light (sun on a level card plus sky irradiance) neutral, green kept at 1.
        // `e_sky` carries the neutral night floor, which keeps the gains from following the
        // last traces of twilight to red x2.4 and blue x0.25 at night (the orange-red Milky
        // Way, time-slider-0003).
        let mu = sun.dot(up).max(0.0) * ground_fade;
        let g: [f64; 3] = std::array::from_fn(|c| e_ref[c] * mu + e_sky[c]);
        if g.iter().all(|&x| x > 0.0) {
            let full = awb_gains(g);
            // Auto white balance on a camera keeps part of the light's colour: the rest of the
            // way from its daylight setting to neutral is not taken (`--wb-keep`).
            let keep = self.exposure.wb_keep;
            self.exposure.white_balance = std::array::from_fn(|c| WB_DAYLIGHT[c].powf(keep) * full[c].powf(1.0 - keep));
        }
        info.white_balance = self.exposure.white_balance;
        // Incident-light reading for the next frame's exposure. The frame's own average takes
        // over through twilight (the sky is then the subject) and from 20 to 80 km up.
        let lux = stw_camera_optics::photometry::luminance;
        let ramp = |x: f64, a: f64, b: f64| { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
        let share = ramp(el.to_degrees(), -4.0, 2.0) * ramp(h, 80_000.0, 20_000.0);
        // Under broken cloud the scene gets the beam on part of its area only: meter that mean,
        // which does not jump when a cloud passes over the camera. A timed deck is in `ground_fade` already.
        let lit = if timed_deck { 1.0 } else { self.clouds.as_ref().zip(column.as_ref()).map_or(1.0, |(state, col)| {
            f64::from(crate::snowfall::sun_beam(col, &state.lock().unwrap().params, h, sun.dot(up)))
        }) };
        self.exposure.light = (incident_luminance(lux(e_ref) * ground_fade * lit, lux(e_sky)).max(1e-6), share);
        let look = Look {
            sun,
            sun_intensity: light.sun_intensity,
            sky: light.sky,
            ambient: 1.0,
            haze_sigma0: 0.0,
            haze_scale_h: 8_000.0,
            clear: [0.0; 3],
            debug_levels: self.debug_levels,
        };
        // Terrain: feedback from earlier frames (pages, slots, generation jobs) and this
        // frame's camera records; selection runs on the GPU inside the graph.
        let tp = Instant::now();
        let local_snow = self.snow.as_ref().map(|s| s.field.sample(lat.to_degrees(), lon.to_degrees()));
        let base_depth_m = local_snow.as_ref().map_or(0.0, |s| s.depth_m);
        let mut snow_depth_m = base_depth_m;
        let mut plant_snow = crate::plant_snow::state(local_snow, self.world_t);
        let mut damp = 0.;
        if let Some((q, _)) = event {
            snow_depth_m += storm_weight * (q.shade[0] + q.sunny[0]) * 0.5;
            damp = storm_weight * (q.shade[3] + q.sunny[3]) * 0.5;
            plant_snow[0] += storm_weight * q.plants[0] * (1. - plant_snow[0]);
            plant_snow[3] += storm_weight * (q.plants[3] - plant_snow[3]);
        }
        // A front can blow ahead of the precipitation footprint. Match the
        // event's integrated transport even when the viewer crosses its edge.
        let load_spec = self.snow.as_ref().and_then(|_| std::env::var("STW_PLANT_SNOW").ok());
        let wind = self.wind_override.unwrap_or_else(|| {
            if let Some((q, _)) = event {
                [q.plants[1], q.plants[2]]
            } else if let Some(s) = &self.snowfall {
                [s.standalone.wind_east_ms, s.standalone.wind_north_ms]
            } else if load_spec.is_some() {
                [plant_snow[1], plant_snow[2]]
            } else {
                [3.2, -2.6] // afternoon valley breeze from the northwest (the lake), about 4 m/s
            }
        });
        plant_snow[1..3].copy_from_slice(&wind);
        // The launcher selects its UTC after constructing the engine.
        let (epoch, initial_up) = *self.wind_epoch.get_or_insert((self.world_t, up));
        let wind_time_s = self.world_t - epoch;
        // Project the signed integral in a fixed frame. Using the current
        // camera basis would jump at every anchor change after a long walk.
        let (travel_m, wind_up) = if self.wind_override.is_none()
            && let Some((q, domain)) = event
        {
            let start = self.storm.as_ref().and_then(|s| s.at(epoch));
            let travel = q.travel_m - start.map_or(0., |a| a.travel_m);
            (travel, glam::Vec4::from_array(domain).truncate().as_dvec3().normalize())
        } else if self.wind_override.is_none() && self.snowfall.is_none() && load_spec.as_deref() == Some("cycle") {
            let delta = crate::plant_snow::cycle_offset(epoch, self.world_t);
            (delta[0].hypot(delta[1]), initial_up)
        } else {
            (wind_time_s * f64::from(wind[0].hypot(wind[1])), initial_up)
        };
        let wind_east = DVec3::Z.cross(wind_up).try_normalize().unwrap_or(DVec3::Y);
        let shelter = if cs.d_raw_m < 250. && (self.grass.is_some() || self.shrubs.is_some() || self.snowfall.is_some()) {
            self.wind_heights.field(up, wind, |a, b| self.terrain.height_at(a, b, 21).0)
        } else {
            stw_wind::OPEN
        };
        let wind_field = {
            // Displacement since the clock's zero, not since this run began: the same second
            // always shows the same gust.
            let travel_m = match event {
                Some((q, _)) if self.wind_override.is_none() => q.wind_offset_m,
                _ if self.wind_override.is_none() && self.snowfall.is_none() && load_spec.as_deref() == Some("cycle") => crate::plant_snow::cycle_offset(0., self.world_t),
                _ => wind.map(|v| f64::from(v) * self.world_t),
            };
            let now = stw_wind::Instant { time_s: self.world_t, travel_m };
            let exposure = if cs.d_raw_m < 3_000. { self.wind_ridges.exposure(up, |a, b| self.terrain.height_at(a, b, 21).0) } else { stw_wind::OPEN };
            stw_wind::field_rows(cam.pos, up, wind, &exposure, now, self.wind_before.replace(now).unwrap_or(now))
        };
        if let Some(s) = &mut self.snow {
            let facing = cs.orientation * -DVec3::Z;
            self.tg.bed = s.prepare_bed(cam.pos, up, facing, self.walk_contact, cs.d_raw_m, snow_depth_m, event.map(|e| e.0));
        }
        info.terrain = self.tg.prepare_gpu(gpu, &self.graph, &self.terrain, &cam, &look, self.budget, &self.sel_params);
        info.terrain_cpu_ms = tp.elapsed().as_secs_f64() * 1e3;
        self.stats.terrain_cpu_ms.push(info.terrain_cpu_ms);
        if let Some(c) = info.terrain.counters.last() {
            self.sel = c.clone();
        }
        info.sel = self.sel.clone();

        // Sun visibility: horizon pages around the camera, then `lighting.sun`'s inputs
        // (key body refracted, Moon at night; no casters, no cloud map yet).
        if self.near_terrain && !self.near_pool_set {
            // near-terrain march (lighting-gi-0010) reads the generator's data page pool
            let h = self.horizon.borrow();
            let (pages, dir, table, mask) = h.hz.pool();
            self.lighting.set_height_pool(lighting_gi::sun::HeightPool { pages: pages.clone(), dir: dir.clone(), table: table.clone(), mask });
            self.near_pool_set = true;
        }
        // The body that lights the frame also casts the shadows (the Moon only once it is the key).
        let key = body_view(&self.celestial, cam.pos, if self.moon_key { KeyBodyKind::Moon } else { KeyBodyKind::Sun });
        self.lighting.set_sunset(lighting_gi::sun::Sunset {
            info: [glue::SUN_H_STEP_M as f32, ns.height_m as f32, cam.pos.length() as f32, (el < SUN_LIFT_DEG || self.moon_key) as u32 as f32],
            centre: cam.pos.as_vec3().extend(0.0).to_array(),
            share: beam.share,
        });
        let near_view = crate::horizon::NearView {
            inv_view_proj: view_proj_rte_f64(&cam).inverse(),
            px_angle: cam.fov_y / self.height as f64,
            sun: key.dir,
        };
        let th = Instant::now();
        let descs = self.horizon.borrow_mut().update(gpu, &self.terrain.store, cam.pos, cs.d_raw_m, self.near_terrain.then_some(&near_view));
        info.cpu_parts[1] = th.elapsed().as_secs_f64() * 1e3;
        info.horizon = self.horizon.borrow().stats;
        let vp = view_proj_rte_f64(&cam);
        if let Some(blocks) = &mut self.blocks {
            let wakes = blocks.update(gpu, vp.as_mat4(), cam.pos, &look, near_view.px_angle);
            if let (Some(w), Some(r)) = (wakes, &self.rivers) {
                r.set_obstacles(gpu, blocks.obstacles(), &w);
            }
        }
        if let Some(t) = &self.talus {
            t.set_frame(gpu, &stw_terrain_micro::TalusFrameInput {
                camera: cam.pos,
                view_proj: vp,
                px_angle: near_view.px_angle,
                height_m: cs.d_raw_m.max(0.0),
                sun_dir: look.sun,
                sun_intensity: look.sun_intensity,
                sky: [look.sky[0], look.sky[1], look.sky[2], look.ambient],
            });
        }
        self.last_view = (cam.pos, vp, key.dir);
        self.lighting.write_sun(
            gpu,
            &SunFrame {
                camera: cam.pos,
                view_proj: vp.as_mat4(),
                sun_dir: key.dir,
                angular_radius: key.angular_radius,
                height_above_ground: cs.d_raw_m.max(0.0),
                caster_count: 0,
                horizon_pages: &descs,
                // ADR 0037: the published cloud sun-transmittance map's placement (`STW_NO_CLOUD_SHADOW` for A/B).
                cloud: self.clouds.as_ref().zip(column.as_ref()).filter(|_| !timed_deck && std::env::var_os("STW_NO_CLOUD_SHADOW").is_none()).and_then(|(clouds, col)| {
                    let st = clouds.lock().unwrap();
                    let map = st.sun_map?;
                    let mut depth = 0.0;
                    let mut weight = 0.0;
                    for l in &col.layers {
                        let opacity = l.cover * (1.0 - (-stw_clouds::density::layer_tau(l, col.land, &st.params)).exp());
                        depth += opacity * 0.5 * (l.top_m + l.base_m);
                        weight += opacity;
                    }
                    let plane = cam.pos + up * (depth / weight.max(1e-6) - h);
                    Some(project_cloud_map(map, up, sun, plane))
                }),
                frame_index: frame as u32,
                debug: self.sun_vis_debug.unwrap_or(SunDebugTerm::Combined),
            },
        );

        // Material-resolve placeholder: terrain shade back to radiance x pre_exposure,
        // direct sun times `light.sun_vis`.
        let k = light.scale.map(|x| (x * pre) as f32);
        let v4 = |v: DVec3| [v.x as f32, v.y as f32, v.z as f32, 0.0];
        let sw: [f32; 3] = std::array::from_fn(|c| light.sun_intensity * TERRAIN_SUN_TINT[c] as f32);
        // Preserve the horizontal match to Lighting::new. Only the
        // atmospheric SH component has a known directional distribution.
        let directional = if std::env::var_os("STW_SLOPE_SKY").is_some() {
            1.
        } else {
            // Fade in directional sky before twilight. Keep the horizontal
            // irradiance unchanged as the local sky lobe takes over.
            let x = ((3. - el.to_degrees()) / 6.).clamp(0., 1.);
            x * x * (3. - 2. * x)
        };
        let mut sky_rest = [0.0; 4];
        let mut sky_lobe = [[0.0; 4]; 9];
        if directional > 0. && let Some(sh) = self.sky_sh {
            for c in 0..3 {
                let gain = light.sky[c] as f64 / e_sky[c].max(1e-12);
                sky_rest[c] = (gain * (e_sky[c] - directional * e_sky_clear[c] * sky_ratio[c] as f64)) as f32;
                for i in 0..9 {
                    sky_lobe[i][c] = (gain * directional * stw_atmosphere::sh9::BAND_FACTOR[i]) as f32 * sh[i][c] * sky_ratio[c];
                }
            }
            sky_rest[3] = 1.0;
        }
        let mut rp = glue::ResolveParams {
            roots: [[0.0; 4]; 16],
            woodland: stw_grass::Woodland::default(),
            duff: (cam.pos - cam.pos.as_vec3().floor().as_dvec3()).as_vec3().extend(self.forest_floor as u32 as f32).to_array(),
            shower: [(self.weather.wet_ground(dt_s, rain) * region * rain_edge).max(local.wet * (1. - frozen)), rain / RAIN_MM_H, self.world_t.rem_euclid(4096.) as f32,
                self.field_soil as u32 as f32],
            alpine: if self.alpine_on { self.alpine.frame(gpu, cam.pos, day_of_year(self.utc.0, self.utc.1, self.utc.2)) } else { Default::default() },
            runoff: [0.; 4], runoff_e: [0.; 4], runoff_n: [0.; 4], rain: [0.; 4],
            sky_lobe,
            sky_rest,
            scale: [k[0], k[1], k[2], if self.sky_vis_debug { 3.0 } else if self.sun_vis_debug.is_some() { 2.0 } else { self.sun_vis as u32 as f32 }],
            inv_view_proj: vp.inverse().as_mat4().to_cols_array_2d(),
            sun: sun.as_vec3().extend(std::env::var_os("STW_MINERAL_BRDF").is_some() as u32 as f32).to_array(),
            sun_w: [sw[0], sw[1], sw[2], 0.0],
            sky_w: [light.sky[0], light.sky[1], light.sky[2], self.talus.is_some() as u32 as f32],
            camera: { let mut c = v4(cam.pos); c[3] = stw_geology::ribs_bare() as u32 as f32; c },
            // UTM 12N anchors (442000,4495000) at Blanche and (435000,4501000) at Olympus.
            substrate: (cam.pos - if self.substrate < 0.0 {
                DVec3::new(-1792705.4163, -4508175.0420, 4130999.5820)
            } else {
                DVec3::new(-1797713.8678, -4501689.5935, 4135255.9664)
            }).as_vec3().extend(self.substrate).to_array(),
            micro: [(self.micro.is_some() as u32 + self.coarse_talus as u32) as f32, self.materials.is_some() as u32 as f32, self.sky_vis as u32 as f32, self.sky_bounce as u32 as f32],
            snow: [self.snow.is_some() as u32 as f32, snow_depth_m, damp, snow_depth_m - base_depth_m],
            trees: [self.trees.is_some() as u32 as f32, self.grass.is_some() as u32 as f32, self.forest.is_some() as u32 as f32, self.shrubs.is_some() as u32 as f32],
            rock: [self.geology.is_some() as u32 as f32, self.rock_debug as f32, self.geology.as_ref().is_some_and(|g| g.flat) as u32 as f32, self.rock_lift],
            rock_rgb: self.geology.as_ref().map(|g| g.end_members).unwrap_or([[0.0; 4]; 9]),
            sun_h_info: [glue::SUN_H_STEP_M as f32, ns.height_m as f32, self.sun_height as u32 as f32, cam.pos.length() as f32],
            // Restore existing material in grass gaps anywhere. The additional
            // mineral grain currently needs a bounded local coordinate frame.
            block_local: if self.ground_grain {
                self.blocks.as_ref().map_or([0.0, 0.0, 0.0, 1.0], |b| (cam.pos - b.origin).as_vec3().extend(2.0).to_array())
            } else {
                [0.0; 4]
            },
            block_sun: match (&self.blocks, &self.talus) {
                (Some(b), _) => b.projection(cam.pos, sun).to_cols_array_2d(),
                (_, Some(t)) => t.sun_projection(cam.pos, sun, cs.d_raw_m.max(0.0)).as_mat4().to_cols_array_2d(),
                _ => [[0.0; 4]; 4],
            },
            tree_sun: self.trees.as_ref().map_or([[0.0; 4]; 4], |t| t.sun_projection(cam.pos, sun).as_mat4().to_cols_array_2d()),
            tree_far: [[0.0; 4]; 4],
            tree_near: [[0.0; 4]; 4],
            sun_h: beam.colour.map(|k| std::array::from_fn(|c| if c < 3 { k[c] * (e_ref[c] / e_norm[c].max(1e-12)) as f32 } else { k[c] })),
        };
        if let Some(m) = &self.micro {
            m.set_frame(gpu, &cam, sun, &FrameOpts::default());
        }
        let tt = Instant::now();
        let velocity = wind_east * f64::from(wind[0]) + wind_up.cross(wind_east) * f64::from(wind[1]);
        if let Some(t) = &self.trees {
            let frame = TreeFrameInput {
                camera_ecef: cam.pos,
                view_proj: vp,
                px_angle: cam.fov_y / self.height as f64,
                sun_dir: sun,
                sun_w: sw,
                sky_w: light.sky,
                leaf_off: {
                    let day = day_of_year(self.utc.0, self.utc.1, self.utc.2);
                    stw_trees_broadleaf::pass::leaf_off(day) && !stw_ecology::phenology::AUTUMN.contains(&day)
                },
                doy: day_of_year(self.utc.0, self.utc.1, self.utc.2) as f32,
                plant_snow,
                wind_field,
                snow_depth_m,
            };
            t.set_frame(gpu, &frame);
            if let Some(s) = &self.shoots {
                s.set_frame(gpu, &frame, t);
            }
            if let Some(d) = &mut self.deadwood {
                d.set_frame(gpu, t, &frame);
            }
            rp.roots = t.root_contacts();
            rp.tree_far = t.far_projection(cam.pos).as_mat4().to_cols_array_2d();
            rp.tree_near = t.near_projection(cam.pos, &vp, sun).as_mat4().to_cols_array_2d();
            if self.forest_floor && let Some(floor) = &mut self.floor {
                rp.woodland = floor.update(cam.pos);
            }
        }
        if let Some(n) = self.near_shrubs.as_ref() {
            n.set_frame(gpu, &stw_shrubs::near::NearInput {
                camera_ecef: cam.pos,
                view_proj: vp,
                px_angle: cam.fov_y / self.height as f64,
                sun_dir: sun,
                sun_w: sw,
                sky_w: light.sky,
                sun_proj: self.trees.as_ref().filter(|_| stw_trees_broadleaf::pass::tree_shadows()).map(|t| t.sun_projection(cam.pos, sun)),
                leaf_off: stw_trees_broadleaf::pass::leaf_off(day_of_year(self.utc.0, self.utc.1, self.utc.2)),
                snow: [snow_depth_m, plant_snow[0], plant_snow[3]],
                sun_fine: self.trees.as_ref().map_or(glam::DMat4::ZERO, |t| t.near_projection(cam.pos, &vp, sun)),
                wind_field,
                doy: day_of_year(self.utc.0, self.utc.1, self.utc.2) as f32,
            });
        }
        if let Some(snowfall) = &mut self.snowfall {
            let mut weather = match event {
                Some((q, _)) => crate::snowfall::Weather {
                    rate_mm_h: q.rate_mm_h * storm_weight,
                    rain_mm_h: q.rain_mm_h * storm_weight,
                    travel_m: None,
                    temp_c: q.temp_c,
                    wind_east_ms: q.plants[1],
                    wind_north_ms: q.plants[2],
                    time_s: self.world_t,
                },
                None => crate::snowfall::Weather { time_s: self.world_t, ..snowfall.standalone },
            };
            weather.wind_east_ms = wind[0];
            weather.wind_north_ms = wind[1];
            weather.travel_m = Some(travel_m as f32);
            if adjusting {
                weather.rate_mm_h = forecast * weather.rate_mm_h + snow;
                weather.rain_mm_h = forecast * weather.rain_mm_h + rain;
                weather.temp_c += (5. - weather.temp_c) * rain / RAIN_MM_H + (-5. - weather.temp_c) * snow / 0.55;
            }
            if front && let Some(col) = &column {
                let shelf = &col.layers[1];
                let exposure = below_shelf(h, shelf.base_m, shelf.top_m);
                weather.rain_mm_h *= exposure;
                weather.rate_mm_h *= exposure;
            }
            // Airborne crystals see the cloudy sky plus only the beam
            // surviving the layers above the camera, not the clear Sun.
            let beam = if timed_deck { 1.0 } else { self.clouds.as_ref().zip(column.as_ref()).map_or(1.0, |(clouds, col)| {
                let st = clouds.lock().unwrap();
                let incident = if front {
                    stw_clouds::snapshot::front_sun_column(*col, up, h, sun, cloud_time)
                } else {
                    *col
                };
                crate::snowfall::sun_beam(&incident, &st.params, h, sun.dot(up))
            }) };
            // Approximate the depth of falling precipitation below the first
            // active cloud. Within the cloud, keep a short local scattering path.
            let depth = column.as_ref().and_then(|col| col.layers.iter()
                .filter(|l| l.cover > 0.05 && l.top_m > h)
                .map(|l| (l.base_m - h).max(150.) as f32)
                .reduce(f32::min)).unwrap_or(900.);
            let direct = std::array::from_fn(|i| k[i] * sw[i] * 0.32 * beam);
            let scatter = std::array::from_fn(|i| k[i] * light.sky[i] + direct[i]);
            let sources = crate::snowfall::Sources {
                shelter: &shelter,
                soil: self.field_soil && snow_depth_m <= 0.,
                wetness: rp.shower[0].max(damp),
                depth,
                front,
                terrain: &self.terrain,
                lakes: self.lakes.as_ref().map(|l| l.region.as_ref()),
                month: self.utc.1,
                roots: &rp.roots,
                pack: event.map_or([snow_depth_m, 0., 0., 0.], |(q, _)| {
                    std::array::from_fn(|i| (q.sunny[i] + q.shade[i]) * 0.5 * storm_weight)
                }),
                canopy: plant_snow[0],
                bed: self.tg.bed,
            };
            snowfall.set_frame(gpu, weather, &cam, vp_unjit, up, scatter, sun, direct, sources);
        }
        let inflow = self.runoff.as_mut().and_then(|r| r.update(gpu, cam.pos, self.world_t, &mut rp));
        gpu.queue.write_buffer(&self.resolve_params, 0, bytemuck::bytes_of(&rp));
        if let Some(s) = &self.season {
            s.set_frame(gpu, &stw_ecology::season::SeasonFrameInput {
                camera_ecef: cam.pos,
                inv_view_proj: vp.inverse().as_mat4(),
                px_angle: cam.fov_y / self.height as f64,
                sun_dir: sun,
                sun_w: sw,
                sky_w: light.sky,
                doy: day_of_year(self.utc.0, self.utc.1, self.utc.2),
            });
        }
        // Off by default: it takes 38% of the light off the ground of the owner meadow (display linear,
        // 2026-12-24), probably because thin blade edges stand in depth as walls. Under repair in lighting-gi.
        // STW_LOCAL_LIGHT turns it on: 0 off, else the strength of the bounce, reach (per m), plant and ground thickness (m), steps.
        let mut lu = stw_lighting_gi::local::LocalUniform::new(self.width, self.height, frame as u32);
        static KNOB: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
        let knob = KNOB.get_or_init(|| std::env::var("STW_LOCAL_LIGHT").map_or(Vec::new(), |v| v.split(',').map(|x| x.parse().expect("STW_LOCAL_LIGHT")).collect()));
        let on = knob.first().is_some_and(|&x| x != 0.0) && rp.scale[3] < 1.5;
        for (i, x) in knob.iter().enumerate() {
            match i {
                0 => lu.thick[3] = *x,
                1 => lu.radius[0] = *x,
                2 => lu.thick[1] = *x,
                3 => lu.thick[0] = *x,
                _ => lu.size[3] = *x as u32,
            }
        }
        lu.inv_view_proj = rp.inv_view_proj;
        lu.sky = [k[0] * light.sky[0], k[1] * light.sky[1], k[2] * light.sky[2], on as u32 as f32];
        lu.camera = [rp.camera[0], rp.camera[1], rp.camera[2], (2.0 * (cam.fov_y * 0.5).tan() / self.height as f64) as f32];
        gpu.queue.write_buffer(&self.local_params, 0, bytemuck::bytes_of(&lu));
        if let Some(s) = &mut self.forest {
            s.set_frame(
                gpu,
                &stw_trees_conifer_stand::StandFrameInput {
                    camera_ecef: cam.pos,
                    inv_view_proj: vp.inverse().as_mat4(),
                    px_angle: cam.fov_y / self.height as f64,
                    sun_dir: sun,
                    sun_w: sw,
                    sky_w: light.sky,
                    sun_vis: self.sun_vis,
                    sky_vis: self.sky_vis,
                    sky_bounce: self.sky_bounce,
                    plant_snow: (event.is_some() || load_spec.is_some()).then_some(plant_snow),
                    wind_field,
                    leaf_off: {
                        let day = day_of_year(self.utc.0, self.utc.1, self.utc.2);
                        stw_trees_broadleaf::pass::leaf_off(day) && !stw_ecology::phenology::AUTUMN.contains(&day)
                    },
                    doy: day_of_year(self.utc.0, self.utc.1, self.utc.2) as f32,
                },
            );
        }
        if let Some(s) = &mut self.shrubs {
            s.set_frame(
                gpu,
                &stw_shrubs::ShrubFrameInput {
                    doy: day_of_year(self.utc.0, self.utc.1, self.utc.2) as f32,
                    plant_snow, snow_depth_m,
                    near_leaves: self.near_shrubs.is_some(),
                    leaf_off: stw_trees_broadleaf::pass::leaf_off(day_of_year(self.utc.0, self.utc.1, self.utc.2)),
                    grass_cured: stw_shrubs::grass_cured(day_of_year(self.utc.0, self.utc.1, self.utc.2)),
                    wind_field,
                    shelter,
                    camera_ecef: cam.pos,
                    inv_view_proj: vp.inverse().as_mat4(),
                    px_angle: cam.fov_y / self.height as f64,
                    sun_dir: sun,
                    sun_w: sw,
                    sky_w: light.sky,
                    sun_vis: self.sun_vis,
                    sky_vis: self.sky_vis,
                    sky_bounce: self.sky_bounce,
                },
            );
        }
        info.cpu_parts[2] = tt.elapsed().as_secs_f64() * 1e3;
        let tm = Instant::now();
        if let Some(m) = &self.materials {
            info.pvt = m.set_frame(gpu, &cam, sun, self.materials_lod.take());
        }
        if let Some(g) = &self.geology {
            let sw: [f32; 3] = std::array::from_fn(|c| light.sun_intensity * TERRAIN_SUN_TINT[c] as f32);
            g.set_frame(gpu, &cam, [sun.x as f32, sun.y as f32, sun.z as f32], sw, light.sky);
        }
        info.cpu_parts[4] = tm.elapsed().as_secs_f64() * 1e3;
        let tg = Instant::now();
        if let Some(g) = &self.grass {
            self.grass_time_s += dt_s;
            let tg = std::time::Instant::now();
            let foot = self.walk_contact.then_some(cam.pos - up * cs.d_raw_m);
            // Once the floor loses the Sun, drop the crests' beam here: the resolve takes it back
            // out by one luminance share, which left leaves lit through red.
            let sw = sw.map(|x| x * (ground_beam * 20.0).min(1.0) as f32);
            g.set_frame(gpu, &stw_grass::GrassFrame { foot, cam: &cam, sun, sun_w: sw, sky_w: light.sky, time_s: self.grass_time_s,
                wind_field, shelter,
                cured: stw_ecology::phenology::grass_cured(day_of_year(self.utc.0, self.utc.1, self.utc.2)),
                snow_depth_m, plant_snow, bed: self.tg.bed, roots: rp.roots, woodland: rp.woodland });
            info.grass_cpu_ms = tg.elapsed().as_secs_f64() * 1e3;
        }
        if let Some(f) = &self.flowers {
            f.set_frame(gpu, &stw_flowers::FlowerFrame { cam: &cam, sun, sun_w: [sw[0], sw[1], sw[2]], sky_w: light.sky,
                day_of_year: day_of_year(self.utc.0, self.utc.1, self.utc.2), wind_field, snow_depth_m });
        }
        if let Some(m) = &self.micro_plant {
            m.set_frame(gpu, &stw_micro_plant::MicroFrame { cam: &cam, sun, sun_w: [sw[0], sw[1], sw[2]], sky_w: light.sky });
        }
        // After grass: the snow pass reads this frame's grass.emergent placement.
        if let Some(s) = &self.snow {
            s.set_frame(
                gpu,
                &SnowFrameInput {
                    event,
                    camera_ecef: cam.pos,
                    inv_view_proj: vp.inverse().as_mat4(),
                    px_angle: cam.fov_y / self.height as f64,
                    sun_dir: sun,
                    sun_w: sw,
                    sky_w: light.sky,
                    detail: true,
                    emergent: self.grass.as_ref().and_then(|g| g.emergent_frame()).map(|e| stw_snow_ice::Emergent { key: e.key, anchor_rel: e.anchor_rel, basis_e: e.basis_e, basis_n: e.basis_n }),
                },
            );
        }

        // Water takes the ground's own sun: colour, height, sunset and rain.
        // w: the share of the beam the sunset leaves at that height, for land seen in lakes (sun_vis holds it elsewhere).
        let sun_e = std::array::from_fn(|i| std::array::from_fn(|c| if c == 3 { beam.share[i / 4][i % 4] } else if self.sun_height { (e_norm[c] * fade) as f32 * rp.sun_h[i][c] } else { (e_ref[c] * fade) as f32 }));
        if let Some(l) = &self.lakes {
            l.set_frame(
                gpu,
                &stw_water_lakes::pass::LakeFrameInput {
                    water_sky,
                    sky_ratio: if water_sky.is_some() { sky_ratio } else { [1.; 3] },
                    sun_e,
                    sun_h: rp.sun_h_info,
                    inflow,
                    entrances: &self.entrances,
                    rain: rp.rain,
                    rain_origin: rp.runoff,
                    camera_ecef: cam.pos,
                    view_proj: vp,
                    px_angle: cam.fov_y / self.height as f64,
                    sun_dir: sun,
                    sun_vis: self.sun_vis,
                    pre_exposure: pre,
                    month: self.utc.1,
                    time_s: self.world_t,
                    utc_hour: self.utc.3 as f64 + self.utc.4 as f64 / 60.0 + self.utc.5 / 3600.0,
                    wind_field,
                    snow: self.snow.as_ref().map_or(0.0, |s| s.field.regional(lat.to_degrees(), lon.to_degrees(), 3000.0).0),
                },
            );
        }

        if let Some(x) = &self.wetland {
            x.set_frame(
                gpu,
                &stw_wetland::WetlandFrame {
                    tree_sun: rp.tree_sun,
                    tree_near: rp.tree_near,
                    camera_ecef: cam.pos,
                    view_proj: vp,
                    px_angle: cam.fov_y / self.height as f64,
                    sun_dir: sun,
                    sun_vis: self.sun_vis,
                    pre_exposure: pre,
                    time_s: self.world_t,
                    wind: velocity,
                    lake: self.lakes.as_ref().and_then(|l| {
                        let b = l.region.bodies.iter().find(|b| b.name.starts_with("Great Salt Lake"))?;
                        let (lat, lon, _) = ecef_to_geodetic(cam.pos);
                        let (lat, lon) = (lat.to_degrees(), lon.to_degrees());
                        let at = |e: f64, n: f64| b.surface_h(lat + n / 111.05, lon + e / (111.32 * lat.to_radians().cos()), self.utc.1);
                        Some([at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0)])
                    }),
                },
            );
        }
        if let Some(r) = &self.rivers {
            r.set_frame(
                gpu,
                &stw_water_rivers::pass::RiverFrameInput {
                    air_velocity: velocity,
                    water_sky,
                    sky_ratio: if water_sky.is_some() { sky_ratio } else { [1.; 3] },
                    sun_e,
                    sun_h: rp.sun_h_info,
                    inlet: self.runoff.as_ref().and_then(|r| r.stream_inlet(rp.runoff[3])),
                    camera_ecef: cam.pos,
                    view_proj: vp,
                    px_angle: cam.fov_y / self.height as f64,
                    sun_dir: sun,
                    sun_vis: self.sun_vis,
                    pre_exposure: pre,
                    time_s: self.world_t,
                },
            );
        }

        info.cpu_parts[3] = tg.elapsed().as_secs_f64() * 1e3;
        // Atmosphere sky input.
        let ts = Instant::now();
        let mut ground_albedo = self.ground_albedo(up, cs.d_raw_m);
        if let (Some(albedo), Some((q, domain))) = (&mut ground_albedo, event) {
            // The cache contains only measured background. Limit storm
            // bounce to the fraction of the lighting disc it can occupy.
            let radius = cs.d_raw_m.clamp(20_000., 3_000_000.) as f32;
            let area = (6_371_000. / (domain[3] * radius)).min(1.).powi(2);
            let cover = 1. - (-(q.shade[0] + q.sunny[0]) / 0.056).exp();
            for (v, white) in albedo.iter_mut().zip(stw_snow_ice::ALBEDO_FRESH) {
                *v += (white - *v) * (cover * storm_weight * area * 0.68);
            }
        }
        {
            let mut st = self.sky.lock().unwrap();
            st.frame.view_proj = view_proj_rte_f64(&cam);
            st.frame.up = ns.up;
            st.frame.height_m = ns.height_m.max(1.0);
            st.frame.sun_dir = sun;
            st.frame.twilight = twilight;
            st.frame.solar_irradiance = light_toa.map(|x| x as f64);
            st.frame.pre_exposure = pre;
            if let Some(a) = ground_albedo {
                st.frame.ground_albedo = a;
            }
            info.ground_albedo = st.frame.ground_albedo;
            st.frame.width = self.width;
            st.frame.height = self.height;
        }

        // Celestial sky: same camera-relative view-projection as the atmosphere. The
        // SkyState is the one the sun direction comes from (recomputed when the UTC
        // changes; the app's clock does not run during a dive).
        {
            let mut st = self.celestial_pass.lock().unwrap();
            let exposure_s = if self.exposure.eye_active { 0.06 } else { self.exposure.settings.shutter_s };
            st.frame = CelestialFrame {
                integration_s: Some(exposure_s.max(dt_s * self.clock_rate.abs())),
                sky: Some(self.celestial),
                camera_ecef: cam.pos,
                view_proj: view_proj_rte_f64(&cam),
                pre_exposure: pre,
                width: self.width,
                height: self.height,
            };
            info.celestial = st.drawn;
        }

        // Clouds (clouds-0006, `--clouds`): history reset on the first frame and on jumps
        // (more than 50 km in one frame: path wrap, fly toggle at a different place).
        if let Some(c) = &self.clouds {
            // ADR 0039: with the world clock running faster than real time the clouds drift
            // at the clock's rate; paused or real time they keep drifting in real time.
            self.cloud_time_s = cloud_time;
            let reset = self.taa_reset || self.cloud_last_pos.is_none_or(|p| (p - cam.pos).length() > 50_000.0);
            self.cloud_last_pos = Some(cam.pos);
            let mut st = c.lock().unwrap();
            st.frame = CloudFrameInput {
                camera_ecef: cam.pos,
                view_proj: view_proj_rte_f64(&cam),
                fov_y_rad: cam.fov_y,
                width: self.width,
                height: self.height,
                pre_exposure: pre,
                seconds_since_snapshot: self.cloud_time_s,
                velocity_mps: cs.velocity,
                frame_dt_s: dt_s,
                reset,
                column: column.unwrap_or_default(),
                sun_dir: key.dir,
            };
            // time-slider-0001: per-frame clipmap state (last plan) for the cloud hand-off audit
            if let (Some(_), Some(cm)) = (std::env::var_os("STW_CLOUD_STATS"), &st.clipmap) {
                let s = cm.planner.stats;
                eprintln!("stw: cloudstats {} {} {} {} {}", cs.frame_index, s.valid_mask, s.enabled_mask, s.reanchored as u8, s.texels);
            }
        }

        if let Some(air) = &mut self.local_air {
            let to = |e: [f64; 3], f: f64| e.map(|x| (x * f * pre) as f32);
            let low = column.as_ref().map_or([0.; 2], |c| [c.layers[0].wind_u, c.layers[0].wind_v]);
            air.set_frame(gpu, &stw_weather::air::Frame {
                now: local,
                camera: cam.pos,
                view_proj: vp,
                sun,
                // The valley floor's share: after sunset `fade` is what the crests still get.
                beam: to(e_ref, ground_fade),
                sky: to(e_sky, 1.),
                wind: low,
                world_s: self.world_t,
                cloud_tau: self.cloud_columns.as_ref().zip(self.clouds.as_ref()).map_or(0., |(s, c)| stw_weather::air::cloud_tau_near(cam.pos, s, &c.lock().unwrap().params)),
            });
        }

        // Observer.
        let r = cam.rot;
        let view = ViewParams {
            forward: (r * -DVec3::Z).to_array(),
            right: (r * DVec3::X).to_array(),
            up: (r * DVec3::Y).to_array(),
            fov_y_deg: cam.fov_y.to_degrees(),
        };
        // The HDR meter sees the refracted disc through clouds, terrain and foliage.
        self.optics.moon = (self.moon_key && moon.dot(up) > 0. && std::env::var_os("STW_NO_DISC_GLARE").is_none())
            .then_some((key.dir.to_array(), key.angular_radius));
        // Focus on the centre ray's intersection with the local ground
        // plane. Looking across the horizon takes the lens to infinity.
        let down = -(r * -DVec3::Z).dot(up);
        self.optics.track_focus(cs.near_m, down.max(0.0) / cs.d_raw_m.max(0.2), dt_s);
        self.optics.set_frame(gpu, &self.exposure.observer, &view, pre, frame);

        if let Some((buf, resolved)) = &self.taa {
            resolved.set_copy_back(!self.taa_direct || self.snowfall.as_ref().is_some_and(|s| s.draws()));
            let (vp_prev, delta, reset, pre_prev) = match self.taa_prev {
                // teleports (more than 1 km in a frame) drop the history
                Some((v, p, e)) if !self.taa_reset && (cam.pos - p).length() < 1_000.0 => (v, cam.pos - p, 0.0, e),
                _ => (vp_unjit, DVec3::ZERO, 1.0, pre),
            };
            let m = |x: glam::DMat4| x.as_mat4().to_cols_array_2d();
            let tp = stw_render_core::taau::TaauParams {
                inv_vp: m(vp_unjit.inverse()),
                vp: m(vp_unjit),
                vp_jit: m(vp),
                inv_vp_jit: m(vp.inverse()),
                vp_prev: m(vp_prev),
                delta: [delta.x as f32, delta.y as f32, delta.z as f32, self.taa_tune[1]],
                params: [self.taa_tune[0], reset, self.width as f32, self.height as f32],
                tune: [
                    self.taa_tune[2],
                    self.taa_tune[3],
                    if std::env::var("STW_TAA_MOTION").as_deref() == Ok("0") { 0.0 } else { 1.0 },
                    (pre / pre_prev) as f32,
                ],
                rest: [self.taa_rest[0], self.taa_rest[1], 0.0, 0.0],
            };
            gpu.queue.write_buffer(buf, 0, bytemuck::bytes_of(&tp));
            self.taa_prev = Some((vp_unjit, cam.pos, pre));
        }
        // Clouds also consume this flag, even when temporal AA is off.
        self.taa_reset = false;
        if self.overlay_on.get() {
            gpu.queue.write_buffer(self.graph.resources().buffer(glue::OVERLAY_TEXT), 0, bytemuck::cast_slice(&hud.cells));
        }
        *self.present_target.borrow_mut() = Some(target);
        info.cpu_parts[5] = ts.elapsed().as_secs_f64() * 1e3;
        info.engine_cpu_ms = t0.elapsed().as_secs_f64() * 1e3;
        info.report = self.graph.run_frame(gpu)?;
        self.tg.end_frame();
        self.sh9.after_frame();
        if let Some(m) = &self.materials {
            m.after_frame();
        }
        self.optics.after_frame();
        self.frame += 1;
        Ok(info)
    }

    /// clouds-0012: the Valley View cloud profile (ADR 0019: march settings and fine cumulus
    /// shapes), with `--stand` or
    /// `--clouds-profile valley-view`.
    pub fn clouds_valley_view_profile(&self) {
        if let Some(c) = &self.clouds {
            clouds_pass::set_valley_view_profile(c);
        }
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

    /// Blocks and reads back the last frame's GPU terrain selection: desired leaves and
    /// drawn clusters as (face, level, i, j) (terrain's `read_selection`; for the bench's
    /// determinism hash, never in a timed loop).
    pub fn read_selection(&mut self, gpu: &GpuContext) -> (Vec<stw_terrain::gpu_select::Leaf>, Vec<DrawnKey>) {
        let (leaves, drawn, _) = self.tg.read_selection(gpu, &mut self.graph);
        (leaves, drawn.into_iter().map(|k| (k.face, k.level, k.i, k.j)).collect())
    }
}

/// clouds-0006 integration note: the ERA5 snapshot, the noise, the cached calibration
/// (`$STW_DATA/derived/clouds/calibration`; solving it takes minutes of CPU, so a missing
/// cache is an error here instead), the field, and the three passes after the atmosphere.
/// The clouds' procedural noise volume: date-independent, so built once per process and
/// shared by every engine (time-slider-0004).
pub fn cloud_noise() -> Arc<stw_clouds::CloudNoise> {
    static NOISE: std::sync::OnceLock<Arc<stw_clouds::CloudNoise>> = std::sync::OnceLock::new();
    NOISE.get_or_init(|| Arc::new(stw_clouds::CloudNoise::new(&stw_clouds::layer_seed(stw_clouds::NP_WORLD_SEED)))).clone()
}

/// CPU half of a cloud snapshot load (read, decode, calibrate from the cache): plain data,
/// safe on a worker thread while the old engine keeps rendering (time-slider-0004).
/// `None` is the default snapshot.
pub fn load_cloud_snapshot(snapshot: Option<&str>) -> Result<stw_clouds::Snapshot, String> {
    use stw_clouds::{Snapshot, calibrate};
    const BACKGROUND: &str = "era5-2012-06-25T18";
    let data = std::env::var_os("STW_DATA").map(std::path::PathBuf::from).unwrap_or_else(|| "/data/stw".into());
    let cal = data.join("derived/clouds/calibration");
    if snapshot == Some("wasatch-east") {
        let path = data.join(format!("derived/clouds/snapshots/{BACKGROUND}.stwc"));
        let background = crate::data::optional(Snapshot::read_file(&path), &path, "its clouds outside the Wasatch", "pipeline/clouds/build_snapshot.py")?;
        if let Some(mut snap) = background
            && calibrate::load_cached(&mut snap, &cloud_noise(), &cal, 4)
        {
            eprintln!("stw: wasatch-east over calibrated {BACKGROUND}");
            stw_clouds::snapshot::overlay_east_front(&mut snap);
            return Ok(snap);
        }
        eprintln!("stw: {BACKGROUND} or matching calibration unavailable, clear outside Wasatch");
    }
    if let Some(deck) = snapshot.and_then(stw_clouds::snapshot::winter_deck) {
        return Ok(deck);
    }
    let path = data.join(format!("derived/clouds/snapshots/{}.stwc", snapshot.unwrap_or(BACKGROUND)));
    let mut snap = Snapshot::read_file(&path).map_err(|e| format!("clouds snapshot {}: {e:?}", path.display()))?;
    let has_cache = std::fs::read_dir(&cal).is_ok_and(|mut d| d.next().is_some());
    if !has_cache {
        return Err(format!("clouds: no calibration cache in {} (run `clouds_bench calibrate` first)", cal.display()));
    }
    let cached = calibrate::calibrate_cached(&mut snap, &cloud_noise(), &cal, 4, 4).map_err(|e| format!("clouds calibration: {e}"))?;
    if !cached {
        eprintln!("stw: clouds calibration was solved (cache did not match)");
    }
    Ok(snap)
}

/// The parts of a season that change without a new engine, read and uploaded on a worker thread
/// (ADR 0200). `None`: that part stays, or could not be loaded.
#[derive(Default)]
pub struct SeasonSwap {
    pub clouds: Option<(Arc<stw_clouds::Snapshot>, stw_clouds::field::CloudField)>,
    pub snow: Option<stw_snow_ice::FieldGpu>,
}

impl SeasonSwap {
    /// `clouds`: snapshot id as in `EngineDesc::clouds_snapshot`; `snow`: the world instant.
    pub fn load(gpu: &GpuContext, clouds: Option<Option<String>>, snow: Option<(i32, u32, u32, u32, u32)>) -> Self {
        let clouds = clouds.map(|id| {
            let s = Arc::new(load_cloud_snapshot(id.as_deref())?);
            let field = stw_clouds::field::CloudField::new(gpu, &s, &cloud_noise());
            Ok::<_, String>((s, field))
        });
        let snow = snow.map(|utc| SnowField::for_instant(utc, SNOW_FIELD_MAX_MINUTES).map(|(f, _)| stw_snow_ice::FieldGpu::new(gpu, f)));
        fn or_old<T>(part: Option<Result<T, String>>) -> Option<T> {
            part?.map_err(|e| eprintln!("stw: season data not loaded, keeping the old: {e}")).ok()
        }
        Self { clouds: or_old(clouds), snow: or_old(snow) }
    }
}

fn add_clouds(graph: &mut FrameGraph, gpu: &GpuContext, w: u32, h: u32, snap: &stw_clouds::Snapshot) -> Result<(SharedCloudState, Box<dyn stw_render_core::Pass>), String> {
    use stw_clouds::{CloudParams, field::CloudField};
    let t0 = Instant::now();
    let noise = cloud_noise();
    let field = CloudField::new(gpu, snap, &noise);
    eprintln!("stw: clouds {} uploaded in {:.1} s", snap.id, t0.elapsed().as_secs_f64());
    clouds_pass::import_clouds(graph, gpu, w, h);
    let state = clouds_pass::shared_state(field, noise, CloudParams::default());
    {
        let mut st = state.lock().unwrap();
        st.frame.width = w;
        st.frame.height = h;
    }
    let mut passes = clouds_pass::cloud_passes(gpu, state.clone());
    let composite = passes.pop().unwrap();
    debug_assert_eq!(composite.desc().name, clouds_pass::COMPOSITE_PASS);
    for pass in passes {
        graph.add_pass(pass);
    }
    for name in clouds_pass::PASSES {
        graph.set_timing_group(name, clouds_pass::TIMING_GROUP);
    }
    Ok((state, composite))
}

fn sky_at(utc: (i32, u32, u32, u32, u32, f64)) -> Result<SkyState, String> {
    let (y, mo, d, h, mi, s) = utc;
    let t = Tt::from_utc(y, mo, d, h, mi, s);
    SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).map_err(|e| e.to_string())
}

/// Day of year (1 to 366) of a proleptic Gregorian date.
fn day_of_year(y: i32, m: u32, d: u32) -> u32 {
    const CUM: [u32; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    CUM[(m.clamp(1, 12) - 1) as usize] + d + (leap && m > 2) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_keeps_the_same_calibration_after_a_season_swap() {
        let dir = std::env::temp_dir().join(format!("stw-placement-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let index = dir.join("index.json");
        std::fs::write(&index, r#"{"levels":[],"centre_doy":173}"#).unwrap();
        let summer = AlbedoStore::open(&dir).unwrap();
        assert!(placement_pages(Some(&summer), Some(&dir)).unwrap().is_none());
        let mut fall = AlbedoStore::open(&dir).unwrap();
        fall.root = dir.join("fall");
        fall.index = serde_json::json!({"levels":[]});
        let pages = placement_pages(Some(&fall), Some(&dir)).unwrap();
        assert_eq!(forest_calibration(pages.as_ref().or(Some(&fall))).1, 173.0);
        assert_eq!(forest_calibration(Some(&fall)).1, 274.0);
        std::fs::remove_file(index).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn twilight_fades_before_deep_night() {
        assert_eq!(twilight_weight(-16.), 0.);
        assert_eq!(twilight_weight(-13.5), 0.5);
        assert_eq!(twilight_weight(-6.), 1.);
    }

    /// terrain.slang `fs_main`'s lit colour (no haze), quantized to an sRGB byte as the
    /// Rgba8UnormSrgb target stores it, then the resolve's scale.
    fn shade(l: &Lighting, albedo: [f64; 3], ndl: f64, n_up: f64) -> [f64; 3] {
        let enc = |x: f64| {
            let x = x.clamp(0.0, 1.0);
            let s = if x <= 0.0031308 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
            let s = (s * 255.0).round() / 255.0;
            if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        std::array::from_fn(|c| {
            let lit = albedo[c] * (l.sun_intensity as f64 * TERRAIN_SUN_TINT[c] * ndl + l.sky[c] as f64 * (0.6 + 0.4 * n_up));
            enc(lit) * l.scale[c]
        })
    }

    #[test]
    fn reprojected_shadow_tracks_sun_through_cloud() {
        let up = DVec3::Z;
        let terrain = up * 6_371_000.0;
        let cloud = terrain + up * 5000.0;
        let old = DVec3::new(0.3, 0.1, 1.0).normalize();
        let new = DVec3::new(0.32, 0.1, 1.0).normalize();
        let m = stw_clouds::shadow::mapping(terrain, old);
        let live = project_cloud_map(m, up, new, cloud);
        let caster = terrain + new * (5000.0 / new.z);
        for (a, b) in [(m.axis_u, live.axis_u), (m.axis_v, live.axis_v)] {
            assert!(((terrain - live.centre).dot(b) - (caster - m.centre).dot(a)).abs() < 1e-6);
            assert!(((cloud - live.centre).dot(b) - (cloud - m.centre).dot(a)).abs() < 1e-6);
        }
    }

    #[test]
    fn cloudy_sky_fill_only_uses_intervening_layers() {
        let mut col = stw_clouds::CloudColumn::default();
        let params = stw_clouds::CloudParams::default();
        let fill = |c: &_, h, z, mu| below_eye_cloud(c, &params, h, z, mu);
        assert_eq!(fill(&col, 12000.0, 0.0, 0.5), 0.0);
        col.layers[0] = stw_clouds::snapshot::LayerColumn {
            base_m: 2000.0,
            top_m: 4000.0,
            water_path_g_m2: 60.0,
            cover: 0.6,
            ..Default::default()
        };
        assert_eq!(fill(&col, 1500.0, 0.0, 0.5), 0.0);
        assert_eq!(fill(&col, 12000.0, 4400.0, 0.5), 0.0);
        assert_eq!(fill(&col, 12000.0, 0.0, -0.1), 0.0);
        let full = fill(&col, 12000.0, 0.0, 0.5);
        assert!(full > 0.0 && full < 0.5 * col.layers[0].cover);
        assert_eq!(fill(&col, 3000.0, 0.0, 0.5), 0.5 * full);
    }

    #[test]
    fn surface_sky_recovers_the_missing_air_column() {
        let p = AtmosphereParams::natural_present_slc_clean_summer();
        let sunlight = [152.0, 157.0, 130.0];
        assert_eq!(below_eye_sky(&p, 0.0, 0.0, sunlight), [0.0; 3]);
        assert_eq!(below_eye_sky(&p, 8000.0, 0.0, [0.0; 3]), [0.0; 3]);
        assert_eq!(below_eye_sky(&p, 2500.0, 2500.0, sunlight), [0.0; 3]);
        let low = below_eye_sky(&p, 1000.0, 0.0, sunlight);
        let high = below_eye_sky(&p, 17000.0, 0.0, sunlight);
        let orbit = below_eye_sky(&p, 1e6, 0.0, sunlight);
        assert_eq!(orbit, below_eye_sky(&p, 1e7, 0.0, sunlight));
        for i in 0..3 {
            assert!(0.0 < low[i] && low[i] < high[i] && high[i] <= orbit[i]);
        }
        assert!(orbit[0] < orbit[1] && orbit[1] < orbit[2]);
        assert!(below_eye_sky(&p.with_aod550(0.0), 1000.0, 0.0, sunlight)[1] < low[1]);
    }

    #[test]
    fn horizontal_ground_gets_sun_plus_sky_irradiance() {
        let albedo = [0.30, 0.27, 0.20];
        // Day, low Sun, twilight, moonless ground and moonlit ground.
        let cases = [
            ([1250.0, 1190.0, 1020.0], 1.0, [120.0, 160.0, 230.0], 28f64),
            ([600.0, 450.0, 260.0], 1.0, [40.0, 50.0, 70.0], 3.0),
            ([600.0, 450.0, 260.0], 0.0, [2.0, 3.0, 5.0], -4.0),
            ([600.0, 450.0, 260.0], 0.0, [NIGHT_FLOOR; 3], -18.0),
            ([0.00032, 0.00029, 0.00025], 1.0, [0.00004; 3], 20.0),
        ];
        for (e_ref, fade, e_sky, el) in cases {
            let l = Lighting::new(e_ref, fade, e_sky);
            let ndl = el.to_radians().sin().max(0.0);
            let got = shade(&l, albedo, ndl, 1.0);
            for c in 0..3 {
                let want = albedo[c] / std::f64::consts::PI * (e_ref[c] * fade * ndl + e_sky[c]);
                let rel = (got[c] - want).abs() / want;
                // Half an sRGB byte step is 1.2 / (code + 14) of the value, 2% at code 46.
                // Since terrain-0011 (TERRAIN_ALBEDO_MAX 1.0, was 0.30) this albedo sits 1.7
                // bits lower in the byte; the sun 3 deg case rounds by 1.5% (was under 1%).
                assert!(rel < 0.02,"sun {el} channel {c}: got {} want {} ({rel})", got[c], want);
            }
        }
    }

    #[test]
    fn meter_ignores_black_space_but_not_night() {
        use stw_camera_optics::exposure::HIST_BINS;
        let mut h = vec![0u32; HIST_BINS];
        h[hist_bin(0.0)] = 700; // space
        h[hist_bin(4_000.0)] = 300; // sunlit Earth
        let m = meter(&h, true).unwrap();
        assert!((m / 4_000.0).log2().abs() < 0.5, "{m}");
        // Night: almost nothing above the space cut, so the whole frame is metered.
        let mut n = vec![0u32; HIST_BINS];
        n[hist_bin(1e-3)] = 990;
        n[hist_bin(1.0)] = 10;
        assert_eq!(meter(&n, false), metered_luminance(&n, 0.05, 0.95));
        // Daylight ground: unchanged.
        let mut d = vec![0u32; HIST_BINS];
        d[hist_bin(300.0)] = 500;
        d[hist_bin(3_000.0)] = 500;
        assert_eq!(meter(&d, true), metered_luminance(&d, 0.05, 0.95));
    }

    #[test]
    fn white_balance_leaves_noon_alone_and_adds_no_green() {
        let noon = awb_gains([1.0 / 0.891, 1.0, 1.0 / 1.0935]);
        assert!((noon[0] - 0.891).abs() < 1e-9 && (noon[2] - 1.0935).abs() < 1e-9, "{noon:?}");
        // A rising orange moon in blue twilight.
        let k = awb_gains([1.0 / 0.9, 1.0, 1.0 / 0.9]);
        assert!((k[0] * k[2] - 0.97).abs() < 1e-9 && (k[0] / k[2] - 1.0).abs() < 0.2, "{k:?}");
    }

    #[test]
    fn dusk_exposes_for_the_glow() {
        let mut e = Exposure::new(1.0);
        let mut h = vec![0u32; stw_camera_optics::exposure::HIST_BINS];
        h[hist_bin(0.1)] = 700;
        h[hist_bin(20.0)] = 300;
        e.update(Some(&h), 1e3);
        assert!(e.metered < 1.0, "{}", e.metered);
        e.glow = 1.0;
        for _ in 0..20 {
            e.update(Some(&h), 1e3);
        }
        // The glow is about 2 stops over the grey the exposure is set for, compensation included.
        let grey = e.metered * (-e.program.compensation_ev).exp2();
        assert!((1.5..2.2).contains(&(20.0 / grey).log2()), "{grey}");
    }

    #[test]
    fn camera_defaults_survive_the_dusk_exposure() {
        // --ev-comp stays on top of dusk_compensation, in daylight and in deep twilight.
        for l in [3_000.0, 0.5] {
            let mut h = vec![0u32; stw_camera_optics::exposure::HIST_BINS];
            h[hist_bin(l)] = 1000;
            let ev = |ev_comp: f64| {
                let mut e = Exposure::new(l);
                e.observer_mode = ObserverMode::Camera;
                e.program.shutter_max_s = 15.0;
                e.ev_comp = ev_comp;
                (0..400).for_each(|_| e.update(Some(&h), 0.1));
                e.settings.ev100()
            };
            assert!((ev(0.0) - ev(0.33) - 0.33).abs() < 1e-6, "{l}");
        }
        // The light meter has no say while the glow is metered, and the sensor keeps its binning.
        let mut h = vec![0u32; stw_camera_optics::exposure::HIST_BINS];
        h[hist_bin(100.0)] = 1000;
        let run = |glow: f64, light: f64| {
            let mut e = Exposure::new(100.0);
            (e.glow, e.light, e.binning) = (glow, (light, 1.0), 4.0);
            (0..400).for_each(|_| e.update(Some(&h), 0.1));
            let Observer::Camera(c) = &e.observer else { panic!("camera expected") };
            assert_eq!((c.full_well_iso100, c.read_noise_e), (e.photo.full_well_iso100 * 4.0, e.photo.read_noise_e * 2.0));
            e.log_l
        };
        assert_eq!(run(1.0, 100.0), run(1.0, 250.0));
        assert!(run(0.0, 250.0) > run(0.0, 100.0));
    }

    #[test]
    fn highlight_protection_ignores_glints_but_keeps_the_sunlit_bank() {
        let mut exposure = Exposure::new(100.0);
        exposure.protect_highlights = true;
        let mut h = vec![0u32; stw_camera_optics::exposure::HIST_BINS];
        h[hist_bin(100.0)] = 990;
        h[hist_bin(100_000.0)] = 10;
        exposure.update(Some(&h), 0.02);
        assert_eq!(exposure.metered, meter(&h, true).unwrap());
        h[hist_bin(100.0)] -= 200;
        h[hist_bin(4_000.0)] = 200;
        exposure.update(Some(&h), 0.02);
        assert!(exposure.metered > 2.0 * meter(&h, true).unwrap());
    }

    #[test]
    fn brightest_albedo_fits_the_byte() {
        let l = Lighting::new([600.0, 450.0, 260.0], 1.0, [400.0, 450.0, 500.0]);
        for (tint, sky) in TERRAIN_SUN_TINT.iter().zip(l.sky) {
            let lit = TERRAIN_ALBEDO_MAX * (l.sun_intensity as f64 * tint + sky as f64);
            assert!(lit <= 0.95, "{lit}");
        }
    }
}

#[cfg(test)]
mod live_weather_tests {
    use super::*;

    #[test]
    fn field_recipe_keeps_fines_and_limits_stone_cover() {
        let recipe = grassland_soil();
        let summit = GroundRecipe::talus_broads_fork();
        let fines = |r: &GroundRecipe| r.octaves.iter().filter(|o| o.kind != stw_terrain_micro::recipe::Kind::Rock)
            .map(|o| (o.d, o.cover, o.bury)).collect::<Vec<_>>();
        assert_eq!(fines(&recipe), fines(&summit));
        assert!(recipe.octaves.iter().all(|o| o.d <= 0.0625));
        let stone_area = 1. - recipe.octaves.iter().filter(|o| o.kind == stw_terrain_micro::recipe::Kind::Rock)
            .map(|o| 1. - o.cover).product::<f64>();
        assert!((0.25..0.32).contains(&stone_area));
        assert!(recipe.matrix_rgb().iter().all(|x| (0.0..1.0).contains(x)));
    }

    #[test]
    fn local_drops_end_inside_the_cloud() {
        assert_eq!(below_shelf(1600., 2850., 5840.), 1.);
        assert_eq!(below_shelf(3175., 2850., 5840.), 0.5);
        assert_eq!(below_shelf(9000., 2850., 5840.), 0.);
    }

    #[test]
    fn wetting_and_drying_are_frame_rate_independent() {
        let run = |fps| {
            let mut w = LiveWeather::default();
            let dt = 1. / f64::from(fps);
            for _ in 0..6*fps { w.wet_ground(dt, 2.5); }
            assert!(w.wetness > 0.85 && w.wetness < 0.88);
            for _ in 0..38*fps { w.wet_ground(dt, 0.); }
            let damp = w.wetness;
            assert!(damp > 0.30 && damp < 0.33);
            assert_eq!(w.wet_ground(300., 0.), 0.);
            damp
        };
        assert!((run(30) - run(120)).abs() < 0.0001);
    }

    #[test]
    fn switch_mid_transition_then_restore_forecast() {
        let mut w = LiveWeather { preset: 3, ..Default::default() };
        let snow = w.advance(0.5)[2];
        w.preset = 4;
        let blend = w.advance(0.1);
        assert!(blend[2] > 0. && blend[2] < snow && blend[3] > 0.);
        w.preset = 0;
        for _ in 0..240 { w.advance(1. / 30.); }
        assert!(w.mix.is_none());
    }
}
