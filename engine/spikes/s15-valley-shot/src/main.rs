//! Spike S15, "standing in the valley": one composite shot of the world as it is today.
//!
//! Every element is evaluated through the published CPU interface (or CPU reference path) of
//! the layer that owns it, at f64, on the CPU (the cloud pod has 128 cores); only the observer
//! (`camera-optics`) runs on the GPU. Nothing is painted: an element that has no code yet is
//! left out and listed in the caption.
//!
//! ```text
//! s15 probe                       candidate standing spots, cloud columns per hour, sun per shot
//! s15 render <shot> [--w W --h H --spp N] [--stage S]
//!                                 CPU render to $STW_DATA/spikes/s15/<shot>-<stage>.rgbf32 + .json
//! s15 display <shot> [--stage S]  camera-optics observer (GPU) -> PNG + JPEG next to the HDR
//! ```
//! Stages are cumulative: 1 terrain+sky+sun+clouds+shadows (grey ground, the atmosphere's
//! default albedo), 2 + S12 forest far material, 3 + S14 sagebrush and Gambel oak stand
//! materials, 4 + S10 ground reflectance where nothing grows.

mod veg;

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use glam::{DMat3, DVec3};
use rayon::prelude::*;
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::MULTISCATTER_SIZE;
use stw_atmosphere::model::{Luts, Model, build_multiscatter_lut, build_transmittance_lut, rayleigh_phase, sky_radiance};
use stw_celestial::{EarthOrientation, SkyState, Tt};
use stw_clouds::calibrate::calibrate;
use stw_clouds::{CloudNoise, CloudParams, NP_WORLD_SEED, Snapshot, cloud_density, layer_seed};
use stw_planet_shape::{ecef_to_geodetic, enu_basis, geodetic_to_ecef, normal_from_geodetic, normal_to_key};
use stw_terrain::Terrain;
use stw_terrain::height::page_finest_m;

pub type Rgb = [f64; 3];
const PI: f64 = std::f64::consts::PI;

/// Broads Fork Twin Peaks summit (terrain::view::TWIN_PEAKS, lidar maximum).
pub const TWIN_PEAKS: (f64, f64) = stw_terrain::view::TWIN_PEAKS;
/// Highest terrain within view range (Timpanogos 3,582 m, Nebo 3,636 m) with margin, ellipsoidal.
const H_TERRAIN_MAX: f64 = 3_700.0;
/// Seed of every jitter and Monte Carlo direction in this spike (recorded in the sidecar).
const S15_SEED: u32 = 0x5315_0001;
const EYE_HEIGHT_M: f64 = 1.7;

// ------------------------------------------------------------------ shots

#[derive(Clone, Debug)]
pub struct Shot {
    pub name: &'static str,
    /// Standing spot (lat, lon degrees, WGS84 / ITRF2014 like the terrain pages).
    pub spot: (f64, f64),
    /// UTC date and time.
    pub utc: (i32, u32, u32, u32, u32),
    /// ERA5 snapshot hour (UTC, 2012-06-25) whose clouds are used; dt advects them by wind.
    pub snapshot_hour: u32,
    /// Look azimuth (deg from north) and pitch (deg above horizontal), vertical field of view.
    pub yaw_deg: f64,
    pub pitch_deg: f64,
    pub vfov_deg: f64,
}

/// The standing spot: the valley floor west of Broads Fork Twin Peaks, inside the 2023
/// Salt Lake County 1 m lidar (bare earth), chosen by `s15 probe`.
pub const SPOT: (f64, f64) = (40.6005, -111.8215);

pub fn shots() -> Vec<Shot> {
    let base = Shot { name: "", spot: SPOT, utc: (2012, 6, 25, 1, 30), snapshot_hour: 1, yaw_deg: 0.0, pitch_deg: 5.0, vfov_deg: 40.0 };
    let tp = bearing(SPOT, TWIN_PEAKS);
    vec![
        // Evening (19:30 MDT on 24 June local), sun 15 deg in the west-northwest behind the observer
        // lighting the Wasatch front; chosen with `cloudtest` (spot sunlit 0.93, view 0.56).
        Shot { name: "hero", yaw_deg: tp, ..base.clone() },
        // Morning: the sun has just cleared the crest; the valley floor is still in the range's shadow.
        Shot { name: "morning", utc: (2012, 6, 25, 13, 30), snapshot_hour: 13, yaw_deg: tp, ..base.clone() },
        // The Natural Present default weather instant (clouds-0004): 2012-06-25 18:00 UTC.
        Shot { name: "era5", utc: (2012, 6, 25, 18, 0), snapshot_hour: 18, yaw_deg: tp, ..base.clone() },
    ]
}

/// Initial bearing (deg from north) from a to b, both (lat, lon) degrees.
pub fn bearing(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (p1, p2) = (a.0.to_radians(), b.0.to_radians());
    let dl = (b.1 - a.1).to_radians();
    let y = dl.sin() * p2.cos();
    let x = p1.cos() * p2.sin() - p1.sin() * p2.cos() * dl.cos();
    y.atan2(x).to_degrees().rem_euclid(360.0)
}

// ------------------------------------------------------------------ hashing (deterministic)

fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}
pub fn rnd(a: u32, b: u32, c: u32, d: u32) -> f64 {
    let h = hash(a ^ hash(b ^ hash(c ^ hash(d ^ S15_SEED))));
    (h >> 8) as f64 / (1u32 << 24) as f64
}

// ------------------------------------------------------------------ terrain access

/// Height (ellipsoidal m) of the terrain surface at vertex level `level`, without the normal:
/// `Terrain::height_at` minus its normal construction (same pages, same Catmull-Rom, same
/// procedural octaves).
pub fn terrain_h(t: &Terrain, lat: f64, lon: f64, level: u8) -> f64 {
    let n = normal_from_geodetic(lat, lon);
    let (k, frac) = normal_to_key(n, 32);
    let (i, j) = (k.i as u64, k.j as u64);
    let key = t.page_for(k.face, i, j, level);
    let page = t.store.get(key).unwrap();
    t.eval(&page, page_finest_m(key), k.face, i, j, frac, level, 0.0).h_rel
}

/// Deepest data level holding (lat, lon) radians: 23 lidar, 19 Copernicus, 11 ETOPO.
pub fn data_level(t: &Terrain, lat: f64, lon: f64) -> u8 {
    let (k, _) = normal_to_key(normal_from_geodetic(lat, lon), 32);
    t.store.deepest(k.face, k.i as u64, k.j as u64, 32).map(|k| k.level).unwrap_or(0)
}

/// Vertex level whose cells are no larger than a footprint (cell about 0.51 m at level 24 here).
fn level_for(footprint_m: f64) -> u8 {
    let l = 24.0 - (footprint_m.max(1e-4) / 0.51).log2();
    l.ceil().clamp(8.0, 30.0) as u8
}

