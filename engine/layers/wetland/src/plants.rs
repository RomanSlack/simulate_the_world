//! Emergent plants near the camera: one instance per shoot, drawn as blades by the vertex
//! shader. A shoot exists by integer hash of (8 m tile, rank); its rank decides from how far
//! it is still drawn, and the survivors widen to keep the stand's silhouette density.

use glam::{DVec3, DVec4};
use rayon::prelude::*;
use stw_water_rivers::planform::hash01;

use crate::field::{TILE_M, WetField, noise};

const TILE: f64 = 8.0;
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
    /// Plants beyond [`MAX_PLANTS`], left out farthest first.
    pub dropped: usize,
    /// The near, mid and far plants by tile, `first` counted over all three.
    pub runs: [Vec<Run>; 3],
}

/// Consecutive plants of one [`RUN_M`] square: the box around their feet, and how far blades
/// reach out of it.
#[derive(Clone, Copy, Debug)]
pub struct Run {
    pub first: u32,
    pub count: u32,
    pub mid: [f32; 3],
    pub half: [f32; 3],
    /// Bent any way: a blade's length does not change in the wind.
    pub reach: f32,
}

/// A blade ends within this many plant heights of its foot, plus [`FOOT_M`] (wetland.slang
/// `blade`: length at most 1.17 heights, sway and lean stretch the spike's stalk by a tenth).
const BLADE: f32 = 1.35;
/// Foot offset inside a tuft and the widest drawn blade (m).
const FOOT_M: f32 = 0.35;
/// Edge of a run (m), a divisor of [`TILE`].
const RUN_M: f32 = 4.0;
/// Runs this close in the buffer share a draw even with hidden plants between them.
const JOIN: u32 = 12;

/// Sorts plants, already in the order of their tiles, by run within each tile.
fn runs(plants: &mut [Plant], first: u32) -> Vec<Run> {
    let cell = |p: &Plant, m: f32| [(p.pos[1] / m).floor() as i32, (p.pos[0] / m).floor() as i32];
    for c in plants.chunk_by_mut(|a, b| cell(a, TILE as f32) == cell(b, TILE as f32)) {
        c.sort_by_key(|p| cell(p, RUN_M));
    }
    let mut at = first;
    plants
        .chunk_by(|a, b| cell(a, RUN_M) == cell(b, RUN_M))
        .map(|c| {
            let foot = |p: &Plant| glam::Vec3::from_slice(&p.pos);
            let lo = c.iter().fold(foot(&c[0]), |m, p| m.min(foot(p)));
            let hi = c.iter().fold(foot(&c[0]), |m, p| m.max(foot(p)));
            let tall = c.iter().fold(0.0f32, |m, p| m.max(p.pos[3]));
            let r = Run { first: at, count: c.len() as u32, mid: (0.5 * (lo + hi)).to_array(), half: (0.5 * (hi - lo)).to_array(), reach: BLADE * tall + FOOT_M };
            at += r.count;
            r
        })
        .collect()
}

/// The (first, count) draws of the runs inside the unit `planes`; `place` puts a run's middle
/// in the camera-relative frame of the planes, `axes` are the box's directions there.
pub fn in_view(runs: &[Run], place: impl Fn([f32; 3]) -> DVec3, axes: [DVec3; 3], planes: &[DVec4; 4]) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for r in runs {
        let c = place(r.mid);
        let radius = |n: DVec3| f64::from(r.reach) + (0..3).map(|k| n.dot(axes[k]).abs() * f64::from(r.half[k])).sum::<f64>();
        if planes.iter().any(|p| p.truncate().dot(c) + p.w < -radius(p.truncate())) {
            continue;
        }
        match out.last_mut() {
            Some((first, count)) if r.first - (*first + *count) <= JOIN => *count = r.first + r.count - *first,
            _ => out.push((r.first, r.count)),
        }
    }
    out
}

