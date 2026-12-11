//! CPU tests: recipe derivation, determinism, camera-relative lattice, and the
//! scale-consistency tables checked on a fresh sample set.

use stw_terrain_micro::GroundRecipe;
use stw_terrain_micro::ground::{Consts, OctCam, hash4, lowbias32, point_sample, weights};
use stw_terrain_micro::recipe::{Kind, SAND_MEAN};
use stw_terrain_micro::tables::{ENTRIES, Tables, foot_of, means, sample_points};

#[test]
fn matrix_composite_reproduces_the_fine_earth_colour() {
    let r = GroundRecipe::talus_broads_fork();
    let m = r.matrix_rgb();
    // forward composite, fine to coarse: crumbs take the matrix colour, sand its own
    let mut c = m;
    for o in r.octaves.iter().rev() {
        for i in 0..3 {
            c[i] = match o.kind {
                Kind::Sand => (1.0 - o.cover) * c[i] + o.cover * SAND_MEAN[i],
                Kind::Crumb => (1.0 - o.cover) * c[i] + o.cover * m[i],
                Kind::Rock => c[i],
            };
        }
    }
    for i in 0..3 {
        assert!((c[i] - r.fine_earth_rgb[i]).abs() < 1e-12, "{c:?} vs {:?}", r.fine_earth_rgb);
    }
}

#[test]
fn hashes_are_pinned() {
    // a change here re-rolls every grain on the planet: it needs a log entry
    // (values from an independent Python implementation of lowbias32)
    assert_eq!(lowbias32(0), 0);
    assert_eq!(lowbias32(1), 0x6889_90c0);
    assert_eq!(lowbias32(0xdead_beef), 0xe628_c683);
    assert_eq!(hash4(1, -2, 3, 4), 0xbf39_fbeb);
}

#[test]
fn camera_relative_lattice_gives_the_same_ground_from_any_camera() {
    let k = Consts::new(&GroundRecipe::talus_broads_fork());
    let w = vec![1.0; k.oct.len()];
    let pts = sample_points(2000, 5);
    // two cameras 12.3 km and 7 m from the region anchor; the same world points
    let cam_a = [12_345.678_9, -9_876.543_21];
    let cam_b = [cam_a[0] + 7.25, cam_a[1] - 3.5];
    let ca: Vec<OctCam> = k.oct.iter().map(|o| OctCam::new(cam_a, o.cell as f64)).collect();
    let cb: Vec<OctCam> = k.oct.iter().map(|o| OctCam::new(cam_b, o.cell as f64)).collect();
    let mut same = 0;
    for p in &pts {
        let q = [p[0] * 0.1, p[1] * 0.1]; // within 6.4 m of camera a
        let sa = point_sample(&k, 77, &ca, &w, q);
        let sb = point_sample(&k, 77, &cb, &w, [q[0] - 7.25, q[1] + 3.5]);
        assert!((sa.h - sb.h).abs() < 1e-6, "{} vs {}", sa.h, sb.h);
        if sa.top.map(|t| (t.0, t.1.id)) == sb.top.map(|t| (t.0, t.1.id)) {
            same += 1;
        }
    }
    // identity may differ only at height ties (f32 cell offsets)
    assert!(same >= pts.len() - 2, "{same} of {}", pts.len());
}

#[test]
fn point_samples_are_deterministic() {
    let k = Consts::new(&GroundRecipe::talus_broads_fork());
    let cams = vec![OctCam::default(); k.oct.len()];
    let w = weights(&k, 1e-3);
    for p in sample_points(500, 9) {
        let a = point_sample(&k, 3, &cams, &w, p);
        let b = point_sample(&k, 3, &cams, &w, p);
        assert_eq!(a.h.to_bits(), b.h.to_bits());
        assert_eq!(a.top.map(|t| t.1.id), b.top.map(|t| t.1.id));
    }
}

#[test]
fn octaves_fade_in_between_1_and_4_px() {
    let k = Consts::new(&GroundRecipe::talus_broads_fork());
    for (o, oc) in k.oct.iter().enumerate() {
        let d = oc.d as f64;
        assert_eq!(weights(&k, d * 1.0001)[o], 0.0); // under 1 px: not geometry
        assert_eq!(weights(&k, d / 4.0)[o], 1.0); // 4 px: full height
        let w = weights(&k, d / 2.0)[o];
        assert!(w > 0.0 && w < 1.0);
    }
}

/// Scale consistency (AGENTS.md rule 4) on samples the tables were not built from:
/// mean height of the drawn ground minus the table's mean within 1% of the largest
/// grain drawn at that footprint, and the albedo ratio's mean within 2% of 1.
#[test]
fn tables_hold_on_fresh_samples() {
    let k = Consts::new(&GroundRecipe::talus_broads_fork());
    let t = Tables::build(&k, 2048);
    let pts = sample_points(2048, 4242);
    for i in (0..ENTRIES).step_by(6) {
        let foot = foot_of(i);
        let w = weights(&k, foot);
        let (mh, ma) = means(&k, 0x5eed, &w, &pts);
        let (th, ta) = t.lookup(foot);
        let dmax = k.oct.iter().zip(&w).filter(|(_, w)| **w > 0.0).map(|(o, _)| o.d as f64).fold(0.0, f64::max);
        if dmax > 0.0 {
            assert!((mh - th).abs() <= 0.01 * dmax, "foot {foot}: mean h {mh} vs table {th} (largest grain {dmax})");
        } else {
            assert_eq!(mh, 0.0);
        }
        for c in 0..3 {
            assert!((ma[c] / ta[c] - 1.0).abs() < 0.02, "foot {foot} channel {c}: {} vs {}", ma[c], ta[c]);
        }
    }
    // far field: nothing resolved, the drawn albedo is the matrix and the ratio maps it to the area mean
    let (_, a_far_drawn) = t.lookup(10.0);
    for (a, m) in a_far_drawn.iter().zip(k.matrix) {
        assert!((a - m).abs() < 1e-12);
    }
}
