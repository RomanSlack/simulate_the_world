//! `light.sky_vis` at a skyline, on the CPU: an f32 port of the normal and the sky integral of
//! `shaders/sun_vis.slang` for a land pixel right under the sky, over a flat horizon.

use glam::Vec3;
use std::f32::consts::{FRAC_PI_4, PI};

const SIZE: [i32; 2] = [1920, 1080];
const NEAR: f32 = 0.1;
/// First row of land; the rows above it are sky (depth 0).
const CREST: i32 = 500;

/// Camera-relative position of a pixel (y up, looking along -z, reversed-Z infinite projection).
fn position(px: [i32; 2], depth: f32) -> Vec3 {
    let t = 22.5f32.to_radians().tan();
    let x = (px[0] as f32 + 0.5) / SIZE[0] as f32 * 2.0 - 1.0;
    let y = 1.0 - (px[1] as f32 + 0.5) / SIZE[1] as f32 * 2.0;
    Vec3::new(x * t * SIZE[0] as f32 / SIZE[1] as f32, y * t, -1.0) * (NEAR / depth.max(1e-30))
}

/// Depth of a slope of 35 degrees that faces the camera, its crest `dist` metres away, seen over `rows` rows.
fn depth(row: i32, dist: f32, rows: i32) -> f32 {
    if row < CREST || row >= CREST + rows {
        return 0.0;
    }
    let y = |r: i32| (1.0 - (r as f32 + 0.5) / SIZE[1] as f32 * 2.0) * 22.5f32.to_radians().tan();
    let s = 35f32.to_radians().tan();
    NEAR * (y(row) - s) / ((y(CREST) - s) * dist)
}

fn towards_camera(n: Vec3, p: Vec3) -> Vec3 {
    if n.dot(p) > 0.0 { -n } else { n }
}

/// `vis_normal` of the 2 x 2 quad that starts at `quad_row`.
fn quad_normal(px: [i32; 2], quad_row: i32, dist: f32) -> Vec3 {
    let at = |x: i32, y: i32| position([x, y], depth(y, dist, 999));
    let n = (at(px[0] + 1, px[1]) - at(px[0], px[1])).cross(at(px[0], quad_row + 1) - at(px[0], quad_row));
    let len = n.dot(n).sqrt();
    towards_camera(if len > 0.0 { n / len } else { Vec3::Y }, at(px[0], px[1]))
}

/// `near_normal` with the guard of its caller.
fn near_normal(px: [i32; 2], dist: f32, rows: i32) -> Vec3 {
    let z = depth(px[1], dist, rows);
    let p = position(px, z);
    let edge = |o: [i32; 2]| {
        let (q0, q1) = ([px[0] - o[0], px[1] - o[1]], [px[0] + o[0], px[1] + o[1]]);
        let (z0, z1) = (depth(q0[1], dist, rows), depth(q1[1], dist, rows));
        if (z1 - z).abs() < (z0 - z).abs() { position(q1, z1) - p } else { p - position(q0, z0) }
    };
    let n = edge([1, 0]).cross(edge([0, 1]));
    let n = towards_camera(n / n.dot(n).sqrt(), p);
    if n.dot(n) > 0.5 { n } else { -p.normalize() }
}

/// `sky_sector` summed over 16 sectors with a flat horizon, over 8.
fn sky_visibility(n: Vec3) -> f32 {
    let sum: f32 = (0..16)
        .map(|k| {
            let az = k as f32 * PI / 8.0;
            let (nu, nd) = (n.y, n.dot(Vec3::new(az.sin(), 0.0, -az.cos())));
            let a = (-nd).atan2(nu.max(1e-4)).max(0.0);
            (nd * (FRAC_PI_4 - 0.5 * a - 0.5 * a.sin() * a.cos()) + nu * 0.5 * a.cos() * a.cos()).max(0.0)
        })
        .sum();
    (sum / 8.0).clamp(0.0, 1.0)
}

/// Land one pixel under the sky sees the same sky as the land below it. The depth quad there reaches
/// into the sky (1e29 m away), which leaves a normal of zero: visibility 0, a dark line on every crest.
#[test]
fn land_under_the_skyline_keeps_its_sky() {
    let open = 0.5 * (1.0 + 35f32.to_radians().cos());
    for dist in [200.0, 2_000.0, 10_000.0] {
        let quad = sky_visibility(quad_normal([960, CREST], CREST - 1, dist));
        assert!(quad < 0.01, "the quad normal is no longer broken here ({quad}): this test can go");
        let near = sky_visibility(near_normal([960, CREST], dist, 999));
        assert!((near - open).abs() < 0.02, "{dist} m: {near} instead of {open}");
        // One row of land with sky above and below: no slope to be had, about half the sky.
        let strip = sky_visibility(near_normal([960, CREST], dist, 1));
        assert!((0.4..0.8).contains(&strip), "{dist} m: a single row sees {strip}");
    }
    // The port above is what the shader does only while the sky term takes the neighbours' normal.
    let shader = include_str!("../shaders/sun_vis.slang");
    assert!(shader.contains("float3 n_sky = near_normal("), "the sky term uses the depth quad's normal");
}
