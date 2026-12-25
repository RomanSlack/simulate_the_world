//! Ports of parts of stand.slang. Each port asserts that the shader still has the line it copies.
use stw_procgen_core::noise::pcg3d;

const STAND: &str = include_str!("../shaders/stand.slang");

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// The ragged edge between traced trees and the statistical stand belongs to the ground. It was
/// hashed from the map's own cells, so it jumped with every new map.
#[test]
fn the_edge_of_the_traced_trees_stays_when_the_map_moves() {
    let ragged = |ground: [u32; 2], origin: [u32; 2], planet: bool| {
        let c = [0, 1].map(|k| (ground[k] - origin[k] + if planet { origin[k] } else { 0 }) >> 3);
        unit(pcg3d([c[0], c[1], 77])[0])
    };
    let (a, b) = ([1_300_000u32, 640_000], [1_300_156u32, 640_016]);
    let moved = |planet| {
        let at = |k: u32| [b[0] + 40 + k * 2, b[1] + 900 + k];
        (0..1000).filter(|k| ragged(at(*k), a, planet) != ragged(at(*k), b, planet)).count()
    };
    assert!(moved(false) > 900 && moved(true) == 0);
    assert!(STAND.contains("int2(floor(mp.cell)) + int2(F.map_i1.z, F.map_j1.z)) >> 3), 77u)"));
}
