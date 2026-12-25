//! Time input for the ephemeris.
//!
//! [`Tt`] has the representation of `core-coords`' `SimTime` (i64 microseconds
//! since J2000.0 TT, `core-coords-0006`) and converts both ways losslessly
//! (`From`); [`crate::SkyState::compute`] takes either (celestial-0007). `Tt`
//! stays as the home of the UTC and Julian-date constructors, which belong to
//! this layer (core-coords owns TT only).
//!
//! Earth rotation needs UT1, which is not a function of TT: the difference
//! `delta_t = TT - UT1` is measured (IERS) and is an input here
//! ([`EarthOrientation`]).

/// Julian date of J2000.0 (2000-01-01 12:00 TT).
pub const JD_J2000: f64 = 2_451_545.0;
const US_PER_DAY: f64 = 86_400.0e6;
const DAYS_PER_CENTURY: f64 = 36_525.0;

/// Terrestrial Time as integer microseconds since J2000.0 TT.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Tt(pub i64);

impl From<stw_core_coords::SimTime> for Tt {
    fn from(t: stw_core_coords::SimTime) -> Self {
        Tt(t.0)
    }
}

impl From<Tt> for stw_core_coords::SimTime {
    fn from(t: Tt) -> Self {
        stw_core_coords::SimTime(t.0)
    }
}

impl Tt {
    /// From a Julian date in TT. Rounds to the nearest microsecond.
    pub fn from_jd_tt(jd: f64) -> Self {
        Tt(((jd - JD_J2000) * US_PER_DAY).round() as i64)
    }

    /// From a UTC calendar instant (Gregorian), using the leap-second table.
    /// Valid from 1972-01-01; earlier dates use TAI-UTC = 10 s, which is wrong
    /// by up to a few seconds (use [`Tt::from_jd_tt`] with a measured delta T).
    pub fn from_utc(year: i32, month: u32, day: u32, hour: u32, min: u32, sec: f64) -> Self {
        let jd_utc = julian_day(year, month, day)
            + (hour as f64 * 3600.0 + min as f64 * 60.0 + sec) / 86_400.0;
        Self::from_jd_utc(jd_utc)
    }

    /// From a Julian date on the UTC scale (leap-second table applied).
    pub fn from_jd_utc(jd_utc: f64) -> Self {
        let tt_minus_utc = 32.184 + tai_minus_utc(jd_utc);
        Tt(((jd_utc - JD_J2000) * US_PER_DAY + tt_minus_utc * 1e6).round() as i64)
    }

    /// Julian date in TT (f64: about 40 us resolution in the present era).
    pub fn jd_tt(self) -> f64 {
        JD_J2000 + self.0 as f64 / US_PER_DAY
    }

    /// Julian centuries of TT since J2000.0, computed from the integer ticks
    /// directly (no loss from adding the large Julian date offset).
    pub fn centuries(self) -> f64 {
        self.0 as f64 / (US_PER_DAY * DAYS_PER_CENTURY)
    }

    /// Days of UT1 since J2000.0 (JD_UT1 - 2451545.0) for the given orientation.
    pub fn ut1_days(self, eo: EarthOrientation) -> f64 {
        (self.0 as f64 - eo.delta_t_s * 1e6) / US_PER_DAY
    }
}

/// Earth orientation input: `delta_t_s = TT - UT1` in seconds.
///
/// One second of error rotates the sky by 15 arcsec in hour angle. Polar
/// motion (under 0.5 arcsec in the present era) is ignored.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EarthOrientation {
    pub delta_t_s: f64,
}

impl EarthOrientation {
    /// From TAI-UTC (leap seconds) and the measured UT1-UTC (IERS Bulletin A,
    /// |UT1-UTC| < 0.9 s).
    pub fn from_utc_offsets(tai_minus_utc: f64, ut1_minus_utc: f64) -> Self {
        EarthOrientation {
            delta_t_s: 32.184 + tai_minus_utc - ut1_minus_utc,
        }
    }

