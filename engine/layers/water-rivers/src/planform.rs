//! Natural planform of the valley river (wetland-0001, ADR 0114).
//!
//! The baked Jordan follows today's straightened course, routed on a 10 m DEM. Here it is
//! replaced by a freely regenerated meandering course around the same valley axis: the
//! direction angle is a Kinoshita curve (skewed sine-generated curve, Langbein and Leopold
//! 1966; Kinoshita 1961; Parker and Andrews 1986) whose wavelength (10 to 14 widths) and
//! amplitude vary from bend to bend by integer hashes. Cut-off loops are left beside it as
//! still water. Pure function of (bake, seed); the ground only sets the water profile.

use glam::DVec3;

use crate::{Rivers, SegmentGpu};

/// Bankfull half width of the regenerated river (m): Jordan section geometry, 21 m.
pub const HALF_WIDTH: f64 = 11.0;
const STEP: f64 = 6.0;
/// Smallest distance between two arms, centre to centre.
const NECK_M: f64 = 48.0;
/// Segments at least this half-width belong to the valley river in the bake.
const JORDAN_HW: f32 = 8.5;

#[derive(Clone, Copy, Debug, Default)]
pub struct CoursePoint {
    pub e: f64,
    pub n: f64,
    /// Water surface, ellipsoidal m.
    pub h: f64,
    pub half_width: f64,
    /// Curvature x half width, positive when the bend turns left.
    pub bend: f64,
    pub chain: f64,
}

/// Still water: a cut-off loop as a chain of discs, with its own level.
#[derive(Clone, Debug)]
pub struct Oxbow {
    pub pts: Vec<(f64, f64, f64)>, // e, n, half width
    pub h: f64,
    /// 0 open water, 1 filled in (marsh).
    pub fill: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Planform {
    pub course: Vec<CoursePoint>,
    pub oxbows: Vec<Oxbow>,
    /// Marsh around the course, attached by the app from `stw-wetland`.
    pub marsh: Option<MarshMap>,
}

/// At a plane point: distance to still water (m, negative inside) and the share of ground
/// taken by reeds, sedge and bare margins (0 to 1). `None` outside the mapped corridor.
#[derive(Clone)]
#[allow(clippy::type_complexity)]
pub struct MarshMap(pub std::sync::Arc<dyn Fn(f64, f64) -> Option<(f32, f32)> + Send + Sync>);

impl std::fmt::Debug for MarshMap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MarshMap")
    }
}

pub fn hash01(a: i64, b: i64, s: u32) -> f64 {
    let mut h = (a as u32).wrapping_mul(0x8da6_b343) ^ (b as u32).wrapping_mul(0xd816_3841) ^ s.wrapping_add(0x9e37_79b9).wrapping_mul(0xcb1a_b31f);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    f64::from(h >> 8) / f64::from(1u32 << 24)
}

fn smooth1(x: f64, s: u32) -> f64 {
    let i = x.floor();
    let f = x - i;
    let u = f * f * (3.0 - 2.0 * f);
    hash01(i as i64, 0, s) * (1.0 - u) + hash01(i as i64 + 1, 0, s) * u
}

/// The baked valley river, upstream to downstream, as (e, n, h).
fn baked_course(r: &Rivers) -> Vec<[f64; 3]> {
    let mut groups: Vec<Vec<[f64; 3]>> = Vec::new();
    let mut last = u32::MAX;
    for s in r.segments.iter().filter(|s| s.half_width() > JORDAN_HW) {
        if s.reach() != last {
            last = s.reach();
            groups.push(vec![[s.a[0] as f64, s.a[1] as f64, s.b[0] as f64]]);
        }
        groups.last_mut().unwrap().push([s.a[2] as f64, s.a[3] as f64, s.b[1] as f64]);
    }
    let mut out = Vec::new();
    // The head is the reach that no other reach leads to (one join of the bake climbs 2.9 m,
    // so the highest start is not it); then the nearest unused start follows.
    let lead = |k: usize| {
        let s = groups[k][0];
        let gap = |g: &Vec<[f64; 3]>| g.last().map_or(f64::MAX, |e| (s[0] - e[0]).hypot(s[1] - e[1]));
        groups.iter().enumerate().filter(|&(j, _)| j != k).map(|(_, g)| gap(g)).fold(f64::MAX, f64::min)
    };
    let Some(k) = (0..groups.len()).max_by(|&a, &b| lead(a).total_cmp(&lead(b))) else { return out };
    out.extend(groups.swap_remove(k));
    while !groups.is_empty() {
        let end = *out.last().unwrap();
        let d = |g: &Vec<[f64; 3]>| (g[0][0] - end[0]).hypot(g[0][1] - end[1]);
        let k = (0..groups.len()).min_by(|&a, &b| d(&groups[a]).total_cmp(&d(&groups[b]))).unwrap();
        if d(&groups[k]) > 1500.0 {
            break;
        }
        out.extend(groups.swap_remove(k));
    }
    out
}

