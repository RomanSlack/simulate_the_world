//! The promises of ADR 0026 (extra trees), 0046 (grounding), 0094 (leaf counts) and 0113 (dead
//! stems) that live inside the pass.
#[path = "../../tests/common/mod.rs"]
mod common;

use super::*;
use crate::species::COYOTE_WILLOW;

fn crowns() -> &'static [crate::crown::Crown] {
    static L: std::sync::OnceLock<Vec<crate::crown::Crown>> = std::sync::OnceLock::new();
    L.get_or_init(library)
}

/// The wood of every tree reaches the ground on a 35 degree slope, whichever way it falls, at
/// every level of detail, and each stem has a contact for the ground's shade.
#[test]
fn every_trunk_reaches_the_ground_on_a_slope() {
    let slope = 35f32.to_radians().tan();
    for c in crowns() {
        let a = &c.arch;
        let sp = &SPECIES[a.species as usize];
        let mut stems = 0;
        for (l, m) in a.bark.iter().enumerate() {
            let (mut verts, mut idx) = (m.vertices.clone(), m.indices.clone());
            let collars = flare_roots(&mut verts, &mut idx, 0);
            assert!(collars.len() >= sp.stems.0 as usize && (l == 0 || collars.len() == stems), "{} v{} level {l}: {} stems", sp.name, a.variant, collars.len());
            stems = collars.len();
            assert!(collars.iter().all(|c| c[2] > 0.0 && c.iter().all(|v| v.is_finite())));
            // Rings below the soil, one per stem: the lowest has the most negative uv.y.
            let deep: Vec<&Vertex> = verts[m.vertices.len()..].iter().filter(|v| v.uv[1] < 0.0).collect();
            assert!(!deep.is_empty());
            let gap = deep.iter().map(|v| v.pos[2] + slope * v.pos[0].hypot(v.pos[1])).fold(f32::MIN, f32::max);
            assert!(gap < 0.0, "{} v{} level {l} ({} m): the foot hangs {gap:.2} m over the slope", sp.name, a.variant, a.height_m);
        }
    }
}

/// The draw holds every leaf the vertex shader keeps: `k` as in `leaves_vs`.
#[test]
fn leaf_draws_hold_the_leaves_the_shader_keeps() {
    for n in [5_000u32, 22_001, 350_000] {
        for scale in [0.05f32, 0.2, 0.7, 1.0, 1.6] {
            let full = n as f32 * scale.min(1.0).powi(2);
            let mut want = 0.01f32;
            while want < 1e9 {
                let k = want.clamp(24f32.min(full), full);
                let drawn = leaf_draw(n, leaf_level(n as f32, full, want));
                assert!(drawn as f32 >= k.ceil().min(n as f32), "{drawn} of {n} leaves drawn, the shader keeps {k} (scale {scale})");
                assert!(drawn as f32 <= 2.1 * k.max(25.0) + 2.0 || drawn as f32 <= n as f32 / (1u32 << (LEAF_LEVELS - 1)) as f32 + 1.0, "{drawn} drawn for {k}");
                want *= 1.013;
            }
        }
    }
}

/// ADR 0046: the 16 nearest contacts; the last ones shrink to nothing before another takes their
/// place, so the ground's shade does not jump.
#[test]
fn contacts_change_without_a_jump() {
    let stem = |d: f32| (d, glam::Vec4::new(d, 0.0, 0.0, 0.3));
    let far: Vec<_> = (0..40).rev().map(|k| stem(2.0 + k as f32)).collect();
    let all = contacts(far.clone());
    assert!(all.windows(2).all(|w| w[0][0] <= w[1][0]) && all[0][3] == 0.3);
    // A stem walks from far away to the eye.
    let radius = |c: &[[f32; 4]; 16], x: f32| c.iter().find(|r| r[0] == x).map_or(0.0, |r| r[3]);
    let mut last = contacts(far.clone());
    for k in 0..6000 {
        let mut roots = far.clone();
        roots.push(stem(30.005 - 0.005 * k as f32));
        let now = contacts(roots);
        for x in (0..40).map(|k| 2.0 + k as f32) {
            assert!((radius(&now, x) - radius(&last, x)).abs() < 0.002, "step {k}: the stem at {x} m jumps");
        }
        last = now;
    }
    assert!(contacts(vec![stem(64.0), stem(80.0)]).iter().all(|r| r[3] == 0.0));
    assert_eq!(contacts(Vec::new()), [[0.0; 4]; 16]);
}

