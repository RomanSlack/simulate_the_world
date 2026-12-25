//! Turned leaves through the light, the air and the camera of an autumn day (season-autumn), from
//! CPU code only: sun and sky from `celestial` and `atmosphere`, leaves from the autumn lane's table,
//! exposure, white balance and response from this crate. Per leaf and situation: the display bytes,
//! the channels that clip, and how far the camera moves hue and chroma from the scene's own colour.
//!
//!     cargo run --release -p stw-camera-optics --example autumn_light -- [AOD550] [EV stops off the model meter]

use std::f64::consts::PI;
use stw_atmosphere::lut_pass::{MULTISCATTER_SIZE, MULTISCATTER_STEPS};
use stw_atmosphere::model::{Luts, Model, aerial_perspective, build_multiscatter_lut, build_transmittance_lut, sky_radiance};
use stw_atmosphere::{AtmosphereParams, sun_irradiance_at};
use stw_camera_optics::display::{METER_FRACTION, display_linear, lab_lch, srgb_encode};
use stw_camera_optics::{CameraResponse, Look, pass::agx_display};
use stw_celestial::{EarthOrientation, SkyState, Tt, az_el};

const MOMENTS: [(&str, [u32; 5]); 4] = [
    ("08:30", [2026, 10, 5, 14, 30]),
    ("13:15", [2026, 10, 5, 19, 15]),
    ("18:00", [2026, 10, 6, 0, 0]),
    ("June noon", [2026, 6, 21, 19, 30]),
];
/// Leaves: reflectance and transmittance (swarm/autumn `autumn.slang`: aspen yellow measured, the rest estimated).
const TRANS: [f64; 3] = [0.72, 0.62, 0.45];
const LEAVES: [(&str, [f64; 3]); 7] = [
    ("aspen yellow", [0.510, 0.327, 0.013]),
    ("aspen orange", [0.440, 0.190, 0.020]),
    ("maple red", [0.300, 0.045, 0.028]),
    ("maple orange", [0.400, 0.230, 0.030]),
    ("oak russet", [0.250, 0.095, 0.040]),
    ("oak tan", [0.280, 0.190, 0.070]),
    ("cured grass", [0.221, 0.159, 0.081]),
];
/// Canopies from above at full colour (same table), for the distance.
const CANOPIES: [(&str, [f64; 3]); 3] = [("aspen", [0.0745, 0.0525, 0.0165]), ("maple", [0.0780, 0.0220, 0.0090]), ("oak", [0.1150, 0.0550, 0.0240])];

fn lum(c: [f64; 3]) -> f64 {
    683.0 * (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2])
}
fn dir(el: f64, az: f64) -> [f64; 3] {
    let (e, a) = (el.to_radians(), az.to_radians());
    [e.cos() * a.sin(), e.cos() * a.cos(), e.sin()]
}

