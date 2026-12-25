//! Prints the crown light table (`stw_materials::crown_light`), its energy check and its noise.
//!   crown-light [photons per crown, default 200000]
use std::time::Instant;
use stw_materials::crown_light::*;

fn main() {
    let photons: usize = std::env::args().nth(1).map_or(200_000, |s| s.parse().unwrap());
    for k in [BROAD, NEEDLE, SAGE] {
        for dome in [false, true] {
            for tau in RADII {
                let t = Instant::now();
                let f = field(&k, tau, dome, photons, 8, 1);
                let g = field(&k, tau, dome, photons, 8, 2);
                // rms difference of two seeds over sqrt 2, relative to the mean
                let e = |o: usize| {
                    let m = f.cells.iter().map(|c| c[o][0]).sum::<f32>() / f.cells.len() as f32;
                    let d = f.cells.iter().zip(&g.cells).map(|(a, b)| (a[o][0] - b[o][0]).powi(2)).sum::<f32>() / f.cells.len() as f32;
                    100.0 * (d / 2.0).sqrt() / m
                };
                println!("{} {} R {tau}: caught {:.3}, out by order {:.3?}, sum {:.3}, noise % {:.1} {:.1} {:.1}, {:.2} s", k.name, if dome { "dome" } else { "sun" }, f.caught, &f.leaves[1..], f.leaves[1..].iter().sum::<f32>(), e(0), e(1), e(2), 0.5 * t.elapsed().as_secs_f32());
                if tau == 4.0 {
                    for i in [1, 3, 4] {
                        for j in [0, 2, 4, 5, 7] {
                            let c = &f.cells[i * N_MU + j];
                            println!("   rho {:.2} mu {:+.2}: o0 {:.3?} o1 {:.3?} o2 {:.3?} o3 {:.3} o4 {:.3}", RHO_AT[i], (j as f32 + 0.5) / 4.0 - 1.0, c[0], c[1], c[2], c[3][0], c[4][0]);
                        }
                    }
                }
            }
        }
        let t = Instant::now();
        let h = hot(&k, photons, 9, 1);
        println!("{} hot spot, {:.2} s (rows: angle; columns: depth to the sun; eye depth 0.14 / 1.3)", k.name, t.elapsed().as_secs_f32());
        for (a, r) in HOT_DEG.iter().zip(&h) {
            println!("  {a:5} {:.3?} {:.3?}", r.map(|x| x[0]), r.map(|x| x[2]));
        }
    }
}
