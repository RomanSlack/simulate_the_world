//! The promises of ADR 0021, 0022, 0040 and 0064 and the laws under them, on the CPU model
//! (hold-sky; the table of promises is in docs/research/light/hold-sky.md):
//!
//! cargo test -p stw-atmosphere --test laws -- --nocapture
//!
//! Laws, not looks: nothing here says how bright a sky should be, only what no sky may do.

use glam::DVec3;
use std::f64::consts::PI;
use std::sync::OnceLock;
use stw_atmosphere::lut_pass::{MULTISCATTER_DIRS, MULTISCATTER_SIZE, MULTISCATTER_STEPS, shared_state};
use stw_atmosphere::model::{Luts, Model, Rgb, aerial_perspective, build_multiscatter_lut, build_transmittance_lut, dot, refraction_deg, sky_radiance};
use stw_atmosphere::params::{CLEAN_SUMMER_AOD550, SCATTERING_BAND_KURUCZ_REC709, SCATTERING_BAND_NONE};
use stw_atmosphere::sky_pass::{SKY_VIEW_STEPS, SkyFrameGpu, SkyFrameInput, shared_sky_state};
use stw_atmosphere::sun_band_table::{BAND_NM, BAND_RAY, BAND_W};
use stw_atmosphere::{AtmosphereGpu, AtmosphereParams, WAVELENGTHS_NM, sun_band_transmittance, sun_by_height, sun_irradiance_at, transmittance};
use stw_celestial::{EarthOrientation, SkyState, Tt, az_el, refraction};
use stw_planet_shape::geodetic_to_ecef;

const UP: [f64; 3] = [0.0, 0.0, 1.0];
const TOA: [f32; 3] = [190.0, 196.0, 205.0];

fn dir(el_deg: f64, az_deg: f64) -> [f64; 3] {
    let ((s, c), (sa, ca)) = (el_deg.to_radians().sin_cos(), az_deg.to_radians().sin_cos());
    [c * ca, c * sa, s]
}

fn along(o: [f64; 3], v: [f64; 3], t: f64) -> [f64; 3] {
    [o[0] + v[0] * t, o[1] + v[1] * t, o[2] + v[2] * t]
}

fn lum(c: Rgb) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

fn luts(p: &AtmosphereParams) -> Luts {
    let t = build_transmittance_lut(p, 256, 64, 200);
    let [w, h] = MULTISCATTER_SIZE.map(|x| x as usize);
    let (ms, ms_a) = build_multiscatter_lut(p, &t, w, h, MULTISCATTER_DIRS as usize, MULTISCATTER_STEPS as usize);
    Luts { transmittance: t, multiscatter: ms, multiscatter_albedo: ms_a }
}

/// The Valley View sky with the engine's shipping multiple-scattering table, built once.
fn valley() -> &'static (AtmosphereParams, Model, Luts) {
    static S: OnceLock<(AtmosphereParams, Model, Luts)> = OnceLock::new();
    S.get_or_init(|| {
        let p = AtmosphereParams::natural_present_slc_clean_summer();
        let mut m = Model::new(&p);
        m.albedo = [0.15; 3];
        (p, m, luts(&p))
    })
}

/// Transmittance of the parts of a path multiplies to that of the whole.
#[test]
fn transmittance_of_a_path_is_the_product_of_its_parts() {
    let (_, m, l) = valley();
    let mut worst = [0.0f64; 2];
    for h in [1.0, 700.0, 3_000.0, 12_000.0, 60_000.0] {
        let r = m.bottom + h;
        for mu in [-1.0, -0.3, -0.06, 0.0, 0.02, 0.3, 1.0] {
            let ground = m.distance_to_ground(r, mu);
            let d = ground.unwrap_or_else(|| m.distance_to_top(r, mu));
            let whole = m.optical_depth(r, mu, d, 8_000);
            for f in [0.1, 0.5, 0.9] {
                let a = d * f;
                let rq = (r * r + a * a + 2.0 * r * mu * a).sqrt();
                let muq = (r * mu + a) / rq;
                let (first, rest) = (m.optical_depth(r, mu, a, 8_000), m.optical_depth(rq, muq, d - a, 8_000));
                for c in 0..3 {
                    let e = ((-whole[c]).exp() - (-(first[c] + rest[c])).exp()).abs();
                    worst[0] = worst[0].max(e);
                    // The table: what is left to the top, divided out (upward paths only).
                    if ground.is_none() && mu >= 0.0 {
                        let t = (-first[c]).exp() * l.transmittance(m, rq, muq)[c];
                        worst[1] = worst[1].max((t - l.transmittance(m, r, mu)[c]).abs());
                    }
                }
            }
        }
    }
    println!("largest |T - T1 T2|: integral {:.1e}, table {:.1e}", worst[0], worst[1]);
    assert!(worst[0] < 1e-5, "integral {}", worst[0]);
    assert!(worst[1] < 2e-3, "table {}", worst[1]);
}

