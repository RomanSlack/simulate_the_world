//! The light of the engine's CPU sky against measured light, one row per measurement: sun, sky,
//! their ratio, a wall in shade, sky luminance and colour, by season and sun height.
//!
//! cargo test --release -p stw-atmosphere --test hours measured -- --nocapture
//!
//! Every range is what was measured, never what the engine gives. If a change of light breaks a
//! row, the change is wrong or the source is: do not widen the row to make it pass. Collected by
//! lane hold-light on 2026-12-25 from the tables of the hour and season lanes in docs/research/light;
//! only sources whose data or text was opened there or here. Moonlight has its own test in
//! `celestial` (lane hour-fullmoon).

use super::{Day, Rgb, Row, luminance};
use rayon::prelude::*;
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::model::{Model, sky_radiance};

/// Where and when: air, eye height and ground of the measurement, on the engine's own planet.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Case {
    /// Valley View stand on 15 July, clean air (AOD 0.05). Also for May and October: the rows are at
    /// 1 AU or ratios, and the city's air is 0.05 then too (season-spring, season-autumn; the 0.024 of
    /// October at Onaqui is desert air).
    Stand,
    /// January air (AOD 0.031), land with snow (0.6) and without (0.12).
    Snow,
    Bare,
    /// Ithaca, New York, 270 m, 27 May 2013, AOD 0.04 / um^0.8.
    Ithaca,
    /// Sacramento Peak, New Mexico, 2,800 m; AOD 0.04 gives the paper's clear-day transmission.
    SacramentoPeak,
}

#[derive(Clone, Copy, Debug)]
enum What {
    /// klx at 1 AU: normal to the beam; sky on a level surface.
    Beam,
    Sky,
    /// The same on the date itself.
    SkyToday,
    /// Beam on level ground over sky, both in lux.
    BeamOverSky,
    /// Sky light on an open wall turned away from the sun, over sky light on level ground.
    WallSky,
    /// The same wall over all light on level ground (sun down: sky only).
    WallOverLevel,
    BeamK,
    SkyK,
    /// cd/m2: zenith.
    Zenith,
    /// Zenith at this sun height over zenith at 3 deg lower.
    ZenithFall,
    /// cd/m2 at (height above the horizon, azimuth from the sun).
    At(f64, f64),
    /// Zenith colour, linear Rec.709.
    ZenithRg,
    ZenithBg,
    /// Level sky with snow over the same without.
    SnowGain,
}
use What::*;

struct Measured {
    case: Case,
    el: f64,
    what: What,
    low: f64,
    high: f64,
    source: &'static str,
}

const fn m(case: Case, el: f64, what: What, low: f64, high: f64, source: &'static str) -> Measured {
    Measured { case, el, what, low, high, source }
}

