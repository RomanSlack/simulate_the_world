//! The shore seen from afar (raster) and from near (level of the month) must be the same shore.

use stw_water_lakes::raster_month;

/// Great Salt Lake, m above the yearly mean (region.json of `water-build`).
const GSL: [f64; 12] = [-0.0579, 0.0457, 0.1494, 0.2134, 0.2682, 0.2530, 0.1219, -0.0579, -0.1676, -0.2591, -0.2621, -0.2225];

#[test]
fn far_shore_stands_at_the_level_of_the_month() {
    for month in 1..=12u32 {
        let m = raster_month(month, &[1, 6, 10], &GSL).unwrap();
        let off = GSL[m as usize - 1] - GSL[month as usize - 1];
        assert!(off.abs() < 0.14, "month {month} draws raster {m}, {off:+.2} m off its level");
    }
    assert_eq!(raster_month(8, &[], &GSL), None);
}