/// Upward (`up`) or downward flux through a level surface at height `h`, per unit sun.
fn flux(m: &Model, l: &Luts, h: f64, sun: [f64; 3], up: bool) -> Rgb {
    let (nz, na) = (32, 24);
    let eye = [0.0, 0.0, m.bottom + h];
    let mut e = [0.0; 3];
    for i in 0..nz {
        // Even in sin^2 of the zenith angle: every cell carries the same projected solid angle.
        let s2 = (i as f64 + 0.5) / nz as f64;
        let (st, ct) = (s2.sqrt(), (1.0 - s2).sqrt() * if up { -1.0 } else { 1.0 });
        for j in 0..na {
            let (s, c) = (PI * (j as f64 + 0.5) / na as f64).sin_cos();
            let v = sky_radiance(m, l, eye, [st * c, st * s, ct], sun, 64);
            for k in 0..3 {
                e[k] += v[k] * PI / (nz * na) as f64;
            }
        }
    }
    e
}

/// Light is neither made nor lost by scattering. In air that only scatters, over black ground,
/// what goes back up and what comes down add to what the sun sent.
#[test]
fn air_that_only_scatters_returns_all_the_light() {
    let base = AtmosphereParams::natural_present_slc();
    let clear = AtmosphereParams { ozone_absorption: [0.0; 3], mie_extinction: [0.0; 3], mie_scattering: [0.0; 3], ..base };
    let hazy = AtmosphereParams { ozone_absorption: [0.0; 3], mie_extinction: base.mie_scattering, ..base };
    for (name, p, limit) in [("Rayleigh", clear, 0.02), ("with aerosol", hazy, 0.05)] {
        let l = luts(&p);
        let mut m = Model::new(&p);
        m.albedo = [0.0; 3];
        for el in [70.0, 40.0, 20.0] {
            let sun = dir(el, 0.0);
            // 40 km: 0.3% of the air is above, and the sphere has widened by only 1%.
            let (h, mu) = (40_000.0, sun[2]);
            let widen = ((m.bottom + h) / (m.bottom + 8_000.0)).powi(2);
            let (back, sky, beam) = (flux(&m, &l, h, sun, true), flux(&m, &l, 1.0, sun, false), m.transmittance_to_top(m.bottom + 1.0, mu, 2_000));
            let total = [0, 1, 2].map(|c| (back[c] * widen + sky[c]) / mu + beam[c]);
            println!("{name}, sun {el}: {total:.4?} of the light accounted for");
            for t in total {
                assert!((t - 1.0).abs() < limit, "{name}, sun {el}: {total:?}");
            }
        }
    }
}

/// With the real air and any ground, the light that stays (ground and air) and the light that
/// leaves cannot exceed what came in; and the ground cannot keep more than the sun sent.
#[test]
fn scattered_light_never_exceeds_what_the_sun_supplies() {
    let (_, m0, l) = valley();
    for albedo in [0.0, 0.15, 0.8] {
        let mut m = *m0;
        m.albedo = [albedo; 3];
        for el in [70.0, 30.0, 12.0] {
            let sun = dir(el, 0.0);
            let (h, mu) = (40_000.0, sun[2]);
            let (back, sky) = (flux(&m, l, h, sun, true), flux(&m, l, 1.0, sun, false));
            let beam = m.transmittance_to_top(m.bottom + 1.0, mu, 2_000);
            for c in 0..3 {
                let ground = (1.0 - albedo) * (sky[c] / mu + beam[c]);
                let total = ground + back[c] / mu;
                println!("albedo {albedo}, sun {el}, channel {c}: ground keeps {ground:.3}, space gets {:.3}", back[c] / mu);
                assert!(ground < 1.0 && total < 1.03, "albedo {albedo}, sun {el}, channel {c}: {ground} + {}", back[c] / mu);
            }
        }
    }
}

