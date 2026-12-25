//! Seats the creeks on the ground they are drawn on.
//!
//! No bed is carved: the shader colours the ground pixels of the channel. The baked level lies
//! more than 0.1 m off that ground in 42 to 74 % of the lidar sections and in 84 to 89 % of the
//! others, so the water left its channel dry in patches or climbed the banks. At load every
//! joint of a creek takes the level of the ground in the inner half of its section.

use std::collections::HashMap;

use rayon::prelude::*;

use crate::{Rivers, SegmentGpu, planform::JORDAN_HW};

/// The bed can lie this far from the baked level (the 10 m network misses its thalweg)...
const FAR_M: f64 = 4.0;
/// ...if the joints around it do so too: ground this far from their median is a deck or a rock.
const NEAR_M: f64 = 1.0;
const AROUND: usize = 10;
/// Weight of a level that must not move.
const HELD: f64 = 1e4;

/// Ground this far above the level still takes water, `x` half widths off the middle: twin of
/// `slack` in rivers.slang. The cover fades out from this to twice as much.
pub fn slack(x: f64) -> f64 {
    let t = ((x.abs() - 0.25) / 0.35).clamp(0.0, 1.0);
    0.3 - 0.25 * t * t * (3.0 - 2.0 * t)
}

/// Steep enough for `falls` to throw a jet: its levels stay as surveyed.
fn is_fall(s: &SegmentGpu) -> bool {
    let drop = f64::from(s.b[0] - s.b[1]);
    drop >= 0.8 && drop >= 0.55 * length(s)
}

fn length(s: &SegmentGpu) -> f64 {
    f64::from(s.a[2] - s.a[0]).hypot(f64::from(s.a[3] - s.a[1]))
}

/// Least-squares fit of a sequence that never rises (pool adjacent violators).
fn never_rising(t: &[f64], w: &[f64]) -> Vec<f64> {
    let mut pools: Vec<(f64, f64, usize)> = Vec::with_capacity(t.len()); // mean, weight, count
    for (&t, &w) in t.iter().zip(w) {
        let mut p = (t, w, 1);
        while let Some(&a) = pools.last().filter(|a| a.0 < p.0) {
            pools.pop();
            p = ((a.0 * a.1 + p.0 * p.1) / (a.1 + p.1), a.1 + p.1, a.2 + p.2);
        }
        pools.push(p);
    }
    pools.iter().flat_map(|p| std::iter::repeat_n(p.0, p.2)).collect()
}

/// Creek segments that follow each other downstream without a gap.
fn runs(segments: &[SegmentGpu]) -> Vec<Vec<usize>> {
    const NONE: usize = usize::MAX;
    let creek = |s: &SegmentGpu| s.half_width() <= JORDAN_HW;
    let key = |x: f32, y: f32| (x.to_bits(), y.to_bits());
    let mut head: HashMap<(u32, u32), usize> = HashMap::new();
    for (i, s) in segments.iter().enumerate().filter(|(_, s)| creek(s)) {
        head.entry(key(s.a[0], s.a[1])).or_insert(i);
    }
    let mut next = vec![NONE; segments.len()];
    let mut led = vec![false; segments.len()];
    // The following record first: a tributary that ends on a joint must not take the main stem.
    for by_record in [true, false] {
        for (i, s) in segments.iter().enumerate().filter(|(_, s)| creek(s)) {
            if next[i] != NONE {
                continue;
            }
            let j = if by_record { Some(i + 1) } else { head.get(&key(s.a[2], s.a[3])).copied() };
            let Some(j) = j.filter(|&j| j != i && j < segments.len() && !led[j]) else { continue };
            let q = &segments[j];
            if creek(q) && q.a[..2] == s.a[2..] && (q.b[0] - s.b[1]).abs() < 0.3 {
                next[i] = j;
                led[j] = true;
            }
        }
    }
    let mut out = Vec::new();
    for i in (0..segments.len()).filter(|&i| creek(&segments[i]) && !led[i]) {
        let mut run = vec![i];
        let mut at = next[i];
        while at != NONE {
            run.push(at);
            at = next[at];
        }
        out.push(run);
    }
    out
}