fn main() {
    let a: Vec<f64> = std::env::args().skip(1).map(|s| s.parse().expect("number")).collect();
    let (aod, ev) = (a.first().copied().unwrap_or(0.034), a.get(1).copied().unwrap_or(0.0));
    let p = AtmosphereParams { scattering_band: stw_atmosphere::params::SCATTERING_BAND_KURUCZ_REC709, ..AtmosphereParams::natural_present_slc().with_aod550(aod as f32) };
    let mut m = Model::new(&p);
    m.albedo = [0.11, 0.09, 0.06];
    let tr = build_transmittance_lut(&p, 512, 128, 500);
    let [mw, mh] = MULTISCATTER_SIZE;
    let (ms, msa) = build_multiscatter_lut(&p, &tr, mw as usize, mh as usize, 8, MULTISCATTER_STEPS as usize);
    let luts = Luts { transmittance: tr, multiscatter: ms, multiscatter_albedo: msa };
    let (lat, lon) = (40.701214f64.to_radians(), (-111.858794f64).to_radians());
    let eye = stw_planet_shape::geodetic_to_ecef(lat, lon, 1300.0);
    let pos = [0.0, 0.0, m.bottom + 2.0];
    for (name, u) in MOMENTS {
        let t = Tt::from_utc(u[0] as i32, u[1], u[2], u[3], u[4], 0.0);
        let s = SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).unwrap();
        let (az, el) = az_el(lat, lon, eye, eye + s.sun_dir_from(eye));
        let (az, el) = (az.to_degrees(), el.to_degrees());
        let sun = dir(el, az);
        let toa = s.sun_irradiance_toa;
        let sky = |d: [f64; 3]| -> [f64; 3] { let l = sky_radiance(&m, &luts, pos, d, sun, 64); std::array::from_fn(|c| l[c] * toa[c] as f64) };
        let e_sun = sun_irradiance_at(pos, sun, toa, &p).map(f64::from);
        let mut e_sky = [0.0; 3];
        for i in 0..45 {
            let e = 2.0 * i as f64 + 1.0;
            for j in 0..72 {
                let l = sky(dir(e, 5.0 * j as f64 + 2.5));
                let w = e.to_radians().sin() * e.to_radians().cos() * (2f64 * PI / 180.0) * (5f64 * PI / 180.0);
                for c in 0..3 { e_sky[c] += l[c] * w; }
            }
        }
        let level: [f64; 3] = std::array::from_fn(|c| e_sun[c] * sun[2] + e_sky[c]);
        // The engine's scene white balance: the light on a level card is neutral, green gain 1.
        let wb: [f64; 3] = std::array::from_fn(|c| (level[1] / level[c]).clamp(0.0, 9.0));
        // Model meter: a frame half sky at 10 degrees, half land of albedo 0.11 (geometric mean).
        let sky_l = lum(sky(dir(10.0, az + 90.0)));
        let land = lum(std::array::from_fn(|c| [0.13, 0.11, 0.07][c] * level[c] / PI));
        let meter = (sky_l * land).sqrt() * 2f64.powf(-ev);
        let ev100 = (meter * 100.0 / 12.5).log2();
        println!("\n== {name}: sun el {el:.1} az {az:.1}; beam {:.0} lx {e_sun:.1?}; sky {:.0} lx {e_sky:.1?}; diffuse/global {:.3}; beam:sky per channel {:.2?}", lum(e_sun), lum(e_sky), lum(e_sky) / lum(level), [0, 1, 2].map(|c| e_sun[c] / e_sky[c]));
        println!("   wb {wb:.3?}; meter {meter:.0} cd/m2, EV100 {ev100:.2}; sky(10) {sky_l:.0}, land {land:.0}, zenith {:.0} cd/m2", lum(sky(dir(90.0, 0.0))));
        let k = 683.0 * METER_FRACTION as f64 / meter;
        println!("   leaf and light: signal (.681 is white), scene hue | per response: bytes, clipped channels, chroma kept, hue shift (deg)");
        let show = |what: &str, l: [f64; 3]| {
            let sig: [f32; 3] = std::array::from_fn(|c| (k * l[c] * wb[c]) as f32);
            let truth = lab_lch(sig.map(|x| x / METER_FRACTION * 0.18));
            let mut o = format!("   {what:<24} {:.3} {:.3} {:.3} h {:4.0} |", sig[0], sig[1], sig[2], truth[2]);
            let mut put = |n: &str, d: [f32; 3]| {
                let b = d.map(|v| (srgb_encode(v) * 255.0).round() as u32);
                let clip: String = d.iter().zip(["r", "g", "b"]).map(|(v, n)| if *v >= 0.999 { n.to_uppercase() } else if *v < 0.0 { n.to_string() } else { ".".into() }).collect();
                let got = lab_lch(d.map(|v| v.clamp(0.0, 1.0)));
                // chroma is judged at the display's own lightness: the scene colour scaled to it
                let y = stw_camera_optics::display::luma(d.map(|v| v.clamp(0.0, 1.0))) / stw_camera_optics::display::luma(sig).max(1e-9);
                let same = lab_lch(sig.map(|x| x * y));
                let dh = (got[2] - same[2] + 540.0).rem_euclid(360.0) - 180.0;
                o += &format!(" {n} {:3} {:3} {:3} {clip} {:.2} {dh:+4.0} |", b[0], b[1], b[2], got[1] / same[1].max(1e-3));
            };
            put("dorf", display_linear(sig, CameraResponse::DorfDigitalMedian, true));
            put("standin", display_linear(sig, CameraResponse::StandIn, true));
            put("phone", display_linear(sig, CameraResponse::PhoneHdrPlus, true));
            put("agx", agx_display(sig.map(|x| x / METER_FRACTION * 0.18), &Look::CINEMATIC));
            println!("{o}");
        };
        for (n, r) in LEAVES {
            let lit = |cr: f64, ct: f64| -> [f64; 3] { std::array::from_fn(|c| (r[c] * cr * e_sun[c] + r[c] * TRANS[c] * ct * e_sun[c] + (r[c] + r[c] * TRANS[c]) * 0.5 * e_sky[c]) / PI) };
            show(&format!("{n}, faces sun"), lit(1.0, 0.0));
            show(&format!("{n}, sun at 60"), lit(0.5, 0.0));
            show(&format!("{n}, backlit"), lit(0.0, 1.0));
            show(&format!("{n}, open shade"), lit(0.0, 0.0));
        }
        for (n, r) in CANOPIES {
            for (km, daz) in [(0.0, 0.0), (3.0, 90.0), (10.0, 90.0), (10.0, 10.0), (20.0, 90.0)] {
                let v = dir(4.0, az + daz);
                let (lin, t) = if km > 0.0 { aerial_perspective(&m, &luts, pos, v, sun, km * 1e3, 128) } else { ([0.0; 3], [1.0; 3]) };
                show(&format!("{n} {km} km az{daz:+}"), std::array::from_fn(|c| r[c] * level[c] / PI * t[c] + lin[c] * toa[c] as f64));
            }
        }
    }
}
