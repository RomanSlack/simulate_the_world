//! The last minutes of sunlight at the valley floor, step by step (lane hour-2045): sun height
//! with refraction (`celestial`), direct beam by height, sky light, sky colours and the disc,
//! every `STEP` seconds, with the step of the light between neighbours in stops.
//! `cargo run --release -p stw-atmosphere --example sunset_minutes [step_s] [aod550]`
use rayon::prelude::*;
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::{MULTISCATTER_DIRS, MULTISCATTER_SIZE, MULTISCATTER_STEPS};
use stw_atmosphere::model::*;
use stw_celestial::{EarthOrientation, SkyState, Tt, refraction, solar};
use stw_planet_shape::{WGS84, normal_from_geodetic};

const LAT: f64 = 40.701214;
const LON: f64 = -111.858794;
/// Ground at the home meadow (m above the sea) and the atmosphere's ground there.
const H: f64 = 1330.0;

fn y(c: [f64; 3]) -> f64 {
    683.0 * (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2])
}
fn f(c: [f32; 3]) -> [f64; 3] {
    c.map(f64::from)
}
/// r/g and b/g.
fn hue(c: [f64; 3]) -> String {
    format!("{:.2}/{:.2}", c[0] / c[1], c[2] / c[1])
}

fn main() {
    let step: f64 = std::env::args().nth(1).map_or(10.0, |s| s.parse().unwrap());
    let aod = std::env::args().nth(2).map_or(stw_atmosphere::params::CLEAN_SUMMER_AOD550, |s| s.parse().unwrap());
    let p = AtmosphereParams { scattering_band: AtmosphereParams::natural_present_slc_clean_summer().scattering_band, ..AtmosphereParams::natural_present_slc().with_aod550(aod) };
    let m = Model::new(&p);
    let t = build_transmittance_lut(&p, 512, 128, 500);
    let [mw, mh] = MULTISCATTER_SIZE;
    let (ms, ms_a) = build_multiscatter_lut(&p, &t, mw as usize, mh as usize, MULTISCATTER_DIRS as usize, MULTISCATTER_STEPS as usize);
    let luts = Luts { transmittance: t, multiscatter: ms, multiscatter_albedo: ms_a };
    let (la, lo) = (LAT.to_radians(), LON.to_radians());
    let n = normal_from_geodetic(la, lo);
    let pos = WGS84.point_from_normal(n, H);
    let obs = [0.0, 0.0, m.bottom + H - m.ground_alt];

    // One instant: (sky state, az, geometric elevation, apparent elevation, angular radius) in deg.
    let at = |s: f64| {
        let t = Tt::from_utc(2026, 7, 16, 2, 40, 0.0 + s); // 20:40:00 MDT + s
        let sky = SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).unwrap();
        let (az, el) = stw_celestial::az_el(la, lo, pos, sky.sun.pos_ecef);
        let k = refraction::standard_scale(H);
        let app = el + refraction::from_true(el, k);
        let r = sky.sun_angular_radius(pos);
        let limb = |d: f64| el + d + refraction::from_true(el + d, k);
        (sky, az.to_degrees(), el.to_degrees(), app.to_degrees(), r.to_degrees(), (limb(r) - limb(-r)) / (2.0 * r))
    };
    println!("# MDT     az     el_geo  el_app  flat | disc mono / band transmittance at the centre: luminance Mcd/m2, r/g b/g");
    for s in (0..=960).step_by(60) {
        let (_, az, el, app, _, flat) = at(s as f64);
        let l = solar::sun_disc_radiance(1.0);
        let a = app.max(-0.15).to_radians();
        let mono = f(transmittance(obs, [a.cos(), 0.0, a.sin()], &p));
        let e = el.to_radians();
        let band = f(sun_band_transmittance(obs, [e.cos(), 0.0, e.sin()], &p));
        let d = |t: [f64; 3]| std::array::from_fn::<f64, 3, _>(|c| t[c] * f64::from(l[c]));
        println!("{:02}:{:02} {az:7.2} {el:7.3} {app:7.3} {flat:5.3} | {:9.3} {} | {:9.3} {}", 20 + (40 + s / 60) / 60, (40 + s / 60) % 60, y(d(mono)) / 1e6, hue(d(mono)), y(d(band)) / 1e6, hue(d(band)));
    }

    let sky_l = |sun: [f64; 3], toa: [f64; 3], az: f64, el: f64| {
        let (a, h) = (az.to_radians(), el.to_radians());
        let v = [h.cos() * a.cos(), h.cos() * a.sin(), h.sin()];
        let r = sky_radiance_parts(&m, &luts, obs, v, sun, 128).radiance(m.mie_phase(dot(v, sun)));
        std::array::from_fn::<f64, 3, _>(|c| r[c] * toa[c])
    };
    struct Row {
        s: f64,
        el: f64,
        beam: Vec<[f64; 3]>,
        old: f64,
        sky: [f64; 3],
        view: [[f64; 3]; 8],
    }
    let n_t = (1200.0 / step) as usize;
    let rows: Vec<Row> = (0..=n_t)
        .into_par_iter()
        .map(|i| {
            let s = i as f64 * step;
            let (sk, _, el, ..) = at(s);
            let toa = f(sk.sun_irradiance_toa);
            let e = el.to_radians();
            let sun = [e.cos(), 0.0, e.sin()];
            let beam: Vec<_> = sunset_by_height([0.0, 0.0, 1.0], sun, sk.sun_irradiance_toa, &p, 250.0, 16).into_iter().map(f).collect();
            // The base before night's table: the sun lifted to 0.5 deg times a smoothstep of the frame's elevation.
            let l = el.max(0.5).to_radians();
            let k = ((el + 2.0) / 2.5).clamp(0.0, 1.0);
            let old = y(f(sun_by_height([0.0, 0.0, 1.0], [l.cos(), 0.0, l.sin()], sk.sun_irradiance_toa, &p, 250.0, 1)[0])) * k * k * (3.0 - 2.0 * k);
            let mut es = [0.0f64; 3];
            for j in 0..18 {
                for q in 0..12 {
                    let (h0, h1) = ((j as f64 * 5.0).to_radians().sin(), ((j + 1) as f64 * 5.0).to_radians().sin());
                    let c = 0.5 * (h0 + h1);
                    let v = sky_l(sun, toa, q as f64 * 15.0 + 7.5, c.asin().to_degrees());
                    for k in 0..3 {
                        es[k] += v[k] * c * (h1 - h0) * 30f64.to_radians();
                    }
                }
            }
            let view = [(0.0, 3.0), (0.0, 10.0), (0.0, 30.0), (0.0, 90.0), (180.0, 3.0), (180.0, 8.0), (180.0, 15.0), (180.0, 30.0)].map(|(a, h)| sky_l(sun, toa, a, h));
            Row { s, el, beam, old, sky: es, view }
        })
        .collect();
    let clock = |s: f64| format!("{:02}:{:02}:{:02}", 20 + (40 + (s as u32) / 60) / 60, (40 + (s as u32) / 60) % 60, s as u32 % 60);
    println!("\n# MDT  el_geo | beam klx at +0, +500, +1000, +2000 m (r/g b/g) | old beam klx | sky lx (r/g b/g) | level card lx, d(stops) per step");
    let mut last: Option<f64> = None;
    let mut worst = (0.0f64, 0.0);
    for r in &rows {
        let b = |i: usize| format!("{:6.3} {}", y(r.beam[i]) / 1e3, if y(r.beam[i]) > 0.0 { hue(r.beam[i]) } else { "-".into() });
        let level = y(r.sky) + y(r.beam[0]) * r.el.to_radians().sin().max(0.0);
        let d = last.map_or(0.0, |l| (level / l).log2());
        if d.abs() > worst.0 {
            worst = (d.abs(), r.s);
        }
        last = Some(level);
        if (r.s as u32).is_multiple_of(60) {
            println!("{} {:6.3} | {} | {} | {} | {} | {:6.3} | {:7.1} {} | {:7.1} {d:+.4}", clock(r.s), r.el, b(0), b(2), b(4), b(8), r.old / 1e3, y(r.sky), hue(r.sky), level);
        }
    }
    println!("largest step of the level card: {:.4} stops per {step} s at {}", worst.0, clock(worst.1));
    println!("\n# MDT  el_geo | sky cd/m2 (r/g b/g): sunward 3, 10, 30 deg | zenith | away 3, 8, 15, 30 deg");
    for r in rows.iter().filter(|r| (r.s as u32).is_multiple_of(120)) {
        println!("{} {:6.3} | {}", clock(r.s), r.el, r.view.map(|v| format!("{:7.1} {}", y(v), hue(v))).join(" | "));
    }
    // Second difference of ln(light) by height: a kink shows as a spike.
    println!("\n# largest d2 of the beam in units of its 0.5 deg value, per step^2, by height");
    for i in [0usize, 2, 4, 8] {
        let peak = y(rows[0].beam[i]);
        let (mut w, mut ws) = (0.0f64, 0.0);
        for q in rows.windows(3) {
            let d2 = (y(q[2].beam[i]) - 2.0 * y(q[1].beam[i]) + y(q[0].beam[i])).abs() / peak;
            if d2 > w {
                (w, ws) = (d2, q[1].s);
            }
        }
        println!("+{} m: {w:.5} at {}", i * 250, clock(ws));
    }
    // The 250 m table read between its entries against the exact height.
    println!("\n# beam share read linearly between 250 m entries, minus exact (of the 0.5 deg beam), worst over the evening");
    for h in [30.0f64, 60.0, 125.0, 375.0, 625.0, 1125.0] {
        let (mut w, mut ws) = (0.0f64, 0.0);
        for q in rows.iter().filter(|q| q.el < 0.5) {
            let e = q.el.to_radians();
            let toa = at(q.s).0.sun_irradiance_toa;
            let exact = y(f(sunset_by_height([0.0, 0.0, 1.0], [e.cos(), 0.0, e.sin()], toa, &p, h, 2)[1]));
            let (i, g) = ((h / 250.0) as usize, (h / 250.0).fract());
            let lin = y(q.beam[i]) * (1.0 - g) + y(q.beam[i + 1]) * g;
            let day = y(rows.iter().rfind(|q| q.el >= 0.5).unwrap().beam[i]);
            if ((lin - exact) / day).abs() > w.abs() {
                (w, ws) = ((lin - exact) / day, q.s);
            }
        }
        println!("+{h} m: {w:+.3} at {}", clock(ws));
    }
    // Air mass and the colours without ozone at the apparent elevation of 20:45, 20:50, 20:54.
    println!("\n# MDT  relative air mass (Rayleigh column over the vertical one) | beam r/g b/g with and without ozone and NO2, band integrated");
    let mut q = p;
    q.ozone_absorption = [0.0; 3];
    let col = |a: f64| {
        let (mu, r) = (a.to_radians().sin(), obs[2]);
        let (d, n) = (m.distance_to_top(r, mu), 20_000);
        (0..n).map(|i| { let t = d * (i as f64 + 0.5) / n as f64; m.densities((r * r + t * t + 2.0 * r * mu * t).sqrt() - m.bottom)[0] }).sum::<f64>() * d / n as f64
    };
    for s in [0.0, 300.0, 600.0, 840.0] {
        let (sk, _, el, app, ..) = at(s);
        let e = el.to_radians();
        let g = |p: &AtmosphereParams| { let t = f(sun_band_transmittance(obs, [e.cos(), 0.0, e.sin()], p)); std::array::from_fn::<f64, 3, _>(|c| t[c] * f64::from(sk.sun_irradiance_toa[c])) };
        println!("{} {:.1} | {} | {}  (luminance x{:.2} without)", clock(s), col(app.max(0.0)) / col(90.0), hue(g(&p)), hue(g(&q)), y(g(&q)) / y(g(&p)));
    }
}
