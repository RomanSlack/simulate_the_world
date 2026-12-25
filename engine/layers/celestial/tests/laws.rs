//! The Sun and Moon as an almanac prints them, and the laws of the light they send (ADR 0014,
//! 0063, 0064; hold-sky, docs/research/light/hold-sky.md). `horizons.rs` holds the airless
//! places; here: refraction, rising and setting, the Moon's phase, and what may never happen.

use glam::DVec3;
use stw_celestial::earth::{mean_obliquity, radec_to_unit};
use stw_celestial::sky_pass::{CelestialFrame, CelestialGpu, look_view_proj, moon_irradiance_interim, refract_up};
use stw_celestial::time::JD_J2000;
use stw_celestial::{EarthOrientation, SkyState, Tt, az_el, refraction};
use stw_planet_shape::geodetic_to_ecef;

fn sky(t: Tt) -> SkyState {
    SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).expect("inside ephemeris validity")
}

/// JPL Horizons, observer table, 40.68 N 111.8 W 1.5 km, UT (fetched 2026-12-25): apparent
/// azimuth and elevation, REFRACTED (its standard sea-level air), and the lit share in percent.
/// Julian date, Sun az, el, Moon az, el, lit.
const HORIZONS: [[f64; 6]; 6] = [
    [2_461_213.300, 166.949_198, 72.392_275, f64::NAN, f64::NAN, 49.738_28],
    [2_461_213.600, 296.447_600, 5.560_804, 198.056_101, 43.553_324, 52.145_93],
    [2_461_213.612, 299.157_966, 2.763_305, 203.600_166, 42.339_873, 52.227_99],
    [2_461_213.620, 301.005_177, 1.024_349, 207.161_803, 41.375_536, 52.283_12],
    [2_461_396.450, 226.163_751, 10.576_975, 66.821_705, 10.822_903, 93.528_93],
    [2_461_396.980, f64::NAN, f64::NAN, 288.742_306, 18.485_349, 95.789_30],
];

#[test]
fn refracted_places_and_phase_match_horizons() {
    let (lat, lon) = (40.68f64.to_radians(), (-111.8f64).to_radians());
    let obs = geodetic_to_ecef(lat, lon, 1_500.0);
    for r in HORIZONS {
        let s = sky(Tt::from_jd_utc(r[0]));
        for (name, body, want) in [("Sun", s.sun, &r[1..3]), ("Moon", s.moon, &r[3..5])] {
            if want[0].is_nan() {
                continue;
            }
            let (az, el) = az_el(lat, lon, obs, body.pos_ecef);
            let app = (el + refraction::from_true(el, 1.0)).to_degrees();
            println!("{} {name}: azimuth {:+.4}, height {:+.4} deg", r[0], az.to_degrees() - want[0], app - want[1]);
            // 0.005 deg: UT1 = UTC costs 0.004. The refraction at 1 deg is 0.40 deg.
            assert!((az.to_degrees() - want[0]).abs() * el.cos() < 0.005 && (app - want[1]).abs() < 0.005, "{} {name}: {:.4} {app:.4}, {want:?}", r[0], az.to_degrees());
        }
        let lit = 100.0 * s.moon_phase(obs).1;
        assert!((lit - r[5]).abs() < 0.05, "{}: {lit:.3}% lit, {}", r[0], r[5]);
    }
}

/// US Naval Observatory, rise and set at 40 N 112 W, UT, to the minute (API 4.0.1, fetched
/// 2026-12-25): the upper limb, refracted, stands on the horizon at sea level.
#[test]
fn the_sun_rises_and_sets_when_the_almanac_says() {
    let (lat, lon) = (40f64.to_radians(), (-112f64).to_radians());
    let obs = geodetic_to_ecef(lat, lon, 0.0);
    let limb = |t: Tt| {
        let s = sky(t);
        let el = az_el(lat, lon, obs, s.sun.pos_ecef).1;
        (el + refraction::from_true(el, 1.0) + s.sun_angular_radius(obs)).to_degrees()
    };
    for (mo, d, h, mi, rise) in [
        (3, 20, 1, 39, false),
        (3, 20, 13, 31, true),
        (6, 21, 3, 0, false),
        (6, 21, 11, 59, true),
        (9, 23, 1, 25, false),
        (9, 23, 13, 17, true),
        (12, 21, 0, 6, false),
        (12, 21, 14, 46, true),
    ] {
        let t = Tt::from_utc(2026, mo, d, h, mi, 0.0);
        let at = |min: f64| limb(Tt(t.0 + (min * 6e7) as i64)) * if rise { 1.0 } else { -1.0 };
        println!("2026-{mo:02}-{d:02} {h:02}:{mi:02}: limb at {:+.3} deg", limb(t));
        // Rounded to a minute, plus 5 s for the almanac's fixed 34 arcmin of refraction.
        assert!(at(-0.6) < 0.0 && at(0.6) > 0.0, "2026-{mo:02}-{d:02} {h:02}:{mi:02}: limb {:.3} {:.3}", at(-0.6), at(0.6));
    }
}

