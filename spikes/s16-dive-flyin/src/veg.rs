//! Surface reflectance per stage: what each spike exports, placed by the ecology layer's
//! written zone rules (layers/ecology/README.md, "Valley floor" to "Alpine"; no ecology code
//! exists yet, so the rules are applied here, verbatim, and nothing else is invented).
//!
//! - stage 1: the atmosphere layer's default regional ground albedo, 0.3 grey Lambertian
//!   (`DEFAULT_GROUND_ALBEDO`): a placeholder, said so in the caption.
//! - stage 2: + S12 far-field stand material F (subalpine fir, 1,248 stems/ha, LAI 4.3),
//!   `$STW_DATA/spikes/s12/ftab-v5.bin`, on subalpine ground and montane north faces.
//! - stage 3: + S14 L3 stand materials (mountain big sagebrush 25% cover; Gambel oak clones),
//!   `$STW_DATA/spikes/s14/material-v1.bin`, on valley floor, benches, foothills and montane
//!   south faces.
//! - stage 4: + S10 talus far-field reflectance above treeline.

use crate::{Hit, Rgb, Scene, data_dir};
use glam::DVec3;
use stw_planet_shape::{enu_basis, normal_from_geodetic};

const PI: f64 = std::f64::consts::PI;
/// EGM2008 geoid undulation in the area (-16 m at Twin Peaks, planet-shape gallery 161):
/// ecology's elevations are orthometric (feet above sea level), terrain heights ellipsoidal.
const GEOID_N: f64 = -16.0;
const FT: f64 = 0.3048;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Zone {
    ValleyFloor,
    Bench,
    Foothill,
    MontaneNorth,
    MontaneSouth,
    Subalpine,
    Alpine,
}

/// ecology README zone table: valley floor 4,215-4,500 ft, benches 4,500-5,300 ft, foothills
/// 5,000-8,000 ft (Gambel oak and bigtooth maple), montane 7,000-10,000 ft (Douglas fir and white
/// fir on north slopes, aspen; shrub or grass on south faces), subalpine 9,000-10,500 ft, alpine
/// above about 10,500 ft. Overlaps are split at their midpoints (5,150 ft, 7,500 ft, 9,500 ft):
/// the README gives ranges, not boundaries.
pub fn zone(h_ellipsoidal: f64, northness: f64) -> Zone {
    let ft = (h_ellipsoidal - GEOID_N) / FT;
    if ft < 4_500.0 {
        Zone::ValleyFloor
    } else if ft < 5_150.0 {
        Zone::Bench
    } else if ft < 7_500.0 {
        Zone::Foothill
    } else if ft < 9_500.0 {
        if northness >= 0.0 { Zone::MontaneNorth } else { Zone::MontaneSouth }
    } else if ft < 10_500.0 {
        Zone::Subalpine
    } else {
        Zone::Alpine
    }
}

// ------------------------------------------------------------------ S12 far material F

/// S12 `cmd_bake` layout (spikes/s12-forest/src/main.rs, F_NS = F_NV = 8, F_NP = 9, NMIP = 6):
/// entries [r, g, b, coverage] of f32; F at is + 8 (iv + 8 ip) for mu_s bin centres (k + 0.5)/8,
/// mu_v the same, dphi = ip/8 pi (0 = sun behind the viewer); rgb = BRF / pi. Then 6 calibration
/// blocks, then the white-sky factor per mu_v (8 entries) and its calibrations.
pub struct S12 {
    f: Vec<[f32; 4]>,
    ws: Vec<[f32; 4]>,
}

impl S12 {
    fn load() -> Option<S12> {
        let b = std::fs::read(data_dir().join("spikes/s12/ftab-v5.bin")).ok()?;
        let v: Vec<f32> = b.chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let e: Vec<[f32; 4]> = v.chunks(4).map(|c| [c[0], c[1], c[2], c[3]]).collect();
        let nt = 8 * 8 * 9;
        if e.len() != 7 * nt + 7 * 8 {
            eprintln!("s12 table: unexpected length {}", e.len());
            return None;
        }
        Some(S12 { f: e[..nt].to_vec(), ws: e[7 * nt..7 * nt + 8].to_vec() })
    }
    fn at(&self, is: usize, iv: usize, ip: usize) -> [f64; 3] {
        let e = self.f[is + 8 * (iv + 8 * ip)];
        [e[0] as f64, e[1] as f64, e[2] as f64]
    }
    /// BRF / pi, trilinear over the bins (clamped at the outer bin centres).
    pub fn f(&self, mu_s: f64, mu_v: f64, dphi: f64) -> Rgb {
        let ax = |mu: f64| {
            let x = (mu * 8.0 - 0.5).clamp(0.0, 7.0);
            let i = (x.floor() as usize).min(6);
            (i, x - i as f64)
        };
        let (is, ws) = ax(mu_s);
        let (iv, wv) = ax(mu_v);
        let xp = (dphi.abs() / PI * 8.0).clamp(0.0, 8.0);
        let ip = (xp.floor() as usize).min(7);
        let wp = xp - ip as f64;
        let mut o = [0.0; 3];
        for (a, wa) in [(0, 1.0 - ws), (1, ws)] {
            for (b, wb) in [(0, 1.0 - wv), (1, wv)] {
                for (c, wc) in [(0, 1.0 - wp), (1, wp)] {
                    let v = self.at(is + a, iv + b, ip + c);
                    for k in 0..3 {
                        o[k] += wa * wb * wc * v[k];
                    }
                }
            }
        }
        o
    }
    pub fn white_sky(&self, mu_v: f64) -> Rgb {
        let x = (mu_v * 8.0 - 0.5).clamp(0.0, 7.0);
        let i = (x.floor() as usize).min(6);
        let w = x - i as f64;
        let (a, b) = (self.ws[i], self.ws[i + 1]);
        [0, 1, 2].map(|k| a[k] as f64 * (1.0 - w) + b[k] as f64 * w)
    }
}

