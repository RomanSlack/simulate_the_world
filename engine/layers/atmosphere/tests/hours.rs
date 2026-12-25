//! The light of one clear day at the Valley View stand, sun -18 to 70 deg, CPU only:
//!
//! cargo test --release -p stw-atmosphere --test hours -- --nocapture
//!
//! Every light change is judged at all hours here, never at one. Set for other cases:
//! STW_HOUR_DATE=2026-10-10, STW_HOUR_EL=12.5,33 (replaces the list), STW_HOUR_AOD=0.068,
//! STW_HOUR_ALBEDO=0.6 (regional ground, e.g. snow).
//!
//! What is the engine's and what is not: sun, sky, fade and night floor are the calls and
//! constants of apps/stw `ground_irradiance` and `set_frame` (above the eye, no clouds, no
//! terrain around the stand). `wall eng` is the app's sky term on an open vertical face turned
//! away from the sun; `wall phys` integrates the same sky over that face and adds the light an
//! open sunlit plain reflects into it. The meter frame is a stand-in (see `ev_frame`), not a render.

use rayon::prelude::*;
use std::f64::consts::PI;
use stw_atmosphere::lut_pass::{MULTISCATTER_DIRS, MULTISCATTER_SIZE, MULTISCATTER_STEPS, TRANSMITTANCE_SIZE, TRANSMITTANCE_STEPS};
use stw_atmosphere::model::{Luts, Model, build_multiscatter_lut, build_transmittance_lut, sky_radiance};
use stw_atmosphere::{AtmosphereParams, sh9, sun_by_height};
use stw_camera_optics::exposure::{ExposureProgram, HIST_BINS, METER_K, hist_bin, metered_luminance};
use stw_camera_optics::photometry::luminance;
use stw_celestial::{EarthOrientation, SkyState, Tt, az_el};
use stw_planet_shape::geodetic_to_ecef;

#[path = "hours/measured.rs"]
mod measured;

type Rgb = [f64; 3];

/// vv014 (bench/mountains/views.json).
const STAND: (f64, f64, f64) = (40.684627, -111.79797, 1_500.0);
/// apps/stw/src/engine.rs `SUN_FADE_DEG` and `NIGHT_FLOOR`.
const SUN_FADE_DEG: (f64, f64) = (-2.0, 0.5);
const NIGHT_FLOOR: f64 = 0.002 / 683.0;
const ELEVATIONS: [f64; 19] = [-18.0, -15.0, -12.0, -9.0, -6.0, -4.0, -2.0, -0.8, 0.0, 1.0, 2.0, 5.0, 10.0, 15.0, 20.0, 30.0, 45.0, 60.0, 70.0];

