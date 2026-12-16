//! celestial-0005 acceptance: star propagation and apparent places vs ERFA,
//! and the error of the blackbody photometry measured on the Sun.
//! Fixtures written by `tools/build_stars.py` (ERFA 2.0.1.5 via pyerfa).

use stw_celestial::spectral::integrate_rec709;
use stw_celestial::stars::{CatalogStar, SUN_BV, SUN_V, star_irradiance_rec709};
use stw_celestial::{EarthOrientation, SkyState, Tt, az_el, sun_spectral_irradiance};
use stw_planet_shape::geodetic_to_ecef;

const ARCSEC: f64 = std::f64::consts::PI / (180.0 * 3600.0);

fn rows(text: &str) -> Vec<Vec<f64>> {
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| l.split(',').map(|x| x.parse().unwrap()).collect())
        .collect()
}

fn sep(ra1: f64, de1: f64, ra2: f64, de2: f64) -> f64 {
    let a = stw_celestial::earth::radec_to_unit(ra1, de1);
    let b = stw_celestial::earth::radec_to_unit(ra2, de2);
    a.cross(b).length().atan2(a.dot(b))
}

fn instant() -> Tt {
    Tt::from_utc(2026, 1, 18, 6, 0, 0.0)
}

#[test]
fn propagation_matches_erfa_pmsafe() {
    let data = rows(include_str!("fixtures/stars_erfa_pmsafe.csv"));
    assert!(data.len() >= 100);
    let epoch = instant().jd_tt();
    let mut worst: f64 = 0.0;
    for r in &data {
        let s = CatalogStar {
            id: r[0] as u32,
            source: r[1] as u8,
            ra: r[2],
            dec: r[3],
            epoch_jd: r[4],
            pm_ra_cosdec_mas: r[5],
            pm_dec_mas: r[6],
            parallax_mas: r[7],
            rv_kms: 0.0,
            v: 0.0,
            bv: 0.0,
        };
        let (ra, dec) = s.radec_at(epoch);
        let e = sep(ra, dec, r[8], r[9]) / ARCSEC;
        worst = worst.max(e);
    }
    println!(
        "{} stars: max propagation error vs ERFA {:.2e} arcsec",
        data.len(),
        worst
    );
    assert!(worst <= 0.01, "{worst}");
}

#[test]
fn apparent_places_match_erfa_atco13() {
    // ICRS -> world frame (IAU 2006 precession, IAU 1980 nutation, GAST,
    // annual aberration) vs ERFA's full chain (IAU 2006/2000A, frame bias,
    // light deflection, diurnal aberration). Expected under 1 arcsec.
    let data = rows(include_str!("fixtures/stars_erfa_altaz.csv"));
    let t = instant();
    let sky = SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t))
        .expect("inside ephemeris validity");
    let (lat, lon) = (40.659f64.to_radians(), (-111.660f64).to_radians());
    let obs = geodetic_to_ecef(lat, lon, 3_456.0);
    let mut worst: f64 = 0.0;
    for r in &data {
        let u = stw_celestial::earth::radec_to_unit(r[1], r[2]);
        let d = sky.star_dir_ecef(u);
        let (az, el) = az_el(lat, lon, obs, obs + d * 1e20);
        let a = stw_celestial::earth::radec_to_unit(az, el);
        let b = stw_celestial::earth::radec_to_unit(r[3], r[4]);
        let e = a.cross(b).length().atan2(a.dot(b)) / ARCSEC;
        worst = worst.max(e);
    }
    println!(
        "{} stars: max apparent place error vs ERFA atco13 {worst:.3} arcsec",
        data.len()
    );
    assert!(worst < 1.0, "{worst}");
}

#[test]
fn apparent_places_with_diurnal_aberration_match_erfa_atco13() {
    // celestial-0007: `star_dir_from` adds the observer's rotation velocity (diurnal
    // aberration, 0.24 arcsec at Twin Peaks), which atco13 includes and
    // `star_dir_ecef` does not. What remains is IAU 1980 vs 2000A nutation, frame bias
    // and light deflection.
    let data = rows(include_str!("fixtures/stars_erfa_altaz.csv"));
    let t = instant();
    let sky = SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).expect("inside ephemeris validity");
    let (lat, lon) = (40.659f64.to_radians(), (-111.660f64).to_radians());
    let obs = geodetic_to_ecef(lat, lon, 3_456.0);
    let (mut worst_annual, mut worst): (f64, f64) = (0.0, 0.0);
    for r in &data {
        let u = stw_celestial::earth::radec_to_unit(r[1], r[2]);
        let b = stw_celestial::earth::radec_to_unit(r[3], r[4]);
        let err = |d: glam::DVec3| {
            let (az, el) = az_el(lat, lon, obs, obs + d * 1e20);
            let a = stw_celestial::earth::radec_to_unit(az, el);
            a.cross(b).length().atan2(a.dot(b)) / ARCSEC
        };
        worst_annual = worst_annual.max(err(sky.star_dir_ecef(u)));
        worst = worst.max(err(sky.star_dir_from(u, obs)));
    }
    println!("{} stars vs ERFA atco13: max {worst_annual:.3} arcsec annual aberration only, {worst:.3} with diurnal", data.len());
    assert!(worst < 0.1 && worst < worst_annual, "{worst} {worst_annual}");
}

#[test]
fn vega_synthetic_photometry_and_blackbody_error() {
    // Independent check of the passbands and the Sun-based zero points: the
    // CALSPEC spectrum of Vega must give Johnson V = 0.03, B-V = 0.00
    // (Bessell 1990 standard values). Then the error of drawing an A0 star as
    // a colour-temperature blackbody.
    let vega = rows(include_str!("fixtures/vega_calspec_1nm.csv"));
    let f = |l: f64| {
        let i = (l - 300.0).floor();
        if (0.0..vega.len() as f64).contains(&i) {
            vega[i as usize][1]
        } else {
            0.0
        }
    };
    let (v, bv) = stw_celestial::stars::synthetic_v_bv(f);
    let truth = integrate_rec709(f);
    let model = star_irradiance_rec709(v, bv);
    let err: Vec<f64> = (0..3).map(|c| model[c] / truth[c] - 1.0).collect();
    println!(
        "Vega synthetic V {v:.3} B-V {bv:.3} (colour temperature {:.0} K); blackbody channel errors {:+.2}% {:+.2}% {:+.2}%",
        stw_celestial::stars::colour_temperature(bv),
        err[0] * 100.0,
        err[1] * 100.0,
        err[2] * 100.0
    );
    assert!((v - 0.03).abs() < 0.03 && bv.abs() < 0.03, "{v} {bv}");
    for e in err {
        assert!(e.abs() < 0.08, "{e}");
    }
}

#[test]
fn blackbody_photometry_error_on_the_sun() {
    // The method (colour-temperature blackbody at the catalogue V and B-V)
    // applied to the Sun's V and B-V, against the TSIS-1 spectrum itself.
    let truth = integrate_rec709(sun_spectral_irradiance);
    let model = star_irradiance_rec709(SUN_V, SUN_BV);
    let err: Vec<f64> = (0..3).map(|c| model[c] / truth[c] - 1.0).collect();
    println!(
        "Sun via blackbody: channel errors {:+.2}% {:+.2}% {:+.2}%",
        err[0] * 100.0,
        err[1] * 100.0,
        err[2] * 100.0
    );
    for e in err {
        assert!(e.abs() < 0.06, "{e}");
    }
}
