//! Moonlight against published measurements, and the two full Moons of lane hour-fullmoon.
//! `cargo test --release -p stw-celestial --test moonlight -- --nocapture` prints the table.

use glam::DVec3;
use stw_atmosphere::lut_pass::{MULTISCATTER_DIRS, MULTISCATTER_STEPS};
use stw_atmosphere::model::{Luts, Model, build_multiscatter_lut, build_transmittance_lut, dot, sky_radiance};
use stw_atmosphere::params::AtmosphereParams;
use stw_celestial::moonlight::{irradiance_mean_distance, moon_irradiance, signed_phase_deg};
use stw_celestial::spectral::rec709_to_photometric as photo;
use stw_celestial::stars::star_irradiance_rec709;
use stw_celestial::{EarthOrientation, SkyState, Tt, az_el};
use stw_planet_shape::geodetic_to_ecef;

const EO: EarthOrientation = EarthOrientation { delta_t_s: 69.2 };

fn sky(y: i32, mo: u32, d: u32, h: u32, m: u32) -> SkyState {
    SkyState::compute(Tt::from_utc(y, mo, d, h, m, 0.0), EO).unwrap()
}

/// Lux at mean distance from LIME's coefficients (ATBD D5 2025, Table 2; mean of waxing and
/// waning, reflectance at 555 nm between the 500 and 675 nm bands), solar illuminance 133.1 klx.
#[test]
fn phase_curve_follows_the_calibrated_photometer() {
    for (g, lx) in [(1.5, 0.3909), (3.0, 0.3374), (5.0, 0.3032), (10.0, 0.2541), (30.0, 0.1515), (60.0, 0.0733), (90.0, 0.0306)] {
        let e = 0.5 * (photo(irradiance_mean_distance(g)) + photo(irradiance_mean_distance(-g)));
        println!("phase {g:4.1}: {e:.4} lx, LIME {lx:.4}");
        assert!((e / lx - 1.0).abs() < 0.03, "{g} deg: {e} lx vs {lx}");
    }
    // Hanel et al. 2018, Table 1: 320 mlx full, 25 mlx half, both at the zenith: 12.8.
    let r = photo(irradiance_mean_distance(1.5)) / photo(irradiance_mean_distance(90.0));
    assert!((11.0..14.0).contains(&r), "full over half {r}");
    assert!(photo(irradiance_mean_distance(90.0)) > 1.1 * photo(irradiance_mean_distance(-90.0)));
    // No jump where the fit hands over to Allen's law.
    let (a, b) = (photo(irradiance_mean_distance(89.99)), photo(irradiance_mean_distance(90.01)));
    assert!((a / b - 1.0).abs() < 2e-3);
}

fn luts(p: &AtmosphereParams) -> Luts {
    let transmittance = build_transmittance_lut(p, 256, 64, 400);
    let (multiscatter, multiscatter_albedo) = build_multiscatter_lut(p, &transmittance, 32, 32, MULTISCATTER_DIRS as usize, MULTISCATTER_STEPS as usize);
    Luts { transmittance, multiscatter, multiscatter_albedo }
}

/// Sky light on a plane with unit normal `n` from the CPU sky, the Moon at `el` towards +x.
fn sky_light(m: &Model, l: &Luts, el: f64, n: [f64; 3], toa: [f64; 3]) -> [f64; 3] {
    let (ne, na) = (24, 48);
    let mut e = [0.0; 3];
    for i in 0..ne * na {
        // Even steps in sin(el) and azimuth: equal solid angles.
        let z = (f64::from(i / na) + 0.5) / f64::from(ne);
        let (s, c) = ((f64::from(i % na) + 0.5) / f64::from(na) * std::f64::consts::TAU).sin_cos();
        let h = (1.0 - z * z).sqrt();
        let v = [h * c, h * s, z];
        let r = sky_radiance(m, l, [0.0, 0.0, m.bottom + 1.0], v, [el.cos(), 0.0, el.sin()], 32);
        for k in 0..3 {
            e[k] += r[k] * toa[k] * dot(v, n).max(0.0) * std::f64::consts::TAU / f64::from(ne * na);
        }
    }
    e
}

fn transmitted(p: &AtmosphereParams, el: f64, toa: [f64; 3]) -> [f64; 3] {
    let (s, c) = el.sin_cos();
    stw_atmosphere::sun_irradiance_at([0.0, 0.0, Model::new(p).bottom + 1.0], [c, 0.0, s], toa.map(|x| x as f32), p).map(f64::from)
}