pub struct Hit {
    pub t: f64,
    pub p: DVec3,
    pub lat: f64,
    pub lon: f64,
    pub h: f64,
    pub level: u8,
}

/// Ray march against the terrain height field. Step = 0.6 x height above ground (safe for
/// slopes up to about 59 deg relative to the ray), at least `min_rel` x t; bisection refine.
/// `fp0` + `fp_rate` x t is the footprint used to pick the vertex level.
#[allow(clippy::too_many_arguments)]
pub fn march(t: &Terrain, o: DVec3, d: DVec3, t0: f64, tmax: f64, fp0: f64, fp_rate: f64, min_rel: f64) -> Option<Hit> {
    let mut tt = t0;
    let mut prev = t0;
    for _ in 0..4000 {
        let p = o + d * tt;
        let (lat, lon, h) = ecef_to_geodetic(p);
        if h > H_TERRAIN_MAX && d.dot(p.normalize()) >= 0.0 {
            return None;
        }
        let level = level_for(fp0 + fp_rate * tt);
        let ht = terrain_h(t, lat, lon, level);
        let dh = h - ht;
        if dh < 0.0 {
            let (mut a, mut b) = (prev, tt);
            for _ in 0..12 {
                let m = 0.5 * (a + b);
                let pm = o + d * m;
                let (la, lo, hm) = ecef_to_geodetic(pm);
                if hm - terrain_h(t, la, lo, level) < 0.0 {
                    b = m;
                } else {
                    a = m;
                }
            }
            let p = o + d * b;
            let (lat, lon, h) = ecef_to_geodetic(p);
            return Some(Hit { t: b, p, lat, lon, h, level });
        }
        prev = tt;
        tt += (0.6 * dh).max(min_rel * tt).max(0.005);
        if tt > tmax {
            return None;
        }
    }
    None
}

// ------------------------------------------------------------------ atmosphere frame

/// The atmosphere model is a sphere whose bottom is the valley floor (natural_present_slc:
/// radius 6,371,300 m at altitude 1,300 m). World points map into it through the camera's
/// local frame: atm = B^T (p - eye) + (0, 0, r_eye).
pub struct AtmoFrame {
    pub m: Model,
    pub luts: Luts,
    pub b: DMat3,
    pub eye: DVec3,
    pub r_eye: f64,
    pub sun_toa: Rgb,
}

impl AtmoFrame {
    pub fn pos(&self, p: DVec3) -> [f64; 3] {
        let l = self.b.transpose() * (p - self.eye);
        [l.x, l.y, l.z + self.r_eye]
    }
    pub fn dir(&self, d: DVec3) -> [f64; 3] {
        let l = self.b.transpose() * d;
        [l.x, l.y, l.z]
    }
    /// Direct solar irradiance on a plane normal to the sun at world point p (W m^-2).
    pub fn sun_irr(&self, p: DVec3, sun: DVec3) -> Rgb {
        let a = self.pos(p);
        let r = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        let s = self.dir(sun);
        let mu = (a[0] * s[0] + a[1] * s[1] + a[2] * s[2]) / r;
        let tr = self.luts.sun_transmittance(&self.m, r, mu);
        [0, 1, 2].map(|c| tr[c] * self.sun_toa[c])
    }
    /// Clear-air in-scattering (W m^-2 sr^-1) and true transmittance along the view segment
    /// [0, t_max] from the eye: Hillaire's LUT ray march (`model::sky_radiance_parts`) cut
    /// at the surface, i.e. aerial perspective by the atmosphere layer's own integral.
    pub fn segment(&self, view: DVec3, sun: DVec3, t_max: f64, steps: usize) -> (Rgb, Rgb) {
        let m = &self.m;
        let o = [0.0, 0.0, self.r_eye];
        let v = self.dir(view);
        let s = self.dir(sun);
        let cos_theta = v[0] * s[0] + v[1] * s[1] + v[2] * s[2];
        let ph_r = rayleigh_phase(cos_theta);
        let ph_m = m.mie_phase(cos_theta);
        let (mut lum, mut thr, mut thr_dm) = ([0.0; 3], [1.0; 3], [1.0; 3]);
        let n = steps as f64;
        let mut t_prev = 0.0;
        for k in 0..steps {
            let t1 = t_max * ((k as f64 + 1.0) / n).powi(2);
            let dt = t1 - t_prev;
            let t = t_prev + 0.5 * dt;
            t_prev = t1;
            let p = [o[0] + v[0] * t, o[1] + v[1] * t, o[2] + v[2] * t];
            let rp = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
            let med = m.medium(rp - m.bottom);
            let mu_s = (p[0] * s[0] + p[1] * s[1] + p[2] * s[2]) / rp;
            let ts = self.luts.sun_transmittance_dm(m, rp, mu_s);
            let ms = self.luts.multiscatter(m, rp, mu_s);
            for c in 0..3 {
                let ext_dm = (med.extinction[c] - m.fwd[c] * med.sca_mie[c]).max(1e-12);
                let st = (-med.extinction[c] * dt).exp();
                let st_dm = (-ext_dm * dt).exp();
                let w = thr_dm[c] * (1.0 - st_dm) / ext_dm;
                lum[c] += w * (ts[c] * (med.sca_ray[c] * ph_r + med.sca_mie[c] * ph_m[c]) + ms[c] * (med.sca_ray[c] + (1.0 - m.fwd[c]) * med.sca_mie[c]));
                thr[c] *= st;
                thr_dm[c] *= st_dm;
            }
        }
        ([0, 1, 2].map(|c| lum[c] * self.sun_toa[c]), thr)
    }
    /// Sky radiance along `view` from the eye (W m^-2 sr^-1), sun disc excluded.
    pub fn sky(&self, view: DVec3, sun: DVec3) -> Rgb {
        let l = sky_radiance(&self.m, &self.luts, [0.0, 0.0, self.r_eye], self.dir(view), self.dir(sun), 96);
        [0, 1, 2].map(|c| l[c] * self.sun_toa[c])
    }
    /// Transmittance from the eye to the top of the atmosphere along `view`.
    pub fn t_top(&self, view: DVec3) -> Rgb {
        let v = self.dir(view);
        self.luts.transmittance(&self.m, self.r_eye, v[2])
    }
}

// ------------------------------------------------------------------ clouds

pub struct Clouds {
    pub snap: Snapshot,
    pub noise: CloudNoise,
    pub p: CloudParams,
    pub dt_s: f64,
    /// Shell (ellipsoidal m) holding every cloud layer within about 150 km.
    pub h_lo: f64,
    pub h_hi: f64,
    pub enabled: bool,
}

