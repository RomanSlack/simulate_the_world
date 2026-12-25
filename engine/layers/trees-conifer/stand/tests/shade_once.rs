//! Every conifer shadow falls once: from trees-broadleaf's sun map or from the stand's trace of
//! the tree map (CPU twin of `sun_map_share` and `near_draws` in shaders/spires.slang).
use glam::Vec3;
use stw_trees_conifer_stand::pass::HANDOVER_M;

const APP: &str = include_str!("../../../../apps/stw/shaders/app.slang");
const TREES: &str = include_str!("../../../trees-broadleaf/src/pass.rs");
const SPIRES: &str = include_str!("../shaders/spires.slang");

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn sun_map_share(p: Vec3, l: Vec3) -> f32 {
    if p.dot(l).abs() > 512.0 {
        return 0.0;
    }
    let r = l.cross(if l.z.abs() < 0.95 { Vec3::Z } else { Vec3::Y }).normalize();
    1.0 - smoothstep(0.84, 0.998, p.dot(r).abs().max(p.dot(l.cross(r)).abs()) / 256.0)
}

fn near_draws(fade: u32, d: f32) -> bool {
    let [outer, inner] = HANDOVER_M.map(|v| v as f32);
    (fade as f32 + 0.5) / 256.0 < 1.0 - smoothstep(inner, outer, d)
}

/// How often a tree's shadow falls on ground at p, over all its hashes: by the sun map, by the trace.
fn falls(p: Vec3, l: Vec3) -> [f32; 2] {
    let (share, d) = (sun_map_share(p, l), p.length());
    let (mut map, mut trace) = (0.0, 0.0);
    for fade in 0..256 {
        for jit in 0..256 {
            let near = near_draws(fade, d);
            map += if near { share } else { 0.0 };
            trace += if (jit as f32 + 0.5) / 256.0 < share && near { 0.0 } else { 1.0 };
        }
    }
    [map, trace].map(|v| v / 65_536.0)
}

#[test]
fn a_shadow_falls_once() {
    // The weights the resolve reads the map with, and the map's size.
    assert!(APP.contains("float weight = 1.0 - smoothstep(.84, .998, edge);"));
    assert!(TREES.contains("(v / 256.0).extend(") && TREES.contains("(sun / 1024.0).extend(0.5)"));
    assert!(SPIRES.contains("1.0 - smoothstep(0.84, 0.998, ") && SPIRES.contains("abs(dot(p, l)) > 512.0"));
    let mut worst = [0.0f32, 2.0];
    for height in [20.0f32, 45.0, 65.0] {
        let e = height.to_radians();
        let l = Vec3::new(0.0, e.cos(), e.sin());
        for (name, az) in [("toward the sun", 0.0f32), ("across", 90.0), ("away", 180.0)] {
            let a = az.to_radians();
            for d in (120..=460).step_by(20).map(|d| d as f32) {
                let [map, trace] = falls(Vec3::new(a.sin(), a.cos(), 0.0) * d, l);
                assert!((map + trace - 1.0).abs() < 0.01, "sun {height}, {d} m {name}: map {map} + trace {trace}");
                // Before: the ground's trace came in over 180 to 250 m, near trees had none.
                let ground = map + smoothstep(180.0, 250.0, d);
                worst = [worst[0].max(ground), worst[1].min(map)];
                if d % 40.0 == 0.0 {
                    eprintln!("sun {height:2} {d:3} m {name:14}: ground {ground:.2}, near trees {map:.2} before; both 1.00 now");
                }
            }
        }
    }
    assert!(worst[0] > 1.9 && worst[1] < 0.01, "the fault this guards against: {worst:?}");
}
