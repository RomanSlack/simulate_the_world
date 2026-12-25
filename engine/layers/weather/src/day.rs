//! What the local weather is at a world instant. A pure function of the clock,
//! the place and the day's integer hash, so any two visits to the same instant
//! agree and a clock jump needs no history.

use crate::after_rain::Shower;

/// Strengths of the local weather. Zero everywhere is dry clear air.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Now {
    /// Valley fog, 0 to 1.
    pub fog: f32,
    /// Haze held under the inversion lid, 0 to 1.
    pub haze: f32,
    /// Mist rising from wet slopes and canyons, 0 to 1.
    pub mist: f32,
    /// Share of the clouds' rain that falls, 0 to 1.
    pub rain: f32,
    /// Optical depth of cloud needed before it rains.
    pub threshold: f32,
    /// Wetness of exposed ground, 0 to 1.
    pub wet: f32,
    /// Cloud amount for a storm day; `None` keeps the snapshot's.
    pub deck: Option<f32>,
}

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn hash(day: i64, salt: u32) -> f64 {
    let mut n = (day as u32).wrapping_mul(0x9e37_79b9) ^ salt.wrapping_mul(0x85eb_ca6b);
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb_352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846c_a68b);
    f64::from((n ^ (n >> 16)) >> 8) / 16_777_216.
}

/// Hours of local mean solar time and the local solar day number.
pub fn local_hour(unix_s: f64, lon_deg: f64) -> (f64, i64) {
    let t = unix_s + lon_deg * 240.;
    (t.rem_euclid(86_400.) / 3600., t.div_euclid(86_400.) as i64)
}

/// Clock of a prescribed storm's clouds, seconds from noon. Same instant, same
/// sky. It has to stay small: wind shear times the clock tilts the clouds, and
/// after days they are streaks. It wraps at 03:00, when `storm` has no cloud.
pub fn storm_clock(unix_s: f64, lon_deg: f64) -> f64 {
    let hour = local_hour(unix_s, lon_deg).0;
    (hour - 12. + if hour < 3. { 24. } else { 0. }) * 3600.
}

/// Share of a storm's fall that is snow at an altitude. Monthly means of Salt
/// Lake City (about -2 C in January, 26 C in July, 1,290 m), 6.5 C per km, and
/// 6 C of storm cooling. An estimate for mid latitudes, not a forecast.
pub fn snow_share(unix_s: f64, lat_deg: f64, altitude_m: f64) -> f32 {
    let t = 12. - 14. * (2. * winter(unix_s, lat_deg) - 1.) - 6.5e-3 * (altitude_m - 1290.) - 6.;
    (1. - smooth(-0.5, 2., t)) as f32
}

/// Season, 1 in midwinter.
fn winter(unix_s: f64, lat_deg: f64) -> f64 {
    let year = (unix_s / 31_556_952.).rem_euclid(1.);
    0.5 + 0.5 * ((year - 0.02) * std::f64::consts::TAU).cos() * lat_deg.signum()
}

/// Drying exposed ground after rain, hours to fall by 1/e.
const DRY_H: f64 = 1.6;

/// Cloud amount, rain and ground wetness of the prescribed afternoon storm.
/// It builds from noon, rains from 14:20 to 17:10 and is gone by 19:00.
fn storm(hour: f64) -> (f32, f32, f32, f32) {
    let deck = 0.34 + 0.56 * smooth(11.5, 15., hour) - 0.56 * smooth(16.6, 19.2, hour);
    let deck = deck * smooth(0., 1.5, (hour - 3.).abs());
    let rain = smooth(14.1, 15.2, hour) * (1. - smooth(16.6, 17.6, hour));
    // Wetness follows the rain up and then dries exponentially.
    let wet = if hour < 17. { smooth(14.4, 15.4, hour) } else { (-(hour - 17.) / DRY_H).exp() };
    let mist = smooth(15.6, 17.4, hour) * (1. - smooth(19., 21.5, hour));
    (deck as f32, rain as f32, wet as f32, mist as f32)
}

/// The prescribed storm as the ground receives it: its middle hours at 6 mm/h.
const STORM_RAIN: (f64, f64, f64) = (14.65, 17.1, 6.);

