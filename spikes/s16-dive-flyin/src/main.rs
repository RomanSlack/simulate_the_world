//! Spike S16, the Dive fly-in: S15's composition ("standing in the valley") flown from 10,000 km
//! down to the valley floor as a video.
//!
//! Same rules as S15: every element is evaluated through the published CPU interface (or CPU
//! reference path) of the layer that owns it, at f64, on the CPU; only the observer
//! (`camera-optics`) runs through wgpu (llvmpipe with S16_SOFTWARE=1). What S16 adds to S15 so
//! the camera can leave the valley floor (all listed in the README):
//!
//! - a camera path (monotone cubic in log height above the spot, pitch, heading, FOV);
//! - the atmosphere sphere fixed at the spot (S15's mapping, independent of the eye), ray
//!   segments clipped to its top, and space views through `sky_radiance` (which handles them);
//! - terrain rays that start above the highest terrain jump straight down to it;
//! - clouds seen from above their shell, a cloud shell per frame sized to the visible horizon;
//! - sky light for surfaces far from the spot from a clear-sky table over local sun elevation
//!   (S15's camera-local sky map near the spot);
//! - water: the ocean at the EGM2008 geoid and the Great Salt Lake at water-lakes' Natural
//!   Present level, shaded with `stw-ocean`'s Cox-Munk glint BRDF and deep-water upwelling;
//! - S15's Wasatch surface materials only near the spot, the atmosphere's grey default beyond.
//!
//! ```text
//! s16 render  --tag T [--w W --h H --fps F --dur S --from A --to B --stride K --spp N --sky-rays R]
//!             HDR frames (f16 RGB) to $STW_DATA/spikes/s16/<T>/f#####.rgbh + .json; skips existing
//! s16 display --tag T [--fps F --ev E]   metering smoothed over time, camera-optics observer -> PNG
//! s16 path    [--fps F --dur S]           print the camera path (CSV)
//! ```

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
use stw_planet_shape::{ecef_to_geodetic, enu_basis, geodetic_to_ecef, geoid_n, normal_from_geodetic, normal_to_key};
use stw_terrain::Terrain;
use stw_terrain::height::page_finest_m;

pub type Rgb = [f64; 3];
const PI: f64 = std::f64::consts::PI;

/// Broads Fork Twin Peaks summit (terrain::view::TWIN_PEAKS, lidar maximum).
pub const TWIN_PEAKS: (f64, f64) = stw_terrain::view::TWIN_PEAKS;
/// Above this ellipsoidal height no terrain can be hit (Denali 6,190 m and Pico de Orizaba
/// 5,636 m can be on screen from orbit), so rays jump straight down to it.
const H_TERRAIN_MAX: f64 = 6_500.0;
/// Seed of every jitter and Monte Carlo direction in this spike (recorded in the sidecar).
const S16_SEED: u32 = 0x5316_0001;
const EYE_HEIGHT_M: f64 = 1.7;
/// S15's standing spot (the end of the flight) and its time.
pub const SPOT: (f64, f64) = (40.6005, -111.8215);
const UTC: (i32, u32, u32, u32, u32) = (2012, 6, 25, 1, 30);
const SNAPSHOT_HOUR: u32 = 1;
/// Great Salt Lake Natural Present level, 4,207 ft = 1,282.3 m orthometric (water-lakes
/// Decision 1), applied inside a box around the lake.
const GSL_LEVEL_ORTHO: f64 = 1_282.3;
const GSL_BOX: (f64, f64, f64, f64) = (40.65, 41.75, -113.15, -111.85);
/// Wind for the water surfaces (no ocean state yet: ocean-0004): 5 m/s from the west.
const WATER_WIND: [f32; 2] = [5.0, 0.0];
const N_WATER: f32 = 1.34;
/// Chlorophyll for the deep-water colour (no climatology yet: ocean-0004), mg m^-3.
const WATER_CHL: f64 = 0.1;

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
    let h = hash(a ^ hash(b ^ hash(c ^ hash(d ^ S16_SEED))));
    (h >> 8) as f64 / (1u32 << 24) as f64
}