/// Henyey-Greenstein.
fn hg(g: f64, c: f64) -> f64 {
    (1.0 - g * g) / (4.0 * PI * (1.0 + g * g - 2.0 * g * c).powf(1.5))
}
/// Draine (2003) phase function.
fn draine(g: f64, a: f64, c: f64) -> f64 {
    hg(g, c) * (1.0 + a * c * c) / (1.0 + a * (1.0 + 2.0 * g * g) / 3.0)
}
/// Liquid cloud phase: HG + Draine blend of Jendersie and d'Eon (2023), droplet diameter d (um),
/// with every asymmetry scaled by `gs` (multiple-scattering octaves). clouds README, Lighting.
fn phase_liquid(d: f64, c: f64, gs: f64) -> f64 {
    let g_hg = (-0.099_056_7 / (d - 1.671_54)).exp();
    let g_d = (-2.206_79 / (d + 3.910_29) - 0.428_934).exp();
    let a = (3.624_89 - 8.292_88 / (d + 5.528_25)).exp();
    let w = (-0.599_085 / (d - 0.641_583) - 0.665_888).exp();
    (1.0 - w) * hg(g_hg * gs, c) + w * draine(g_d * gs, a, c)
}

impl Clouds {
    fn sigma(&self, p: DVec3, fp: f64) -> (f64, f64) {
        let s = cloud_density(p, self.dt_s, fp, &self.p, &self.snap, &self.noise);
        (s.sigma_t_per_m as f64, s.ice_fraction as f64)
    }

    /// t range of a ray inside the shell (spherical approximation about the local up).
    fn shell_range(&self, o: DVec3, d: DVec3, t_max: f64) -> Option<(f64, f64)> {
        let (_, _, h0) = ecef_to_geodetic(o);
        let r0 = o.length();
        let mu = d.dot(o / r0);
        let hit = |h: f64| -> Option<(f64, f64)> {
            let r = r0 - h0 + h;
            let disc = r0 * r0 * (mu * mu - 1.0) + r * r;
            if disc < 0.0 {
                return None;
            }
            let s = disc.sqrt();
            Some((-r0 * mu - s, -r0 * mu + s))
        };
        let (_, t_hi) = hit(self.h_hi)?; // eye is below the top
        let t_end = t_hi.min(t_max).min(160_000.0);
        let t_start = match hit(self.h_lo) {
            Some((a, b)) if h0 < self.h_lo => {
                if b <= 0.0 {
                    0.0
                } else if a > 0.0 {
                    a
                } else {
                    b
                }
            }
            _ => 0.0,
        };
        // A ray that dips below the bottom and comes back would re-enter; ignored (rays from
        // the valley floor below the shell only cross it once going up).
        (t_end > t_start).then_some((t_start, t_end))
    }

    /// Cloud optical depth towards the sun from p (exponentially growing segments to 6.35 km).
    fn tau_sun(&self, p: DVec3, sun: DVec3) -> f64 {
        let mut tau = 0.0;
        let mut x = 0.0;
        for k in 0..7 {
            let l = 50.0 * (1u32 << k) as f64;
            let (s, _) = self.sigma(p + sun * (x + 0.5 * l), l);
            tau += s * l;
            x += l;
        }
        tau
    }

    /// Cloud transmittance of the direct sun at a surface point: march through the shell.
    pub fn sun_transmittance(&self, p: DVec3, sun: DVec3) -> f64 {
        if !self.enabled {
            return 1.0;
        }
        let Some((a, b)) = self.shell_range(p, sun, 1e9) else { return 1.0 };
        let n = 40;
        let dt = (b - a) / n as f64;
        let mut tau = 0.0;
        for k in 0..n {
            let (s, _) = self.sigma(p + sun * (a + (k as f64 + 0.5) * dt), dt.max(100.0));
            tau += s * dt;
        }
        (-tau).exp()
    }

    /// Clouds along a view ray up to t_max: (radiance before aerial perspective, transmittance,
    /// transmittance-weighted mean distance). Energy-conserving step integration (Hillaire
    /// 2016), sun through `AtmoFrame::sun_irr`, Wrenninge octaves with the layer's
    /// `CloudParams::ms_octaves`, sky and ground ambient from isotropic irradiances.
    /// `jit` in [0, 1) shifts the step grid per sample (without it the fixed grid shows as bands).
    #[allow(clippy::too_many_arguments)]
    pub fn march_view(&self, a: &AtmoFrame, o: DVec3, d: DVec3, t_max: f64, pix: f64, sun: DVec3, amb: &Ambient, jit: f64) -> (Rgb, f64, f64) {
        let mut l = [0.0; 3];
        let mut tr = 1.0;
        let (mut tw, mut wsum) = (0.0, 0.0);
        if !self.enabled {
            return (l, tr, 0.0);
        }
        let Some((t0, t1)) = self.shell_range(o, d, t_max) else { return (l, tr, 0.0) };
        let cos_t = d.dot(sun);
        let [oa, ob, oc] = self.p.ms_octaves.map(|x| x as f64);
        let n_oct = self.p.ms_octave_count as usize;
        let d_liq = 2.0 * self.p.r_eff_liquid_um[0] as f64; // land droplets (Han et al. 1994)
        let phase_liq: Vec<f64> = (0..n_oct).map(|n| phase_liquid(d_liq, cos_t, oc.powi(n as i32)).max(0.0)).collect();
        let phase_ice: Vec<f64> = (0..n_oct).map(|n| hg(self.p.ice_g as f64 * oc.powi(n as i32), cos_t)).collect();
        let mut t = (t0 - jit * 4.0 * (0.004 * t0).max(40.0)).max(0.0);
        let mut coarse = true;
        let mut steps = 0;
        while t < t1 && steps < 1200 {
            steps += 1;
            let step_in = (0.004 * t).max(40.0);
            let fp = (pix * t).max(step_in * 0.5);
            let dt = if coarse { 4.0 * step_in } else { step_in };
            let tm = t + 0.5 * dt;
            let p = o + d * tm;
            let (sig, ice) = self.sigma(p, fp);
            if sig <= 0.0 {
                coarse = true;
                t += dt;
                continue;
            }
            if coarse {
                // a long step found cloud: redo it from its start with short steps
                coarse = false;
                continue;
            }
            let e_sun = a.sun_irr(p, sun);
            let tau = self.tau_sun(p, sun);
            let mut s_sun = 0.0;
            for n in 0..n_oct {
                let ph = (1.0 - ice) * phase_liq[n] + ice * phase_ice[n];
                s_sun += oa.powi(n as i32) * (-ob.powi(n as i32) * tau).exp() * ph;
            }
            let up = p.normalize();
            let tau_up = 300.0 * (self.sigma(p + up * 150.0, 150.0).0 + self.sigma(p + up * 450.0, 300.0).0);
            let tau_dn = 300.0 * (self.sigma(p - up * 150.0, 150.0).0 + self.sigma(p - up * 450.0, 300.0).0);
            let ext = (-sig * dt).exp();
            let w = tr * (1.0 - ext);
            for c in 0..3 {
                let amb_c = 0.5 * amb.down[c] * (-tau_up).exp() + 0.5 * amb.up[c] * (-tau_dn).exp();
                // sigma_s = sigma_t: integral of S over the step is S (1 - e^{-sigma dt}) / sigma
                l[c] += w * (e_sun[c] * s_sun + amb_c);
            }
            tw += w * tm;
            wsum += w;
            tr *= ext;
            if tr < 0.005 {
                break;
            }
            t += dt;
        }
        (l, tr, if wsum > 0.0 { tw / wsum } else { 0.0 })
    }
}