/// Baked level at one end of a segment, and how far the bed lies above it: the median ground
/// over the inner half of the section.
fn joint(s: &SegmentGpu, end: bool, ground: &(dyn Fn(f64, f64, f64) -> f64 + Sync)) -> (f64, f64) {
    let [x, y, u, v] = s.a.map(f64::from);
    let l = length(s).max(1e-6);
    let (e, n, h) = if end { (u, v, f64::from(s.b[1])) } else { (x, y, f64::from(s.b[0])) };
    let mut inner: [f64; 9] = std::array::from_fn(|k| {
        let o = (k as f64 - 4.0) / 8.0 * f64::from(s.b[2]);
        ground(e - (v - y) / l * o, n + (u - x) / l * o, h)
    });
    inner.sort_by(f64::total_cmp);
    (h, inner[4] - h)
}

/// Offsets of the bed along a run: decks and rocks bridged from both sides, then smoothed over a
/// joint each way.
fn offsets(off: &[f64]) -> Vec<f64> {
    let end = off.len() - 1;
    let is_bed = |i: usize| {
        let mut near = off[i.saturating_sub(AROUND)..=(i + AROUND).min(end)].to_vec();
        near.sort_by(f64::total_cmp);
        let median = near[near.len() / 2];
        median.abs() < FAR_M && (off[i] - median).abs() < NEAR_M
    };
    let known: Vec<(usize, f64)> = (0..=end).filter(|&i| is_bed(i)).map(|i| (i, off[i])).collect();
    let at = |i: usize| -> f64 {
        let k = known.partition_point(|p| p.0 < i);
        match (k.checked_sub(1).map(|k| known[k]), known.get(k)) {
            (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (i - a.0) as f64 / (b.0 - a.0) as f64,
            (Some(a), None) => a.1,
            (None, Some(b)) => b.1,
            (None, None) => 0.0,
        }
    };
    let all: Vec<f64> = (0..=end).map(at).collect();
    (0..=end).map(|i| 0.25 * all[i.saturating_sub(1)] + 0.5 * all[i] + 0.25 * all[(i + 1).min(end)]).collect()
}

impl Rivers {
    /// Moves the creeks' water levels onto the ground: `ground(e, n, h)` is the ellipsoidal
    /// height under a plane point that lies near height `h`. The regenerated valley river keeps
    /// its level, its banks are cut to it. Within a run water never rises downstream.
    pub fn seat(&mut self, ground: &(dyn Fn(f64, f64, f64) -> f64 + Sync)) {
        let creeks = self.segments.len() - self.natural.course.len().saturating_sub(1);
        let runs = runs(&self.segments[..creeks]);
        let mut owner = vec![usize::MAX; self.segments.len()];
        for (r, run) in runs.iter().enumerate() {
            run.iter().for_each(|&i| owner[i] = r);
        }
        let ends: Vec<(f64, f64)> = runs
            .iter()
            .map(|run| {
                let a = self.segments[run[run.len() - 1]].a;
                (f64::from(a[2]), f64::from(a[3]))
            })
            .collect();
        // An end on another creek settles with it. Any other end (a lake, the valley river)
        // stays where it is.
        let joins: Vec<bool> = ends
            .iter()
            .enumerate()
            .map(|(r, &(e, n))| self.receiving_level(e, n, |i| owner[i] == r || i >= creeks).is_some())
            .collect();
        let segments = &self.segments;
        let mut fitted: Vec<Vec<f64>> = runs
            .par_iter()
            .zip(&joins)
            .map(|(run, &joins)| {
                let (mut h, mut off): (Vec<f64>, Vec<f64>) =
                    run.iter().map(|&i| joint(&segments[i], false, ground)).unzip();
                let last = joint(&segments[run[run.len() - 1]], true, ground);
                h.push(last.0);
                off.push(last.1);
                let mut target: Vec<f64> = h.iter().zip(offsets(&off)).map(|(h, o)| h + o).collect();
                let mut weight = vec![1.0; h.len()];
                let mut hold = |k: usize| (target[k], weight[k]) = (h[k], HELD);
                if !joins {
                    hold(run.len());
                }
                for (k, &i) in run.iter().enumerate() {
                    if is_fall(&segments[i]) {
                        hold(k);
                        hold(k + 1);
                    }
                }
                never_rising(&target, &weight)
            })
            .collect();
        // Water backs up from the channel it runs into, so no junction runs uphill.
        for _ in 0..8 {
            for (run, h) in runs.iter().zip(&fitted) {
                for (k, &i) in run.iter().enumerate() {
                    self.segments[i].b[0] = h[k] as f32;
                    self.segments[i].b[1] = h[k + 1] as f32;
                }
            }
            let mut moved = false;
            for (r, (h, &(e, n))) in fitted.iter_mut().zip(&ends).enumerate() {
                if let Some(level) = self.receiving_level(e, n, |i| owner[i] == r)
                    && level > h[h.len() - 1] + 1e-3
                    && level < h[h.len() - 1] + FAR_M
                {
                    h.iter_mut().for_each(|h| *h = h.max(level));
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
    }

    /// Water level at a plane point in the channels that `own` does not name.
    fn receiving_level(&self, e: f64, n: f64, own: impl Fn(usize) -> bool) -> Option<f64> {
        let (c, r) = self.cell(e, n)?;
        self.items(c, r)
            .iter()
            .filter(|&&i| !own(i as usize))
            .filter_map(|&i| {
                let s = &self.segments[i as usize];
                let g = crate::SegGeom::new(s);
                let (along, off, t) = g.local(e, n);
                let rank = (along - along.clamp(0.0, g.len)).hypot(off) / f64::from(s.b[2]);
                (rank < 1.0).then_some((rank, f64::from(s.b[0]) + f64::from(s.b[1] - s.b[0]) * t))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|v| v.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fit_never_rises_and_keeps_a_falling_line() {
        let line: Vec<f64> = (0..40).map(|i| 100.0 - 0.3 * i as f64).collect();
        assert_eq!(never_rising(&line, &[1.0; 40]), line);
        let bumpy: Vec<f64> = line.iter().enumerate().map(|(i, h)| h + [0.0, 0.7, -0.4][i % 3]).collect();
        let fit = never_rising(&bumpy, &[1.0; 40]);
        assert!(fit.windows(2).all(|w| w[1] <= w[0]));
        assert!((fit.iter().sum::<f64>() - bumpy.iter().sum::<f64>()).abs() < 1e-9);
    }

    #[test]
    fn a_deck_is_bridged_from_both_sides() {
        let mut off = [0.2; 30];
        off[12] = 3.0;
        off[13] = 3.2;
        assert!(offsets(&off).iter().all(|o| (o - 0.2).abs() < 1e-12));
        assert_eq!(offsets(&[9.0, 9.0]), [0.0, 0.0]);
    }

    #[test]
    fn a_tributary_does_not_take_the_main_stem() {
        let seg = |x0: f32, y0: f32, x1: f32, y1: f32| SegmentGpu { a: [x0, y0, x1, y1], b: [5.0, 5.0, 2.0, 0.3], ..Default::default() };
        // Record 0 ends on the joint between records 1 and 2; record 3 carries record 2 on.
        let s = [seg(5.0, 9.0, 5.0, 0.0), seg(0.0, 0.0, 5.0, 0.0), seg(5.0, 0.0, 9.0, 0.0), seg(9.0, 0.0, 12.0, 0.0)];
        assert_eq!(runs(&s), [vec![0], vec![1, 2, 3]]);
    }
}
