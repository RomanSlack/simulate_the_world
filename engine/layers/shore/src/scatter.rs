//! What lies and grows along the water line, placed by integer hash from the [`crate::field`]:
//! river-worn stones in five sizes, dead stems on the drift line, sedge tufts on turf shores.

use bytemuck::{Pod, Zeroable};
use glam::DVec3;
use rayon::prelude::*;
use stw_planet_shape::cube::finest_to_normal;
use stw_planet_shape::ellipsoid::WGS84;

use crate::field::{Kind, Node, PAGE, STEP, ShoreField, hash, ramp, unit};

pub const MAX_ITEMS: usize = 60_000;
/// Mean radius (m), log2 of the candidate cell in finest units, view distance (m) per class.
pub const STONES: [(f64, u32, f64); 5] = [(0.055, 6, 11.0), (0.14, 7, 34.0), (0.36, 9, 110.0), (0.95, 11, 420.0), (2.3, 13, 600.0)];
/// Cell and distance of stems and sedge.
const STEM: (u32, f64) = (7, 38.0);
const SEDGE: (u32, f64) = (7, 60.0);
pub const K_STEM: u32 = 8;
pub const K_SEDGE: u32 = 9;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct Item {
    /// Foot relative to the build origin (ECEF axes, m); w: radius or length.
    pub pos: [f32; 4],
    /// Ground normal (ECEF axes); w: height of the foot above the water.
    pub up: [f32; 4],
    /// seed, kind (0..4 stone class, 8 stem, 9 sedge), 1 = bedrock near, 0.
    pub id: [u32; 4],
}

/// Near stones (full mesh), far stones, blades.
#[derive(Default)]
pub struct Items {
    pub near: Vec<Item>,
    pub far: Vec<Item>,
    pub blades: Vec<Item>,
}

/// Stones per candidate cell at a place, per class.
fn stones(class: usize, n: &Node) -> f64 {
    let h = n.above();
    let s = n.stony as f64;
    // Washed belt: from the shallows to a little above the bare zone.
    let belt = ramp(-1.3, -0.25, h) * (1.0 - ramp(n.top as f64, n.top as f64 + [0.15, 0.25, 0.5, 0.9, 1.3][class], h));
    let line = (-(h / 0.28).powi(2)).exp();
    match class {
        0 => belt * (0.10 + 0.55 * s) * (0.35 + 0.65 * line),
        1 => belt * (0.04 + 0.50 * s) * (0.35 + 0.65 * line),
        2 => belt * s * (0.10 + 0.34 * line),
        3 => belt * ramp(0.55, 0.95, s) * (0.06 + 0.30 * line),
        _ => belt * ramp(0.60, 0.95, s) * (0.25 + 0.75 * line),
    }
}

