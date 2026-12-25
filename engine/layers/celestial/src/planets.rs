//! Mercury to Saturn as points of light: place and brightness.
//!
//! Orbits: Keplerian elements and rates of Standish, "Approximate Positions of the Planets"
//! (JPL, https://ssd.jpl.nasa.gov/planets/approx_pos.html, table 1, valid 1800 to 2050), seen
//! from this layer's own Earth and corrected for light time. Against JPL
//! Horizons (tests) under a hundredth of a degree for Venus, a tenth for Saturn.
//! Brightness: Mallama and Hilton 2018 (Astronomy and Computing 25, 10), as Horizons prints it.

use glam::DVec3;

use crate::stars::star_irradiance_rec709;
use crate::{AU_M, Tt, sun};

/// Number of planets drawn.
pub const COUNT: usize = 5;

/// a (au), e, inclination, mean longitude, longitude of perihelion, of the node (deg), each with
/// its rate per century; then B-V (mag; round values, the colour is not a tested claim).
struct Orbit([[f64; 2]; 6], f64);

#[rustfmt::skip]
const ORBITS: [Orbit; COUNT] = [
    Orbit([[0.38709927, 0.00000037], [0.20563593, 0.00001906], [7.00497902, -0.00594749], [252.25032350, 149472.67411175], [77.45779628, 0.16047689], [48.33076593, -0.12534081]], 0.95),
    Orbit([[0.72333566, 0.00000390], [0.00677672, -0.00004107], [3.39467605, -0.00078890], [181.97909950, 58517.81538729], [131.60246718, 0.00268329], [76.67984255, -0.27769418]], 0.8),
    Orbit([[1.52371034, 0.00001847], [0.09339410, 0.00007882], [1.84969142, -0.00813131], [-4.55343205, 19140.30268499], [-23.94362959, 0.44441088], [49.55953891, -0.29257343]], 1.4),
    Orbit([[5.20288700, -0.00011607], [0.04838624, -0.00013253], [1.30439695, -0.00183714], [34.39644051, 3034.74612775], [14.72847983, 0.21252668], [100.47390909, 0.20469106]], 0.85),
    Orbit([[9.53667594, -0.00125060], [0.05386179, -0.00050991], [2.48599187, 0.00193609], [49.95424423, 1222.49362201], [92.59887831, -0.41897216], [113.66242448, -0.28867794]], 1.1),
];
/// Obliquity of the J2000 ecliptic (IAU 2006, 84381.406 arcsec).
const OBLIQUITY: f64 = 84_381.406 / 3600.0 * std::f64::consts::PI / 180.0;
/// Saturn's north pole (ICRS right ascension and declination, deg; IAU WGCCRE).
const SATURN_POLE: [f64; 2] = [40.589, 83.537];

/// One planet as seen from the Earth's centre.
#[derive(Clone, Copy, Debug)]
pub struct Planet {
    /// ICRS unit vector, light time applied, aberration not (as a catalogue star).
    pub dir: DVec3,
    /// Johnson V magnitude above the atmosphere.
    pub v: f64,
    /// Irradiance above the atmosphere per Rec.709 channel (W m^-2).
    pub irradiance: [f64; 3],
}

/// Heliocentric position (au, ICRS axes) `cy` Julian centuries after J2000.
fn heliocentric(o: &Orbit, cy: f64) -> DVec3 {
    let [a, e, i, l, peri, node] = o.0.map(|[x, rate]| x + rate * cy);
    let m = (l - peri).to_radians().rem_euclid(std::f64::consts::TAU);
    // Kepler's equation: Newton from M + e sin M converges in under 5 steps for e < 0.21.
    let ecc = (0..6).fold(m + e * m.sin(), |x, _| x - (x - e * x.sin() - m) / (1.0 - e * x.cos()));
    let p = DVec3::new(a * (ecc.cos() - e), a * (1.0 - e * e).sqrt() * ecc.sin(), 0.0);
    glam::DMat3::from_rotation_x(OBLIQUITY)
        * glam::DMat3::from_rotation_z(node.to_radians())
        * glam::DMat3::from_rotation_x(i.to_radians())
        * glam::DMat3::from_rotation_z((peri - node).to_radians())
        * p
}