fn resample(p: &[[f64; 3]], step: f64) -> Vec<[f64; 3]> {
    let mut out = vec![p[0]];
    let mut left = step;
    for w in p.windows(2) {
        let len = (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
        let mut at = left;
        while at <= len {
            let t = at / len;
            out.push(std::array::from_fn(|k| w[0][k] + (w[1][k] - w[0][k]) * t));
            at += step;
        }
        left = at - len;
    }
    out
}

fn blur(p: &[[f64; 3]], radius: usize) -> Vec<[f64; 3]> {
    let mut v = p.to_vec();
    for _ in 0..3 {
        // Prefix sums; the window shrinks at the ends so they stay in place.
        let mut acc = vec![[0.0; 3]];
        for q in &v {
            let a = *acc.last().unwrap();
            acc.push([a[0] + q[0], a[1] + q[1], a[2] + q[2]]);
        }
        v = (0..v.len())
            .map(|i| {
                let r = radius.min(i).min(v.len() - 1 - i);
                std::array::from_fn(|k| (acc[i + r + 1][k] - acc[i - r][k]) / (2 * r + 1) as f64)
            })
            .collect();
    }
    v
}

/// The regenerated course. `ground(e, n)`: ellipsoidal height of the floodplain.
pub fn generate(r: &Rivers, ground: &(dyn Fn(f64, f64) -> f64 + Sync)) -> Planform {
    let baked = baked_course(r);
    if baked.len() < 50 {
        return Planform::default();
    }
    let axis = resample(&blur(&resample(&baked, 10.0), 45), 10.0);
    let at = |x: f64| -> ([f64; 2], [f64; 2]) {
        let k = ((x / 10.0) as usize).min(axis.len() - 2);
        let t = (x / 10.0 - k as f64).clamp(0.0, 1.0);
        let (a, b) = (axis[k], axis[k + 1]);
        let k0 = k.saturating_sub(2);
        let k1 = (k + 3).min(axis.len() - 1);
        let d = [axis[k1][0] - axis[k0][0], axis[k1][1] - axis[k0][1]];
        let l = d[0].hypot(d[1]).max(1e-9);
        ([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t], [d[0] / l, d[1] / l])
    };
    let length = (axis.len() - 2) as f64 * 10.0;
    let room = valley_room(&axis, &at, ground);
    // March the direction angle. One half bend at a time draws its own size.
    let (mut x, mut y, mut phase) = (0.0f64, 0.0f64, 0.0f64);
    let mut path: Vec<[f64; 2]> = Vec::new();
    while x < length {
        let bend = phase / std::f64::consts::PI;
        let size = smooth1(bend * 0.83 + 3.1, 911);
        let sin = smooth1(bend * 0.61 + 9.7, 913);
        // Reaches differ: nearly straight runs, long open bends, tight ones close to cut-off.
        let sin = (1.7 * (sin - 0.5) + 0.5).clamp(0.0, 1.0);
        let omega = 0.36 + 1.30 * sin;
        let wave = 380.0 * (2.1 * (size - 0.5)).exp2() * (0.78 + 0.50 * sin);
        phase += std::f64::consts::TAU * STEP / wave;
        // Skewed upstream (positive) with fat or sharp tops, plus slow wander.
        let theta = omega * phase.sin() + omega.powi(3) * (0.042 * (3.0 * phase).cos() - 0.021 * (3.0 * phase).sin())
            + 0.35 * (smooth1(x / 610.0, 917) - 0.5)
            + 0.75 * (smooth1(path.len() as f64 * STEP / 118.0, 919) - 0.5)
            // Pull back to the valley axis without cancelling the bend.
            - 0.0021 * y;
        x += STEP * theta.cos();
        y += STEP * theta.sin();
        let (p, t) = at(x.clamp(0.0, length));
        let fade = (x / 300.0).clamp(0.0, 1.0) * ((length - x) / 300.0).clamp(0.0, 1.0);
        let y = y * fade;
        // A confined river leans on its bluff instead of cutting through it.
        let (lo, hi) = room[((x / ROOM_M) as usize).min(room.len() - 1)];
        let y = -soft_max(-soft_max(y, lo), -hi);
        path.push([p[0] - t[1] * y, p[1] + t[0] * y]);
    }
    let pts: Vec<[f64; 3]> = path.iter().map(|p| [p[0], p[1], 0.0]).collect();
    let mut pts = resample(&blur(&resample(&pts, STEP), 2), STEP);
    let loops = neck_cutoffs(&mut pts);
    let pts = resample(&blur(&pts, 1), STEP);
    // Water profile: a valley-long fall under the floodplain, never rising downstream.
    let gr: Vec<f64> = {
        use rayon::prelude::*;
        pts.par_iter().step_by(4).map(|p| ground(p[0], p[1])).collect()
    };
    let half = 24usize;
    let med: Vec<f64> = (0..gr.len())
        .map(|i| {
            let mut w: Vec<f64> = gr[i.saturating_sub(half)..(i + half).min(gr.len())].to_vec();
            w.sort_by(f64::total_cmp);
            w[w.len() * 2 / 5]
        })
        .collect();
    let end_h = baked.last().unwrap()[2];
    // Running minimum only: any share of a running maximum lifts the water over every dip of
    // the plain, up to 11 m above the ground beside it.
    let mut down = med;
    for i in 1..down.len() {
        down[i] = down[i].min(down[i - 1]);
    }
    let level = |i: usize| -> f64 {
        let k = (i / 4).min(gr.len() - 1);
        let k1 = (k + 1).min(gr.len() - 1);
        let t = (i % 4) as f64 / 4.0;
        let g = down[k] * (1.0 - t) + down[k1] * t;
        // Banks 1.5 m high up the valley, half a metre by the lake.
        let rise = 0.45 + 1.15 * ((g - end_h) / 12.0).clamp(0.0, 1.0);
        g - rise
    };
    let mut course: Vec<CoursePoint> = Vec::with_capacity(pts.len());
    for (i, p) in pts.iter().enumerate() {
        let a = pts[i.saturating_sub(3)];
        let b = pts[(i + 3).min(pts.len() - 1)];
        let (u, v) = ([p[0] - a[0], p[1] - a[1]], [b[0] - p[0], b[1] - p[1]]);
        let turn = (u[0] * v[1] - u[1] * v[0]).atan2(u[0] * v[0] + u[1] * v[1]);
        let k = turn / (0.5 * (u[0].hypot(u[1]) + v[0].hypot(v[1]))).max(1.0);
        let chain = i as f64 * STEP;
        // Wider at the apex, narrower at the crossings, with a slow drift.
        let hw = HALF_WIDTH * (0.70 + 0.55 * smooth1(chain / 173.0, 931) + 1.9 * (k * HALF_WIDTH).abs().min(0.25));
        course.push(CoursePoint { e: p[0], n: p[1], h: level(i), half_width: hw, bend: k * HALF_WIDTH, chain });
    }
    let mut h = f64::MAX;
    for p in &mut course {
        h = h.min(p.h);
        p.h = h;
    }
    let mut oxbows = cutoffs(&course);
    for (k, l) in loops.iter().enumerate() {
        let m = l[l.len() / 2];
        let c = course.iter().min_by(|a, b| (a.e - m[0]).hypot(a.n - m[1]).total_cmp(&(b.e - m[0]).hypot(b.n - m[1]))).unwrap();
        oxbows.push(Oxbow { pts: l.iter().map(|p| (p[0], p[1], 0.9 * HALF_WIDTH)).collect(), h: c.h, fill: 0.5 * hash01(k as i64, 0, 951) });
    }
    Planform { course, oxbows, marsh: None }
}

/// Spacing of the stations of [`valley_room`] (m).
const ROOM_M: f64 = 20.0;

/// The larger of two offsets, rounded over 12 m where they meet.
fn soft_max(a: f64, b: f64) -> f64 {
    let d = (a - b) / 12.0;
    a.max(b) + 12.0 * (-d.abs()).exp().ln_1p()
}

/// How far the river may swing right (negative) and left of the axis before it meets ground more
/// than 4 m above it, less its own half width. One pair per [`ROOM_M`] of the axis.
fn valley_room(axis: &[[f64; 3]], at: &(dyn Fn(f64) -> ([f64; 2], [f64; 2]) + Sync), ground: &(dyn Fn(f64, f64) -> f64 + Sync)) -> Vec<(f64, f64)> {
    use rayon::prelude::*;
    const D: f64 = 14.0;
    const N: i32 = 30;
    let count = (axis.len() - 1) as f64 * 10.0 / ROOM_M;
    let raw: Vec<(f64, f64)> = (0..count as usize + 1)
        .into_par_iter()
        .map(|k| {
            let x = k as f64 * ROOM_M;
            let (p, t) = at(x.min((axis.len() - 2) as f64 * 10.0));
            let top = axis[((x / 10.0) as usize).min(axis.len() - 1)][2] + 4.0;
            let low: Vec<bool> = (-N..=N).map(|i| ground(p[0] - t[1] * f64::from(i) * D, p[1] + t[0] * f64::from(i) * D) < top).collect();
            // The smoothed axis may itself lie on a bluff: start from the nearest low ground.
            let Some(from) = (0..=N).flat_map(|i| [N + i, N - i]).find(|&i| low[i as usize]) else { return (0.0, 0.0) };
            let lo = (0..=from).rev().take_while(|&i| low[i as usize]).last().unwrap();
            let hi = (from..=2 * N).take_while(|&i| low[i as usize]).last().unwrap();
            let open = |i: i32, end: i32| if i == end { f64::from(end - N) * 1e3 } else { f64::from(i - N) * D };
            let (lo, hi) = (open(lo, 0) + 20.0, open(hi, 2 * N) - 20.0);
            if lo < hi { (lo, hi) } else { (lo.midpoint(hi), lo.midpoint(hi)) }
        })
        .collect();
    // The tightest place within 60 m decides, so a bend does not clip a spur between stations.
    let near = |k: usize| raw[k.saturating_sub(3)..(k + 4).min(raw.len())].iter();
    let tight: Vec<[f64; 3]> = (0..raw.len())
        .map(|k| {
            let lo = near(k).map(|r| r.0).fold(f64::MIN, f64::max).max(-600.0);
            let hi = near(k).map(|r| r.1).fold(f64::MAX, f64::min).min(600.0);
            if lo < hi { [lo, hi, 0.0] } else { [lo.midpoint(hi), lo.midpoint(hi), 0.0] }
        })
        .collect();
    blur(&tight, 2).into_iter().map(|v| (v[0], v[1])).collect()
}

/// Where two arms of the river nearly touch, it breaks through: the loop between them leaves
/// the course (returned with its ends silted shut) and lies beside it as a young oxbow.
fn neck_cutoffs(pts: &mut Vec<[f64; 3]>) -> Vec<Vec<[f64; 3]>> {
    let mut loops = Vec::new();
    let mut i = 0;
    while i < pts.len() {
        let near = (i + 20..(i + 260).min(pts.len())).rev().find(|&j| (pts[j][0] - pts[i][0]).hypot(pts[j][1] - pts[i][1]) < NECK_M);
        if let Some(j) = near {
            let cut: Vec<_> = pts.drain(i + 1..j).collect();
            if cut.len() > 24 {
                loops.push(cut[5..cut.len() - 5].to_vec());
            }
        }
        i += 1;
    }
    loops
}

/// Cut-off loops: omega-shaped arcs beside the course, in every state of filling.
fn cutoffs(course: &[CoursePoint]) -> Vec<Oxbow> {
    let mut out: Vec<Oxbow> = Vec::new();
    let pitch = 46usize; // about 276 m of channel per site
    for site in 1..course.len() / pitch {
        for side in 0..2 {
            let r = |s: u32| hash01(site as i64, side, s);
            if r(941) > 0.52 {
                continue;
            }
            let i = site * pitch + (r(942) * 30.0) as usize;
            let Some(c) = course.get(i) else { continue };
            let b = &course[(i + 1).min(course.len() - 1)];
            let l = (b.e - c.e).hypot(b.n - c.n).max(1e-9);
            let t = [(b.e - c.e) / l, (b.n - c.n) / l];
            let sgn = if side == 0 { 1.0 } else { -1.0 };
            let nrm = [-t[1] * sgn, t[0] * sgn];
            let radius = 34.0 + 42.0 * r(943);
            let off = radius + 40.0 + 190.0 * r(944) * r(944);
            let (ce, cn) = (c.e + nrm[0] * off, c.n + nrm[1] * off);
            let sweep = 2.4 + 2.1 * r(945);
            let open = (-nrm[1]).atan2(-nrm[0]) + 1.1 * (r(946) - 0.5);
            let squash = 0.72 + 0.4 * r(947);
            let fill = 0.25 + 0.75 * r(948);
            let steps = (radius * sweep / 5.0) as usize;
            let pts: Vec<(f64, f64, f64)> = (0..=steps)
                .map(|k| {
                    let u = k as f64 / steps as f64;
                    let a = open + std::f64::consts::PI + (u - 0.5) * sweep;
                    let rr = radius * (1.0 + 0.16 * (smooth1(u * 4.0 + site as f64 * 7.0, 951) - 0.5));
                    let (px, py) = (rr * a.cos(), rr * squash * a.sin());
                    // Plugged with silt toward both ends of the old loop.
                    let w = HALF_WIDTH * (0.86 - 0.3 * fill) * (1.0 - (2.0 * u - 1.0).abs().powi(4)).max(0.06).sqrt();
                    (ce + px, cn + py, w * (0.85 + 0.3 * smooth1(u * 9.0 + site as f64, 952)))
                })
                .collect();
            // Keep clear of the live channel and of loops already placed.
            let near = course[i.saturating_sub(160)..(i + 160).min(course.len())].iter().any(|q| pts.iter().any(|p| (p.0 - q.e).hypot(p.1 - q.n) < p.2 + q.half_width + 7.0));
            let hit = out.iter().rev().take(6).any(|o| o.pts.iter().any(|q| pts.iter().any(|p| (p.0 - q.0).hypot(p.1 - q.1) < p.2 + q.2 + 6.0)));
            if !near && !hit {
                out.push(Oxbow { pts, h: c.h + 0.35 + 0.35 * fill, fill });
            }
        }
    }
    out
}

/// The river plane by itself: origin and unit axes (ECEF).
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    pub anchor: DVec3,
    pub east: DVec3,
    pub north: DVec3,
}

