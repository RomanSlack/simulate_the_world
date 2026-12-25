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

/// Everything a block of `tile` can touch: all blocks around it that settle before it, and its own layer.
fn around(t: &Talus, key: TileKey, b: &Block) -> Vec<Block> {
    let (lat, lon, _) = ecef_to_geodetic(b.centre);
    let (c, _) = normal_to_key(normal_from_geodetic(lat, lon), 30);
    let mut near = t.below(key.0, FACE, (c.i as u64) << 2, (c.j as u64) << 2, b.centre, 2.0 * b.half.x);
    for q in 0..9 {
        let same = t.tile((key.0, key.1, key.2 + q % 3 - 1, key.3 + q / 3 - 1));
        near.extend(same.iter().filter(|o| o.seed != b.seed && o.centre.distance(b.centre) < 1.5 * (o.half.x + b.half.x)));
    }
    near
}

/// The lattice cells the blocks of a tile came from.
fn standing(t: &Talus, key: TileKey) -> Vec<Slot> {
    let there: std::collections::HashSet<u32> = t.tile(key).iter().map(|b| b.seed).collect();
    let n = TILE;
    (0..n * n).filter_map(|k| t.slot(key.0, FACE, key.2 * n + k % n, key.3 * n + k / n)).filter(|s| there.contains(&s.seed)).collect()
}

/// Some blocks of every layer, down the apron and its toe.
fn sample(t: &Talus) -> Vec<(TileKey, Block)> {
    let keys = (0..LAYERS as u8).flat_map(|l| tiles(l, 8.0, 80.0));
    keys.flat_map(|k| t.tile(k).iter().step_by(7).take(30).map(|b| (k, *b)).collect::<Vec<_>>()).collect()
}

/// Decision 4: every block lies on the ground or against another block. Measured on 10,539 blocks:
/// 47 miss both by over 3% of their height, the worst by a quarter of it (4 cm).
#[test]
fn no_block_floats() {
    let t = cliff(0.0);
    let all = sample(&t);
    let mut loose = 0;
    for (k, b) in &all {
        let s = solid(&t, b);
        let (ground, tall) = clearance(&t, &s);
        if ground <= 0.03 * tall {
            continue;
        }
        let gap = around(&t, *k, b).iter().map(|o| apart(&s, &solid(&t, o))).fold(ground, f64::min) / tall;
        loose += (gap > 0.03) as usize;
        assert!(gap < 0.35, "layer {}: a block {tall:.2} m high hangs {gap:.2} of its height from everything", k.0);
    }
    assert!(all.len() > 1000 && loose * 100 <= all.len(), "{loose} of {} blocks touch nothing", all.len());
}

/// Decision 4, "buried by a hashed share" (up to 0.46 in the code) of the plane through its ground
/// samples; against the ground under its centre that is at most 0.64 measured.
#[test]
fn no_block_is_buried_deeper_than_two_thirds() {
    let t = cliff(0.0);
    for (k, b) in sample(&t) {
        let (ground, tall) = clearance(&t, &solid(&t, &b));
        assert!(ground > -0.67 * tall, "layer {}: {:.2} of a block {tall:.2} m high is buried", k.0, -ground / tall);
    }
}

/// Decision 4, "dropped if it has no room": two blocks of a layer stand at least 0.24 of the sum
/// of their b axes apart, also across the border of two tiles.
#[test]
fn two_blocks_do_not_share_a_place() {
    let t = cliff(0.0);
    let mut pairs = 0;
    for k in (0..LAYERS as u8).flat_map(|l| tiles(l, 8.0, 80.0)) {
        let mut all: Vec<(DVec3, f64)> = Vec::new();
        for key in [k, (k.0, k.1, k.2 + 1, k.3)] {
            for s in standing(&t, key) {
                let (la, lo) = geodetic_from_normal(finest_to_normal(FACE, s.i, s.j));
                all.push((geodetic_to_ecef(la, lo, 0.0), s.d));
            }
        }
        for (n, (p, d)) in all.iter().enumerate() {
            for (q, e) in &all[..n] {
                let r = p.distance(*q) / (d + e);
                pairs += (r < 0.45) as u32;
                assert!(r > 0.235, "layer {}: two blocks {r:.3} of their size apart", k.0);
            }
        }
    }
    assert!(pairs > 100, "only {pairs} close pairs looked at");
}

/// Decision 1 and 3: 80 archetypes, nine octaves of the b axis.
#[test]
fn shapes_and_sizes_are_the_stated_ones() {
    let t = cliff(0.0);
    assert_eq!((ANGULAR, ROUNDED, ARCHETYPES, CLASSES), (56, 24, 80, 9));
    assert!((class_size(0) - 0.018).abs() < 1e-12 && (2.0 * class_size(8) - 9.2).abs() < 0.03);
    for layer in 0..LAYERS as u8 {
        let d = class_size(layer);
        for b in tiles(layer, 8.0, 80.0).into_iter().flat_map(|k| t.tile(k).to_vec()) {
            let m = 2.0 * b.half.y;
            assert!(m >= d * 0.999 && m <= 2.001 * d, "layer {layer}: b axis {m} m outside {d} to {}", 2.0 * d);
            assert!(b.half.x >= b.half.y && b.half.y >= b.half.z, "axes out of order {:?}", b.half);
            assert!((b.kind as usize) < ANGULAR, "a rounded stone below a quartzite cliff");
        }
    }
}

/// Decision 3: which blocks exist comes from integers. Ground heights that differ in the last bits,
/// as between two machines, leave the same blocks in the same places.
#[test]
fn the_last_bits_of_a_height_do_not_change_the_blocks() {
    let (a, b) = (cliff(0.0), cliff(1e-9));
    let mut n = 0;
    for layer in [2, 4, 5, 6, 7, 10, 12, 16] {
        for k in tiles(layer, 8.0, 80.0) {
            let (x, y) = (a.tile(k), b.tile(k));
            let id = |v: &[Block]| v.iter().map(|b| (b.seed, b.kind, b.half.to_array().map(f64::to_bits))).collect::<Vec<_>>();
            assert_eq!(id(&x), id(&y), "layer {layer}: other blocks");
            assert!(x.iter().zip(y.iter()).all(|(p, q)| p.centre.distance(q.centre) < 1e-4), "layer {layer}: a block moved");
            n += x.len();
        }
    }
    assert!(n > 2000, "only {n} blocks");
}