/// NOAA SOLRAD Salt Lake City, 40.77 N, 1,288 m, 1-minute data, clear half days (screen of lane
/// hour-1300), 25 June to 5 August 2015 to 2026: 198 to 455 half days a row. Range: 5th to 95th
/// percentile of the half of them with less sky light for their beam (the engine's air is a
/// clean day, not a median one), widened by the instruments (2% beam, 5% sky: SURFRAD's figures)
/// and by 2 to 2.5% for the lm/W, which are libRadtran's: the station measures W/m2.
/// Data and README: gml.noaa.gov/aftp/data/radiation/isis
const SLC: &str = "SOLRAD Salt Lake City, July";
/// The same station and method, 16 April to 15 May 2011 to 2025 (data of lane season-spring).
/// Only 19 to 33 clear half days a row pass its screen.
const SLC_MAY: &str = "SOLRAD Salt Lake City, May";
/// The same station, 30 September to 10 October 2017 to 2026, 44 clear days: cleanest quarter to
/// median, times 0.87 from W to lux, +-5%. Reduced by lane season-autumn.
const SLC_OCT: &str = "SOLRAD Salt Lake City, October";
/// The same station near sunset, 184 evenings and 192 mornings (lane hour-2045): 1 deg is the
/// middle half of all evenings, 0 and 2 deg its cleanest quarters with the same spread; +-0.7 W/m2
/// for the sensor's night offset; 141 lm/W, libRadtran's at 5 deg, so an estimate below that.
const SLC_LOW: &str = "SOLRAD Salt Lake City, low sun";
/// The same station, 1,051 winter days with snow depth from GHCN USW00024127 (lane season-winter):
/// sky light at 8 cm of snow or more over bare ground, same beam: 90% interval. Broadband, so
/// the upper end is 5% wider for lux (estimate: blue gains most from a white ground).
const SLC_SNOW: &str = "SOLRAD Salt Lake City, snow";
/// Perez et al. 1990 and 1988 (SAND88-7030), sky light on tilted sensors at US stations, the
/// published coefficients as in pvlib's irradiance.py, at the July medians of `SLC`. Range: the
/// fits of Phoenix, Albuquerque, El Monte, Albany and the two composites, +-5% for the sensors.
/// Osage is left out (its clearest class is an unstable fit). Broadband, sky only.
const PEREZ: &str = "Perez, tilted sensors, 6 fits";
/// Koomen, Lock, Packer, Scolnik, Tousey and Hulburt 1952 (J. Opt. Soc. Am. 42, 353). Zenith: Table
/// I (2,800 m) to Table II (Maryland, 30 m), the stand lies between. Wall: Table III, the light
/// meter, and Table I integrated over the sky, which agree within 5%; +-10%.
const KOOMEN: &str = "Koomen et al. 1952";
/// Patat, Ugolnikov and Postylyakov 2006 (astro-ph/0604128), Table 1, V: 11.84 + 1.518 x - 0.057 x^2
/// mag/arcsec2, x = sun depth - 5 deg, scatter 0.18 mag. Paranal, 2,635 m: up to 1 / 0.7 brighter low down
/// (their comparison with a low site). 108,000 cd/m2 at 0 mag.
const PATAT: &str = "Patat et al. 2006, Paranal";
/// Kider et al. 2014 (ACM TOG 33(6)), 81 sky spectra of one clear morning, integrated by lane
/// hour-1000. +-15% luminance: what two plausible aerosols for that day differ by (scout-skylight:
/// 0.95 and 1.09). +-8% colour is an estimate: the scan has no error bars.
const KIDER: &str = "Kider et al. 2014, Ithaca";
/// NREL SRRL, Golden CO, 14 clear half days of May to July 2012, six-band radiometer (lane
/// hour-1830): least to most, the beam 65 K lower for the 330 m the stand lies below it.
const SRRL: &str = "NREL SRRL 2012, six bands";

