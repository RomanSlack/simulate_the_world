//! Satellite bands to colour (ADR 0034 step 3, ADR 0117). Terrain's albedo pages hold MODIS
//! bands 1, 4, 3 (620-670, 545-565, 459-479 nm). Read as linear Rec.709 they make plants 18% too
//! low in red and 19% too high in green. The matrix is the class-balanced least squares of
//! `tools/band_matrix.py` over about 1,800 measured spectra (leaves, canopies, Red Butte Canyon
//! from the air, rangeland plots, dry plants, rock, soil, snow); median error per channel after it
//! is under 4% in every class. Rows sum to 1, so grey rock and snow stay grey.
//! GPU twin: `shaders/include/bands.slang`.

pub const BANDS_TO_RGB: [[f32; 3]; 3] = [[0.8376, 0.3125, -0.1501], [0.0600, 0.7085, 0.2315], [-0.1376, -0.0546, 1.1922]];
/// The inverse, for thresholds and tables that were tuned on band values.
pub const RGB_TO_BANDS: [[f32; 3]; 3] = [[1.2765, -0.5426, 0.2661], [-0.1539, 1.4559, -0.3020], [0.1403, 0.0040, 0.8557]];

fn mul(m: &[[f32; 3]; 3], v: [f32; 3]) -> [f32; 3] {
    m.map(|r| r[0] * v[0] + r[1] * v[1] + r[2] * v[2])
}

/// Linear Rec.709 reflectance of a surface whose MODIS band 1, 4, 3 reflectance is `b`.
pub fn bands_to_rgb(b: [f32; 3]) -> [f32; 3] {
    mul(&BANDS_TO_RGB, b).map(|x| x.max(0.0))
}

pub fn rgb_to_bands(c: [f32; 3]) -> [f32; 3] {
    mul(&RGB_TO_BANDS, c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grey_stays_grey_and_the_inverse_returns() {
        for v in [0.03, 0.3, 0.9] {
            assert!(bands_to_rgb([v; 3]).iter().all(|x| (x - v).abs() < 1e-4));
        }
        let c = rgb_to_bands(bands_to_rgb([0.063, 0.123, 0.058]));
        assert!(c.iter().zip([0.063, 0.123, 0.058]).all(|(a, b)| (a - b).abs() < 2e-4), "{c:?}");
    }

    /// Aspen leaf, splib07 Aspen-1: bands 0.063, 0.123, 0.058, colour 0.077, 0.105, 0.050.
    #[test]
    fn leaf_bands_become_the_leaf_colour() {
        let c = bands_to_rgb([0.063, 0.123, 0.058]);
        assert!(c.iter().zip([0.077, 0.105, 0.050]).all(|(a, b)| (a / b - 1.0).abs() < 0.10), "{c:?}");
    }

    /// The Slang twin holds the same six rows.
    #[test]
    fn slang_twin_matches() {
        let s = include_str!("../shaders/include/bands.slang");
        let rows: Vec<[f32; 3]> = s
            .split("float3(")
            .filter_map(|t| {
                let v: Vec<f32> = t.split(')').next()?.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                <[f32; 3]>::try_from(v).ok()
            })
            .collect();
        assert_eq!(rows, [BANDS_TO_RGB, RGB_TO_BANDS].concat());
    }
}
