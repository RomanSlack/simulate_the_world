//! Twilight sky of the engine's model against published measurements (time-slider-0006, ADR 0108):
//! global horizontal illuminance after Janiczek and DeYoung 1987 (USNO Circular 171) and zenith
//! V brightness after Patat et al. 2006 (A&A 455, 385, Paranal, sun -5 to -15 deg), and the sky's
//! colour (r/g, b/g linear Rec.709) at the zenith, towards the sun and away from it.
//! `cargo run --release -p stw-atmosphere --example twilight_table`
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::model::*;
use stw_atmosphere::lut_pass::{MULTISCATTER_DIRS, MULTISCATTER_SIZE, MULTISCATTER_STEPS};

fn usno_lux(alt: f64) -> f64 {
    let x = alt / 90.0;
    let c = match alt {
        a if a > 5.0 => [3.05, 13.28, -45.98, 64.33],
        a if a > -0.8 => [2.88, 22.26, -207.64, 1034.30],
        a if a > -5.0 => [2.88, 21.81, -258.11, -858.36],
        a if a > -12.0 => [2.70, 12.17, -431.69, -1899.83],
        _ => [13.84, 262.72, 1447.42, 2797.93],
    };
    10f64.powf(c[0] + x * (c[1] + x * (c[2] + x * c[3])))
}

fn main() {
    let p = AtmosphereParams::natural_present_slc_clean_summer(); // clean air, as over Paranal
    let toa = [190.0f64, 196.0, 206.0]; // celestial's Rec.709 split at 1 au
    let m = Model::new(&p);
    let t = build_transmittance_lut(&p, 512, 128, 500);
    let [mw, mh] = MULTISCATTER_SIZE;
    let k: usize = std::env::args().nth(1).map_or(1, |s| s.parse().unwrap());
    let (ms, ms_a) = build_multiscatter_lut(&p, &t, mw as usize * k, mh as usize * k, MULTISCATTER_DIRS as usize, MULTISCATTER_STEPS as usize);
    let luts = Luts { transmittance: t, multiscatter: ms, multiscatter_albedo: ms_a };
    let obs = [0.0, 0.0, m.bottom + 1.0];
    let y = |c: [f64; 3]| 683.0 * (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]);
    println!("el   E_sky_lx  USNO_lx  | zenith cd/m2  Patat V | r/g b/g zenith | sunward 5, 20 deg | away 3, 8, 20 deg");
    for e in [6.0f64, 3.0, 0.0, -1.0, -2.0, -3.0, -4.0, -5.0, -6.0, -7.0, -8.0, -9.0, -10.0, -12.0, -14.0, -16.0, -18.0] {
        let er = e.to_radians();
        let sun = [er.cos(), 0.0, er.sin()];
        let l = |az: f64, el: f64| {
            let (a, h) = (az.to_radians(), el.to_radians());
            let v = [h.cos() * a.cos(), h.cos() * a.sin(), h.sin()];
            let r = m.scattered_to_rgb(sky_radiance_parts(&m, &luts, obs, v, sun, 256).bands(m.mie_phase(dot(v, sun))));
            std::array::from_fn::<f64, 3, _>(|c| r[c] * toa[c])
        };
        let mut e_sky = [0.0f64; 3];
        for i in 0..18 {
            for j in 0..12 {
                let (h0, h1) = ((i as f64 * 5.0).to_radians().sin(), ((i + 1) as f64 * 5.0).to_radians().sin());
                let s = 0.5 * (h0 + h1);
                let v = l(j as f64 * 15.0 + 7.5, s.asin().to_degrees());
                for c in 0..3 {
                    e_sky[c] += v[c] * s * (h1 - h0) * 30f64.to_radians();
                }
            }
        }
        let z = l(0.0, 90.0);
        let d = -e - 5.0;
        let patat = if (0.0..=10.0).contains(&d) { 10.8e4 * 10f64.powf(-0.4 * (11.84 + 1.518 * d - 0.057 * d * d)) } else { f64::NAN };
        let f = |c: [f64; 3]| format!("{:9.3e} {:.2} {:.2}", y(c), c[0] / c[1], c[2] / c[1]);
        println!("{e:5.1} {:9.3e} {:9.3e} | {:9.3e} {patat:9.3e} | {:.2} {:.2} (E {:.2} {:.2}) | {} | {} | {} | {} | {}", y(e_sky), usno_lux(e), y(z), z[0] / z[1], z[2] / z[1], e_sky[0] / e_sky[1], e_sky[2] / e_sky[1], f(l(0.0, 5.0)), f(l(0.0, 20.0)), f(l(180.0, 3.0)), f(l(180.0, 8.0)), f(l(180.0, 20.0)));
    }
}