#[rustfmt::skip]
const MEASURED: &[Measured] = &[
    m(Case::Stand, 10.0, Beam, 42.8, 57.2, SLC), m(Case::Stand, 10.0, Sky, 4.72, 6.63, SLC), m(Case::Stand, 10.0, BeamOverSky, 1.18, 2.06, SLC),
    m(Case::Stand, 15.0, Beam, 58.0, 73.4, SLC), m(Case::Stand, 15.0, Sky, 5.65, 8.00, SLC), m(Case::Stand, 15.0, BeamOverSky, 1.99, 3.28, SLC),
    m(Case::Stand, 20.0, Beam, 69.2, 86.8, SLC), m(Case::Stand, 20.0, Sky, 6.23, 9.04, SLC), m(Case::Stand, 20.0, BeamOverSky, 2.78, 4.60, SLC),
    m(Case::Stand, 30.0, Beam, 84.0, 99.6, SLC), m(Case::Stand, 30.0, Sky, 7.00, 10.3, SLC), m(Case::Stand, 30.0, BeamOverSky, 4.31, 6.93, SLC),
    m(Case::Stand, 45.0, Beam, 92.6, 108.0, SLC), m(Case::Stand, 45.0, Sky, 7.56, 11.4, SLC), m(Case::Stand, 45.0, BeamOverSky, 5.99, 9.77, SLC),
    m(Case::Stand, 60.0, Beam, 97.9, 113.0, SLC), m(Case::Stand, 60.0, Sky, 7.80, 12.6, SLC), m(Case::Stand, 60.0, BeamOverSky, 6.94, 12.2, SLC),
    m(Case::Stand, 69.9, Beam, 99.5, 114.0, SLC), m(Case::Stand, 69.9, Sky, 8.19, 12.3, SLC), m(Case::Stand, 69.9, BeamOverSky, 7.97, 12.6, SLC),
    m(Case::Stand, 14.5, Beam, 62.0, 74.3, SLC_MAY), m(Case::Stand, 14.5, Sky, 5.48, 7.42, SLC_MAY), m(Case::Stand, 14.5, BeamOverSky, 2.21, 3.30, SLC_MAY),
    m(Case::Stand, 16.5, Beam, 67.0, 80.1, SLC_MAY), m(Case::Stand, 16.5, Sky, 5.77, 8.06, SLC_MAY), m(Case::Stand, 16.5, BeamOverSky, 2.58, 3.76, SLC_MAY),
    m(Case::Stand, 64.0, Beam, 104.0, 115.0, SLC_MAY), m(Case::Stand, 64.0, Sky, 8.36, 11.0, SLC_MAY), m(Case::Stand, 64.0, BeamOverSky, 8.82, 12.0, SLC_MAY),
    m(Case::Stand, 44.3, BeamOverSky, 6.94, 8.61, SLC_OCT),
    m(Case::Stand, 2.0, SkyToday, 1.62, 2.13, SLC_LOW), m(Case::Stand, 1.0, SkyToday, 1.14, 1.58, SLC_LOW), m(Case::Stand, 0.0, SkyToday, 0.72, 1.03, SLC_LOW),
    m(Case::Snow, 10.3, SnowGain, 1.10, 1.22, SLC_SNOW), m(Case::Snow, 15.0, SnowGain, 1.15, 1.28, SLC_SNOW),
    m(Case::Snow, 20.0, SnowGain, 1.20, 1.34, SLC_SNOW), m(Case::Snow, 28.2, SnowGain, 1.24, 1.38, SLC_SNOW),
    m(Case::Stand, 10.0, WallSky, 0.462, 0.715, PEREZ), m(Case::Stand, 20.0, WallSky, 0.408, 0.665, PEREZ), m(Case::Stand, 30.0, WallSky, 0.390, 0.693, PEREZ),
    m(Case::Stand, 45.0, WallSky, 0.355, 0.605, PEREZ),
    m(Case::SacramentoPeak, 0.0, WallOverLevel, 0.563, 0.717, KOOMEN),
    m(Case::Stand, 0.0, Zenith, 86.0, 161.0, KOOMEN), m(Case::Stand, -3.0, Zenith, 10.8, 21.5, KOOMEN),
    m(Case::Stand, -8.0, Zenith, 0.0405, 0.0805, PATAT),
    m(Case::Ithaca, 41.1, Zenith, 1770.0, 2390.0, KIDER), m(Case::Ithaca, 41.1, At(12.1, 88.0), 3370.0, 4560.0, KIDER),
    m(Case::Ithaca, 41.1, At(33.7, 88.0), 1890.0, 2560.0, KIDER), m(Case::Ithaca, 41.1, At(12.1, 9.25), 9400.0, 12700.0, KIDER),
    m(Case::Ithaca, 41.1, ZenithRg, 0.645, 0.757, KIDER), m(Case::Ithaca, 41.1, ZenithBg, 1.56, 1.83, KIDER),
    m(Case::Stand, 25.5, BeamK, 5030.0, 5255.0, SRRL), m(Case::Stand, 25.5, SkyK, 11400.0, 15500.0, SRRL),
];

