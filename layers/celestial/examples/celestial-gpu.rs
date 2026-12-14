//! GPU bench for `celestial.sky` (celestial-0007). The atmosphere's own passes
//! (`atmosphere.lut`, `atmosphere.sky`, `atmosphere.composite`) run in front of it, in
//! the app's order, with `vis.depth` all sky (the worst case for this pass).
//!
//! celestial-gpu discs                     Sun and Moon disc integrals vs irradiance
//!                                         (camera 10,000 km up, above the air: T = 1),
//!                                         at 60 and 2 deg field of view. `--shared` lock.
//! celestial-gpu stars <erfa.csv> [--quick]
//!                                         Scene night-sky-twin-peaks, 1 deg fields
//!                                         centred near random catalogue stars: splat
//!                                         energy vs catalogue irradiance x transmittance
//!                                         (photometry), splat centroid vs the ERFA place
//!                                         refracted by the engine's formula (astrometry).
//!                                         `--shared` lock.
//! celestial-gpu timing <night|path.toml> [--quick] [--day]
//!                                         GPU ms of celestial.sky at 1920 x 1080, per-pass
//!                                         timestamps, busy pass, nvidia-smi sampled.
//!                                         Exclusive lock.
//! celestial-gpu contact <dir>             Contact sheet frames (noon, sunset, full-Moon
//!                                         night, moonless night, B0 orbit) as f32 RGB.
//!                                         `--shared` lock.
//!
//! Star data: `$STW_DATA/derived/celestial/*_research.*` (CC BY-NC 3.0 IGO, never in git).
//! Output: one JSON object per line on stdout.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use glam::{DMat3, DMat4, DQuat, DVec3};
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::{TRANSMITTANCE_LUT, probe_transmittance, read_lut};
use stw_atmosphere::sky_pass::{COLOR_HDR, CONSUMER_READS, SharedSkyState, consumer_bind_group, consumer_layout, standalone_graph};
use stw_celestial::sky_pass::{
    AtmosphereLink, CelestialFrame, SKY_PASS, SharedCelestialState, SkyData, add_sky_pass, look_view_proj, pixel_solid_angle, pixel_tangent_size, project, refract_up,
};
use stw_celestial::{EarthOrientation, SkyState, Tt};
use stw_planet_shape::{enu_basis, geodetic_to_ecef, normal_from_geodetic};
use stw_render_core::testing::BusyPass;
use stw_render_core::{FrameGraph, GpuContext, ResourceId, TimingMode, register_pass};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let quick = args.iter().any(|a| a == "--quick");
    match args.get(1).map(String::as_str) {
        Some("discs") => discs(),
        Some("stars") => stars(Path::new(args.get(2).expect("stars <erfa.csv>")), quick),
        Some("timing") => timing(args.get(2).expect("timing <night|path.toml>"), quick, args.iter().any(|a| a == "--day")),
        Some("contact") => contact(Path::new(args.get(2).expect("contact <dir>"))),
        _ => eprintln!("usage: celestial-gpu discs | stars <erfa.csv> [--quick] | timing <night|path.toml> [--quick] [--day] | contact <dir>"),
    }
}

// ---------------------------------------------------------------- setup

const TWIN_PEAKS: (f64, f64, f64) = (40.659, -111.660, 3_456.0);

fn context() -> GpuContext {
    GpuContext::headless().expect("GPU")
}

fn sky_at(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: f64) -> SkyState {
    let t = Tt::from_utc(y, mo, d, h, mi, s);
    SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).expect("inside ephemeris validity")
}

struct Bench {
    gpu: GpuContext,
    graph: FrameGraph,
    atmo: SharedSkyState,
    cel: SharedCelestialState,
    params: AtmosphereParams,
    w: u32,
    h: u32,
}