/// Items around `eye`, relative to `origin` (ECEF).
pub fn build(f: &ShoreField, face: u8, ci: u64, cj: u64, eye: DVec3, origin: DVec3) -> Items {
    let side = PAGE as u64 * STEP[0];
    let (pi, pj) = ((ci / side) as i64, (cj / side) as i64);
    let r = (STONES[4].2 / 36.0).ceil() as i64;
    let keys: Vec<(i64, i64)> = (-r..=r).flat_map(|y| (-r..=r).map(move |x| (pi + x, pj + y))).collect();
    let parts: Vec<Items> = keys
        .into_par_iter()
        .map(|(a, b)| {
            let mut out = Items::default();
            if a < 0 || b < 0 {
                return out;
            }
            let Some(page) = f.page((0, face, a as u32, b as u32)) else { return out };
            if !page.iter().any(|n| n.kind == Kind::Lake && n.sd.abs() < 8.9) {
                return out;
            }
            let (i0, j0) = (a as u64 * side, b as u64 * side);
            let mid = WGS84.surface_from_normal(finest_to_normal(face, i0 + side / 2, j0 + side / 2));
            let near = |p: DVec3, d: f64| p.distance_squared(eye) < d * d;
            let deep = mid.length() - eye.length();
            let page_d = (mid.distance(eye).powi(2) - deep * deep).max(0.0).sqrt() - 30.0;
            let mut cells = |shift: u32, salt: u32, dist: f64, rho: &dyn Fn(&Node) -> f64, put: &mut dyn FnMut(&mut Items, &Node, DVec3, DVec3, u32)| {
                if page_d > dist {
                    return;
                }
                let n = side >> shift;
                for y in 0..n {
                    for x in 0..n {
                        let (cx, cy) = (((i0 >> shift) + x) as u32, ((j0 >> shift) + y) as u32);
                        let s = hash(cx, cy, salt);
                        let keep = unit(hash(s, 1, salt));
                        // The coarse node decides first: most cells lie off the shore.
                        let (gx, gy) = (((x << shift) / STEP[0]) as usize, ((y << shift) / STEP[0]) as usize);
                        let c = &page[gy * PAGE + gx];
                        if c.kind != Kind::Lake || c.sd.abs() > 8.9 {
                            continue;
                        }
                        let (i, j) = (i0 + (x << shift) + (hash(s, 2, salt) as u64 & ((1 << shift) - 1)), j0 + (y << shift) + (hash(s, 3, salt) as u64 & ((1 << shift) - 1)));
                        let Some(node) = f.at(face, i, j) else { continue };
                        if keep >= rho(&node) {
                            continue;
                        }
                        let nn = finest_to_normal(face, i, j);
                        let p = WGS84.point_from_normal(nn, node.ground);
                        if !near(p, dist) {
                            continue;
                        }
                        // Ground normal from the field, one node to each side.
                        let e = STEP[0];
                        let q = |i: u64, j: u64| f.at(face, i, j).map(|m| WGS84.point_from_normal(finest_to_normal(face, i, j), m.ground));
                        let up = match (q(i + e, j), q(i - e, j), q(i, j + e), q(i, j - e)) {
                            (Some(a), Some(b), Some(c), Some(d)) => {
                                let m = (a - b).cross(c - d).normalize();
                                if m.dot(nn) < 0.0 { -m } else { m }
                            }
                            _ => nn,
                        };
                        put(&mut out, &node, p, up, s);
                    }
                }
            };
            for (class, (size, shift, dist)) in STONES.into_iter().enumerate() {
                cells(shift, 0x700 + class as u32, dist, &|n| stones(class, n), &mut |out, n, p, up, s| {
                    let r = size * (0.62 + 0.95 * unit(hash(s, 9, 0)).powi(2));
                    let d = p.distance(eye);
                    let it = Item {
                        pos: (p - origin).as_vec3().extend(r as f32).to_array(),
                        up: up.as_vec3().extend(n.above() as f32).to_array(),
                        id: [s, class as u32, n.rock as u32, (dist as f32).to_bits()],
                    };
                    if r / d > 0.018 { out.near.push(it) } else { out.far.push(it) }
                });
            }
            cells(STEM.0, 0x710, STEM.1, &|n| {
                let g = (n.above() - n.drift as f64) / 0.035;
                0.85 * (-g * g).exp() * ramp(0.35, 0.6, unit(hash((n.top * 4000.0) as u32, 3, 0)) * 0.3 + 0.35)
            }, &mut |out, n, p, up, s| {
                out.blades.push(Item {
                    pos: (p - origin).as_vec3().extend((0.10 + 0.65 * unit(hash(s, 9, 0)).powi(3)) as f32).to_array(),
                    up: up.as_vec3().extend(n.above() as f32).to_array(),
                    id: [s, K_STEM, 0, (STEM.1 as f32).to_bits()],
                });
            });
            cells(SEDGE.0, 0x711, SEDGE.1, &|n| {
                let h = n.above();
                let turf = 1.0 - n.stony as f64;
                0.75 * ramp(0.35, 0.75, turf) * ramp(-0.14, 0.02, h) * (1.0 - ramp(0.25, 0.5, h)) + 0.05 * ramp(0.0, 0.05, h) * (1.0 - ramp(0.3, 0.6, h)) * (!n.rock) as u32 as f64
            }, &mut |out, n, p, up, s| {
                out.blades.push(Item {
                    pos: (p - origin).as_vec3().extend((0.24 + 0.26 * unit(hash(s, 9, 0))) as f32).to_array(),
                    up: up.as_vec3().extend(n.above() as f32).to_array(),
                    id: [s, K_SEDGE, 0, (SEDGE.1 as f32).to_bits()],
                });
            });
            out
        })
        .collect();
    let mut all = Items::default();
    for p in parts {
        all.near.extend(p.near);
        all.far.extend(p.far);
        all.blades.extend(p.blades);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::tests::{bowl, centre};

    #[test]
    fn stones_line_the_water_and_repeat() {
        let f = bowl();
        let (face, i, j) = centre();
        // 60 m toward one side: the shore of the bowl.
        let eye = WGS84.point_from_normal(finest_to_normal(face, i + 24_000, j), crate::field::tests::LEVEL + 1.5);
        let a = build(&f, face, i + 24_000, j, eye, eye);
        assert!(a.near.len() + a.far.len() > 50, "{} {}", a.near.len(), a.far.len());
        assert!(a.near.len() + a.far.len() + a.blades.len() < MAX_ITEMS);
        assert!(a.near.iter().chain(&a.far).all(|s| (-1.4..2.0).contains(&s.up[3])));
        let b = build(&bowl(), face, i + 24_000, j, eye, eye);
        assert_eq!(a.near, b.near);
        assert_eq!(a.blades, b.blades);
    }
}
