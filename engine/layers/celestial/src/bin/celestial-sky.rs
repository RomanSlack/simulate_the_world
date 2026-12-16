//! Star-field tools for `celestial-0005`.
//!
//! - `colour-table`: CSV of B-V, colour temperature (K) and Rec.709
//!   irradiance (W m^-2) of a V = 0 star, used by `tools/build_stars.py` so the
//!   Milky Way map and the point stars share one photometric conversion.
//! - `sun-check`: synthetic V, B-V of the TSIS-1 Sun and the Rec.709 error of
//!   the blackbody method on it.
//! - `render STARS.bin MILKYWAY.f32 OUT.f32 SIZE YEAR MONTH DAY HOUR MIN`:
//!   all-sky fisheye (zenith at the centre, azimuthal equidistant, north up,
//!   east left as seen from below) over Twin Peaks at a UTC instant, in
//!   absolute radiance (W m^-2 sr^-1 per Rec.709 channel) outside the
//!   atmosphere, written as raw little-endian f32 RGB. Stars brighter than
//!   V = 8 are splatted with a Gaussian of 0.7 px sigma that keeps each star's
//!   energy; the Milky Way map (HEALPix order 8, nested, written by
//!   `build_stars.py`) adds everything fainter.

use std::f64::consts::FRAC_PI_2;

use glam::DVec3;
use stw_celestial::spectral::integrate_rec709;
use stw_celestial::stars::{
    SUN_BV, SUN_V, colour_temperature, healpix_nest, parse_catalog, planck, star_irradiance_rec709,
    synthetic_v_bv,
};
use stw_celestial::{EarthOrientation, SkyState, Tt, sun_spectral_irradiance};
use stw_planet_shape::{enu_basis, normal_from_geodetic};

/// Twin Peaks (Wasatch), the Dive's landing site.
const LAT_DEG: f64 = 40.659;
const LON_DEG: f64 = -111.660;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("colour-table") => colour_table(),
        Some("sun-check") => sun_check(),
        Some("render") => render(&args[2..]),
        _ => eprintln!("usage: celestial-sky colour-table | sun-check | render ..."),
    }
}

fn colour_table() {
    println!("bv,temp_k,r,g,b");
    for i in 0..=350 {
        let bv = -0.5 + i as f64 * 0.01;
        let rgb = star_irradiance_rec709(0.0, bv);
        println!(
            "{bv:.2},{:.1},{:.6e},{:.6e},{:.6e}",
            colour_temperature(bv),
            rgb[0],
            rgb[1],
            rgb[2]
        );
    }
}

fn sun_check() {
    let (v, bv) = synthetic_v_bv(sun_spectral_irradiance);
    let truth = integrate_rec709(sun_spectral_irradiance);
    let model = star_irradiance_rec709(SUN_V, SUN_BV);
    let t = colour_temperature(SUN_BV);
    println!("sun synthetic V {v:.4} B-V {bv:.4}; colour temperature {t:.0} K");
    for c in 0..3 {
        println!(
            "channel {c}: TSIS {:.3} W/m^2, blackbody model {:.3} ({:+.2}%)",
            truth[c],
            model[c],
            (model[c] / truth[c] - 1.0) * 100.0
        );
    }
    // Planck sanity: Wien peak of 5772 K near 502 nm.
    let peak = (300..900)
        .max_by(|a, b| planck(*a as f64, 5772.0).total_cmp(&planck(*b as f64, 5772.0)))
        .unwrap();
    println!("planck 5772 K peak {peak} nm");
}

