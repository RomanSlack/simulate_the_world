//! Emergent plants near the camera: one instance per shoot, drawn as blades by the vertex
//! shader. A shoot exists by integer hash of (8 m tile, rank); its rank decides from how far
//! it is still drawn, and the survivors widen to keep the stand's silhouette density.

use rayon::prelude::*;
use stw_water_rivers::planform::hash01;

use crate::field::{TILE_M, WetField, noise};

const TILE: f64 = 8.0;
/// Tiles per side of a block that is drawn or skipped as a whole.
const BLOCK: i64 = 2;
/// Shoots per m^2 of a closed cattail stand (Typha latifolia, 20 to 50 in natural stands).
const SHOOTS: f64 = 32.0;
const SEDGES: f64 = 15.0;
pub const SHOOT_FULL_M: f64 = 11.0;
pub const SEDGE_FULL_M: f64 = 8.0;
pub const KEEP_EXP: f64 = 1.5;
const SHOOT_RANGE_M: f64 = 420.0;
const SEDGE_RANGE_M: f64 = 90.0;
/// Instance buffer size.
pub const MAX_PLANTS: usize = 400_000;
/// Rebuild after this much horizontal camera travel (m).
pub const STEP_M: f64 = 4.0;
/// Distances where the blade mesh gets simpler.
const NEAR_M: f64 = 13.0;
const MID_M: f64 = 48.0;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Plant {
    /// Plane position from the camera's 256 m tile origin, base height above `h0`, plant height.
    pub pos: [f32; 4],
    /// Seed, kind (0 cattail, 1 bulrush, 2 sedge) + 16 if dead, rank as f32 bits, 0.
    pub id: [u32; 4],
}

pub struct Plants {
    pub near: Vec<Plant>,
    pub mid: Vec<Plant>,
    pub far: Vec<Plant>,
    /// The blocks of each list in order, rows of the plane from west to east.
    pub runs: [Vec<Run>; 3],
}

/// Neighbouring plants of one list, and the sphere their roots stand in.
#[derive(Clone, Copy, Debug)]
pub struct Run {
    pub first: u32,
    pub count: u32,
    /// Plane position from the 256 m tile origin, height above `h0`.
    pub at: [f64; 3],
    pub radius: f64,
}

fn run(first: usize, p: &[Plant]) -> Run {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for q in p {
        for a in 0..3 {
            lo[a] = lo[a].min(f64::from(q.pos[a]));
            hi[a] = hi[a].max(f64::from(q.pos[a]));
        }
    }
    let half = [0, 1, 2].map(|a| 0.5 * (hi[a] - lo[a]));
    Run { first: first as u32, count: p.len() as u32, at: [0, 1, 2].map(|a| 0.5 * (hi[a] + lo[a])), radius: half[0].hypot(half[1]).hypot(half[2]) }
}

