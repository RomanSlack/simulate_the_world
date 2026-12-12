//! `wave-stats`: `lakes.wave_stats_err` of the CPU reference wave field (water-lakes-0005).
//!
//! ```text
//! wave-stats [--quick] [--out FILE.jsonl]
//! wave-stats --budget        # water.mss_vs_coxmunk for lake spectra
//! ```
//! For each case (deep water: 5 m/s over 1 km, 10 m/s over 10 km, 10 m/s over 50 km) the
//! field of `stw_water_lakes::waves` is evaluated over 600 s of `SimTime` (from 2026-06-21
//! 18:00 UTC, every 0.05 s) at 32 x 32 points spread over the largest tile, summing the
//! three cascades by bilinear sampling (as the GPU will), with the slope budget set (`--budget`). Hs = 4 x the standard deviation
//! of all samples; Tp = 1 / the peak of the Welch periodogram (4,096-sample Hann segments,
//! half overlap, averaged over the points; parabolic peak refinement). The error is the
//! largest |measured / law - 1| over Hs and Tp of all cases (Hasselmann et al. 1973).
//! Each case is appended to the output file as soon as it is done. `--quick`: 120 s at
//! 0.1 s, 16 x 16 points (about 10x faster, noisier Tp).

use rayon::prelude::*;
use stw_water_lakes::waves::{C64, Spectrum, WaveField, WaveInput, WaveTime, fft1, hasselmann73, sample};
use std::io::Write;

/// 2026-06-21 18:00 UTC as TT microseconds since J2000 (UTC + 69.184 s; exactness of the
/// epoch does not matter, only that the reduction runs at a realistic date).
const START_US: i64 = ((9668 * 86_400 + 6 * 3600) as i64) * 1_000_000 + 69_184_000;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let quick = args.iter().any(|a| a == "--quick");
    if args.iter().any(|a| a == "--budget") {
        budget();
        return;
    }
    let out = args
        .iter()
        .position(|a| a == "--out")
        .map(|i| args[i + 1].clone());
    let (dur_s, dt_s, np) = if quick { (120.0, 0.1, 16) } else { (600.0, 0.05, 32) };
    let nt = (dur_s / dt_s) as usize;
    let seg = if quick { 1024 } else { 4096 };
    let cases = [(5.0, 1e3), (10.0, 1e4), (10.0, 5e4)];
    let mut worst: f64 = 0.0;
    for (ci, &(u, x)) in cases.iter().enumerate() {
        let t0 = std::time::Instant::now();
        let mut spec = Spectrum::fit(WaveInput {
            u10: u,
            wind_dir: 0.35,
            fetch_m: x,
            depth_m: f64::INFINITY,
            body: ci as u32,
        });
        // The engine's field: slope budget set to the lake total (Cox-Munk x fetch factor).
        let cm = stw_ocean::brdf::slope_variance_total([u as f32, 0.0], 0.0);
        let ff = stw_water_lakes::wind::fetch_factor(u, x);
        spec.set_budget([cm[0] as f64 * ff, cm[1] as f64 * ff]);
        let field = WaveField::new(spec);
        let ls = spec.tile_lengths();
        let pts: Vec<(f64, f64)> = (0..np * np)
            .map(|i| {
                let (a, b) = ((i % np) as f64, (i / np) as f64);
                ((a + 0.37) / np as f64 * ls[0], (b + 0.61) / np as f64 * ls[0])
            })
            .collect();
        // series[t][p]
        let series: Vec<Vec<f64>> = (0..nt)
            .into_par_iter()
            .map(|it| {
                let t = WaveTime::from_ticks(START_US + (it as f64 * dt_s * 1e6).round() as i64);
                let grids: Vec<Vec<f64>> = (0..3).map(|c| field.eta(c, t)).collect();
                pts.iter()
                    .map(|&(px, py)| (0..3).map(|c| sample(&grids[c], ls[c], px, py)).sum())
                    .collect()
            })
            .collect();
        let n = (nt * pts.len()) as f64;
        let mean: f64 = series.iter().flatten().sum::<f64>() / n;
        let var: f64 = series.iter().flatten().map(|v| (v - mean) * (v - mean)).sum::<f64>() / n;
        let hs = 4.0 * var.sqrt();
        // Welch periodogram averaged over points.
        let hann: Vec<f64> = (0..seg)
            .map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / seg as f64).cos())
            .collect();
        let starts: Vec<usize> = (0..).map(|s| s * seg / 2).take_while(|s| s + seg <= nt).collect();
        let psd: Vec<f64> = (0..pts.len())
            .into_par_iter()
            .map(|p| {
                let mut acc = vec![0.0; seg / 2];
                for &s0 in &starts {
                    let mut a: Vec<C64> = (0..seg)
                        .map(|i| C64 { re: (series[s0 + i][p] - mean) * hann[i], im: 0.0 })
                        .collect();
                    fft1(&mut a, false);
                    for (f, v) in acc.iter_mut().enumerate() {
                        *v += a[f].re * a[f].re + a[f].im * a[f].im;
                    }
                }
                acc
            })
            .reduce(|| vec![0.0; seg / 2], |a, b| a.iter().zip(&b).map(|(x, y)| x + y).collect());
        let i = (2..seg / 2 - 1).max_by(|&a, &b| psd[a].total_cmp(&psd[b])).unwrap();
        let (y0, y1, y2) = (psd[i - 1], psd[i], psd[i + 1]);
        let fi = i as f64 + 0.5 * (y0 - y2) / (y0 - 2.0 * y1 + y2);
        let tp = seg as f64 * dt_s / fi;
        let (hs_law, tp_law) = hasselmann73(u, x);
        let (eh, et) = (hs / hs_law - 1.0, tp / tp_law - 1.0);
        worst = worst.max(eh.abs()).max(et.abs());
        let line = format!(
            "{{\"u10\":{u},\"fetch_m\":{x},\"hs\":{hs:.4},\"hs_law\":{hs_law:.4},\"hs_err\":{eh:.4},\"tp\":{tp:.4},\"tp_law\":{tp_law:.4},\"tp_err\":{et:.4},\"tiles_m\":[{:.3},{:.3},{:.4}],\"frames\":{nt},\"points\":{},\"secs\":{:.1},\"quick\":{quick}}}",
            ls[0],
            ls[1],
            ls[2],
            pts.len(),
            t0.elapsed().as_secs_f64()
        );
        println!("{line}");
        if let Some(path) = &out {
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).expect("open out");
            writeln!(f, "{line}").expect("write out");
        }
    }
    println!("lakes.wave_stats_err = {:.4}", worst);
}