impl Plane {
    pub fn project(&self, p: DVec3) -> (f64, f64) {
        let d = p - self.anchor;
        (d.dot(self.east), d.dot(self.north))
    }

    /// Latitude and longitude (degrees) of the ground under a plane point.
    pub fn geodetic(&self, e: f64, n: f64) -> (f64, f64) {
        let mut p = self.anchor + self.east * e + self.north * n;
        for _ in 0..2 {
            let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(p);
            // The valley floor lies near 1,280 m.
            let (qe, qn) = self.project(stw_planet_shape::ellipsoid::geodetic_to_ecef(lat, lon, 1280.0));
            p += self.east * (e - qe) + self.north * (n - qn);
        }
        let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(p);
        (lat.to_degrees(), lon.to_degrees())
    }
}

impl Rivers {
    /// Replaces the baked valley river by [`generate`]'s course and leads its tributaries
    /// to the new banks. Consumers see ordinary segments afterwards.
    pub fn naturalize(&mut self, ground: &(dyn Fn(f64, f64) -> f64 + Sync)) {
        let plan = generate(self, ground);
        if plan.course.len() < 2 {
            return;
        }
        let Some(model) = self.segments.iter().copied().find(|s| s.half_width() > JORDAN_HW && s.d[1].to_bits() == 5) else { return };
        let old: Vec<SegmentGpu> = self.segments.iter().copied().filter(|s| s.half_width() > JORDAN_HW).collect();
        self.segments.retain(|s| s.half_width() <= JORDAN_HW);
        // Mouths: a small stream that ended on the old river continues to the new one.
        let mut links = Vec::new();
        for (k, s) in self.segments.iter().enumerate() {
            let end = [s.a[2], s.a[3]];
            let last = self.segments.get(k + 1).is_none_or(|x| (x.a[0] - end[0]).hypot(x.a[1] - end[1]) > 0.5);
            if last && old.iter().any(|o| (o.a[0] - end[0]).hypot(o.a[1] - end[1]) < 30.0) {
                let q = plan.course.iter().min_by(|a, b| (a.e - end[0] as f64).hypot(a.n - end[1] as f64).total_cmp(&(b.e - end[0] as f64).hypot(b.n - end[1] as f64))).unwrap();
                let (dx, dy) = (q.e - end[0] as f64, q.n - end[1] as f64);
                let len = dx.hypot(dy);
                let n = (len / 7.0).ceil().max(1.0) as usize;
                let at = |t: f64| {
                    let sway = (t * std::f64::consts::PI).sin() * (0.16 * len) * (3.0 * t + s.a[0] as f64).sin();
                    (end[0] as f64 + dx * t - dy / len.max(1.0) * sway, end[1] as f64 + dy * t + dx / len.max(1.0) * sway)
                };
                let (h0, h1) = (s.b[1] as f64, q.h.min(s.b[1] as f64));
                let mut chain = s.d[0] as f64 + f64::from((s.a[2] - s.a[0]).hypot(s.a[3] - s.a[1]));
                let mut turns = 0.0;
                for i in 0..n {
                    let (t0, t1) = (i as f64 / n as f64, (i + 1) as f64 / n as f64);
                    let (p0, p1) = (at(t0), at(t1));
                    let mut c = *s;
                    c.a = [p0.0 as f32, p0.1 as f32, p1.0 as f32, p1.1 as f32];
                    c.b[0] = (h0 + (h1 - h0) * t0) as f32;
                    c.b[1] = (h0 + (h1 - h0) * t1) as f32;
                    c.d[0] = chain as f32;
                    let step = (p1.0 - p0.0).hypot(p1.1 - p0.1);
                    // Stationary waves and steps run on along the link (as bake_segments.py).
                    let f2 = f64::from(s.c[1] * s.c[1]);
                    let wave = (std::f64::consts::TAU * f64::from(s.b[3]) * f2 / (1.0 + f2 / 3.0)).max(0.05);
                    c.d[2] = (f64::from(s.d[2]) + turns / wave).rem_euclid(4096.0) as f32;
                    c.d[3] = (f64::from(s.d[3]) + turns / (12.0 * f64::from(s.b[2]))).rem_euclid(4096.0) as f32;
                    turns += step;
                    chain += step;
                    links.push(c);
                }
            }
        }
        self.segments.extend(links);
        // Steps are counted segment by segment: the half width changes at every joint, and the whole
        // chainage over it would jump there (depth and speed follow this coordinate: a seam).
        let mut steps = 0.0;
        for w in plan.course.windows(2) {
            let mut s = model;
            s.a = [w[0].e as f32, w[0].n as f32, w[1].e as f32, w[1].n as f32];
            s.b = [w[0].h as f32, w[1].h as f32, (0.5 * (w[0].half_width + w[1].half_width)) as f32, model.b[3]];
            // A lowland river at this discharge, wider and slower than the confined one.
            s.c[0] = model.c[0] * 0.55;
            s.c[1] = model.c[1] * 0.55;
            s.d[0] = w[0].chain as f32;
            let f2 = f64::from(s.c[1] * s.c[1]);
            let wave = (std::f64::consts::TAU * f64::from(s.b[3]) * f2 / (1.0 + f2 / 3.0)).max(0.05);
            s.d[2] = (w[0].chain / wave).rem_euclid(4096.0) as f32;
            s.d[3] = f64::rem_euclid(steps, 4096.0) as f32;
            steps += (w[1].e - w[0].e).hypot(w[1].n - w[0].n) / (12.0 * f64::from(s.b[2]));
            self.segments.push(s);
        }
        self.index();
        self.natural = plan;
    }

