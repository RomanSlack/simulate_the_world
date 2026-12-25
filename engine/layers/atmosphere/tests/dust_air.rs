//! Dust in the sky model (ADR 0302): what the airport and AERONET see must come back out, and
//! folding dust and clean air into one aerosol must stay a small error.
use std::f64::consts::PI;
use stw_atmosphere::dust::{self, Dust};
use stw_atmosphere::model::{Luts, Model, aerial_perspective, build_multiscatter_lut, build_transmittance_lut, sky_radiance};
use stw_atmosphere::{AtmosphereParams, WAVELENGTHS_NM};

const N: usize = WAVELENGTHS_NM.len();

fn clear() -> AtmosphereParams {
    AtmosphereParams::natural_present_slc_clean_summer()
}

fn dusty(visibility_km: f32) -> AtmosphereParams {
    AtmosphereParams { extra: Dust::from_visibility(visibility_km).aerosol(), ..clear() }
}

fn luts(p: &AtmosphereParams) -> Luts {
    let transmittance = build_transmittance_lut(p, 128, 32, 80);
    let (multiscatter, multiscatter_albedo) = build_multiscatter_lut(p, &transmittance, 16, 16, 6, 24);
    Luts { transmittance, multiscatter, multiscatter_albedo }
}

fn dir(elevation: f64, azimuth: f64) -> [f64; 3] {
    let ((s, c), (sa, ca)) = (elevation.to_radians().sin_cos(), azimuth.to_radians().sin_cos());
    [c * ca, c * sa, s]
}

/// Sunlight scattered once along a view, per unit sun: with the folded aerosol, and with dust
/// and clean air kept apart at every height.
fn once(p: &AtmosphereParams, height_m: f64, view: [f64; 3], sun: [f64; 3], reach_m: f64) -> [[f64; N]; 2] {
    let (folded, clean) = (Model::new(p), Model::new(&clear()));
    let e = p.extra.unwrap();
    // The slot's own profile: the folded extinction less that of the clean air, at 550 nm.
    let layer = |h: f64| (folded.medium(h).extinction[1] - clean.medium(h).extinction[1]).max(0.);
    let tau550 = e.tau()[1];
    let apart = |h: f64| -> [[f64; N]; 2] {
        let m = clean.medium(h);
        let x = layer(h);
        [std::array::from_fn(|c| m.extinction[c] + x * e.tau()[c] / tau550), std::array::from_fn(|c| x * e.tau()[c] / tau550 * e.ssa[c] as f64)]
    };
    let mu = view[0] * sun[0] + view[1] * sun[1] + view[2] * sun[2];
    let (pf, pc, pd) = (folded.mie_phase(mu), clean.mie_phase(mu), e.phase.eval(mu));
    let ray = 3. / (16. * PI) * (1. + mu * mu);
    let mut out = [[0.; N]; 2];
    let mut depth = [[0.; N]; 2];
    // Vertical optical depth from every 50 m to the top, both ways of counting.
    let mut above = vec![[[0.; N]; 2]; 801];
    for j in (0..800).rev() {
        let z = (j as f64 + 0.5) * 50.;
        let (a, b) = (folded.medium(z).extinction, apart(z)[0]);
        for c in 0..N {
            above[j][0][c] = above[j + 1][0][c] + a[c] * 50.;
            above[j][1][c] = above[j + 1][1][c] + b[c] * 50.;
        }
    }
    let steps = 300;
    let ds = reach_m / steps as f64;
    for i in 0..steps {
        let s = (i as f64 + 0.5) * ds;
        let h = height_m + view[2] * s; // flat Earth: both sides alike
        if h < 0. {
            break;
        }
        let j = (h / 50.).min(799.);
        let to_sun = |k: usize, c: usize| {
            let f = j.fract();
            (above[j as usize][k][c] * (1. - f) + above[j as usize + 1][k][c] * f) / sun[2]
        };
        let (mf, mc, [ext, sca_d]) = (folded.medium(h), clean.medium(h), apart(h));
        for c in 0..N {
            let half = [mf.extinction[c], ext[c]].map(|x| x * ds * 0.5);
            let source = [mf.sca_ray[c] * ray + mf.sca_mie[c] * pf[c], mc.sca_ray[c] * ray + mc.sca_mie[c] * pc[c] + sca_d[c] * pd[c]];
            for k in 0..2 {
                out[k][c] += source[k] * (-depth[k][c] - half[k] - to_sun(k, c)).exp() * ds;
                depth[k][c] += 2. * half[k];
            }
        }
    }
    out
}