fn render(a: &[String]) {
    let stars_path = &a[0];
    let mw_path = &a[1];
    let out_path = &a[2];
    let size: usize = a[3].parse().unwrap();
    let n: Vec<u32> = a[4..9].iter().map(|s| s.parse().unwrap()).collect();
    let t = Tt::from_utc(n[0] as i32, n[1], n[2], n[3], n[4], 0.0);
    let sky = SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1)
    });
    let epoch_jd = t.jd_tt();
    let (lat, lon) = (LAT_DEG.to_radians(), LON_DEG.to_radians());
    // Columns of enu: east, north, up in ECEF.
    let enu = enu_basis(normal_from_geodetic(lat, lon));
    let to_enu = enu.transpose();

    // Fisheye: radius = zenith angle / 90 deg * half size. North up; east to
    // the left (looking up at the sky).
    let half = size as f64 / 2.0;
    let px_rad = FRAC_PI_2 / half; // radians per pixel at the centre
    let mut img = vec![[0.0f64; 3]; size * size];

    // Milky Way: HEALPix order 8 nested, f32 RGB radiance per pixel (ICRS).
    let mw_bytes = std::fs::read(mw_path).expect("milky way map");
    let mw: Vec<f32> = mw_bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    assert_eq!(mw.len(), 12 * 4usize.pow(8) * 3, "order-8 RGB map");
    let ecef_to_icrs = sky.icrs_to_ecef.transpose();
    for y in 0..size {
        for x in 0..size {
            let dx = (half - (x as f64 + 0.5)) / half; // +east to the left
            let dy = (half - (y as f64 + 0.5)) / half; // +north up
            let r = dx.hypot(dy);
            if r > 1.0 {
                continue;
            }
            let za = r * FRAC_PI_2;
            let az = dx.atan2(dy);
            let local = DVec3::new(za.sin() * az.sin(), za.sin() * az.cos(), za.cos());
            let ecef = enu * local;
            // Undo aberration to first order for the map lookup (20 arcsec;
            // the map is 13.7 arcmin per pixel).
            let icrs = (ecef_to_icrs * (ecef - sky.aberration_ecef)).normalize();
            let p = healpix_nest(8, icrs) as usize;
            img[y * size + x] = [mw[3 * p] as f64, mw[3 * p + 1] as f64, mw[3 * p + 2] as f64];
        }
    }

    // Stars: Gaussian splat, energy preserving. Irradiance E (W/m^2) spread
    // over the pixel footprint; radiance = E * weight / pixel solid angle.
    let stars = parse_catalog(&std::fs::read(stars_path).expect("stars")).unwrap();
    let sigma = 0.7;
    let mut drawn = 0usize;
    let mut sum_e = [0.0f64; 3];
    let mut phot_sq = 0.0;
    for s in &stars {
        if s.v >= 8.0 {
            continue;
        }
        let d = to_enu * sky.star_dir_ecef(s.dir_at(epoch_jd));
        if d.z <= 0.0 {
            continue;
        }
        let za = d.z.clamp(-1.0, 1.0).acos();
        let az = d.x.atan2(d.y);
        let r = za / FRAC_PI_2 * half;
        let cx = half - r * az.sin();
        let cy = half - r * az.cos();
        let e = s.irradiance_rec709();
        // Solid angle per pixel in an azimuthal equidistant map at radius r:
        // (px_rad)^2 * sin(za)/za.
        let sa = px_rad * px_rad * if za > 1e-6 { za.sin() / za } else { 1.0 };
        let (x0, y0) = (cx.floor() as i64 - 2, cy.floor() as i64 - 2);
        let mut wsum = 0.0;
        let mut ws = [[0.0f64; 5]; 5];
        for (j, row) in ws.iter_mut().enumerate() {
            for (i, w) in row.iter_mut().enumerate() {
                let px = (x0 + i as i64) as f64 + 0.5 - cx;
                let py = (y0 + j as i64) as f64 + 0.5 - cy;
                *w = (-(px * px + py * py) / (2.0 * sigma * sigma)).exp();
                wsum += *w;
            }
        }
        let mut deposited = 0.0;
        for (j, row) in ws.iter().enumerate() {
            for (i, w) in row.iter().enumerate() {
                let (xx, yy) = (x0 + i as i64, y0 + j as i64);
                if xx < 0 || yy < 0 || xx >= size as i64 || yy >= size as i64 {
                    continue;
                }
                let px = &mut img[yy as usize * size + xx as usize];
                for c in 0..3 {
                    px[c] += e[c] * w / wsum / sa;
                }
                // Energy check with this pixel's own solid angle.
                let pr = ((xx as f64 + 0.5 - half).hypot(yy as f64 + 0.5 - half)) * px_rad;
                let sa_px = px_rad * px_rad * if pr > 1e-6 { pr.sin() / pr } else { 1.0 };
                deposited += w / wsum / sa * sa_px;
            }
        }
        phot_sq += (2.5 * deposited.log10()).powi(2);
        for c in 0..3 {
            sum_e[c] += e[c];
        }
        drawn += 1;
    }
    eprintln!(
        "{}: {} catalogue stars, {drawn} above the horizon drawn as points (V < 8); their summed irradiance {:?} W/m^2; \
         celestial.star_photometry_err (splat energy vs catalogue) {:.2e} mag RMS",
        out_path,
        stars.len(),
        sum_e,
        (phot_sq / drawn.max(1) as f64).sqrt()
    );
    let mut bytes = Vec::with_capacity(size * size * 12);
    for p in &img {
        for c in p {
            bytes.extend_from_slice(&(*c as f32).to_le_bytes());
        }
    }
    std::fs::write(out_path, bytes).expect("write");
}