/// Isotropic radiances lighting the clouds from above (sky) and below (ground).
pub struct Ambient {
    pub down: Rgb,
    pub up: Rgb,
}

// ------------------------------------------------------------------ the scene

pub struct Scene {
    pub shot: Shot,
    pub t: Terrain,
    pub a: AtmoFrame,
    pub c: Clouds,
    pub sun: DVec3,
    pub eye: DVec3,
    pub fwd: DVec3,
    pub right: DVec3,
    pub upv: DVec3,
    pub stage: u32,
    pub veg: veg::Veg,
    /// Sky radiance map (clear sky + clouds, sun disc excluded) in the eye's ENU frame,
    /// azimuth x elevation, for sky light on surfaces (the camera-local sky of
    /// lighting-gi Decision 2 / atmosphere's SH9, here unreduced).
    pub sky_map: Vec<Rgb>,
    pub amb: Ambient,
    pub sun_radius: f64,
    /// S15_DEBUG=1: terrain pixels show (sun visibility, cloud transmittance, blocked sky).
    pub debug: bool,
}

const MAP_W: usize = 256;
const MAP_H: usize = 128;

pub struct Timers {
    pub primary: AtomicU64,
    pub sun_vis: AtomicU64,
    pub sky_vis: AtomicU64,
    pub air: AtomicU64,
    pub clouds_view: AtomicU64,
    pub clouds_shadow: AtomicU64,
    pub veg: AtomicU64,
}
impl Timers {
    fn new() -> Self {
        Timers {
            primary: AtomicU64::new(0),
            sun_vis: AtomicU64::new(0),
            sky_vis: AtomicU64::new(0),
            air: AtomicU64::new(0),
            clouds_view: AtomicU64::new(0),
            clouds_shadow: AtomicU64::new(0),
            veg: AtomicU64::new(0),
        }
    }
}
fn add(t: &AtomicU64, since: Instant) {
    t.fetch_add(since.elapsed().as_nanos() as u64, Ordering::Relaxed);
}

pub fn data_dir() -> PathBuf {
    std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into())
}

impl Scene {
    pub fn new(shot: Shot, stage: u32, clouds_on: bool) -> Scene {
        let t0 = Instant::now();
        let t = Terrain::open_default().expect("terrain pages");
        eprintln!("terrain pages loaded in {:.1} s", t0.elapsed().as_secs_f64());
        let (lat, lon) = (shot.spot.0.to_radians(), shot.spot.1.to_radians());
        let ground = terrain_h(&t, lat, lon, 30);
        let eye = geodetic_to_ecef(lat, lon, ground + EYE_HEIGHT_M);
        let up = normal_from_geodetic(lat, lon);
        let b = enu_basis(up);
        let (yaw, pitch) = (shot.yaw_deg.to_radians(), shot.pitch_deg.to_radians());
        let fwd = (b.x_axis * (yaw.sin() * pitch.cos()) + b.y_axis * (yaw.cos() * pitch.cos()) + b.z_axis * pitch.sin()).normalize();
        let right = fwd.cross(up).normalize();
        let upv = right.cross(fwd).normalize();

        let (y, mo, d, h, mi) = shot.utc;
        let tt = Tt::from_utc(y, mo, d, h, mi, 0.0);
        let sky = SkyState::compute(tt, EarthOrientation::assume_ut1_eq_utc(tt)).expect("ephemeris");
        let sun = sky.sun_dir_from(eye);
        let sun_radius = sky.sun_angular_radius(eye);

        let p = AtmosphereParams::natural_present_slc();
        let m = Model::new(&p);
        let tl = build_transmittance_lut(&p, 512, 128, 500);
        let [mw, mh] = MULTISCATTER_SIZE;
        let (ms, ms_a) = build_multiscatter_lut(&p, &tl, mw as usize, mh as usize, 8, 20);
        let luts = Luts { transmittance: tl, multiscatter: ms, multiscatter_albedo: ms_a };
        let r_eye = m.bottom + (ground + EYE_HEIGHT_M - m.ground_alt);
        let sun_toa = sky.sun_irradiance_toa.map(|v| v as f64);
        let a = AtmoFrame { m, luts, b, eye, r_eye, sun_toa };

        // Clouds: snapshot of the shot's hour, calibrated over a 9 x 9 deg block around the
        // Wasatch exactly as clouds' wasatch_xsection example does.
        let snap_path = data_dir().join(format!("derived/clouds/snapshots/era5-2012-06-25T{:02}.stwc", shot.snapshot_hour));
        let t1 = Instant::now();
        let mut snap = Snapshot::read_file(&snap_path).unwrap_or_else(|e| panic!("{}: {e:?}", snap_path.display()));
        let noise = CloudNoise::new(&layer_seed(NP_WORLD_SEED));
        let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(8);
        calibrate(&mut snap, &noise, 180..217, 976..1013, 2, threads);
        let snap_unix = 1_340_582_400i64 + shot.snapshot_hour as i64 * 3600; // 2012-06-25T00:00Z
        let shot_unix = 1_340_582_400i64 + ((d as i64 - 25) * 24 + h as i64) * 3600 + mi as i64 * 60;
        let dt_s = (shot_unix - snap_unix) as f64;
        // shell: min base / max top of every layer with cover over +-1.5 deg
        let (mut h_lo, mut h_hi) = (f64::MAX, f64::MIN);
        for i in -6..=6 {
            for j in -6..=6 {
                let col = snap.column(shot.spot.0 + i as f64 * 0.25, shot.spot.1 + j as f64 * 0.25);
                for l in col.layers.iter() {
                    if (l.cover > 0.0 || l.cover_lod0 > 0.0) && l.top_m > l.base_m {
                        h_lo = h_lo.min(l.base_m);
                        h_hi = h_hi.max(l.top_m);
                    }
                }
            }
        }
        let enabled = clouds_on && h_hi > h_lo;
        if !enabled {
            h_lo = 0.0;
            h_hi = 1.0;
        }
        eprintln!("clouds: snapshot T{:02}, dt {dt_s} s, shell {h_lo:.0}..{h_hi:.0} m, setup {:.1} s", shot.snapshot_hour, t1.elapsed().as_secs_f64());
        let c = Clouds { snap, noise, p: CloudParams { snapshot: format!("era5-2012-06-25T{:02}", shot.snapshot_hour), ..Default::default() }, dt_s, h_lo, h_hi, enabled };

        let veg = veg::Veg::load(stage);
        let mut s = Scene {
            shot,
            t,
            a,
            c,
            sun,
            eye,
            fwd,
            right,
            upv,
            stage,
            veg,
            sky_map: Vec::new(),
            amb: Ambient { down: [0.0; 3], up: [0.0; 3] },
            sun_radius,
            debug: std::env::var_os("S15_DEBUG").is_some(),
        };
        s.build_sky_map();
        s
    }

