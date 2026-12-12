//! terrain-0019: max |value| and max |gradient| x lattice spacing of the refinement noise,
//! over many random points and octaves (constants for the node height bounds).
use glam::DVec2;
use stw_procgen_core::LayerSeed;
use stw_terrain::height::{GENERATOR_VERSION, LAYER_ID, WORLD_SEED, refine_noise};

fn main() {
    let ls = LayerSeed::new(WORLD_SEED, LAYER_ID, GENERATOR_VERSION, 3);
    let (mut vmax, mut gmax) = (0.0f64, 0.0f64);
    let mut x: u64 = 0x9e3779b97f4a7c15;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for _ in 0..20_000_000u64 {
        let r = next();
        let w = 1 + (r % 13) as u32;
        let face = (r >> 8) as u8 % 6;
        let (i, j) = ((next() >> 32) as u32, (next() >> 32) as u32);
        let n = refine_noise(&ls, face, i, j, DVec2::ZERO, w);
        vmax = vmax.max(n.v.abs());
        gmax = gmax.max(n.d_di.hypot(n.d_dj) * (w as f64).exp2());
    }
    println!("max |n| {vmax:.4}, max |grad n| per lattice cell {gmax:.4}");
}
