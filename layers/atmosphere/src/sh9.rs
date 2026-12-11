//! Real spherical harmonics up to l = 2 (SH9), as `atmosphere.sky_sh9` stores them and
//! shaders/atmosphere_frame.slang evaluates them. Basis order and constants are
//! lighting-gi's (`light_sh9_basis`): `[Y00, Y1-1, Y10, Y11, Y2-2, Y2-1, Y20, Y21, Y22]`.

/// The nine basis functions at unit direction `d`.
pub fn basis(d: [f64; 3]) -> [f64; 9] {
    let [x, y, z] = d;
    [
        0.282095,
        0.488603 * y,
        0.488603 * z,
        0.488603 * x,
        1.092548 * x * y,
        1.092548 * y * z,
        0.315392 * (3.0 * z * z - 1.0),
        1.092548 * x * z,
        0.546274 * (x * x - y * y),
    ]
}

/// Clamped-cosine convolution factor per coefficient (Ramamoorthi and Hanrahan 2001):
/// pi for l = 0, 2 pi / 3 for l = 1, pi / 4 for l = 2.
pub const BAND_FACTOR: [f64; 9] = {
    use std::f64::consts::PI;
    [PI, 2.0 * PI / 3.0, 2.0 * PI / 3.0, 2.0 * PI / 3.0, PI / 4.0, PI / 4.0, PI / 4.0, PI / 4.0, PI / 4.0]
};

/// Irradiance on a surface with unit normal `n` from radiance coefficients `sh` (rgb),
/// clamped at 0, as `sky_irradiance(n)` in the shader.
pub fn irradiance(sh: &[[f32; 3]; 9], n: [f64; 3]) -> [f64; 3] {
    let b = basis(n);
    let mut e = [0.0; 3];
    for i in 0..9 {
        for c in 0..3 {
            e[c] += BAND_FACTOR[i] * b[i] * sh[i][c] as f64;
        }
    }
    e.map(|v| v.max(0.0))
}

#[cfg(test)]
mod tests {
    /// A constant radiance L gives irradiance pi L on every normal.
    #[test]
    fn constant_sky() {
        let mut sh = [[0.0f32; 3]; 9];
        sh[0] = [1.0 / 0.282_095; 3];
        for n in [[0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [0.6, 0.0, 0.8]] {
            let e = super::irradiance(&sh, n);
            assert!((e[0] - std::f64::consts::PI).abs() < 1e-5, "{e:?}");
        }
    }
}