impl Bench {
    fn new(w: u32, h: u32, data: &SkyData, busy: bool) -> Self {
        let gpu = context();
        let params = AtmosphereParams::natural_present_slc();
        let (mut graph, atmo) = standalone_graph(&gpu, params, w, h);
        let link = AtmosphereLink { layout: consumer_layout(&gpu.device), reads: CONSUMER_READS, bind_group: consumer_bind_group };
        let cel = add_sky_pass(&mut graph, &gpu, data, link);
        if busy {
            const BUSY: ResourceId = ResourceId::Shared("bench.busy");
            BusyPass::import_buffer(&mut graph, &gpu, BUSY, 1 << 20);
            // About 1 to 2 ms of ALU work per frame keeps the GPU in P0 between passes.
            register_pass(&mut graph, Box::new(BusyPass::new(&gpu, "bench.busy", BUSY, &[], &[BUSY], 1 << 20, 2048)));
            graph.timing = TimingMode::PerPass;
        }
        Self { gpu, graph, atmo, cel, params, w, h }
    }

    /// Camera at `cam` (ECEF), atmosphere frame as the app sets it (geodetic up, height
    /// above the atmosphere's ground), celestial frame; `sky` None draws no sky objects.
    fn set(&self, sky: &SkyState, draw: bool, cam: DVec3, view_proj: DMat4, pre: f64) {
        let (lat, lon, h) = stw_planet_shape::ecef_to_geodetic(cam);
        {
            let mut st = self.atmo.lock().unwrap();
            st.frame.view_proj = view_proj;
            st.frame.up = normal_from_geodetic(lat, lon);
            st.frame.height_m = (h - self.params.ground_altitude_m as f64).max(1.0);
            st.frame.sun_dir = sky.sun_dir_from(cam);
            st.frame.solar_irradiance = sky.sun_irradiance_toa.map(|x| x as f64);
            st.frame.pre_exposure = pre;
            st.frame.width = self.w;
            st.frame.height = self.h;
        }
        let mut c = self.cel.lock().unwrap();
        c.frame = CelestialFrame { integration_s: None, sky: draw.then_some(*sky), camera_ecef: cam, view_proj, pre_exposure: pre, width: self.w, height: self.h };
    }

    /// Renders one frame and reads `color.hdr` back (rgb, pre-exposed).
    fn render(&mut self) -> Vec<[f32; 3]> {
        self.graph.run_frame(&self.gpu).unwrap();
        self.graph.finish(&self.gpu);
        read_lut(&self.gpu, self.graph.resources().texture(COLOR_HDR)).data.iter().map(|v| [v[0], v[1], v[2]]).collect()
    }

    /// GPU transmittance (the atmosphere's LUT function) along apparent directions.
    fn transmittance(&self, cam: DVec3, dirs: &[DVec3]) -> Vec<[f64; 3]> {
        let (lat, lon, h) = stw_planet_shape::ecef_to_geodetic(cam);
        let up = normal_from_geodetic(lat, lon);
        let h_km = ((h - self.params.ground_altitude_m as f64).max(1.0) * 1e-3) as f32;
        let q: Vec<[f32; 2]> = dirs.iter().map(|d| [h_km, d.dot(up) as f32]).collect();
        let lut = self.graph.resources().texture(TRANSMITTANCE_LUT);
        probe_transmittance(&self.gpu, lut, &self.params, &q).iter().map(|t| [t[0] as f64, t[1] as f64, t[2] as f64]).collect()
    }

    fn errors(&self) -> Vec<String> {
        self.gpu.take_errors()
    }
}

/// Direction at azimuth `az` (from north through east) and elevation `el` (radians)
/// seen from geodetic (lat, lon) in degrees.
fn enu_dir(lat: f64, lon: f64, az: f64, el: f64) -> DVec3 {
    let b: DMat3 = enu_basis(normal_from_geodetic(lat.to_radians(), lon.to_radians()));
    b * DVec3::new(az.sin() * el.cos(), az.cos() * el.cos(), el.sin())
}

fn twin_peaks() -> DVec3 {
    geodetic_to_ecef(TWIN_PEAKS.0.to_radians(), TWIN_PEAKS.1.to_radians(), TWIN_PEAKS.2)
}

fn up_at(cam: DVec3) -> DVec3 {
    let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(cam);
    normal_from_geodetic(lat, lon)
}

/// A view-projection looking at `fwd` with the local vertical as up (any other up when
/// looking straight up or down).
fn view_at(fwd: DVec3, up: DVec3, fov_deg: f64, aspect: f64) -> DMat4 {
    let u = if fwd.cross(up).length() < 1e-6 { up.any_orthonormal_vector() } else { up };
    look_view_proj(fwd, u, fov_deg, aspect)
}