// ------------------------------------------------------------------ S14 L3 stand material

const TH_BINS: [f64; 8] = [0.0, 20.0, 35.0, 50.0, 60.0, 70.0, 78.0, 85.0];
const XI_BINS: [f64; 12] = [0.0, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 60.0, 90.0, 130.0, 180.0];
const S14_PER: usize = 8 * 8 * 12;

/// S14 `measure::cmd_bake` layout: BRF (not / pi) at ((com 5 + k) PER + (is 8 + iv) 12 + ix) 3 + c,
/// com 0 sage, 1 oak; k density fraction 0, .25, .5, .75, 1 of the S14 stand; sky response
/// (radiance per unit white sky) at (2 5 PER + (com 5 + k) 8 + iv) 3 + c. Interpolation as
/// `trace.wgsl` `material()`: piecewise linear in the bins.
pub struct S14 {
    m: Vec<f32>,
}

fn bin(b: &[f64], x: f64) -> f64 {
    if x <= b[0] {
        return 0.0;
    }
    for i in 0..b.len() - 1 {
        if x < b[i + 1] {
            return i as f64 + (x - b[i]) / (b[i + 1] - b[i]);
        }
    }
    (b.len() - 1) as f64
}

impl S14 {
    fn load() -> Option<S14> {
        let b = std::fs::read(data_dir().join("spikes/s14/material-v1.bin")).ok()?;
        let m: Vec<f32> = b.chunks(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        if m.len() != (2 * 5 * S14_PER + 2 * 5 * 8) * 3 {
            eprintln!("s14 table: unexpected length {}", m.len());
            return None;
        }
        Some(S14 { m })
    }
    /// (R_sun BRF, R_sky) for community `com` at density fraction 1 (the S14 stand itself).
    pub fn eval(&self, com: usize, ths_deg: f64, thv_deg: f64, xi_deg: f64) -> (Rgb, Rgb) {
        let cb = com * 5 + 4;
        let (fs, fv, fx) = (bin(&TH_BINS, ths_deg), bin(&TH_BINS, thv_deg), bin(&XI_BINS, xi_deg));
        let i0 = |f: f64, n: usize| ((f.floor() as usize).min(n - 2), f - (f.floor() as usize).min(n - 2) as f64);
        let (is0, ws) = i0(fs, 8);
        let (iv0, wv) = i0(fv, 8);
        let (ix0, wx) = i0(fx, 12);
        let mut rs = [0.0; 3];
        for a in 0..2 {
            for b in 0..2 {
                for c in 0..2 {
                    let w = (if a == 1 { ws } else { 1.0 - ws }) * (if b == 1 { wv } else { 1.0 - wv }) * (if c == 1 { wx } else { 1.0 - wx });
                    let o = (cb * S14_PER + ((is0 + a) * 8 + (iv0 + b)) * 12 + ix0 + c) * 3;
                    for k in 0..3 {
                        rs[k] += w * self.m[o + k] as f64;
                    }
                }
            }
        }
        let skyoff = 2 * 5 * S14_PER;
        let o0 = (skyoff + cb * 8 + iv0) * 3;
        let o1 = (skyoff + cb * 8 + iv0 + 1) * 3;
        let rk = [0, 1, 2].map(|k| self.m[o0 + k] as f64 * (1.0 - wv) + self.m[o1 + k] as f64 * wv);
        (rs, rk)
    }
}

// ------------------------------------------------------------------ S10 talus

/// S10 talus site (alpine talus under Twin Peaks, Big Cottonwood Fm) far-field reflectance:
/// the octave fold of `ground.wgsl` evaluated from `calib_talus.json` (mode 2, K_ndf), linear
/// Rec.709. See README for the derivation and its caveats.
pub const S10_TALUS_FAR: Rgb = [0.159, 0.145, 0.132];

// ------------------------------------------------------------------ dispatcher

pub struct Veg {
    pub stage: u32,
    pub s12: Option<S12>,
    pub s14: Option<S14>,
}

pub struct Frame {
    pub up: DVec3,
    pub north: DVec3,
}

pub fn local_frame(lat: f64, lon: f64) -> Frame {
    let b = enu_basis(normal_from_geodetic(lat, lon));
    Frame { up: b.z_axis, north: b.y_axis }
}

impl Veg {
    pub fn load(stage: u32) -> Veg {
        let s12 = if stage >= 2 { Some(S12::load().expect("S12 table $STW_DATA/spikes/s12/ftab-v5.bin")) } else { None };
        let s14 = if stage >= 3 { Some(S14::load().expect("S14 table $STW_DATA/spikes/s14/material-v1.bin")) } else { None };
        Veg { stage, s12, s14 }
    }