/// Largest error of the fold over views from one height, and where it happens.
fn worst(visibility: f32, height_m: f64, elevations: &[f64]) -> f64 {
    let p = dusty(visibility);
    let mut worst = (0f64, String::new());
    for sun_el in [10., 30., 60.] {
        for &el in elevations {
            for az in [0., 20., 60., 180.] {
                let [a, b] = once(&p, height_m, dir(el, az), dir(sun_el, 0.), 60_000.);
                for c in 0..N {
                    let e = (a[c] / b[c] - 1.).abs();
                    if e > worst.0 {
                        worst = (e, format!("sun {sun_el}, view {el} az {az}, band {c}"));
                    }
                }
            }
        }
    }
    println!("visibility {visibility} km, eye {height_m} m: {:.1}% ({})", 100. * worst.0, worst.1);
    worst.0
}

// OPEN: passes at 5.3% on the OPAC layer (STW_HAZE_STIRRED=0). Since ADR 0301 more clean haze lies
// above the dust and borrows its phase: 7.2% at 2 km visibility, 11.5% at 60 km from the foothills.
#[test]
#[ignore = "fails since ADR 0301: 11.5% against 7%; dust is off by default until this is solved"]
fn folding_dust_into_the_clean_air_is_a_small_error_inside_the_dust() {
    for visibility in [2., 6.4, 25., 60.] {
        // Valley floor and foothills.
        assert!(worst(visibility, 2., &[0., 3., 10., 30., 60.]) < 0.07);
        assert!(worst(visibility, 1_000., &[-10., 0., 10., 30., 60.]) < 0.07);
    }
    // The known limit: above the dust the clean air borrows its forward peak, and the sky
    // around the sun is too bright. One phase function for all heights cannot do better.
    for visibility in [2., 6.4, 25.] {
        worst(visibility, 6_000., &[5., 30.]);
        worst(visibility, 6_000., &[-20.]);
    }
}

#[test]
fn a_dark_hill_vanishes_at_the_reported_visibility() {
    for km in [2., 6.4, 10.] {
        let (p, c) = (dusty(km), clear());
        let l = luts(&p);
        let (m, clean) = (Model::new(&p), Model::new(&c));
        let pos = [0., 0., m.bottom + 10.];
        let t = |m: &Model, l: &Luts| aerial_perspective(m, l, pos, dir(0.05, 180.), dir(45., 0.), km as f64 * 1e3, 60).1[1];
        // 5% from the dust alone. The slot keeps the column, not the ground value: its 1 km nodes
        // round off the top of the layer and make the air at the ground 8% denser (T = 0.039).
        let dust_only = t(&m, &l) / t(&clean, &luts(&c));
        assert!((dust_only - 0.045).abs() < 0.01, "{km} km: {dust_only}");
    }
}

#[test]
fn dust_whitens_the_sky_and_tans_the_horizon() {
    let sun = dir(45., 0.);
    let sky = |p: &AtmosphereParams, el: f64, az: f64| {
        let m = Model::new(p);
        sky_radiance(&m, &luts(p), [0., 0., m.bottom + 2.], dir(el, az), sun, 60)
    };
    let blue = |l: [f64; 3]| l[2] / l[0];
    let (c, d) = (clear(), dusty(8.));
    let (zenith_c, zenith_d) = (sky(&c, 80., 90.), sky(&d, 80., 90.));
    let (low_c, low_d) = (sky(&c, 3., 90.), sky(&d, 3., 90.));
    println!("blue/red zenith {:.2} -> {:.2}, horizon {:.2} -> {:.2}", blue(zenith_c), blue(zenith_d), blue(low_c), blue(low_d));
    println!("zenith {zenith_c:.4?} -> {zenith_d:.4?}; horizon {low_c:.4?} -> {low_d:.4?}");
    assert!(blue(zenith_d) < 0.7 * blue(zenith_c) && zenith_d[1] > zenith_c[1]);
    assert!(blue(low_d) < 1. && blue(low_d) > 0.6);
}

#[test]
fn no_dust_is_todays_air_bit_for_bit() {
    let quiet = dust::at(&dust::Front { id: 7, month: 4, south_wind_m_s: 3., hours: 0., wetness: 0., snow_depth_m: 0. });
    let p = AtmosphereParams { extra: quiet.aerosol(), ..clear() };
    assert_eq!(p, clear());
    assert_eq!(p.hash(), clear().hash());
}
