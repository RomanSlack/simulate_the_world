//! What ADR 0112 promises about loose rock, held against the generator itself. No data, no GPU.

use super::*;
use stw_planet_shape::{ecef_to_geodetic, normal_from_geodetic, normal_to_key};

const FACE: u8 = 1;
const O: u64 = 1 << 31;
const M: f64 = 0.00246; // metres per finest unit here, about

fn at(m: f64) -> u64 {
    (O as f64 + m / M) as u64
}

/// Height along +i: a cliff of 60 degrees and 60 m, a 33 degree apron of 90 m, near flat ground.
fn profile(x: f64) -> f64 {
    if x < 0.0 { -x * 1.73 } else if x < 90.0 { -0.65 * x } else { -58.5 - 0.05 * (x - 90.0) }
}

/// The cliff, its heights off by up to `noise` metres (hashed per point).
fn cliff(noise: f64) -> Talus {
    let h = move |i: u64, j: u64| profile((i as f64 - O as f64) * M) + noise * (2.0 * unit(key3(i as u32, j as u32, 9)) - 1.0);
    let ground: GroundFn = Arc::new(move |face, i, j, _| {
        let p = |i: u64, j: u64| {
            let (la, lo) = geodetic_from_normal(finest_to_normal(face, i, j));
            geodetic_to_ecef(la, lo, h(i, j))
        };
        let e = 512;
        let n = (p(i + e, j) - p(i - e, j)).cross(p(i, j + e) - p(i, j - e)).normalize();
        (h(i, j), if n.dot(finest_to_normal(face, i, j)) < 0.0 { -n } else { n })
    });
    Talus::new(ground, Arc::new(|_, i, _| (if i < O { 1.0 } else { 0.4 }, 2)))
}

/// Tiles of a layer along the fall line from `a` to `b` metres, near j = 3 m.
fn tiles(layer: u8, a: f64, b: f64) -> Vec<TileKey> {
    let s = 32 - tile_level(layer);
    let (lo, hi) = ((at(a) >> s) as u32, (at(b) >> s) as u32);
    let step = ((hi - lo) / 6).max(1) as usize;
    (lo..=hi).step_by(step).map(|i| (layer, FACE, i, (at(3.0) >> s) as u32)).collect()
}

struct Solid<'a> {
    b: &'a Block,
    corners: Vec<DVec3>, // from the block's centre
    faces: Vec<(DVec3, f64)>,
}

fn solid<'a>(t: &Talus, b: &'a Block) -> Solid<'a> {
    let corners = t.corners[b.kind as usize].iter().map(|c| b.axes * (*c * b.half)).collect();
    let faces = t.planes[b.kind as usize].iter().map(|&(n, d)| {
        let m = b.axes * (n / b.half);
        (m / m.length(), d / m.length())
    });
    Solid { b, corners, faces: faces.collect() }
}

/// Distance between two solids along the best of their face normals; below 0 they overlap by that.
fn apart(a: &Solid, b: &Solid) -> f64 {
    let one = |a: &Solid, b: &Solid| {
        let c = b.b.centre - a.b.centre;
        a.faces.iter().map(|(n, d)| b.corners.iter().map(|p| (*p + c).dot(*n)).fold(f64::MAX, f64::min) - d).fold(f64::MIN, f64::max)
    };
    one(a, b).max(one(b, a))
}

/// Height of the lowest corner over the ground plane at the block, and the block's extent across it.
fn clearance(t: &Talus, s: &Solid) -> (f64, f64) {
    let (lat, lon, _) = ecef_to_geodetic(s.b.centre);
    let up = normal_from_geodetic(lat, lon);
    let (k, _) = normal_to_key(up, 30);
    let (i, j) = ((k.i as u64) << 2, (k.j as u64) << 2);
    let (g, n, _) = t.point(k.face, i, j, 24);
    let c = s.corners.iter().map(|p| (*p + s.b.centre - g).dot(n)).fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    (c.0, c.1 - c.0)
}

#[test]
fn measure() {
    let t = cliff(0.0);
    for layer in 0..LAYERS as u8 {
        let ks = tiles(layer, 8.0, 80.0);
        let (mut free, mut n, mut hi, mut lo, mut deep) = (0, 0, 0.0f64, 0.0f64, Vec::new());
        for k in ks {
            let tile = t.tile(k);
            for b in tile.iter().take(200) {
                let s = solid(&t, b);
                let (gap, tall) = clearance(&t, &s);
                let (lat, lon, _) = ecef_to_geodetic(b.centre);
                let (c, _) = normal_to_key(normal_from_geodetic(lat, lon), 30);
                let mut near = t.below(layer, FACE, (c.i as u64) << 2, (c.j as u64) << 2, b.centre, 2.0 * b.half.x);
                near.extend(tile.iter().filter(|o| o.seed != b.seed && o.centre.distance(b.centre) < 1.5 * (o.half.x + b.half.x)));
                let sep: Vec<f64> = near.iter().map(|o| apart(&s, &solid(&t, o))).collect();
                n += 1;
                let touch = sep.iter().any(|&d| d < 0.03 * tall);
                if gap > 0.03 * tall && !touch {
                    free += 1;
                    hi = hi.max(gap / tall);
                }
                if gap > 0.0 && !touch { hi = hi.max(gap / tall); }
                lo = lo.min(gap / tall);
                deep.push(-sep.iter().copied().fold(0.0, f64::min) / (2.0 * b.half.z));
            }
        }
        deep.sort_by(f64::total_cmp);
        let q = |p: f64| deep.get(((deep.len() as f64 - 1.0) * p) as usize).copied().unwrap_or(0.0);
        eprintln!("layer {layer:2} class {} n {n:5}: floating {free:3} by up to {hi:.2} heights; buried up to {:.2}; overlap p50 {:.2} p90 {:.2} p99 {:.2} max {:.2} of thickness", size_class(layer), -lo, q(0.5), q(0.9), q(0.99), q(1.0));
    }
}
