//! Clear-sky light of one instant at one place, from the engine's CPU model (swarm hour-0530):
//! Sun and Moon from `celestial`, light on level ground and on upright walls, the sky along the
//! Sun's vertical plane, and the sky behind a skyline. Two instants with the Sun at one height
//! must print the same light (`--el` sets the height by hand).
//!
//! `cargo run --release -p stw-atmosphere --example hour_light -- 2026-07-15T11:30 [LAT,LON,H] [--aod X] [--el DEG] [--json RAYS]`
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::{MULTISCATTER_DIRS, MULTISCATTER_SIZE, MULTISCATTER_STEPS};
use stw_atmosphere::model::*;
use stw_celestial::{EarthOrientation, SkyState, Tt, az_el};
use stw_planet_shape::geodetic_to_ecef;

/// Illuminance (lx) on level ground, mean clear sky: Janiczek and DeYoung 1987, USNO Circular 171.
fn usno_lux(alt: f64) -> f64 {
    let x = alt / 90.0;
    let c = match alt {
        a if a > 20.0 => [3.74, 3.97, -4.07, 1.47],
        a if a > 5.0 => [3.05, 13.28, -45.98, 64.33],
        a if a > -0.8 => [2.88, 22.26, -207.64, 1034.30],
        a if a > -5.0 => [2.88, 21.81, -258.11, -858.36],
        a if a > -12.0 => [2.70, 12.17, -431.69, -1899.83],
        _ => [13.84, 262.72, 1447.42, 2797.93],
    };
    10f64.powf(c[0] + x * (c[1] + x * (c[2] + x * c[3])))
}

fn lum(c: [f64; 3]) -> f64 {
    683.0 * (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2])
}

/// CIE 1931 x, y and McCamy's correlated colour temperature of a linear Rec.709 colour.
fn xy_cct(c: [f64; 3]) -> (f64, f64, f64) {
    let x = 0.4124 * c[0] + 0.3576 * c[1] + 0.1805 * c[2];
    let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let z = 0.0193 * c[0] + 0.1192 * c[1] + 0.9505 * c[2];
    let (x, y) = (x / (x + y + z), y / (x + y + z));
    let n = (x - 0.3320) / (0.1858 - y);
    (x, y, ((449.0 * n + 3525.0) * n + 6823.3) * n + 5520.33)
}

