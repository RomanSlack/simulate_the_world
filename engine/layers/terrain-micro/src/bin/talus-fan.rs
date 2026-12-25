//! Loose rock down a real talus fan, wall foot to toe, to hold against the lidar and the counts in
//! docs/research/talus-fans.md: `talus-fan LAT LON HALF_SIZE_M` starts at the walls of the window,
//! follows the fall lines and prints per tenth of the way the medians of slope, mapped rock share,
//! stone and block cover, and what lies at sample points: the b axis of the largest block there.
use std::sync::Arc;

use glam::DVec3;
use rayon::prelude::*;
use stw_planet_shape::{ecef_to_geodetic, finest_to_normal, geodetic_from_normal, geodetic_to_ecef, normal_from_geodetic, normal_to_key};
use stw_terrain_micro::talus::{LAYERS, Talus, class_size, tile_level};

const STEP_M: f64 = 4.0;

fn main() {
    let v: Vec<f64> = std::env::args().skip(1).map(|x| x.parse().expect("number")).collect();
    let terrain = Arc::new(stw_terrain::Terrain::open_default().expect("terrain"));
    let rock = Arc::new(stw_geology::RockField::open(&stw_geology::RockField::default_dir()).expect("rock field"));
    let (t, r) = (terrain.clone(), rock.clone());
    let talus = Talus::new(Arc::new(move |f, i, j, l| t.height_at_key(f, i, j, glam::DVec2::ZERO, l)), Arc::new(move |f, i, j| r.share_at(f, i, j)));
    let key = |p: DVec3| {
        let (la, lo, _) = ecef_to_geodetic(p);
        normal_to_key(normal_from_geodetic(la, lo), 32).0
    };
    // ground point, slope in degrees and the way down
    let ground = |p: DVec3| {
        let k = key(p);
        let (h, n) = terrain.height_at_key(k.face, k.i as u64, k.j as u64, glam::DVec2::ZERO, 21);
        let up = finest_to_normal(k.face, k.i as u64, k.j as u64);
        let (la, lo) = geodetic_from_normal(up);
        let cos = n.dot(up).clamp(-1.0, 1.0);
        (geodetic_to_ecef(la, lo, h), cos.acos().to_degrees(), (n - up * cos).normalize_or_zero())
    };
    let n = (v[2] / 8.0) as i64;
    let lines: Vec<Vec<DVec3>> = (0..(2 * n + 1) * (2 * n + 1))
        .into_par_iter()
        .filter_map(|q| {
            let (x, y) = ((q % (2 * n + 1) - n) as f64 * 8.0, (q / (2 * n + 1) - n) as f64 * 8.0);
            let (la, lo) = ((v[0] + y / 111_000.0).to_radians(), (v[1] + x / (111_000.0 * v[0].to_radians().cos())).to_radians());
            let (mut p, s, _) = ground(geodetic_to_ecef(la, lo, 3000.0));
            if s < 50.0 {
                return None;
            }
            let mut fan: Vec<DVec3> = Vec::new();
            for _ in 0..120 {
                let (g, s, down) = ground(p);
                match fan.len() {
                    0 if s > 40.0 => {}
                    k if s > 44.0 || s < 13.0 => return (k >= 22).then_some(fan),
                    _ => fan.push(g),
                }
                p = g + down * STEP_M;
            }
            None
        })
        .collect();
    let mut tenths: Vec<[Vec<f64>; 6]> = (0..10).map(|_| Default::default()).collect();
    for line in &lines {
        let got: Vec<(usize, [f64; 6])> = (0..40usize)
            .into_par_iter()
            .map(|q| {
                let (p, slope, _) = ground(line[(q * line.len() / 40).min(line.len() - 1)]);
                let k = key(p);
                let (i, j) = (k.i as u64, k.j as u64);
                let (small, big, _) = talus.cover(k.face, i, j);
                let (f, lith) = rock.share_at(k.face, i, j);
                let up = finest_to_normal(k.face, i, j);
                let mut b = 0.0f64;
                for m in 0..LAYERS as u8 {
                    let (tl, reach) = (32 - tile_level(m), (3.0 * class_size(m) / 0.0023) as u64);
                    for a in (i - reach) >> tl..=(i + reach) >> tl {
                        for c in (j - reach) >> tl..=(j + reach) >> tl {
                            for o in talus.tile((m, k.face, a as u32, c as u32)).iter() {
                                let rel = p - o.centre;
                                let rel = rel - up * rel.dot(up);
                                if (rel.dot(o.axes.x_axis) / o.half.x).powi(2) + (rel.dot(o.axes.y_axis) / o.half.y).powi(2) < 1.0 {
                                    b = b.max(2.0 * o.half.y);
                                }
                            }
                        }
                    }
                }
                (q / 4, [slope, f, lith as f64, small, big, b])
            })
            .collect();
        for (t, x) in got {
            x.iter().enumerate().for_each(|(c, x)| tenths[t][c].push(*x));
        }
    }
    let length: f64 = lines.iter().map(|l| l.len() as f64 * STEP_M).sum::<f64>() / lines.len() as f64;
    println!("{} fall lines, {length:.0} m long on average", lines.len());
    println!("tenth slope rock lith small  big | ground under a block %, median b axis m, over 0.3 m %, over 1 m %");
    for (t, c) in tenths.iter_mut().enumerate() {
        let b = c[5].clone();
        c.iter_mut().for_each(|c| c.sort_by(f64::total_cmp));
        let mid = |c: &[f64]| c.get(c.len() / 2).copied().unwrap_or(f64::NAN);
        let share = |over: f64| 100.0 * b.iter().filter(|&&x| x > over).count() as f64 / b.len().max(1) as f64;
        let lying: Vec<f64> = c[5].iter().copied().filter(|&x| x > 0.0).collect();
        println!(
            "{:5} {:5.0} {:4.2} {:4.0} {:5.2} {:4.2} | {:3.0} {:5.2} {:3.0} {:4.1}",
            t + 1, mid(&c[0]), mid(&c[1]), mid(&c[2]), mid(&c[3]), mid(&c[4]), share(0.0), mid(&lying), share(0.3), share(1.0)
        );
    }
}
