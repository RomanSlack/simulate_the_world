//! Ports of parts of stand.slang. Each port asserts that the shader still has the line it copies.
use glam::{DMat4, Vec3, Vec4};
use stw_procgen_core::noise::pcg3d;
use stw_trees_conifer_stand::{MIXED_CONIFER, fractions};

const STAND: &str = include_str!("../shaders/stand.slang");

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// The ragged edge between traced trees and the statistical stand belongs to the ground. It was
/// hashed from the map's own cells, so it jumped with every new map.
#[test]
fn the_edge_of_the_traced_trees_stays_when_the_map_moves() {
    let ragged = |ground: [u32; 2], origin: [u32; 2], planet: bool| {
        let c = [0, 1].map(|k| (ground[k] - origin[k] + if planet { origin[k] } else { 0 }) >> 3);
        unit(pcg3d([c[0], c[1], 77])[0])
    };
    let (a, b) = ([1_300_000u32, 640_000], [1_300_156u32, 640_016]);
    let moved = |planet| {
        let at = |k: u32| [b[0] + 40 + k * 2, b[1] + 900 + k];
        (0..1000).filter(|k| ragged(at(*k), a, planet) != ragged(at(*k), b, planet)).count()
    };
    assert!(moved(false) > 900 && moved(true) == 0);
    assert!(STAND.contains("int2(floor(mp.cell)) + int2(F.map_i1.z, F.map_j1.z)) >> 3), 77u)"));
}

/// A rock tip narrower than 4 px has sky at both taps of its normal. The sky's far point is 1e29 m
/// away, the length of the cross product overflows and the normal came out as zero: no sun on the
/// ground, and NaN in the crowns' sky light (a black pixel).
#[test]
fn a_tip_against_the_sky_has_a_normal() {
    let near = 0.5f64;
    let f = 1.0 / (0.5f64 * 0.6).tan();
    let proj = DMat4::from_cols_array(&[f * 9.0 / 16.0, 0.0, 0.0, 0.0, 0.0, f, 0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, near, 0.0]);
    let view = DMat4::from_rotation_y(0.7) * DMat4::from_rotation_x(-0.4);
    let inv = (proj * view).inverse().as_mat4();
    let rel = |px: [f32; 2], d: f32| {
        let q: Vec4 = inv * Vec4::new((px[0] + 0.5) / 1920.0 * 2.0 - 1.0, 1.0 - (px[1] + 0.5) / 1080.0 * 2.0, d.max(1e-30), 1.0);
        q.truncate() / q.w
    };
    let axis = |p: Vec3, a: Vec3, b: Vec3| if (a - p).dot(a - p) < (p - b).dot(p - b) { a - p } else { p - b };
    let d = (near / 9_000.0) as f32;
    let ground = |x: f32, y: f32| rel([x, y], d * (1.0 + 1e-4 * y));
    let (x, y) = (700.0, 300.0);
    let p = ground(x, y);
    let dx = axis(p, rel([x + 2.0, y], 0.0), rel([x - 2.0, y], 0.0));
    let dy = axis(p, ground(x, y + 2.0), rel([x, y - 2.0], 0.0));
    let n = dx.cross(dy);
    let nl = n.length();
    let v = -p / p.length();
    let before = if nl > 0.0 { n / nl } else { v };
    let now = if nl > 0.0 && nl < 1e18 { n / nl } else { v };
    let lit = |n: Vec3| fractions(0.4, &MIXED_CONIFER, v, (v + Vec3::Y * 0.5).normalize(), n, Vec3::Y);
    eprintln!("cross {n}, length {nl}\nthen {before} {:?}\nnow {now} {:?}", lit(before), lit(now));
    assert!(before == Vec3::ZERO || before.is_nan());
    assert!((now.length() - 1.0).abs() < 1e-5);
    assert!(lit(before).kg == 0.0 && lit(before).kc_sky.is_nan());
    assert!(lit(now).kg > 0.5 && lit(now).kc_sky.is_finite());
    assert!(STAND.contains("n = nl > 0.0 && nl < 1e18 ? n / nl : -p / dist;"));
}
