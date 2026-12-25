//! Contrast of light shafts from the CPU model (docs/research/air/air-rays.md), and the error
//! of the froxel sums the shader uses. `cargo run --release -p stw-atmosphere --bin shaft-table`
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::air_shadow::{HeightGrid, Piece, TerrainShade, deficit, pieces, slice_m, terrain_visibility};
use stw_atmosphere::model::{Luts, Model, Rgb, build_multiscatter_lut, build_transmittance_lut, dot};

const Y: Rgb = [0.2126, 0.7152, 0.0722];
fn lum(c: Rgb) -> f64 {
    dot(c, Y)
}
fn dir(el: f64, az: f64) -> [f64; 3] {
    let (e, a) = (el.to_radians(), az.to_radians());
    [e.cos() * a.cos(), e.cos() * a.sin(), e.sin()]
}

struct Air {
    m: Model,
    l: Luts,
}
fn air(aod: f32) -> Air {
    let clean = AtmosphereParams::natural_present_slc_clean_summer();
    let p = AtmosphereParams { scattering_band: clean.scattering_band, version: clean.version, ..AtmosphereParams::natural_present_slc().with_aod550(aod) };
    let t = build_transmittance_lut(&p, 512, 128, 200);
    let (multiscatter, multiscatter_albedo) = build_multiscatter_lut(&p, &t, 64, 32, 8, 20);
    Air { m: Model::new(&p), l: Luts { transmittance: t, multiscatter, multiscatter_albedo } }
}
fn total(p: &[Piece], ph: Rgb) -> Rgb {
    [0, 1, 2].map(|c| p.iter().map(|p| p.ray[c] + ph[c] * p.mie[c] + p.ms[c]).sum())
}