fn luma(c: [f64; 3]) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn rms(v: &[f64]) -> f64 {
    (v.iter().map(|x| x * x).sum::<f64>() / v.len().max(1) as f64).sqrt()
}

// ---------------------------------------------------------------- discs

/// Integral of (frame - frame without sky objects) / pre over the image, per channel.
fn disc_integral(b: &mut Bench, sky: &SkyState, cam: DVec3, fwd: DVec3, fov: f64, pre: f64) -> [f64; 3] {
    let vp = view_at(fwd, up_at(cam), fov, b.w as f64 / b.h as f64);
    b.set(sky, true, cam, vp, pre);
    let with = b.render();
    b.set(sky, false, cam, vp, pre);
    let without = b.render();
    let (sx, sy) = pixel_tangent_size(&vp, b.w, b.h);
    let mut e = [0f64; 3];
    for j in 0..b.h {
        for i in 0..b.w {
            let k = (j * b.w + i) as usize;
            let om = pixel_solid_angle(i, j, b.w, b.h, sx, sy);
            for c in 0..3 {
                e[c] += (with[k][c] - without[k][c]) as f64 * om / pre;
            }
        }
    }
    e
}

fn discs() {
    let mut b = Bench::new(1920, 1080, &SkyData::none(), false);
    let mut out = Vec::new();
    // Sun: 2026-06-21 19:28 UTC; camera 10,000 km above the sub-solar side (sun at its
    // zenith, above the atmosphere: transmittance exactly 1).
    let sky = sky_at(2026, 6, 21, 19, 28, 0.0);
    let cam = sky.sun.pos_ecef.normalize() * (6_371e3 + 1e7);
    let truth = stw_celestial::solar::sun_disc().irradiance_at((sky.sun.pos_ecef - cam).length());
    for (fov, pre) in [(60.0, 1e-3), (2.0, 1e-3), (60.0, 3e-4)] {
        let e = disc_integral(&mut b, &sky, cam, sky.sun_dir_from(cam), fov, pre);
        let err: Vec<f64> = (0..3).map(|c| e[c] / truth[c] - 1.0).collect();
        let toa: Vec<f64> = (0..3).map(|c| e[c] / sky.sun_irradiance_toa[c] as f64 - 1.0).collect();
        out.push(serde_json::json!({"body": "sun", "fov_deg": fov, "pre_exposure": pre, "disc_radius_px": sky.sun_angular_radius(cam).tan() * 1080.0 / (0.5 * fov).to_radians().tan() / 2.0,
            "rendered_w_m2": e, "truth_w_m2": truth, "rel_err": err, "rel_err_vs_sun_irradiance_toa": toa}));
    }
    // Moon: 2026-01-03 07:00 UTC (near full) and 2026-01-26 03:00 UTC (first quarter
    // region), camera 10,000 km up on the Moon side.
    for (y, mo, d, hh) in [(2026, 1, 3, 7), (2026, 1, 26, 3)] {
        let sky = sky_at(y, mo, d, hh, 0, 0.0);
        let cam = sky.moon.pos_ecef.normalize() * (6_371e3 + 1e7);
        let truth = stw_celestial::sky_pass::moon_irradiance_interim(&sky, cam);
        let (alpha, lit) = sky.moon_phase(cam);
        for fov in [60.0, 2.0] {
            let e = disc_integral(&mut b, &sky, cam, sky.moon_dir_from(cam), fov, 1e3);
            let err: Vec<f64> = (0..3).map(|c| e[c] / truth[c] - 1.0).collect();
            out.push(serde_json::json!({"body": "moon", "utc": format!("{y}-{mo:02}-{d:02}T{hh:02}:00"), "phase_angle_deg": alpha.to_degrees(),
                "illuminated": lit, "fov_deg": fov, "rendered_w_m2": e, "truth_w_m2": truth, "rel_err": err}));
        }
    }
    println!("{}", serde_json::json!({"test": "celestial disc integrals", "adapter": b.gpu.adapter_info.name, "cases": out, "errors": b.errors()}));
}