    /// Rebuilds the cell lists: every segment within half width + pad of the cell.
    fn index(&mut self) {
        let mut lists: Vec<Vec<u32>> = vec![Vec::new(); self.rows * self.cols];
        for (i, s) in self.segments.iter().enumerate() {
            let pad = s.half_width() as f64 + self.pad_m;
            let [x, y, u, v] = s.a.map(f64::from);
            let c0 = ((x.min(u) - pad - self.e0) / self.cell_m).floor().max(0.0) as usize;
            let r0 = ((y.min(v) - pad - self.n0) / self.cell_m).floor().max(0.0) as usize;
            let c1 = (((x.max(u) + pad - self.e0) / self.cell_m).floor()).min(self.cols as f64 - 1.0);
            let r1 = (((y.max(v) + pad - self.n0) / self.cell_m).floor()).min(self.rows as f64 - 1.0);
            if c1 < 0.0 || r1 < 0.0 {
                continue;
            }
            for r in r0..=r1 as usize {
                for c in c0..=c1 as usize {
                    lists[r * self.cols + c].push(i as u32);
                }
            }
        }
        self.cell_start.clear();
        self.cell_items.clear();
        for l in lists {
            self.cell_start.push(self.cell_items.len() as u32);
            self.cell_items.extend(l);
        }
        self.cell_start.push(self.cell_items.len() as u32);
    }