fn env(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

fn add(a: Rgb, b: Rgb, k: f64) -> Rgb {
    std::array::from_fn(|c| a[c] + k * b[c])
}

/// Correlated colour temperature (McCamy 1992 from CIE xy), None where it means nothing.
fn cct(rgb: Rgb) -> Option<f64> {
    let [r, g, b] = rgb;
    let x = 0.4124 * r + 0.3576 * g + 0.1805 * b;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = 0.0193 * r + 0.1192 * g + 0.9505 * b;
    let (cx, cy) = (x / (x + y + z), y / (x + y + z));
    let n = (cx - 0.3320) / (0.1858 - cy);
    let t = 449.0 * n.powi(3) + 3525.0 * n * n + 6823.3 * n + 5520.33;
    (cx > 0.0 && cy > 0.0 && (1_500.0..=30_000.0).contains(&t)).then_some(t)
}

struct Row {
    el: f64,
    time: String,
    /// Sun normal to the beam, sky on a level surface, W m^-2 per channel.
    sun: Rgb,
    sky: Rgb,
    /// Same sky from the nine SH coefficients the app uses.
    sky_sh: Rgb,
    zenith: Rgb,
    /// 2 deg above the horizon: towards the sun, 90 deg from it, opposite.
    horizon: [Rgb; 3],
    wall_eng: Rgb,
    wall_phys: Rgb,
    /// The sky's part of `wall_phys` alone.
    wall_sky: Rgb,
    /// Luminance over truth per slope: the app's old day formula, plain SH9, and SH9 as
    /// the app takes it now: corrected by the level integral, less the face's own shadow on the plain.
    slopes: Vec<[f64; 3]>,
    ev_level: f64,
    ev_frame: f64,
}

struct Day {
    p: AtmosphereParams,
    m: Model,
    luts: Luts,
    toa: [f32; 3],
    albedo: f64,
    /// Sun elevation (deg) every minute from noon to midnight, local.
    track: Vec<f64>,
    noon_utc: f64,
    /// Eye above sea level (m); sunlight of the date over sunlight at 1 AU.
    eye_m: f64,
    au2: f64,
}

impl Day {
    fn new() -> Self {
        let date = env("STW_HOUR_DATE").unwrap_or("2026-07-15".into());
        let albedo = env("STW_HOUR_ALBEDO").map_or(0.15, |s| s.parse().unwrap());
        let mut p = AtmosphereParams::natural_present_slc_clean_summer();
        if let Some(a) = env("STW_HOUR_AOD") {
            let band = p.scattering_band;
            p = AtmosphereParams { scattering_band: band, ..AtmosphereParams::natural_present_slc().with_aod550(a.parse().unwrap()) };
        }
        Self::at(&date, p, STAND.2, albedo)
    }

    /// Any date (YYYY-MM-DD), air, eye height above sea level (m) and regional ground.
    fn at(date: &str, p: AtmosphereParams, eye_m: f64, albedo: f64) -> Self {
        let d: Vec<u32> = date.split('-').map(|x| x.parse().expect("STW_HOUR_DATE=YYYY-MM-DD")).collect();
        let (lat, lon) = (STAND.0.to_radians(), STAND.1.to_radians());
        let pos = geodetic_to_ecef(lat, lon, eye_m);
        let noon_utc = 12.0 - STAND.1 / 15.0;
        let at = |min: f64| {
            let t = Tt::from_jd_utc(stw_celestial::time::julian_day(d[0] as i32, d[1], d[2]) + (noon_utc + min / 60.0) / 24.0);
            SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).unwrap()
        };
        let track = (0..720).map(|i| az_el(lat, lon, pos, at(i as f64).sun.pos_ecef).1.to_degrees()).collect();
        let mut m = Model::new(&p);
        m.albedo = [albedo; 3];
        let [tw, th] = TRANSMITTANCE_SIZE.map(|x| x as usize);
        let [mw, mh] = MULTISCATTER_SIZE.map(|x| x as usize);
        let t = build_transmittance_lut(&p, tw, th, TRANSMITTANCE_STEPS as usize);
        let (ms, ms_a) = build_multiscatter_lut(&p, &t, mw, mh, MULTISCATTER_DIRS as usize, MULTISCATTER_STEPS as usize);
        let luts = Luts { transmittance: t, multiscatter: ms, multiscatter_albedo: ms_a };
        let au2 = (stw_celestial::AU_M / at(0.0).sun.distance_m).powi(2);
        Self { p, m, luts, toa: at(0.0).sun_irradiance_toa, albedo, track, noon_utc, eye_m, au2 }
    }

    /// Afternoon or evening clock time of a sun elevation, UTC-6 (MDT).
    fn clock(&self, el: f64) -> String {
        match self.track.windows(2).position(|w| w[0] >= el && w[1] < el) {
            Some(i) => {
                let h = self.noon_utc + i as f64 / 60.0 - 6.0;
                format!("{:02}:{:02}", h as u32 % 24, (h.fract() * 60.0) as u32)
            }
            None => "-".into(),
        }
    }

    fn row(&self, el: f64) -> Row {
        let up = [0.0, 0.0, 1.0];
        let dir = |e: f64, az: f64| {
            let ((s, c), (sa, ca)) = (e.to_radians().sin_cos(), az.to_radians().sin_cos());
            [c * ca, c * sa, s]
        };
        let sun_dir = dir(el, 0.0);
        let eye = [0.0, 0.0, self.m.bottom + (self.eye_m - self.p.ground_altitude_m as f64)];
        let sky_at = |v: Rgb| -> Rgb {
            let l = sky_radiance(&self.m, &self.luts, eye, v, sun_dir, 96);
            std::array::from_fn(|c| l[c] * self.toa[c] as f64)
        };
        // Sun: as `ground_irradiance` (lifted to 0.5 deg, then faded out to -2 deg).
        let t = ((el - SUN_FADE_DEG.0) / (SUN_FADE_DEG.1 - SUN_FADE_DEG.0)).clamp(0.0, 1.0);
        let fade = t * t * (3.0 - 2.0 * t);
        let beam = sun_by_height(up, dir(el.max(SUN_FADE_DEG.1), 0.0), self.toa, &self.p, 250.0, 2)[0];
        let sun: Rgb = std::array::from_fn(|c| beam[c] as f64 * fade);
        let mu = sun_dir[2].max(0.0);

        // Whole sphere, 2 x 4 deg cells: level irradiance, the wall facing away, and SH9.
        let (nz, na) = (90, 90);
        let mut sky = [NIGHT_FLOOR; 3];
        let mut wall = [0.5 * NIGHT_FLOOR; 3];
        let mut sh = [[0.0f32; 3]; 9];
        let normals = SLOPES.map(|(t, a)| dir(90.0 - t, a));
        let mut open = [[0.0; 3]; SLOPES.len()];
        for i in 0..nz {
            let z = [i, i + 1].map(|k| k as f64 * PI / nz as f64);
            let omega = (z[0].cos() - z[1].cos()) * 2.0 * PI / na as f64;
            let e = 90.0 - (0.5 * (z[0] + z[1])).to_degrees();
            for j in 0..na {
                let v = dir(e, (j as f64 + 0.5) * 360.0 / na as f64);
                let l = sky_at(v);
                if v[2] > 0.0 {
                    sky = add(sky, l, omega * v[2]);
                    wall = add(wall, l, omega * (-v[0]).max(0.0));
                    for (o, n) in open.iter_mut().zip(normals) {
                        *o = add(*o, l, omega * (0..3).map(|k| v[k] * n[k]).sum::<f64>().max(0.0));
                    }
                }
                for (s, b) in sh.iter_mut().zip(sh9::basis(v)) {
                    for c in 0..3 {
                        s[c] += (l[c] * b * omega) as f32;
                    }
                }
            }
        }
        let level = add(sky, sun, mu);
        let sky_sh = sh9::irradiance(&sh, up).map(|e| e + NIGHT_FLOOR);
        // app.slang `slope_sky`: 0.6 + 0.4 n.up by day, the SH9 sky towards twilight.
        let x = ((3.0 - el) / 6.0).clamp(0.0, 1.0);
        let directional = x * x * (3.0 - 2.0 * x);
        let away = sh9::irradiance(&sh, [-1.0, 0.0, 0.0]);
        let wall_eng = std::array::from_fn(|c| directional * away[c] + 0.6 * (sky_sh[c] - directional * (sky_sh[c] - NIGHT_FLOOR)));
        let wall_phys = add(wall, level, 0.5 * self.albedo);

        // The band SH9 lacks, zonal term only, from the level irradiance: P4(n.up) (ADR 0300).
        let lack = luminance(sky) - luminance(sky_sh);
        let p4 = |u: f64| (35.0 * u.powi(4) - 30.0 * u * u + 3.0) / 8.0;
        let slopes = open.iter().zip(normals).map(|(o, n)| {
            // A face turned from the sun looks at its own shadow first: crossed strings over a long
            // face, shadow s face lengths wide (app.slang `slope_sky`).
            let ndl: f64 = (0..3).map(|k| n[k] * sun_dir[k]).sum();
            let s = (-ndl).max(0.0) / mu.max(1e-3);
            let seen = 0.5 * ((1.0 + s * s + 2.0 * s * n[2]).sqrt() - s - n[2]);
            let own_shadow = self.albedo * mu * luminance(sun) * (0.5 * (1.0 - n[2]) - seen);
            let truth = luminance(add(*o, level, 0.5 * (1.0 - n[2]) * self.albedo)) - own_shadow + 0.5 * (1.0 + n[2]) * luminance([NIGHT_FLOOR; 3]);
            let lobe = luminance(sh9::irradiance(&sh, n)) + (0.6 + 0.4 * n[2]) * luminance([NIGHT_FLOOR; 3]);
            [luminance(sky_sh) * (0.6 + 0.4 * n[2]) / truth, lobe / truth, (lobe + lack * p4(n[2]) - own_shadow) / truth]
        }).collect();

        // EV100 of a meter held at a level 18% card, and of the app's camera program for a
        // frame of 40% sky (3 to 25 deg, 60 to 120 deg from the sun), 40% open ground and 20%
        // shaded ground of 0.12 reflectance.
        let ev_level = (luminance(level) * 0.18 / PI * 100.0 / METER_K).log2();
        let mut hist = vec![0u32; HIST_BINS];
        for i in 0..40 {
            let l = sky_at(dir(3.0 + 22.0 * (i / 5) as f64 / 7.0, 60.0 + 15.0 * (i % 5) as f64));
            hist[hist_bin(luminance(l))] += 1;
        }
        hist[hist_bin(luminance(level) * 0.12 / PI)] += 40;
        hist[hist_bin(luminance(sky) * 0.12 / PI)] += 20;
        let ev_frame = ExposureProgram::handheld().settings_for(metered_luminance(&hist, 0.05, 0.95).unwrap()).ev100();

        Row {
            el,
            time: self.clock(el),
            sun,
            sky,
            sky_sh,
            zenith: sky_at(up),
            horizon: [0.0, 90.0, 180.0].map(|a| sky_at(dir(2.0, a))),
            wall_eng,
            wall_phys,
            wall_sky: wall,
            slopes,
            ev_level,
            ev_frame,
        }
    }
}

