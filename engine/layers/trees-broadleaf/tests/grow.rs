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
        assert!(a.bound_r < 1.2 * a.height_m, "{}: bound {} for height {}", sp.name, a.bound_r, a.height_m);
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

/// A tree at 0.7 of its mesh draws the first half of the records. Its leaves keep their twigs.
#[test]
fn a_smaller_tree_keeps_its_twigs_with_their_leaves() {
    let c = grow_crown(0, 0, 20.0);
    let twig = |l: &[u32; 4]| l[2] >> 8 & 255 >= 252;
    let at = |l: &[u32; 4]| c.origin + glam::Vec3::new((l[0] & 0xffff) as f32, (l[0] >> 16) as f32, (l[1] & 0xffff) as f32) * (c.extent / 65535.0);
    // Share of leaves with no twig within 0.25 m.
    let alone = |part: &[[u32; 4]]| {
        let twigs: Vec<_> = part.iter().filter(|l| twig(l)).map(at).collect();
        let leaves: Vec<_> = part.iter().filter(|l| !twig(l)).step_by(97).map(at).collect();
        leaves.iter().filter(|p| twigs.iter().all(|t| t.distance(**p) > 0.25)).count() as f64 / leaves.len() as f64
    };
    let all: Vec<[u32; 4]> = c.leaves.iter().map(|l| l.0).collect();
    let half = all.len() / 2;
    let thinned: Vec<_> = all.iter().step_by(2).copied().collect();
    let (whole, part, mixed) = (alone(&all), alone(&all[..half]), alone(&thinned));
    eprintln!("leaves without a twig: all {whole:.3}, first half {part:.3}, every second record {mixed:.3}");
    assert!(part - whole < 0.6 * (mixed - whole), "{part:.3} against {mixed:.3}");
}

/// An instance is placed at one ground point, but the stems of a clonal clump stand up to 1.5 m
/// from it. On a 33 degree slope the ground under the downhill stem is that much lower.
#[test]
fn clump_stems_reach_the_ground_on_a_slope() {
    let slope = 33f32.to_radians().tan();
    for c in library().iter().filter(|c| SPECIES[c.arch.species as usize].stem_spread > 0.0) {
        let a = &c.arch;
        for m in &a.bark {
            // The first ring of a tube has uv.y = 0; those below the base point are stems.
            let feet = m.vertices.iter().filter(|v| v.uv[1] == 0.0 && v.pos[2] < 0.0);
            let gap = feet.map(|v| v.pos[2] + slope * v.pos[0].hypot(v.pos[1])).fold(f32::MIN, f32::max);
            assert!(gap < 0.0, "{} v{} (h {}): a stem ends {gap:.2} m above the ground", SPECIES[a.species as usize].name, a.variant, a.height_m);
        }
    }
}

/// Aspen carry a high crown on a bare stem.
#[test]
fn single_leaders_have_a_bare_stem() {
    for c in library() {
        let (a, sp) = (&c.arch, &SPECIES[c.arch.species as usize]);
        let bare = 0.6 * sp.crown_base * a.height_m;
        let low = c.leaves.iter().filter(|l| c.origin.z + (l.0[1] & 0xffff) as f32 / 65535.0 * c.extent < bare).count();
        let share = low as f32 / c.leaves.len() as f32;
        eprintln!("{:22} v{} h {:4.1}: {:.1}% of the leaves below {bare:.1} m", sp.name, a.variant, a.height_m, 100.0 * share);
        assert!(sp.scaffolds.1 > 0 || share < 0.02, "{} v{} (h {}): {:.0}% of the leaves on the stem", sp.name, a.variant, a.height_m, 100.0 * share);
    }
}
