//! Writes the split table of the clone canopy (src/clones.rs, ADR 0167) to the given file:
//! `cargo run --release -p stw-shrubs --example clone_split -- layers/shrubs/src/clone_split.txt`.
use rayon::prelude::*;
use std::fmt::Write;
use stw_shrubs::clones::{SLAB_H, SPLIT, STAND_SHARE, node_dirs, split};

fn main() {
    let path = std::env::args().nth(1).expect("output file");
    let seed = stw_shrubs::pass::seeds().1;
    let (lat, lon) = (40.67f64.to_radians(), (-111.79f64).to_radians());
    let n = stw_planet_shape::normal_from_geodetic(lat, lon).as_vec3();
    let o = stw_planet_shape::geodetic_to_ecef(lat, lon, 1700.0);
    let [ks, ss, vs, az] = SPLIT;
    let rows: Vec<[f32; 4]> = (0..ks * ss * vs * az)
        .into_par_iter()
        .map(|i| {
            let (a, v, s, k) = (i % az, i / az % vs, i / az / vs % ss, i / az / vs / ss);
            let (l, e) = node_dirs(n, s, v, a);
            // whole stands need more ground than the inside of one clone
            if k < 3 { split(o, n, l, e, SLAB_H[k], None, 30.0, 70, seed) } else { split(o, n, l, e, 0.0, Some(STAND_SHARE[k - 3]), 150.0, 110, seed) }
        })
        .collect();
    let mut out = String::new();
    for r in rows {
        writeln!(out, "{:.4} {:.4} {:.4} {:.4}", r[0], r[1], r[2], r[3]).unwrap();
    }
    std::fs::write(path, out).expect("write");
}
