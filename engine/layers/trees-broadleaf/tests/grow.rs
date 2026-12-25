//! Crown sanity: leaf area honours the species' LAI, wood is bounded, growth is
//! deterministic, and any prefix of the leaf list is a fair sample of the crown.
use stw_trees_broadleaf::crown::{Crown, grow_crown, library};
use stw_trees_broadleaf::species::SPECIES;

#[test]
fn leaf_area_matches_lai() {
    for c in library() {
        let (a, sp) = (&c.arch, &SPECIES[c.arch.species as usize]);
        let lai = a.leaf_area_m2 / a.crown_area_m2;
        eprintln!("{:22} v{} h {:4.1} leaves {:6} wood {:?} LAI {lai:.2}", sp.name, a.variant, a.height_m, c.leaves.len(), a.bark.each_ref().map(|m| m.triangles()));
        assert!((lai - sp.crown_lai).abs() / sp.crown_lai < 0.12, "{} v{}: LAI {lai:.2} vs {}", sp.name, a.variant, sp.crown_lai);
        assert!(a.bark[2].triangles() <= a.bark[1].triangles() && a.bark[1].triangles() <= a.bark[0].triangles());
        assert!(a.bound_r < 1.2 * a.height_m.max(1.6 * a.crown_r.x), "{}: bound {} for height {}", sp.name, a.bound_r, a.height_m);
    }
}

#[test]
fn growth_is_deterministic() {
    let (a, b) = (grow_crown(0, 2, 16.0), grow_crown(0, 2, 16.0));
    assert_eq!(a.leaves, b.leaves);
    assert_eq!(bytemuck::cast_slice::<_, u8>(&a.arch.bark[0].vertices), bytemuck::cast_slice::<_, u8>(&b.arch.bark[0].vertices));
}

#[test]
fn a_prefix_of_the_leaves_samples_the_whole_crown() {
    let mean = |c: &Crown, n: usize| c.leaves[..n].iter().map(|l| (l.0[1] & 0xffff) as f64).sum::<f64>() / n as f64 / 65535.0;
    let c = grow_crown(0, 1, 20.0);
    let (part, all) = (mean(&c, 2000), mean(&c, c.leaves.len()));
    assert!((part - all).abs() < 0.03, "{part:.3} vs {all:.3}");
}