/// US Naval Observatory, phases of the Moon, UT, to the minute (API 4.0.1, fetched 2026-12-25):
/// the Moon's ecliptic longitude is 0, 90, 180 and 270 deg ahead of the Sun's.
#[test]
fn the_phases_of_the_moon_come_on_time() {
    for (mo, d, h, mi, ahead) in [
        (6, 8, 10, 0, 270.0),
        (6, 15, 2, 54, 0.0),
        (6, 21, 21, 55, 90.0),
        (6, 29, 23, 56, 180.0),
        (8, 12, 17, 37, 0.0),
        (8, 28, 4, 18, 180.0),
        (9, 4, 7, 51, 270.0),
        (9, 18, 20, 44, 90.0),
    ] {
        let t = Tt::from_utc(2026, mo, d, h, mi, 0.0);
        let s = sky(t);
        let (se, ce) = mean_obliquity(t).sin_cos();
        let lon = |ra: f64, dec: f64| {
            let u = radec_to_unit(ra, dec);
            (u.y * ce + u.z * se).atan2(u.x).to_degrees()
        };
        let off = (lon(s.moon.ra, s.moon.dec) - lon(s.sun.ra, s.sun.dec) - ahead + 180.0).rem_euclid(360.0) - 180.0;
        println!("2026-{mo:02}-{d:02} {h:02}:{mi:02}: {:+.1} s off", off / 0.508 * 3600.0);
        // The Moon gains 0.508 deg an hour on the Sun: half a minute is 0.0042 deg.
        assert!(off.abs() < 0.006, "2026-{mo:02}-{d:02}: {off:.4} deg from {ahead}");
    }
}

/// Seen from the ground nothing jumps: the drawn Sun moves evenly through rising and setting,
/// and refraction never swaps two heights.
#[test]
fn refraction_keeps_the_order_of_heights() {
    for h in [0.0, 1_300.0, 3_456.0, 12_000.0] {
        let s = refraction::standard_scale(h);
        let mut last = f64::NEG_INFINITY;
        for i in -1_800..=1_800 {
            let el = (0.05 * i as f64).to_radians();
            let (r, a) = (refraction::from_true(el, s), refraction::from_apparent(el, s));
            assert!(r.is_finite() && a.is_finite() && (0.0..0.0125).contains(&r), "{h} m, {i}: {r} {a}");
            assert!(el + r > last, "{h} m: order lost at {:.2} deg", el.to_degrees());
            last = el + r;
        }
    }
}

/// Moonlight follows the lit face: less at every step from full to new, and never above the
/// share of sunlight a white disc of the Moon's size could send.
#[test]
fn moonlight_follows_the_phase_and_the_sun() {
    let p = geodetic_to_ecef(0.7, -1.95, 1_300.0);
    let full = Tt::from_utc(2026, 8, 28, 4, 18, 0.0);
    let mut last = f64::INFINITY;
    // Day 12 is 150 deg of phase, where the magnitude law ends (audit-celestial 44878949).
    for day in 1..=12 {
        let s = sky(Tt(full.0 + day * 86_400_000_000));
        let y = |e: [f64; 3]| 0.2126 * e[0] + 0.7152 * e[1] + 0.0722 * e[2];
        let e = moon_irradiance_interim(&s, p);
        // Distance changes it by at most 14% each way; the phase by more every day.
        println!("day {day}: phase angle {:.1} deg, {:.3e} of the Sun", s.moon_phase(p).0.to_degrees(), y(e) / y(s.sun_irradiance_toa.map(f64::from)));
        assert!(e.iter().all(|x| x.is_finite() && *x > 0.0) && y(e) < last, "day {day}: {e:?}");
        let r = s.moon_angular_radius(p);
        assert!(y(e) < 2.0 / 3.0 * r * r * y(s.sun_irradiance_toa.map(f64::from)), "day {day}: brighter than white");
        last = y(e);
    }
}

/// Sun at the zenith, on the horizon and under the feet: every number the shader gets is finite.
#[test]
fn no_place_of_the_sun_breaks_the_frame() {
    let s = sky(Tt::from_utc(2026, 6, 21, 19, 30, 0.0));
    let d = s.sun.pos_ecef.normalize();
    let side = d.any_orthonormal_vector();
    for up in [d, -d, side, (side + d * 1e-9).normalize(), DVec3::Z, -DVec3::Z] {
        for h in [-100.0, 0.0, 3_400.0, 4e5] {
            let cam = up * (6.378e6 + h);
            let seen = refract_up(s.sun_dir_from(cam), cam);
            assert!(seen.is_finite() && (seen.length() - 1.0).abs() < 1e-9, "up {up:?}: {seen:?}");
            let view_proj = look_view_proj(s.sun_dir_from(cam), DVec3::new(0.6, 0.0, 0.8), 40.0, 16.0 / 9.0);
            let f = CelestialFrame { sky: Some(s), integration_s: Some(0.04), camera_ecef: cam, view_proj, ..Default::default() };
            let g = CelestialGpu::new(&f, &s, 0);
            for x in bytemuck::cast_slice::<_, f32>(std::slice::from_ref(&g)) {
                assert!(x.is_finite(), "up {up:?}, {h} m: {g:?}");
            }
        }
    }
}

/// ADR 0014: the world frame is a rotation of the star frame at any instant the engine accepts,
/// and the state is a pure function of time.
#[test]
fn the_star_frame_is_a_rotation_at_every_date() {
    for year in [1551.0, 1700.0, 1900.0, 2026.5, 2300.0, 2649.0] {
        let t = Tt::from_jd_tt(JD_J2000 + (year - 2000.0) * 365.25);
        let (a, b) = (sky(t), sky(t));
        let m = a.icrs_to_ecef;
        assert!((m * m.transpose() - glam::DMat3::IDENTITY).to_cols_array().iter().all(|x| x.abs() < 1e-12), "{year}");
        assert!((m.determinant() - 1.0).abs() < 1e-12, "{year}");
        assert_eq!((a.sun.pos_ecef, a.moon.pos_ecef, a.sun_irradiance_toa), (b.sun.pos_ecef, b.moon.pos_ecef, b.sun_irradiance_toa));
    }
}
