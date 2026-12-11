//! Writes the data behind the procgen-core gallery charts to
//! `out/procgen-core/` (gitignored): `bias.json` (octave mean per transform
//! and wavelength, 10^6 samples each, same sampling as tests/zero_mean.rs)
//! and `fbm_<name>.f32` (512 x 512 little-endian f32 heights, 4 m spacing,
//! one patch of face 4) for a zero-mean ridged table and for S1's transform.
//! Plot with `layers/procgen-core/tools/plot_report.py`.
//!
//! `cargo run --release -p stw-procgen-core --example procgen_report`

use std::io::Write;
use stw_procgen_core::LayerSeed;
use stw_procgen_core::noise::*;

fn splitmix(x: &mut u64) -> u64 {
    *x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *x;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn main() {
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/procgen-core");
    std::fs::create_dir_all(&out).unwrap();
    let ls = LayerSeed::new(0x4e50_3139_3931_2030, 11, 1, 3);
    let transforms = [
        ("Plain", Transform::Plain),
        ("Ridged", Transform::Ridged),
        ("Billow", Transform::Billow),
        ("RidgedSquared", Transform::RidgedSquared),
        ("S1Ridged (0.55-|n|)", Transform::S1Ridged),
    ];
    let mut json = String::from("{\"samples\":1000000,\"rows\":[");
    for (k, (name, t)) in transforms.iter().enumerate() {
        for (m, w) in [4u32, 16, 26].iter().enumerate() {
            let seeds: Vec<OctaveSeed> = (0..6).map(|f| octave_seed(&ls, f, *w, 0)).collect();
            let mut r = 0x2e40_0006 ^ *w as u64;
            let mut sum = 0.0;
            for _ in 0..1_000_000 {
                let face = (splitmix(&mut r) % 6) as usize;
                let (i, j) = (splitmix(&mut r) as u32, splitmix(&mut r) as u32);
                let n = gnoise_ref(i, j, [0.5, 0.5], *w, seeds[face]).v;
                sum += t.apply(n).0;
            }
            let sep = if k + m == 0 { "" } else { "," };
            json.push_str(&format!(
                "{sep}{{\"transform\":\"{name}\",\"w\":{w},\"mean\":{}}}",
                sum / 1e6
            ));
        }
    }
    json.push_str("]}\n");
    std::fs::write(out.join("bias.json"), json).unwrap();

    // Heightfields: 512 x 512 samples, 2^11 finest units apart (about 4 m),
    // octaves w = 22 (about 8.6 km) down to 12 (about 8 m), amplitude
    // proportional to wavelength from 600 m.
    for (name, t) in [
        ("ridged_zero_mean", Transform::Ridged),
        ("s1_ridged", Transform::S1Ridged),
    ] {
        let table: Vec<OctaveSpec> = (0..11)
            .map(|o| OctaveSpec {
                w: 22 - o,
                amp: 600.0 * 0.5f32.powi(o as i32),
                transform: t,
            })
            .collect();
        let (i0, j0) = (0x0c00_0000u32, 0x4400_0000u32);
        let mut f = std::io::BufWriter::new(
            std::fs::File::create(out.join(format!("fbm_{name}.f32"))).unwrap(),
        );
        for y in 0..512u32 {
            for x in 0..512u32 {
                let p = LatticePoint {
                    face: 4,
                    i: i0 + (x << 11),
                    j: j0 + (y << 11),
                    sub: [0.0; 2],
                };
                let h = fbm_ref(&p, &table, 10, 1.0, &ls, 0).v as f32;
                f.write_all(&h.to_le_bytes()).unwrap();
            }
        }
    }
    println!("wrote {}", out.display());
}