/// Rows the engine misses today, for a known reason: see the tests that hold them. Once one passes,
/// move its rows up into `MEASURED`.
#[rustfmt::skip]
const TWILIGHT_ZENITH: &[Measured] = &[
    m(Case::Stand, -6.0, Zenith, 0.237, 0.646, KOOMEN), m(Case::Stand, -9.0, Zenith, 0.0081, 0.0161, KOOMEN), m(Case::Stand, -6.0, ZenithFall, 29.0, 40.0, KOOMEN),
];
#[rustfmt::skip]
const TWILIGHT_WALL: &[Measured] = &[
    m(Case::SacramentoPeak, -3.0, WallOverLevel, 0.405, 0.506, KOOMEN), m(Case::SacramentoPeak, -6.0, WallOverLevel, 0.353, 0.451, KOOMEN),
];
/// Part of the wall's gap may be ours: `PEREZ` is broadband, and blue light comes more evenly from
/// the whole sky than infrared. Part of Ithaca's too: that day's aerosol absorbed more than ours (9% in the mean).
#[rustfmt::skip]
const OPPOSITE_THE_SUN: &[Measured] = &[
    m(Case::Ithaca, 41.1, At(12.1, 178.0), 3410.0, 4610.0, KIDER), m(Case::Ithaca, 41.1, At(33.7, 178.0), 1370.0, 1850.0, KIDER),
    m(Case::Stand, 60.0, WallSky, 0.314, 0.495, PEREZ), m(Case::Stand, 69.9, WallSky, 0.284, 0.418, PEREZ),
];

fn day(case: Case) -> Day {
    let clean = AtmosphereParams::natural_present_slc_clean_summer();
    let aod = |a: f32| AtmosphereParams { scattering_band: clean.scattering_band, ..AtmosphereParams::natural_present_slc().with_aod550(a) };
    let site = |ground: f32, a: f32| AtmosphereParams { ground_altitude_m: ground, bottom_radius_m: clean.bottom_radius_m - clean.ground_altitude_m + ground, ..aod(a) };
    match case {
        Case::Stand => Day::at("2026-07-15", clean, 1_500.0, 0.15),
        Case::Snow => Day::at("2027-01-15", aod(0.031), 1_500.0, 0.6),
        Case::Bare => unreachable!("the snow day over darker ground"),
        Case::Ithaca => Day::at("2013-05-27", site(270.0, 0.0645), 272.0, 0.15),
        Case::SacramentoPeak => Day::at("2026-07-15", site(2_800.0, 0.04), 2_802.0, 0.15),
    }
}

/// The same air and sun over ground of another albedo.
fn over(d: &Day, albedo: f64) -> Day {
    let m = Model { albedo: [albedo; 3], ..d.m };
    Day { p: d.p, m, luts: d.luts.clone(), toa: d.toa, albedo, track: d.track.clone(), noon_utc: d.noon_utc, eye_m: d.eye_m, au2: d.au2 }
}

/// Sky radiance (W m^-2 sr^-1 per channel) `up` deg above the horizon, `az` deg from the sun.
fn sky_at(d: &Day, sun_el: f64, up: f64, az: f64) -> Rgb {
    let ((s, c), (sa, ca), (sz, cz)) = (up.to_radians().sin_cos(), az.to_radians().sin_cos(), sun_el.to_radians().sin_cos());
    let l = sky_radiance(&d.m, &d.luts, [0.0, 0.0, d.m.bottom + d.eye_m - f64::from(d.p.ground_altitude_m)], [c * ca, c * sa, s], [cz, 0.0, sz], 96);
    std::array::from_fn(|k| l[k] * f64::from(d.toa[k]))
}