/// ADR 0026: without extra trees nothing changes, with them they come after this layer's own, at
/// their base, height and yaw, with their own archetypes; f(d) hands over once and completely.
#[test]
fn extra_trees_leave_our_own_as_they_are() {
    assert_eq!(LeafShape::Needles as u32, 4);
    let mut lib: Vec<Archetype> = crowns().iter().map(|c| c.arch.clone()).collect();
    let own = lib.len() as u32;
    lib.push(Archetype { height_m: 10.0, ..lib[0].clone() });
    let (lat, lon) = (40.62f64.to_radians(), (-111.72f64).to_radians());
    let at = |e: f64| stw_planet_shape::geodetic_to_ecef(lat, lon + e * 1.0e-7, 1_800.0);
    let key = stw_procgen_core::ObjectKey { cell: stw_procgen_core::CellKey { face: 0, level: 22, i: 1, j: 2 }, layer: 0, index: 0 };
    let trees: Vec<Tree> = (0..20u32).map(|k| Tree { key, base: at(k as f64), species: (k % 10) as u8, height_m: 2.0 + k as f32, look: [k, 7 * k, k << 27, k] }).collect();
    // A willow of another layer names one of our own crowns by an index before the first extra one.
    let willow = (COYOTE_WILLOW as u32 * VARIANTS).wrapping_sub(own);
    let ext = [(0, 5.0f32, 0.4f32), (willow + 3, 2.0, -1.0)].map(|(archetype, height_m, fade_u)| ExtTree { base: at(-50.0), archetype, height_m, yaw: 1.0, seed: 9, fade_u });
    let (without, with) = (to_placed(lat, lon, &trees, &[], own, &lib), to_placed(lat, lon, &trees, &ext, own, &lib));
    assert_eq!(without.trees.len(), 20);
    assert_eq!(with.trees[..20], without.trees[..]);
    assert!(without.trees.iter().all(|t| t.5 < 0.0 && t.4 < own));
    let (a, b) = (with.trees[20], with.trees[21]);
    assert_eq!((a.1, a.3, a.4, a.5), (0.5, 9, own, 0.4));
    assert_eq!((lib[b.4 as usize].species, lib[b.4 as usize].variant), (COYOTE_WILLOW, 3));
    assert!((with.anchor + with.enu * DVec3::from(a.0)).distance(ext[0].base) < 1e-6);
    assert!((a.2[0] - 1f32.cos()).abs() < 1e-6 && (a.2[1] - 1f32.sin()).abs() < 1e-6);

    let mut last = 1.0;
    for d in 0..1500 {
        let f = handover(d as f64, [1000.0, 800.0]);
        assert!((0.0..=1.0).contains(&f) && f <= last && last - f < 0.01);
        assert!((d > 800 || f == 1.0) && (d < 1000 || f == 0.0));
        last = f;
    }
}

/// The CPU leaves the leaves off exactly the stems whose bark the shader draws as dead.
#[test]
fn dead_stems_agree_with_the_shader() {
    let src = include_str!("../../shaders/aspen.slang");
    let code = format!("{}{}", common::function(src, "asp_hash"), common::function(src, "dead_stem"));
    let v = common::run("dead-twin", &code, "for (uint k = 0; k < 20000u; k++) printf(\"%d\\n\", int(dead_stem(k * 2654435761u, k % 3u == 0u ? .5f : .51f)));", &[]);
    assert_eq!(v.len(), 20_000);
    for (k, d) in v.iter().enumerate() {
        assert_eq!(dead_stem((k as u32).wrapping_mul(2_654_435_761), if k % 3 == 0 { 0.5 } else { 0.51 }), *d == 1.0, "seed {k}");
    }
}
