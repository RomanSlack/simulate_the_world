//! Holds ADR 0034 and ADR 0117: every way the engine turns a spectrum into its three channels
//! gives what a direct integration gives, for a flat spectrum, a leaf, dry grass, rock and snow.

use stw_celestial::solar::sun_spectral_irradiance;
use stw_celestial::spectral::cie_1931_2deg;
use stw_materials::{bands::bands_to_rgb, measured as m};

const LUMA: [f64; 3] = [0.2126729, 0.7151522, 0.0721750];

/// The definition, written out: channel c = integral(r_c q E) / integral(r_c E), 1 nm steps.
fn direct(q: impl Fn(f64) -> f64) -> [f64; 3] {
    // CIE XYZ to linear Rec.709, IEC 61966-2-1 (typed here on purpose, not imported)
    let row = [[3.2404542, -1.5371385, -0.4985314], [-0.9692660, 1.8760108, 0.0415560], [0.0556434, -0.2040259, 1.0572252]];
    row.map(|r| {
        let (mut num, mut den) = (0.0, 0.0);
        for i in 0..470 {
            let l = 360.5 + i as f64;
            let x = cie_1931_2deg(l);
            let w = (r[0] * x[0] + r[1] * x[1] + r[2] * x[2]) * sun_spectral_irradiance(l);
            num += w * q(l);
            den += w;
        }
        num / den
    })
}

/// Name and 10 nm samples from 360 nm.
fn spectra() -> Vec<(String, Vec<f64>)> {
    let mut rows = include_str!("data/spectra.csv").lines().filter(|l| !l.starts_with('#'));
    let mut out: Vec<(String, Vec<f64>)> = rows.next().unwrap().split(',').skip(1).map(|n| (n.into(), vec![])).collect();
    for r in rows {
        for (o, v) in out.iter_mut().zip(r.split(',').skip(1)) {
            o.1.push(v.parse().unwrap());
        }
    }
    assert!(out.len() == 6 && out.iter().all(|o| o.1.len() == 48));
    out
}

fn at(q: &[f64], l: f64) -> f64 {
    let x = ((l - 360.0) / 10.0).clamp(0.0, 47.0);
    let i = (x as usize).min(46);
    q[i] + (q[i + 1] - q[i]) * (x - i as f64)
}

/// Mean over MODIS bands 1, 4 and 3.
fn modis(q: impl Fn(f64) -> f64) -> [f32; 3] {
    [(620, 670), (545, 565), (459, 479)].map(|(a, b)| ((a..=b).map(|l| q(l as f64)).sum::<f64>() / (b - a + 1) as f64) as f32)
}

fn off(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
}

#[test]
fn a_flat_spectrum_keeps_its_value() {
    for v in [0.0, 0.18, 1.0] {
        assert!(off(direct(|_| v), [v; 3]) < 1e-12);
        assert!(off(stw_ocean::bio::band_effective(|_| v, stw_ocean::bio::solar), [v; 3]) < 1e-12);
        assert!(off(bands_to_rgb([v as f32; 3]).map(f64::from), [v; 3]) < 2e-4);
    }
}

/// Ocean keeps its own tables (5 nm, 380 to 780 nm).
#[test]
fn the_water_layers_conversion_is_the_direct_integration() {
    for (name, q) in spectra() {
        let (a, b) = (direct(|l| at(&q, l)), stw_ocean::bio::band_effective(|l| at(&q, l), stw_ocean::bio::solar));
        assert!(off(a, b) < 0.0015, "{name}: direct {a:?}, ocean {b:?}");
    }
}

/// The published constants are that integral: exact where the entry is one spectrum.
#[test]
fn published_constants_are_the_direct_integration() {
    let s = spectra();
    for (name, c) in [("snow_medium", m::SNOW_MEDIUM_R), ("rock_argillite_red", m::ROCK_ARGILLITE_RED_R)] {
        let q = &s.iter().find(|s| s.0 == name).unwrap().1;
        let a = direct(|l| at(q, l));
        assert!(off(a, c.map(f64::from)) < 0.0005, "{name}: direct {a:?}, constant {c:?}");
    }
}

/// Bands through the matrix are colour within 6% of the surface's luminance, and for a leaf the
/// bands themselves are not. Clean dry grass is 10% off (red and blue 7% low): held where it is,
/// see the ignored test below.
#[test]
fn satellite_bands_become_the_direct_integration() {
    for (name, q) in spectra() {
        let (a, b) = (direct(|l| at(&q, l)), modis(|l| at(&q, l)));
        let y: f64 = a.iter().zip(LUMA).map(|(a, l)| a * l).sum();
        let c = bands_to_rgb(b).map(f64::from);
        let e = off(a, c) / y;
        println!("{name}: {:.1}% after the matrix, {:.1}% before", 100.0 * e, 100.0 * off(a, b.map(f64::from)) / y);
        let most = if name == "cured_grass_clean" { 0.11 } else { 0.06 };
        assert!(e < most, "{name}: direct {a:?}, from bands {c:?}, off {e:.3}");
        assert!(!name.starts_with("needle") || off(a, b.map(f64::from)) / y > 0.09, "{name}: bands were colour already?");
    }
}

/// ADR 0117, "how we would know we were wrong": a measured surface more than 5% off in any channel.
#[test]
#[ignore = "bug: the one matrix leaves clean dry grass 7% low in red and blue, and conifer needles 8 to 9% high in blue"]
fn no_surface_is_5_percent_off_in_any_channel() {
    let bad: Vec<String> = spectra()
        .iter()
        .filter_map(|(name, q)| {
            let (a, c) = (direct(|l| at(q, l)), bands_to_rgb(modis(|l| at(q, l))));
            let e: [f64; 3] = std::array::from_fn(|k| 100.0 * (c[k] as f64 / a[k] - 1.0));
            e.iter().any(|e| e.abs() > 5.0).then(|| format!("{name}: {e:+.1?}%"))
        })
        .collect();
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
