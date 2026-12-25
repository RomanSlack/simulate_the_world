//! The light the engine makes at one moment, from its CPU code only (hour-1000): sun height
//! (`celestial`), sun on a surface facing it, sky radiance over the dome, and both on a
//! level surface and on four walls. Prints JSON; compared with measurements in
//! docs/research/light/hour-1000.md.
//!
//!     hour-light YYYY-MM-DDTHH:MM [LAT LON HEIGHT_M AOD550 ALBEDO]
//!     hour-light el=41.1 [...]     # any sun elevation at due south, 1 AU
//!     ... opac     # the aerosol phase function of OPAC instead of the measured one
//!
//! Defaults: Salt Lake valley floor, 1,300 m, AOD 0.050 (Natural Present clean summer),
//! albedo 0.2. Sky: the shipping LUT sizes and steps, sampled with 64 steps per ray. The
//! radiances are linear Rec.709 (W m^-2 sr^-1 per channel); `lm`, `cd`: 683 x luminance.

use rayon::prelude::*;
use std::f64::consts::PI;
use stw_atmosphere::lut_pass::{MULTISCATTER_DIRS, MULTISCATTER_SIZE, MULTISCATTER_STEPS, TRANSMITTANCE_SIZE, TRANSMITTANCE_STEPS};
use stw_atmosphere::model::{Luts, Model, aerial_perspective, build_multiscatter_lut, build_transmittance_lut, dot, sky_radiance};
use stw_atmosphere::phase_table::OPAC_CONTINENTAL_CLEAN;
use stw_atmosphere::{AtmosphereParams, sun_irradiance_at};
use stw_celestial::time::{EarthOrientation, Tt};

fn lum(c: [f64; 3]) -> f64 {
    683.0 * (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2])
}

fn dir(el_deg: f64, az_deg: f64) -> [f64; 3] {
    let (e, a) = (el_deg.to_radians(), az_deg.to_radians());
    [e.cos() * a.sin(), e.cos() * a.cos(), e.sin()] // x east, y north, z up
}