/// A black object moving away along a ray that ends in the sky takes the sky's colour: haze
/// only grows, never steps, and ends at the sky behind it.
#[test]
fn a_far_black_object_takes_the_colour_of_the_horizon_sky() {
    let (_, m, l) = valley();
    for (eye_h, view_el) in [(1.7, 0.05), (1.7, 1.0), (1_700.0, 0.0), (1_700.0, 1.0)] {
        let eye = [0.0, 0.0, m.bottom + eye_h];
        for (sun_el, az) in [(60.0, 90.0), (20.0, 30.0), (2.0, 170.0), (0.0, 90.0)] {
            let (v, sun) = (dir(view_el, az), dir(sun_el, 0.0));
            let end = m.distance_to_top(eye[2], v[2]);
            let sky = sky_radiance(m, l, eye, v, sun, 512);
            let n = 100;
            let mut last = 0.0;
            for i in 1..=n {
                let d = end * (i as f64 / n as f64).powi(2);
                let y = lum(aerial_perspective(m, l, eye, v, sun, d, 512).0);
                let step = (y - last) / lum(sky);
                assert!((0.0..0.06).contains(&step), "eye {eye_h} m, view {view_el}, sun {sun_el}: haze steps by {step:.4} of the sky at {:.1} km", d * 1e-3);
                last = y;
            }
            let far = aerial_perspective(m, l, eye, v, sun, end, 2_048).0;
            for c in 0..3 {
                assert!((far[c] / sky[c] - 1.0).abs() < 0.01, "eye {eye_h} m, view {view_el}, sun {sun_el}, channel {c}: {} of the sky", far[c] / sky[c]);
            }
        }
    }
}

/// Sun elevation at the Valley View stand every minute of an evening, from `from` deg to -18.
fn evening(y: i32, mo: u32, d: u32, from: f64) -> Vec<f64> {
    let (lat, lon) = (40.685f64.to_radians(), (-111.798f64).to_radians());
    let pos = geodetic_to_ecef(lat, lon, 1_500.0);
    let noon = Tt::from_utc(y, mo, d, 19, 27, 0.0).0;
    (0..720)
        .map(|i| {
            let t = Tt(noon + i * 60_000_000);
            az_el(lat, lon, pos, SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).unwrap().sun.pos_ecef).1.to_degrees()
        })
        .filter(|e| (-18.0..from).contains(e))
        .collect()
}

const VIEWS: [(&str, f64, f64); 5] = [("zenith", 90.0, 0.0), ("sunward 3 deg", 3.0, 0.0), ("sunward 25 deg", 25.0, 0.0), ("side 10 deg", 10.0, 90.0), ("opposite 5 deg", 5.0, 180.0)];

/// Through sunset and twilight no minute changes the sky by a jump: the light falls every
/// minute by less than a quarter, and the pace of the fall changes gently.
#[test]
fn the_sky_is_continuous_from_day_to_night() {
    let (_, m, l) = valley();
    let eye = [0.0, 0.0, m.bottom + 200.0];
    for (y, mo, d) in [(2026, 3, 20), (2026, 6, 21), (2026, 12, 21)] {
        let els = evening(y, mo, d, 6.0);
        assert!(els.len() > 90, "{} minutes of evening", els.len());
        for (name, ve, az) in VIEWS {
            let ln: Vec<f64> = els.iter().map(|e| lum(sky_radiance(m, l, eye, dir(ve, az), dir(*e, 0.0), 256)).ln()).collect();
            let rate: Vec<f64> = ln.windows(2).map(|w| w[1] - w[0]).collect();
            let (mut fast, mut kink) = ((0.0f64, 0.0), (0.0f64, 0.0));
            for i in 1..rate.len() {
                if rate[i].abs() > fast.0 {
                    fast = (rate[i].abs(), els[i]);
                }
                let k = (rate[i] - rate[i - 1]).abs();
                if k > kink.0 {
                    kink = (k, els[i]);
                }
            }
            println!("{y}-{mo:02} {name}: at most {:.1}% per minute (sun {:.1}), pace changes by {:.1}% (sun {:.1})", 100.0 * fast.0, fast.1, 100.0 * kink.0, kink.1);
            assert!(fast.0 < 0.25, "{name}: {:.3} in one minute at sun {:.2}", fast.0, fast.1);
            assert!(kink.0 < 0.06, "{name}: the pace jumps by {:.3} at sun {:.2}", kink.0, kink.1);
        }
    }
}