fn main() {
    let aods = [0.05f32, 0.1, 0.3, 0.8];
    let airs: Vec<Air> = std::thread::scope(|s| aods.map(|a| s.spawn(move || air(a))).map(|h| h.join().unwrap()).into());
    for (a, x) in aods.iter().zip(&airs) {
        // Check of the scaling: vertical aerosol optical depth at 550 nm.
        let r = x.m.bottom + 1.0;
        let (t, d) = x.m.optical_depth_and_aerosol(r, 1.0, x.m.distance_to_top(r, 1.0), 4000);
        println!("AOD asked {a}: aerosol {:.3}, all {:.3}; extinction at the ground {:.4} /km", d * x.m.mie_ext[1], t[1], x.m.medium(1.5).extinction[1] * 1e3);
    }
    println!("\nA. one shadow, 1 km wide, crossed at 10 km, cloud base 2700 m above the ground: % darker than the sky beside it; (against a black slope at 15 km)");
    for (sel, az, vel) in [(45., 0., 4.), (45., 90., 4.), (45., 180., 4.), (12., 0., 4.), (12., 45., 4.), (12., 90., 4.), (12., 180., 4.)] {
        let (v, s) = (dir(vel, az), dir(sel, 0.0));
        let th = dot(v, s).acos();
        print!("sun {sel:>2} deg, view {az:>3} deg from it, scattering angle {:>3.0}:", th.to_degrees());
        for x in &airs {
            let ph = x.m.mie_phase(dot(v, s));
            let mut b: Vec<f64> = (0..=1500).map(|i| i as f64 * 20.0).collect();
            b.extend((1..=200).map(|i| 30_000.0 * (1.0 + i as f64 * 0.1)));
            let r = x.m.bottom + 1.5;
            let top = x.m.distance_to_top(r, v[2]);
            b.retain(|t| *t < top);
            let p = pieces(&x.m, &x.l, [0., 0., r], v, s, &b, 1);
            let d = deficit(&p, ph, 1, |t| if ((t - 10_000.0) * th.sin()).abs() < 500.0 && t * v[2] < 2700.0 { 0.0 } else { 1.0 });
            let slope: Vec<Piece> = p.iter().copied().filter(|p| p.t1 <= 15_000.0).collect();
            let dl = lum(*d.last().unwrap());
            print!("  {:5.2} ({:5.2})", 100.0 * dl / lum(total(&p, ph)), 100.0 * dl / lum(total(&slope, ph)));
        }
        println!();
    }
    println!("\nB. mountain shade: crest 8 deg high at 10 km, sun 5 deg over the plain: % darker than unshaded air");
    let n = 512;
    let g = HeightGrid { n, texel_m: 200.0, h: (0..n * n).map(|i| if ((i % n) as f64 - 255.5) * 200.0 > 10_000.0 { 1400.0 } else { 0.0 }).collect() };
    let sh = TerrainShade::sweep(&g, [1.0, 0.0], 5f64.to_radians(), 6.37e6);
    for (az, els) in [(0.0, [8.5, 10.0, 15.0, 25.0, 40.0]), (90.0, [1.0, 3.0, 5.0, 10.0, 20.0]), (180.0, [0.5, 1.0, 2.0, 5.0, 10.0])] {
        for el in els {
            let (v, s) = (dir(el, az), dir(5.0, 0.0));
            print!("view {az:>3} deg from the sun, {el:>4} deg up:");
            for x in &airs {
                let ph = x.m.mie_phase(dot(v, s));
                let r = x.m.bottom + 1.5;
                let top = x.m.distance_to_top(r, v[2]);
                let mut b: Vec<f64> = (0..=1000).map(|i| i as f64 * 50.0).collect();
                b.extend((1..=200).map(|i| 50_000.0 * (1.0 + i as f64 * 0.05)));
                b.retain(|t| *t < top);
                let p = pieces(&x.m, &x.l, [0., 0., r], v, s, &b, 1);
                let d = deficit(&p, ph, 1, |t| {
                    let (u, w) = ((t * v[0] / 200.0 + 255.5).round(), (t * v[1] / 200.0 + 255.5).round());
                    if !(0.0..=511.0).contains(&u) || !(0.0..=511.0).contains(&w) {
                        return 1.0;
                    }
                    let q = sh.t[w as usize * n + u as usize];
                    terrain_visibility(t * v[2], q[0] as f64, q[1] as f64, 200.0, 5f64.to_radians())
                });
                print!("  {:5.1}", 100.0 * lum(*d.last().unwrap()) / lum(total(&p, ph)));
            }
            println!();
        }
    }
    println!("\nC. froxel sums against 20 m steps, broken cumulus shadows (cells 1 to 3 km, 40% shade): rms error, % of the haze; and the rms of the signal");
    for sub in [1, 2, 4, 8] {
        print!("samples per slice {sub}:");
        for x in &airs {
            let (mut e2, mut s2, mut k) = (0.0, 0.0, 0.0);
            for ray in 0..240 {
                let (az, el) = (ray as f64 * 1.5, 1.0 + (ray % 7) as f64);
                let (v, s) = (dir(el, az), dir(35.0, 10.0));
                let vis = |t: f64| {
                    let h = t * v[2];
                    if h > 2700.0 {
                        return 1.0;
                    }
                    // Slide along the sunlight to the cloud base.
                    let l = (2700.0 - h) / s[2];
                    let (a, b) = ((t * v[0] + l * s[0]) * 1e-3, (t * v[1] + l * s[1]) * 1e-3);
                    let f = (2.1 * a).sin() * (1.7 * b + 0.6 * a).cos() + 0.8 * (1.1 * a - 2.6 * b).sin();
                    (0.5 + 4.0 * (f + 0.25)).clamp(0.0, 1.0)
                };
                let ph = x.m.mie_phase(dot(v, s));
                let r = x.m.bottom + 1.5;
                let b: Vec<f64> = (0..=19).map(slice_m).collect();
                let p = pieces(&x.m, &x.l, [0., 0., r], v, s, &b, 4);
                let fine: Vec<f64> = (0..=(b[19] / 20.0) as usize).map(|i| i as f64 * 20.0).collect();
                let q = pieces(&x.m, &x.l, [0., 0., r], v, s, &fine, 1);
                let a = lum(*deficit(&p, ph, sub, vis).last().unwrap());
                let c = lum(*deficit(&q, ph, 1, vis).last().unwrap());
                let t = lum(total(&q, ph));
                e2 += ((a - c) / t).powi(2);
                s2 += (c / t).powi(2);
                k += 1.0;
            }
            print!("  {:5.2} of {:5.1}", 100.0 * f64::sqrt(e2 / k), 100.0 * f64::sqrt(s2 / k));
        }
        println!();
    }
}
