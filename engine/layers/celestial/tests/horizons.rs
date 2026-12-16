//! celestial-0002 acceptance tests: Sun and Moon against JPL Horizons (DE441).
//!
//! Fixtures (tests/fixtures/, fetched by tools/fetch_horizons.py):
//! - `horizons_geo_*.csv`: geocentric airless apparent RA/Dec of date, TT,
//!   1950 to 2050 every 73.04 days (501 instants per body).
//! - `horizons_topo_twin_peaks_*.csv`: airless apparent azimuth/elevation at
//!   Twin Peaks (40.659 N, 111.660 W, 3,456 m) every 10 min on 2025-12-21,
//!   2026-03-20 and 2026-06-21 (UTC days starting at local midnight), with the
//!   measured UT1-UTC (IERS finals2000A) per day.
//!
//! Metric: angular separation between our direction and Horizons'. Run with
//! `--nocapture` to print the error statistics reported in the README.
//!
//! Horizons' `delta` is the light-time range |body_bary(t - tau) -
//! earth_bary(t)|, not the geocentric distance: for the Moon the two differ by
//! the Earth's orbital motion during the light time, v_earth tau, up to 38 km
//! (checked against DE440s to 0.004 km by `tools/moon_paths_check.py`). The
//! Moon distance test converts our geocentric position to that quantity.

use glam::DVec3;
use stw_celestial::earth::radec_to_unit;
use stw_celestial::time::tai_minus_utc;
use stw_celestial::{AU_M, EarthOrientation, SkyState, Tt, az_el};
use stw_planet_shape::geodetic_to_ecef;

const ARCSEC: f64 = std::f64::consts::PI / 648_000.0;

fn parse(text: &str) -> Vec<Vec<f64>> {
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split(',').map(|s| s.trim().parse().unwrap()).collect())
        .collect()
}

fn sep(a: DVec3, b: DVec3) -> f64 {
    // atan2 form: accurate for tiny angles.
    a.cross(b).length().atan2(a.dot(b))
}

struct Stats {
    max: f64,
    rms: f64,
    n: usize,
}

fn stats(errs: &[f64]) -> Stats {
    let max = errs.iter().cloned().fold(0.0, f64::max);
    let rms = (errs.iter().map(|e| e * e).sum::<f64>() / errs.len() as f64).sqrt();
    Stats {
        max,
        rms,
        n: errs.len(),
    }
}

fn geocentric(text: &str, moon: bool) -> (Stats, f64) {
    let mut errs = Vec::new();
    let mut max_dist_err = 0.0f64;
    for r in parse(text) {
        let t = Tt::from_jd_tt(r[0]);
        // Geocentric RA/Dec of date do not depend on UT1.
        let s = SkyState::compute(t, EarthOrientation { delta_t_s: 69.0 })
            .expect("inside ephemeris validity");
        let b = if moon { s.moon } else { s.sun };
        let ours = radec_to_unit(b.ra, b.dec);
        let theirs = radec_to_unit(r[1].to_radians(), r[2].to_radians());
        errs.push(sep(ours, theirs) / ARCSEC);
        let range = if moon {
            // Horizons' light-time range: subtract the Earth's motion during
            // the light time, v tau, with aberration_ecef = v / c and
            // tau = distance / c.
            (b.pos_ecef - s.aberration_ecef * b.pos_ecef.length()).length()
        } else {
            b.distance_m
        };
        max_dist_err = max_dist_err.max((range - r[3] * AU_M).abs());
    }
    (stats(&errs), max_dist_err)
}

