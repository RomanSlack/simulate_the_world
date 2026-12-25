//! Where to stand below a rock wall: `cliff-survey LAT LON HALF_SIZE_M STEP_M` prints poses
//! (lat,lon,heading: rise over the 4 to 24 m in front, ground slope at the feet, blocks in the
//! tile ahead), steepest first and at least 60 m apart.
use rayon::prelude::*;
use std::sync::Arc;
use stw_planet_shape::{finest_to_normal, normal_from_geodetic, normal_to_key};
use stw_terrain_micro::cliff::{Cliffs, TILE_LEVEL};

fn main() {
    let v: Vec<f64> = std::env::args().skip(1).map(|x| x.parse().expect("number")).collect();
    let terrain = Arc::new(stw_terrain::Terrain::open_default().expect("terrain"));
    let rock = Arc::new(stw_geology::RockField::open(&stw_geology::RockField::default_dir()).expect("rock field"));
    let (t, r) = (terrain.clone(), rock.clone());
    let cliffs = Cliffs::new(Arc::new(move |f, i, j, l| t.height_at_key(f, i, j, glam::DVec2::ZERO, l)), Arc::new(move |f, i, j| r.share_at(f, i, j)));
    let at = |la: f64, lo: f64| normal_to_key(normal_from_geodetic(la.to_radians(), lo.to_radians()), 32).0;
    let ground = |la: f64, lo: f64, l: u8| {
        let k = at(la, lo);
        let (h, n) = terrain.height_at_key(k.face, k.i as u64, k.j as u64, glam::DVec2::ZERO, l);
        (h, n.dot(finest_to_normal(k.face, k.i as u64, k.j as u64)).clamp(-1.0, 1.0).acos().to_degrees())
    };
    let (my, mx) = (1.0 / 111_000.0, 1.0 / (111_000.0 * v[0].to_radians().cos()));
    let n = (v[2] / v[3]) as i64;
    let mut c: Vec<(f64, f64, f64, f64, f64)> = (-n..=n)
        .into_par_iter()
        .flat_map_iter(|y| {
            let (v, ground) = (&v, &ground);
            (-n..=n).filter_map(move |x| {
                let (la, lo) = (v[0] + y as f64 * v[3] * my, v[1] + x as f64 * v[3] * mx);
                let (h, slope) = ground(la, lo, 21);
                if slope > 38.0 {
                    return None;
                }
                (0..16)
                    .map(|k| {
                        let az = k as f64 * 22.5;
                        let (e, n) = az.to_radians().sin_cos();
                        let up = |d: f64| ground(la + d * n * my, lo + d * e * mx, 22).0 - h;
                        ((up(24.0) - up(6.0)).min(1.5 * (up(16.0) - up(6.0)) + 6.0), la, lo, az, slope)
                    })
                    .max_by(|a, b| a.0.total_cmp(&b.0))
            })
        })
        .collect();
    c.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut kept: Vec<(f64, f64)> = Vec::new();
    for (rise, la, lo, az, slope) in c {
        if kept.len() < 24 && kept.iter().all(|k| ((k.0 - la) / my).hypot((k.1 - lo) / mx) > 60.0) {
            kept.push((la, lo));
            let (e, n) = az.to_radians().sin_cos();
            let k = at(la + 14.0 * n * my, lo + 14.0 * e * mx);
            let key = (k.face, k.i >> (32 - TILE_LEVEL), k.j >> (32 - TILE_LEVEL));
            let t0 = std::time::Instant::now();
            let blocks = cliffs.tile(key).len();
            println!("{la:.6},{lo:.6},{az:.1} rise {rise:.1} m, feet {slope:.0} deg, rock {:.2}, {blocks} blocks in {:.1} ms", rock.share_at(k.face, k.i as u64, k.j as u64).0, t0.elapsed().as_secs_f64() * 1e3);
        }
    }
}