    /// Default for an instant: leap-second table with UT1 = UTC. Error at most
    /// 0.9 s (13.5 arcsec in hour angle) from 1972 on; for arcsecond work pass
    /// the measured UT1-UTC to [`EarthOrientation::from_utc_offsets`].
    pub fn assume_ut1_eq_utc(t: Tt) -> Self {
        // The table is by UTC and TT runs 42 to 69 s ahead of it: looked up at TT, a leap
        // second would come that much early and turn the sky back 15 arcsec. Integer ticks,
        // so that 0h UTC of the day a leap second takes effect is exact.
        let tt_minus_utc_us = ((32.184 + tai_minus_utc(t.jd_tt())) * 1e6).round() as i64;
        Self::from_utc_offsets(tai_minus_utc(Tt(t.0 - tt_minus_utc_us).jd_tt()), 0.0)
    }
}

/// Julian day number at 0h of a Gregorian calendar date (Meeus 1998, ch. 7).
pub fn julian_day(year: i32, month: u32, day: u32) -> f64 {
    let (y, m) = if month <= 2 {
        (year - 1, month + 12)
    } else {
        (year, month)
    };
    let a = (y as f64 / 100.0).floor();
    let b = 2.0 - a + (a / 4.0).floor();
    (365.25 * (y as f64 + 4716.0)).floor() + (30.6001 * (m as f64 + 1.0)).floor() + day as f64 + b
        - 1524.5
}

/// TAI-UTC in seconds at a UTC Julian date (IERS Bulletin C; 37 s since
/// 2017-01-01, no leap second announced through Bulletin C 72). Before 1972
/// returns 10 (the 1972 value; UTC used rubber seconds before that).
pub fn tai_minus_utc(jd_utc: f64) -> f64 {
    // (Julian date at 0h UTC when the value takes effect, TAI-UTC)
    const LEAPS: [(f64, f64); 28] = [
        (2_441_317.5, 10.0), // 1972-01-01
        (2_441_499.5, 11.0), // 1972-07-01
        (2_441_683.5, 12.0), // 1973-01-01
        (2_442_048.5, 13.0), // 1974-01-01
        (2_442_413.5, 14.0), // 1975-01-01
        (2_442_778.5, 15.0), // 1976-01-01
        (2_443_144.5, 16.0), // 1977-01-01
        (2_443_509.5, 17.0), // 1978-01-01
        (2_443_874.5, 18.0), // 1979-01-01
        (2_444_239.5, 19.0), // 1980-01-01
        (2_444_786.5, 20.0), // 1981-07-01
        (2_445_151.5, 21.0), // 1982-07-01
        (2_445_516.5, 22.0), // 1983-07-01
        (2_446_247.5, 23.0), // 1985-07-01
        (2_447_161.5, 24.0), // 1988-01-01
        (2_447_892.5, 25.0), // 1990-01-01
        (2_448_257.5, 26.0), // 1991-01-01
        (2_448_804.5, 27.0), // 1992-07-01
        (2_449_169.5, 28.0), // 1993-07-01
        (2_449_534.5, 29.0), // 1994-07-01
        (2_450_083.5, 30.0), // 1996-01-01
        (2_450_630.5, 31.0), // 1997-07-01
        (2_451_179.5, 32.0), // 1999-01-01
        (2_453_736.5, 33.0), // 2006-01-01
        (2_454_832.5, 34.0), // 2009-01-01
        (2_456_109.5, 35.0), // 2012-07-01
        (2_457_204.5, 36.0), // 2015-07-01
        (2_457_754.5, 37.0), // 2017-01-01
    ];
    LEAPS
        .iter()
        .rev()
        .find(|(jd, _)| jd_utc >= *jd)
        .map_or(10.0, |(_, v)| *v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn julian_day_known_dates() {
        assert_eq!(julian_day(2000, 1, 1), 2_451_544.5);
        assert_eq!(julian_day(1957, 10, 4), 2_436_115.5); // Meeus example 7.a
        assert_eq!(julian_day(2017, 1, 1), 2_457_754.5);
        assert_eq!(julian_day(1972, 1, 1), 2_441_317.5);
    }

    #[test]
    fn utc_to_tt_offset_2026() {
        // Horizons reports TDB-UT = 69.184 s in June 2026.
        let t = Tt::from_utc(2026, 6, 21, 0, 0, 0.0);
        let jd_utc = julian_day(2026, 6, 21);
        let offset_s = (t.jd_tt() - jd_utc) * 86_400.0;
        assert!((offset_s - 69.184).abs() < 1e-3, "{offset_s}");
    }

    #[test]
    fn j2000_is_zero() {
        assert_eq!(Tt::from_jd_tt(JD_J2000), Tt(0));
        assert_eq!(Tt(0).centuries(), 0.0);
    }
}
