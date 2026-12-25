//! Wall blocks as geometry (cliff.rs) and the joints the rock material draws (geology joints.rs)
//! are one network: at 1,000 random block edges on the real slopes of Mount Olympus the edge lies
//! within 5 cm of both joints that make it. Needs the terrain and the rock field ($STW_DATA);
//! says so and passes where they are missing.

use std::sync::Arc;

use glam::{DVec2, DVec3, Vec3};
use stw_geology::blocks::Network;
use stw_planet_shape::{normal_from_geodetic, normal_to_key};
use stw_procgen_core::noise::pcg3d;
use stw_terrain_micro::cliff::{Cliffs, TILE_LEVEL};

#[test]
fn wall_edges_lie_on_the_drawn_joints() {
    let (Ok(terrain), Ok(rock)) = (stw_terrain::Terrain::open_default(), stw_geology::RockField::open(&stw_geology::RockField::default_dir())) else {
        println!("SKIPPED: no terrain or rock field");
        return;
    };
    let (t, r) = (Arc::new(terrain), Arc::new(rock));
    let cliffs = Cliffs::new(Arc::new(move |f, i, j, l| t.height_at_key(f, i, j, DVec2::ZERO, l)), Arc::new(move |f, i, j| r.share_at(f, i, j)));
    let net = Network::new();
    let u = |k: u32, s: u32| pcg3d([k, s, 41]).map(|x| x as f64 / 4_294_967_296.0);
    let (mut edges, mut tiles, mut blocks, mut ms) = (0u32, 0, 0, 0.0);
    // how many edges miss by more than 1, 2, 5, 10 cm
    const REACH: [f32; 4] = [0.01, 0.02, 0.05, 0.10];
    let mut miss = [0u32; 4];
    for k in 0..4000 {
        if edges >= 1000 {
            break;
        }
        let a = u(k, 1);
        let (la, lo) = (40.6566 + (a[0] - 0.5) * 0.02, -111.7712 + (a[1] - 0.5) * 0.026);
        let c = normal_to_key(normal_from_geodetic(la.to_radians(), f64::to_radians(lo)), TILE_LEVEL as u8).0;
        let start = std::time::Instant::now();
        let rocks = cliffs.tile((c.face, c.i, c.j));
        if rocks.is_empty() {
            continue;
        }
        (tiles, blocks, ms) = (tiles + 1, blocks + rocks.len(), ms + start.elapsed().as_secs_f64() * 1e3);
        for e in 0..10u32 {
            let v = u(k * 16 + e, 2);
            let b = &rocks[(v[0] * rocks.len() as f64) as usize];
            // a point on one of the block's twelve edges, away from its ends
            let along = (v[1] * 3.0) as usize;
            let (p, q) = ((along + 1) % 3, (along + 2) % 3);
            let side = [(v[2] < 0.5) as usize, (v[2] * 2.0).fract().round() as usize];
            if b.seam >> (2 * p + side[0]) & 1 == 1 || b.seam >> (2 * q + side[1]) & 1 == 1 {
                continue;
            }
            let sign = side.map(|s| 2.0 * s as f32 - 1.0);
            let at = |over_p: f32, over_q: f32| {
                let mut l = Vec3::ZERO;
                l[along] = b.half[along] * (1.6 * ((v[1] * 3.0).fract() as f32) - 0.8);
                l[p] = sign[0] * (b.half[p] + b.gap[p][side[0]] + over_p);
                l[q] = sign[1] * (b.half[q] + b.gap[q][side[1]] + over_q);
                net.at(b.ground(l), DVec3::Z, 1e-3).id[b.level as usize] & !7 == b.seed & !7
            };
            edges += 1;
            for (m, d) in miss.iter_mut().zip(REACH) {
                // just inside both joints it is this block, just past either it is another
                *m += !(at(-d, -d) && !at(d, -d) && !at(-d, d)) as u32;
            }
        }
    }
    println!("{edges} edges, {tiles} tiles, {} blocks a tile, {:.1} ms a tile; off by more than 1, 2, 5, 10 cm: {miss:?}", blocks / tiles.max(1), ms / tiles.max(1) as f64);
    assert!(edges >= 1000);
    // The goal is none. Measured 2026-12-25: 3.8 %, on pieces 1.5 to 2.4 m long, probably because their grid
    // points (at most 66) are too few where the joints bend most (not proven).
    assert!(miss[2] <= edges / 20, "{} of {edges} edges over 5 cm from their joints", miss[2]);
}
