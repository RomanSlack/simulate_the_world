//! The grove canopy (ADR 0189) against the stems of the near trees.
use stw_trees_broadleaf::groves::{self, BLOCK};

#[test]
fn crown_radius_follows_the_measured_allometry() {
    // FVS Utah on 8,746 Wasatch aspens: 0.349 h^0.69 (docs/research/crown-allometry.md).
    for h in [6.0f32, 9.0, 12.0, 16.0, 20.0] {
        let (want, got) = (0.349 * h.powf(0.69), groves::crown_radius(h));
        assert!((got / want - 1.0).abs() < 0.08, "{h} m: {got} against {want}");
    }
}

/// Every canopy tree is a near stem, windows agree where they overlap, and dropping all but the
/// tallest stem of a cell keeps the canopy's cover within 0.06.
#[test]
fn the_canopy_is_made_of_the_near_stems() {
    if !stw_ecology::clones::groves_on() {
        return; // STW_ASPEN=0 plants none
    }
    let dir = stw_ecology::CommunityField::default_dir().join("dive");
    let Ok(field) = stw_ecology::CommunityField::load(&dir) else {
        eprintln!("skipped: no ecology field at {}", dir.display());
        return;
    };
    let flat = |_: f64, _: f64| 2500.0;
    let n = stw_planet_shape::ellipsoid::normal_from_geodetic(40.6295f64.to_radians(), (-111.6418f64).to_radians());
    let (k, _) = stw_planet_shape::cube::normal_to_key(n, 21);
    let (side, i0, j0) = (4 * BLOCK as usize, (k.i / BLOCK - 2) * BLOCK, (k.j / BLOCK - 2) * BLOCK);
    let canopy = groves::cells(&field, k.face, i0, j0, side, &flat);
    let mut stems = Vec::new();
    for b in 0..4 {
        for a in 0..4 {
            stems.extend(groves::block(&field, k.face as u32, i0 / BLOCK + a, j0 / BLOCK + b, &flat));
        }
    }
    let at: std::collections::BTreeSet<_> = stems.iter().map(|s| (s.i >> 3, s.j >> 3, s.height_m.to_bits())).collect();
    assert!(canopy.len() > 1000, "{} canopy trees", canopy.len());
    assert!(canopy.iter().all(|t| at.contains(&(t.ci << 8 | t.jit[0] as u32, t.cj << 8 | t.jit[1] as u32, t.height_m.to_bits()))));
    // A window with another corner holds the same trees.
    let (w, m) = (groves::cells(&field, k.face, i0 + 20, j0 + 44, 60, &flat), |t: &&groves::CellTree| (i0 + 20..i0 + 80).contains(&t.ci) && (j0 + 44..j0 + 104).contains(&t.cj));
    assert_eq!(w, { let mut v: Vec<_> = canopy.iter().filter(m).copied().collect(); v.sort_by_key(|t| (t.ci / BLOCK, t.cj / BLOCK, t.cj, t.ci)); let mut u = w.clone(); u.sort_by_key(|t| (t.ci / BLOCK, t.cj / BLOCK, t.cj, t.ci)); if u == v { w.clone() } else { v } });
    // Crown discs over a 0.5 m raster, in units of site cells of 4.4 m.
    let cover = |discs: &[(f64, f64, f64)]| {
        let px = side * 8;
        let mut hit = vec![false; px * px];
        for &(x, y, r) in discs {
            let (x, y, r) = (x * 8.0, y * 8.0, r / 4.4 * 8.0);
            for v in (y - r).max(0.0) as usize..((y + r) as usize + 1).min(px) {
                for u in (x - r).max(0.0) as usize..((x + r) as usize + 1).min(px) {
                    hit[v * px + u] |= (u as f64 + 0.5 - x).hypot(v as f64 + 0.5 - y) < r;
                }
            }
        }
        hit.iter().filter(|h| **h).count() as f64 / (px * px) as f64
    };
    let near = cover(&stems.iter().map(|s| (s.i as f64 / 2048.0 - i0 as f64, s.j as f64 / 2048.0 - j0 as f64, groves::crown_radius(s.height_m) as f64)).collect::<Vec<_>>());
    let far = cover(&canopy.iter().map(|t| ((t.ci - i0) as f64 + t.jit[0] as f64 / 256.0, (t.cj - j0) as f64 + t.jit[1] as f64 / 256.0, t.radius_m as f64)).collect::<Vec<_>>());
    eprintln!("{} stems, {} canopy trees ({} dead); crown cover near {near:.3}, canopy {far:.3}", stems.len(), canopy.len(), canopy.iter().filter(|t| t.kind == 1).count());
    assert!((near - far).abs() < 0.06, "cover near {near:.3}, canopy {far:.3}");
}
