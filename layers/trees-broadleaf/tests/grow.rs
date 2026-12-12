//! Archetype sanity: leaf area honours the species' LAI, LODs keep leaf area, meshes are
//! bounded and deterministic.
use stw_trees_broadleaf::grow::{CARD_KEEP, LODS, grow, library};
use stw_trees_broadleaf::species::SPECIES;

#[test]
#[allow(clippy::needless_range_loop)]
fn leaf_area_matches_lai_and_lods_keep_it() {
    for a in library() {
        let sp = &SPECIES[a.species as usize];
        let lai = a.leaf_area_m2 / a.crown_area_m2;
        assert!((lai - sp.crown_lai).abs() / sp.crown_lai < 0.1, "{} v{}: LAI {lai:.2} vs {}", sp.name, a.variant, sp.crown_lai);
        let cards0 = a.leaves[0].vertices.len() / 4;
        assert_eq!(cards0, a.cards);
        for l in 1..LODS {
            let cards = a.leaves[l].vertices.len() / 4;
            let ratio = cards as f32 * CARD_KEEP[l] as f32 / cards0 as f32;
            assert!((ratio - 1.0).abs() < 0.25, "{} LOD{l}: area ratio {ratio:.2}", sp.name);
            assert!(a.bark[l].triangles() <= a.bark[l - 1].triangles());
        }
        assert!(a.bound_r < a.height_m, "{}: bound {} for height {}", sp.name, a.bound_r, a.height_m);
        assert!(a.k_ext > 0.02 && a.k_ext < 1.0, "{}: k_ext {}", sp.name, a.k_ext);
    }
}

#[test]
fn growth_is_deterministic() {
    let (a, b) = (grow(0, 2, 16.0), grow(0, 2, 16.0));
    assert_eq!(a.leaves[0].vertices.len(), b.leaves[0].vertices.len());
    assert_eq!(bytemuck::cast_slice::<_, u8>(&a.bark[0].vertices), bytemuck::cast_slice::<_, u8>(&b.bark[0].vertices));
}

#[test]
fn report_sizes() {
    let mut tv = 0;
    for a in library() {
        let v: Vec<String> = (0..LODS).map(|l| format!("{}+{}", a.bark[l].triangles(), a.leaves[l].triangles())).collect();
        tv += (0..LODS).map(|l| a.bark[l].vertices.len() + a.leaves[l].vertices.len()).sum::<usize>();
        eprintln!("{:22} v{} h {:4.1} cards {:6} tris {}", SPECIES[a.species as usize].name, a.variant, a.height_m, a.cards, v.join(" / "));
    }
    eprintln!("vertices {tv}");
}
