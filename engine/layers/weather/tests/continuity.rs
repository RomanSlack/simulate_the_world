//! The local weather is a function of the clock alone, so it must not jump.

#[test]
fn nothing_jumps_from_one_second_to_the_next() {
    // Two years at the Wasatch front, hourly, plus both sides of every local midnight.
    let mut worst = (0f32, 0f64, "");
    for d in 0..730 {
        for s in 0..24 {
            let t = 1_340_582_400. + f64::from(d) * 86_400. + f64::from(s) * 3600. + 111.86 * 240.;
            let q = |t| stw_weather::day::at(t, 40.7, -111.86, 5., "auto");
            let (a, b) = (q(t - 0.5), q(t + 0.5));
            for (n, x) in [("fog", a.fog - b.fog), ("haze", a.haze - b.haze), ("mist", a.mist - b.mist), ("wet", a.wet - b.wet)] {
                if x.abs() > worst.0 { worst = (x.abs(), t, n); }
            }
        }
    }
    assert!(worst.0 < 0.01, "{} jumps by {} within one second at unix {}", worst.2, worst.0, worst.1);
}

#[test]
fn the_season_does_not_jump_at_the_equator() {
    let january = 1_358_208_000.;
    for lat in [0.01, 5., 15.] {
        assert_eq!(stw_weather::day::snow_share(january, lat, 0.), 0., "January snow at sea level, latitude {lat}");
    }
    let mut worst = 0f32;
    for h in 0..48 {
        let t = january + f64::from(h) * 3600.;
        let (n, s) = (stw_weather::day::at(t, 0.001, 0., 5., "auto"), stw_weather::day::at(t, -0.001, 0., 5., "auto"));
        worst = worst.max((n.haze - s.haze).abs()).max((n.fog - s.fog).abs()).max((n.mist - s.mist).abs());
    }
    assert!(worst < 0.01, "haze, fog or mist change by {worst} across the equator");
}
