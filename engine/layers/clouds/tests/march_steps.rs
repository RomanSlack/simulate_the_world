//! Ports of three rules of `march_seg` and `cl_light` (shaders/march.slang), which have no CPU
//! twin (audit-cloudcode). Each port quotes its shader line, so a change there fails here.

const MARCH: &str = include_str!("../shaders/march.slang");

fn quotes(line: &str) {
    assert!(MARCH.contains(line), "march.slang no longer says: {line}");
}

/// Step boundaries of a ray over [ta, ta + len] that falls `fall` metres.
fn grid(ta: f64, len: f64, fall: f64, pa: f64, nmax: f64) -> Vec<f64> {
    quotes("clamp(max(len / max(max(ta, 1.0) * pa, 1.0), fall / CL_STEP_FALL), 4.0, nmax)");
    quotes("CL_STEP_FALL = 600.0");
    let steps = (len / (ta.max(1.0) * pa).max(1.0)).max(fall / 600.0).clamp(4.0, nmax);
    let base = ta.max(50.0);
    let k = (1.0 + len / base).ln();
    let at = |x: f64| if k < 1e-3 { ta + len * x } else { ta + len * ((k * x).exp() - 1.0) / (len / base) };
    (0..=steps.ceil() as usize).map(|i| at((i as f64 / steps).min(1.0))).collect()
}

/// March pixel angle at 1080p with a 60 degree lens.
fn pixel() -> f64 {
    2.0 * 30f64.to_radians().tan() / 540.0
}

#[test]
fn thick_low_deck_is_opaque_from_every_height() {
    // Straight down on a deck from 1,500 to 2,300 m, optical depth 20, mean over the jitter
    // (which the history averages). The shell is 20 km deep.
    for km in [400.0, 1000.0, 2000.0, 3000.0, 10_000.0] {
        let h = km * 1e3;
        let g = grid(h - 20_000.0, 20_000.0, 20_000.0, pixel(), 24.0);
        let mut opacity = 0.0;
        for j in 0..200 {
            let j = (j as f64 + 0.5) / 200.0;
            let tau: f64 = g.windows(2).filter(|w| (1500.0..2300.0).contains(&(h - w[0] - (w[1] - w[0]) * j))).map(|w| (w[1] - w[0]) * 20.0 / 800.0).sum();
            opacity += (1.0 - (-tau).exp()) / 200.0;
        }
        assert!(opacity > 0.9, "from {km} km: opacity {opacity:.2}, {} steps", g.len() - 1);
    }
}

#[test]
fn far_steps_read_their_own_weather_column() {
    // 24 far steps over 200 km, column nodes 28 km apart. How far the column in use lies
    // behind the sample.
    quotes("abs(t - c_at) > max(dt > cf.light.w ? 0.0 : cf.light.w, cf.light2.w * t)");
    let refetch = 2000.0;
    let g = grid(5000.0, 195_000.0, 0.0, pixel(), 24.0);
    let mut c_at = g[0];
    let mut worst = 0.0f64;
    for w in g.windows(2) {
        let dt = w[1] - w[0];
        let t = w[0] + 0.5 * dt;
        if t - c_at > if dt > refetch { 0.0 } else { refetch } {
            c_at = t;
        }
        worst = worst.max(t - c_at);
    }
    assert!(worst <= refetch, "a sample used the column {worst:.0} m in front of it");
}

/// Column height profile (`cl_profile`).
fn profile(x: f64) -> f64 {
    let s = |a: f64, b: f64| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    s(0.0, 0.1) * (1.0 - s(0.5, 1.0))
}

/// Opacity of a coarse column of cover `cover` and optical depth `tau`: one run of samples.
fn run_opacity(cover: f64, tau: f64) -> f64 {
    const N: usize = 400;
    quotes("float spread = pow(rT, rp / pe);");
    quotes("float tr = exp(-lsig * llen / rp);");
    let sf = tau / 0.7;
    let (mut rt, mut rp) = (1.0f64, 0.0f64);
    for i in 0..N {
        let lsig = sf * cover * profile((i as f64 + 0.5) / N as f64);
        if lsig <= 0.0 {
            continue;
        }
        let pe = (lsig / sf).clamp(0.02, 1.0);
        if pe > rp {
            rt = rt.powf(rp / pe);
            rp = pe;
        }
        rt *= (-lsig / rp / N as f64).exp();
    }
    rp * (1.0 - rt)
}

#[test]
fn coarse_thin_cloud_keeps_its_optical_depth() {
    // Truth: the clouds the near field draws. Nested columns, the one of rank v (0 core, 1 rim)
    // is cloudy where the profile exceeds v.
    for tau in [0.1, 0.3, 1.0, 3.0] {
        let truth: f64 = (0..200)
            .map(|v| {
                let v = (v as f64 + 0.5) / 200.0;
                let m = (0..400).filter(|i| profile((*i as f64 + 0.5) / 400.0) > v).count() as f64 / 400.0;
                0.4 * (1.0 - (-tau * m / 0.7).exp()) / 200.0
            })
            .sum();
        let o = run_opacity(0.4, tau);
        assert!((o / truth - 1.0).abs() < 0.08, "tau {tau}: opacity {o:.3}, resolved clouds {truth:.3}");
    }
}

#[test]
fn sun_path_of_a_coarse_sample_counts_its_cover_once() {
    // An even medium, a tenth of it cloud, looking into the sun: the path in cloud is the
    // in-cloud extinction times the distance.
    let (mean, share, ds) = (1e-4, 0.1, 1000.0);
    let (sig, tsc) = (mean / share, 1.0 / share);
    let forward = 0.25;
    quotes("lerp(extinction, sig / tsc, lerp(.25 * lc.forwardWeight, 1.0, ice))");
    let extinction = mean + (sig / tsc - mean) * forward;
    let tau: f64 = extinction * ds * tsc;
    assert!((tau / (sig * ds) - 1.0).abs() < 1e-9, "sun path {tau:.2}, expected {:.2}", sig * ds);
}