    fn map_dir(&self, ix: f64, iy: f64) -> DVec3 {
        let az = 2.0 * PI * ix / MAP_W as f64;
        let el = PI * (iy / MAP_H as f64 - 0.5);
        let b = self.a.b;
        (b.x_axis * (az.sin() * el.cos()) + b.y_axis * (az.cos() * el.cos()) + b.z_axis * el.sin()).normalize()
    }

    pub fn sky_lookup(&self, d: DVec3) -> Rgb {
        let l = self.a.b.transpose() * d;
        let az = l.x.atan2(l.y).rem_euclid(2.0 * PI);
        let el = l.z.clamp(-1.0, 1.0).asin();
        let x = ((az / (2.0 * PI) * MAP_W as f64) as usize).min(MAP_W - 1);
        let y = (((el / PI + 0.5) * MAP_H as f64) as usize).min(MAP_H - 1);
        self.sky_map[y * MAP_W + x]
    }

    fn build_sky_map(&mut self) {
        let t0 = Instant::now();
        // clear sky first, for the clouds' isotropic sky ambient
        let clear: Vec<Rgb> = (0..MAP_W * MAP_H)
            .into_par_iter()
            .map(|i| {
                let d = self.map_dir((i % MAP_W) as f64 + 0.5, (i / MAP_W) as f64 + 0.5);
                self.a.sky(d, self.sun)
            })
            .collect();
        let mut e_down = [0.0; 3];
        for (i, l) in clear.iter().enumerate() {
            let el = PI * (((i / MAP_W) as f64 + 0.5) / MAP_H as f64 - 0.5);
            if el > 0.0 {
                let dw = (2.0 * PI / MAP_W as f64) * (PI / MAP_H as f64) * el.cos();
                for c in 0..3 {
                    e_down[c] += l[c] * el.sin() * dw;
                }
            }
        }
        let up = self.a.b.z_axis;
        let e_sun = self.a.sun_irr(self.eye, self.sun);
        let mu = up.dot(self.sun).max(0.0);
        // ground albedo under the clouds: the atmosphere's regional default (ADR 0016)
        let alb = stw_atmosphere::params::DEFAULT_GROUND_ALBEDO;
        self.amb = Ambient {
            down: e_down.map(|e| e / PI),
            up: [0, 1, 2].map(|c| alb[c] as f64 * (e_sun[c] * mu + e_down[c]) / PI),
        };
        // then clouds over it
        let map: Vec<Rgb> = (0..MAP_W * MAP_H)
            .into_par_iter()
            .map(|i| {
                let (ix, iy) = (i % MAP_W, i / MAP_W);
                let d = self.map_dir(ix as f64 + 0.5, iy as f64 + 0.5);
                let bg = clear[i];
                if d.dot(up) <= 0.0 {
                    return bg;
                }
                let (lc, tc, tcd) = self.c.march_view(&self.a, self.eye, d, 1e9, 2.0 * PI / MAP_W as f64, self.sun, &self.amb, rnd(ix as u32, iy as u32, 0, 31));
                if tc >= 1.0 {
                    return bg;
                }
                let (air, tair) = self.a.segment(d, self.sun, tcd.max(1.0), 24);
                [0, 1, 2].map(|c| lc[c] * tair[c] + tc * bg[c] + (1.0 - tc) * air[c])
            })
            .collect();
        self.sky_map = map;
        eprintln!("sky map {}x{} in {:.1} s; sky irradiance (clear) {:.1?} W/m2", MAP_W, MAP_H, t0.elapsed().as_secs_f64(), e_down);
    }

    /// Radiance leaving a terrain hit towards the eye (before aerial perspective).
    fn shade(&self, hit: &Hit, view: DVec3, fp: f64, key: (u32, u32, u32), tm: &Timers) -> Rgb {
        let (_, n) = self.t.height_at(hit.lat.to_degrees(), hit.lon.to_degrees(), hit.level);
        let up = hit.p.normalize();
        // soft sun: a point of the sun disc per sample
        let r1 = rnd(key.0, key.1, key.2, 11);
        let r2 = rnd(key.0, key.1, key.2, 12);
        let (e1, e2) = ortho(self.sun);
        let rr = self.sun_radius * r1.sqrt();
        let s = (self.sun + e1 * (rr * (2.0 * PI * r2).cos()) + e2 * (rr * (2.0 * PI * r2).sin())).normalize();
        let mu_s = n.dot(s);
        let ts = Instant::now();
        let mut vis = 0.0;
        if mu_s > 0.0 && up.dot(s) > -0.02 {
            let o = hit.p + n * (0.03 + 3e-4 * hit.t);
            if march(&self.t, o, s, 0.0, 150_000.0, fp, 0.002, 0.0008).is_none() {
                vis = 1.0;
            }
        }
        add(&tm.sun_vis, ts);
        let tc = Instant::now();
        let cloud_t = if vis > 0.0 { self.c.sun_transmittance(hit.p, s) } else { 0.0 };
        add(&tm.clouds_shadow, tc);
        let e_sun = self.a.sun_irr(hit.p, s);
        let direct = [0, 1, 2].map(|c| e_sun[c] * vis * cloud_t);

        // sky light: cosine-weighted directions about n, occluded by terrain (lighting-gi
        // Decision 2's horizon integral, by Monte Carlo); blocked rays see sunlit terrain
        // (one bounce, unshadowed, the hit's local up as its normal)
        let tk = Instant::now();
        let (b1, b2) = ortho(n);
        let k_sky = 6;
        let mut sky = [0.0; 3];
        let mut blocked = 0.0;
        for k in 0..k_sky {
            let u1 = rnd(key.0, key.1, key.2, 100 + k);
            let u2 = rnd(key.0, key.1, key.2, 200 + k);
            let r = u1.sqrt();
            let ph = 2.0 * PI * u2;
            let d = (b1 * (r * ph.cos()) + b2 * (r * ph.sin()) + n * (1.0 - u1).max(0.0).sqrt()).normalize();
            let o = hit.p + n * (0.03 + 3e-4 * hit.t);
            let l = match march(&self.t, o, d, 0.0, 30_000.0, fp, 0.01, 0.003) {
                None => self.sky_lookup(d),
                Some(h2) => {
                    blocked += 1.0 / k_sky as f64;
                    let u2v = h2.p.normalize();
                    let e = self.a.sun_irr(h2.p, self.sun);
                    let mu = u2v.dot(self.sun).max(0.0);
                    let alb = self.veg.albedo_hint(self, &h2);
                    [0, 1, 2].map(|c| alb[c] * e[c] * mu / PI)
                }
            };
            for c in 0..3 {
                sky[c] += l[c] / k_sky as f64;
            }
        }
        add(&tm.sky_vis, tk);
        // e_sky = pi * mean(L) for cosine-weighted sampling
        let e_sky = sky.map(|v| v * PI);
        if self.debug {
            // diagnostic: sun visibility, cloud transmittance, fraction of blocked sky rays
            return [vis * 1000.0, cloud_t * 1000.0, blocked * 1000.0];
        }
        let tv = Instant::now();
        let out = self.veg.surface(self, hit, n, view, s, direct, mu_s.max(0.0), e_sky, key);
        add(&tm.veg, tv);
        out
    }

