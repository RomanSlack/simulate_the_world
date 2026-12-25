//! Wildfire smoke carried in from far fires, as a state of the air by date (ADR 0304
//! Proposed). Optics and days are measured: AERONET NEON_ONAQ, `smoke_table.rs`.

use crate::params::ExtraAerosol;
use crate::smoke_table::{ANGSTROM, DAYS, PHASE, SSA};

/// Depth of the smoke layer above the ground, m. The ratio of optical depth to the airport's
/// visibility gives 2.4 to 2.8 km on days between 0.5 and 0.9 (docs/research/air/air-smoke.md).
pub const LAYER_TOP_M: f32 = 2_800.0;
/// Steps of the optical depth. The lookup tables rebuild once per step, not every frame.
const STEP: f64 = 0.002;
/// Years whose smoke season the station recorded.
const MEASURED: [i32; 10] = [2015, 2016, 2017, 2019, 2020, 2021, 2022, 2023, 2024, 2025];

/// Smoke of a given optical depth at 550 nm.
pub fn smoke(aod550: f32) -> ExtraAerosol {
    ExtraAerosol { aod550, angstrom: ANGSTROM, ssa: SSA, phase: &PHASE, base_m: 0.0, top_m: LAYER_TOP_M }
}

// First day of a year, days since 1970-01-01.
fn new_year(year: i32) -> i32 {
    let y = year - 1;
    365 * (year - 1970) + (y / 4 - y / 100 + y / 400) - 477
}

fn hash(n: i32) -> u32 {
    let mut n = (n as u32).wrapping_mul(0x9e37_79b9) ^ 0x51ed_270b;
    n = (n ^ (n >> 16)).wrapping_mul(0x7feb_352d);
    n = (n ^ (n >> 15)).wrapping_mul(0x846c_a68b);
    n ^ (n >> 16)
}

/// Smoke optical depth at noon of a day, x 1000. A year without measurements repeats the
/// season of a measured one, moved by up to a week, so seasons keep their real spread:
/// from 1 smoky day to 46.
fn noon(day: i32) -> u16 {
    let mut year = 1970 + (f64::from(day) / 365.2425).floor() as i32;
    year += i32::from(day >= new_year(year + 1)) - i32::from(day < new_year(year));
    let day = if MEASURED.contains(&year) {
        day
    } else {
        let h = hash(year);
        new_year(MEASURED[h as usize % MEASURED.len()]) + (day - new_year(year)) + ((h >> 8) % 15) as i32 - 7
    };
    DAYS.binary_search_by_key(&day, |d| d.0).map_or(0, |i| DAYS[i].1)
}

/// Smoke optical depth at 550 nm over northern Utah: linear between local noons.
pub fn aod550(unix_s: f64) -> f64 {
    // Noon at 112 W is 19:28 UTC.
    let x = unix_s / 86_400.0 - 19.47 / 24.0;
    let (day, f) = (x.floor() as i32, x - x.floor());
    (f64::from(noon(day)) * (1.0 - f) + f64::from(noon(day + 1)) * f) * 1e-3
}

/// The smoke at an instant and place, `None` in clear air. The model's air is one sphere
/// around the camera, so smoke that covers the Interior West alone has to end with the
/// distance from it and with height: full within 700 km and below 20 km, gone at 1,500 km
/// and 200 km.
pub fn at(unix_s: f64, lat_deg: f64, lon_deg: f64, height_m: f64) -> Option<ExtraAerosol> {
    let aod = aod550(unix_s);
    if aod <= 0.0 {
        return None;
    }
    let (a, b) = (lat_deg.to_radians(), 40.2_f64.to_radians());
    let c = a.sin() * b.sin() + a.cos() * b.cos() * (lon_deg + 112.0).to_radians().cos();
    let km = 6371.0 * c.clamp(-1.0, 1.0).acos();
    let fade = |x: f64, full: f64, gone: f64| {
        let t = ((gone - x) / (gone - full)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let aod = (aod * fade(km, 700.0, 1500.0) * fade(height_m, 2e4, 2e5) / STEP).round() * STEP;
    (aod > 0.0).then(|| smoke(aod as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(y: i32, day_of_year: i32, hour: f64) -> f64 {
        (f64::from(new_year(y) + day_of_year - 1) + hour / 24.0) * 86_400.0
    }

    #[test]
    fn measured_days_and_seasons() {
        assert_eq!((new_year(1970), new_year(2000), new_year(2021)), (0, 10_957, 18_628));
        // 9 August 2021, the smokiest August day of the record.
        let a = aod550(utc(2021, 221, 19.47));
        assert!((a - 1.075).abs() < 0.001, "{a}");
        let count = |y: i32| (152..305).filter(|d| noon(new_year(y) + d - 1) > 0).count();
        assert!(count(2021) > 45 && count(2019) < 4);
        // Years the station did not see keep the spread of those it did.
        let n: Vec<usize> = (1990..2015).chain(2026..2060).map(count).collect();
        let mean = n.iter().sum::<usize>() as f64 / n.len() as f64;
        assert!((9.0..22.0).contains(&mean), "{mean}");
        assert!(n.iter().any(|&c| c < 4) && n.iter().any(|&c| c > 40));
    }

    #[test]
    fn default_review_dates_are_clear() {
        // (year, day of year) of the dates the review scripts use.
        for (y, d) in [(2012, 177), (2012, 178), (2012, 131), (2012, 136), (2012, 201), (2008, 164), (2013, 32), (2013, 33),
            (2015, 186), (2016, 172), (2016, 188), (2017, 210), (2023, 202), (2023, 203), (2026, 172), (2026, 274),
            (2026, 275), (2026, 341), (2026, 344), (2026, 345), (2026, 346)]
        {
            for h in 0..24 {
                assert_eq!(at(utc(y, d, f64::from(h)), 40.66, -111.79, 1500.0), None, "{y} {d} {h}");
            }
        }
    }

    #[test]
    fn no_step_in_time_or_place() {
        let v = |a: Option<ExtraAerosol>| a.map_or(0.0, |e| e.aod550);
        let t0 = utc(2021, 217, 0.0);
        for i in 0..2000 {
            let t = t0 + f64::from(i) * 300.0;
            assert!((v(at(t + 300.0, 40.7, -111.8, 1500.0)) - v(at(t, 40.7, -111.8, 1500.0))).abs() < 0.0051);
        }
        let noon = utc(2021, 220, 19.47);
        for i in 0..2000 {
            let x = f64::from(i);
            assert!((v(at(noon, 40.7, -111.8 + x * 0.02, 0.0)) - v(at(noon, 40.7, -111.8 + (x + 1.0) * 0.02, 0.0))).abs() < 0.01);
        }
        assert_eq!(at(noon, 40.7, -111.8, 4e5), None);
        assert_eq!(at(noon, 46.5, 8.0, 1500.0), None);
    }
}