pub fn build(field: &WetField, e: f64, n: f64, h0: f64, eye: f64) -> Plants {
    let origin = [(e / TILE_M).floor() * TILE_M, (n / TILE_M).floor() * TILE_M];
    let r = (SHOOT_RANGE_M / TILE).ceil() as i64;
    let (ci, cj) = ((e / TILE).floor() as i64, (n / TILE).floor() as i64);
    let above = field.at(e, n).map_or(0.0, |w| (eye - f64::from(w.ground)).max(0.0));
    let cells: Vec<(i64, i64)> = (-r..=r).flat_map(|j| (-r..=r).map(move |i| (ci + i, cj + j))).collect();
    let parts: Vec<[Vec<Plant>; 3]> = cells
        .par_chunks(256)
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
    let mut all = Plants { near: vec![], mid: vec![], far: vec![], dropped: 0, runs: Default::default() };
    for [a, b, c] in parts {
        all.near.extend(a);
        all.mid.extend(b);
        all.far.extend(c);
    }
    // Near plants go first, so only the far end of the marsh thins out. The order stays by tile.
    let mut left = MAX_PLANTS;
    for set in [&mut all.near, &mut all.mid, &mut all.far] {
        if set.len() > left {
            let d2 = |p: &Plant| (origin[0] + f64::from(p.pos[0]) - e).powi(2) + (origin[1] + f64::from(p.pos[1]) - n).powi(2);
            let mut d: Vec<f64> = set.iter().map(d2).collect();
            let limit = *d.select_nth_unstable_by(left, f64::total_cmp).1;
            all.dropped += set.len();
            set.retain(|p| d2(p) < limit);
            all.dropped -= set.len();
        }
        left -= set.len();
    }
    let (near, mid) = (all.near.len() as u32, all.mid.len() as u32);
    all.runs = [runs(&mut all.near, 0), runs(&mut all.mid, near), runs(&mut all.far, near + mid)];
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

    /// Every plant with a blade in the picture is drawn, whatever way the wind lays it.
    #[test]
    fn plants_in_view_are_drawn_and_most_others_are_not() {
        let (e, n, eye) = (190.0, 128.0, 102.0);
        let p = build(&tile(), e, n, 100.0, eye);
        let all: Vec<&Plant> = p.near.iter().chain(&p.mid).chain(&p.far).collect();
        assert_eq!(p.runs.iter().flatten().map(|r| r.count as usize).sum::<usize>(), all.len());
        let place = |q: [f32; 3]| DVec3::new(f64::from(q[0]) - e, f64::from(q[1]) - n, f64::from(q[2]) + 100.0 - eye);
        for (fov, head, pitch) in [(60.0f64, 0.0f64, 0.0f64), (60.0, 90.0, -35.0), (15.0, 200.0, -1.0), (33.0, 280.0, -10.0)] {
            let (h, t) = (head.to_radians(), pitch.to_radians());
            let look = DVec3::new(h.sin() * t.cos(), h.cos() * t.cos(), t.sin());
            let m = glam::DMat4::perspective_infinite_reverse_rh(fov.to_radians(), 16.0 / 9.0, 0.05) * glam::DMat4::look_to_rh(DVec3::ZERO, look, DVec3::Z);
            let row = |i: usize| m.row(i);
            let planes = [row(3) + row(0), row(3) - row(0), row(3) + row(1), row(3) - row(1)].map(|p| p / p.truncate().length());
            let mut drawn = vec![false; all.len()];
            for (first, count) in p.runs.iter().flat_map(|r| in_view(r, place, [DVec3::X, DVec3::Y, DVec3::Z], &planes)) {
                drawn[first as usize..(first + count) as usize].fill(true);
            }
            let draws: usize = p.runs.iter().map(|r| in_view(r, place, [DVec3::X, DVec3::Y, DVec3::Z], &planes).len()).sum();
            let verts = |k: usize| if k < p.near.len() { 462 } else if k < p.near.len() + p.mid.len() { 162 } else { 60 };
            let (mut v, mut need) = ([0usize; 2], 0usize);
            for (k, (q, drawn)) in all.iter().zip(&drawn).enumerate() {
                v[0] += verts(k);
                v[1] += if *drawn { verts(k) } else { 0 };
                let foot = place([q.pos[0], q.pos[1], q.pos[2]]);
                let len = 1.17 * f64::from(q.pos[3]);
                let ends = [DVec3::ZERO, DVec3::Z, DVec3::X, -DVec3::X, DVec3::Y, -DVec3::Y].map(|d| foot + d * len);
                let seen = ends.iter().any(|v| planes.iter().all(|p| p.truncate().dot(*v) + p.w >= 0.0));
                need += if seen { verts(k) } else { 0 };
                assert!(*drawn || !seen, "fov {fov} heading {head}: {q:?}");
            }
            let share = drawn.iter().filter(|d| **d).count() as f64 / all.len() as f64;
            println!("fov {fov} heading {head} pitch {pitch}: {share:.3} of {} plants, {draws} draws, {:.1} M vertices of {:.1} M, {:.1} M in view", all.len(), v[1] as f64 / 1e6, v[0] as f64 / 1e6, need as f64 / 1e6);
            assert!(share < 0.6, "{share}");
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
