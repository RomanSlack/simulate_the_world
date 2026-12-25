//! Crowns grown from the light (ADR 0179): every leaf on its shoot, every shoot on wood, no
//! order of branches missing.
use glam::Vec3;
use stw_trees_broadleaf::light::{SHOOT_R, grow};
use stw_trees_broadleaf::species::SPECIES;

fn to_segment(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let t = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-12)).clamp(0.0, 1.0);
    p.distance(a.lerp(b, t))
}

#[test]
fn every_leaf_hangs_on_a_twig_and_every_twig_on_wood() {
    for species in 0..4u8 {
        for variant in 0..5 {
            let sp = &SPECIES[species as usize];
            let g = grow(species, variant, 0.5 * (sp.height_m.0 + sp.height_m.1)).unwrap();
            // Twigs (shoots and leaf stalks) in a grid: a leaf's foot is in reach of one.
            let cell = 0.5;
            let key = |p: Vec3| (p / cell).floor().as_ivec3();
            let mut grid = std::collections::HashMap::<_, Vec<(Vec3, Vec3)>>::new();
            for t in g.raw.iter().filter(|t| t.3 < 0.0) {
                let half = t.1 * (0.5 * g.piece);
                grid.entry(key(t.0)).or_default().push((t.0 - half, t.0 + half));
            }
            let mut worst = 0f32;
            for l in g.raw.iter().filter(|l| l.3 > 0.0).step_by(11) {
                let foot = l.0 - l.1 * ((0.4 + sp.leaf.petiole()) * l.3 * sp.blade_m);
                let k = key(foot);
                let mut d = f32::MAX;
                for x in -1..=1 { for y in -1..=1 { for z in -1..=1 {
                    for s in grid.get(&(k + glam::IVec3::new(x, y, z))).into_iter().flatten() {
                        d = d.min(to_segment(foot, s.0, s.1));
                    }
                } } }
                worst = worst.max(d);
            }
            // Shoots start on a tube: a wood point of at least their own thickness.
            let mut wood = std::collections::HashMap::<_, Vec<(Vec3, f32)>>::new();
            for b in &g.chains {
                for (p, r) in b.pts.iter().zip(&b.radii) {
                    wood.entry(key(*p)).or_default().push((*p, *r));
                }
            }
            for s in &g.shoots {
                assert!(wood[&key(*s)].iter().any(|w| w.0.distance(*s) < 1e-4 && w.1 >= 0.7 * SHOOT_R), "{} v{variant}: a shoot in the air", sp.name);
            }
            eprintln!("{:22} v{variant}: {} leaves, {} shoots, pipe exponent {:.2}, farthest leaf foot {:.1} mm", sp.name, g.raw.iter().filter(|l| l.3 > 0.0).count(), g.shoots.len(), g.exponent, worst * 1e3);
            assert!(worst < 0.002, "{} v{variant}: a leaf {worst} m from its twig", sp.name);
        }
    }
}

#[test]
fn no_branch_order_is_missing() {
    for species in 0..4u8 {
        for variant in 0..5 {
            let sp = &SPECIES[species as usize];
            let g = grow(species, variant, 0.5 * (sp.height_m.0 + sp.height_m.1)).unwrap();
            let count = |o: u8| g.orders.iter().filter(|&&x| x == o).count();
            let n: Vec<usize> = (0..6).map(count).collect();
            // Metres of wood in each doubling of the radius, from 3 mm to the trunk.
            let mut metres = vec![0f32; 9];
            for b in &g.chains {
                for (p, r) in b.pts.windows(2).zip(&b.radii) {
                    metres[((r / SHOOT_R).log2().max(0.0) as usize).min(8)] += p[0].distance(p[1]);
                }
            }
            // The shoots themselves are the thinnest wood.
            metres[0] += g.raw.iter().filter(|t| t.3 < 0.0).count() as f32 * g.piece;
            let used = metres.iter().rposition(|&m| m > 0.0).unwrap();
            eprintln!("{:22} v{variant}: branches per order {n:?}, m of wood per doubling {:?}", sp.name, metres.iter().map(|m| m.round() as u32).collect::<Vec<_>>());
            assert!(n.windows(2).all(|w| w[1] > w[0]), "{} v{variant}: {n:?}", sp.name);
            assert!(metres[..=used].iter().all(|&m| m > 0.5), "{} v{variant}: {metres:?}", sp.name);
            // Thin wood is always longer than wood four times as thick.
            assert!((0..used.saturating_sub(1)).all(|i| metres[i] > metres[i + 2]), "{} v{variant}: {metres:?}", sp.name);
        }
    }
}