/// The same with the sky-view table's own number of samples along a ray: what is drawn.
#[test]
fn the_drawn_sky_has_no_step_in_twilight() {
    let (_, m, l) = valley();
    let eye = [0.0, 0.0, m.bottom + 200.0];
    for (name, ve, az) in VIEWS {
        let mut worst = (0.0f64, 0.0);
        for i in 0..240 {
            let el = 3.0 - 0.05 * i as f64;
            let q = |e: f64| lum(sky_radiance(m, l, eye, dir(ve, az), dir(e, 0.0), SKY_VIEW_STEPS as usize)) / lum(sky_radiance(m, l, eye, dir(ve, az), dir(e, 0.0), 1_024));
            let e = (q(el) / q(el - 0.05) - 1.0).abs();
            if e > worst.0 {
                worst = (e, el);
            }
        }
        println!("{name}: {SKY_VIEW_STEPS} samples step by up to {:.2}% in 0.05 deg of sun (at {:.2})", 100.0 * worst.0, worst.1);
        assert!(worst.0 < 0.02, "{name}: {:.4} at sun {:.2}", worst.0, worst.1);
    }
}

/// One table, one sky: what an eye sees equals the haze up to any point of the ray plus the
/// sky seen from that point, dimmed by the air between. Eyes on the ground, at 3 km and in orbit.
#[test]
fn ground_mountain_and_orbit_share_one_sky() {
    let (_, m, l) = valley();
    // Transmittance as scattered light has it: the aerosol's forward peak stays in the beam.
    let t_dm = |r: f64, mu: f64, d: f64| {
        let (tau, dens) = m.optical_depth_and_aerosol(r, mu, d, 4_000);
        [0, 1, 2].map(|c| (-(tau[c] - m.fwd[c] * m.mie_sca[c] * m.mie_band[c] * dens)).exp())
    };
    let mut black = *m;
    black.ground_hit = false; // the surface seen through the air is `t` x its own light: not this law
    let mut worst = 0.0f64;
    for sun_el in [60.0, 10.0, 0.0, -4.0] {
        let sun = dir(sun_el, 20.0);
        let mut check = |what: &str, a: [f64; 3], v: [f64; 3], d: f64| {
            let r = dot(a, a).sqrt();
            let (haze, t) = (aerial_perspective(&black, l, a, v, sun, d, 1_024).0, t_dm(r, dot(a, v) / r, d));
            let (whole, rest) = (sky_radiance(&black, l, a, v, sun, 2_048), sky_radiance(&black, l, along(a, v, d), v, sun, 2_048));
            for c in 0..3 {
                let e = ((haze[c] + t[c] * rest[c]) / whole[c] - 1.0).abs();
                worst = worst.max(e);
                assert!(e < 0.01, "{what}, sun {sun_el}, channel {c}: parts {} whole {}", haze[c] + t[c] * rest[c], whole[c]);
            }
        };
        let ground = [0.0, 0.0, m.bottom + 2.0];
        for ve in [90.0, 30.0, 5.0] {
            // The ray from the ground passes 3 km above it here.
            let d = (0..60).fold((0.0, 2e5), |(a, b), _| {
                let x = 0.5 * (a + b);
                let q = along(ground, dir(ve, 0.0), x);
                if dot(q, q).sqrt() < m.bottom + 1_700.0 { (x, b) } else { (a, x) }
            }).0;
            check("ground to 3 km", ground, dir(ve, 0.0), d);
        }
        // From orbit: the ray enters the air, passes 3 km altitude and meets the ground.
        for ve in [-90.0, -40.0, -21.0] {
            let v = dir(ve, 0.0);
            let cam = [0.0, 0.0, m.bottom + 400_000.0];
            let mu = v[2];
            let t_in = -cam[2] * mu - (cam[2] * cam[2] * (mu * mu - 1.0) + (m.top - 1.0) * (m.top - 1.0)).sqrt();
            let r3 = m.bottom + 1_700.0;
            let t_3 = -cam[2] * mu - (cam[2] * cam[2] * (mu * mu - 1.0) + r3 * r3).sqrt();
            let entry = along(cam, v, t_in);
            let (orbit, top) = (sky_radiance(&black, l, cam, v, sun, 2_048), sky_radiance(&black, l, entry, v, sun, 2_048));
            for c in 0..3 {
                assert!((orbit[c] / top[c] - 1.0).abs() < 1e-3, "orbit to top of air, sun {sun_el}: {} {}", orbit[c], top[c]);
            }
            check("orbit to 3 km", entry, v, t_3 - t_in);
        }
    }
    println!("largest difference between a sky and its parts: {:.3}%", 100.0 * worst);
}