fn main() {
    let (opts, a): (Vec<String>, Vec<String>) = std::env::args().skip(1).partition(|s| s == "opac");
    let num = |i: usize, d: f64| a.get(i).map_or(d, |s| s.parse().unwrap_or_else(|_| panic!("not a number: {s}")));
    let (lat, lon, h, aod, albedo) = (num(1, 40.7012), num(2, -111.8588), num(3, 1300.0), num(4, 0.050), num(5, 0.2));
    let when = a.first().expect("hour-light YYYY-MM-DDTHH:MM | el=DEG");
    let (el, az, toa) = if let Some(e) = when.strip_prefix("el=") {
        (e.parse().unwrap(), 180.0, stw_celestial::solar::sun_disc().irradiance_at(stw_celestial::AU_M).map(|x| x as f32))
    } else {
        let v: Vec<u32> = when.split(['-', 'T', ':']).map(|s| s.parse().expect("date")).collect();
        let t = Tt::from_utc(v[0] as i32, v[1], v[2], v[3], v[4], 0.0);
        let s = stw_celestial::SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).unwrap();
        let p = stw_planet_shape::ellipsoid::geodetic_to_ecef(lat.to_radians(), lon.to_radians(), h);
        let (az, el) = stw_celestial::az_el(lat.to_radians(), lon.to_radians(), p, p + s.sun_dir_from(p));
        (el.to_degrees(), az.to_degrees(), s.sun_irradiance_toa)
    };
    let sun = dir(el, az);

    let clean = AtmosphereParams::natural_present_slc_clean_summer();
    let p = AtmosphereParams {
        scattering_band: clean.scattering_band,
        mie_phase_table: if opts.is_empty() { clean.mie_phase_table } else { Some(&OPAC_CONTINENTAL_CLEAN) },
        ground_altitude_m: h as f32,
        bottom_radius_m: 6.37e6 + h as f32,
        ..AtmosphereParams::natural_present_slc().with_aod550(aod as f32)
    };
    let mut m = Model::new(&p);
    m.albedo = [albedo; 3];
    let trans = build_transmittance_lut(&p, TRANSMITTANCE_SIZE[0] as usize, TRANSMITTANCE_SIZE[1] as usize, TRANSMITTANCE_STEPS as usize);
    let (ms, msa) = build_multiscatter_lut(&p, &trans, MULTISCATTER_SIZE[0] as usize, MULTISCATTER_SIZE[1] as usize, MULTISCATTER_DIRS as usize, MULTISCATTER_STEPS as usize);
    let luts = Luts { transmittance: trans, multiscatter: ms, multiscatter_albedo: msa };
    let pos = [0.0, 0.0, m.bottom + 2.0];
    let sky = |d: [f64; 3]| -> [f64; 3] {
        let l = sky_radiance(&m, &luts, pos, d, sun, 64);
        [0, 1, 2].map(|c| l[c] * toa[c] as f64)
    };

    // The sphere in 1 degree cells: irradiance on the level surface and on walls facing N, E, S,
    // W from the sky only (`e_sky`), from the sky and the air's own ground below the horizon
    // (`e_all`), and the SH9 projection the engine shades with.
    let normals = [dir(90.0, 0.0), dir(0.0, 0.0), dir(0.0, 90.0), dir(0.0, 180.0), dir(0.0, 270.0)];
    type Sums = ([[f64; 3]; 5], [[f64; 3]; 5], [[f64; 3]; 9]);
    let zero: Sums = ([[0.0; 3]; 5], [[0.0; 3]; 5], [[0.0; 3]; 9]);
    let (e_sky, e_all, sh) = (-90..90)
        .into_par_iter()
        .map(|i| {
            let e = i as f64 + 0.5;
            let dw = e.to_radians().cos() * (PI / 180.0) * (PI / 180.0);
            let mut o = zero;
            for j in 0..360 {
                let d = dir(e, j as f64 + 0.5);
                let l = sky(d);
                let b = stw_atmosphere::sh9::basis(d);
                for (c, &lc) in l.iter().enumerate() {
                    for (n, nv) in normals.iter().enumerate() {
                        let x = lc * dot(d, *nv).max(0.0) * dw;
                        o.1[n][c] += x;
                        o.0[n][c] += if e > 0.0 { x } else { 0.0 };
                    }
                    for (k, bk) in b.iter().enumerate() {
                        o.2[k][c] += lc * bk * dw;
                    }
                }
            }
            o
        })
        .reduce(|| zero, |a, b| {
            let mut o = a;
            for c in 0..3 {
                for n in 0..5 {
                    o.0[n][c] += b.0[n][c];
                    o.1[n][c] += b.1[n][c];
                }
                for k in 0..9 {
                    o.2[k][c] += b.2[k][c];
                }
            }
            o
        });
    let sh = sh.map(|v| v.map(|x| x as f32));
    let dni = sun_irradiance_at(pos, sun, toa, &p).map(f64::from);
    let ghi = [0, 1, 2].map(|c| dni[c] * sun[2] + e_sky[0][c]);
    println!("{{\"when\": \"{when}\", \"sun_el\": {el:.3}, \"sun_az\": {az:.3}, \"aod550\": {aod}, \"albedo\": {albedo}, \"height_m\": {h},");
    println!(" \"toa_rgb\": {toa:?}, \"dni_rgb\": {dni:.3?}, \"dni_lm\": {:.0},", lum(dni));
    for (n, (nv, name)) in normals.iter().zip(["up", "north", "east", "south", "west"]).enumerate() {
        let direct = dni.map(|x| x * dot(*nv, sun).max(0.0));
        // Walls also see half the ground: Lambertian, lit by sun and sky.
        let ground = if n == 0 { [0.0; 3] } else { ghi.map(|x| x * albedo * 0.5) };
        println!(
            " \"{name}\": {{\"direct_lm\": {:.0}, \"sky_lm\": {:.0}, \"ground_lm\": {:.0}, \"all_lm\": {:.0}, \"sh9_lm\": {:.0}, \"direct_rgb\": {direct:.3?}, \"sky_rgb\": {:.3?}}},",
            lum(direct),
            lum(e_sky[n]),
            lum(ground),
            lum(e_all[n]),
            lum(stw_atmosphere::sh9::irradiance(&sh, *nv)),
            e_sky[n]
        );
    }
    // Four heights (those of the Kider 2013 sky scans), every 15 degrees away from the sun
    // (the sky is symmetric), then the profile through sun and antisun.
    let row = |e: f64, daz: f64| {
        let l = sky(dir(e, az + daz));
        format!("[{e}, {daz}, {:.1}, {:.4}, {:.4}, {:.4}]", lum(l), l[0], l[1], l[2])
    };
    let table: Vec<String> = [12.1151, 33.749, 53.3665, 71.9187].iter().flat_map(|&e| (0..13).map(move |k| (e, k as f64 * 15.0))).map(|(e, d)| row(e, d)).collect();
    println!(" \"zenith\": {},\n \"dome\": [{}],", row(90.0, 0.0), table.join(", "));
    let prof: Vec<String> = (0..60).map(|i| 1.5 + 3.0 * i as f64).map(|t| if t <= 90.0 { row(t, 0.0) } else { row(180.0 - t, 180.0) }).collect();
    println!(" \"profile\": [{}],", prof.join(", "));
    // The ring at the sun's own height, at the azimuths of an AERONET almucantar scan.
    let ring = [3.0, 3.5, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0, 20.0, 25.0, 30.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0, 100.0, 120.0, 140.0, 160.0, 180.0];
    let ring: Vec<String> = ring.iter().map(|&d| row(el, d)).collect();
    println!(" \"almucantar\": [{}],", ring.join(", "));
    // Light the air adds in front of a slope: level path from 300 m above the ground.
    let eye = [0.0, 0.0, m.bottom + 300.0];
    let haze: Vec<String> = [10e3, 30e3]
        .iter()
        .flat_map(|&s| [0.0, 5.0, 10.0, 20.0, 45.0, 90.0, 180.0].map(|d| (s, d)))
        .map(|(s, d)| {
            let (l, _) = aerial_perspective(&m, &luts, eye, dir(0.0, az + d), sun, s, 64);
            let l = [0, 1, 2].map(|c| l[c] * toa[c] as f64);
            format!("[{s}, {d}, {:.1}, {:.4}, {:.4}, {:.4}]", lum(l), l[0], l[1], l[2])
        })
        .collect();
    println!(" \"haze\": [{}]}}", haze.join(", "));
}