    pub fn describe(&self) -> serde_json::Value {
        serde_json::json!({
            "stage": self.stage,
            "ground_default": "atmosphere DEFAULT_GROUND_ALBEDO 0.3 grey Lambertian",
            "s12_forest": self.s12.is_some(), "s14_shrubs": self.s14.is_some(), "s10_talus": self.stage >= 4,
            "zones": "ecology README zone table, overlaps split at midpoints, geoid N -16 m",
        })
    }

    fn zone_at(&self, h: &Hit, n: DVec3) -> Zone {
        let f = local_frame(h.lat, h.lon);
        let tangent_north = (f.north - f.up * f.north.dot(f.up)).normalize();
        let horiz = n - f.up * n.dot(f.up);
        let northness = if horiz.length() < 1e-6 { 0.0 } else { horiz.normalize().dot(tangent_north) };
        zone(h.h, northness)
    }

    /// White-sky (bihemispherical) reflectance, for the one-bounce terrain term.
    pub fn albedo_hint(&self, _sc: &Scene, h: &Hit) -> Rgb {
        let z = self.zone_at(h, h.p.normalize());
        match (z, &self.s12, &self.s14) {
            (Zone::Subalpine | Zone::MontaneNorth, Some(s12), _) => s12.white_sky(0.9),
            (Zone::ValleyFloor | Zone::Bench, _, Some(s14)) => s14.eval(0, 30.0, 0.0, 30.0).1,
            (Zone::Foothill | Zone::MontaneSouth, _, Some(s14)) => s14.eval(1, 30.0, 0.0, 30.0).1,
            (Zone::Alpine, _, _) if self.stage >= 4 => S10_TALUS_FAR,
            _ => [0.3; 3],
        }
    }

    /// Radiance leaving the surface towards the eye. `direct` = sun irradiance normal to the
    /// beam after terrain and cloud visibility; `mu_s` = cos(sun, surface normal); `e_sky` =
    /// sky (plus bounce) irradiance on the surface.
    #[allow(clippy::too_many_arguments)]
    pub fn surface(&self, _sc: &Scene, h: &Hit, n: DVec3, view: DVec3, sun: DVec3, direct: Rgb, mu_s: f64, e_sky: Rgb, _key: (u32, u32, u32)) -> Rgb {
        let z = self.zone_at(h, n);
        let mu_v = n.dot(view).clamp(0.0, 1.0);
        match (z, &self.s12, &self.s14) {
            (Zone::Subalpine | Zone::MontaneNorth, Some(s12), _) => {
                // relative azimuth in the local tangent plane, 0 = sun behind the viewer
                let ps = (sun - n * sun.dot(n)).normalize_or_zero();
                let pv = (view - n * view.dot(n)).normalize_or_zero();
                let dphi = ps.dot(pv).clamp(-1.0, 1.0).acos();
                let f = s12.f(mu_s.max(0.0), mu_v.max(0.02), dphi);
                let ws = s12.white_sky(mu_v.max(0.02));
                [0, 1, 2].map(|c| f[c] * direct[c] * mu_s + ws[c] * e_sky[c] / PI)
            }
            (Zone::ValleyFloor | Zone::Bench | Zone::Foothill | Zone::MontaneSouth, _, Some(s14)) => {
                let com = if matches!(z, Zone::ValleyFloor | Zone::Bench) { 0 } else { 1 };
                let ths = mu_s.clamp(-1.0, 1.0).acos().to_degrees();
                let thv = mu_v.acos().to_degrees();
                let xi = view.dot(sun).clamp(-1.0, 1.0).acos().to_degrees();
                let (rs, rk) = s14.eval(com, ths, thv, xi);
                [0, 1, 2].map(|c| rs[c] / PI * direct[c] * mu_s + rk[c] * e_sky[c] / PI)
            }
            (Zone::Alpine, _, _) if self.stage >= 4 => [0, 1, 2].map(|c| S10_TALUS_FAR[c] / PI * (direct[c] * mu_s + e_sky[c])),
            _ => {
                let a = stw_atmosphere::params::DEFAULT_GROUND_ALBEDO;
                [0, 1, 2].map(|c| a[c] as f64 / PI * (direct[c] * mu_s + e_sky[c]))
            }
        }
    }
}