/// Every sun height, view and eye gives finite light, never negative.
#[test]
fn no_sun_or_view_breaks_the_model() {
    let (p, m, l) = valley();
    let suns = [90.0, 89.999_999, 45.0, 1e-9, 0.0, -1e-9, -0.5, -1.0, -5.11, -18.0, -90.0];
    let views = [90.0, 45.0, 1e-9, 0.0, -1e-9, -3.0, -90.0];
    let heights = [-50.0, 0.0, 1.7, 1_700.0, m.top - m.bottom - 1e-3, m.top - m.bottom, m.top - m.bottom + 1e-3, 400_000.0, 3.6e7];
    let ok = |v: &[f64], what: &str| {
        for x in v {
            assert!(x.is_finite() && *x >= 0.0, "{what}: {v:?}");
        }
    };
    for sun_el in suns {
        let sun = dir(sun_el, 0.0);
        for h in heights {
            let eye = [0.0, 0.0, m.bottom + h];
            for ve in views {
                for az in [0.0, 180.0] {
                    let what = format!("sun {sun_el}, eye {h} m, view {ve}/{az}");
                    ok(&sky_radiance(m, l, eye, dir(ve, az), sun, 24), &what);
                    if h <= m.top - m.bottom {
                        let (a, t) = aerial_perspective(m, l, eye, dir(ve, az), sun, 20_000.0, 24);
                        ok(&a, &what);
                        ok(&t, &what);
                    }
                }
            }
            ok(&transmittance(eye, sun, p).map(f64::from), &format!("transmittance, sun {sun_el}, eye {h}"));
            ok(&sun_irradiance_at(eye, sun, TOA, p).map(f64::from), &format!("sun, sun {sun_el}, eye {h}"));
        }
        ok(&sun_by_height(UP, sun, TOA, p, 250.0, 4).concat().iter().map(|x| f64::from(*x)).collect::<Vec<_>>(), "sun_by_height");
        let r = refraction_deg(sun_el, 0.0);
        assert!((0.0..0.7).contains(&r), "refraction at {sun_el}: {r}");
        // The frame block the shaders read (sun at the zenith has no azimuth of its own).
        let f = SkyFrameInput { sun_dir: DVec3::from_array(sun), twilight: Some((DVec3::from_array(sun), [1.0; 3])), ..Default::default() };
        let g = SkyFrameGpu::new(&f, 98_700.0, &shared_sky_state(shared_state(*p)).lock().unwrap());
        for x in [g.east, g.north, g.sun, g.solar].iter().chain(&g.twilight).flatten() {
            assert!(x.is_finite(), "sun {sun_el}: {g:?}");
        }
    }
}

