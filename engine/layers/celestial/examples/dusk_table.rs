//! Dusk from sunset to the end of nautical twilight over the Salt Lake Valley, from the engine's
//! CPU model (swarm hour-2130): light on level ground against USNO Circular 171, colour of the
//! zenith with and without ozone, the bright arch over the Sun, and when stars and planets appear.
//! The model knows only the Sun's height, so dawn is the same table read upwards.
//!
//! `cargo run --release -p stw-celestial --example dusk_table`
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::{MULTISCATTER_DIRS, MULTISCATTER_SIZE, MULTISCATTER_STEPS};
use stw_atmosphere::model::*;
use stw_celestial::sky_pass::{SkyData, moon_irradiance_interim};
use stw_celestial::stars::star_irradiance_rec709;
use stw_celestial::{EarthOrientation, SkyState, Tt, az_el, planets};
use stw_planet_shape::geodetic_to_ecef;

/// Janiczek and DeYoung 1987, USNO Circular 171: light on level ground, clear sky (lx).
fn usno_lux(alt: f64) -> f64 {
    let x = alt / 90.0;
    let c = match alt {
        a if a > -0.8 => [2.88, 22.26, -207.64, 1034.30],
        a if a > -5.0 => [2.88, 21.81, -258.11, -858.36],
        a if a > -12.0 => [2.70, 12.17, -431.69, -1899.83],
        _ => [13.84, 262.72, 1447.42, 2797.93],
    };
    10f64.powf(c[0] + x * (c[1] + x * (c[2] + x * c[3])))
}

/// Faintest point of light (lx at the eye) seen against `b` cd/m^2: Crumey 2014 (MNRAS 442,
/// 2600), eqs. 28 and 34, times his field factor 2 for a star seen without effort.
fn threshold_lux(b: f64) -> f64 {
    let b = b.max(1e-5);
    let root = (5.949e-8 * b.sqrt() - 2.389e-7 * b.powf(0.75) + 2.459e-7 * b).sqrt();
    2.0 * (root + 4.120e-4 * b.powf(0.25) - 4.225e-4 * b.sqrt()).powi(2)
}

fn lum(c: [f64; 3]) -> f64 {
    683.0 * (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2])
}

/// CIE 1931 x, y of a linear Rec.709 colour.
fn xy(c: [f64; 3]) -> [f64; 2] {
    let x = 0.4124 * c[0] + 0.3576 * c[1] + 0.1805 * c[2];
    let y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let z = 0.0193 * c[0] + 0.1192 * c[1] + 0.9505 * c[2];
    [x / (x + y + z), y / (x + y + z)]
}

fn from_white(p: [f64; 2]) -> f64 {
    (p[0] - 1.0 / 3.0).hypot(p[1] - 1.0 / 3.0)
}

