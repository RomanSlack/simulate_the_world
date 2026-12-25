//! Light on the Valley View at one moment, from the CPU models only (no GPU): Sun position,
//! direct and diffuse irradiance, sky luminance and colour, and the light on a slope that
//! faces away from the Sun, against what the app gives such a slope.
//!
//! `hour_light UTC AOD GROUND_ALBEDO [LAT LON HEIGHT_M HEADING VIEW_EL]`, UTC as 2026-07-15T14:00.
//! Defaults: the vv014 stand. Irradiance is in the engine's Rec.709 W/m2 (ADR 0034).

use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::{MULTISCATTER_DIRS, MULTISCATTER_SIZE, MULTISCATTER_STEPS, TRANSMITTANCE_SIZE, TRANSMITTANCE_STEPS};
use stw_atmosphere::model::{Luts, Model, Rgb, aerial_perspective, build_multiscatter_lut, build_transmittance_lut, refraction_deg, sky_radiance, sun_irradiance_at};
use stw_atmosphere::params::SCATTERING_BAND_KURUCZ_REC709;
use stw_celestial::spectral::rec709_to_photometric;
use stw_celestial::{EarthOrientation, SkyState, Tt, az_el};

const PI: f64 = std::f64::consts::PI;

/// Correlated colour temperature, Hernandez-Andres et al. 1999 (3,000 to 800,000 K), and CIE xy.
fn cct(c: Rgb) -> (f64, f64, f64) {
    let x = 0.4124 * c[0] + 0.3576 * c[1] + 0.1805 * c[2];
    let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let z = 0.0193 * c[0] + 0.1192 * c[1] + 0.9505 * c[2];
    let (cx, cy) = (x / (x + y + z), y / (x + y + z));
    let n = (cx - 0.3366) / (cy - 0.1735);
    let lo = -949.86315 + 6253.80338 * (-n / 0.92159).exp() + 28.70599 * (-n / 0.20039).exp() + 0.00004 * (-n / 0.07125).exp();
    let hi = 36284.48953 + 0.00228 * (-((cx - 0.3356) / (cy - 0.1691)) / 0.07861).exp() + 5.4535e-36 * (-((cx - 0.3356) / (cy - 0.1691)) / 0.01543).exp();
    (if lo > 50_000.0 { hi } else { lo }, cx, cy)
}

fn dir(el: f64, az: f64) -> [f64; 3] {
    let (e, a) = (el.to_radians(), az.to_radians());
    [e.cos() * a.sin(), e.cos() * a.cos(), e.sin()]
}