fn topocentric(text: &str, moon: bool) -> Stats {
    let (lat, lon, h) = (40.659f64.to_radians(), (-111.660f64).to_radians(), 3_456.0);
    let obs = geodetic_to_ecef(lat, lon, h);
    let mut errs = Vec::new();
    for r in parse(text) {
        let (jd_utc, dut1) = (r[0], r[1]);
        let t = Tt::from_jd_utc(jd_utc);
        let eo = EarthOrientation::from_utc_offsets(tai_minus_utc(jd_utc), dut1);
        let s = SkyState::compute(t, eo).expect("inside ephemeris validity");
        let target = if moon {
            s.moon.pos_ecef
        } else {
            s.sun.pos_ecef
        };
        let (az, el) = az_el(lat, lon, obs, target);
        let unit =
            |az: f64, el: f64| DVec3::new(el.cos() * az.sin(), el.cos() * az.cos(), el.sin());
        errs.push(sep(unit(az, el), unit(r[2].to_radians(), r[3].to_radians())) / ARCSEC);
    }
    stats(&errs)
}

#[test]
fn sun_geocentric_vs_horizons() {
    let (s, d) = geocentric(include_str!("fixtures/horizons_geo_sun.csv"), false);
    println!(
        "sun geocentric 1950-2050: n {} max {:.3}\" rms {:.3}\", max distance error {:.1} km",
        s.n,
        s.max,
        s.rms,
        d / 1e3
    );
    assert_eq!(s.n, 501);
    assert!(s.max < 0.3, "max {:.3} arcsec", s.max);
    assert!(d < 50e3, "distance {d} m");
}

#[test]
fn moon_geocentric_vs_horizons() {
    let (s, d) = geocentric(include_str!("fixtures/horizons_geo_moon.csv"), true);
    println!(
        "moon geocentric 1950-2050: n {} max {:.3}\" rms {:.3}\", max distance error {:.2} km",
        s.n,
        s.max,
        s.rms,
        d / 1e3
    );
    assert_eq!(s.n, 501);
    assert!(s.max <= 1.0, "max {:.3} arcsec", s.max);
    assert!(d <= 1e3, "distance {d} m");
}

#[test]
fn sun_topocentric_twin_peaks_vs_horizons() {
    let s = topocentric(
        include_str!("fixtures/horizons_topo_twin_peaks_sun.csv"),
        false,
    );
    println!(
        "sun az/el at Twin Peaks: n {} max {:.3}\" rms {:.3}\"",
        s.n, s.max, s.rms
    );
    assert_eq!(s.n, 435);
    assert!(s.max < 1.0, "max {:.3} arcsec", s.max);
}

#[test]
fn moon_topocentric_twin_peaks_vs_horizons() {
    let s = topocentric(
        include_str!("fixtures/horizons_topo_twin_peaks_moon.csv"),
        true,
    );
    println!(
        "moon az/el at Twin Peaks: n {} max {:.3}\" rms {:.3}\"",
        s.n, s.max, s.rms
    );
    assert_eq!(s.n, 435);
    assert!(s.max <= 1.5, "max {:.3} arcsec", s.max);
}

#[test]
fn ignoring_ut1_costs_arcseconds() {
    // Documented default (UT1 = UTC) must stay within 0.9 s * 15"/s = 13.5".
    let text = include_str!("fixtures/horizons_topo_twin_peaks_sun.csv");
    let (lat, lon) = (40.659f64.to_radians(), (-111.660f64).to_radians());
    let obs = geodetic_to_ecef(lat, lon, 3_456.0);
    let mut worst = 0.0f64;
    for r in parse(text) {
        let t = Tt::from_jd_utc(r[0]);
        let s = SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t))
            .expect("inside ephemeris validity");
        let (az, el) = az_el(lat, lon, obs, s.sun.pos_ecef);
        let unit =
            |az: f64, el: f64| DVec3::new(el.cos() * az.sin(), el.cos() * az.cos(), el.sin());
        worst = worst.max(sep(unit(az, el), unit(r[2].to_radians(), r[3].to_radians())) / ARCSEC);
    }
    println!("sun az/el with UT1 = UTC: max {worst:.3}\"");
    assert!(worst < 13.5, "{worst}");
}

