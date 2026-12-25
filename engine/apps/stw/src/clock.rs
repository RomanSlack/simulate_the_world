//! The world clock (ADR 0039): one instant every dated input reads, a rate, calendar steps,
//! named moments solved from the ephemeris at a place, and the scenes file.

use glam::DVec3;
use stw_celestial::{EarthOrientation, SkyState, Tt};

/// UTC calendar instant: year, month, day, hour, minute, second.
pub type Utc = (i32, u32, u32, u32, u32, f64);

/// Days since 1970-01-01 of a civil date (Hinnant's `days_from_civil`).
pub fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = y as i64 - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Civil date of a day count since 1970-01-01.
pub fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    ((yoe + era * 400 + i64::from(m <= 2)) as i32, m, d)
}

/// Whether the calendar and the clock have this instant (February 31 would roll over).
pub fn exists(u: Utc) -> bool {
    (1..=12).contains(&u.1) && civil_from_days(days_from_civil(u.0, u.1, u.2)) == (u.0, u.1, u.2) && u.3 < 24 && u.4 < 60 && (0.0..60.0).contains(&u.5)
}

/// Seconds since 1970-01-01T00:00 UTC (no leap seconds, like `Tt::from_utc`'s input).
pub fn to_seconds(u: Utc) -> f64 {
    days_from_civil(u.0, u.1, u.2) as f64 * 86_400.0 + u.3 as f64 * 3600.0 + u.4 as f64 * 60.0 + u.5
}

pub fn from_seconds(t: f64) -> Utc {
    let days = (t / 86_400.0).floor();
    let (y, mo, d) = civil_from_days(days as i64);
    let s = t - days * 86_400.0;
    let h = (s / 3600.0).floor();
    let mi = ((s - h * 3600.0) / 60.0).floor();
    (y, mo, d, h as u32, mi as u32, s - h * 3600.0 - mi * 60.0)
}

/// The same day-of-month and time `n` months later (clamped to the month's last day).
pub fn add_months(u: Utc, n: i32) -> Utc {
    let m0 = u.0 * 12 + u.1 as i32 - 1 + n;
    let (y, mo) = (m0.div_euclid(12), m0.rem_euclid(12) as u32 + 1);
    let last = civil_from_days(days_from_civil(if mo == 12 { y + 1 } else { y }, if mo == 12 { 1 } else { mo + 1 }, 1) - 1).2;
    (y, mo, u.2.min(last), u.3, u.4, u.5)
}

/// One world clock: the instant (seconds since 1970 UTC) and its rate (world seconds per
/// real second; 0 paused). Headless runs keep rate 0 unless asked (determinism, rule 3).
#[derive(Clone, Copy, Debug)]
pub struct WorldClock {
    pub t: f64,
    pub rate: f64,
}

/// Rates R cycles through.
pub const RATES: [f64; 4] = [0.0, 1.0, 60.0, 600.0];

impl WorldClock {
    pub fn new(u: Utc, rate: f64) -> Self {
        Self { t: to_seconds(u), rate }
    }
    pub fn utc(&self) -> Utc {
        from_seconds(self.t)
    }
    pub fn advance(&mut self, real_dt_s: f64) {
        self.t += self.rate * real_dt_s;
    }
    pub fn next_rate(&mut self) {
        let i = RATES.iter().position(|&r| r == self.rate).map_or(0, |i| (i + 1) % RATES.len());
        self.rate = RATES[i];
    }
}

/// US Mountain clock time (MST, or MDT under the 2007 US rule: second Sunday of March to the
/// first Sunday of November, 2:00 local): the owner's wall clock in the Salt Lake Valley.
pub fn mountain_time(t: f64) -> (Utc, &'static str) {
    let y = from_seconds(t).0;
    let sunday_on_or_after = |m: u32, d: u32| {
        let z = days_from_civil(y, m, d);
        z + (3 - z).rem_euclid(7) // 1970-01-01 was a Thursday: (z + 4) % 7 == 0 is Sunday
    };
    let start = sunday_on_or_after(3, 8) as f64 * 86_400.0 + 9.0 * 3600.0; // 2:00 MST = 09:00 UTC
    let end = sunday_on_or_after(11, 1) as f64 * 86_400.0 + 8.0 * 3600.0; // 2:00 MDT = 08:00 UTC
    if t >= start && t < end { (from_seconds(t - 6.0 * 3600.0), "MDT") } else { (from_seconds(t - 7.0 * 3600.0), "MST") }
}