    /// One camera sample: full radiance along the ray.
    pub fn sample(&self, x: f64, y: f64, w: u32, h: u32, key: (u32, u32, u32), tm: &Timers) -> Rgb {
        let th = (0.5 * self.shot.vfov_deg.to_radians()).tan();
        let aspect = w as f64 / h as f64;
        let sx = (2.0 * x / w as f64 - 1.0) * th * aspect;
        let sy = (1.0 - 2.0 * y / h as f64) * th;
        let d = (self.fwd + self.right * sx + self.upv * sy).normalize();
        let pix = 2.0 * th / h as f64;
        let tp = Instant::now();
        let hit = march(&self.t, self.eye, d, 0.05, 250_000.0, 0.0, pix, 0.0004);
        add(&tm.primary, tp);
        let (bg, t_end) = match &hit {
            Some(hh) => {
                let lsurf = self.shade(hh, -d, pix * hh.t, key, tm);
                let ta = Instant::now();
                let (air, tr) = self.a.segment(d, self.sun, hh.t, 40);
                add(&tm.air, ta);
                ([0, 1, 2].map(|c| lsurf[c] * tr[c] + air[c]), hh.t)
            }
            None => {
                let ta = Instant::now();
                let mut l = self.a.sky(d, self.sun);
                // sun disc (celestial limb darkening) through the air
                let cth = d.dot(self.sun).clamp(-1.0, 1.0);
                let th_ = cth.acos();
                if th_ < self.sun_radius {
                    let sr = th_.sin() / self.sun_radius.sin();
                    let mu = (1.0 - sr * sr).max(0.0).sqrt();
                    let rad = stw_celestial::solar::sun_disc().radiance(mu);
                    let tt = self.a.t_top(d);
                    for c in 0..3 {
                        l[c] += rad[c] * tt[c];
                    }
                }
                add(&tm.air, ta);
                (l, 1e9)
            }
        };
        let tc = Instant::now();
        let (lc, tcl, tcd) = self.c.march_view(&self.a, self.eye, d, t_end, pix, self.sun, &self.amb, rnd(key.0, key.1, key.2, 31));
        let out = if tcl < 1.0 {
            let (air, tair) = self.a.segment(d, self.sun, tcd.max(1.0), 24);
            [0, 1, 2].map(|c| lc[c] * tair[c] + tcl * bg[c] + (1.0 - tcl) * air[c])
        } else {
            bg
        };
        add(&tm.clouds_view, tc);
        out
    }
}

pub fn ortho(n: DVec3) -> (DVec3, DVec3) {
    let a = if n.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
    let b1 = n.cross(a).normalize();
    (b1, n.cross(b1))
}

// ------------------------------------------------------------------ commands

fn arg(a: &[String], name: &str) -> Option<String> {
    a.iter().position(|x| x == name).and_then(|i| a.get(i + 1).cloned())
}

