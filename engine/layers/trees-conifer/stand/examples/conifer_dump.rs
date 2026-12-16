//! Dumps the near-conifer archetypes (trees-conifer-0020) as binary vertex/index files
//! plus a summary line each, for offline inspection: `cargo run --example conifer_dump -- <dir>`.
use stw_trees_conifer_stand::near::{CONIFERS, VARIANTS, grow_conifer};

fn main() {
    let dir = std::env::args().nth(1).expect("output dir");
    std::fs::create_dir_all(&dir).unwrap();
    for s in 0..CONIFERS.len() as u8 {
        for v in 0..VARIANTS {
            let a = grow_conifer(s, v);
            println!(
                "{:18} v{v} h {:.1} m cards {} shoot area {:.0} m2 k_ext {:.2} bound {:.1} tris bark {:?} leaves {:?}",
                CONIFERS[s as usize].name,
                a.height_m,
                a.cards,
                a.leaf_area_m2,
                a.k_ext,
                a.bound_r,
                a.bark.iter().map(|m| m.triangles()).collect::<Vec<_>>(),
                a.leaves.iter().map(|m| m.triangles()).collect::<Vec<_>>()
            );
            for (k, m) in [&a.bark[0], &a.leaves[0]].into_iter().enumerate() {
                let p = format!("{dir}/{s}_{v}_{k}");
                std::fs::write(format!("{p}.v"), bytemuck::cast_slice(&m.vertices)).unwrap();
                std::fs::write(format!("{p}.i"), bytemuck::cast_slice(&m.indices)).unwrap();
            }
        }
    }
}