// ---------------------------------------------------------------- stars

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// ERFA atco13 places (airless) written by tools/erfa_night_altaz.py: index into the
/// star file, azimuth and elevation (radians).
fn read_erfa(path: &Path) -> std::collections::HashMap<usize, (f64, f64)> {
    std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| {
            let v: Vec<f64> = l.split(',').map(|x| x.trim().parse().unwrap()).collect();
            (v[0] as usize, (v[1], v[2]))
        })
        .collect()
}

fn stars(erfa_path: &Path, quick: bool) {
    let data = SkyData::load(&SkyData::default_dir(), "research").expect("research star data");
    let erfa = read_erfa(erfa_path);
    let (w, h) = (1920u32, 1080u32);
    let mut b = Bench::new(w, h, &data, false);
    let sky = sky_at(2026, 1, 18, 6, 0, 0.0);
    let cam = twin_peaks();
    let up = up_at(cam);
    let jd = sky.t.jd_tt();
    // Engine directions (true, then apparent) of every star.
    let true_dirs: Vec<DVec3> = data.stars.iter().map(|s| sky.star_dir_from(s.dir_at(jd), cam)).collect();
    let app_dirs: Vec<DVec3> = true_dirs.iter().map(|&d| refract_up(d, cam)).collect();
    let fov = 1.0;
    let pre = 5e3;
    let n_fields = if quick { 20 } else { 150 };
    let mut rng = Lcg(20_261_211);
    let bright: Vec<usize> = (0..data.stars.len()).filter(|&i| data.stars[i].v < 7.0 && app_dirs[i].dot(up) > 20f64.to_radians().sin()).collect();
    let (mut dmag_y, mut dmag_c) = (Vec::new(), [Vec::new(), Vec::new(), Vec::new()]);
    let (mut ast_erfa, mut ast_engine, mut model_arcsec) = (Vec::new(), Vec::new(), Vec::new());
    let mut mw_ratio = Vec::new();
    let mut worst = serde_json::Value::Null;
    let mut worst_px = 0.0;
    let arcsec = std::f64::consts::PI / 648_000.0;
    let enu = enu_basis(up);
    for _ in 0..n_fields {
        let k = bright[(rng.next() * bright.len() as f64) as usize];
        // Point near the star, off by up to 0.3 deg, so stars land at random sub-pixel phases.
        let t1 = app_dirs[k].cross(up).normalize();
        let t2 = app_dirs[k].cross(t1);
        let fwd = (app_dirs[k] + t1 * (rng.next() - 0.5) * 0.01 + t2 * (rng.next() - 0.5) * 0.01).normalize();
        let vp = view_at(fwd, up, fov, w as f64 / h as f64);
        let (sx, sy) = pixel_tangent_size(&vp, w, h);
        b.set(&sky, true, cam, vp, pre);
        let img = b.render();
        // Stars in this field: projected by the engine (f64), away from the border and
        // from each other.
        let inside: Vec<(usize, f64, f64)> = (0..data.stars.len())
            .filter(|&i| app_dirs[i].dot(fwd) > 0.999)
            .filter_map(|i| project(&vp, app_dirs[i], w, h).map(|(x, y)| (i, x, y)))
            .filter(|&(_, x, y)| x > 12.0 && y > 12.0 && x < w as f64 - 12.0 && y < h as f64 - 12.0)
            .collect();
        let tr = b.transmittance(cam, &inside.iter().map(|s| app_dirs[s.0]).collect::<Vec<_>>());
        for (n, &(i, x, y)) in inside.iter().enumerate() {
            if inside.iter().any(|&(j, x2, y2)| j != i && (x2 - x).hypot(y2 - y) < 12.0) {
                continue;
            }
            let px = |ix: i64, iy: i64| img[(iy as u32 * w + ix as u32) as usize];
            let (fx, fy) = (x.floor() as i64, y.floor() as i64);
            // Background: median of the ring 6 to 9 px away (Milky Way, sky).
            let mut bg = [Vec::new(), Vec::new(), Vec::new()];
            for dy in -9i64..=9 {
                for dx in -9i64..=9 {
                    let r = ((dx * dx + dy * dy) as f64).sqrt();
                    if (6.0..=9.0).contains(&r) {
                        let p = px(fx + dx, fy + dy);
                        for c in 0..3 {
                            bg[c].push(p[c] as f64);
                        }
                    }
                }
            }
            let bgv: Vec<f64> = bg.iter_mut().map(|v| pct(v, 0.5)).collect();
            let (mut e, mut mx, mut my, mut m0) = ([0f64; 3], 0.0, 0.0, 0.0);
            for dy in -3i64..=3 {
                for dx in -3i64..=3 {
                    let (ix, iy) = (fx + dx, fy + dy);
                    let om = pixel_solid_angle(ix as u32, iy as u32, w, h, sx, sy) / pre;
                    let p = px(ix, iy);
                    let v: Vec<f64> = (0..3).map(|c| (p[c] as f64 - bgv[c]) * om).collect();
                    for c in 0..3 {
                        e[c] += v[c];
                    }
                    let l = luma([v[0], v[1], v[2]]);
                    mx += l * (ix as f64 + 0.5);
                    my += l * (iy as f64 + 0.5);
                    m0 += l;
                }
            }
            let cat = data.stars[i].irradiance_rec709();
            let truth: Vec<f64> = (0..3).map(|c| cat[c] * tr[n][c]).collect();
            dmag_y.push(-2.5 * (luma(e) / luma([truth[0], truth[1], truth[2]])).log10());
            for c in 0..3 {
                dmag_c[c].push(-2.5 * (e[c] / truth[c]).log10());
            }
            let (cx, cy) = (mx / m0, my / m0);
            ast_engine.push((cx - x).hypot(cy - y));
            if let Some(&(az, el)) = erfa.get(&i) {
                let de = enu * DVec3::new(az.sin() * el.cos(), az.cos() * el.cos(), el.sin());
                let (ex, ey) = project(&vp, refract_up(de, cam), w, h).unwrap();
                let err = (cx - ex).hypot(cy - ey);
                if err > worst_px {
                    worst_px = err;
                    worst = serde_json::json!({"star": i, "v": data.stars[i].v, "err_px": err, "centroid": [cx, cy], "erfa": [ex, ey], "engine": [x, y]});
                }
                ast_erfa.push(err);
                model_arcsec.push(true_dirs[i].angle_between(de) / arcsec);
            }
            // Milky Way background vs the HEALPix map at the star (nearest pixel).
            let icrs = sky.icrs_to_ecef.transpose() * true_dirs[i];
            let mw = data.milky_way_hpx8[stw_celestial::stars::healpix_nest(8, icrs) as usize];
            let mw_t = luma([mw[0] as f64 * tr[n][0], mw[1] as f64 * tr[n][1], mw[2] as f64 * tr[n][2]]);
            if mw_t > 0.0 {
                mw_ratio.push(luma([bgv[0], bgv[1], bgv[2]]) / pre / mw_t);
            }
        }
    }
    let n = dmag_y.len();
    let mean_y = dmag_y.iter().sum::<f64>() / n.max(1) as f64;
    println!(
        "{}",
        serde_json::json!({
            "scene": "celestial/night-sky-twin-peaks", "utc": "2026-01-18T06:00", "fov_deg": fov, "size": [w, h], "fields": n_fields, "stars_measured": n,
            "pixel_arcsec": sx_of(fov, h) / arcsec, "pre_exposure": pre, "adapter": b.gpu.adapter_info.name,
            "celestial.star_photometry_err": {"luma_mag_rms": rms(&dmag_y), "luma_mag_mean": mean_y, "luma_mag_max_abs": dmag_y.iter().fold(0f64, |a, &x| a.max(x.abs())),
                "rgb_mag_rms": dmag_c.iter().map(|v| rms(v)).collect::<Vec<_>>()},
            "celestial.star_astrometry_err_px": {"vs_erfa_rms": rms(&ast_erfa), "vs_erfa_p50": pct(&mut ast_erfa.clone(), 0.5), "vs_erfa_max": ast_erfa.iter().fold(0f64, |a, &x| a.max(x)), "n_erfa": ast_erfa.len(),
                "vs_engine_cpu_rms": rms(&ast_engine), "vs_engine_cpu_max": ast_engine.iter().fold(0f64, |a, &x| a.max(x)), "worst": worst},
            "engine_vs_erfa_direction_arcsec": {"rms": rms(&model_arcsec), "max": model_arcsec.iter().fold(0f64, |a, &x| a.max(x))},
            "milky_way_background_over_map": {"median": pct(&mut mw_ratio.clone(), 0.5), "p10": pct(&mut mw_ratio.clone(), 0.1), "p90": pct(&mut mw_ratio, 0.9)},
            "errors": b.errors(),
        })
    );
}