    pub fn plane_axes(&self) -> Plane {
        let (anchor, east, north) = self.plane_frame();
        Plane { anchor, east, north }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plane_round_trip() {
        let up = DVec3::new(-0.2826, -0.7041, 0.6514).normalize();
        let (lat, lon) = (up.z.asin(), up.y.atan2(up.x));
        let up = stw_planet_shape::ellipsoid::normal_from_geodetic(lat, lon);
        let east = DVec3::new(-lon.sin(), lon.cos(), 0.0);
        let p = Plane { anchor: stw_planet_shape::ellipsoid::geodetic_to_ecef(lat, lon, 0.0), east, north: up.cross(east) };
        let (a, b) = p.geodetic(-7000.0, 21000.0);
        let (e, n) = p.project(stw_planet_shape::ellipsoid::geodetic_to_ecef(a.to_radians(), b.to_radians(), 1280.0));
        assert!((e + 7000.0).hypot(n - 21000.0) < 0.01);
    }

    #[test]
    fn a_narrow_neck_is_cut_and_its_loop_kept() {
        // One omega loop on a stem of two arms 27 m apart, which spread out below it.
        let arm = |k: i32| (13.6 + 4.2 * (k - 10).max(0) as f64, -6.0 * k as f64);
        let mut p: Vec<[f64; 3]> = (1..100).rev().map(|k| [-arm(k).0, arm(k).1, 0.0]).collect();
        p.extend((0..=60).map(|i| {
            let a = -1.4 + i as f64 / 60.0 * (std::f64::consts::PI + 2.8);
            [-80.0 * a.cos(), 79.0 + 80.0 * a.sin(), 0.0]
        }));
        p.extend((1..100).map(|k| [arm(k).0, arm(k).1, 0.0]));
        let loops = neck_cutoffs(&mut p);
        assert_eq!(loops.len(), 1);
        for i in 0..p.len() {
            for j in i + 20..p.len() {
                assert!((p[i][0] - p[j][0]).hypot(p[i][1] - p[j][1]) >= NECK_M);
            }
        }
    }

    #[test]
    fn blur_keeps_ends_and_straight_lines() {
        let line: Vec<[f64; 3]> = (0..100).map(|i| [i as f64, 2.0 * i as f64, 5.0]).collect();
        let out = blur(&line, 7);
        for (a, b) in line.iter().zip(&out) {
            assert!((a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
        }
    }
}