/// Rains that fell before `unix_s` (ADR 0307), latest last. `storm` has one every
/// afternoon. `rained=H` in the `--weather` value is a rain of 3 h at 5 mm/h that
/// ended at H hours local solar time, the last time the clock passed it.
pub fn showers(unix_s: f64, lon_deg: f64, spec: &str) -> Vec<Shower> {
    let ended = spec.split(',').find_map(|p| p.strip_prefix("rained=")).map(|v| v.parse::<f64>().unwrap_or_else(|_| panic!("--weather rained: {v} is not a number")));
    let (start, end, mm_h, days) = match ended {
        Some(h) => (h - 3., h, 5., 1),
        None if spec.starts_with("storm") => (STORM_RAIN.0, STORM_RAIN.1, STORM_RAIN.2, 2),
        None => return Vec::new(),
    };
    let (hour, _) = local_hour(unix_s, lon_deg);
    let midnight = unix_s - hour * 3600.;
    // `rained` counts whole rains, a storm also the one that is falling.
    let today = if hour >= if ended.is_some() { end } else { start } { 0 } else { 1 };
    (today..today + days).rev().map(|d| midnight - f64::from(d) * 86_400.).map(|day| Shower { start_s: day + start * 3600., end_s: day + end * 3600., mm_h }).collect()
}

/// Local days on which a measured winter storm ended, for the dates that have
/// snow fields: 10 to 12 January 2013 (Salt Lake City airport reports), 1 February
/// 2013 and 5 to 6 December 2026 (SNODAS, layers/snow-ice/README.md).
const STORM_END: [i64; 3] = [15_717, 15_737, 20_793];

/// Days since the last winter front. A measured storm counts for eleven days.
/// Outside those windows fronts pass every eleven days or so, set by a hash.
fn since_front(day: i64, hour: f64) -> f64 {
    let measured = STORM_END.iter().map(|end| day - end).find(|n| (0..=11).contains(n));
    let n = measured.unwrap_or_else(|| (day + (hash(day.div_euclid(11), 2) * 4.) as i64).rem_euclid(11));
    n as f64 + hour / 24.
}

/// Local weather at `unix_s`. `spec` is the `--weather` value: `auto` (default),
/// `off`, `storm`, or a list of overrides such as `fog=1,mist=0.6,rain=1`.
pub fn at(unix_s: f64, lat_deg: f64, lon_deg: f64, sun_elevation_deg: f64, spec: &str) -> Now {
    let mut now = Now { threshold: 240., ..Now::default() };
    if spec == "off" {
        return now;
    }
    let (hour, day) = local_hour(unix_s, lon_deg);
    // Long nights cool the valley further.
    let winter = winter(unix_s, lat_deg);
    // Radiation fog deepens until sunrise and burns off as the sun climbs.
    let night = smooth(1., 5.5, hour) * (1. - smooth(10., 12., hour));
    let burn = 1. - smooth(6., 26., sun_elevation_deg);
    let calm = hash(day, 1);
    now.fog = (night * burn * smooth(0.72 - 0.45 * winter, 1., calm)) as f32;
    now.haze = (night * burn * (0.25 + 0.75 * calm) * (0.35 + 0.65 * winter)) as f32;
    // Over a cold valley the winter lid outlasts noon and thickens from one
    // front to the next. Salt Lake City, January 2013: clear for four days
    // after the storm of the 12th, then hazy every day to the 23rd.
    // The count starts over at midnight: the front clears the lid over the next four hours.
    let lid = |day, hour| smooth(2., 8., since_front(day, hour));
    let passed = smooth(0., 4., hour);
    let spell = smooth(0.55, 0.95, winter) * (lid(day - 1, hour + 24.) * (1. - passed) + lid(day, hour) * passed) * (0.8 + 0.2 * ((hour - 7.) / 12. * std::f64::consts::PI).cos());
    now.haze = now.haze.max(spell as f32);
    now.rain = 1.;
    let mut parts = spec.split(',');
    if spec.starts_with("storm") {
        parts.next();
        let (deck, rain, wet, mist) = storm(hour);
        now.threshold = 45.;
        now.deck = Some(deck);
        now.rain = rain;
        now.wet = wet;
        now.mist = mist;
    }
    for part in parts {
        let Some((key, value)) = part.split_once('=') else {
            assert!(part.is_empty() || part == "auto", "--weather auto|off|storm|key=value,..., not {part}");
            continue;
        };
        let v: f32 = value.parse().unwrap_or_else(|_| panic!("--weather {key}: {value} is not a number"));
        match key {
            "fog" => now.fog = v,
            "haze" => now.haze = v,
            "mist" => now.mist = v,
            "rain" => now.rain = v,
            "tau" => now.threshold = v,
            "wet" => now.wet = v,
            "deck" => now.deck = Some(v),
            "rained" => {} // read by `showers`
            _ => panic!("--weather: unknown key {key}"),
        }
    }
    now
}