/// `water.mss_vs_coxmunk` for lakes: the generated field's mean square slopes (exact, at
/// the grid nodes of every cascade, summed over the cascades, 4 times) plus the BRDF
/// residual (lake total minus the spectrum's analytic share below the finest cascade's
/// Nyquist) vs the lake total (Cox-Munk times the fetch factor of step A), per component.
fn budget() {
    let mut worst: f64 = 0.0;
    for &u in &[2.0f64, 3.0, 5.0, 7.0, 10.0, 15.0] {
        for &x in &[1e3f64, 1e4, 5e4] {
            let mut sp = Spectrum::fit(WaveInput { u10: u, wind_dir: 0.35, fetch_m: x, depth_m: f64::INFINITY, body: 7 });
            let cm = stw_ocean::brdf::slope_variance_total([u as f32, 0.0], 0.0);
            let ff = stw_water_lakes::wind::fetch_factor(u, x);
            let tgt = [(cm[0] as f64) * ff, (cm[1] as f64) * ff];
            let ok = sp.set_budget(tgt);
            let all = sp.mss_band(1e-4, 1e5);
            let ls = sp.tile_lengths();
            let kn = std::f64::consts::PI * 256.0 / ls[2];
            let res = sp.mss_band(1e-4, kn);
            let field = WaveField::new(sp);
            let (cw, sw) = (sp.input.wind_dir.cos(), sp.input.wind_dir.sin());
            let mut gsl = [0.0f64; 2];
            let times = 4;
            for it in 0..times {
                let t = WaveTime::from_ticks(START_US + it * 37_000_000);
                for c in 0..3 {
                    let g = field.grid(c, t);
                    let n = g.sx.len() as f64;
                    let (mut a, mut b) = (0.0, 0.0);
                    for (x1, y1) in g.sx.iter().zip(&g.sy) {
                        let up = x1 * cw + y1 * sw;
                        let cr = -x1 * sw + y1 * cw;
                        a += up * up;
                        b += cr * cr;
                    }
                    gsl[0] += a / n / times as f64;
                    gsl[1] += b / n / times as f64;
                }
            }
            let e = [(gsl[0] + tgt[0] - res.0) / tgt[0] - 1.0, (gsl[1] + tgt[1] - res.1) / tgt[1] - 1.0];
            worst = worst.max(e[0].abs()).max(e[1].abs());
            println!(
                "{{\"u10\":{u},\"fetch_m\":{x},\"total\":[{:.5},{:.5}],\"spectrum_all\":[{:.5},{:.5}],\"du_dc\":[{:.3},{:.3}],\"ok\":{ok},\"resolved_analytic\":[{:.5},{:.5}],\"generated\":[{:.5},{:.5}],\"brdf\":[{:.5},{:.5}],\"err\":[{:.4},{:.4}]}}",
                tgt[0], tgt[1], all.0, all.1, sp.du, sp.dc, res.0, res.1, gsl[0], gsl[1], tgt[0] - res.0, tgt[1] - res.1, e[0], e[1]
            );
        }
    }
    println!("water.mss_vs_coxmunk (lakes, worst component) = {worst:.4}");
}
