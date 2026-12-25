//! Clear-sky irradiance on level ground by the sun's elevation (terrain-0038).

/// Per unit top-of-atmosphere irradiance per channel, sun at [`crate::model::sky_by_sun_mu`].
/// `AtmosphereParams::natural_present_slc`, ground albedo 0.15. Printed by
/// `cargo test -p stw-atmosphere sky_by_sun -- --nocapture`, which also checks it.
pub const SKY_BY_SUN: [[f32; 3]; 32] = [
    [2.314e-12, 4.268e-12, 2.383e-11],
    [1.824e-10, 3.299e-10, 1.253e-9],
    [4.315e-9, 6.741e-9, 2.005e-8],
    [1.258e-7, 1.717e-7, 3.647e-7],
    [1.275e-6, 1.703e-6, 3.248e-6],
    [1.241e-5, 1.617e-5, 2.961e-5],
    [1.415e-4, 1.640e-4, 2.505e-4],
    [6.511e-4, 7.837e-4, 1.219e-3],
    [1.860e-3, 2.165e-3, 3.152e-3],
    [3.532e-3, 4.092e-3, 5.614e-3],
    [5.090e-3, 5.912e-3, 7.872e-3],
    [6.072e-3, 7.045e-3, 9.260e-3],
    [6.326e-3, 7.342e-3, 9.630e-3],
    [7.182e-3, 8.333e-3, 1.084e-2],
    [9.156e-3, 1.065e-2, 1.365e-2],
    [1.237e-2, 1.458e-2, 1.850e-2],
    [1.672e-2, 2.020e-2, 2.593e-2],
    [2.186e-2, 2.711e-2, 3.582e-2],
    [2.746e-2, 3.478e-2, 4.760e-2],
    [3.316e-2, 4.261e-2, 6.025e-2],
    [3.860e-2, 5.012e-2, 7.289e-2],
    [4.369e-2, 5.728e-2, 8.546e-2],
    [4.854e-2, 6.403e-2, 9.736e-2],
    [5.312e-2, 7.032e-2, 1.084e-1],
    [5.746e-2, 7.625e-2, 1.188e-1],
    [6.179e-2, 8.216e-2, 1.292e-1],
    [6.560e-2, 8.726e-2, 1.379e-1],
    [6.954e-2, 9.259e-2, 1.472e-1],
    [7.318e-2, 9.745e-2, 1.555e-1],
    [7.675e-2, 1.022e-1, 1.636e-1],
    [7.996e-2, 1.064e-1, 1.706e-1],
    [8.107e-2, 1.086e-1, 1.759e-1],
];

#[test]
fn sky_by_sun_matches_the_model() {
    use crate::model::{Luts, Model, build_multiscatter_lut, build_transmittance_lut, sky_by_sun_mu, sky_radiance};
    use std::f64::consts::PI;
    let p = crate::AtmosphereParams::natural_present_slc();
    let mut m = Model::new(&p);
    m.albedo = [0.15; 3];
    let transmittance = build_transmittance_lut(&p, 256, 64, 200);
    let (multiscatter, multiscatter_albedo) = build_multiscatter_lut(&p, &transmittance, 64, 32, crate::lut_pass::MULTISCATTER_DIRS as usize, crate::lut_pass::MULTISCATTER_STEPS as usize);
    let luts = Luts { transmittance, multiscatter, multiscatter_albedo };
    let mut worst = 0.0f64;
    for (i, have) in SKY_BY_SUN.iter().enumerate() {
        let mu = sky_by_sun_mu(i);
        let sun = [(1.0 - mu * mu).sqrt(), 0.0, mu];
        let mut e = [0.0; 3];
        // equal steps of sin^2 of the zenith angle carry equal cosine weight
        for j in 0..16 {
            let s2 = (j as f64 + 0.5) / 16.0;
            for k in 0..16 {
                let az = (k as f64 + 0.5) * PI / 16.0;
                let view = [s2.sqrt() * az.cos(), s2.sqrt() * az.sin(), (1.0 - s2).sqrt()];
                let l = sky_radiance(&m, &luts, [0.0, 0.0, m.bottom + 1.7], view, sun, 48);
                for c in 0..3 {
                    e[c] += l[c] * PI / 256.0;
                }
            }
        }
        println!("    [{:.3e}, {:.3e}, {:.3e}],", e[0], e[1], e[2]);
        for c in 0..3 {
            // deep twilight (entries 0 to 4, sun below -7 deg) may drift five times as far
            worst = worst.max((have[c] as f64 - e[c]).abs() / e[c].max(1e-9) * if i < 5 { 0.2 } else { 1.0 });
        }
    }
    assert!(worst < 0.1, "the air model changed (worst relative error {worst}): paste the rows printed above into SKY_BY_SUN");
}