/// The beam bends the same in the light (atmosphere) and on the disc (celestial), at every
/// height, and without a jump as the sun goes down past a mountain's low horizon.
#[test]
fn the_beam_and_the_disc_bend_alike() {
    for h in [0.0, 1_300.0, 3_400.0] {
        let mut last = None;
        for i in 0..=1_200 {
            let el = 10.0 - 0.01 * i as f64;
            let (a, c) = (refraction_deg(el, h), refraction::from_true(el.to_radians(), refraction::standard_scale(h)).to_degrees());
            assert!((a - c).abs() < 0.03, "{h} m, sun {el:.2}: light bends {a:.3} deg, disc {c:.3}");
            if let Some(l) = last {
                let step: f64 = a - l;
                assert!(step.abs() < 0.005, "{h} m: refraction steps by {step:.3} deg at sun {el:.2}");
            }
            last = Some(a);
        }
    }
}

/// ADR 0022 decision 2: the band factors are arithmetic. Recomputed from the solar x colour
/// weights and Bodhaine's Rayleigh shape; the aerosol follows its power law.
#[test]
fn band_factors_are_the_arithmetic_they_claim() {
    let at = |t: &[f64; 81], nm: f64| t[BAND_NM.iter().position(|x| *x == nm).unwrap()];
    let p = AtmosphereParams::natural_present_slc();
    let alpha = (p.mie_scattering[2] as f64 / p.mie_scattering[0] as f64).ln() / (630.0f64 / 445.0).ln();
    println!("aerosol scattering exponent {alpha:.3}");
    for c in 0..3 {
        let mean = |f: &dyn Fn(usize) -> f64| (0..81).map(|k| BAND_W[c][k] * f(k)).sum::<f64>() / BAND_W[c].iter().sum::<f64>();
        let ray = mean(&|k| BAND_RAY[k]) / at(&BAND_RAY, WAVELENGTHS_NM[c]);
        let mie = mean(&|k| (WAVELENGTHS_NM[c] / BAND_NM[k]).powf(alpha));
        let want = [SCATTERING_BAND_KURUCZ_REC709[0][c] as f64, SCATTERING_BAND_KURUCZ_REC709[1][c] as f64];
        println!("channel {c}: Rayleigh {ray:.4} ({:.4}), aerosol {mie:.4} ({:.4})", want[0], want[1]);
        assert!((ray - want[0]).abs() < 0.002 && (mie - want[1]).abs() < 0.002, "channel {c}: {ray} {mie}, {want:?}");
    }
}

/// ADR 0022 decisions 1 and 3: the factors touch scattered light only, and only the Valley
/// View preset has them; the shaders get the same numbers.
#[test]
fn band_factors_leave_the_beam_alone() {
    let p = AtmosphereParams::natural_present_slc_clean_summer();
    assert_eq!(p.scattering_band, SCATTERING_BAND_KURUCZ_REC709);
    for q in [AtmosphereParams::natural_present_slc(), AtmosphereParams::hillaire2020()] {
        assert_eq!(q.scattering_band, SCATTERING_BAND_NONE);
    }
    let q = AtmosphereParams { scattering_band: SCATTERING_BAND_NONE, ..p };
    let (a, b) = (Model::new(&p), Model::new(&q));
    for el in [90.0, 10.0, 0.5] {
        let pos = [0.0, 0.0, a.bottom + 10.0];
        assert_eq!(transmittance(pos, dir(el, 0.0), &p), transmittance(pos, dir(el, 0.0), &q));
        assert_eq!(sun_irradiance_at(pos, dir(el, 0.0), TOA, &p), sun_irradiance_at(pos, dir(el, 0.0), TOA, &q));
    }
    let (x, y) = (a.medium(500.0), b.medium(500.0));
    assert_eq!(x.extinction, y.extinction);
    let g = AtmosphereGpu::new(&p, 200, 40);
    for c in 0..3 {
        let k = [p.scattering_band[0][c], p.scattering_band[1][c]];
        assert!((x.sca_ray[c] / y.sca_ray[c] - k[0] as f64).abs() < 1e-9 && (x.sca_mie[c] / y.sca_mie[c] - k[1] as f64).abs() < 1e-9);
        assert_eq!([g.band_ray[c], g.band_mie[c]], k);
    }
}