const CD_PER_SQ_FT: f64 = 10.7639;
const KOOMEN_SUN: [f64; 5] = [0.0, -3.0, -6.0, -9.0, -12.0];
const KOOMEN_AZ: [f64; 4] = [0.0, 45.0, 90.0, 180.0];
const KOOMEN_UP: [f64; 5] = [10.0, 30.0, 50.0, 70.0, 90.0];
/// Name, ground (m), aerosol optical depth, readings by azimuth from the Sun, Sun's height, height
/// above the horizon. Measured twilight sky, candles per square foot: Koomen et al. 1952 (J. Opt. Soc. Am. 42, 353),
/// tables I (Sacramento Peak, New Mexico, 2800 m) and II (Maryland, 30 m).
type Site = (&'static str, f32, f32, [[[f64; 5]; 5]; 4]);
#[rustfmt::skip]
const KOOMEN: [Site; 2] = [
    // The aerosol is the one that gives the paper's clear-day vertical transmission.
    ("Sacramento Peak 2800 m", 2800.0, 0.04, [
        [[150.0, 37.0, 16.5, 9.5, 8.0], [15.0, 4.7, 1.9, 1.3, 1.0], [0.7, 0.18, 0.06, 0.033, 0.022], [0.03, 0.0056, 0.0018, 0.0011, 0.00075], [0.0013, 0.00033, 0.00014, 0.0001, 0.000076]],
        [[50.0, 23.0, 13.0, 9.5, 8.0], [9.7, 3.6, 1.9, 1.2, 1.0], [0.35, 0.10, 0.046, 0.031, 0.022], [0.015, 0.0034, 0.0018, 0.001, 0.00075], [0.0007, 0.0002, 0.00013, 0.00009, 0.000076]],
        [[34.0, 17.0, 11.0, 9.5, 8.0], [4.0, 2.2, 1.6, 1.1, 1.0], [0.08, 0.05, 0.04, 0.025, 0.022], [0.0046, 0.002, 0.0015, 0.001, 0.00075], [0.0003, 0.00015, 0.000095, 0.00008, 0.000076]],
        [[37.0, 22.0, 14.0, 9.5, 8.0], [2.0, 2.1, 1.6, 1.1, 1.0], [0.068, 0.043, 0.035, 0.025, 0.022], [0.003, 0.0018, 0.0012, 0.0009, 0.00075], [0.0003, 0.00014, 0.00009, 0.00007, 0.000076]],
    ]),
    ("Maryland 30 m", 30.0, 0.10, [
        [[150.0, 74.0, 35.0, 21.0, 15.0], [15.0, 9.5, 4.0, 3.0, 2.0], [0.7, 0.3, 0.12, 0.08, 0.06], [0.03, 0.0072, 0.004, 0.0019, 0.0015], [0.0015, 0.0006, 0.00023, 0.00016, 0.00012]],
        [[58.0, 50.0, 28.0, 19.0, 15.0], [10.0, 5.8, 3.4, 2.2, 2.0], [0.35, 0.20, 0.08, 0.062, 0.06], [0.015, 0.005, 0.0028, 0.0016, 0.0015], [0.00068, 0.00037, 0.00019, 0.00014, 0.00012]],
        [[34.0, 32.0, 22.0, 17.0, 15.0], [6.0, 3.5, 3.0, 2.0, 2.0], [0.09, 0.09, 0.07, 0.05, 0.06], [0.0045, 0.0034, 0.002, 0.0014, 0.0015], [0.00035, 0.00025, 0.00016, 0.00012, 0.00012]],
        [[40.0, 35.0, 23.0, 19.0, 15.0], [2.0, 4.0, 3.2, 2.0, 2.0], [0.08, 0.07, 0.07, 0.05, 0.06], [0.003, 0.0025, 0.002, 0.0015, 0.0015], [0.00025, 0.0002, 0.00017, 0.00011, 0.00012]],
    ]),
];

struct Air {
    m: Model,
    luts: Luts,
}

impl Air {
    fn new(p: &AtmosphereParams) -> Self {
        let t = build_transmittance_lut(p, 256, 64, 300);
        let [w, h] = MULTISCATTER_SIZE;
        let (ms, ms_a) = build_multiscatter_lut(p, &t, w as usize, h as usize, MULTISCATTER_DIRS as usize, MULTISCATTER_STEPS as usize);
        Self { m: Model::new(p), luts: Luts { transmittance: t, multiscatter: ms, multiscatter_albedo: ms_a } }
    }

    /// Sky (W m^-2 sr^-1 per channel) `da` deg of azimuth from the Sun at height `h` deg.
    fn sky(&self, toa: [f64; 3], sun_el: f64, da: f64, h: f64) -> [f64; 3] {
        let (e, da, h) = (sun_el.to_radians(), da.to_radians(), h.to_radians());
        let s = [e.cos(), 0.0, e.sin()];
        let v = [h.cos() * da.cos(), h.cos() * da.sin(), h.sin()];
        let r = sky_radiance_parts(&self.m, &self.luts, [0.0, 0.0, self.m.bottom + 1.7], v, s, 128).radiance(self.m.mie_phase(dot(v, s)));
        std::array::from_fn(|c| r[c] * toa[c])
    }

    /// Light on level ground (W m^-2 per channel); rings crowded at the horizon.
    fn level(&self, toa: [f64; 3], sun_el: f64) -> [f64; 3] {
        let (nh, na) = (16, 12);
        let ring = |k: usize| std::f64::consts::FRAC_PI_2 * (k as f64 / nh as f64).powi(2);
        let mut e = [0.0; 3];
        for i in 0..nh {
            let (a, b) = (ring(i), ring(i + 1));
            // half the circle: the sky is the same on both sides of the Sun
            let w = 0.5 * (b.sin().powi(2) - a.sin().powi(2)) * std::f64::consts::TAU / na as f64;
            for j in 0..na {
                let v = self.sky(toa, sun_el, (j as f64 + 0.5) * 180.0 / na as f64, (0.5 * (a + b)).to_degrees());
                (0..3).for_each(|c| e[c] += v[c] * w);
            }
        }
        e
    }
}

fn main() {
    let clear = AtmosphereParams::natural_present_slc_clean_summer();
    let no_ozone = AtmosphereParams { ozone_absorption: [0.0; 3], ..clear };
    let (air, bare) = std::thread::scope(|s| {
        let b = s.spawn(|| Air::new(&no_ozone));
        (Air::new(&clear), b.join().unwrap())
    });

    let (lat, lon) = (40.701214f64.to_radians(), (-111.858794f64).to_radians());
    let eye = geodetic_to_ecef(lat, lon, 1300.0);
    let at = |min: f64| {
        let t = Tt(Tt::from_utc(2026, 7, 16, 2, 0, 0.0).0 + (min * 60e6) as i64);
        SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).unwrap()
    };
    let deg = |(az, el): (f64, f64)| [az.to_degrees(), el.to_degrees()];
    let sun_at = |min: f64| deg(az_el(lat, lon, eye, at(min).sun.pos_ecef));
    println!("15 July 2026, MDT | Sun az, height (geometric) | Moon az, height, light normal to it lx");
    for min in [55.0, 60.0, 65.0, 70.0, 75.0, 80.0, 85.0, 89.0, 90.0, 91.0, 95.0, 100.0, 105.0, 110.0, 120.0, 128.0, 135.0] {
        let s = at(min);
        let (a, m) = (sun_at(min), deg(az_el(lat, lon, eye, s.moon.pos_ecef)));
        println!("{:02}:{:02} | {:6.2} {:7.3} | {:6.2} {:6.2} {:.1e}", 20 + min as i32 / 60, min as i32 % 60, a[0], a[1], m[0], m[1], lum(moon_irradiance_interim(&s, eye)));
    }

    let toa = at(90.0).sun_irradiance_toa.map(f64::from);
    println!("\nheight | ground lx, USNO lx, ratio | zenith cd/m2, x y, x y without ozone, ozone share of the blue | arch 3 deg up cd/m2, r/g, over the point opposite, half width deg");
    for e in [0.0, -1.0, -2.0, -3.0, -4.0, -5.0, -6.0, sun_at(90.0)[1], -7.0, -8.0, -9.0, -10.0, -11.0, -12.0] {
        let g = lum(air.level(toa, e));
        let (z, z0) = (air.sky(toa, e, 0.0, 90.0), bare.sky(toa, e, 0.0, 90.0));
        let (p, p0) = (xy(z), xy(z0));
        // Share of the zenith's blue that is ozone's, as Lange et al. 2023 define it (ACP 23, 14829).
        let share = 1.0 - from_white(p0) / from_white(p);
        let arch = air.sky(toa, e, 0.0, 3.0);
        let half = (1..180).find(|&a| lum(air.sky(toa, e, f64::from(a), 3.0)) < 0.5 * lum(arch)).unwrap_or(180);
        println!(
            "{e:6.2} | {g:9.4} {:9.4} {:5.2} | {:8.4} {:.3} {:.3}, {:.3} {:.3}, {share:5.2} | {:8.3} {:.2} {:6.1} {half}",
            usno_lux(e), g / usno_lux(e), lum(z), p[0], p[1], p0[0], p0[1], lum(arch), arch[0] / arch[1], lum(arch) / lum(air.sky(toa, e, 180.0, 3.0))
        );
    }

    println!("\nengine over the measured sky (Koomen et al. 1952), 10 30 50 70 90 deg above the horizon");
    for (site, ground, aod, rows) in &KOOMEN {
        let there = Air::new(&AtmosphereParams {
            ground_altitude_m: *ground,
            bottom_radius_m: clear.bottom_radius_m - clear.ground_altitude_m + ground,
            scattering_band: clear.scattering_band,
            ..AtmosphereParams::natural_present_slc().with_aod550(*aod)
        });
        println!("{site}, aerosol {aod}: light on level ground at -6: {:.2} lx", lum(there.level(toa, -6.0)));
        for (az, by_sun) in KOOMEN_AZ.iter().zip(rows) {
            for (sun, row) in KOOMEN_SUN.iter().zip(by_sun) {
                let r: Vec<String> = KOOMEN_UP.iter().zip(row).map(|(&h, m)| format!("{:5.2}", (lum(there.sky(toa, *sun, *az, h)) + 2e-4) / (m * CD_PER_SQ_FT))).collect();
                println!("azimuth {az:5.0} sun {sun:5.0} | {}", r.join(" "));
            }
        }
    }

    // First sight: the first minute the light through the air beats the threshold against the sky behind.
    let data = SkyData::load(&SkyData::default_dir(), "research").expect("star catalogue");
    let mut lights: Vec<(String, glam::DVec3, f64)> = data.stars.iter().filter(|s| s.v < 3.0).map(|s| (format!("HIP {}", s.id), s.dir_at(2_461_237.6), f64::from(s.v))).collect();
    lights.extend(["Mercury", "Venus", "Mars", "Jupiter", "Saturn"].iter().zip(planets::planets(at(90.0).t)).map(|(n, p)| (n.to_string(), p.dir, p.v)));
    let minutes: Vec<f64> = (50..=170).step_by(2).map(f64::from).collect();
    let mut seen: Vec<(f64, f64, String)> = vec![];
    let track: Vec<(SkyState, [f64; 2])> = minutes.iter().map(|&m| (at(m), sun_at(m))).collect();
    let mut count = [0usize; 3];
    for (name, dir, v) in &lights {
        let e_top = lum(star_irradiance_rec709(*v, 0.5));
        for ((s, sun), min) in track.iter().zip(&minutes) {
            let far = eye + s.star_dir_ecef(*dir) * 1e18;
            let [az, el] = deg(az_el(lat, lon, eye, far));
            if el < 2.0 {
                continue;
            }
            let t = air.luts.transmittance(&air.m, air.m.bottom + 1.7, el.to_radians().sin());
            let back = lum(air.sky(toa, sun[1], (az - sun[0]).abs(), el)) + 2e-4;
            if e_top * t[1] > threshold_lux(back) {
                seen.push((*min, sun[1], format!("{name:<10} V {v:5.2}, az {az:5.1} height {el:4.1}, sky {back:9.4} cd/m2")));
                count[0] += 1;
                break;
            }
        }
    }
    seen.sort_by(|a, b| a.0.total_cmp(&b.0));
    println!("\nfirst seen (naked eye), MDT, Sun's height");
    for (min, e, what) in seen.iter().take(40) {
        println!("{:02}:{:02} {e:6.2} {what}", 20 + *min as i32 / 60, *min as i32 % 60);
    }
    println!("faintest star at the zenith by the Sun's height, and as seen in Russia (Belokrylov et al., AIJ 16, m = -2.08 - 0.81 h):");
    for e in [0.0, -2.0, -4.0, -5.0, -6.0, -7.0, -8.0, -9.0, -10.0, -12.0] {
        let b = lum(air.sky(toa, e, 0.0, 90.0)) + 2e-4;
        let t = air.luts.transmittance(&air.m, air.m.bottom + 1.7, 1.0)[1];
        println!("{e:5.1}: {b:9.4} cd/m2, V {:.1}, seen {:.1}", -2.5 * (threshold_lux(b) / (t * lum(star_irradiance_rec709(0.0, 0.5)))).log10(), -2.08 - 0.81 * e);
    }
}