/// Pixel size (radians) at the image centre for vertical fov `fov` degrees, `h` rows.
fn sx_of(fov: f64, h: u32) -> f64 {
    2.0 * (0.5 * fov).to_radians().tan() / h as f64
}

// ---------------------------------------------------------------- timing

struct Clocks {
    stop: Arc<AtomicBool>,
    handle: std::thread::JoinHandle<Vec<(String, f64, f64)>>,
}

impl Clocks {
    fn start() -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let handle = std::thread::spawn(move || {
            let mut v = Vec::new();
            while !flag.load(Ordering::Relaxed) {
                if let Ok(o) = std::process::Command::new("nvidia-smi").args(["--query-gpu=pstate,clocks.gr,utilization.gpu", "--format=csv,noheader,nounits"]).output() {
                    let s = String::from_utf8_lossy(&o.stdout);
                    let mut it = s.trim().split(',').map(str::trim);
                    if let (Some(ps), Some(mhz), Some(util)) = (it.next(), it.next(), it.next()) {
                        v.push((ps.to_string(), mhz.parse().unwrap_or(0.0), util.parse().unwrap_or(0.0)));
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            v
        });
        Self { stop, handle }
    }

    fn stop(self) -> serde_json::Value {
        self.stop.store(true, Ordering::Relaxed);
        let v = self.handle.join().unwrap();
        let mut mhz: Vec<f64> = v.iter().map(|s| s.1).collect();
        mhz.sort_by(f64::total_cmp);
        let p0 = v.iter().filter(|s| s.0 == "P0").count();
        let util = v.iter().map(|s| s.2).sum::<f64>() / v.len().max(1) as f64;
        serde_json::json!({"samples": v.len(), "p0_fraction": p0 as f64 / v.len().max(1) as f64, "mhz_min": mhz.first(), "mhz_median": mhz.get(mhz.len() / 2),
            "mhz_max": mhz.last(), "utilization_mean_pct": util})
    }
}

/// One timed camera: position, view-projection, pre_exposure.
struct Pose {
    label: String,
    cam: DVec3,
    vp: DMat4,
    pre: f64,
}

/// camera-optics' pre_exposure for an adaptation luminance (cd/m^2).
fn pre_for(l_adapt: f64) -> f64 {
    0.0625 * 683.0 / l_adapt
}

fn timing(scene: &str, quick: bool, day: bool) {
    let data = SkyData::load(&SkyData::default_dir(), "research").expect("research star data");
    let (w, h) = (1920u32, 1080u32);
    let aspect = w as f64 / h as f64;
    let (sky, poses, name) = if scene == "night" {
        // night-sky-twin-peaks: azimuth sweeps at 30 and 60 deg pitch, 60 deg fov, and the
        // zenith at 90 deg fov (most stars on screen).
        let sky = sky_at(2026, 1, 18, 6, 0, 0.0);
        let cam = twin_peaks();
        let (lat, lon, _) = TWIN_PEAKS;
        let mut poses = Vec::new();
        for (pitch, fov) in [(30.0f64, 60.0), (60.0, 60.0), (89.0, 90.0)] {
            for k in 0..8 {
                let fwd = enu_dir(lat, lon, (45.0 * k as f64).to_radians(), pitch.to_radians());
                poses.push(Pose { label: format!("pitch {pitch} az {} fov {fov}", 45 * k), cam, vp: view_at(fwd, up_at(cam), fov, aspect), pre: pre_for(1e-3) });
            }
        }
        (sky, poses, "celestial/night-sky-twin-peaks".to_string())
    } else {
        // A bench path's poses (flight-camera, R = 6,371 km sphere), all-sky vis.depth.
        // Day: the app's default 2026-10-01 22:30 UTC with a daylight pre_exposure; night:
        // the night-sky instant with a night pre_exposure.
        let file = stw_flight_camera::PathFile::parse(&std::fs::read_to_string(scene).unwrap()).unwrap();
        let frames = file.frame_count();
        let sky = if day { sky_at(2026, 10, 1, 22, 30, 0.0) } else { sky_at(2026, 1, 18, 6, 0, 0.0) };
        let pre = if day { pre_for(5_000.0) } else { pre_for(1e-3) };
        let poses = (0..24)
            .map(|i| {
                let f = ((i as f64 + 0.5) / 24.0 * (frames - 1) as f64).round() as u64;
                let c = stw_flight_camera::evaluate_path(&file, f);
                let q: DQuat = c.orientation;
                let vp = DMat4::perspective_infinite_reverse_rh(c.fov_y_rad as f64, aspect, c.near_m) * DMat4::from_quat(q.inverse());
                Pose { label: format!("frame {f} height {:.0} m", c.position.length() - 6_371e3), cam: c.position, vp, pre }
            })
            .collect();
        (sky, poses, file.name.clone())
    };
    let mut b = Bench::new(w, h, &data, true);
    let per_pose = if quick { 40 } else { 120 };
    let warm = std::time::Instant::now();
    let mut i = 0;
    while i < 300 || warm.elapsed().as_secs_f64() < if quick { 3.0 } else { 8.0 } {
        let p = &poses[i % poses.len()];
        b.set(&sky, true, p.cam, p.vp, p.pre);
        b.graph.run_frame(&b.gpu).unwrap();
        i += 1;
    }
    b.graph.finish(&b.gpu);
    b.graph.drain_timings();
    let clocks = Clocks::start();
    let mut pose_of = std::collections::HashMap::new();
    let mut per: Vec<Vec<f64>> = vec![Vec::new(); poses.len()];
    let mut busy = Vec::new();
    let mut drawn = vec![Default::default(); poses.len()];
    let collect = |g: &mut FrameGraph, pose_of: &std::collections::HashMap<u64, usize>, per: &mut Vec<Vec<f64>>, busy: &mut Vec<f64>| {
        for t in g.drain_timings() {
            let Some(&k) = pose_of.get(&t.frame_index) else { continue };
            for (name, ms) in &t.passes {
                match *name {
                    SKY_PASS => per[k].push(*ms),
                    "bench.busy" => busy.push(*ms),
                    _ => {}
                }
            }
        }
    };
    for (k, p) in poses.iter().enumerate() {
        for _ in 0..per_pose {
            b.set(&sky, true, p.cam, p.vp, p.pre);
            let rep = b.graph.run_frame(&b.gpu).unwrap();
            pose_of.insert(rep.frame_index, k);
            collect(&mut b.graph, &pose_of, &mut per, &mut busy);
        }
        drawn[k] = b.cel.lock().unwrap().drawn;
    }
    b.graph.finish(&b.gpu);
    collect(&mut b.graph, &pose_of, &mut per, &mut busy);
    let clocks = clocks.stop();
    let mut all: Vec<f64> = per.iter().flatten().copied().collect();
    let per_json: Vec<serde_json::Value> = poses
        .iter()
        .enumerate()
        .map(|(k, p)| {
            serde_json::json!({"pose": p.label, "p50": pct(&mut per[k].clone(), 0.5), "p99": pct(&mut per[k].clone(), 0.99),
                "drawn": {"milky_way": drawn[k].milky_way, "stars": drawn[k].stars}})
        })
        .collect();
    println!(
        "{}",
        serde_json::json!({
            "metric": "pass.celestial", "scene": name, "day": day, "size": [w, h], "poses": poses.len(), "frames_per_pose": per_pose,
            "vis_depth": "all sky (worst case)", "adapter": b.gpu.adapter_info.name, "driver": b.gpu.adapter_info.driver_info,
            "celestial_ms_p50": pct(&mut all.clone(), 0.5), "celestial_ms_p99": pct(&mut all.clone(), 0.99), "celestial_ms_max": pct(&mut all, 1.0),
            "busy_pass_ms_p50": pct(&mut busy, 0.5), "per_pose": per_json, "clocks": clocks, "errors": b.errors(),
        })
    );
}

// ---------------------------------------------------------------- contact sheet

/// Time (UTC hours after 2026-01-18 00:00) in [lo, hi] at which the Sun's true
/// elevation at Twin Peaks equals `el_deg` (bisection; the Sun is setting).
fn sunset_time(el_deg: f64, lo: f64, hi: f64) -> f64 {
    let cam = twin_peaks();
    let el = |hrs: f64| {
        let s = sky_at(2026, 1, 18, 0, 0, hrs * 3600.0);
        s.sun_dir_from(cam).dot(up_at(cam)).asin().to_degrees()
    };
    let (mut a, mut b) = (lo, hi);
    for _ in 0..40 {
        let m = 0.5 * (a + b);
        if el(m) > el_deg { a = m } else { b = m }
    }
    0.5 * (a + b)
}

fn contact(dir: &Path) {
    std::fs::create_dir_all(dir).unwrap();
    let data = SkyData::load(&SkyData::default_dir(), "research").expect("research star data");
    let (w, h) = (960u32, 540u32);
    let aspect = w as f64 / h as f64;
    let mut b = Bench::new(w, h, &data, false);
    let tp = twin_peaks();
    let up = up_at(tp);
    let (lat, lon, _) = TWIN_PEAKS;
    let set_hrs = sunset_time(-0.25, 0.0, 2.0);
    let sunset = sky_at(2026, 1, 18, 0, 0, set_hrs * 3600.0);
    let noon = sky_at(2025, 12, 21, 19, 24, 0.0);
    let full = sky_at(2026, 1, 3, 7, 0, 0.0);
    let night = sky_at(2026, 1, 18, 6, 0, 0.0);
    let b0 = tp + up * 1e7;
    // (name, caption, sky, camera, forward, fov, pre_exposure)
    let shots: Vec<(&str, String, SkyState, DVec3, DVec3, f64, f64)> = vec![
        ("noon", "noon 2025-12-21 19:24 UTC, towards the Sun, 60 deg".into(), noon, tp, noon.sun_dir_from(tp), 60.0, pre_for(5_000.0)),
        ("sunset", format!("sunset 2026-01-18 +{set_hrs:.3} h UTC, Sun true el -0.25 deg, 60 deg"), sunset, tp, refract_up(sunset.sun_dir_from(tp), tp), 60.0, pre_for(300.0)),
        ("sunset-tele", "same sunset, 2 deg: refraction lifts and flattens the disc".into(), sunset, tp, refract_up(sunset.sun_dir_from(tp), tp), 2.0, pre_for(3e4)),
        ("full-moon", "full Moon night 2026-01-03 07:00 UTC, towards the Moon, 60 deg".into(), full, tp, full.moon_dir_from(tp), 60.0, pre_for(0.05)),
        ("full-moon-tele", "same Moon, 1 deg (interim uniform-albedo Moon)".into(), full, tp, full.moon_dir_from(tp), 1.0, pre_for(2_000.0)),
        ("moonless", "moonless night 2026-01-18 06:00 UTC, south-east 45 deg up, 90 deg".into(), night, tp, enu_dir(lat, lon, 135f64.to_radians(), 45f64.to_radians()), 90.0, pre_for(1e-3)),
        ("b0-orbit", "B0: 10,000 km above Twin Peaks, night side, Earth's limb at the bottom, 60 deg".into(), night, b0, enu_dir(lat, lon, 0.0, (-50f64).to_radians()), 60.0, pre_for(1e-3)),
    ];
    let mut frames = Vec::new();
    for (name, caption, sky, cam, fwd, fov, pre) in shots {
        let vp = view_at(fwd, up_at(cam), fov, aspect);
        b.set(&sky, true, cam, vp, pre);
        let img = b.render();
        let drawn = b.cel.lock().unwrap().drawn;
        let rad: Vec<f32> = img.iter().flat_map(|p| p.map(|x| (x as f64 / pre) as f32)).collect();
        std::fs::write(dir.join(format!("{name}.f32")), bytemuck::cast_slice(&rad)).unwrap();
        frames.push(serde_json::json!({"name": name, "caption": caption, "fov_deg": fov, "pre_exposure": pre,
            "drawn": {"milky_way": drawn.milky_way, "stars": drawn.stars}}));
    }
    let errors = b.errors();
    std::fs::write(dir.join("frames.json"), serde_json::json!({"size": [w, h], "frames": frames, "units": "W m-2 sr-1 per Rec.709 channel", "errors": errors}).to_string()).unwrap();
    println!("{}", serde_json::json!({"contact": dir.display().to_string(), "frames": frames.len(), "errors": errors}));
}