fn out_dir() -> PathBuf {
    let d = data_dir().join("spikes/s15");
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn cmd_probe() {
    let t = Terrain::open_default().expect("terrain");
    println!("spot,lat,lon,ground_m,data_level,dist_tp_km,bearing_tp,elev_tp_deg,tp_visible");
    let mut cands = vec![SPOT];
    for lat in [40.590, 40.5955, 40.6005, 40.606, 40.612, 40.62] {
        for lon in [-111.826, -111.8215, -111.815, -111.805, -111.795] {
            cands.push((lat, lon));
        }
    }
    let tp_h = terrain_h(&t, TWIN_PEAKS.0.to_radians(), TWIN_PEAKS.1.to_radians(), 26);
    let tp = geodetic_to_ecef(TWIN_PEAKS.0.to_radians(), TWIN_PEAKS.1.to_radians(), tp_h + 5.0);
    for (i, &(la, lo)) in cands.iter().enumerate() {
        let (lr, or) = (la.to_radians(), lo.to_radians());
        let g = terrain_h(&t, lr, or, 28);
        let eye = geodetic_to_ecef(lr, or, g + EYE_HEIGHT_M);
        let v = tp - eye;
        let dist = v.length();
        let up = normal_from_geodetic(lr, or);
        let elev = (v.normalize().dot(up)).asin().to_degrees();
        let vis = march(&t, eye, v.normalize(), 1.0, dist - 5.0, 0.0, 0.0005, 0.0004).is_none();
        println!("{i},{la},{lo},{g:.1},{},{:.2},{:.1},{:.2},{vis}", data_level(&t, lr, or), dist / 1e3, bearing((la, lo), TWIN_PEAKS), elev);
    }
    // west-east profile through the spot (for the foreground and the bench)
    println!("profile lon,ground_m,data_level");
    for k in 0..=40 {
        let lo = -111.83 + k as f64 * 0.003;
        let g = terrain_h(&t, SPOT.0.to_radians(), lo.to_radians(), 24);
        println!("{lo:.3},{g:.1},{}", data_level(&t, SPOT.0.to_radians(), lo.to_radians()));
    }
    // cloud columns per hour over the spot and Twin Peaks
    println!("hour,where,layer,cover,cover_lod0,base_m,top_m,wp_g_m2,ice");
    for hour in 0..24u32 {
        let p = data_dir().join(format!("derived/clouds/snapshots/era5-2012-06-25T{hour:02}.stwc"));
        let Ok(s) = Snapshot::read_file(&p) else { continue };
        for (wname, (la, lo)) in [("spot", SPOT), ("tp", TWIN_PEAKS), ("e30km", (40.60, -111.47))] {
            let col = s.column(la, lo);
            for (li, l) in col.layers.iter().enumerate() {
                println!("{hour},{wname},{li},{:.3},{:.3},{:.0},{:.0},{:.1},{:.2}", l.cover, l.cover_lod0, l.base_m, l.top_m, l.water_path_g_m2, l.ice_fraction);
            }
        }
    }
    // sun per shot
    for s in shots() {
        let (y, mo, d, h, mi) = s.utc;
        let tt = Tt::from_utc(y, mo, d, h, mi, 0.0);
        let sky = SkyState::compute(tt, EarthOrientation::assume_ut1_eq_utc(tt)).unwrap();
        let eye = geodetic_to_ecef(SPOT.0.to_radians(), SPOT.1.to_radians(), 1400.0);
        let (az, el) = stw_celestial::az_el(SPOT.0.to_radians(), SPOT.1.to_radians(), eye, sky.sun.pos_ecef);
        println!("shot {} utc {:?} sun az {:.2} el {:.2} yaw {:.2}", s.name, s.utc, az.to_degrees(), el.to_degrees(), s.yaw_deg);
    }
    for hm in [(12, 30), (13, 0), (13, 30), (14, 0), (22, 0), (23, 0), (23, 30), (0, 30), (1, 0), (1, 30)] {
        let day = if hm.0 < 6 { 26 } else { 25 };
        let tt = Tt::from_utc(2012, 6, day, hm.0, hm.1, 0.0);
        let sky = SkyState::compute(tt, EarthOrientation::assume_ut1_eq_utc(tt)).unwrap();
        let eye = geodetic_to_ecef(SPOT.0.to_radians(), SPOT.1.to_radians(), 1400.0);
        let (az, el) = stw_celestial::az_el(SPOT.0.to_radians(), SPOT.1.to_radians(), eye, sky.sun.pos_ecef);
        println!("sun 2012-06-{day} {:02}:{:02}Z az {:.1} el {:.1}", hm.0, hm.1, az.to_degrees(), el.to_degrees());
    }
}

fn cmd_render(a: &[String]) {
    let name = a.get(1).cloned().unwrap_or_else(|| "hero".into());
    let shot = shots().into_iter().find(|s| s.name == name).expect("unknown shot");
    let w: u32 = arg(a, "--w").and_then(|s| s.parse().ok()).unwrap_or(1920);
    let h: u32 = arg(a, "--h").and_then(|s| s.parse().ok()).unwrap_or(1080);
    let spp: u32 = arg(a, "--spp").and_then(|s| s.parse().ok()).unwrap_or(4);
    let stage: u32 = arg(a, "--stage").and_then(|s| s.parse().ok()).unwrap_or(1);
    let clouds = !a.iter().any(|x| x == "--no-clouds");
    let tag = arg(a, "--tag").unwrap_or_else(|| format!("{name}-s{stage}"));
    let t_setup = Instant::now();
    let sc = Scene::new(shot.clone(), stage, clouds);
    let setup_s = t_setup.elapsed().as_secs_f64();
    let tm = Timers::new();
    let t0 = Instant::now();
    let rows: Vec<Vec<f32>> = (0..h)
        .into_par_iter()
        .map(|y| {
            let mut row = Vec::with_capacity(w as usize * 3);
            for x in 0..w {
                let mut acc = [0.0; 3];
                for s in 0..spp {
                    let (jx, jy) = if spp == 1 { (0.5, 0.5) } else { (rnd(x, y, s, 1), rnd(x, y, s, 2)) };
                    let l = sc.sample(x as f64 + jx, y as f64 + jy, w, h, (x, y, s), &tm);
                    for c in 0..3 {
                        acc[c] += l[c] / spp as f64;
                    }
                }
                row.extend(acc.iter().map(|&v| v as f32));
            }
            if y % 60 == 0 {
                eprintln!("row {y}/{h}");
            }
            row
        })
        .collect();
    let wall = t0.elapsed().as_secs_f64();
    let img: Vec<f32> = rows.into_iter().flatten().collect();
    let dir = out_dir();
    let bytes: Vec<u8> = img.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(dir.join(format!("{tag}.rgbf32")), bytes).unwrap();
    let ms = |t: &AtomicU64| t.load(Ordering::Relaxed) as f64 / 1e9;
    let (lat, lon) = (shot.spot.0.to_radians(), shot.spot.1.to_radians());
    let ground = terrain_h(&sc.t, lat, lon, 30);
    let (saz, sel) = {
        let l = sc.a.b.transpose() * sc.sun;
        (l.x.atan2(l.y).to_degrees().rem_euclid(360.0), l.z.asin().to_degrees())
    };
    let side = serde_json::json!({
        "shot": shot.name, "tag": tag, "stage": stage, "width": w, "height": h, "spp": spp,
        "spot_lat_lon": [shot.spot.0, shot.spot.1], "ground_ellipsoidal_m": ground, "eye_height_m": EYE_HEIGHT_M,
        "data_level_at_spot": data_level(&sc.t, lat, lon),
        "utc": format!("{:04}-{:02}-{:02}T{:02}:{:02}:00Z", shot.utc.0, shot.utc.1, shot.utc.2, shot.utc.3, shot.utc.4),
        "sun_az_el_deg": [saz, sel], "yaw_deg": shot.yaw_deg, "pitch_deg": shot.pitch_deg, "vfov_deg": shot.vfov_deg,
        "clouds": {"enabled": sc.c.enabled, "snapshot": sc.c.p.snapshot, "dt_s": sc.c.dt_s, "shell_m": [sc.c.h_lo, sc.c.h_hi], "world_seed": format!("{NP_WORLD_SEED:#x}")},
        "seeds": {"s15_jitter": format!("{S15_SEED:#x}"), "terrain_world_seed": format!("{:#x}", stw_terrain::height::WORLD_SEED)},
        "atmosphere": "natural_present_slc (AOD 0.082), CPU LUTs 512x128 / 64x32x2",
        "units": "linear Rec.709 radiance W m^-2 sr^-1, f32 LE, row-major RGB",
        "veg": sc.veg.describe(),
        "seconds": {"setup": setup_s, "render_wall": wall, "cores": rayon::current_num_threads(),
            "cpu_s": {"terrain_primary": ms(&tm.primary), "terrain_sun_visibility": ms(&tm.sun_vis), "sky_light_occlusion": ms(&tm.sky_vis),
                      "atmosphere": ms(&tm.air), "clouds_view_incl_ap": ms(&tm.clouds_view), "cloud_shadows": ms(&tm.clouds_shadow), "surface_materials": ms(&tm.veg)}},
    });
    std::fs::write(dir.join(format!("{tag}.json")), serde_json::to_string_pretty(&side).unwrap()).unwrap();
    println!("{}", serde_json::to_string_pretty(&side).unwrap());
}

fn cmd_display(a: &[String]) {
    use stw_camera_optics::exposure::{ExposureProgram, HIST_BINS, hist_bin, metered_luminance};
    use stw_camera_optics::pass::{COLOR_DISPLAY, COLOR_HDR};
    use stw_camera_optics::photometry::luminance;
    use stw_camera_optics::{CameraObserver, CameraOptics, Observer, ViewParams};
    let tag = a.get(1).cloned().expect("tag");
    let dir = out_dir();
    let side: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join(format!("{tag}.json"))).unwrap()).unwrap();
    let (w, h) = (side["width"].as_u64().unwrap() as u32, side["height"].as_u64().unwrap() as u32);
    let raw = std::fs::read(dir.join(format!("{tag}.rgbf32"))).unwrap();
    let img: Vec<f32> = raw.chunks(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
    // meter: camera-optics' histogram and metered average (5th to 95th percentile)
    let mut hist = vec![0u32; HIST_BINS];
    for p in img.chunks(3) {
        hist[hist_bin(luminance([p[0] as f64, p[1] as f64, p[2] as f64]))] += 1;
    }
    let metered = metered_luminance(&hist, 0.05, 0.95).unwrap();
    let ev: f64 = arg(a, "--ev").and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let prog = ExposureProgram { compensation_ev: ev, ..ExposureProgram::handheld() };
    let settings = prog.settings_for(metered);
    let mut cam = CameraObserver::new(settings);
    cam.seed = S15_SEED;
    let obs = Observer::Camera(cam);
    let pre = obs.pre_exposure();
    // S15_SOFTWARE=1: llvmpipe (same SPIR-V, no GPU, so no gpu-lock), like optics-demo STW_SOFTWARE
    let gpu = if std::env::var_os("S15_SOFTWARE").is_some() {
        stw_render_core::GpuContext::new(&stw_render_core::ContextDesc::software()).expect("llvmpipe")
    } else {
        stw_render_core::GpuContext::headless().expect("gpu")
    };
    let mut graph = stw_render_core::FrameGraph::new(&gpu, 16);
    graph.import_texture(COLOR_HDR, stw_camera_optics::demo::create_color_hdr(&gpu, w, h));
    let mut optics = CameraOptics::new(&gpu, &mut graph, w, h);
    let view = ViewParams { forward: [0.0, 0.0, -1.0], right: [1.0, 0.0, 0.0], up: [0.0, 1.0, 0.0], fov_y_deg: side["vfov_deg"].as_f64().unwrap() };
    let half: Vec<half::f16> = img
        .chunks(3)
        .flat_map(|p| [p[0], p[1], p[2], 1.0].map(|v| half::f16::from_f32(if v.is_finite() { (v as f64 * pre).min(65_000.0) as f32 } else { 0.0 })))
        .collect();
    gpu.queue.write_texture(
        graph.resources().texture(COLOR_HDR).as_image_copy(),
        bytemuck::cast_slice(&half),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 8), rows_per_image: Some(h) },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    optics.set_frame(&gpu, &obs, &view, pre, 0);
    graph.run_frame(&gpu).expect("frame");
    graph.finish(&gpu);
    let rgba = stw_camera_optics::demo::read_display(&gpu, graph.resources().texture(COLOR_DISPLAY));
    for e in gpu.take_errors() {
        eprintln!("wgpu error: {e}");
    }
    let out_tag = if ev != 0.0 { format!("{tag}-ev{ev:+}") } else { tag.clone() };
    let rgb: Vec<u8> = rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    let im = image::RgbImage::from_raw(w, h, rgb).unwrap();
    im.save(dir.join(format!("{out_tag}.png"))).unwrap();
    let mut jf = std::fs::File::create(dir.join(format!("{out_tag}.jpg"))).unwrap();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jf, 88).encode_image(&im).unwrap();
    let sj = serde_json::json!({"tag": out_tag, "metered_cd_m2": metered, "f_number": settings.f_number, "shutter_s": settings.shutter_s, "iso": settings.iso, "ev100": settings.ev100(), "pre_exposure": pre, "compensation_ev": ev, "observer": "camera-optics CameraObserver (handheld program, vignetting, sensor noise)"});
    std::fs::write(dir.join(format!("{out_tag}.display.json")), serde_json::to_string_pretty(&sj).unwrap()).unwrap();
    println!("{sj}");
}

