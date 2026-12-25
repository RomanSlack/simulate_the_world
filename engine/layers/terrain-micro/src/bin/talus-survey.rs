//! Loose-rock cover over a map window, for choosing review poses and checking the runout:
//! `talus-survey LAT LON HALF_SIZE_M STEP_M OUT.f32` writes rows from south to north of
//! (small, big, height, slope degrees) f32 and prints the thickest spots.
use std::sync::Arc;
use rayon::prelude::*;
use stw_planet_shape::{finest_to_normal, normal_from_geodetic, normal_to_key};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let v: Vec<f64> = a[..4].iter().map(|x| x.parse().expect("number")).collect();
    let terrain = Arc::new(stw_terrain::Terrain::open_default().expect("terrain"));
    let rock = stw_geology::RockField::open(&stw_geology::RockField::default_dir()).expect("rock field");
    let t = terrain.clone();
    let talus = stw_terrain_micro::talus::Talus::new(
        Arc::new(move |f, i, j, l| t.height_at_key(f, i, j, glam::DVec2::ZERO, l)),
        Arc::new(move |f, i, j| rock.share_at(f, i, j)),
        None,
    );
    let n = (v[2] / v[3]) as i64;
    let t0 = std::time::Instant::now();
    let cells: Vec<[f64; 6]> = (-n..=n)
        .into_par_iter()
        .flat_map_iter(|y| {
            let (talus, terrain, v) = (&talus, &terrain, &v);
            (-n..=n).map(move |x| {
                let la = v[0] + y as f64 * v[3] / 111_000.0;
                let lo = v[1] + x as f64 * v[3] / (111_000.0 * v[0].to_radians().cos());
                let k = normal_to_key(normal_from_geodetic(la.to_radians(), lo.to_radians()), 32).0;
                let (s, b, _) = talus.cover(k.face, k.i as u64, k.j as u64);
                let (h, m) = terrain.height_at_key(k.face, k.i as u64, k.j as u64, glam::DVec2::ZERO, 21);
                [s, b, h, m.dot(finest_to_normal(k.face, k.i as u64, k.j as u64)).clamp(-1.0, 1.0).acos().to_degrees(), la, lo]
            })
        })
        .collect();
    let f: Vec<f32> = cells.iter().flat_map(|c| c[..4].iter().map(|&x| x as f32)).collect();
    std::fs::write(&a[4], bytemuck::cast_slice(&f)).expect("write");
    let mean = |k: usize| cells.iter().map(|c| c[k]).sum::<f64>() / cells.len() as f64;
    println!("{0} x {0}, {1:.1} s, mean cover small {2:.3} big {3:.3}", 2 * n + 1, t0.elapsed().as_secs_f64(), mean(0), mean(1));
}
