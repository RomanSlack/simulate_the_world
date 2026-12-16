//! Dumps the Sun model of `celestial-0004` as JSON on stdout: per-channel
//! irradiance at 1 au, the Rec.709 radiance polynomials in mu, the luminance
//! of the disc, the spectrum on a 1 nm grid (300 to 1,100 nm) and limb
//! darkening profiles at 450, 550 and 650 nm. Plotted by `tools/plot_sun.py`.
//!
//! Optional argument: a two-column file (nm, mW m^-2 nm^-1) of another solar
//! spectrum to convert with the same convention (cross-check against the
//! atmosphere's Kurucz 5 nm reference), reported as `other_rgb_1au`.
//!
//! Usage: cargo run --release -p stw-celestial --bin celestial-sun [kurucz.dat] > sun.json

use stw_celestial::solar::{limb_darkening, sun_disc, sun_total_irradiance_1au};
use stw_celestial::spectral::{cie_1931_2deg, rec709_to_photometric, xyz_to_rec709};
use stw_celestial::sun_spectral_irradiance;

fn list(v: impl IntoIterator<Item = f64>) -> String {
    let s: Vec<String> = v.into_iter().map(|x| format!("{x:.6e}")).collect();
    format!("[{}]", s.join(","))
}

fn main() {
    let disc = sun_disc();
    let centre = disc.radiance(1.0);
    let mus: Vec<f64> = (0..=100).map(|i| i as f64 / 100.0).collect();
    let mut out = vec![
        format!("\"total_1au\":{:.4}", sun_total_irradiance_1au()),
        format!("\"irradiance_1au_rgb\":{}", list(disc.irradiance_1au)),
        format!(
            "\"illuminance_1au_lx\":{:.1}",
            rec709_to_photometric(disc.irradiance_1au)
        ),
        format!(
            "\"centre_luminance_cd_m2\":{:.6e}",
            rec709_to_photometric(centre)
        ),
        format!(
            "\"radiance_coeffs\":[{}]",
            disc.radiance_coeffs.map(list).join(",")
        ),
        format!("\"mu\":{}", list(mus.iter().copied())),
    ];
    for l in [450.0, 550.0, 650.0] {
        out.push(format!(
            "\"ld_{l}\":{}",
            list(mus.iter().map(|&m| limb_darkening(l, m)))
        ));
    }
    let wl: Vec<f64> = (300..1100).map(|l| l as f64 + 0.5).collect();
    out.push(format!("\"wl\":{}", list(wl.iter().copied())));
    out.push(format!(
        "\"spectrum\":{}",
        list(wl.iter().map(|&l| sun_spectral_irradiance(l)))
    ));
    if let Some(path) = std::env::args().nth(1) {
        // Rectangle rule at the file's own samples (5 nm for the atmosphere file).
        let text = std::fs::read_to_string(path).expect("read spectrum");
        let rows: Vec<(f64, f64)> = text
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .map(|l| {
                let mut it = l.split_whitespace().map(|x| x.parse::<f64>().unwrap());
                (it.next().unwrap(), it.next().unwrap() * 1e-3)
            })
            .collect();
        let step = rows[1].0 - rows[0].0;
        let mut xyz = [0.0; 3];
        for (l, e) in &rows {
            let c = cie_1931_2deg(*l);
            for k in 0..3 {
                xyz[k] += e * c[k] * step;
            }
        }
        out.push(format!("\"other_rgb_1au\":{}", list(xyz_to_rec709(xyz))));
        // The same 5 nm rectangle rule applied to HSRS, to separate the
        // spectrum difference from the integration-rule difference.
        let mut xyz = [0.0; 3];
        for (l, _) in &rows {
            let n = step as usize;
            let mean = (0..n)
                .map(|i| sun_spectral_irradiance(l - step / 2.0 + i as f64 + 0.5))
                .sum::<f64>()
                / n as f64;
            let c = cie_1931_2deg(*l);
            for k in 0..3 {
                xyz[k] += mean * c[k] * step;
            }
        }
        out.push(format!(
            "\"hsrs_same_rule_rgb_1au\":{}",
            list(xyz_to_rec709(xyz))
        ));
    }
    println!("{{{}}}", out.join(",\n"));
}
