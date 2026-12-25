//! The local weather is a function of the clock alone, so it must not jump.

#[test]
fn nothing_jumps_from_one_second_to_the_next() {
    // Ten years at the Wasatch front, on both sides of every full local hour.
    let mut worst = (0f32, 0f64, "");
    for d in 0..3650 {
        for s in 0..24 {
            let t = 1_340_582_400. + f64::from(d) * 86_400. + f64::from(s) * 3600. + 111.86 * 240.;
            let q = |t| stw_weather::day::at(t, 40.7, -111.86, 5., "auto");
            let (a, b) = (q(t - 0.5), q(t + 0.5));
            for (n, x) in [("fog", a.fog - b.fog), ("haze", a.haze - b.haze), ("mist", a.mist - b.mist), ("wet", a.wet - b.wet), ("pool", a.pool.on - b.pool.on),
                ("top", if a.pool.on.min(b.pool.on) > 0. { (a.pool.top_m - b.pool.top_m) / 100. } else { 0. }), ("cloud", (a.pool.cloud - b.pool.cloud) * 100.)] {
                if x.abs() > worst.0 { worst = (x.abs(), t, n); }
            }
        }
    }
    assert!(worst.0 < 0.01, "{} jumps by {} within one second at unix {}", worst.2, worst.0, worst.1);
}
