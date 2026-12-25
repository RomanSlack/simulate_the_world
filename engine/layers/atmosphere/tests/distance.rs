//! Haze over distance against measurements (docs/research/air/air-distance.md): the ground
//! extinction and its change with height at the IMPROVE sites, the contrast that a dark
//! forested ridge and a bright rock face keep against the sky behind them, and the limit
//! where a far object turns into that sky. CPU only.
//! `cargo test -p stw-atmosphere --test distance -- --nocapture` prints the tables.

use std::f64::consts::PI;
use std::sync::OnceLock;
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::model::{Luts, Model, Rgb, aerial_perspective, build_multiscatter_lut, build_transmittance_lut, dot, sky_radiance};

/// IMPROVE aerosol extinction at 550 nm (1/Mm; total less Rayleigh) in June and July 2015 to
/// 2025, on days when AERONET NEON_ONAQ had AOD550 0.04 to 0.06 (mean 0.050):
/// site, height above sea level (m), quartiles.
const IMPROVE_JUNE_JULY: [(&str, f64, [f64; 3]); 7] = [
    ("ZICA1", 1215.0, [10.7, 12.3, 14.5]),
    ("CANY1", 1798.0, [7.6, 8.8, 9.8]),
    ("JARB1", 1869.0, [9.6, 12.6, 16.4]),
    ("CAPI1", 1896.0, [9.4, 10.5, 12.1]),
    ("GRBA1", 2066.0, [8.1, 10.1, 11.6]),
    ("MEVE1", 2172.0, [7.8, 9.4, 11.4]),
    ("BRCA1", 2481.0, [9.0, 10.5, 12.5]),
];
/// Range of the seven site medians.
const GROUND_RANGE: [f64; 2] = [8.8, 12.6];

/// Reflectance in linear Rec.709 (docs/research/measured-optics.md): `canopy_douglas_fir`,
/// `rock_quartzite_grey`.
const FOREST: Rgb = [0.031, 0.030, 0.018];
const ROCK: Rgb = [0.377, 0.330, 0.281];

const EYE_M: f64 = 1.7;
const DISTANCES_KM: [f64; 7] = [1.0, 3.0, 5.0, 10.0, 20.0, 40.0, 80.0];

/// Valley View hour, 2012-06-25 21:00 UTC: sun 64.4 deg high, 40 deg west of south.
const SUN_EL: f64 = 64.4;
const SUN_AZ: f64 = 220.0;

struct Air {
    m: Model,
    luts: Luts,
    e_sky: Rgb,
}

/// x east, y north, z up.
fn dir(az: f64, el: f64) -> [f64; 3] {
    let (a, e) = (az.to_radians(), el.to_radians());
    [a.sin() * e.cos(), a.cos() * e.cos(), e.sin()]
}

impl Air {
    fn new(p: &AtmosphereParams) -> Self {
        let m = Model::new(p);
        let transmittance = build_transmittance_lut(p, 256, 64, 200);
        let (multiscatter, multiscatter_albedo) = build_multiscatter_lut(p, &transmittance, 32, 16, 8, 32);
        let luts = Luts { transmittance, multiscatter, multiscatter_albedo };
        let mut air = Self { m, luts, e_sky: [0.0; 3] };
        // sky irradiance on level ground, 12 x 24 directions
        for i in 0..12 {
            for j in 0..24 {
                let mu = (i as f64 + 0.5) / 12.0;
                let l = air.sky(dir(15.0 * j as f64, mu.asin().to_degrees()), 48);
                for (e, l) in air.e_sky.iter_mut().zip(l) {
                    *e += l * mu * 2.0 * PI / (12.0 * 24.0);
                }
            }
        }
        air
    }

    fn eye(&self) -> [f64; 3] {
        [0.0, 0.0, self.m.bottom + EYE_M]
    }

    fn sky(&self, view: [f64; 3], steps: usize) -> Rgb {
        sky_radiance(&self.m, &self.luts, self.eye(), view, dir(SUN_AZ, SUN_EL), steps)
    }

    /// Aerosol extinction (1/Mm, 550 nm) at `h` m above the valley floor.
    fn haze(&self, h: f64) -> f64 {
        1e6 * self.m.mie_ext[1] * self.m.densities(h)[1]
    }