fn smooth(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ------------------------------------------------------------------ camera path

/// Monotone cubic (Fritsch-Carlson) through (xs, ys), xs increasing; clamped outside.
fn pchip(xs: &[f64], ys: &[f64], x: f64) -> f64 {
    let n = xs.len();
    if x <= xs[0] {
        return ys[0];
    }
    if x >= xs[n - 1] {
        return ys[n - 1];
    }
    let d: Vec<f64> = (0..n - 1).map(|i| (ys[i + 1] - ys[i]) / (xs[i + 1] - xs[i])).collect();
    let mut m = vec![0.0; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for i in 1..n - 1 {
        m[i] = if d[i - 1] * d[i] <= 0.0 {
            0.0
        } else {
            let (h0, h1) = (xs[i] - xs[i - 1], xs[i + 1] - xs[i]);
            let (w1, w2) = (2.0 * h1 + h0, h1 + 2.0 * h0);
            (w1 + w2) / (w1 / d[i - 1] + w2 / d[i])
        };
    }
    let i = (0..n - 1).find(|&i| x < xs[i + 1]).unwrap();
    let h = xs[i + 1] - xs[i];
    let t = (x - xs[i]) / h;
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * ys[i] + (t3 - 2.0 * t2 + t) * h * m[i] + (-2.0 * t3 + 3.0 * t2) * ys[i + 1] + (t3 - t2) * h * m[i + 1]
}

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub t: f64,
    pub agl: f64,
    /// Horizontal offset of the eye from the spot along the heading (m); S16b only.
    pub horiz: f64,
    pub heading: f64,
    pub pitch: f64,
    pub vfov: f64,
}

/// The flight, for a total duration `dur` (s). Height above the spot's ground falls from
/// 10^7 m to S15's 1.7 m eye, log-linear in the middle with eased ends and holds at both
/// ends (the preview's 15.4 s timing scales to any duration). Looking straight down from
/// orbit (north up), turning to face Twin Peaks while still looking down, then pitching up
/// through the descent to S15's hero framing (yaw to Twin Peaks, pitch +5, 40 deg FOV).
pub fn pose(t: f64, dur: f64) -> Pose {
    let s = dur / 15.4;
    let x_end = EYE_HEIGHT_M.log10();
    let tk: Vec<f64> = [0.0, 0.8, 4.0, 8.4, 12.4, 13.9, 15.4].iter().map(|v| v * s).collect();
    let xk = [7.0, 7.0, 5.0, 3.0, 1.0, x_end, x_end];
    let x = pchip(&tk, &xk, t);
    let tp_yaw = bearing(SPOT, TWIN_PEAKS);
    let pitch = pchip(&[x_end, 1.0, 2.0, 3.0, 3.5, 4.0, 4.3, 5.3, 7.0], &[5.0, 4.0, 1.0, -10.0, -22.0, -55.0, -70.0, -90.0, -90.0], x);
    let heading = pchip(&[x_end, 4.3, 5.5, 7.0], &[tp_yaw, tp_yaw, 0.0, 0.0], x);
    let vfov = pchip(&[x_end, 1.5, 3.5, 7.0], &[40.0, 40.0, 60.0, 60.0], x);
    Pose { t, agl: 10f64.powf(x), horiz: 0.0, heading, pitch, vfov }
}

/// S16b, below the valley floor: from the hero pose (eye 1.7 m, pitch +5) tilt down to
/// -60 deg over `S16B_TILT_S`, then descend along the view ray towards the ground point it
/// looks at, log-uniform in distance from 1.96 m (S10 takes over during the dissolve; the
/// montage timeline is in `s16b_montage.py`, which uses the same constants).
pub const S16B_TILT_S: f64 = 2.5;
pub const S16B_PITCH: f64 = -60.0;
pub const S16B_D0: f64 = 1.96;
pub const S16B_D1: f64 = 0.01;
pub const S16B_DESCENT_S: f64 = 5.5;
pub fn pose_tilt(t: f64) -> Pose {
    let tp_yaw = bearing(SPOT, TWIN_PEAKS);
    let u = (t / S16B_TILT_S).clamp(0.0, 1.0);
    let ease = u * u * (3.0 - 2.0 * u);
    let pitch = 5.0 + (S16B_PITCH - 5.0) * ease;
    if t <= S16B_TILT_S {
        return Pose { t, agl: EYE_HEIGHT_M, horiz: 0.0, heading: tp_yaw, pitch, vfov: 40.0 };
    }
    let e = (-S16B_PITCH).to_radians();
    let d = S16B_D0 * (S16B_D1 / S16B_D0).powf((t - S16B_TILT_S) / S16B_DESCENT_S);
    let target = EYE_HEIGHT_M / e.tan();
    Pose { t, agl: d * e.sin(), horiz: target - d * e.cos(), heading: tp_yaw, pitch: S16B_PITCH, vfov: 40.0 }
}

/// Initial bearing (deg from north) from a to b, both (lat, lon) degrees.
pub fn bearing(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (p1, p2) = (a.0.to_radians(), b.0.to_radians());
    let dl = (b.1 - a.1).to_radians();
    let y = dl.sin() * p2.cos();
    let x = p1.cos() * p2.sin() - p1.sin() * p2.cos() * dl.cos();
    y.atan2(x).to_degrees().rem_euclid(360.0)
}

// ------------------------------------------------------------------ terrain and water

/// Height (ellipsoidal m) of the terrain surface at vertex level `level` (S15's `terrain_h`:
/// `Terrain::height_at` minus its normal construction).
pub fn terrain_h(t: &Terrain, lat: f64, lon: f64, level: u8) -> f64 {
    let n = normal_from_geodetic(lat, lon);
    let (k, frac) = normal_to_key(n, 32);
    let (i, j) = (k.i as u64, k.j as u64);
    let key = t.page_for(k.face, i, j, level);
    let page = t.store.get(key).unwrap();
    t.eval(&page, page_finest_m(key), k.face, i, j, frac, level, 0.0).h_rel
}

/// Solid or water surface: (ellipsoidal height, is water). The ocean is the EGM2008 geoid
/// wherever terrain is below it (or within 1 m: Copernicus stores the sea as 0 m); the Great
/// Salt Lake is a level inside its box. Continuous across the shoreline by construction.
pub fn surface_h(t: &Terrain, lat: f64, lon: f64, level: u8) -> (f64, bool) {
    let h = terrain_h(t, lat, lon, level);
    if h < 120.0 {
        let n = geoid_n(lat, lon);
        if h < n + 1.0 {
            return (h.max(n), true);
        }
    }
    if h < 1_300.0 {
        let (la, lo) = (lat.to_degrees(), lon.to_degrees());
        if la > GSL_BOX.0 && la < GSL_BOX.1 && lo > GSL_BOX.2 && lo < GSL_BOX.3 {
            let lvl = GSL_LEVEL_ORTHO + geoid_n(lat, lon);
            if h < lvl {
                return (lvl, true);
            }
        }
    }
    (h, false)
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
    pub water: bool,
}

/// S15's ray march (step 0.6 x height above the surface, at least `min_rel` x t, bisection
/// refine), plus: above `H_TERRAIN_MAX` the ray jumps to that height in one step (the planar
/// estimate undershoots on a convex planet, so it never passes the surface).
#[allow(clippy::too_many_arguments)]
pub fn march(t: &Terrain, o: DVec3, d: DVec3, t0: f64, tmax: f64, fp0: f64, fp_rate: f64, min_rel: f64) -> Option<Hit> {
    let mut tt = t0;
    let mut prev = t0;
    for _ in 0..6000 {
        let p = o + d * tt;
        let (lat, lon, h) = ecef_to_geodetic(p);
        if h > H_TERRAIN_MAX {
            let mu = d.dot(normal_from_geodetic(lat, lon));
            if mu >= 0.0 {
                return None;
            }
            prev = tt;
            tt += ((h - H_TERRAIN_MAX) / -mu).max(1.0);
            if tt > tmax {
                return None;
            }
            continue;
        }
        let level = level_for(fp0 + fp_rate * tt);
        let (ht, _) = surface_h(t, lat, lon, level);
        let dh = h - ht;
        if dh < 0.0 {
            let (mut a, mut b) = (prev, tt);
            for _ in 0..12 {
                let m = 0.5 * (a + b);
                let pm = o + d * m;
                let (la, lo, hm) = ecef_to_geodetic(pm);
                if hm - surface_h(t, la, lo, level).0 < 0.0 {
                    b = m;
                } else {
                    a = m;
                }
            }
            let p = o + d * b;
            let (lat, lon, h) = ecef_to_geodetic(p);
            let water = surface_h(t, lat, lon, level).1;
            return Some(Hit { t: b, p, lat, lon, h, level, water });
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
/// radius 6,371,300 m at altitude 1,300 m). As in S15 it is placed tangent to the ellipsoid's
/// vertical at the spot (S15's mapping, which did not depend on the eye height), and stays
/// there for the whole flight: atm = B^T (p - C).
pub struct AtmoFrame {
    pub m: Model,
    pub luts: Luts,
    pub b: DMat3,
    pub c: DVec3,
    pub sun_toa: Rgb,
}

impl AtmoFrame {
    pub fn pos(&self, p: DVec3) -> [f64; 3] {
        let l = self.b.transpose() * (p - self.c);
        [l.x, l.y, l.z]
    }
    pub fn dir(&self, d: DVec3) -> [f64; 3] {
        let l = self.b.transpose() * d;
        [l.x, l.y, l.z]
    }
    /// Direct solar irradiance on a plane normal to the sun at world point p (W m^-2).
    pub fn sun_irr(&self, p: DVec3, sun: DVec3) -> Rgb {
        let a = self.pos(p);
        let r = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().max(self.m.bottom);
        let s = self.dir(sun);
        let mu = (a[0] * s[0] + a[1] * s[1] + a[2] * s[2]) / r;
        let tr = self.luts.sun_transmittance(&self.m, r, mu);
        [0, 1, 2].map(|c| tr[c] * self.sun_toa[c])
    }
    /// Clear-air in-scattering and true transmittance along [0, t_max] from `o`: S15's copy of
    /// `model::sky_radiance_parts`' loop (delta-M), with the segment clipped to the top of the
    /// atmosphere and steps dense at both ends (cosine spacing), so one rule serves an eye on
    /// the ground and an eye in orbit. Altitudes below the model's ground are clamped to it.
    pub fn segment(&self, o: DVec3, view: DVec3, sun: DVec3, t_max: f64, steps: usize) -> (Rgb, Rgb) {
        let m = &self.m;
        let po = self.pos(o);
        let v = self.dir(view);
        let s = self.dir(sun);
        let r0 = (po[0] * po[0] + po[1] * po[1] + po[2] * po[2]).sqrt();
        let mut t_start = 0.0;
        if r0 > m.top {
            let mu0 = (po[0] * v[0] + po[1] * v[1] + po[2] * v[2]) / r0;
            let disc = r0 * r0 * (mu0 * mu0 - 1.0) + m.top * m.top;
            if mu0 >= 0.0 || disc < 0.0 {
                return ([0.0; 3], [1.0; 3]);
            }
            t_start = -r0 * mu0 - disc.sqrt();
        }
        if t_start >= t_max {
            return ([0.0; 3], [1.0; 3]);
        }
        let len = t_max - t_start;
        let cos_theta = v[0] * s[0] + v[1] * s[1] + v[2] * s[2];
        let ph_r = rayleigh_phase(cos_theta);
        let ph_m = m.mie_phase(cos_theta);
        let (mut lum, mut thr, mut thr_dm) = ([0.0; 3], [1.0; 3], [1.0; 3]);
        let n = steps as f64;
        let mut t_prev = 0.0;
        for k in 0..steps {
            let t1 = len * 0.5 * (1.0 - (PI * (k as f64 + 1.0) / n).cos());
            let dt = t1 - t_prev;
            let t = t_start + t_prev + 0.5 * dt;
            t_prev = t1;
            let p = [po[0] + v[0] * t, po[1] + v[1] * t, po[2] + v[2] * t];
            let rp = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt().max(m.bottom);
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
    /// Sky radiance along `view` from `eye` (W m^-2 sr^-1), sun disc excluded: the layer's
    /// `sky_radiance`, which also handles an eye above the atmosphere.
    pub fn sky(&self, eye: DVec3, view: DVec3, sun: DVec3) -> Rgb {
        let l = sky_radiance(&self.m, &self.luts, self.pos(eye), self.dir(view), self.dir(sun), 96);
        [0, 1, 2].map(|c| l[c] * self.sun_toa[c])
    }
    /// Transmittance from `eye` to space along `view` (the eye clamped to the top).
    pub fn t_top(&self, eye: DVec3, view: DVec3) -> Rgb {
        let p = self.pos(eye);
        let v = self.dir(view);
        let r = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        let mu = (p[0] * v[0] + p[1] * v[1] + p[2] * v[2]) / r;
        self.luts.transmittance(&self.m, r.min(self.m.top), mu)
    }
}

// ------------------------------------------------------------------ clouds

pub struct Clouds {
    pub snap: Snapshot,
    pub noise: CloudNoise,
    pub p: CloudParams,
    pub dt_s: f64,
}

/// Height shell (ellipsoidal m) holding every cloud layer within view.
#[derive(Clone, Copy, Debug)]
pub struct Shell {
    pub lo: f64,
    pub hi: f64,
    pub on: bool,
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

    /// Shell over the columns within `radius_km` of the spot.
    fn shell(&self, radius_km: f64) -> Shell {
        let rdeg = radius_km / 111.0;
        let step = if rdeg < 3.0 { 0.25 } else { 1.0 };
        let n_lat = (rdeg / step).ceil() as i32;
        let n_lon = ((rdeg / SPOT.0.to_radians().cos()).min(180.0) / step).ceil() as i32;
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for i in -n_lat..=n_lat {
            let la = (SPOT.0 + i as f64 * step).clamp(-89.9, 89.9);
            for j in -n_lon..=n_lon {
                let col = self.snap.column(la, SPOT.1 + j as f64 * step);
                for l in col.layers.iter() {
                    if (l.cover > 0.0 || l.cover_lod0 > 0.0) && l.top_m > l.base_m {
                        lo = lo.min(l.base_m);
                        hi = hi.max(l.top_m);
                    }
                }
            }
        }
        Shell { lo, hi, on: hi > lo }
    }

    /// t range of a ray inside the shell (spherical about the eye's local up), from an eye
    /// below, inside or above it. Rays from above end where they reach the shell bottom.
    fn shell_range(&self, sh: &Shell, o: DVec3, d: DVec3, t_max: f64) -> Option<(f64, f64)> {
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
        let (t_start, t_end) = if h0 >= sh.hi {
            let (a, b) = hit(sh.hi)?;
            if b <= 0.0 {
                return None;
            }
            let start = a.max(0.0);
            let end = match hit(sh.lo) {
                Some((c, _)) if c > start => c,
                _ => b,
            };
            (start, end.min(start + 800_000.0))
        } else {
            let (_, t_hi) = hit(sh.hi)?;
            let start = match hit(sh.lo) {
                Some((a, b)) if h0 < sh.lo => {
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
            (start, t_hi.min(160_000.0))
        };
        let t_end = t_end.min(t_max);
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
    pub fn sun_transmittance(&self, sh: &Shell, p: DVec3, sun: DVec3) -> f64 {
        if !sh.on {
            return 1.0;
        }
        let Some((a, b)) = self.shell_range(sh, p, sun, 1e9) else { return 1.0 };
        let n = 40;
        let dt = (b - a) / n as f64;
        let mut tau = 0.0;
        for k in 0..n {
            let (s, _) = self.sigma(p + sun * (a + (k as f64 + 0.5) * dt), dt.max(100.0));
            tau += s * dt;
        }
        (-tau).exp()
    }
}

/// Isotropic radiances lighting the clouds from above (sky) and below (ground).
#[derive(Clone, Copy)]
pub struct Ambient {
    pub down: Rgb,
    pub up: Rgb,
}

// ------------------------------------------------------------------ far sky table

/// Clear-sky radiance at the model's ground over (cos sun zenith, view elevation, azimuth from
/// the sun), for surfaces and clouds far from the spot, where S15's camera-local sky map (built
/// for the spot's sun elevation) does not apply.
pub struct FarSky {
    data: Vec<Rgb>,
    /// Downward clear-sky irradiance on a horizontal surface per mu bin (W m^-2).
    e_down: Vec<Rgb>,
}
const FS_MU: usize = 28;
const FS_EL: usize = 32;
const FS_AZ: usize = 24;
const FS_MU_MIN: f64 = -0.35;

impl FarSky {
    fn build(a: &AtmoFrame) -> FarSky {
        let r = a.m.bottom + 2.0;
        let data: Vec<Rgb> = (0..FS_MU * FS_EL * FS_AZ)
            .into_par_iter()
            .map(|i| {
                let (im, ie, ia) = (i / (FS_EL * FS_AZ), (i / FS_AZ) % FS_EL, i % FS_AZ);
                let mu = FS_MU_MIN + (1.0 - FS_MU_MIN) * im as f64 / (FS_MU - 1) as f64;
                let el = PI * ((ie as f64 + 0.5) / FS_EL as f64 - 0.5);
                let az = PI * ia as f64 / (FS_AZ - 1) as f64;
                let sun = [(1.0 - mu * mu).max(0.0).sqrt(), 0.0, mu];
                let v = [el.cos() * az.cos(), el.cos() * az.sin(), el.sin()];
                let l = sky_radiance(&a.m, &a.luts, [0.0, 0.0, r], v, sun, 96);
                [0, 1, 2].map(|c| l[c] * a.sun_toa[c])
            })
            .collect();
        let mut e_down = vec![[0.0; 3]; FS_MU];
        for (im, e) in e_down.iter_mut().enumerate() {
            for ie in FS_EL / 2..FS_EL {
                let el = PI * ((ie as f64 + 0.5) / FS_EL as f64 - 0.5);
                for ia in 0..FS_AZ {
                    // azimuth 0..pi sampled at FS_AZ nodes (trapezoid), mirrored to 2 pi
                    let w_az = if ia == 0 || ia == FS_AZ - 1 { 0.5 } else { 1.0 } * PI / (FS_AZ - 1) as f64 * 2.0;
                    let dw = w_az * (PI / FS_EL as f64) * el.cos();
                    let l = data[(im * FS_EL + ie) * FS_AZ + ia];
                    for c in 0..3 {
                        e[c] += l[c] * el.sin() * dw;
                    }
                }
            }
        }
        FarSky { data, e_down }
    }
    fn mu_coord(mu: f64) -> (usize, f64) {
        let x = ((mu - FS_MU_MIN) / (1.0 - FS_MU_MIN) * (FS_MU - 1) as f64).clamp(0.0, (FS_MU - 1) as f64);
        let i = (x.floor() as usize).min(FS_MU - 2);
        (i, x - i as f64)
    }
    /// Radiance for local sun cosine `mu`, view elevation `el` and azimuth from the sun `az` (rad).
    fn lookup(&self, mu: f64, el: f64, az: f64) -> Rgb {
        let (im, fm) = Self::mu_coord(mu);
        let ye = ((el / PI + 0.5) * FS_EL as f64 - 0.5).clamp(0.0, (FS_EL - 1) as f64);
        let ie = (ye.floor() as usize).min(FS_EL - 2);
        let fe = ye - ie as f64;
        let xa = (az.abs().min(PI) / PI * (FS_AZ - 1) as f64).clamp(0.0, (FS_AZ - 1) as f64);
        let ia = (xa.floor() as usize).min(FS_AZ - 2);
        let fa = xa - ia as f64;
        let mut o = [0.0; 3];
        for (a, wa) in [(0, 1.0 - fm), (1, fm)] {
            for (b, wb) in [(0, 1.0 - fe), (1, fe)] {
                for (c, wc) in [(0, 1.0 - fa), (1, fa)] {
                    let v = self.data[((im + a) * FS_EL + ie + b) * FS_AZ + ia + c];
                    for k in 0..3 {
                        o[k] += wa * wb * wc * v[k];
                    }
                }
            }
        }
        o
    }
    fn e_down(&self, mu: f64) -> Rgb {
        let (i, f) = Self::mu_coord(mu);
        [0, 1, 2].map(|c| self.e_down[i][c] * (1.0 - f) + self.e_down[i + 1][c] * f)
    }
}

// ------------------------------------------------------------------ the scene

/// What stays fixed for the flight.
pub struct Scene {
    pub t: Terrain,
    pub a: AtmoFrame,
    pub c: Clouds,
    pub sun: DVec3,
    pub sun_radius: f64,
    pub spot_eye: DVec3,
    pub spot_ground: f64,
    pub veg: veg::Veg,
    /// S15's sky radiance map at the spot (clear sky plus clouds) in the spot's ENU frame.
    pub sky_map: Vec<Rgb>,
    pub amb: Ambient,
    pub far: FarSky,
    pub rrs: Rgb,
    pub sigma2: [f32; 3],
    pub sky_rays: u32,
}

/// One frame's camera.
pub struct View {
    pub frame: u32,
    pub pose: Pose,
    pub eye: DVec3,
    pub fwd: DVec3,
    pub right: DVec3,
    pub upv: DVec3,
    pub shell: Shell,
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
        let z = || AtomicU64::new(0);
        Timers { primary: z(), sun_vis: z(), sky_vis: z(), air: z(), clouds_view: z(), clouds_shadow: z(), veg: z() }
    }
}
fn add(t: &AtomicU64, since: Instant) {
    t.fetch_add(since.elapsed().as_nanos() as u64, Ordering::Relaxed);
}

pub fn data_dir() -> PathBuf {
    std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into())
}

impl Scene {
    pub fn new(sky_rays: u32) -> Scene {
        let t0 = Instant::now();
        let t = Terrain::open_default().expect("terrain pages");
        eprintln!("terrain pages loaded in {:.1} s", t0.elapsed().as_secs_f64());
        let (lat, lon) = (SPOT.0.to_radians(), SPOT.1.to_radians());
        let ground = terrain_h(&t, lat, lon, 30);
        let spot_eye = geodetic_to_ecef(lat, lon, ground + EYE_HEIGHT_M);
        let up = normal_from_geodetic(lat, lon);
        let b = enu_basis(up);

        let (y, mo, d, h, mi) = UTC;
        let tt = Tt::from_utc(y, mo, d, h, mi, 0.0);
        let sky = SkyState::compute(tt, EarthOrientation::assume_ut1_eq_utc(tt)).expect("ephemeris");
        let sun = sky.sun_dir_from(spot_eye);
        let sun_radius = sky.sun_angular_radius(spot_eye);

        let p = AtmosphereParams::natural_present_slc();
        let m = Model::new(&p);
        let tl = build_transmittance_lut(&p, 512, 128, 500);
        let [mw, mh] = MULTISCATTER_SIZE;
        let (ms, ms_a) = build_multiscatter_lut(&p, &tl, mw as usize, mh as usize, 8, 20);
        let luts = Luts { transmittance: tl, multiscatter: ms, multiscatter_albedo: ms_a };
        // S15: atm = B^T (p - eye) + (0, 0, r_eye), r_eye = bottom + (ground + 1.7 - ground_alt),
        // i.e. a sphere centred at C = geodetic(spot, ground_alt) - up * bottom.
        let c = geodetic_to_ecef(lat, lon, m.ground_alt) - up * m.bottom;
        let sun_toa = sky.sun_irradiance_toa.map(|v| v as f64);
        let a = AtmoFrame { m, luts, b, c, sun_toa };

        // Clouds: S15's snapshot, calibration block and advection.
        let snap_path = data_dir().join(format!("derived/clouds/snapshots/era5-2012-06-25T{SNAPSHOT_HOUR:02}.stwc"));
        let t1 = Instant::now();
        let mut snap = Snapshot::read_file(&snap_path).unwrap_or_else(|e| panic!("{}: {e:?}", snap_path.display()));
        let noise = CloudNoise::new(&layer_seed(NP_WORLD_SEED));
        let threads = rayon::current_num_threads();
        calibrate(&mut snap, &noise, 180..217, 976..1013, 2, threads);
        let snap_unix = 1_340_582_400i64 + SNAPSHOT_HOUR as i64 * 3600; // 2012-06-25T00:00Z
        let shot_unix = 1_340_582_400i64 + ((d as i64 - 25) * 24 + h as i64) * 3600 + mi as i64 * 60;
        let dt_s = (shot_unix - snap_unix) as f64;
        let c = Clouds { snap, noise, p: CloudParams { snapshot: format!("era5-2012-06-25T{SNAPSHOT_HOUR:02}"), ..Default::default() }, dt_s };
        eprintln!("clouds: snapshot T{SNAPSHOT_HOUR:02}, dt {dt_s} s, setup {:.1} s", t1.elapsed().as_secs_f64());

        let sigma2 = stw_ocean::brdf::sigma2_brdf(stw_ocean::brdf::slope_variance_total(WATER_WIND, 0.0), [0.0, 0.0]);
        let rrs = stw_ocean::bio::band_upwelling(WATER_CHL, &stw_ocean::bio::solar).0;
        let t2 = Instant::now();
        let far = FarSky::build(&a);
        eprintln!("far sky table in {:.1} s; deep-water Rrs {rrs:.5?} /sr", t2.elapsed().as_secs_f64());

        let veg = veg::Veg::load(4);
        let mut s = Scene {
            t,
            a,
            c,
            sun,
            sun_radius,
            spot_eye,
            spot_ground: ground,
            veg,
            sky_map: Vec::new(),
            amb: Ambient { down: [0.0; 3], up: [0.0; 3] },
            far,
            rrs,
            sigma2,
            sky_rays,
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

    fn map_lookup(&self, d: DVec3) -> Rgb {
        let l = self.a.b.transpose() * d;
        let az = l.x.atan2(l.y).rem_euclid(2.0 * PI);
        let el = l.z.clamp(-1.0, 1.0).asin();
        let x = ((az / (2.0 * PI) * MAP_W as f64) as usize).min(MAP_W - 1);
        let y = (((el / PI + 0.5) * MAP_H as f64) as usize).min(MAP_H - 1);
        self.sky_map[y * MAP_W + x]
    }

    /// Weight of the spot's own sky (S15's map, with clouds): 1 within 40 km, 0 beyond 100 km.
    fn near_w(&self, p: DVec3) -> f64 {
        smooth(100_000.0, 40_000.0, (p - self.spot_eye).length())
    }

    /// Sky radiance seen from surface point p (local up `up`) along d.
    pub fn sky_at(&self, p: DVec3, up: DVec3, d: DVec3) -> Rgb {
        let w = self.near_w(p);
        let near = if w > 0.0 { self.map_lookup(d) } else { [0.0; 3] };
        if w >= 1.0 {
            return near;
        }
        let mu = up.dot(self.sun);
        let el = up.dot(d).clamp(-1.0, 1.0).asin();
        let ps = (self.sun - up * mu).normalize_or_zero();
        let pd = (d - up * up.dot(d)).normalize_or_zero();
        let az = ps.dot(pd).clamp(-1.0, 1.0).acos();
        let far = self.far.lookup(mu, el, az);
        [0, 1, 2].map(|c| w * near[c] + (1.0 - w) * far[c])
    }

    /// Cloud ambient at p: S15's (from the spot) near the spot, else from the far table.
    fn amb_at(&self, p: DVec3) -> Ambient {
        let w = self.near_w(p);
        if w >= 1.0 {
            return self.amb;
        }
        let up = p.normalize();
        let mu = up.dot(self.sun);
        let e_down = self.far.e_down(mu);
        let e_sun = self.a.sun_irr(p, self.sun);
        let alb = stw_atmosphere::params::DEFAULT_GROUND_ALBEDO;
        let far = Ambient { down: e_down.map(|e| e / PI), up: [0, 1, 2].map(|c| alb[c] as f64 * (e_sun[c] * mu.max(0.0) + e_down[c]) / PI) };
        Ambient {
            down: [0, 1, 2].map(|c| w * self.amb.down[c] + (1.0 - w) * far.down[c]),
            up: [0, 1, 2].map(|c| w * self.amb.up[c] + (1.0 - w) * far.up[c]),
        }
    }

    fn build_sky_map(&mut self) {
        let t0 = Instant::now();
        let eye = self.spot_eye;
        let clear: Vec<Rgb> = (0..MAP_W * MAP_H)
            .into_par_iter()
            .map(|i| {
                let d = self.map_dir((i % MAP_W) as f64 + 0.5, (i / MAP_W) as f64 + 0.5);
                self.a.sky(eye, d, self.sun)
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
        let e_sun = self.a.sun_irr(eye, self.sun);
        let mu = up.dot(self.sun).max(0.0);
        let alb = stw_atmosphere::params::DEFAULT_GROUND_ALBEDO;
        self.amb = Ambient { down: e_down.map(|e| e / PI), up: [0, 1, 2].map(|c| alb[c] as f64 * (e_sun[c] * mu + e_down[c]) / PI) };
        let shell = self.c.shell(170.0);
        let map: Vec<Rgb> = (0..MAP_W * MAP_H)
            .into_par_iter()
            .map(|i| {
                let (ix, iy) = (i % MAP_W, i / MAP_W);
                let d = self.map_dir(ix as f64 + 0.5, iy as f64 + 0.5);
                let bg = clear[i];
                if d.dot(up) <= 0.0 {
                    return bg;
                }
                let (lc, tc, tcd) = self.march_clouds(&shell, eye, d, 1e9, 2.0 * PI / MAP_W as f64, rnd(ix as u32, iy as u32, 0, 31));
                if tc >= 1.0 {
                    return bg;
                }
                let (air, tair) = self.a.segment(eye, d, self.sun, tcd.max(1.0), 24);
                [0, 1, 2].map(|c| lc[c] * tair[c] + tc * bg[c] + (1.0 - tc) * air[c])
            })
            .collect();
        self.sky_map = map;
        eprintln!("sky map {MAP_W}x{MAP_H} in {:.1} s; sky irradiance (clear) {e_down:.1?} W/m2", t0.elapsed().as_secs_f64());
    }

    /// S15's cloud march (energy-conserving steps, Wrenninge octaves, isotropic ambient), from
    /// any eye height: steps are also capped to 1/16 of the shell depth along the ray, and the
    /// ambient comes from `amb_at`.
    #[allow(clippy::too_many_arguments)]
    pub fn march_clouds(&self, sh: &Shell, o: DVec3, d: DVec3, t_max: f64, pix: f64, jit: f64) -> (Rgb, f64, f64) {
        let mut l = [0.0; 3];
        let mut tr = 1.0;
        let (mut tw, mut wsum) = (0.0, 0.0);
        if !sh.on {
            return (l, tr, 0.0);
        }
        let c = &self.c;
        let Some((t0, t1)) = c.shell_range(sh, o, d, t_max) else { return (l, tr, 0.0) };
        let sun = self.sun;
        let cos_t = d.dot(sun);
        let [oa, ob, oc] = c.p.ms_octaves.map(|x| x as f64);
        let n_oct = c.p.ms_octave_count as usize;
        let d_liq = 2.0 * c.p.r_eff_liquid_um[0] as f64; // land droplets (Han et al. 1994)
        let phase_liq: Vec<f64> = (0..n_oct).map(|n| phase_liquid(d_liq, cos_t, oc.powi(n as i32)).max(0.0)).collect();
        let phase_ice: Vec<f64> = (0..n_oct).map(|n| hg(c.p.ice_g as f64 * oc.powi(n as i32), cos_t)).collect();
        let mu_eye = d.dot(o.normalize()).abs().max(0.1);
        let cap = (sh.hi - sh.lo) / 16.0 / mu_eye;
        let step_at = |t: f64| (0.004 * t).max(40.0).min(cap.max(40.0));
        let mut t = (t0 - jit * 4.0 * step_at(t0)).max(0.0);
        let mut coarse = true;
        let mut steps = 0;
        while t < t1 && steps < 1200 {
            steps += 1;
            let step_in = step_at(t);
            let fp = (pix * t).max(step_in * 0.5);
            let dt = if coarse { 4.0 * step_in } else { step_in };
            let tm = t + 0.5 * dt;
            let p = o + d * tm;
            let (sig, ice) = c.sigma(p, fp);
            if sig <= 0.0 {
                coarse = true;
                t += dt;
                continue;
            }
            if coarse {
                coarse = false;
                continue;
            }
            let e_sun = self.a.sun_irr(p, sun);
            let tau = c.tau_sun(p, sun);
            let mut s_sun = 0.0;
            for n in 0..n_oct {
                let ph = (1.0 - ice) * phase_liq[n] + ice * phase_ice[n];
                s_sun += oa.powi(n as i32) * (-ob.powi(n as i32) * tau).exp() * ph;
            }
            let up = p.normalize();
            let tau_up = 300.0 * (c.sigma(p + up * 150.0, 150.0).0 + c.sigma(p + up * 450.0, 300.0).0);
            let tau_dn = 300.0 * (c.sigma(p - up * 150.0, 150.0).0 + c.sigma(p - up * 450.0, 300.0).0);
            let amb = self.amb_at(p);
            let ext = (-sig * dt).exp();
            let w = tr * (1.0 - ext);
            for k in 0..3 {
                let amb_c = 0.5 * amb.down[k] * (-tau_up).exp() + 0.5 * amb.up[k] * (-tau_dn).exp();
                l[k] += w * (e_sun[k] * s_sun + amb_c);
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

    pub fn view(&self, frame: u32, pose: Pose) -> View {
        let (lat, lon) = (SPOT.0.to_radians(), SPOT.1.to_radians());
        let b = enu_basis(normal_from_geodetic(lat, lon));
        let (yaw, pitch) = (pose.heading.to_radians(), pose.pitch.to_radians());
        let eye = geodetic_to_ecef(lat, lon, self.spot_ground + pose.agl) + (b.x_axis * yaw.sin() + b.y_axis * yaw.cos()) * pose.horiz;
        let fwd = (b.x_axis * (yaw.sin() * pitch.cos()) + b.y_axis * (yaw.cos() * pitch.cos()) + b.z_axis * pitch.sin()).normalize();
        let right = (b.x_axis * yaw.cos() - b.y_axis * yaw.sin()).normalize();
        let upv = right.cross(fwd).normalize();
        let horizon_km = (2.0 * 6_371.0 * (pose.agl / 1000.0)).sqrt();
        let shell = self.c.shell((horizon_km + 170.0).min(9_000.0));
        View { frame, pose, eye, fwd, right, upv, shell }
    }

    /// Radiance leaving a surface hit towards the eye (before aerial perspective).
    fn shade(&self, v: &View, hit: &Hit, view: DVec3, fp: f64, key: (u32, u32, u32), tm: &Timers) -> Rgb {
        let up = normal_from_geodetic(hit.lat, hit.lon);
        // shading normal at the prefilter footprint (one level coarser than the hit at 1 spp)
        let n = if hit.water { up } else { self.t.height_at(hit.lat.to_degrees(), hit.lon.to_degrees(), level_for(fp).min(hit.level)).1 };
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
        let cloud_t = if vis > 0.0 { self.c.sun_transmittance(&v.shell, hit.p, s) } else { 0.0 };
        add(&tm.clouds_shadow, tc);
        let e_sun = self.a.sun_irr(hit.p, s);
        let direct = [0, 1, 2].map(|c| e_sun[c] * vis * cloud_t);

        // sky light: cosine-weighted directions about n, occluded by terrain; blocked rays see
        // sunlit, unshadowed terrain (one bounce)
        let tk = Instant::now();
        let (b1, b2) = ortho(n);
        let k_sky = self.sky_rays;
        let mut sky = [0.0; 3];
        for k in 0..k_sky {
            let u1 = rnd(key.0, key.1, key.2, 100 + k);
            let u2 = rnd(key.0, key.1, key.2, 200 + k);
            let r = u1.sqrt();
            let ph = 2.0 * PI * u2;
            let d = (b1 * (r * ph.cos()) + b2 * (r * ph.sin()) + n * (1.0 - u1).max(0.0).sqrt()).normalize();
            let o = hit.p + n * (0.03 + 3e-4 * hit.t);
            let l = match march(&self.t, o, d, 0.0, 30_000.0, fp, 0.01, 0.003) {
                None => self.sky_at(hit.p, up, d),
                Some(h2) => {
                    let u2v = normal_from_geodetic(h2.lat, h2.lon);
                    let e = self.a.sun_irr(h2.p, self.sun);
                    let mu = u2v.dot(self.sun).max(0.0);
                    let alb = self.albedo_hint(&h2);
                    [0, 1, 2].map(|c| alb[c] * e[c] * mu / PI)
                }
            };
            for c in 0..3 {
                sky[c] += l[c] / k_sky as f64;
            }
        }
        add(&tm.sky_vis, tk);
        let e_sky = sky.map(|x| x * PI);
        let tv = Instant::now();
        let out = if hit.water {
            self.water(hit, up, view, s, direct, e_sky)
        } else {
            let w = smooth(150_000.0, 80_000.0, (hit.p - self.spot_eye).length());
            let a = stw_atmosphere::params::DEFAULT_GROUND_ALBEDO;
            let grey = [0, 1, 2].map(|c| a[c] as f64 / PI * (direct[c] * mu_s.max(0.0) + e_sky[c]));
            if w > 0.0 {
                let wasatch = self.veg.surface(self, hit, n, view, s, direct, mu_s.max(0.0), e_sky, key);
                [0, 1, 2].map(|c| w * wasatch[c] + (1.0 - w) * grey[c])
            } else {
                grey
            }
        };
        add(&tm.veg, tv);
        out
    }

    /// White-sky reflectance for the one-bounce term: water, S15's zones near the spot, grey.
    fn albedo_hint(&self, h: &Hit) -> Rgb {
        if h.water {
            return [0.06; 3];
        }
        let w = smooth(150_000.0, 80_000.0, (h.p - self.spot_eye).length());
        if w <= 0.0 {
            return [0.3; 3];
        }
        let z = self.veg.albedo_hint(self, h);
        z.map(|v| w * v + (1.0 - w) * 0.3)
    }

    /// Flat water: `stw-ocean` Cox-Munk glint BRDF for the sun, Fresnel-weighted sky along the
    /// mirror direction, and deep-water upwelling Rrs x downwelling irradiance.
    fn water(&self, hit: &Hit, up: DVec3, view: DVec3, s: DVec3, direct: Rgb, e_sky: Rgb) -> Rgb {
        let b = enu_basis(up);
        let loc = |x: DVec3| [x.dot(b.x_axis) as f32, x.dot(b.y_axis) as f32, x.dot(b.z_axis) as f32];
        let mu_l = up.dot(s).max(0.0);
        let mu_v = up.dot(view).max(1e-3);
        let glint = stw_ocean::brdf::water_brdf_glint(N_WATER, self.sigma2, loc(s), loc(view)) as f64;
        let fr = stw_ocean::brdf::fresnel(mu_v as f32, N_WATER) as f64;
        let refl = (up * (2.0 * mu_v) - view).normalize();
        let lsky = self.sky_at(hit.p, up, refl);
        [0, 1, 2].map(|c| glint * direct[c] * mu_l + fr * lsky[c] + self.rrs[c].max(0.0) * (direct[c] * mu_l + e_sky[c]))
    }

    /// One camera sample: full radiance along the ray.
    pub fn sample(&self, v: &View, x: f64, y: f64, w: u32, h: u32, key: (u32, u32, u32), tm: &Timers) -> Rgb {
        let th = (0.5 * v.pose.vfov.to_radians()).tan();
        let aspect = w as f64 / h as f64;
        let sx = (2.0 * x / w as f64 - 1.0) * th * aspect;
        let sy = (1.0 - 2.0 * y / h as f64) * th;
        let d = (v.fwd + v.right * sx + v.upv * sy).normalize();
        let pix = 2.0 * th / h as f64;
        let tp = Instant::now();
        let hit = march(&self.t, v.eye, d, 0.05, 3.0e7, 0.0, pix, 0.0004);
        add(&tm.primary, tp);
        let (bg, t_end) = match &hit {
            Some(hh) => {
                // shading rays use twice the pixel footprint: one sample per pixel would otherwise alias
                // sub-pixel self-shadowing into speckle (S15 averaged 4 spp instead)
                let lsurf = self.shade(v, hh, -d, 2.0 * pix * hh.t, key, tm);
                let ta = Instant::now();
                let (air, tr) = self.a.segment(v.eye, d, self.sun, hh.t, 40);
                add(&tm.air, ta);
                ([0, 1, 2].map(|c| lsurf[c] * tr[c] + air[c]), hh.t)
            }
            None => {
                let ta = Instant::now();
                let mut l = self.a.sky(v.eye, d, self.sun);
                let cth = d.dot(self.sun).clamp(-1.0, 1.0);
                let th_ = cth.acos();
                if th_ < self.sun_radius {
                    let sr = th_.sin() / self.sun_radius.sin();
                    let mu = (1.0 - sr * sr).max(0.0).sqrt();
                    let rad = stw_celestial::solar::sun_disc().radiance(mu);
                    let tt = self.a.t_top(v.eye, d);
                    for c in 0..3 {
                        l[c] += rad[c] * tt[c];
                    }
                }
                add(&tm.air, ta);
                (l, 1e12)
            }
        };
        let tc = Instant::now();
        let (lc, tcl, tcd) = self.march_clouds(&v.shell, v.eye, d, t_end, pix, rnd(key.0, key.1, key.2, 31));
        let out = if tcl < 1.0 {
            let (air, tair) = self.a.segment(v.eye, d, self.sun, tcd.max(1.0), 24);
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
fn argf(a: &[String], name: &str, d: f64) -> f64 {
    arg(a, name).and_then(|s| s.parse().ok()).unwrap_or(d)
}

fn tag_dir(tag: &str) -> PathBuf {
    let d = data_dir().join("spikes/s16").join(tag);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn cmd_path(a: &[String]) {
    let fps = argf(a, "--fps", 24.0);
    let dur = argf(a, "--dur", 15.4);
    println!("frame,t,agl_m,heading,pitch,vfov");
    let n = (dur * fps).round() as u32;
    for i in 0..n {
        let p = pose(i as f64 / fps, dur);
        println!("{i},{:.3},{:.3},{:.2},{:.2},{:.2}", p.t, p.agl, p.heading, p.pitch, p.vfov);
    }
}

fn cmd_render(a: &[String]) {
    let tag = arg(a, "--tag").expect("--tag");
    let w = argf(a, "--w", 640.0) as u32;
    let h = argf(a, "--h", 360.0) as u32;
    let fps = argf(a, "--fps", 24.0);
    let dur = argf(a, "--dur", 15.4);
    let spp = argf(a, "--spp", 1.0) as u32;
    let sky_rays = argf(a, "--sky-rays", 2.0) as u32;
    let per_frame = a.iter().any(|x| x == "--seed-per-frame");
    let tilt = arg(a, "--path").as_deref() == Some("tilt");
    let pose_at = |t: f64| if tilt { pose_tilt(t) } else { pose(t, dur) };
    let n = (dur * fps).round() as u32;
    let from = argf(a, "--from", 0.0) as u32;
    let to = (argf(a, "--to", n as f64) as u32).min(n);
    let stride = argf(a, "--stride", 1.0) as u32;
    let only: Option<Vec<u32>> = arg(a, "--frames").map(|s| s.split(',').filter_map(|x| x.parse().ok()).collect());
    let dir = tag_dir(&tag);
    let frames: Vec<u32> = match only {
        Some(v) => v,
        None => (from..to).step_by(stride.max(1) as usize).collect(),
    };
    // The camera holds still for the first and last frames: render the hold once and copy it.
    let hold_a = 0.8 * dur / 15.4;
    let hold_b = 13.9 * dur / 15.4;
    let first_b = (hold_b * fps).ceil() as u32;
    let canon = |i: u32| -> u32 {
        let t = i as f64 / fps;
        if tilt { i } else if t <= hold_a { 0 } else if t >= hold_b { first_b } else { i }
    };
    let todo: Vec<u32> = frames.into_iter().filter(|i| !dir.join(format!("f{i:05}.json")).exists()).collect();
    let copies: Vec<u32> = todo.iter().copied().filter(|&i| canon(i) != i).collect();
    let mut todo: Vec<u32> = todo.into_iter().map(canon).collect();
    todo.sort();
    todo.dedup();
    todo.retain(|i| !dir.join(format!("f{i:05}.json")).exists());
    let copy_holds = || {
        for &i in &copies {
            let c = canon(i);
            if dir.join(format!("f{c:05}.json")).exists() {
                std::fs::copy(dir.join(format!("f{c:05}.rgbh")), dir.join(format!("f{i:05}.rgbh"))).unwrap();
                let mut side: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join(format!("f{c:05}.json"))).unwrap()).unwrap();
                side["frame"] = serde_json::json!(i);
                side["copy_of"] = serde_json::json!(c);
                std::fs::write(dir.join(format!("f{i:05}.json")), serde_json::to_string_pretty(&side).unwrap()).unwrap();
            }
        }
    };
    if todo.is_empty() {
        copy_holds();
        eprintln!("nothing to render");
        return;
    }
    let t_setup = Instant::now();
    let sc = Scene::new(sky_rays);
    let setup_s = t_setup.elapsed().as_secs_f64();
    eprintln!("setup {setup_s:.1} s, {} frames to render at {w}x{h}, {spp} spp, {sky_rays} sky rays", todo.len());
    for i in todo {
        let pose = pose_at(i as f64 / fps);
        let v = sc.view(i, pose);
        let tm = Timers::new();
        let t0 = Instant::now();
        let rows: Vec<Vec<half::f16>> = (0..h)
            .into_par_iter()
            .map(|y| {
                let mut row = Vec::with_capacity(w as usize * 3);
                for x in 0..w {
                    let mut acc = [0.0; 3];
                    for s in 0..spp {
                        // --seed-per-frame: new jitter and Monte Carlo directions every frame
                        // (grain that boils); default: the same per-pixel pattern every frame
                        // (noise stays put on screen; a still camera gives a still image)
                        let ks = if per_frame { s + 16 * i } else { s };
                        let (jx, jy) = (rnd(x, y, ks, 1), rnd(x, y, ks, 2));
                        let l = sc.sample(&v, x as f64 + jx, y as f64 + jy, w, h, (x, y, ks), &tm);
                        for c in 0..3 {
                            acc[c] += l[c] / spp as f64;
                        }
                    }
                    row.extend(acc.iter().map(|&q| half::f16::from_f32(if q.is_finite() { q.min(65_000.0) as f32 } else { 0.0 })));
                }
                row
            })
            .collect();
        let wall = t0.elapsed().as_secs_f64();
        let img: Vec<half::f16> = rows.into_iter().flatten().collect();
        std::fs::write(dir.join(format!("f{i:05}.rgbh")), bytemuck::cast_slice::<half::f16, u8>(&img)).unwrap();
        let ms = |t: &AtomicU64| t.load(Ordering::Relaxed) as f64 / 1e9;
        let side = serde_json::json!({
            "frame": i, "t_s": pose.t, "agl_m": pose.agl, "horiz_m": pose.horiz, "path": if tilt { "tilt" } else { "dive" }, "heading_deg": pose.heading, "pitch_deg": pose.pitch, "vfov_deg": pose.vfov,
            "width": w, "height": h, "spp": spp, "sky_rays": sky_rays, "seed_per_frame": per_frame, "fps": fps, "dur_s": dur,
            "cloud_shell_m": [v.shell.lo, v.shell.hi],
            "utc": format!("{:04}-{:02}-{:02}T{:02}:{:02}:00Z", UTC.0, UTC.1, UTC.2, UTC.3, UTC.4),
            "units": "linear Rec.709 radiance W m^-2 sr^-1, f16 LE, row-major RGB",
            "seeds": {"s16_jitter": format!("{S16_SEED:#x}"), "terrain_world_seed": format!("{:#x}", stw_terrain::height::WORLD_SEED), "clouds_world_seed": format!("{NP_WORLD_SEED:#x}")},
            "seconds": {"setup": setup_s, "render_wall": wall, "cores": rayon::current_num_threads(),
                "cpu_s": {"terrain_primary": ms(&tm.primary), "terrain_sun_visibility": ms(&tm.sun_vis), "sky_light_occlusion": ms(&tm.sky_vis),
                          "atmosphere": ms(&tm.air), "clouds_view_incl_ap": ms(&tm.clouds_view), "cloud_shadows": ms(&tm.clouds_shadow), "surface_materials": ms(&tm.veg)}},
        });
        std::fs::write(dir.join(format!("f{i:05}.json")), serde_json::to_string_pretty(&side).unwrap()).unwrap();
        println!("frame {i} agl {:.1} m pitch {:.1} wall {wall:.1} s cpu {:.0} s", pose.agl, pose.pitch, ms(&tm.primary) + ms(&tm.sun_vis) + ms(&tm.sky_vis) + ms(&tm.air) + ms(&tm.clouds_view) + ms(&tm.clouds_shadow) + ms(&tm.veg));
    }
    copy_holds();
}

/// Every frame through camera-optics: each frame metered with the layer's histogram and
/// `metered_luminance` (5th to 95th percentile of the pixels brighter than 1e-3 cd/m^2, so
/// black space does not set exposure), the log of the metered value smoothed over time
/// (Gaussian, sigma 0.4 s, as a camera's or eye's adaptation would), then
/// `ExposureProgram::handheld()` and `CameraObserver` (vignetting, sensor noise, response).
fn cmd_display(a: &[String]) {
    use stw_camera_optics::exposure::{ExposureProgram, HIST_BINS, hist_bin, metered_luminance};
    use stw_camera_optics::pass::{COLOR_DISPLAY, COLOR_HDR};
    use stw_camera_optics::photometry::luminance;
    use stw_camera_optics::{CameraObserver, CameraOptics, Observer, ViewParams};
    let tag = arg(a, "--tag").expect("--tag");
    let ev: f64 = argf(a, "--ev", 0.0);
    let dir = tag_dir(&tag);
    let png_dir = dir.join("png");
    std::fs::create_dir_all(&png_dir).unwrap();
    let mut frames: Vec<u32> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().to_str()?.strip_prefix('f')?.strip_suffix(".json")?.parse().ok())
        .collect();
    frames.sort();
    if frames.is_empty() {
        return;
    }
    let side0: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join(format!("f{:05}.json", frames[0]))).unwrap()).unwrap();
    let (w, h) = (side0["width"].as_u64().unwrap() as u32, side0["height"].as_u64().unwrap() as u32);
    let fps = side0["fps"].as_f64().unwrap();
    let load = |i: u32| -> Vec<f32> {
        let raw = std::fs::read(dir.join(format!("f{i:05}.rgbh"))).unwrap();
        bytemuck::cast_slice::<u8, half::f16>(&raw).iter().map(|v| v.to_f32()).collect()
    };
    // pass 1: meter every frame
    let metered: Vec<f64> = frames
        .par_iter()
        .map(|&i| {
            let img = load(i);
            let mut hist = vec![0u32; HIST_BINS];
            for p in img.chunks(3) {
                let l = luminance([p[0] as f64, p[1] as f64, p[2] as f64]);
                if l > 1e-3 {
                    hist[hist_bin(l)] += 1;
                }
            }
            metered_luminance(&hist, 0.05, 0.95).unwrap_or(1.0)
        })
        .collect();
    let smoothed: Vec<f64> = (0..frames.len())
        .map(|k| {
            let tk = frames[k] as f64 / fps;
            let (mut s, mut ws) = (0.0, 0.0);
            for (j, &f) in frames.iter().enumerate() {
                let dt = f as f64 / fps - tk;
                let wgt = (-0.5 * (dt / 0.4).powi(2)).exp();
                s += wgt * metered[j].ln();
                ws += wgt;
            }
            (s / ws).exp()
        })
        .collect();
    let gpu = if std::env::var_os("S16_SOFTWARE").is_some() {
        stw_render_core::GpuContext::new(&stw_render_core::ContextDesc::software()).expect("llvmpipe")
    } else {
        stw_render_core::GpuContext::headless().expect("gpu")
    };
    let mut graph = stw_render_core::FrameGraph::new(&gpu, 16);
    graph.import_texture(COLOR_HDR, stw_camera_optics::demo::create_color_hdr(&gpu, w, h));
    let mut optics = CameraOptics::new(&gpu, &mut graph, w, h);
    let mut log = Vec::new();
    for (k, &i) in frames.iter().enumerate() {
        let out = png_dir.join(format!("f{i:05}.png"));
        let side: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join(format!("f{i:05}.json"))).unwrap()).unwrap();
        let prog = ExposureProgram { compensation_ev: ev, ..ExposureProgram::handheld() };
        let settings = prog.settings_for(smoothed[k]);
        log.push(serde_json::json!({"frame": i, "metered_cd_m2": metered[k], "smoothed_cd_m2": smoothed[k], "shutter_s": settings.shutter_s, "iso": settings.iso, "ev100": settings.ev100()}));
        if out.exists() && !a.iter().any(|x| x == "--force") {
            continue;
        }
        let img = load(i);
        let mut cam = CameraObserver::new(settings);
        cam.seed = S16_SEED ^ i;
        let obs = Observer::Camera(cam);
        let pre = obs.pre_exposure();
        let view = ViewParams { forward: [0.0, 0.0, -1.0], right: [1.0, 0.0, 0.0], up: [0.0, 1.0, 0.0], fov_y_deg: side["vfov_deg"].as_f64().unwrap() };
        let hf: Vec<half::f16> = img.chunks(3).flat_map(|p| [p[0], p[1], p[2], 1.0].map(|v| half::f16::from_f32((v as f64 * pre).min(65_000.0) as f32))).collect();
        gpu.queue.write_texture(
            graph.resources().texture(COLOR_HDR).as_image_copy(),
            bytemuck::cast_slice(&hf),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 8), rows_per_image: Some(h) },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        optics.set_frame(&gpu, &obs, &view, pre, i as u64);
        graph.run_frame(&gpu).expect("frame");
        graph.finish(&gpu);
        let rgba = stw_camera_optics::demo::read_display(&gpu, graph.resources().texture(COLOR_DISPLAY));
        for e in gpu.take_errors() {
            eprintln!("wgpu error: {e}");
        }
        let rgb: Vec<u8> = rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        image::RgbImage::from_raw(w, h, rgb).unwrap().save(&out).unwrap();
    }
    std::fs::write(dir.join("exposure.json"), serde_json::to_string_pretty(&log).unwrap()).unwrap();
    eprintln!("display: {} frames", frames.len());
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(|s| s.as_str()) {
        Some("render") => cmd_render(&a),
        Some("display") => cmd_display(&a),
        Some("path") => cmd_path(&a),
        _ => eprintln!("usage: s16 render --tag T [...] | display --tag T [--ev E] | path"),
    }
}