fn show(name: &str, c: [f64; 3]) {
    let (x, y, t) = xy_cct(c);
    println!("{name:<26} {:10.4} | r/g {:.3} b/g {:.3} | x {x:.4} y {y:.4} CCT {t:6.0}", lum(c), c[0] / c[1], c[2] / c[1]);
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str| a.iter().position(|x| x == k).map(|i| a[i + 1].clone());
    let when = a.first().expect("UTC like 2026-07-15T11:30");
    let n: Vec<u32> = when.split(['-', 'T', ':']).map(|s| s.parse().unwrap()).collect();
    let place: Vec<f64> = a.get(1).filter(|s| !s.starts_with("--")).map_or(vec![40.701214, -111.858794, 1300.0], |s| s.split(',').map(|v| v.parse().unwrap()).collect());
    let (lat, lon) = (place[0].to_radians(), place[1].to_radians());
    let eye = geodetic_to_ecef(lat, lon, place[2]);
    let t = Tt::from_utc(n[0] as i32, n[1], n[2], n[3], n[4], 0.0);
    let sky = SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).expect("date");
    let (az, el) = az_el(lat, lon, eye, sky.sun.pos_ecef);
    let (maz, mel) = az_el(lat, lon, eye, sky.moon.pos_ecef);
    let el = opt("--el").map_or(el.to_degrees(), |s| s.parse().unwrap());
    println!("{when} UTC at {:.4} {:.4}: Sun az {:.2} el {el:.3} deg (geometric), Moon az {:.1} el {:.1} lit {:.3}", place[0], place[1], az.to_degrees(), maz.to_degrees(), mel.to_degrees(), sky.moon_phase(eye).1);

    let mut p = AtmosphereParams::natural_present_slc_clean_summer();
    if let Some(x) = opt("--aod") {
        p = AtmosphereParams { scattering_band: p.scattering_band, ..AtmosphereParams::natural_present_slc().with_aod550(x.parse().unwrap()) };
    }
    let toa = sky.sun_irradiance_toa.map(f64::from);
    println!("light above the air, W m^-2 per Rec.709 channel: {toa:.2?}");
    let m = Model::new(&p);
    let tr = build_transmittance_lut(&p, 512, 128, 500);
    let [mw, mh] = MULTISCATTER_SIZE;
    let (ms, ms_a) = build_multiscatter_lut(&p, &tr, mw as usize, mh as usize, MULTISCATTER_DIRS as usize, MULTISCATTER_STEPS as usize);
    let luts = Luts { transmittance: tr, multiscatter: ms, multiscatter_albedo: ms_a };
    let pos = [0.0, 0.0, m.bottom + 1.7];
    let s = [el.to_radians().cos(), 0.0, el.to_radians().sin()];
    // azimuth from the Sun, height, both in degrees
    let l = |da: f64, h: f64| -> [f64; 3] {
        let (da, h) = (da.to_radians(), h.to_radians());
        let v = [h.cos() * da.cos(), h.cos() * da.sin(), h.sin()];
        let r = sky_radiance_parts(&m, &luts, pos, v, s, 192).radiance(m.mie_phase(dot(v, s)));
        std::array::from_fn(|c| r[c] * toa[c])
    };
    // Light on level ground and on upright walls facing the Sun and away from it (sky only).
    let (mut flat, mut toward, mut away) = ([0.0; 3], [0.0; 3], [0.0; 3]);
    let mut ridge = [0.0; 3]; // level ground behind a dark 8 deg ridge, 60 deg to each side of the Sun
    let mut sh = [[0.0f32; 3]; 9]; // the nine coefficients the app shades with
    let (nh, na) = (30, 24);
    for i in 0..nh {
        // crowded at the horizon, where the light is at low sun
        let h = |k: usize| 90.0 * (k as f64 / nh as f64).powi(2);
        let (h0, h1) = (h(i).to_radians(), h(i + 1).to_radians());
        let hm = 0.5 * (h0 + h1);
        let dw = (h1.sin() - h0.sin()) * std::f64::consts::TAU / na as f64;
        for j in 0..na {
            let da = (j as f64 + 0.5) * 360.0 / na as f64;
            let v = l(da, hm.to_degrees());
            let side = hm.cos() * da.to_radians().cos();
            let b = stw_atmosphere::sh9::basis([side, hm.cos() * da.to_radians().sin(), hm.sin()]);
            for (s, b) in sh.iter_mut().zip(b) {
                (0..3).for_each(|c| s[c] += (v[c] * b * dw) as f32);
            }
            for c in 0..3 {
                flat[c] += v[c] * hm.sin() * dw;
                if hm.to_degrees() > 8.0 || da.to_radians().cos() < 0.5 {
                    ridge[c] += v[c] * hm.sin() * dw;
                }
                toward[c] += v[c] * side.max(0.0) * dw;
                away[c] += v[c] * (-side).max(0.0) * dw;
            }
        }
    }
    println!("light, lx");
    show("level ground, sky", flat);
    println!("{:<26} {:10.4} | engine / USNO {:.2}", "USNO Circular 171", usno_lux(el), lum(flat) / usno_lux(el));
    if el > -0.8 {
        let up = [0.0, 0.0, 1.0];
        let b = stw_atmosphere::sun_by_height(up, s, sky.sun_irradiance_toa, &p, 1.0, 1)[0].map(f64::from);
        show("beam, normal", b);
    }
    show("level behind an 8 deg ridge", ridge);
    show("wall facing the Sun", toward);
    show("wall facing away", away);
    for (n, d) in [("level", [0.0, 0.0, 1.0]), ("toward", [1.0, 0.0, 0.0]), ("away", [-1.0, 0.0, 0.0])] {
        show(&format!("the app's nine terms: {n}"), stw_atmosphere::sh9::irradiance(&sh, d));
    }
    println!("sky luminance, cd/m2");
    show("zenith", l(0.0, 90.0));
    for h in [1.0, 2.0, 3.0, 5.0, 8.0, 12.0, 20.0, 30.0, 45.0, 60.0] {
        show(&format!("sunward {h}"), l(0.0, h));
    }
    for h in [0.5, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 15.0, 20.0, 30.0, 45.0] {
        show(&format!("antisolar {h}"), l(180.0, h));
    }
    for da in [30.0, 60.0, 90.0] {
        show(&format!("{da} deg from Sun, 5 up"), l(da, 5.0));
    }
    if let Some(f) = opt("--json") {
        // the same rays for tools/reference/twilight_ref.py
        let mut out = vec![];
        for (da, h) in [0.0, 180.0].into_iter().flat_map(|d| [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 15.0, 20.0, 30.0, 45.0].map(|h| (d, h))).chain([(0.0, 90.0), (90.0, 5.0), (90.0, 20.0), (90.0, 45.0)]) {
            out.push(serde_json::json!({"sun": el, "zen": 90.0 - h, "raz": da, "rgb": l(da, h)}));
        }
        std::fs::write(f, serde_json::to_string(&out).unwrap()).unwrap();
    }
}
