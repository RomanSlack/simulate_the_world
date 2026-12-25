//! Clear-sky irradiance on level ground by the sun's elevation (terrain-0038).

/// Per unit top-of-atmosphere irradiance per channel, sun at [`crate::model::sky_by_sun_mu`].
/// `AtmosphereParams::natural_present_slc`, ground albedo 0.15. Printed by
/// `cargo test -p stw-atmosphere sky_by_sun -- --nocapture`, which also checks it.
pub const SKY_BY_SUN: [[f32; 3]; 32] = [
    [7.290e-13, 1.609e-12, 6.679e-12],
    [5.311e-11, 6.532e-11, 1.582e-10],
    [1.055e-9, 1.481e-9, 3.145e-9],
    [1.274e-8, 2.209e-8, 6.207e-8],
    [2.484e-7, 4.201e-7, 1.073e-6],
    [6.787e-6, 8.465e-6, 1.639e-5],
    [1.275e-4, 1.459e-4, 2.199e-4],
    [6.234e-4, 7.494e-4, 1.161e-3],
    [1.813e-3, 2.105e-3, 3.044e-3],
    [3.454e-3, 3.995e-3, 5.449e-3],
    [4.997e-3, 5.785e-3, 7.662e-3],
    [5.973e-3, 6.906e-3, 9.024e-3],
    [6.226e-3, 7.199e-3, 9.384e-3],
    [7.072e-3, 8.179e-3, 1.057e-2],
    [9.020e-3, 1.047e-2, 1.335e-2],
    [1.218e-2, 1.435e-2, 1.814e-2],
    [1.645e-2, 1.987e-2, 2.545e-2],
    [2.147e-2, 2.662e-2, 3.512e-2],
    [2.688e-2, 3.401e-2, 4.655e-2],
    [3.238e-2, 4.156e-2, 5.883e-2],
    [3.767e-2, 4.886e-2, 7.118e-2],
    [4.252e-2, 5.564e-2, 8.304e-2],
    [4.724e-2, 6.214e-2, 9.439e-2],
    [5.175e-2, 6.830e-2, 1.051e-1],
    [5.608e-2, 7.417e-2, 1.153e-1],
    [6.022e-2, 7.973e-2, 1.248e-1],
    [6.418e-2, 8.504e-2, 1.339e-1],
    [6.799e-2, 9.011e-2, 1.425e-1],
    [7.165e-2, 9.498e-2, 1.507e-1],
    [7.524e-2, 9.972e-2, 1.586e-1],
    [7.864e-2, 1.042e-1, 1.662e-1],
    [7.960e-2, 1.061e-1, 1.707e-1],
];

#[test]
fn sky_by_sun_matches_the_model() {
    use crate::model::{Luts, Model, build_multiscatter_lut, build_transmittance_lut, sky_by_sun_mu, sky_radiance};
    use std::f64::consts::PI;
    let p = crate::AtmosphereParams::natural_present_slc();
    let mut m = Model::new(&p);
    m.albedo = [0.15; 3];
    let transmittance = build_transmittance_lut(&p, 256, 64, 200);
    let (multiscatter, multiscatter_albedo) = build_multiscatter_lut(&p, &transmittance, 64, 32, 8, 20);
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
            worst = worst.max((have[c] as f64 - e[c]).abs() / e[c].max(1e-9));
        }
    }
    assert!(worst < 0.02, "worst relative error {worst}");
}
