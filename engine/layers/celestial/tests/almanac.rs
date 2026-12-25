//! The chain the app uses (UTC, leap-second table, UT1 = UTC) against published almanac
//! values: US Naval Observatory, Celestial Navigation Data (`fixtures/usno_celnav.csv`,
//! source and columns in its header), 1800 to 2049, one row at the south pole and one half
//! a minute before a leap second.

use glam::DVec3;
use stw_celestial::{EarthOrientation, SkyState, Tt, az_el};

fn sky(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: f64) -> SkyState {
    let t = Tt::from_utc(y, mo, d, h, mi, s);
    SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).expect("inside ephemeris validity")
}

/// Separation in degrees of two (longitude-like, latitude-like) directions in degrees.
fn sep(a: (f64, f64), b: (f64, f64)) -> f64 {
    let u = |(l, b): (f64, f64)| stw_celestial::earth::radec_to_unit(l.to_radians(), b.to_radians());
    u(a).cross(u(b)).length().asin().to_degrees()
}

#[test]
fn sun_and_moon_match_the_usno_almanac() {
    let (mut n, mut worst) = ([0; 2], [0.0f64; 2]);
    let mut bad = Vec::new();
    for l in include_str!("fixtures/usno_celnav.csv").lines().filter(|l| !l.starts_with('#')) {
        let r: Vec<f64> = l.split(',').map(|x| x.parse().unwrap()).collect();
        let s = sky(r[0] as i32, r[1] as u32, r[2] as u32, r[3] as u32, r[4] as u32, r[5]);
        for (k, body, tol) in [(0, s.sun, 0.001), (1, s.moon, 0.01)] {
            let q = &r[8 + 4 * k..12 + 4 * k];
            if q[0].is_nan() {
                continue;
            }
            let p = body.pos_ecef;
            let gha = (-p.y.atan2(p.x)).to_degrees();
            let dec = (p.z / p.length()).asin().to_degrees();
            let (az, el) = az_el(r[6].to_radians(), r[7].to_radians(), DVec3::ZERO, p);
            let e = sep((gha, dec), (q[0], q[1])).max(sep((az.to_degrees(), el.to_degrees()), (q[3], q[2])));
            println!("{:4}-{:02}-{:02} body {k}: {:.5} deg", r[0], r[1], r[2], e);
            n[k] += 1;
            worst[k] = worst[k].max(e);
            // Sun 3.6 arcsec. Moon 36 arcsec: before 1972 and after 2027 the almanac's TT - UT1
            // differs from the leap-second table's by up to 35 s, and the Moon moves 0.55 arcsec/s.
            if e > tol {
                bad.push(format!("{l}: body {k} off by {e:.5} deg"));
            }
        }
        if !r[16].is_nan() {
            let lit = 100.0 * s.moon_phase(DVec3::ZERO).1;
            assert!((lit - r[16]).abs() < 1.0, "{l}: {lit:.1}% lit");
        }
    }
    println!("worst: Sun {:.5} deg of {}, Moon {:.5} deg of {}", worst[0], n[0], worst[1], n[1]);
    assert!(n[0] >= 10 && n[1] >= 10, "{n:?}");
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn the_sky_turns_evenly_through_a_leap_second() {
    // 2016-12-31 ended with a leap second. UTC at 10 s steps up to it: the Sun must turn
    // 10 s x 15 arcsec/s = 150 arcsec every step, with no step back.
    let mut last: Option<DVec3> = None;
    for i in 0..12 {
        let s = sky(2016, 12, 31, 23, 58, 10.0 * i as f64);
        let d = s.sun.pos_ecef.normalize();
        if let Some(l) = last {
            let step = l.cross(d).length().asin().to_degrees() * 3600.0 / d.z.asin().cos();
            assert!((step - 150.0).abs() < 1.0, "23:58:{:02} + 10 s: {step:.1} arcsec", 10 * (i - 1));
        }
        last = Some(d);
    }
}