/// Kyba, Mohar and Posch 2017 (A&G 58, 1.31): 0.30 lx normal to the beam, 0.26 lx on the
/// level, 14 Nov 2016 23:25 CET, 47.7956 N 16.1366 E, clear, Moon at 55.5 deg.
#[test]
fn supermoon_of_november_2016() {
    let p = AtmosphereParams::natural_present_sea_level();
    let (lat, lon) = (47.7956f64.to_radians(), 16.1366f64.to_radians());
    let o = geodetic_to_ecef(lat, lon, 280.0);
    let s = SkyState::compute(Tt::from_utc(2016, 11, 14, 22, 25, 0.0), EarthOrientation { delta_t_s: 68.5 }).unwrap();
    let el = az_el(lat, lon, o, s.moon.pos_ecef).1;
    assert!((el.to_degrees() - 55.5).abs() < 0.3, "{}", el.to_degrees());
    let toa = moon_irradiance(&s, o);
    let (m, l) = (Model::new(&p), luts(&p));
    let beam = photo(transmitted(&p, el, toa));
    let facing = beam + photo(sky_light(&m, &l, el, [el.cos(), 0.0, el.sin()], toa));
    let level = beam * el.sin() + photo(sky_light(&m, &l, el, [0.0, 0.0, 1.0], toa));
    println!("2016-11-14: phase {:.2}, beam {beam:.3}, facing the Moon {facing:.3} lx (measured 0.30), level {level:.3} lx (0.26)", signed_phase_deg(&s, o));
    assert!((facing / 0.30 - 1.0).abs() < 0.10, "{facing}");
    assert!((level / 0.26 - 1.0).abs() < 0.10, "{level}");
}

#[test]
fn full_moons_of_july_2026_and_january_2027() {
    let p = AtmosphereParams::natural_present_slc();
    let m = Model::new(&p);
    let luts = luts(&p);
    let (lat, lon) = (40.656f64.to_radians(), (-111.835f64).to_radians());
    let o: DVec3 = geodetic_to_ecef(lat, lon, 1400.0);
    // Local clock midnight: MDT 06 UTC in July, MST 07 UTC in January. True full Moon by scan.
    for (y, mo, midnight, nights) in [(2026, 7, 6, [28u32, 29, 30]), (2027, 1, 7, [21, 22, 23])] {
        let best = (0..31 * 144).map(|i| {
            let s = sky(y, mo, 1 + i / 144, (i % 144) / 6, (i % 6) * 10);
            (s.moon_phase(DVec3::ZERO).0.to_degrees(), i)
        }).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        println!("{y}-{mo:02}: least phase angle {:.2} deg at day {} {:02}:{:02} UTC", best.0, 1 + best.1 / 144, (best.1 % 144) / 6, (best.1 % 6) * 10);
        for d in nights {
            let s = sky(y, mo, d, midnight, 0);
            let (az, el) = az_el(lat, lon, o, s.moon.pos_ecef);
            let sun = az_el(lat, lon, o, s.sun.pos_ecef).1.to_degrees();
            let top = (0..144).map(|i| az_el(lat, lon, o, sky(y, mo, d, i / 6, (i % 6) * 10).moon.pos_ecef).1.to_degrees()).fold(-90.0, f64::max);
            let toa = moon_irradiance(&s, o);
            let g = signed_phase_deg(&s, o);
            let old = {
                let (a, d_obs) = (g.abs(), (s.moon.pos_ecef - o).length());
                let au = (s.sun.pos_ecef - s.moon.pos_ecef).length() / stw_celestial::AU_M;
                star_irradiance_rec709(-12.73 + 0.026 * a + 4e-9 * a.powi(4) + 5.0 * (d_obs / 384_400e3 * au).log10(), 0.92)
            };
            let beam = transmitted(&p, el, toa);
            // Sky: hemisphere integral of the CPU model per unit light, times the Moon.
            let pos = [0.0, 0.0, m.bottom + 1.0];
            let ld = [el.cos(), 0.0, el.sin()];
            let at = |e: f64, a: f64| {
                let v = [e.cos() * a.cos(), e.cos() * a.sin(), e.sin()];
                let r = sky_radiance(&m, &luts, pos, v, ld, 32);
                std::array::from_fn::<f64, 3, _>(|c| r[c] * toa[c])
            };
            let sky_e = sky_light(&m, &luts, el, [0.0, 0.0, 1.0], toa);
            let (z, side, away) = (at(1.5707, 0.0), at(0.05, 1.5708), at(0.05, std::f64::consts::PI));
            let mag = |l: [f64; 3]| 12.58 - 2.5 * photo(l).log10();
            println!(
                "{y}-{mo:02}-{d} {midnight:02} UTC: Moon {:.1} deg up (az {:.0}, most that day {top:.1}), phase {g:+.2}, radius {:.4} deg, Sun {sun:.1}\n  outside {:.3} lx (Allen {:.3}), beam {:.3} lx, on the level {:.3} beam + {:.3} sky, sky b/r {:.2}, moon b/r {:.2} (Allen {:.2})\n  zenith {:.2} mcd/m2 = {:.1} mag, low side {:.2}, low away {:.2}; stars to {:.1} mag (Crumey, F 2)",
                el.to_degrees(), az.to_degrees(), s.moon_angular_radius(o).to_degrees(), photo(toa), photo(old), photo(beam), photo(beam) * el.sin(), photo(sky_e),
                sky_e[2] / sky_e[0], toa[2] / toa[0], old[2] / old[0], photo(z) * 1e3, mag(z), photo(side) * 1e3, photo(away) * 1e3,
                0.426 * mag(z) - 2.365 - 2.5 * 2f64.log10()
            );
            assert!(sun < -25.0);
            assert!(if mo == 7 { (15.0..32.0).contains(&top) } else { (55.0..80.0).contains(&top) }, "{top}");
        }
    }
}