/// Engine value of every row, in the order of `rows`.
fn engine(rows: &[Measured]) -> Vec<f64> {
    // Each sky dome once: (case, sun height).
    let mut domes: Vec<(Case, f64)> = vec![];
    for r in rows {
        let more = match r.what {
            ZenithFall => Some((r.case, r.el - 3.0)),
            SnowGain => Some((Case::Bare, r.el)),
            _ => None,
        };
        domes.extend([(r.case, r.el)].into_iter().chain(more));
    }
    let mut cases: Vec<Case> = vec![];
    for (c, _) in &domes {
        if *c != Case::Bare && !cases.contains(c) {
            cases.push(*c);
        }
    }
    // The sky tables take seconds and do not depend on the ground's albedo.
    let mut days: Vec<(Case, Day)> = cases.par_iter().map(|&c| (c, day(c))).collect();
    let bare = days.iter().find(|d| d.0 == Case::Snow).map(|(_, s)| (Case::Bare, over(s, 0.12)));
    days.extend(bare);
    let day = |c: Case| &days.iter().find(|d| d.0 == c).unwrap().1;
    let mut once: Vec<(Case, f64)> = vec![];
    for d in domes {
        if !once.contains(&d) {
            once.push(d);
        }
    }
    let done: Vec<((Case, f64), Row)> = once.par_iter().map(|&(c, el)| ((c, el), day(c).row(el))).collect();
    let row = |c: Case, el: f64| &done.iter().find(|d| d.0 == (c, el)).unwrap().1;
    let kelvin = |c: Rgb| super::cct(c).unwrap_or(f64::NAN);
    rows.iter()
        .map(|r| {
            let (d, e) = (day(r.case), row(r.case, r.el));
            let mu = r.el.to_radians().sin().max(0.0);
            let (sun, sky, z) = (luminance(e.sun), luminance(e.sky), luminance(e.zenith));
            match r.what {
                Beam => sun / d.au2 / 1e3,
                Sky => sky / d.au2 / 1e3,
                SkyToday => sky / 1e3,
                BeamOverSky => sun * mu / sky,
                // With the sun down all light on level ground is the sky.
                WallSky | WallOverLevel => luminance(e.wall_sky) / sky,
                BeamK => kelvin(e.sun),
                SkyK => kelvin(e.sky),
                Zenith => z,
                ZenithFall => z / luminance(row(r.case, r.el - 3.0).zenith),
                At(up, az) => luminance(sky_at(d, r.el, up, az)),
                ZenithRg => e.zenith[0] / e.zenith[1],
                ZenithBg => e.zenith[2] / e.zenith[1],
                SnowGain => sky / luminance(row(Case::Bare, r.el).sky),
            }
        })
        .collect()
}

/// Prints the rows and returns those outside their range.
fn check(rows: &[Measured]) -> Vec<String> {
    let values = engine(rows);
    println!("{:<15} {:>5}  {:<18} {:>8} {:>8} {:>8}  {:>6}  source", "case", "sun", "what", "low", "high", "engine", "");
    let mut out = vec![];
    for (r, v) in rows.iter().zip(values) {
        // NaN fails too.
        let ok = v >= r.low && v <= r.high;
        let line = format!("{:<15} {:>5}  {:<18} {:>8} {:>8} {:>8.4}  {:>6}  {}", format!("{:?}", r.case), r.el, format!("{:?}", r.what), r.low, r.high, v, if ok { "" } else if v < r.low { "LOW" } else { "HIGH" }, r.source);
        println!("{line}");
        if !ok {
            out.push(line);
        }
    }
    out
}

/// Prints the rows and fails if one lies outside its range.
fn hold(rows: &[Measured]) {
    let bad = check(rows);
    assert!(bad.is_empty(), "{} of {} rows outside what was measured:\n{}", bad.len(), rows.len(), bad.join("\n"));
}

#[test]
fn measured_light() {
    hold(MEASURED);
}

#[test]
#[ignore = "bug: the twilight zenith falls too slowly, 2 times too bright at sun -9 (lanes hour-2130, night)"]
fn twilight_zenith() {
    hold(TWILIGHT_ZENITH);
}

#[test]
#[ignore = "bug: in twilight too little light comes from the side opposite the sun (lane hour-0530)"]
fn twilight_wall() {
    hold(TWILIGHT_WALL);
}

#[test]
#[ignore = "bug: by day the sky opposite the sun is too bright in clean air (lane sky-four-bands, ADR 0144)"]
fn sky_opposite_the_sun() {
    hold(OPPOSITE_THE_SUN);
}