pub fn build(field: &WetField, e: f64, n: f64, h0: f64, eye: f64) -> Plants {
    let origin = [(e / TILE_M).floor() * TILE_M, (n / TILE_M).floor() * TILE_M];
    let r = (SHOOT_RANGE_M / TILE).ceil() as i64;
    let (ci, cj) = ((e / TILE).floor() as i64, (n / TILE).floor() as i64);
    let above = field.at(e, n).map_or(0.0, |w| (eye - f64::from(w.ground)).max(0.0));
    let cells: Vec<(i64, i64)> = (-r..=r)
        .step_by(BLOCK as usize)
        .flat_map(|j| (-r..=r).step_by(BLOCK as usize).flat_map(move |i| (0..BLOCK * BLOCK).map(move |k| (ci + i + k % BLOCK, cj + j + k / BLOCK))))
        .collect();
    let parts: Vec<[Vec<Plant>; 3]> = cells
        .par_chunks((BLOCK * BLOCK) as usize)
        .with_min_len(64)
        .map(|chunk| {
            let mut out: [Vec<Plant>; 3] = Default::default();
            for &(i, j) in chunk {
                let (x0, y0) = (i as f64 * TILE, j as f64 * TILE);
                if field.peak_at(x0 + 4.0, y0 + 4.0) < 0.03 {
                    continue;
                }
                let away = (x0 + 4.0 - e).hypot(y0 + 4.0 - n);
                let near = ((away - 5.7 - STEP_M).max(0.0)).hypot((above - 2.0).max(0.0));
                if near > SHOOT_RANGE_M {
                    continue;
                }
                let probe = [(4.0, 4.0), (0.5, 0.5), (7.5, 0.5), (0.5, 7.5), (7.5, 7.5)].map(|(a, b)| field.at(x0 + a, y0 + b).unwrap_or_default());
                let (marsh, meadow) = probe.iter().fold((0.0f32, 0.0f32), |m, w| (m.0.max(w.marsh), m.1.max(w.meadow)));
                for (sedge, share, full, range, density) in [(false, marsh, SHOOT_FULL_M, SHOOT_RANGE_M, SHOOTS), (true, meadow, SEDGE_FULL_M, SEDGE_RANGE_M, SEDGES)] {
                    if share < 0.02 || near > range {
                        continue;
                    }
                    let total = density * TILE * TILE;
                    let keep = (full / near.max(1e-3)).powf(KEEP_EXP).min(1.0);
                    let s = if sedge { 1100 } else { 1000 };
                    for k in 0..(total * keep) as i64 {
                        let key = j * 4096 + k;
                        let (x, y) = (x0 + TILE * hash01(i, key, s), y0 + TILE * hash01(i, key, s + 1));
                        let Some(w) = field.at(x, y) else { continue };
                        // Rhizome clones: dense knots with thin places between them.
                        let clone = 0.35 + 1.1 * noise(x / 1.4, y / 1.4, s + 2);
                        let want = f64::from(if sedge { w.meadow } else { w.marsh }) * clone;
                        let draw = hash01(i, key, s + 3);
                        if draw > want {
                            continue;
                        }
                        let grow = 0.72 + 0.28 * (want * 1.6).min(1.0) + 0.24 * (hash01(i, key, s + 4) - 0.5) + 0.22 * (noise(x / 6.0, y / 6.0, s + 5) - 0.5);
                        let water = if w.sd < 0.0 { w.river_h } else if w.still < 0.0 { w.still_h } else { f32::MIN };
                        let base = w.bed().max(water) - 0.03;
                        let rush = !sedge && noise(x / 19.0, y / 19.0, s + 6) + 0.05 * f64::from(-w.still).clamp(-4.0, 6.0) > 0.66;
                        if rush && hash01(i, key, s + 7) > 0.42 {
                            continue; // each bulrush instance is a tuft of stems
                        }
                        let dead = hash01(i, key, s + 8) < if sedge { 0.14 } else { 0.24 };
                        let height = grow * if sedge { 0.62 } else if rush { 2.15 } else { 2.05 } * if dead { 0.74 } else { 1.0 };
                        let kind = if sedge { 2 } else { u32::from(rush) } + if dead { 16 } else { 0 };
                        let p = Plant {
                            pos: [(x - origin[0]) as f32, (y - origin[1]) as f32, (f64::from(base) - h0) as f32, height as f32],
                            id: [(hash01(i, key, s + 9) * f64::from(1u32 << 24)) as u32, kind, ((k as f64 / total) as f32).to_bits(), 0],
                        };
                        let d = (x - e).hypot(y - n).hypot((above - 2.0).max(0.0));
                        out[if d < NEAR_M { 0 } else if d < MID_M { 1 } else { 2 }].push(p);
                    }
                }
            }
            out
        })
        .collect();
    let mut parts = parts;
    let d2 = |p: &Plant| (origin[0] + f64::from(p.pos[0]) - e).powi(2) + (origin[1] + f64::from(p.pos[1]) - n).powi(2);
    let near: usize = parts.iter().map(|p| p[0].len() + p[1].len()).sum();
    let mut far: Vec<f64> = parts.iter().flat_map(|p| &p[2]).map(d2).collect();
    if near + far.len() > MAX_PLANTS {
        // Only the far end of the marsh thins out.
        eprintln!("stw: WARNING wetland: {} plants, {MAX_PLANTS} fit; the farthest are not drawn", near + far.len());
        let fit = MAX_PLANTS.saturating_sub(near).min(far.len() - 1);
        let cut = *far.select_nth_unstable_by(fit, f64::total_cmp).1;
        parts.par_iter_mut().for_each(|p| p[2].retain(|q| d2(q) < cut));
    }
    let mut all = Plants { near: vec![], mid: vec![], far: vec![], runs: Default::default() };
    for p in parts {
        for ((list, runs), new) in [&mut all.near, &mut all.mid, &mut all.far].into_iter().zip(&mut all.runs).zip(p) {
            if !new.is_empty() {
                runs.push(run(list.len(), &new));
                list.extend(new);
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::N;
    use half::f16;

    /// One tile of level ground at 100.5 m: a straight river along x = 0 and marsh for x > 128.
    fn tile() -> WetField {
        let (mut a, mut b) = (vec![], vec![]);
        for _ in 0..N {
            for x in 0..N {
                let e = (x as f32 - 0.5) * 4.0;
                a.push([e - 8.0, 0.0, 0.0, if e > 128.0 { -2.0 } else { 100.0 }].map(f16::from_f32));
                b.push([0.2, 0.5, if e > 128.0 { 1.0 } else { 0.0 }, 0.0].map(f16::from_f32));
            }
        }
        WetField { i0: 0, j0: 0, cols: 1, rows: 1, slots: vec![1], base: vec![100.0], a, b, peak: vec![1.0] }
    }

    fn keys(p: &Plants) -> std::collections::BTreeMap<(u32, u32), [u32; 3]> {
        [&p.near, &p.mid, &p.far].into_iter().flatten().map(|q| ((q.pos[0].to_bits(), q.pos[1].to_bits()), [q.id[0], q.id[1], q.pos[3].to_bits()])).collect()
    }

    #[test]
    fn plants_stay_the_same_as_the_camera_moves() {
        let f = tile();
        let (a, b) = (keys(&build(&f, 190.0, 128.0, 100.0, 102.0)), keys(&build(&f, 60.0, 128.0, 100.0, 102.0)));
        assert!(a.len() > b.len() && b.len() > 500, "{} {}", a.len(), b.len());
        let shared = b.iter().filter(|(k, v)| a.get(k) == Some(v)).count();
        assert!(shared as f64 > 0.4 * b.len() as f64);
        assert!(b.iter().all(|(k, v)| a.get(k).is_none_or(|w| w == v)));
    }

    #[test]
    fn plants_stand_in_the_marsh_on_water_or_bed() {
        let p = build(&tile(), 190.0, 128.0, 100.0, 102.0);
        for q in [&p.near, &p.mid, &p.far].into_iter().flatten() {
            assert!(q.pos[0] > 124.0 && (0.1..0.6).contains(&q.pos[2]) && (0.8..3.2).contains(&q.pos[3]), "{q:?}");
        }
    }

    #[test]
    fn banks_fall_from_the_plain_to_the_bed() {
        let f = tile();
        let at = |e| f.at(e, 100.0).unwrap().bed();
        assert!((at(60.0) - 100.5).abs() < 1e-3);
        assert!(at(9.0) < at(20.0) && at(4.0) < 100.0 && at(-0.0) < at(6.0));
    }
}
