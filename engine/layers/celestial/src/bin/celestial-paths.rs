//! Writes Sun and Moon azimuth/elevation over Twin Peaks (40.659 N,
//! 111.660 W, 3,456 m) every 2 minutes for one local day (MST, UTC-7) on the
//! December solstice, March equinox and June solstice, as CSV on stdout.
//! Plotted by `tools/plot_paths.py`.
//!
//! Usage: cargo run --release -p stw-celestial --bin celestial-paths > out/celestial/paths.csv

use stw_celestial::time::{julian_day, tai_minus_utc};
use stw_celestial::{EarthOrientation, SkyState, Tt, az_el};
use stw_planet_shape::geodetic_to_ecef;

fn main() {
    let (lat, lon) = (40.659f64.to_radians(), (-111.660f64).to_radians());
    let obs = geodetic_to_ecef(lat, lon, 3_456.0);
    // (label, UTC date of local midnight + 7 h, measured UT1-UTC from IERS finals2000A)
    let days = [
        ("2025-12-21", (2025, 12, 21), 0.076_785),
        ("2026-03-20", (2026, 3, 20), 0.057_511),
        ("2026-06-21", (2026, 6, 21), 0.011_656),
    ];
    println!(
        "day,local_hour,sun_az_deg,sun_el_deg,moon_az_deg,moon_el_deg,moon_illum,sun_diam_arcmin,moon_diam_arcmin"
    );
    for (label, (y, m, d), dut1) in days {
        let jd0 = julian_day(y, m, d) + 7.0 / 24.0;
        for step in 0..=720 {
            let jd_utc = jd0 + step as f64 * 2.0 / 1440.0;
            let t = Tt::from_jd_utc(jd_utc);
            let s = SkyState::compute(
                t,
                EarthOrientation::from_utc_offsets(tai_minus_utc(jd_utc), dut1),
            )
            .unwrap_or_else(|e| {
                eprintln!("{e}");
                std::process::exit(1)
            });
            let (saz, sel) = az_el(lat, lon, obs, s.sun.pos_ecef);
            let (maz, mel) = az_el(lat, lon, obs, s.moon.pos_ecef);
            println!(
                "{label},{:.4},{:.7},{:.7},{:.7},{:.7},{:.4},{:.3},{:.3}",
                step as f64 * 2.0 / 60.0,
                saz.to_degrees(),
                sel.to_degrees(),
                maz.to_degrees(),
                mel.to_degrees(),
                s.moon_phase(obs).1,
                2.0 * s.sun_angular_radius(obs).to_degrees() * 60.0,
                2.0 * s.moon_angular_radius(obs).to_degrees() * 60.0,
            );
        }
    }
}