#[test]
fn moon_phase_and_disc_sizes_are_physical() {
    let obs = geodetic_to_ecef(40.659f64.to_radians(), (-111.660f64).to_radians(), 3_456.0);
    // Full moon 2026-03-03 11:38 UTC (total lunar eclipse), new moon 2026-03-19 01:23 UTC.
    let full = SkyState::compute(
        Tt::from_utc(2026, 3, 3, 11, 38, 0.0),
        EarthOrientation { delta_t_s: 69.13 },
    )
    .expect("inside ephemeris validity");
    let new = SkyState::compute(
        Tt::from_utc(2026, 3, 19, 1, 23, 0.0),
        EarthOrientation { delta_t_s: 69.13 },
    )
    .expect("inside ephemeris validity");
    assert!(full.moon_phase(obs).1 > 0.999, "{}", full.moon_phase(obs).1);
    assert!(new.moon_phase(obs).1 < 0.005, "{}", new.moon_phase(obs).1);
    // Sun 31.5' to 32.6' across the year, Moon 29.3' to 34.1' (+ topocentric).
    let sun_arcmin = 2.0 * full.sun_angular_radius(obs).to_degrees() * 60.0;
    let moon_arcmin = 2.0 * full.moon_angular_radius(obs).to_degrees() * 60.0;
    assert!((31.4..32.7).contains(&sun_arcmin), "{sun_arcmin}");
    assert!((29.0..34.5).contains(&moon_arcmin), "{moon_arcmin}");
}

#[test]
fn per_frame_cost() {
    // Not a gate (debug builds are slow, and the reference machine is shared);
    // prints the cost for the README. Best of 200 batches of 20 calls (one per
    // simulated hour), so other processes inflate it less than a plain mean.
    fn best_of(f: impl Fn(Tt) -> f64) -> (f64, f64) {
        let (mut best, mut total, mut acc) = (f64::MAX, 0.0, 0.0);
        for batch in 0..200i64 {
            let start = std::time::Instant::now();
            for i in 0..20i64 {
                acc += f(Tt((batch * 20 + i) * 3_600_000_000));
            }
            let us = start.elapsed().as_secs_f64() * 1e6 / 20.0;
            best = best.min(us);
            total += us;
        }
        assert!(acc.is_finite());
        (best, total / 200.0)
    }
    let eo = EarthOrientation { delta_t_s: 69.2 };
    let (all, all_mean) = best_of(|t| {
        let s = SkyState::compute(t, eo).expect("inside ephemeris validity");
        s.sun.ra + s.moon.dec
    });
    let (moon, _) = best_of(|t| stw_celestial::moon::moon_geocentric(t).x);
    let (sun, _) = best_of(|t| stw_celestial::sun::sun_geocentric_geometric(t).0.x);
    println!(
        "SkyState::compute: {all:.2} us per call, best of 200 batches of 20 (mean {all_mean:.2}); \
         of which Moon (DE440 fit) {moon:.2} us, Sun (DE440 fit) with rate {sun:.2} us"
    );
}

/// celestial-0009: the DE440 series are only valid over their fit span, 1550
/// to 2650; outside it `SkyState::compute` must return an error, not
/// extrapolate (the error reaches 5 arcsec within 50 years and over 100
/// within 150).
#[test]
fn out_of_validity_is_an_error() {
    let (first, last) = stw_celestial::ephemeris_validity();
    let year = |t: Tt| 2000.0 + (t.jd_tt() - 2_451_545.0) / 365.25;
    assert!((year(first) - 1550.0).abs() < 0.05, "first {}", year(first));
    assert!((year(last) - 2650.0).abs() < 0.15, "last {}", year(last));
    let eo = EarthOrientation { delta_t_s: 69.0 };
    for t in [first, last, Tt::from_jd_tt(2_451_545.0)] {
        assert!(SkyState::compute(t, eo).is_ok(), "{t:?} should be valid");
    }
    for t in [
        Tt(first.0 - 1),
        Tt(last.0 + 1),
        Tt::from_jd_tt(2_086_302.5), // 1000-01-01
        Tt::from_jd_tt(2_816_787.5), // 3000-01-01
    ] {
        let e = SkyState::compute(t, eo).expect_err("outside the fit span must be an error");
        assert_eq!((e.t, e.first, e.last), (t, first, last));
        assert!(e.to_string().contains("1550 to 2650"), "{e}");
    }
}