    /// Radiance of a slope of reflectance `rho`, 35 deg steep and facing the eye, at the
    /// valley floor's light, for a view towards azimuth `az`.
    fn slope(&self, rho: Rgb, az: f64) -> Rgb {
        let sun = dir(SUN_AZ, SUN_EL);
        let t = self.luts.sun_transmittance(&self.m, self.m.bottom + 1.0, sun[2]);
        let cos_i = dot(dir(az + 180.0, 55.0), sun).max(0.0);
        [0, 1, 2].map(|c| rho[c] / PI * (t[c] * cos_i + self.e_sky[c]))
    }

    /// Contrast (L - sky) / sky of an object of radiance `l0`, `d_km` away along `view`.
    fn contrast(&self, l0: Rgb, view: [f64; 3], d_km: f64) -> Rgb {
        let (l, t) = aerial_perspective(&self.m, &self.luts, self.eye(), view, dir(SUN_AZ, SUN_EL), d_km * 1e3, 400);
        let sky = self.sky(view, 800);
        [0, 1, 2].map(|c| (l0[c] * t[c] + l[c]) / sky[c] - 1.0)
    }
}

fn clean_summer() -> &'static Air {
    static AIR: OnceLock<Air> = OnceLock::new();
    AIR.get_or_init(|| Air::new(&AtmosphereParams::natural_present_slc_clean_summer()))
}

/// The preset's haze with `ground` Mm^-1 at the valley floor instead of its own.
fn with_ground(ground: f64) -> AtmosphereParams {
    let p = AtmosphereParams::natural_present_slc_clean_summer();
    let k = (ground * 1e-6 / p.mie_extinction[1] as f64) as f32;
    AtmosphereParams { mie_scattering: p.mie_scattering.map(|x| x * k), mie_extinction: p.mie_extinction.map(|x| x * k), ..p }
}

#[test]
fn ground_haze_matches_improve() {
    let air = clean_summer();
    let ground = air.haze(0.0);
    assert!((GROUND_RANGE[0]..=GROUND_RANGE[1]).contains(&ground), "aerosol extinction at the floor {ground:.1}, measured {GROUND_RANGE:?} 1/Mm");
    // By height (Zion's 1,215 m reads the floor): inside the site medians' range at every site's
    // height, and inside the site's own quartiles at all but one (sites differ by region too).
    let mut outside = Vec::new();
    for (site, alt, [lo, mid, hi]) in IMPROVE_JUNE_JULY {
        let b = air.haze((alt - air.m.ground_alt).max(0.0));
        println!("{site} {alt} m: engine {b:.1}, measured {lo} / {mid} / {hi} 1/Mm");
        assert!((GROUND_RANGE[0]..=GROUND_RANGE[1]).contains(&b), "{b:.1} at {alt} m, measured {GROUND_RANGE:?} 1/Mm");
        if !(lo - 0.1..=hi).contains(&b) {
            outside.push(site);
        }
    }
    assert!(outside.len() <= 1, "outside the quartiles of {outside:?}");
}

#[test]
fn haze_column_is_unchanged() {
    let column = |p: &AtmosphereParams| {
        let m = Model::new(p);
        m.mie_ext[1] * m.optical_depth_and_aerosol(m.bottom, 1.0, m.top - m.bottom, 20_000).1
    };
    let base = AtmosphereParams::natural_present_slc().with_aod550(0.05);
    let (was, now) = (column(&base), column(&AtmosphereParams::natural_present_slc_clean_summer()));
    assert!((now / was - 1.0).abs() < 1e-3 && (now - 0.05).abs() < 1e-4, "column {was} -> {now}");
    // the free air above the stirred layer keeps its haze
    let at = |p: &AtmosphereParams, h: f64| { let m = Model::new(p); m.mie_ext[1] * m.densities(h)[1] };
    for h in [6e3, 12e3, 25e3] {
        let r = at(&AtmosphereParams::natural_present_slc_clean_summer(), h) / at(&base, h);
        assert!((r - 1.0).abs() < 1e-4, "free air at {h} m changed by {r}");
    }
}

