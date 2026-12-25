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

/// The lattice cell a block came from.
fn slot_of(t: &Talus, key: TileKey, seed: u32) -> Slot {
    let n = TILE;
    (0..n * n).filter_map(|k| t.slot(key.0, FACE, key.2 * n + k % n, key.3 * n + k / n)).find(|s| s.seed == seed).expect("its slot")
}

#[test]
fn measure() {
    let t = cliff(0.0);
    let (mut lone, mut leant, mut inside, mut n, mut shown) = (0, 0, 0, 0, 0);
    for layer in 0..LAYERS as u8 {
        for k in tiles(layer, 8.0, 80.0) {
            for b in t.tile(k).iter().take(150) {
                let s = solid(&t, b);
                let (gap, tall) = clearance(&t, &s);
                let near = around(&t, k, b);
                let sep: Vec<f64> = near.iter().map(|o| apart(&s, &solid(&t, o))).collect();
                n += 1;
                let hid = near.iter().any(|o| size_class(layer) < CLASSES as u8 && o.half.y > 1.4 * b.half.y && solid(&t, o).faces.iter().all(|(n, d)| (b.centre - o.centre).dot(*n) < *d));
                inside += hid as u32;
                let min = sep.iter().copied().fold(f64::MAX, f64::min);
                if gap.min(min) > 0.03 * tall {
                    lone += 1;
                    let alone = t.settle(layer, FACE, &slot_of(&t, k, b.seed), None);
                    let l = alone.as_ref() != Some(b);
                    leant += l as u32;
                    if shown < 40 {
                        shown += 1;
                        eprintln!("layer {layer} storey {} tall {tall:.3} m: {:.2} heights over the ground, {:.2} from the nearest block, leaning {l}", storey(layer).0, gap / tall, min / tall);
                    }
                }
            }
        }
    }
    eprintln!("{n} blocks: {lone} touch nothing ({leant} of them leaning), {inside} have their centre inside a larger one");
}