/// ADR 0021 decision 1: aerosol optical depth 0.050 at 550 nm, and nothing but its amount
/// differs from OPAC continental clean; 21 km to Lone Peak passes 0.55 of the green, not 0.43.
#[test]
fn clean_summer_changes_only_the_amount_of_aerosol() {
    let (clean, opac) = (AtmosphereParams::natural_present_slc_clean_summer(), AtmosphereParams::natural_present_slc());
    let (a, b) = (Model::new(&clean), Model::new(&opac));
    let aod = |m: &Model| m.mie_ext[1] * m.optical_depth_and_aerosol(m.bottom, 1.0, m.top - m.bottom, 20_000).1;
    println!("aerosol optical depth {:.4} and {:.4}", aod(&a), aod(&b));
    assert!((aod(&a) - CLEAN_SUMMER_AOD550 as f64).abs() < 5e-4 && (CLEAN_SUMMER_AOD550 - 0.050).abs() < 1e-6);
    assert_eq!(a.profile, b.profile);
    assert_eq!((a.ray_sca, a.oz_abs, a.fwd), (b.ray_sca, b.oz_abs, b.fwd));
    assert!(std::ptr::eq(clean.mie_phase_table.unwrap(), opac.mie_phase_table.unwrap()));
    for c in 0..3 {
        assert!((a.mie_sca[c] / a.mie_ext[c] - b.mie_sca[c] / b.mie_ext[c]).abs() < 1e-6, "single-scattering albedo {c}");
    }
    // vv014's stand (1,500 m) to the summit (3,430 m).
    let green = |m: &Model| {
        let (r0, r1, d) = (m.bottom + 200.0, m.bottom + 2_130.0, 21_000.0);
        (-m.optical_depth(r0, (r1 * r1 - r0 * r0 - d * d) / (2.0 * r0 * d), d, 4_000)[1]).exp()
    };
    println!("green to Lone Peak {:.3} and {:.3}", green(&a), green(&b));
    assert!((green(&a) - 0.55).abs() < 0.02 && (green(&b) - 0.43).abs() < 0.02);
}

/// ADR 0040: higher ground gets more sun, the 250 m table read by a straight line is the sun
/// at that height (no contour bands), and the reference sun is never dark in a channel.
#[test]
fn the_sun_table_is_smooth_in_height() {
    let p = AtmosphereParams::natural_present_slc_clean_summer();
    let mut worst = (0.0f64, 0.0);
    for el in [0.5, 1.0, 2.0, 5.0, 20.0, 60.0] {
        let sun = dir(el, 0.0);
        let coarse = sun_by_height(UP, sun, TOA, &p, 250.0, 16);
        let mid = sun_by_height(UP, sun, TOA, &p, 125.0, 31);
        let y = |e: [f32; 3]| lum(e.map(f64::from));
        assert!(coarse[0].iter().all(|x| *x as f64 >= 0.019 * y(coarse[0])), "sun {el}: {:?}", coarse[0]);
        for i in 0..15 {
            assert!(y(coarse[i + 1]) > y(coarse[i]), "sun {el}: darker at {} m", 250 * (i + 1));
            for c in 0..3 {
                let e = (0.5 * (coarse[i][c] + coarse[i + 1][c]) / mid[2 * i + 1][c] - 1.0).abs() as f64;
                if e > worst.0 {
                    worst = (e, el);
                }
            }
        }
    }
    println!("a line between the 250 m entries is off by at most {:.2}% (sun {})", 100.0 * worst.0, worst.1);
    assert!(worst.0 < 0.02, "{:.4} at sun {}", worst.0, worst.1);
    // ADR 0040, "how we would know": r/g within 5% of libRadtran at 3.0 km, sun 1.9 deg (2.09).
    let e = sun_by_height(UP, dir(1.9, 0.0), [1.0; 3], &p, 1_700.0, 2);
    let toa = stw_celestial::solar::sun_disc().irradiance_1au;
    let rg = [e[0], e[1]].map(|t| t[0] as f64 * toa[0] / (t[1] as f64 * toa[1]));
    println!("r/g at sun 1.9 deg: {:.2} on the floor, {:.2} at 3.0 km", rg[0], rg[1]);
    assert!((rg[1] / 2.09 - 1.0).abs() < 0.05, "{rg:?}");
}