#[cfg(test)]
mod tests {
    use super::*;
    const LON: f64 = -111.86;
    // 2012-06-25 00:00 UTC.
    const DAY: f64 = 1_340_582_400.;
    fn clock(hour: f64) -> f64 {
        DAY + (hour - LON / 15.) * 3600.
    }

    #[test]
    fn storm_builds_rains_then_clears() {
        let s = |h| at(clock(h), 40.7, LON, 40., "storm");
        assert!(s(11.).rain == 0. && s(11.).wet == 0.);
        assert!(s(16.).rain > 0.95 && s(16.).deck > s(11.).deck);
        assert!(s(20.).rain == 0. && s(20.).deck < s(16.).deck);
        // Dries, never abruptly.
        let mut last = s(17.);
        for i in 1..600 {
            let q = s(17. + f64::from(i) * 0.01);
            assert!(q.wet <= last.wet && last.wet - q.wet < 0.01);
            last = q;
        }
        assert!((s(16.999).wet - s(17.).wet).abs() < 0.01);
    }

    #[test]
    fn showers_match_the_storm_and_the_clock() {
        assert!(showers(clock(18.), LON, "auto").is_empty());
        for (h, falling) in [(12., false), (16., true), (20., false)] {
            let s = showers(clock(h), LON, "storm");
            assert_eq!(s.len(), 2);
            assert!(s[0].end_s < s[1].start_s && s[1].start_s <= clock(h));
            assert_eq!(s[1].end_s > clock(h), falling);
        }
        let s = showers(clock(13.), LON, "auto,rained=12");
        assert!((s[0].end_s - clock(12.)).abs() < 1. && s.len() == 1);
        let s = showers(clock(11.), LON, "auto,rained=12");
        assert!((s[0].end_s - clock(-12.)).abs() < 1.);
        assert_eq!(at(clock(13.), 40.7, LON, 60., "auto,rained=12"), at(clock(13.), 40.7, LON, 60., "auto"));
    }

    #[test]
    fn storm_clouds_cross_midnight_and_december_snows() {
        let q = |h| storm_clock(clock(h), LON);
        assert!((q(24.001) - q(23.999) - 7.2).abs() < 0.01);
        assert!(at(clock(3.), 40.7, LON, -20., "storm").deck < Some(0.001));
        let december = DAY + 170. * 86_400.;
        assert_eq!(snow_share(december, 40.7, 1300.), 1.);
        assert_eq!(snow_share(DAY, 40.7, 1300.), 0.);
    }

    #[test]
    fn air_is_clean_after_a_measured_storm_and_thickens_later() {
        // The fresh-snow scene (2026-12-07 20:30 UTC), then January 2013 at 18:00 UTC.
        let haze = |t: f64, el| at(t, 40.7, LON, el, "auto").haze;
        assert_eq!(haze(1_796_675_400., 24.5), 0.);
        let january = |d: f64| haze(1_356_998_400. + (d - 1.) * 86_400. + 18. * 3600., 24.);
        assert!(january(13.) < 0.02 && january(17.) > january(15.) && january(23.) > 0.6);
    }

    #[test]
    fn fog_needs_night_and_burns_off() {
        for d in 0..60 {
            let t = f64::from(d) * 86_400.;
            assert_eq!(at(clock(13.) + t, 40.7, LON, 60., "auto").fog, 0.);
            assert_eq!(at(clock(6.) + t, 40.7, LON, 30., "auto").fog, 0.);
        }
        // High winter sun never burns it off, so noon has to.
        for d in 0..60 {
            let q = |h| at(clock(h) + f64::from(d) * 86_400., 60., LON, 6., "auto").fog;
            assert!((q(11.999) - q(12.001)).abs() < 0.01);
        }
        assert_eq!(at(clock(6.), 40.7, LON, 2., "off"), Now { threshold: 240., ..Now::default() });
        assert_eq!(at(clock(6.), 40.7, LON, 2., "fog=0.5").fog, 0.5);
    }
}