/// V magnitude at 1 au from Sun and Earth for phase angle `a` (deg); `beta` is the sine of the
/// ring's opening angle (Saturn). Past the fitted range the end of the range is used.
fn magnitude(planet: usize, a: f64, beta: f64) -> f64 {
    let poly = |a: f64, c: &[f64]| c.iter().rev().fold(0.0, |s, c| s * a + c);
    match planet {
        0 => poly(a.min(170.0), &[-0.613, 6.3280e-2, -1.6336e-3, 3.3644e-5, -3.4265e-7, 1.6893e-9, -3.0334e-12]),
        1 => poly(a.min(163.7), &[-4.384, -1.044e-3, 3.687e-4, -2.814e-6, 8.938e-9]),
        2 => poly(a.min(50.0), &[-1.601, 2.267e-2, -1.302e-4]),
        3 => poly(a.min(12.0), &[-9.395, -3.7e-4, 6.16e-4]),
        _ => -8.914 - 1.825 * beta + 0.026 * a - 0.378 * beta * (-2.25 * a).exp(),
    }
}

/// Mercury, Venus, Mars, Jupiter and Saturn at `t`.
pub fn planets(t: Tt) -> [Planet; COUNT] {
    let (sun_m, _) = sun::sun_geocentric_geometric(t);
    let sun = sun_m / AU_M;
    let light_cy = AU_M / sun::C_M_S / 86_400.0 / 36_525.0;
    std::array::from_fn(|k| {
        let o = &ORBITS[k];
        let cy = t.centuries();
        let mut x = heliocentric(o, cy);
        for _ in 0..2 {
            x = heliocentric(o, cy - (x + sun).length() * light_cy);
        }
        let g = x + sun;
        let (r, d) = (x.length(), g.length());
        let phase = (x.dot(g) / (r * d)).clamp(-1.0, 1.0).acos().to_degrees();
        let pole = crate::earth::radec_to_unit(SATURN_POLE[0].to_radians(), SATURN_POLE[1].to_radians());
        let v = 5.0 * (r * d).log10() + magnitude(k, phase, (g / d).dot(pole).abs());
        Planet { dir: g / d, v, irradiance: star_irradiance_rec709(v, o.1) }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// JPL Horizons, geocentric, 0h UT, queried 2026-12-24 (quantities 1 and 9): astrometric
    /// right ascension and declination (deg), visual magnitude; Mercury to Saturn.
    #[rustfmt::skip]
    const HORIZONS: [([i32; 3], [[f64; 3]; COUNT]); 3] = [
        ([2026, 7, 15], [[109.96880, 17.19738, 5.183], [157.72505, 10.60332, -4.154], [69.49284, 21.96758, 1.324], [125.23244, 19.96511, -1.791], [14.07262, 3.36406, 0.714]]),
        ([2012, 6, 26], [[122.10214, 21.19961, 0.265], [66.18942, 17.94445, -4.595], [176.49264, 2.08818, 0.780], [61.12490, 20.00378, -2.041], [201.84927, -6.39536, 0.609]]),
        ([1950, 3, 1], [[322.87332, -16.54262, -0.232], [305.87501, -12.82785, -4.862], [190.52209, -0.65891, -0.879], [323.68731, -15.10011, -1.986], [169.12593, 7.07762, 0.480]]),
    ];

    #[test]
    fn places_and_magnitudes_match_horizons() {
        for (d, want) in HORIZONS {
            for (k, (p, w)) in planets(Tt::from_utc(d[0], d[1] as u32, d[2] as u32, 0, 0, 0.0)).iter().zip(want).enumerate() {
                let off = p.dir.angle_between(crate::earth::radec_to_unit(w[0].to_radians(), w[1].to_radians())).to_degrees();
                println!("{d:?} planet {k}: {off:.4} deg, V {:.3} against {:.3}", p.v, w[2]);
                // JPL states 15 to 40 arcsec for the inner planets, 400 and 600 for Jupiter and Saturn.
                assert!(off < [0.02, 0.02, 0.02, 0.12, 0.17][k], "{d:?} planet {k}: {off} deg");
                // Horizons adds Mars' rotation and season (about 0.1 mag).
                assert!((p.v - w[2]).abs() < 0.12, "{d:?} planet {k}: V {} against {}", p.v, w[2]);
            }
        }
    }
}