/// Contrast on a level path at the valley floor: the engine's lies inside the contrasts that
/// the lowest and the highest site median give, per channel, at every distance.
#[test]
fn contrast_by_distance_matches_measured_extinction() {
    let engine = clean_summer();
    let [clear, hazy] = GROUND_RANGE.map(|b| Air::new(&with_ground(b)));
    let opac = Air::new(&AtmosphereParams { density_profile: AtmosphereParams::natural_present_slc().density_profile, ..with_ground(19.64) });
    let view = dir(265.0, 0.0);
    for (name, rho) in [("black", [0.0; 3]), ("forest", FOREST), ("rock", ROCK)] {
        for d in DISTANCES_KM {
            let of = |a: &Air| a.contrast(a.slope(rho, 265.0), view, d);
            let (e, c, h, o) = (of(engine), of(&clear), of(&hazy), of(&opac));
            println!("{name:6} {d:4} km  engine {e:6.3?}  measured {c:6.3?} to {h:6.3?}  OPAC profile {o:6.3?}");
            for i in 0..3 {
                let (lo, hi) = (c[i].min(h[i]), c[i].max(h[i]));
                assert!(e[i] >= lo - 0.005 && e[i] <= hi + 0.005, "{name} {d} km channel {i}: {} not in {lo}..{hi}", e[i]);
            }
        }
    }
}

/// The ranges seen from the valley stand (40.7012 N 111.8588 W): name, azimuth (deg),
/// distance (km), crest height above the valley floor (m).
const RANGES: [(&str, f64, f64, f64); 4] = [
    ("Mount Olympus", 124.0, 8.9, 1451.0),
    ("Oquirrh, Farnsworth Peak", 261.0, 29.2, 1463.0),
    ("Oquirrh, Flat Top", 217.0, 46.0, 1937.0),
    ("Stansbury, Deseret Peak", 247.0, 70.2, 2062.0),
];

#[test]
fn ranges_from_the_valley_stand() {
    let engine = clean_summer();
    let opac = Air::new(&AtmosphereParams { density_profile: AtmosphereParams::natural_present_slc().density_profile, ..with_ground(19.64) });
    let mut last = 1.0;
    for (name, az, d, h) in RANGES {
        // elevation angle of the crest over the sphere
        let (r0, r1, s) = (engine.m.bottom + EYE_M, engine.m.bottom + h, d * 1e3);
        let el = ((r1 * r1 - r0 * r0 - s * s) / (2.0 * r0 * s)).asin().to_degrees();
        for (label, a) in [("engine", engine), ("OPAC profile", &opac)] {
            let (forest, rock) = (a.contrast(a.slope(FOREST, az), dir(az, el), d), a.contrast(a.slope(ROCK, az), dir(az, el), d));
            let t = a.m.optical_depth(r0, el.to_radians().sin(), s, 2000).map(|t| (-t).exp());
            println!("{name} {d} km, {el:.2} deg, {label}: T {t:.3?} forest {forest:.3?} rock {rock:.3?}");
            if label == "engine" {
                assert!(t[1] < last, "{name} is not hazier than the nearer range");
                last = t[1];
                assert!(forest.iter().all(|c| *c < 0.0), "{name}: a forest lighter than the sky");
            }
        }
    }
}

/// A black object turns into the sky behind it: its light only grows with distance and ends
/// at the sky's own radiance.
#[test]
fn far_black_object_becomes_the_sky() {
    let air = clean_summer();
    for el in [0.0, 1.0, 3.0] {
        for az in [40.0, 124.0, 220.0] {
            let view = dir(az, el);
            let top = air.m.distance_to_top(air.m.bottom + EYE_M, el.to_radians().sin()) * 1e-3;
            let mut last = [-1.0; 3];
            for d in [1.0, 10.0, 40.0, 80.0, 160.0, 320.0, 640.0, top] {
                let c = air.contrast([0.0; 3], view, d.min(top));
                for i in 0..3 {
                    assert!(c[i] >= last[i] - 1e-4, "el {el} az {az}: darker at {d} km ({} after {})", c[i], last[i]);
                }
                last = c;
            }
            println!("el {el} az {az}: contrast at the end of the air ({top:.0} km) {last:.4?}");
            assert!(last.iter().all(|c| c.abs() < 0.01), "el {el} az {az}: a step of {last:?} to the sky");
        }
    }
}

/// An object as bright as the sky behind it stays as bright at every distance, except for
/// the light that haze scatters by less than 10 deg: the in-scatter leaves it in the beam
/// (delta-M, ADR 0016) and the transmittance takes it out.
#[test]
fn transmittance_and_inscatter_sum_to_the_sky() {
    let air = clean_summer();
    for (el, az) in [(0.0, 265.0), (1.0, 265.0), (0.0, 40.0)] {
        let sky = air.sky(dir(az, el), 800);
        for d in DISTANCES_KM {
            let c = air.contrast(sky, dir(az, el), d);
            println!("el {el} az {az} {d} km: a sky-bright object reads {c:.4?}");
            assert!(c.iter().all(|c| c.abs() < 0.05), "el {el} az {az} {d} km: {c:?}");
        }
    }
}