pub fn sky(t: f64) -> Option<SkyState> {
    let (y, mo, d, h, mi, s) = from_seconds(t);
    let tt = Tt::from_utc(y, mo, d, h, mi, s);
    SkyState::compute(tt, EarthOrientation::assume_ut1_eq_utc(tt)).ok()
}

/// Geometric sun elevation (degrees) seen from `p` (ECEF, m) with local up `up`.
pub fn sun_elevation(t: f64, p: DVec3, up: DVec3) -> f64 {
    sky(t).map_or(0.0, |s| s.sun_dir_from(p).dot(up).clamp(-1.0, 1.0).asin().to_degrees())
}

/// Named moments of ADR 0039, in the order of the digit keys 1 to 7, then midnight.
pub const MOMENTS: [&str; 8] = ["sunrise", "noon", "golden", "sunset", "civil", "nautical", "night", "midnight"];

/// The instant of a named moment on the local solar day of `t` at longitude `lon_deg`,
/// seen from `p` / `up`. `golden` and the twilights are the evening ones. `HH:MM` is local
/// solar time. `None` if the sun never reaches that elevation that day (polar summer).
pub fn moment(name: &str, t: f64, lon_deg: f64, p: DVec3, up: DVec3) -> Option<f64> {
    // Local solar midnight that starts the day containing t.
    let off = lon_deg / 15.0 * 3600.0;
    let day0 = ((t + off) / 86_400.0).floor() * 86_400.0 - off;
    if let Some((h, m)) = name.split_once(':') {
        let (h, m) = (h.parse::<f64>().ok()?, m.parse::<f64>().ok()?);
        return ((0.0..24.0).contains(&h) && (0.0..60.0).contains(&m)).then_some(day0 + h * 3600.0 + m * 60.0);
    }
    let el = |x: f64| sun_elevation(x, p, up);
    let extreme = |a: f64, b: f64, max: bool| {
        let (mut a, mut b) = (a, b);
        for _ in 0..60 {
            let (m1, m2) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
            if (el(m1) < el(m2)) == max { a = m1 } else { b = m2 }
        }
        0.5 * (a + b)
    };
    let noon = extreme(day0 + 6.0 * 3600.0, day0 + 18.0 * 3600.0, true);
    let crossing = |target: f64, a: f64, b: f64| -> Option<f64> {
        // el - target changes sign once between a and b (monotonic half of the day)
        let (mut a, mut b) = (a, b);
        let fa = el(a) - target;
        if fa.signum() == (el(b) - target).signum() {
            return None;
        }
        for _ in 0..50 {
            let m = 0.5 * (a + b);
            if (el(m) - target).signum() == fa.signum() { a = m } else { b = m }
        }
        Some(0.5 * (a + b))
    };
    let midnight = extreme(noon, noon + 24.0 * 3600.0, false);
    let morning_low = extreme(noon - 24.0 * 3600.0, noon, false);
    match name {
        "noon" => Some(noon),
        "midnight" => Some(midnight),
        // upper limb on a sea-level horizon: -0.83 deg geometric
        "sunrise" => crossing(-0.833, morning_low, noon),
        "sunset" => crossing(-0.833, noon, midnight),
        "golden" => crossing(6.0, noon, midnight),
        "civil" => crossing(-6.0, noon, midnight),
        "nautical" => crossing(-12.0, noon, midnight),
        "night" => crossing(-18.0, noon, midnight),
        _ => None,
    }
}

/// A named scene from `apps/stw/scenes.toml`: a world instant, and optionally a place and
/// extra flags.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub name: String,
    pub utc: String,
    pub stand: Option<String>,
    pub flags: Vec<String>,
    pub note: String,
}

pub fn scenes_file() -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("scenes.toml")
}

