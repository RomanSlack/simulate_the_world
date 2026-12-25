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
    let transmittance = build_transmittance_lut(p, 256, 64, 200);
    let (multiscatter, multiscatter_albedo) = build_multiscatter_lut(p, &transmittance, 32, 32, 8, 40);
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
    let steps = 300;
    let ds = reach_m / steps as f64;
    for i in 0..steps {
        let s = (i as f64 + 0.5) * ds;
        let h = height_m + view[2] * s; // flat Earth: both sides alike
        if h < 0. {
            break;
        }
        // Slant depth to the sun.
        let mut to_sun = [[0.; N]; 2];
        let up = 200;
        let dh = (40_000. - h).max(1.) / up as f64;
        for j in 0..up {
            let z = h + (j as f64 + 0.5) * dh;
            let (a, b) = (folded.medium(z).extinction, apart(z)[0]);
            for c in 0..N {
                to_sun[0][c] += a[c] * dh / sun[2];
                to_sun[1][c] += b[c] * dh / sun[2];
            }
        }
        let (mf, mc, [ext, sca_d]) = (folded.medium(h), clean.medium(h), apart(h));
        for c in 0..N {
            let half = [mf.extinction[c], ext[c]].map(|x| x * ds * 0.5);
            let source = [mf.sca_ray[c] * ray + mf.sca_mie[c] * pf[c], mc.sca_ray[c] * ray + mc.sca_mie[c] * pc[c] + sca_d[c] * pd[c]];
            for k in 0..2 {
                out[k][c] += source[k] * (-depth[k][c] - half[k] - to_sun[k][c]).exp() * ds;
                depth[k][c] += 2. * half[k];
            }
        }
    }
    out
}

#[test]
fn folding_dust_into_the_clean_air_is_a_small_error() {
    let mut worst = 0f64;
    for visibility in [2., 6.4, 25., 60.] {
        let p = dusty(visibility);
        for sun_el in [10., 30., 60.] {
            for (height, el) in [(2., 0.), (2., 10.), (2., 60.), (1_500., 0.), (6_000., -20.), (6_000., 5.)] {
                for az in [0., 60., 180.] {
                    let [a, b] = once(&p, height, dir(el, az), dir(sun_el, 0.), 60_000.);
                    for c in 0..N {
                        let e = (a[c] / b[c] - 1.).abs();
                        if e > worst {
                            worst = e;
                            println!("{:.1}% visibility {visibility} km, sun {sun_el}, eye {height} m, view {el} az {az}, band {c}", 100. * e);
                        }
                    }
                }
            }
        }
    }
    assert!(worst < 0.12, "{worst}");
}

#[test]
fn a_dark_hill_vanishes_at_the_reported_visibility() {
    for km in [2., 6.4, 10.] {
        let (p, c) = (dusty(km), clear());
        let l = luts(&p);
        let (m, clean) = (Model::new(&p), Model::new(&c));
        let pos = [0., 0., m.bottom + 10.];
        let t = |m: &Model, l: &Luts| aerial_perspective(m, l, pos, dir(0.05, 180.), dir(45., 0.), km as f64 * 1e3, 60).1[1];
        // 5% from the dust alone; clean air takes its own small part on top.
        let dust_only = t(&m, &l) / t(&clean, &luts(&c));
        assert!((dust_only - 0.05).abs() < 0.01, "{km} km: {dust_only}");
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