/// Slope (deg) and the azimuth it faces from the sun (deg).
const SLOPES: [(f64, f64); 9] = [(20.0, 180.0), (35.0, 0.0), (35.0, 90.0), (35.0, 180.0), (70.0, 0.0), (70.0, 90.0), (70.0, 180.0), (90.0, 90.0), (90.0, 180.0)];

/// Three significant digits, also at 0.002 lx.
fn sig(x: f64) -> String {
    let d = (2 - x.abs().max(1e-30).log10().floor() as i32).clamp(0, 6) as usize;
    format!("{x:.d$}")
}

fn kelvin(rgb: Rgb) -> String {
    cct(rgb).map_or("-".into(), |t| format!("{t:.0}"))
}

fn print(day: &Day, rows: &[Row]) {
    println!("Valley View stand, clear sky, AOD {:.3}, regional albedo {}", day.m.mie_ext[1] / 32.203952e-6 * 0.082, day.albedo);
    println!("\nLIGHT (lux; k = CCT in K). wall = open vertical face turned away from the sun");
    println!("{:>6} {:>6} {:>8} {:>5} {:>8} {:>6} {:>8} {:>7} {:>6} {:>8} {:>8} {:>8} {:>5} {:>5}",
        "sun", "MDT", "direct n", "k", "sky lvl", "k", "total", "dir/dif", "sh/int", "wall eng", "wall phy", "eng/phys", "EVlvl", "EVfrm");
    for r in rows {
        let mu = r.el.to_radians().sin().max(0.0);
        let (sun, sky) = (luminance(r.sun), luminance(r.sky));
        println!("{:>6} {:>6} {:>8} {:>5} {:>8} {:>6} {:>8} {:>7} {:>6.3} {:>8} {:>8} {:>8.2} {:>5.1} {:>5.1}",
            r.el, r.time, sig(sun), if sun > 0.0 { kelvin(r.sun) } else { "-".into() }, sig(sky), kelvin(r.sky), sig(sun * mu + sky), sig(sun * mu / sky),
            luminance(r.sky_sh) / sky, sig(luminance(r.wall_eng)), sig(luminance(r.wall_phys)), luminance(r.wall_eng) / luminance(r.wall_phys), r.ev_level, r.ev_frame);
    }
    println!("\nSKY (cd/m2; k = CCT; r/g b/g linear Rec.709). Horizon is 2 deg up: sunward, 90 deg off, opposite");
    println!("{:>6} {:>8} {:>6} {:>5} {:>5} {:>8} {:>6} {:>8} {:>6} {:>5} {:>5} {:>8} {:>6}",
        "sun", "zenith", "k", "r/g", "b/g", "h sun", "k", "h 90", "k", "r/g", "b/g", "h opp", "k");
    for r in rows {
        let [a, b, c] = r.horizon;
        let z = r.zenith;
        println!("{:>6} {:>8} {:>6} {:>5.2} {:>5.2} {:>8} {:>6} {:>8} {:>6} {:>5.2} {:>5.2} {:>8} {:>6}",
            r.el, sig(luminance(z)), kelvin(z), z[0] / z[1], z[2] / z[1], sig(luminance(a)), kelvin(a),
            sig(luminance(b)), kelvin(b), b[0] / b[1], b[2] / b[1], sig(luminance(c)), kelvin(c));
    }
    println!("\nLIGHT WITHOUT THE BEAM ON OPEN SLOPES, luminance over truth: 0.6 + 0.4 n.up | SH9 | as the app now (ADR 0300)");
    print!("{:>6}", "sun");
    for (t, a) in SLOPES {
        print!(" {:>14}", format!("{t}deg az{a}"));
    }
    println!();
    for r in rows {
        print!("{:>6}", r.el);
        for s in &r.slopes {
            print!(" {:>4.2} {:>4.2} {:>4.2}", s[0], s[1], s[2]);
        }
        println!();
    }
}