pub fn load_scenes() -> Result<Vec<Scene>, String> {
    let p = scenes_file();
    let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    let v: toml::Table = toml::from_str(&text).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut out = Vec::new();
    for (name, s) in &v {
        out.push(Scene {
            name: name.clone(),
            utc: s.get("utc").and_then(|x| x.as_str()).ok_or(format!("scene {name}: no utc"))?.to_string(),
            stand: s.get("stand").and_then(|x| x.as_str()).map(str::to_string),
            flags: s.get("flags").and_then(|x| x.as_array()).map_or(Vec::new(), |a| a.iter().filter_map(|f| f.as_str().map(str::to_string)).collect()),
            note: s.get("note").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        });
    }
    // File order (the F1 to F8 keys): the table itself comes back sorted by name.
    out.sort_by_key(|s| text.find(&format!("\n[{}]", s.name)).unwrap_or(usize::MAX));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenes_load_in_file_order() {
        let s = load_scenes().unwrap();
        assert_eq!(s[0].name, "blanche-golden");
        assert_eq!(s[7].name, "dive"); // F8; later scenes are for --scene
    }

    #[test]
    fn calendar_round_trip() {
        for z in [-800_000i64, -1, 0, 1, 15_000, 20_634, 2_000_000] {
            let (y, m, d) = civil_from_days(z);
            assert_eq!(days_from_civil(y, m, d), z);
        }
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(from_seconds(to_seconds((2012, 6, 26, 3, 20, 0.0))), (2012, 6, 26, 3, 20, 0.0));
        assert_eq!(add_months((2026, 1, 31, 0, 0, 0.0), 1), (2026, 2, 28, 0, 0, 0.0));
        assert_eq!(add_months((2026, 1, 15, 0, 0, 0.0), -2), (2025, 11, 15, 0, 0, 0.0));
    }

    /// `--at 7:75` used to mean 8:15 and `--at 25:00` the next day.
    #[test]
    fn impossible_clock_times_are_no_moment() {
        let at = |s: &str| moment(s, 0.0, 0.0, DVec3::X, DVec3::X);
        assert_eq!(at("7:45"), Some(7.75 * 3600.0));
        for bad in ["25:00", "7:75", "-1:30", "7:-5", "nan:00", "7:"] {
            assert_eq!(at(bad), None, "{bad}");
        }
    }

    #[test]
    fn mountain_time_dst() {
        // 2026-03-08 is the second Sunday of March; 2026-11-01 the first Sunday of November
        assert_eq!(mountain_time(to_seconds((2026, 3, 8, 8, 59, 0.0))).1, "MST");
        assert_eq!(mountain_time(to_seconds((2026, 3, 8, 9, 0, 0.0))).1, "MDT");
        assert_eq!(mountain_time(to_seconds((2026, 11, 1, 7, 59, 0.0))).1, "MDT");
        assert_eq!(mountain_time(to_seconds((2026, 11, 1, 8, 0, 0.0))).1, "MST");
        assert_eq!(mountain_time(to_seconds((2012, 6, 25, 21, 0, 0.0))).0.3, 15);
    }

    #[test]
    fn salt_lake_sunset_2012_06_25() {
        // Owner pose. Sunset on 2012-06-25 in Salt Lake City was 21:03 MDT (03:03 UTC
        // 06-26; NOAA solar calculator, sea-level horizon). Moments within 2 minutes.
        let (lat, lon) = (40.701214f64.to_radians(), -111.858794f64);
        let up = DVec3::new(lat.cos() * lon.to_radians().cos(), lat.cos() * lon.to_radians().sin(), lat.sin());
        let p = up * 6_369_000.0;
        let t = to_seconds((2012, 6, 25, 21, 0, 0.0));
        let s = moment("sunset", t, lon, p, up).unwrap();
        let want = to_seconds((2012, 6, 26, 3, 3, 0.0));
        assert!((s - want).abs() < 120.0, "sunset {:?}", from_seconds(s));
        let n = moment("noon", t, lon, p, up).unwrap();
        assert!((n - to_seconds((2012, 6, 25, 19, 29, 0.0))).abs() < 180.0, "noon {:?}", from_seconds(n));
        assert!(moment("civil", t, lon, p, up).unwrap() > s);
    }
}