/// Fraction of the view's ground (a 10 x 20 km box from the spot to the crest) in direct sun
/// after cloud shadows, for choosing the shot time: `s15 cloudtest <day> <hour> <min> <snapshot hour>`.
fn cmd_cloudtest(a: &[String]) {
    let g = |i: usize, d: u32| a.get(i).and_then(|x| x.parse().ok()).unwrap_or(d);
    let shot = Shot { name: "test", spot: SPOT, utc: (2012, 6, g(1, 25), g(2, 23), g(3, 30)), snapshot_hour: g(4, 23), yaw_deg: 95.0, pitch_deg: 5.0, vfov_deg: 40.0 };
    let sc = Scene::new(shot, 1, true);
    let (mut lit, mut n, mut lit_near) = (0.0, 0.0, 0.0);
    let mut rows = Vec::new();
    for iy in 0..10 {
        let mut row = String::new();
        for ix in 0..20 {
            let lat = SPOT.0 - 0.045 + 0.009 * iy as f64;
            let lon = SPOT.1 + 0.006 * ix as f64;
            let (lr, or) = (lat.to_radians(), lon.to_radians());
            let p = geodetic_to_ecef(lr, or, terrain_h(&sc.t, lr, or, 18) + 1.0);
            let ts = sc.c.sun_transmittance(p, sc.sun);
            lit += ts;
            n += 1.0;
            if ix < 3 && (4..=6).contains(&iy) {
                lit_near += ts / 9.0;
            }
            row.push(if ts > 0.7 { '#' } else if ts > 0.3 { '+' } else { '.' });
        }
        rows.push(row);
    }
    for r in rows.iter().rev() {
        println!("{r}");
    }
    println!("utc {:?} snapshot T{:02}: mean sun transmittance over the view box {:.2}, at the spot {:.2}", sc.shot.utc, sc.shot.snapshot_hour, lit / n, lit_near);
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(|s| s.as_str()) {
        Some("probe") => cmd_probe(),
        Some("render") => cmd_render(&a),
        Some("display") => cmd_display(&a),
        Some("cloudtest") => cmd_cloudtest(&a),
        _ => eprintln!("usage: s15 probe | render <shot> [--w --h --spp --stage --no-clouds --tag] | display <tag> [--ev E]"),
    }
}