#[test]
fn light_of_the_day() {
    let day = Day::new();
    let els: Vec<f64> = env("STW_HOUR_EL").map_or(ELEVATIONS.to_vec(), |s| s.split(',').map(|x| x.parse().unwrap()).collect());
    let rows: Vec<Row> = els.par_iter().map(|&el| day.row(el)).collect();
    print(&day, &rows);
    for r in &rows {
        assert!(luminance(r.sky) > 0.0 && r.ev_level.is_finite(), "sun {}", r.el);
    }
    if ["STW_HOUR_EL", "STW_HOUR_DATE", "STW_HOUR_AOD", "STW_HOUR_ALBEDO"].iter().any(|n| env(n).is_some()) {
        return; // a case of the caller's own: print only
    }
    for w in rows.windows(2) {
        assert!(luminance(w[1].sky) > luminance(w[0].sky), "the level sky must brighten from sun {} to {}", w[0].el, w[1].el);
    }
    for (el, beam, clean, median) in SOLRAD {
        let r = rows.iter().find(|r| r.el == el).unwrap();
        let (b, s) = (luminance(r.sun) / 1e3, luminance(r.sky) / 1e3);
        assert!((b / (beam * AU_15_JULY) - 1.0).abs() < 0.08, "sun {el}: beam {b:.1} klx, measured {beam} at 1 AU");
        assert!(s > 0.93 * clean * AU_15_JULY && s < median * AU_15_JULY, "sun {el}: level sky {s:.2} klx, measured {clean} (cleanest quarter) to {median} (median) at 1 AU");
    }
    // Slopes as the app lights them now (ADR 0300).
    for r in rows.iter().filter(|r| r.el >= -6.0) {
        for (s, at) in r.slopes.iter().zip(SLOPES) {
            assert!((s[2] - 1.0).abs() < 0.2, "sun {}: slope {} deg facing {} deg from the sun gets {:.2} of its light", r.el, at.0, at.1, s[2]);
        }
    }
}

/// Measured at NOAA SOLRAD Salt Lake City (40.77 N, 1,288 m), 1-minute data of 25 June to 5
/// August 2015 to 2026, reduced by lane hour-1300 (2026-12-25): sun height, then klx at 1 AU:
/// direct normal and level sky of the clearest quarter of the clear half days (the engine's AOD
/// 0.05 is a clean summer day too), level sky of the median clear half day. The station measures
/// W/m2; the lux are libRadtran efficacies, which adds a few percent. 5 deg is left out: 13 half
/// days and refraction.
const SOLRAD: [(f64, f64, f64, f64); 7] = [
    (10.0, 53.6, 5.37, 6.24),
    (15.0, 68.9, 6.42, 7.76),
    (20.0, 82.1, 7.17, 8.83),
    (30.0, 94.7, 8.03, 9.98),
    (45.0, 104.0, 9.01, 11.5),
    (60.0, 109.0, 9.62, 12.8),
    (70.0, 110.0, 9.96, 12.5),
];
/// Sunlight on 15 July over sunlight at 1 AU.
const AU_15_JULY: f64 = 0.968;