fn show(name: &str, e: Rgb, unit: &str) {
    let (t, x, y) = cct(e);
    println!("{name:<44} rgb {:8.3} {:8.3} {:8.3}  r/g {:.3} b/g {:.3}  {:9.0} {unit}  CCT {t:6.0} K  xy {x:.4} {y:.4}", e[0], e[1], e[2], e[0] / e[1], e[2] / e[1], rec709_to_photometric(e));
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize, d: f64| a.get(i).map_or(d, |s| s.parse().expect("number"));
    let utc = a.first().map_or("2026-07-15T14:00", |s| s.as_str());
    let f: Vec<u32> = utc.split(['-', 'T', ':']).map(|s| s.parse().expect("UTC")).collect();
    let (aod, rho_g) = (num(1, 0.05), num(2, 0.2));
    let (lat, lon, height, heading, view_el) = (num(3, 40.684627), num(4, -111.79797), num(5, 1500.0), num(6, 145.63), num(7, 8.0));

    let sky = SkyState::compute(Tt::from_utc(f[0] as i32, f[1], f[2], f[3], f[4], 0.0), EarthOrientation::from_utc_offsets(37.0, 0.0)).expect("ephemeris");
    let (la, lo) = (lat.to_radians(), lon.to_radians());
    let obs = stw_planet_shape::geodetic_to_ecef(la, lo, height);
    let (az, el) = az_el(la, lo, obs, obs + sky.sun_dir_from(obs) * 1e9);
    let (az, el) = (az.to_degrees(), el.to_degrees());
    let el_app = el + refraction_deg(el, height);
    println!("{utc} UTC  sun azimuth {az:.3}  elevation {el:.3} geometric, {el_app:.3} apparent; shadow length {:.3} x height; AOD {aod}, valley albedo {rho_g}", 1.0 / el_app.to_radians().tan());

    let p = AtmosphereParams { scattering_band: SCATTERING_BAND_KURUCZ_REC709, ..AtmosphereParams::natural_present_slc().with_aod550(aod as f32) };
    let mut m = Model::new(&p);
    m.albedo = [rho_g; 3];
    let trans = build_transmittance_lut(&p, TRANSMITTANCE_SIZE[0] as usize, TRANSMITTANCE_SIZE[1] as usize, TRANSMITTANCE_STEPS as usize);
    let (multiscatter, multiscatter_albedo) = build_multiscatter_lut(&p, &trans, MULTISCATTER_SIZE[0] as usize, MULTISCATTER_SIZE[1] as usize, MULTISCATTER_DIRS as usize, MULTISCATTER_STEPS as usize);
    let luts = Luts { transmittance: trans, multiscatter, multiscatter_albedo };
    let pos = [0.0, 0.0, m.bottom + (height - p.ground_altitude_m as f64).max(2.0)];
    let sun = dir(el_app, az);
    let toa = sky.sun_irradiance_toa;
    let scaled = |l: Rgb| [0, 1, 2].map(|c| l[c] * toa[c] as f64);
    let l_sky = |el: f64, az: f64| scaled(sky_radiance(&m, &luts, pos, dir(el, az), sun, 64));

    let beam = sun_irradiance_at(pos, sun, toa, &p).map(|v| v as f64);
    let s_h = beam.map(|v| v * el_app.to_radians().sin());

    // The dome, 2 degree cells. `irr` integrates it over the cosine of a normal, and the
    // valley below the horizon as a sunlit Lambertian plain seen without air.
    let step = 2.0f64;
    let n_az = (360.0 / step) as usize;
    let dome: Vec<([f64; 3], Rgb, f64)> = (0..(90.0 / step) as usize)
        .flat_map(|i| (0..n_az).map(move |j| ((i as f64 + 0.5) * step, (j as f64 + 0.5) * step)))
        .map(|(e, z)| {
            let w = ((e + step / 2.0).to_radians().sin() - (e - step / 2.0).to_radians().sin()) * step.to_radians();
            (dir(e, z), l_sky(e, z), w)
        })
        .collect();
    let irr = |n: [f64; 3]| {
        let mut e = [0.0; 3];
        for (d, l, w) in &dome {
            let c = (d[0] * n[0] + d[1] * n[1] + d[2] * n[2]).max(0.0) * w;
            for k in 0..3 {
                e[k] += l[k] * c;
            }
        }
        e
    };
    let k_h = irr([0.0, 0.0, 1.0]);
    show("direct, on the beam", beam, "lx");
    show("direct, level", s_h, "lx");
    show("diffuse, level", k_h, "lx");
    show("global, level", [0, 1, 2].map(|c| s_h[c] + k_h[c]), "lx");
    println!("diffuse/global {:.3}; diffuse/direct-normal {:.3} (photometric)", rec709_to_photometric(k_h) / rec709_to_photometric([0, 1, 2].map(|c| s_h[c] + k_h[c])), rec709_to_photometric(k_h) / rec709_to_photometric(beam));
    for (n, e, z) in [("sky zenith", 90.0, 0.0), ("sky 20 deg up at the view heading", 20.0, heading), ("sky 10 deg up at the view heading", 10.0, heading), ("sky 10 deg up under the Sun", 10.0, az), ("sky 10 deg up opposite the Sun", 10.0, az + 180.0), ("sky 45 deg up opposite the Sun", 45.0, az + 180.0), ("sky 2 deg up opposite the Sun", 2.0, az + 180.0)] {
        show(n, l_sky(e, z), "cd/m2");
    }

    // The app's `atmosphere.sky_sh9`: the whole sphere, lit ground and the air above it included.
    let mut sh = [[0.0f64; 3]; 9];
    let mut add = |d: [f64; 3], l: &Rgb, w: f64| {
        for (k, b) in stw_atmosphere::sh9::basis(d).iter().enumerate() {
            for c in 0..3 {
                sh[k][c] += l[c] * b * w;
            }
        }
    };
    for (d, l, w) in &dome {
        add(*d, l, *w);
        let below = scaled(sky_radiance(&m, &luts, pos, [d[0], d[1], -d[2]], sun, 32));
        add([d[0], d[1], -d[2]], &below, *w);
    }
    let sh = sh.map(|c| c.map(|v| v as f32));

    println!("\nSlopes facing away from the Sun. 'true': dome integral plus sunlit valley floor below the horizon. 'app': sky_w (0.6 + 0.4 n.up), no bounce.");
    let e_g = [0, 1, 2].map(|c| s_h[c] + k_h[c]);
    for (face, a0) in [("away from the Sun", az + 180.0), ("west", 270.0), ("at the vv014 viewer", heading + 180.0)] {
        for tilt in [20.0, 35.0, 50.0, 70.0f64] {
            let n = dir(90.0 - tilt, a0);
            let cs = n[0] * sun[0] + n[1] * sun[1] + n[2] * sun[2];
            let e_sky = irr(n);
            let e_b = e_g.map(|v| v * rho_g * 0.5 * (1.0 - n[2]));
            let t = [0, 1, 2].map(|c| e_sky[c] + e_b[c]);
            let ap = k_h.map(|v| v * (0.6 + 0.4 * n[2]));
            let y = rec709_to_photometric;
            let s9 = stw_atmosphere::sh9::irradiance(&sh, n);
            println!("{face:<20} tilt {tilt:2.0}  sun cos {cs:6.3}  true {:6.0} lx (sky {:6.0}, valley {:5.0}) CCT {:6.0} | app {:6.0} lx CCT {:6.0} | app/true Y {:.3} r {:.3} g {:.3} b {:.3} | SH9/true Y {:.3} r {:.3} b {:.3}", y(t), y(e_sky), y(e_b), cct(t).0, y(ap), cct(ap).0, y(ap) / y(t), ap[0] / t[0], ap[1] / t[1], ap[2] / t[2], y(s9) / y(t), s9[0] / t[0], s9[2] / t[2]);
        }
    }

    println!("\nAir in front of a shaded 35 degree slope (rho .05 .06 .035, a conifer and oak stand; and .25 rock), view {view_el} deg up; sky at 12 deg.");
    let n = dir(55.0, az + 180.0);
    let e = irr(n);
    let e_b = e_g.map(|v| v * rho_g * 0.5 * (1.0 - n[2]));
    for (hn, h) in [("given heading", heading), ("vv001 heading 69.6", 69.55), ("olympus-air 95", 95.0)] {
        let sky_l = l_sky(12.0, h);
        for km in [0.5, 1.0, 2.0, 3.0, 5.0, 10.0, 15.0] {
            let (air, t) = aerial_perspective(&m, &luts, pos, dir(view_el, h), sun, km * 1e3, 200);
            let air = scaled(air);
            let y = rec709_to_photometric;
            let on = |rho: Rgb| [0, 1, 2].map(|c| rho[c] / PI * (e[c] + e_b[c]) * t[c] + air[c]);
            let (v, r) = (on([0.05, 0.06, 0.035]), on([0.25; 3]));
            println!("{hn:<20} {km:4.0} km  T {:.3} {:.3} {:.3}  air/sky {:.3}  stand/sky {:.3} (r/g {:.2} b/g {:.2})  rock/sky {:.3}  sky {:5.0} cd/m2 r/g {:.2} b/g {:.2}", t[0], t[1], t[2], y(air) / y(sky_l), y(v) / y(sky_l), v[0] / v[1], v[2] / v[1], y(r) / y(sky_l), y(sky_l), sky_l[0] / sky_l[1], sky_l[2] / sky_l[1]);
        }
    }
}
