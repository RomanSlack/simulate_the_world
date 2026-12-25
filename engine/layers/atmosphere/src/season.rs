//! Clear-day aerosol by season: the column the Valley View profile uses on a world date.
//!
//! Lower quartile by calendar month of AERONET NEON_ONAQ (40.18 N 112.45 W, 1,656 m), level
//! 2.0 daily means 2015 to 2026, 2,653 days (`tools/reference/season_air.py`), the quantile
//! ADR 0021 took for its clean summer. May to July measure 0.048, 0.048 and 0.049 and stand at
//! ADR 0021's 0.050; the other months are scaled by the same 0.050 / 0.048. Clear days at a
//! remote site: valley inversions, dust fronts and smoke plumes come on top (`weather`).
//! Ozone needs no such table here: the preset's 336 DU is Boulder's median for late April.

use crate::params::CLEAN_SUMMER_AOD550;

/// AOD at 550 nm in the middle of each month, January first.
const AOD550: [f32; 12] =
    [0.024, 0.025, 0.034, 0.045, CLEAN_SUMMER_AOD550, CLEAN_SUMMER_AOD550, CLEAN_SUMMER_AOD550, 0.061, 0.044, 0.024, 0.021, 0.022];

/// Aerosol optical depth at 550 nm of a clear day on `day_of_year` (1 to 366), linear between
/// mid-months, in steps of 0.001 so that a running clock rarely rebuilds the LUTs.
pub fn clear_day_aod550(day_of_year: u32) -> f32 {
    let m = (day_of_year as f32 / 30.5 - 0.5).rem_euclid(12.0);
    let (i, f) = (m as usize % 12, m.fract());
    let a = AOD550[i] + (AOD550[(i + 1) % 12] - AOD550[i]) * f;
    (a * 1e3).round() * 1e-3
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_summer_is_unchanged_and_winter_is_half() {
        // The review dates of June 2008, 2012 and early July 2015 keep ADR 0021's air.
        for day in [140, 164, 177, 178, 186] {
            assert_eq!(clear_day_aod550(day), CLEAN_SUMMER_AOD550, "day {day}");
        }
        assert!((0.046..=0.050).contains(&clear_day_aod550(121)), "1 May is summer's air");
        for day in [15, 45, 290, 320, 350] {
            assert!((0.020..=0.027).contains(&clear_day_aod550(day)), "day {day}: {}", clear_day_aod550(day));
        }
    }

    #[test]
    fn no_day_jumps_not_even_new_year() {
        for d in 1..=366 {
            let next = if d == 366 { 1 } else { d + 1 };
            assert!((clear_day_aod550(d) - clear_day_aod550(next)).abs() < 0.0021, "day {d}");
        }
    }
}
