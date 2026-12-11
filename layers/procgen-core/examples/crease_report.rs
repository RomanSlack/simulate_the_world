//! Lattice-crease metric `procgen-core/lattice_crease` and the data behind the
//! before/after crease hillshade (procgen-core-0007).
//!
//! Gradient noise has less variance on its lattice lines, so a ridged octave
//! (E|n| - |n|) is higher on average along them: a faint ridge on every
//! lattice line. With one shared origin, the lines of octave w are also lines
//! of every finer octave and the ridges stack. A coordinate x = odd * 2^k sits
//! on the lattice lines of every octave with w <= k on an origin-aligned
//! lattice, and only of octave w = k + 1 on the half-offset (dual) lattice.
//!
//! Metric: for each k, the mean second difference of the summed height across
//! x (step 2^9 units) at 20,000 points with x = odd * 2^k (y random), divided
//! by the rms second difference at random points; then the max over k of the
//! absolute value. Same for y; the larger is reported. Table: 11 ridged
//! octaves, w = 22 to 12, amplitude 600 m halving per octave (gallery 91).
//!
//! `cargo run --release -p stw-procgen-core --example crease_report -- <tag>`
//! writes `out/procgen-core/crease_<tag>.json` and `hf_<tag>.f32` (512 x 512
//! heights, 2^11 units apart, the gallery 91 patch of face 4).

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

fn table() -> Vec<OctaveSpec> {
    (0..11)
        .map(|o| OctaveSpec {
            w: 22 - o,
            amp: 600.0 * 0.5f32.powi(o as i32),
            transform: Transform::Ridged,
        })
        .collect()
}

fn h(ls: &LayerSeed, face: u8, i: u32, j: u32) -> f64 {
    let p = LatticePoint {
        face,
        i,
        j,
        sub: [0.0; 2],
    };
    fbm_ref(&p, &table(), 10, 1.0, ls, 0).v
}

fn main() {
    let tag = std::env::args().nth(1).unwrap_or_else(|| "current".into());
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/procgen-core");
    std::fs::create_dir_all(&out).unwrap();
    let ls = LayerSeed::new(0x4e50_3139_3931_2030, 11, 1, 3);
    const STEP: u32 = 1 << 9;
    const N: usize = 20_000;
    let lo = 1u32 << 26;
    let mut r = 0x0c4e_a5e5u64;
    // second difference across axis `ax` at (face, x, y)
    let d2 = |face: u8, x: u32, y: u32, ax: usize| {
        let at = |dx: i64| {
            let xx = (x as i64 + dx) as u32;
            if ax == 0 {
                h(&ls, face, xx, y)
            } else {
                h(&ls, face, y, xx)
            }
        };
        at(STEP as i64) - 2.0 * at(0) + at(-(STEP as i64))
    };
    let mut rms = [0f64; 2];
    for (ax, slot) in rms.iter_mut().enumerate() {
        let mut s = 0.0;
        for _ in 0..N {
            let face = (splitmix(&mut r) % 6) as u8;
            let x = lo + (splitmix(&mut r) as u32 % (u32::MAX - 2 * lo));
            let y = lo + (splitmix(&mut r) as u32 % (u32::MAX - 2 * lo));
            let v = d2(face, x, y, ax);
            s += v * v;
        }
        *slot = (s / N as f64).sqrt();
    }
    let mut rows = Vec::new();
    let mut worst = 0f64;
    for k in 9..=25u32 {
        let mut means = [0f64; 2];
        for (ax, m) in means.iter_mut().enumerate() {
            let mut s = 0.0;
            for _ in 0..N {
                let face = (splitmix(&mut r) % 6) as u8;
                let x = loop {
                    let x = ((splitmix(&mut r) as u32) | 1).wrapping_shl(k);
                    if x >= lo && x <= u32::MAX - lo {
                        break x;
                    }
                };
                let y = lo + (splitmix(&mut r) as u32 % (u32::MAX - 2 * lo));
                s += d2(face, x, y, ax);
            }
            *m = s / N as f64 / rms[ax];
        }
        worst = worst.max(means[0].abs()).max(means[1].abs());
        println!(
            "k {k:2}: mean d2 / rms  across i {:+.4}  across j {:+.4}",
            means[0], means[1]
        );
        rows.push(format!(
            "{{\"k\":{k},\"i\":{},\"j\":{}}}",
            means[0], means[1]
        ));
    }
    let se = 1.0 / (N as f64).sqrt();
    println!(
        "procgen-core/lattice_crease [{tag}] = {worst:.4} (1 s.e. about {se:.4}; rms d2 {:.3} m, {:.3} m)",
        rms[0], rms[1]
    );
    std::fs::write(
        out.join(format!("crease_{tag}.json")),
        format!(
            "{{\"tag\":\"{tag}\",\"metric\":{worst},\"se\":{se},\"rows\":[{}]}}\n",
            rows.join(",")
        ),
    )
    .unwrap();

    let (i0, j0) = (0x0c00_0000u32, 0x4400_0000u32);
    let mut f = std::io::BufWriter::new(
        std::fs::File::create(out.join(format!("hf_{tag}.f32"))).unwrap(),
    );
    for y in 0..512u32 {
        for x in 0..512u32 {
            let v = h(&ls, 4, i0 + (x << 11), j0 + (y << 11)) as f32;
            f.write_all(&v.to_le_bytes()).unwrap();
        }
    }
    println!("wrote {}", out.display());
}
