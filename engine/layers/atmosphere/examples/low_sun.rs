//! Clear-sky light at a low sun over the Valley View stand, CPU only: how it changes from one
//! minute to the next, the sky around the horizon, side-lit haze, sunlit against shaded faces.
//!
//! `cargo run --release -p stw-atmosphere --example low_sun -- [UTC] [AOD] [GROUND_ALBEDO] [HEIGHT_M] [EL]`
//! Defaults 2026-07-16T02:00, 0.05, 0.15, 1500. EL (deg, geometric) replaces the Sun's height.

use rayon::prelude::*;
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::{MULTISCATTER_DIRS, MULTISCATTER_SIZE, MULTISCATTER_STEPS, TRANSMITTANCE_SIZE, TRANSMITTANCE_STEPS};
use stw_atmosphere::model::{Luts, Model, Rgb, aerial_perspective, build_multiscatter_lut, build_transmittance_lut, refraction_deg, sky_radiance, sun_irradiance_at};
use stw_celestial::spectral::rec709_to_photometric as lux;
use stw_celestial::{EarthOrientation, SkyState, Tt, az_el};

const STAND: (f64, f64) = (40.684627, -111.79797);
const PI: f64 = std::f64::consts::PI;

/// CIE 1931 x, y and McCamy's colour temperature of a linear Rec.709 colour.
fn cct(c: Rgb) -> (f64, f64, f64) {
    let x = 0.4124 * c[0] + 0.3576 * c[1] + 0.1805 * c[2];
    let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let z = 0.0193 * c[0] + 0.1192 * c[1] + 0.9505 * c[2];
    let (cx, cy) = (x / (x + y + z), y / (x + y + z));
    let n = (cx - 0.3320) / (0.1858 - cy);
    (((449.0 * n + 3525.0) * n + 6823.3) * n + 5520.33, cx, cy)
}

fn show(name: &str, c: Rgb) {
    let (t, x, y) = cct(c);
    println!("{name:<34} {:9.0}  rgb {:8.3} {:8.3} {:8.3}  r/g {:.3} b/g {:.3}  CCT {t:6.0}  xy {x:.4} {y:.4}", lux(c), c[0], c[1], c[2], c[0] / c[1], c[2] / c[1]);
}

fn dir(el: f64, az: f64) -> Rgb {
    let ((s, c), (sa, ca)) = (el.to_radians().sin_cos(), az.to_radians().sin_cos());
    [c * ca, c * sa, s]
}

fn mul(a: Rgb, k: f64) -> Rgb {
    a.map(|v| v * k)
}

fn add(a: Rgb, b: Rgb) -> Rgb {
    std::array::from_fn(|c| a[c] + b[c])
}

struct Air {
    p: AtmosphereParams,
    m: Model,
    luts: Luts,
    toa: [f32; 3],
    eye: Rgb,
}

impl Air {
    fn sky(&self, v: Rgb, sun: Rgb) -> Rgb {
        let l = sky_radiance(&self.m, &self.luts, self.eye, v, sun, 96);
        std::array::from_fn(|c| l[c] * self.toa[c] as f64)
    }

    /// Sky irradiance on each normal, 2 x 4 deg cells.
    fn dome(&self, sun: Rgb, normals: &[Rgb]) -> Vec<Rgb> {
        let cells: Vec<(Rgb, Rgb)> = (0..45usize * 90)
            .into_par_iter()
            .map(|i| {
                let (e, a) = ((i / 90) as f64 * 2.0, (i % 90) as f64 * 4.0 + 2.0);
                let w = ((e + 2.0).to_radians().sin() - e.to_radians().sin()) * 4f64.to_radians();
                let v = dir(e + 1.0, a);
                (v, mul(self.sky(v, sun), w))
            })
            .collect();
        normals
            .iter()
            .map(|n| cells.iter().fold([0.0; 3], |s, (v, l)| add(s, mul(*l, (v[0] * n[0] + v[1] * n[1] + v[2] * n[2]).max(0.0)))))
            .collect()
    }

    fn beam(&self, sun: Rgb) -> Rgb {
        sun_irradiance_at(self.eye, sun, self.toa, &self.p).map(f64::from)
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize, d: f64| a.get(i).map_or(d, |s| s.parse().expect("number"));
    let utc = a.first().map_or("2026-07-16T02:00", |s| s.as_str());
    let f: Vec<u32> = utc.split(['-', 'T', ':']).map(|s| s.parse().expect("UTC")).collect();
    let (aod, rho, h) = (num(1, 0.05), num(2, 0.15), num(3, 1500.0));
    let (la, lo) = (STAND.0.to_radians(), STAND.1.to_radians());
    let obs = stw_planet_shape::geodetic_to_ecef(la, lo, h);
    let jd = stw_celestial::time::julian_day(f[0] as i32, f[1], f[2]) + (f[3] as f64 + f[4] as f64 / 60.0) / 24.0;
    let at = |min: f64| {
        let t = Tt::from_jd_utc(jd + min / 1440.0);
        let s = SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).expect("ephemeris");
        let (az, el) = az_el(la, lo, obs, s.sun.pos_ecef);
        (az.to_degrees(), el.to_degrees(), s.sun_irradiance_toa)
    };
    let (az0, el0, toa) = at(0.0);
    let el0 = num(4, el0);

