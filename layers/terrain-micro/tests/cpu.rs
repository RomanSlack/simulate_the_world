//! CPU tests: recipe derivation, determinism, camera-relative lattice, the cross-fade
//! schedule, and the scale-consistency tables checked on a fresh sample set.

use stw_terrain_micro::GroundRecipe;
use stw_terrain_micro::pass::TABLE_SAMPLES;
use stw_terrain_micro::ground::{Consts, GEOM_PX, OctCam, Schedule, hash4, lowbias32, point_sample};
use stw_terrain_micro::recipe::{Kind, SAND_MEAN};
use stw_terrain_micro::tables::{SUN_BINS, Tables, level_stats, means, sample_points};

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
    let w = Schedule::new(&k).geom_weights(1e-3);
    for p in sample_points(500, 9) {
        let a = point_sample(&k, 3, &cams, &w, p);
        let b = point_sample(&k, 3, &cams, &w, p);
        assert_eq!(a.h.to_bits(), b.h.to_bits());
        assert_eq!(a.top.map(|t| t.1.id), b.top.map(|t| t.1.id));
    }
}

#[test]
fn groups_cross_fade_from_geom_px_one_at_a_time() {
    let k = Consts::new(&GroundRecipe::talus_broads_fork());
    let sch = Schedule::new(&k);
    // the two 1.5 mm octaves (sand and crumb) are one group
    assert_eq!(sch.groups.len(), k.oct.len() - 1);
    for (g, gr) in sch.groups.iter().enumerate() {
        assert_eq!(sch.fade(g, gr.d / GEOM_PX * 1.0001), 0.0); // under GEOM_PX: statistics
        assert_eq!(sch.fade(g, gr.d / GEOM_PX / 2.0), 1.0); // GEOM_PX x 2: geometry
    }
    // at most one group in its cross-fade at any footprint, and the levels never go back
    let mut last = 0;
    for i in 0..4000 {
        let foot = 2f64.powf(-18.0 + 20.0 * (1.0 - i as f64 / 4000.0));
        let partial = (0..sch.groups.len()).filter(|&g| sch.fade(g, foot) > 0.0 && sch.fade(g, foot) < 1.0).count();
        assert!(partial <= 1, "foot {foot}");
        let (l, _) = sch.level(foot);
        assert!(l >= last);
        last = l;
    }
    assert_eq!(last, sch.groups.len());
}

/// Scale consistency (AGENTS.md rule 4) on samples the tables were not built from: at
/// every third level the area means of albedo, sky-lit and sun-lit shading as drawn
/// match the table within 2 to 3% (so the normalized ground has the base's mean at
/// every footprint).
#[test]
fn tables_hold_on_fresh_samples() {
    let k = Consts::new(&GroundRecipe::talus_broads_fork());
    let sch = Schedule::new(&k);
    let t = Tables::build(&k, TABLE_SAMPLES);
    let pts = sample_points(TABLE_SAMPLES, 4242);
    for (l, tl) in t.levels.iter().enumerate().step_by(3) {
        let f = level_stats(&k, &sch, 0x5eed, sch.geom_end(l), &pts);
        for c in 0..3 {
            assert!((f.mean_albedo[c] / tl.mean_albedo[c] - 1.0).abs() < 0.02, "level {l} channel {c}: {:?} vs {:?}", f.mean_albedo, tl.mean_albedo);
        }
        assert!((f.sky / tl.sky - 1.0).abs() < 0.02, "level {l} sky {} vs {}", f.sky, tl.sky);
        for i in 2..SUN_BINS {
            // 5% at the engine's sample count: with exact sun shadows (terrain-micro-0005)
            // more of the ground is shadowed and each estimate of the low-sun factor is
            // noisier (fresh seeds 4242, 777, 1, 2, 3, 99: worst 4.6%, bin 2; was under 3%
            // with the undersampled 8-step shadows). Open question: fewer-variance tables.
            assert!((f.sun[i] / tl.sun[i] - 1.0).abs() < 0.05, "level {l} sun bin {i}: {} vs {}", f.sun[i], tl.sun[i]);
        }
    }
    // far field: nothing drawn, the matrix pixel's albedo ratio and sun factor are 1
    let rows = t.gpu_rows();
    for c in 0..3 {
        assert!((rows[1][c] * rows[2][c] - 1.0).abs() < 1e-5, "{:?} {:?}", rows[1], rows[2]);
    }
    for (a, b) in rows[3].iter().zip(&rows[4]) {
        assert!((a - 1.0).abs() < 1e-5 && (b - 1.0).abs() < 1e-5);
    }
}

/// The geometry is offset by the mean height with every octave drawn, at every level;
/// the mean height of the drawn ground is then off terrain's surface by under half a
/// pixel at the finest footprint of each level.
#[test]
fn mean_height_bias_is_sub_pixel() {
    let k = Consts::new(&GroundRecipe::talus_broads_fork());
    let sch = Schedule::new(&k);
    let pts = sample_points(2048, 77);
    let (m_all, _) = means(&k, 0, &vec![1.0; k.oct.len()], &pts);
    for l in 0..sch.groups.len() {
        // level l + 1 is reached at the end of group l's cross-fade
        let gr = sch.groups[l];
        let foot = gr.d / GEOM_PX / gr.log2_r.exp2();
        let (m, _) = means(&k, 0, &sch.weights_upto(sch.geom_end(l + 1)), &pts);
        let px = (m_all - m) / foot;
        assert!(px.abs() < 0.5, "level {}: mean height {m} vs {m_all}: {px} px at foot {foot}", l + 1);
    }
}