/// ADR 0040 decision 1: the sun of a point ends at that point's own horizon, and it gets there
/// smoothly: no minute may take more than a few percent of the noon beam away.
#[test]
fn the_direct_sun_sets_without_a_cut() {
    let p = AtmosphereParams::natural_present_slc_clean_summer();
    let m = Model::new(&p);
    for h in [1.0, 1_700.0] {
        let pos = [0.0, 0.0, m.bottom + h];
        let y = |el: f64| lum(sun_irradiance_at(pos, dir(el, 0.0), TOA, &p).map(f64::from));
        let dip = (m.bottom / (m.bottom + h)).acos().to_degrees();
        assert_eq!(y(-dip - 0.7), 0.0, "{h} m: lit from below its horizon");
        let start = y(2.0);
        let mut worst = (0.0f64, 0.0);
        for i in 0..400 {
            let el = 2.0 - 0.01 * i as f64;
            let step = (y(el) - y(el - 0.01)).abs() / start;
            if step > worst.0 {
                worst = (step, el);
            }
        }
        println!("{h} m: largest step {:.2}% of the sun at 2 deg, in 0.01 deg, at {:.2}", 100.0 * worst.0, worst.1);
        assert!(worst.0 < 0.02, "{h} m: {:.4} at sun {:.2}", worst.0, worst.1);
    }
}

/// ADR 0064: the second light has its own azimuth and leaves the first alone.
#[test]
fn the_twilight_light_leaves_the_first_light_alone() {
    let st = shared_sky_state(shared_state(AtmosphereParams::natural_present_slc_clean_summer()));
    let st = st.lock().unwrap();
    let (moon, sun) = (DVec3::from_array(dir(20.0, 130.0)), DVec3::from_array(dir(-8.0, 0.0)));
    let one = SkyFrameInput { sun_dir: moon, solar_irradiance: [1e-3; 3], pre_exposure: 2.0, ..Default::default() };
    let two = SkyFrameInput { twilight: Some((sun, [3.0, 4.0, 5.0])), ..one };
    let (a, b) = (SkyFrameGpu::new(&one, 98_700.0, &st), SkyFrameGpu::new(&two, 98_700.0, &st));
    assert_eq!(a.twilight, [[0.0; 4]; 4], "off means no light");
    assert_eq!((a.sun, a.solar, a.east, a.north), (b.sun, b.solar, b.east, b.north));
    assert_eq!(b.twilight[1], [6.0, 8.0, 10.0, 1.0], "irradiance x pre-exposure, on");
    let v = |x: [f32; 4]| DVec3::new(x[0] as f64, x[1] as f64, x[2] as f64);
    let [d, _, e, n] = b.twilight;
    assert!((v(d) - sun).length() < 1e-6 && (d[3] as f64 - sun.z).abs() < 1e-6);
    for (x, y) in [(v(e), v(n)), (v(e), DVec3::Z), (v(n), DVec3::Z), (v(n), v(d))] {
        assert!(x.dot(y).abs() < 1e-6 && (x.length() - 1.0).abs() < 1e-6, "{b:?}");
    }
    assert!(v(e).dot(v(d)) > 0.0, "azimuth towards the light");
}

/// The disc and the beam use one transmittance: the band-integrated one stays inside (0, 1] for
/// a day sun and falls with the sun.
#[test]
fn the_beam_dims_as_the_sun_sinks() {
    let p = AtmosphereParams::natural_present_slc_clean_summer();
    let pos = [0.0, 0.0, p.bottom_radius_m as f64 + 1.0];
    let mut last = [1.0f32; 3];
    for i in 0..=88 {
        let el = 90.0 - i as f64;
        let t = sun_band_transmittance(pos, dir(el, 0.0), &p);
        for c in 0..3 {
            assert!(t[c] <= last[c] && t[c] < 1.0, "sun {el}: {t:?} after {last:?}");
        }
        last = t;
    }
}