    let band = AtmosphereParams::natural_present_slc_clean_summer().scattering_band;
    let p = AtmosphereParams { scattering_band: band, ..AtmosphereParams::natural_present_slc().with_aod550(aod as f32) };
    let mut m = Model::new(&p);
    m.albedo = [rho; 3];
    let ([tw, th], [mw, mh]) = (TRANSMITTANCE_SIZE.map(|x| x as usize), MULTISCATTER_SIZE.map(|x| x as usize));
    let trans = build_transmittance_lut(&p, tw, th, TRANSMITTANCE_STEPS as usize);
    let (multiscatter, multiscatter_albedo) = build_multiscatter_lut(&p, &trans, mw, mh, MULTISCATTER_DIRS as usize, MULTISCATTER_STEPS as usize);
    let eye = [0.0, 0.0, m.bottom + (h - p.ground_altitude_m as f64).max(2.0)];
    let air = Air { p, m, luts: Luts { transmittance: trans, multiscatter, multiscatter_albedo }, toa, eye };
    let up = [0.0, 0.0, 1.0];

    println!("{utc} UTC, AOD {aod}, ground albedo {rho}, {h} m: Sun azimuth {az0:.2}, elevation {el0:.3} deg geometric, {:.3} apparent", el0 + refraction_deg(el0, h));
    println!("\nMINUTES (lx; change per minute from the neighbours)");
    println!("{:>5} {:>7} {:>7} {:>7} {:>7} {:>7} {:>7} {:>6} {:>7} {:>7}", "min", "az", "el", "beam", "CCT", "level", "sky", "sun/sky", "sky CCT", "shadow");
    let row = |min: f64| {
        let (az, el, _) = at(min);
        let sun = dir(el, 0.0);
        let (b, s) = (air.beam(sun), air.dome(sun, &[up])[0]);
        (az, el, b, mul(b, sun[2]), s)
    };
    for k in -5..=5 {
        let min = k as f64 * 5.0;
        let (az, el, b, lv, s) = row(min);
        println!("{min:>5} {az:>7.2} {el:>7.3} {:>7.0} {:>7.0} {:>7.0} {:>7.0} {:>7.2} {:>7.0} {:>7.2}", lux(b), cct(b).0, lux(add(lv, s)), lux(s), lux(lv) / lux(s), cct(s).0, 1.0 / el.to_radians().tan());
    }
    let (p1, p0) = (row(1.0), row(-1.0));
    let rate = |x: Rgb, y: Rgb| 50.0 * (lux(x) / lux(y)).ln();
    println!("at 0 min, % per minute: beam {:.2}, level {:.2}, sky {:.2}; beam CCT {:.1} K per minute; Sun {:.3} deg per minute", rate(p1.2, p0.2), rate(add(p1.3, p1.4), add(p0.3, p0.4)), rate(p1.4, p0.4), (cct(p1.2).0 - cct(p0.2).0) / 2.0, (p1.1 - p0.1) / 2.0);

    // Faces: the Sun is at azimuth 0. The valley below the horizon is an open plain of `rho`.
    let sun = dir(el0, 0.0);
    let faces = [("level", 90.0, 0.0), ("35 deg slope to the Sun", 55.0, 0.0), ("wall to the Sun", 0.0, 0.0), ("35 deg slope away", 55.0, 180.0), ("wall away", 0.0, 180.0), ("wall 90 deg off", 0.0, 90.0)];
    let normals: Vec<Rgb> = faces.iter().map(|f| dir(f.1, f.2)).collect();
    let (b, e) = (air.beam(sun), air.dome(sun, &normals));
    let level = add(mul(b, sun[2]), e[0]);
    println!("\nLIGHT (lx)");
    show("beam, normal", b);
    show("beam, level", mul(b, sun[2]));
    show("global, level", level);
    for ((n, f), e) in normals.iter().zip(&faces).zip(&e) {
        show(&format!("{}: sky", f.0), *e);
        let all = add(add(*e, mul(level, rho * 0.5 * (1.0 - n[2]))), mul(b, (n[0] * sun[0] + n[2] * sun[2]).max(0.0)));
        show(&format!("{}: sun, sky, plain", f.0), all);
    }

    println!("\nSKY (cd/m2), azimuth from the Sun, elevation");
    show("zenith", air.sky(up, sun));
    for az in [0.0, 30.0, 60.0, 90.0, 135.0, 180.0] {
        for el in [2.0, 5.0, 9.0, 20.0, 45.0] {
            show(&format!("az {az:3.0} el {el:2.0}"), air.sky(dir(el, az), sun));
        }
    }

    println!("\nHAZE, level path: share of the sky 2 deg up at the same azimuth");
    for az in [0.0, 15.0, 30.0, 60.0, 90.0, 135.0, 180.0] {
        for km in [2.0, 5.0, 10.0, 20.0] {
            let (l, t) = aerial_perspective(&air.m, &air.luts, air.eye, dir(0.5, az), sun, km * 1e3, 200);
            let l: Rgb = std::array::from_fn(|c| l[c] * air.toa[c] as f64);
            let slope = add(mul(e[3], 0.10 / PI), [0.0; 3]);
            let seen: Rgb = std::array::from_fn(|c| slope[c] * t[c] + l[c]);
            show(&format!("az {az:3.0} {km:2.0} km T {:.2} air/sky {:.2}", t[1], lux(l) / lux(air.sky(dir(2.0, az), sun))), l);
            if km == 10.0 {
                show("   shaded slope of 0.10 behind it", seen);
            }
        }
    }

    let w = [level[1] / level[0], 1.0, level[1] / level[2]];
    println!("\nWHITE BALANCE (level card): full gains {w:.3?}");
    for keep in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let g: Rgb = std::array::from_fn(|c| [0.8917f64, 1.0, 1.0918][c].powf(keep) * w[c].powf(1.0 - keep));
        let on = |x: Rgb| cct(std::array::from_fn(|c| x[c] * g[c])).0;
        println!("keep {keep:.2}: gains {g:.3?}  card in the beam {:.0} K, level card {:.0} K, shaded slope {:.0} K, zenith {:.0} K", on(b), on(level), on(e[3]), on(air.sky(up, sun)));
    }
}
