//! Traces of animals: a routed net of deer and elk trails, and harvester ant discs.
//! Sources and measured numbers: `docs/research/landforms/traces.md`.
//!
//! A trail joins two nodes. Each level-15 cell (256 to 304 m) has one: its best saddle, or else the
//! hollow that a contour from the next saddle reaches. Between nodes A and B the trail is the zero line of
//!     F = height - lerp(height A, height B, t) + pull * n        (t along A-B, n across it)
//! so it contours round spurs into hollows and climbs evenly. The pull grows with n, so F changes sign
//! across the corridor at every t: the zero line runs unbroken from A to B, and no path is searched.
//!
//! [`Net`] is built once per level-15 cell from heights; [`trails`] and [`ants`] then look at one place.
#![allow(dead_code)]
#[cfg(not(feature = "in_crate"))]
#[path = "site.rs"]
mod site;
pub use site::{Ground, Relief, Site};
use site::{hash, unit, zero_mean};

const STREAM: u32 = 53 * 256;
/// Level of the node cells.
pub const NET: u32 = 15;
/// Level of the lattice of places a node can take (64 to 76 m).
const SPOT: u32 = 17;
/// Level of the ant cells (8 to 9.5 m). A cell has a nest if its draw beats its four neighbours'.
const NEST: u32 = 20;

/// What an animal left here.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Trace {
    /// Height added, m.
    pub dh: f32,
    /// Share of ground trodden or cleared bare, 0 to 1.
    pub bare: f32,
    /// Share of the ground's litter that is left, 0 to 1 (over 1: heaped).
    pub litter: f32,
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Node {
    pub i: u32,
    pub j: u32,
    /// Height, cm: every choice is made on whole centimetres.
    pub h: i32,
    pub saddle: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub a: Node,
    pub b: Node,
    /// Which way the ground rises across A to B: 1 to the left, -1 to the right.
    side: f32,
    /// Steepest slope across the way that leans against `side`, rise over run: there the trail goes straighter.
    against: f32,
    word: [u32; 4],
}

/// The trails that can touch one level-15 cell.
pub struct Net {
    pub edges: Vec<Edge>,
}

impl Net {
    /// `height(i, j)` is the coarse surface in metres at a level-32 address: the same surface that
    /// fills `Site::elev`. `metric` as in [`Site`], at the cell. About 1,600 heights.
    pub fn new(face: u8, ci: u32, cj: u32, metric: [[f32; 2]; 2], seed: [u32; 4], height: &impl Fn(u32, u32) -> f32) -> Net {
        const N: usize = 7; // cells: 5 x 5 with edges, one more ring to see their saddles
        const M: usize = N * 4 + 2;
        let mid = 1u32 << (31 - SPOT);
        let cm = |i: u32, j: u32| (height(i, j) * 100.0).round() as i32;
        let spot = |c: u32, x: usize| ((c << 2).wrapping_add(x as u32).wrapping_sub(13) << (32 - SPOT)).wrapping_add(mid);
        let h: Vec<i32> = (0..M * M).map(|k| cm(spot(ci, k % M), spot(cj, k / M))).collect();
        let at = |x: usize, y: usize| h[y * M + x];
        // How much of a saddle a spot is: rises on one line through it, falls on another, cm.
        let score = |x: usize, y: usize| {
            let o = at(x, y);
            let pair = [(1, 0), (1, 1), (0, 1), (-1, 1)].map(|(a, b): (isize, isize)| {
                let p = at(x.wrapping_add_signed(a), y.wrapping_add_signed(b)) - o;
                let q = at(x.wrapping_add_signed(-a), y.wrapping_add_signed(-b)) - o;
                (p.min(q), (-p).min(-q), p + q)
            });
            let up = pair.iter().map(|p| p.0).max().unwrap();
            let down = pair.iter().map(|p| p.1).max().unwrap();
            (up.min(down), pair.iter().map(|p| p.2).sum::<i32>())
        };
        let spots = |c: usize| (0..16).map(move |k| (1 + c % N * 4 + k % 4, 1 + c / N * 4 + k / 4));
        let best: Vec<(i32, usize, usize)> = (0..N * N)
            .map(|c| spots(c).map(|(x, y)| (score(x, y).0, x, y)).fold((i32::MIN, 0, 0), |a, b| if b.0 > a.0 { b } else { a }))
            .collect();
        let is_saddle = |c: usize| best[c].0 >= 100;
        let mut nodes = [Node::default(); 25];
        for (k, n) in nodes.iter_mut().enumerate() {
            let (cx, cy) = (k % 5 + 1, k / 5 + 1);
            let c = cy * N + cx;
            let (x, y) = if is_saddle(c) { (best[c].1, best[c].2) } else {
                // The hollow 20 m below the strongest saddle next door: 7 % over the usual 280 m.
                let next = (0..9).map(|q| (cy + q / 3 - 1) * N + cx + q % 3 - 1).filter(|&q| is_saddle(q))
                    .fold(None, |a: Option<usize>, b| if a.is_none_or(|a| best[b].0 > best[a].0) { Some(b) } else { a });
                let level = next.map_or_else(|| spots(c).map(|(x, y)| at(x, y)).sum::<i32>() / 16, |q| at(best[q].1, best[q].2) - 2000);
                spots(c).min_by_key(|&(x, y)| (at(x, y) - level).abs() - (score(x, y).1 / 4).clamp(-1500, 1500)).unwrap()
            };
            // A saddle stays where it is; a hollow moves up to 9 m so nodes do not sit on a lattice.
            let (gi, gj) = (ci.wrapping_add(cx as u32).wrapping_sub(3), cj.wrapping_add(cy as u32).wrapping_sub(3));
            let w = hash(seed, face, NET, gi, gj, STREAM);
            let j = |w: u32| if is_saddle(c) { 0 } else { (w >> 19) as i32 - (1 << 12) };
            let (i, jj) = (spot(ci, x).wrapping_add_signed(j(w[0])), spot(cj, y).wrapping_add_signed(j(w[1])));
            *n = Node { i, j: jj, h: cm(i, jj), saddle: is_saddle(c) };
        }
        let mut net = Net { edges: vec![] };
        let vec = |a: &Node, b: &Node| offset(metric, b.i.wrapping_sub(a.i), b.j.wrapping_sub(a.j));
        let steep = |a: &Node, b: &Node| {
            let d = vec(a, b);
            (i64::from((a.h - b.h).abs()) << 10) / (d[0].hypot(d[1]) as i64).max(1)
        };
        for k in 0..25usize {
            let (x, y) = (k % 5, k / 5);
            let (gi, gj) = (ci.wrapping_add(x as u32).wrapping_sub(2), cj.wrapping_add(y as u32).wrapping_sub(2));
            let n = |x: usize, y: usize| nodes[y * 5 + x];
            let mut add = |a: Node, b: Node, kind: u32| {
                let word = hash(seed, face, NET, gi, gj, STREAM + 1 + kind);
                let share = match (a.saddle, b.saddle, kind) { (true, true, _) => 60, (false, false, 2) => 30, (false, false, _) => 45, _ => 100 };
                if word[0] % 100 >= share { return; }
                // Which side is uphill along the way, and how strongly the ground anywhere leans the other way:
                // height differences over 48 m at seven places, cm. Left in (i, j) is left in metres only if the
                // metric keeps its hand.
                let (di, dj) = (b.i.wrapping_sub(a.i) as i32, b.j.wrapping_sub(a.j) as i32);
                let r = f64::from(3u32 << 12) / f64::from(di).hypot(f64::from(dj)).max(1.0);
                let (oi, oj) = ((-f64::from(dj) * r) as i32, (f64::from(di) * r) as i32);
                let hand = if metric[0][0] * metric[1][1] - metric[0][1] * metric[1][0] > 0.0 { 1 } else { -1 };
                let lean = [1, 2, 4, 6, 8, 10, 11].map(|q| {
                    let (mi, mj) = (a.i.wrapping_add_signed(di / 12 * q), a.j.wrapping_add_signed(dj / 12 * q));
                    hand * (cm(mi.wrapping_add_signed(oi), mj.wrapping_add_signed(oj)) - cm(mi.wrapping_add_signed(-oi), mj.wrapping_add_signed(-oj)))
                });
                let side = if lean.iter().sum::<i32>() >= 0 { 1 } else { -1 };
                let against = lean.iter().map(|l| -l * side).max().unwrap().max(0) as f32 / 4800.0;
                net.edges.push(Edge { a, b, side: side as f32, against, word });
            };
            if x < 4 { add(n(x, y), n(x + 1, y), 0); }
            if y < 4 { add(n(x, y), n(x, y + 1), 1); }
            if x < 4 && y < 4 {
                // One diagonal per square, the gentler one, so diagonals never cross.
                let (p, q) = ((n(x, y), n(x + 1, y + 1)), (n(x + 1, y), n(x, y + 1)));
                if steep(&p.0, &p.1) <= steep(&q.0, &q.1) { add(p.0, p.1, 2) } else { add(q.0, q.1, 2) }
            }
        }
        // Only what can reach the middle cell: a trail stays within 0.45 of its length, strands 14 m more.
        let span = |a: u32, b: u32, c: u32, r: i64| {
            let o = |v: u32| i64::from(v.wrapping_sub(c << (32 - NET)) as i32);
            o(a).min(o(b)) - r < 1 << (32 - NET) && o(a).max(o(b)) + r > 0
        };
        net.edges.retain(|e| {
            let r = f64::from(e.b.i.wrapping_sub(e.a.i) as i32).hypot(f64::from(e.b.j.wrapping_sub(e.a.j) as i32)) * 0.5 + 16384.0;
            span(e.a.i, e.b.i, ci, r as i64) && span(e.a.j, e.b.j, cj, r as i64)
        });
        net
    }
}

fn offset(m: [[f32; 2]; 2], di: u32, dj: u32) -> [f32; 2] {
    let k = 1.0 / (1u32 << 14) as f32;
    let (a, b) = (di as i32 as f32 * k, dj as i32 as f32 * k);
    [a * m[0][0] + b * m[1][0], a * m[0][1] + b * m[1][1]]
}

/// Where the place lies on one trail.
#[derive(Clone, Copy, Debug)]
pub struct Along {
    /// Signed metres across the trail, positive to the left of A to B.
    pub d: f32,
    /// Metres along the straight line from A.
    pub s: f32,
    pub len: f32,
    /// Direction across the trail, unit, toward positive `d`.
    pub across: [f32; 2],
    /// Climb from A to B over the straight line, rise over run.
    pub grade: f32,
    pub f: f32,
}

impl Edge {
    /// How much this trail is used, 0 to 1, from its grade: full to 14 %, none over 30 %.
    pub fn use_(&self, len: f32) -> f32 {
        (1.0 - smooth(0.14, 0.30, (self.b.h - self.a.h).abs() as f32 * 0.01 / len)) * (1.0 - smooth(0.25, 0.5, self.against)) * (0.65 + 0.35 * unit(self.word[1]))
    }
    pub fn along(&self, s: &Site) -> Option<Along> {
        let a = offset(s.metric, s.i.wrapping_sub(self.a.i), s.j.wrapping_sub(self.a.j));
        let b = offset(s.metric, self.b.i.wrapping_sub(self.a.i), self.b.j.wrapping_sub(self.a.j));
        let len = b[0].hypot(b[1]).max(1.0);
        let u = [b[0] / len, b[1] / len];
        let (x, n) = (a[0] * u[0] + a[1] * u[1], a[1] * u[0] - a[0] * u[1]);
        if x < -2.0 || x > len + 2.0 || n.abs() > 0.45 * len { return None; }
        let (ha, hb) = (self.a.h as f32 * 0.01, self.b.h as f32 * 0.01);
        let grade = (hb - ha) / len;
        // Nothing walks straight on level ground: the line pulled toward is a bow, up to a sixth of the length.
        let b = [8, 16, 24].map(|q| (self.word[1] >> q & 255) as f32 / 127.5 - 1.0);
        let pi = std::f32::consts::PI * (x / len).clamp(0.0, 1.0);
        let n0 = n - len * (0.09 * b[0] * pi.sin() + 0.05 * b[1] * (2.0 * pi).sin() + 0.03 * b[2] * (3.0 * pi).sin());
        let turn = -std::f32::consts::PI * (0.09 * b[0] * pi.cos() + 0.10 * b[1] * (2.0 * pi).cos() + 0.09 * b[2] * (3.0 * pi).cos());
        // The pull toward it: weak in the open, strong in the last 25 m and far out.
        let (e0, e1) = ((-x.max(0.0) / 12.0).exp(), (-(len - x).max(0.0) / 12.0).exp());
        let pull = 0.08 + 1.3 * self.against + 1.5 * (e0 + e1);
        let far = (n.abs() - 0.28 * len).max(0.0);
        let f = s.elev - ha - grade * x.clamp(0.0, len) + self.side * (pull * n0 + 2.0 * far * n.signum());
        let dx = if x > 0.0 && x < len { -grade + self.side * (n0 * 0.125 * (e1 - e0) + pull * turn) } else { 0.0 };
        let dn = self.side * (pull + if far > 0.0 { 2.0 } else { 0.0 });
        let g = [s.grad[0] + dx * u[0] - dn * u[1], s.grad[1] + dx * u[1] + dn * u[0]];
        let gl = g[0].hypot(g[1]).max(1e-4);
        // Second-order distance, so a flat spot of F does not become a wide bare patch.
        let k = s.curv[0].abs().max(s.curv[1].abs()) + 1e-3;
        let d = f.signum() * 2.0 * f.abs() / (gl + (gl * gl + 2.0 * k * f.abs()).sqrt());
        Some(Along { d, s: x, len, across: [g[0] / gl, g[1] / gl], grade, f })
    }
}

/// How much the ground lets a trail show, 0 to 1.
pub fn trail_weight(s: &Site) -> f32 {
    let slope = s.slope();
    let soft = match s.ground { Ground::Playa => 0.0, Ground::Sand => 0.5, _ => 1.0 };
    soft * (1.0 - smooth(0.70, 1.0, slope)) * (1.0 - smooth(0.25, 0.7, s.rock)) * smooth(0.3, 1.5, s.above_channel)
}

/// Trails at a place. `foot` is the width the answer is averaged over, m (0: a point).
pub fn trails(s: &Site, net: &Net, foot: f32) -> Trace {
    let w0 = trail_weight(s);
    let (mut dh, mut bare, mut sum) = (0.0f32, 0.0f32, 0.0f32);
    if w0 > 0.0 {
        for e in &net.edges {
            let Some(p) = e.along(s) else { continue };
            if p.d.abs() > 14.0 + 3.0 * foot { continue; }
            let used = w0 * e.use_(p.len);
            if used <= 0.0 { continue; }
            let tau = std::f32::consts::TAU;
            let ph = |k: usize, b: u32| (e.word[k] >> b & 255) as f32 / 256.0 * tau;
            let ends = smooth(0.0, 30.0, p.s) * smooth(0.0, 30.0, p.len - p.s);
            let past = (-p.s).max(p.s - p.len).max(0.0);
            let wander = ends * (0.45 * (p.s * tau / 19.0 + ph(2, 0)).sin() + 0.20 * (p.s * tau / 7.3 + ph(2, 8)).sin());
            // Slope across the trail, positive when the ground rises toward positive d.
            let cross = (s.grad[0] * p.across[0] + s.grad[1] * p.across[1]).clamp(-0.9, 0.9);
            // On open slopes the herd spreads: up to three strands that part and join again.
            let open = ends * smooth(0.10, 0.25, s.slope());
            for k in 0..3u32 {
                let (off, share) = if k == 0 { (0.0, 1.0) } else {
                    let turns = (1 + (e.word[3] >> (4 * k) & 1)) as f32;
                    let amp = (2.0 + 5.0 * (e.word[3] >> (8 * k) & 255) as f32 / 256.0) * if k == 1 { 1.0 } else { -1.0 };
                    let sw = (turns * std::f32::consts::PI * p.s / p.len).sin();
                    (open * amp * sw * sw, 0.7)
                };
                let half = 0.20 + 0.05 * unit(e.word[1]); // tread 40 to 50 cm
                let w = (half * half + 0.25 * foot * foot).sqrt();
                let x = p.d - wander - off;
                let u = x.hypot(past) / w;
                if u > 3.5 { continue; }
                let (q, thin) = (used * share, half / w);
                let bell = (-u * u).exp();
                // Worn down with a raised edge, and cut into the slope: both keep the mean across the trail.
                let sunk = -0.035 * (1.0 - 2.0 * u * u) * bell * thin;
                let bench = -0.6 * cross * x * (-(u * u) * (u * u) / 4.0).exp() * thin * thin;
                sum += bell;
                dh += q * (sunk + bench);
                bare = bare.max(q * thin * (-(u * u) * (u * u)).exp());
            }
        }
    }
    // Strands that lie on top of each other count once.
    dh /= sum.max(1.0);
    Trace { dh, bare: 0.9 * bare, litter: 1.0 - bare }
}

/// Ground for the western harvester ant: dry, deep, open and gentle.
pub fn ant_weight(s: &Site) -> f32 {
    let soil = match s.ground {
        Ground::LakeBeds | Ground::Alluvium => 1.0,
        Ground::Till | Ground::Colluvium | Ground::Sand | Ground::Shale => 0.7,
        _ => 0.0,
    };
    soil * (1.0 - smooth(1800.0, 2200.0, s.elev)) * (1.0 - smooth(0.15, 0.35, s.slope()))
        * (1.0 - smooth(0.05, 0.3, s.rock)) * smooth(1.0, 3.0, s.above_channel)
}

/// A nest: middle (from the place, m), radius of the cleared disc.
fn nest(s: &Site, seed: [u32; 4], ci: u32, cj: u32) -> Option<([f32; 2], f32, [u32; 4])> {
    let draw = |a: u32, b: u32| hash(seed, s.face, NEST, ci.wrapping_add(a), cj.wrapping_add(b), STREAM + 16);
    let w = draw(0, 0);
    if [(1, 0), (u32::MAX, 0), (0, 1), (0, u32::MAX)].iter().any(|&(a, b)| draw(a, b)[0] >= w[0]) { return None; }
    let d = s.from_cell(NEST, ci, cj);
    let j = [(unit(w[1]) - 0.5) * 0.22, (unit(w[2]) - 0.5) * 0.22]; // of a level-18 cell: 0.44 of the ant cell each way
    let m = s.metric;
    let d = [d[0] - j[0] * m[0][0] - j[1] * m[1][0], d[1] - j[0] * m[0][1] - j[1] * m[1][1]];
    Some((d, 0.7 + unit(w[3]), w))
}

/// Harvester ant discs at a place: a cleared ring with a gravel cone in it.
pub fn ants(s: &Site, seed: [u32; 4], foot: f32) -> Trace {
    let w0 = ant_weight(s);
    let mut out = Trace { litter: 1.0, ..Trace::default() };
    if w0 <= 0.0 { return out; }
    for (ci, cj) in s.around(NEST) {
        let Some((d, r, w)) = nest(s, seed, ci, cj) else { continue };
        let l = d[0].hypot(d[1]);
        if l > 1.35 * r + foot { continue; }
        // A ragged edge: 3 and 7 lobes, 9 % of the radius.
        let a = d[1].atan2(d[0]);
        let ph = |b: u32| (w[0] >> b & 255) as f32 / 40.7;
        let edge = r * (1.0 + 0.055 * (3.0 * a + ph(8)).cos() + 0.035 * (7.0 * a + ph(16)).cos());
        let soft = 0.12 + 0.5 * foot;
        let disc = 1.0 - smooth(edge - soft, edge + soft, l);
        // Cone: 0.3 to 0.94 m across and 5 to 23 cm high (mean 0.62 m and 14 cm), rounded top.
        let (rc, hc) = (0.15 + 0.32 * (r - 0.7), 0.05 + 0.18 * (r - 0.7));
        let rw = rc.hypot(0.5 * foot);
        let u = l / rw;
        let cone = hc * (rc / rw).powi(2) * if u < 1.5 { let v = 1.0 - u * u / 2.25; v * v } else { 0.0 };
        out.dh += w0 * (cone - 0.012 * disc);
        out.bare = out.bare.max(0.92 * w0 * disc);
        out.litter = out.litter.min(1.0 - w0 * disc);
    }
    out
}

/// Mean bare share of [`ants`] over many cells: what a view too coarse for single discs must show.
pub fn ants_mean(s: &Site) -> f32 {
    let m = s.metric;
    let cell = (m[0][0] * m[1][1] - m[0][1] * m[1][0]).abs() / 16.0;
    0.92 * ant_weight(s) * 0.20 * std::f32::consts::PI * 1.523 / cell
}

pub fn raw(s: &Site, seed: [u32; 4], net: &Net) -> f32 { trails(s, net, 0.0).dh + ants(s, seed, 0.0).dh }

/// Both traces as relief. `net` is the one of the level-15 cell that holds `s`.
pub fn relief(s: &Site, seed: [u32; 4], net: &Net) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed, net)), ..Relief::default() }
}

/// Bare and litter share of both traces.
pub fn cover(s: &Site, seed: [u32; 4], net: &Net, foot: f32) -> Trace {
    let (a, b) = (trails(s, net, foot), ants(s, seed, foot));
    Trace { dh: a.dh + b.dh, bare: a.bare.max(b.bare), litter: a.litter.min(b.litter) }
}

/// Walks the trail of `e` from A in steps of `step` metres. `site(i, j)` as for the net. Returns the
/// places, or how far it still was from B when it stopped.
pub fn walk(e: &Edge, step: f32, site: &impl Fn(u32, u32) -> Site) -> Result<Vec<Site>, f32> {
    let mut s = site(e.a.i, e.a.j);
    let mut out = vec![s];
    let mut heading = {
        let b = offset(s.metric, e.b.i.wrapping_sub(e.a.i), e.b.j.wrapping_sub(e.a.j));
        let l = b[0].hypot(b[1]);
        [b[0] / l, b[1] / l]
    };
    for _ in 0..(1500.0 / step) as u32 {
        let r = offset(s.metric, e.b.i.wrapping_sub(s.i), e.b.j.wrapping_sub(s.j));
        let left = r[0].hypot(r[1]);
        if left < 2.0 * step { return Ok(out); }
        let Some(p) = e.along(&s) else { return Err(left) };
        let (c, t) = (p.across, [p.across[1], -p.across[0]]);
        let sg = if t[0] * heading[0] + t[1] * heading[1] < 0.0 { -1.0 } else { 1.0 };
        heading = [t[0] * sg, t[1] * sg];
        let fix = p.d.clamp(-step, step);
        let (x, y) = (heading[0] * step - c[0] * fix, heading[1] * step - c[1] * fix);
        let m = s.metric;
        let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
        let (a, b) = ((x * m[1][1] - y * m[1][0]) / det, (y * m[0][0] - x * m[0][1]) / det);
        s = site(s.i.wrapping_add_signed((a * 16384.0) as i32), s.j.wrapping_add_signed((b * 16384.0) as i32));
        out.push(s);
    }
    Err(f32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: [u32; 4] = [7, 11, 13, 17];

    /// Hills with saddles about every 700 m, slopes to 28 degrees: height at metres (x, y).
    fn hills(x: f64, y: f64) -> f64 {
        1900.0 + 70.0 * (y / 143.0).cos() + 24.0 * (x / 111.0 + 0.4 * (y / 200.0).sin()).cos() + 9.0 * (x / 47.0 + y / 61.0).sin()
    }
    fn xy(i: u32, j: u32) -> (f64, f64) {
        let f = |v: u32| (f64::from(v) / 16384.0 - 40_000.0) * 32.0;
        (f(i), f(j))
    }
    fn height(i: u32, j: u32) -> f32 { let (x, y) = xy(i, j); hills(x, y) as f32 }
    fn site(i: u32, j: u32) -> Site {
        let (x, y) = xy(i, j);
        let g = |a: f64, b: f64| hills(x + a, y + b);
        let grad = [((g(1.0, 0.0) - g(-1.0, 0.0)) / 2.0) as f32, ((g(0.0, 1.0) - g(0.0, -1.0)) / 2.0) as f32];
        let mut s = Site { i, j, elev: g(0.0, 0.0) as f32, ..Site::flat(0.0, 0.0, grad, Ground::Colluvium) };
        let d = s.down();
        let (u, v) = (f64::from(d[0]) * 4.0, f64::from(d[1]) * 4.0);
        s.curv = [((g(u, v) + g(-u, -v) - 2.0 * g(0.0, 0.0)) / 16.0) as f32, ((g(-v, u) + g(v, -u) - 2.0 * g(0.0, 0.0)) / 16.0) as f32];
        s
    }
    const C: u32 = 5000; // level-15 cell at metre 0
    fn net(a: u32, b: u32) -> Net { Net::new(4, C + a, C + b, [[32.0, 0.0], [0.0, 32.0]], SEED, &height) }
    fn own(n: &Net, a: u32, b: u32) -> impl Iterator<Item = &Edge> { n.edges.iter().filter(move |e| (e.a.i >> 17, e.a.j >> 17) == (C + a, C + b)) }

    #[test]
    fn every_trail_arrives_and_climbs_gently() {
        let (mut n, mut lost, mut grades, mut falls) = (0, 0, vec![], vec![]);
        for c in 0..36 {
            let t = net(c % 6, c / 6);
            for e in own(&t, c % 6, c / 6) {
                let (Some(p), ) = (e.along(&site(e.a.i, e.a.j)), ) else { panic!() };
                if e.use_(p.len) < 0.3 { continue; }
                n += 1;
                match walk(e, 1.0, &site) {
                    Err(d) => { lost += 1; println!("lost {d:.0} m from B, {p:?}"); for q in [0.5f32, 0.25] { println!("  step {q}: {:?}", walk(e, q, &site).map(|w| w.len())); } }
                    Ok(w) => for k in w.windows(9).step_by(8) {
                        grades.push((k[8].elev - k[0].elev).abs() / 8.0);
                        falls.push(k[4].slope());
                    },
                }
            }
        }
        grades.sort_by(f32::total_cmp); falls.sort_by(f32::total_cmp);
        let q = |v: &[f32], q: f32| v[(v.len() as f32 * q) as usize];
        println!("trails {n}, lost {lost}; grade p50 {:.3} p90 {:.3}, ground p50 {:.3} p90 {:.3}", q(&grades, 0.5), q(&grades, 0.9), q(&falls, 0.5), q(&falls, 0.9));
        assert!(n > 40 && lost * 50 <= n, "{lost} of {n} trails do not arrive");
        assert!(q(&grades, 0.5) < 0.12 && q(&grades, 0.9) < 0.30);
    }

    #[test]
    fn saddles_are_joined() {
        // Every saddle has a used trail; where a joined node lies lower, one of the used trails goes down.
        let (mut n, mut any, mut low, mut down) = (0, 0, 0, 0);
        for c in 0..100 {
            let t = net(c % 10, c / 10);
            let mid = |e: &Node| (e.i >> 17, e.j >> 17) == (C + c % 10, C + c / 10);
            let Some(me) = t.edges.iter().flat_map(|e| [e.a, e.b]).find(|e| mid(e) && e.saddle) else { continue };
            let mine: Vec<_> = t.edges.iter().filter(|e| mid(&e.a) || mid(&e.b)).collect();
            let used = |e: &Edge| e.use_(e.along(&site(e.a.i, e.a.j)).unwrap().len) > 0.3;
            let lower = |e: &Edge| e.a.h.min(e.b.h) < me.h;
            n += 1;
            any += u32::from(mine.iter().any(|e| used(e)));
            low += u32::from(mine.iter().any(|e| lower(e)));
            down += u32::from(mine.iter().any(|e| lower(e) && used(e)));
        }
        println!("saddles {n}, with a trail {any}; with a lower node {low}, trail down to it {down}");
        assert!(n >= 5 && any == n && down * 10 >= low * 9);
    }

    #[test]
    fn neighbouring_nets_agree_and_cells_join() {
        // Level-15 cell edges: both nets give the same trail. Level-18 cell edges: no step.
        let (l, r, u) = (net(0, 0), net(1, 0), net(0, 1));
        let mut worst = 0.0f32;
        let mut seen = 0;
        for k in 0..2560u32 {
            let along = (C << 17) + k * 51;
            for (a, b, m) in [((C + 1) << 17, along, &r), (along, (C + 1) << 17, &u)] {
                let s = site(a, b);
                let (p, q) = (trails(&s, &l, 0.0), trails(&s, m, 0.0));
                assert_eq!(p, q);
                seen += u32::from(p.bare > 0.2);
            }
        }
        assert!(seen > 0, "no trail crosses the edges: the test sees nothing");
        for k in 0..2000u32 {
            let (i, j) = ((C << 17) + ((k % 7 + 1) << 14), (C << 17) + k * 60);
            let (p, q) = (relief(&site(i - 1, j), SEED, &l).dh, relief(&site(i, j), SEED, &l).dh);
            worst = worst.max((p - q).abs());
        }
        println!("largest step over 2.3 mm: {worst} m");
        assert!(worst < 0.004);
    }

    #[test]
    fn mean_is_kept() {
        let t = net(2, 2);
        for c in 0..6u32 {
            let (ci, cj) = (((C + 2) << 3) + c % 3 * 3, ((C + 2) << 3) + c / 3 * 3);
            let mut m = 0.0;
            for k in 0..64 * 64u32 { m += relief(&site((ci << 14) + (k % 64) * 256 + 100, (cj << 14) + (k / 64) * 256 + 100), SEED, &t).dh; }
            m /= 4096.0;
            assert!(m.abs() < 0.004, "cell {c}: mean {m} m");
        }
    }

    #[test]
    fn trail_size_is_measured_size() {
        // Straight across one trail on a 20 degree slope: bare width, cut and fill.
        let t = net(0, 0);
        let mut widths = vec![];
        for e in t.edges.iter().filter(|e| e.use_(260.0) > 0.6) {
            let Ok(w) = walk(e, 1.0, &site) else { continue };
            for s in w.iter().step_by(5) {
                let Some(p) = e.along(s) else { continue };
                let only = Net { edges: vec![*e] };
                let run = (-400..400).filter(|k| {
                    let r = *k as f32 * 0.025 * 512.0;
                    let q = site(s.i.wrapping_add_signed((p.across[0] * r) as i32), s.j.wrapping_add_signed((p.across[1] * r) as i32));
                    trails(&q, &only, 0.0).bare > 0.25
                }).count() as f32 * 0.025;
                if s.slope() < 0.08 { widths.push(run); } // one strand there
            }
        }
        widths.sort_by(f32::total_cmp);
        println!("bare width of single trails: p10 {} p50 {} p90 {} (n {})", widths[widths.len() / 10], widths[widths.len() / 2], widths[widths.len() * 9 / 10], widths.len());
        // Damsteegt 2014: deer trails 17 to 83 cm, mean 51 cm.
        assert!((0.35..0.65).contains(&widths[widths.len() / 2]));
    }

    #[test]
    fn ants_match_published_counts() {
        let at = |x: f64, y: f64| Site { elev: 1500.0, ..Site::flat(x, y, [0.02, 0.0], Ground::LakeBeds) };
        let side = 640i32; // m: 41 ha
        let mut p = vec![];
        for c in 0..(side / 8) * (side / 8) {
            let s = at(f64::from(c % (side / 8)) * 8.0 + 4.0, f64::from(c / (side / 8)) * 8.0 + 4.0);
            let (i, j) = s.cell(NEST);
            if let Some((d, r, _)) = nest(&s, SEED, i, j) { p.push((c % 80, c / 80, f64::from(d[0]), f64::from(d[1]), r)); }
        }
        let p: Vec<(f64, f64, f32)> = p.iter().map(|q| (f64::from(q.0) * 8.0 + 4.0 - q.2, f64::from(q.1) * 8.0 + 4.0 - q.3, q.4)).collect();
        let per_ha = p.len() as f64 / 40.96;
        let area = p.iter().map(|q| std::f32::consts::PI * q.2 * q.2).sum::<f32>() / p.len() as f32;
        let near = p.iter().map(|a| p.iter().filter(|b| a != *b).map(|b| (a.0 - b.0).hypot(a.1 - b.1)).fold(1e9, f64::min)).sum::<f64>() / p.len() as f64;
        let (mut bare, mut n) = (0.0, 0);
        for k in 0..640 * 640 { bare += ants(&at(f64::from(k % 640) * 0.5 + 0.13, f64::from(k / 640) * 0.5 + 0.21), SEED, 0.0).bare; n += 1; }
        let (bare, mean) = (bare / n as f32, ants_mean(&at(0.0, 0.0)));
        println!("nests {per_ha:.1}/ha, disc {area:.2} m2, nearest {near:.1} m, bare {bare:.4}, mean function {mean:.4}");
        assert!((25.0..41.0).contains(&per_ha), "{per_ha}"); // 37/ha Arizona, 40/ha Oregon, 10 to 49 Colorado
        assert!((area - 4.8).abs() < 0.4); // Soule and Knapp 1996
        assert!((10.6..13.6).contains(&near)); // Arizona 2025
        assert!((bare / mean - 1.0).abs() < 0.12);
    }

    #[test]
    fn cost() {
        let t0 = std::time::Instant::now();
        let edges: usize = (0..16).map(|c| net(c % 4, c / 4).edges.len()).sum();
        let a = t0.elapsed().as_secs_f64() / 16.0;
        let (t, s) = (net(1, 1), site((C + 1) << 17 | 50_000, (C + 1) << 17 | 70_000));
        let run = |f: &dyn Fn(&Site) -> f32| {
            let t0 = std::time::Instant::now();
            let sum: f32 = (0..100_000).map(|k| f(&s.moved(k % 300 * 90, k / 300 * 90))).sum();
            assert!(sum.is_finite());
            t0.elapsed().as_secs_f64() * 10.0
        };
        println!("net {:.0} us with this test's heights, {} trails each; a place: trails {:.2} us, ants {:.2} us", a * 1e6, edges / 16, run(&|s| trails(s, &t, 0.0).dh), run(&|s| ants(s, SEED, 0.0).dh));
    }

    #[test]
    fn no_stray_pieces() {
        // Every bare spot belongs to a trail that arrives: strands lie within 7 m of the walked line.
        let t = net(1, 1);
        let base = (C + 1) << 17;
        let mut near = vec![false; 256 * 256];
        for e in &t.edges { if let Ok(w) = walk(e, 1.0, &site) { for s in w {
            let (x, y) = ((s.i.wrapping_sub(base) as i32) >> 9, (s.j.wrapping_sub(base) as i32) >> 9);
            for b in -9..=9 { for a in -9..=9 { if a * a + b * b <= 81 && (0..256).contains(&(x + a)) && (0..256).contains(&(y + b)) { near[((y + b) * 256 + x + a) as usize] = true; } } }
        } } }
        let (mut all, mut stray) = (0, 0);
        for k in 0..65536usize {
            let s = site(base + ((k % 256) << 9) as u32 + 256, base + ((k / 256) << 9) as u32 + 256);
            if trails(&s, &t, 1.0).bare > 0.1 { all += 1; stray += usize::from(!near[k]); }
        }
        println!("bare spots {all}, away from any trail {stray}");
        assert!(all > 100 && stray * 100 <= all);
    }

    #[test]
    fn a_wide_view_keeps_the_bare_share() {
        // Averaging over 1 m and 2 m must not make trails or discs vanish or grow.
        let t = net(1, 1);
        let share = |foot: f32| (0..512 * 512u32).map(|k| f64::from(trails(&site(((C + 1) << 17) + (k % 512) * 256 + 60, ((C + 1) << 17) + (k / 512) * 256 + 60), &t, foot).bare)).sum::<f64>() / 262_144.0;
        let (a, b, c) = (share(0.0), share(1.0), share(2.0));
        println!("trail bare share at 0, 1, 2 m: {a:.4} {b:.4} {c:.4}");
        assert!(a > 0.0 && (b / a - 1.0).abs() < 0.25 && (c / a - 1.0).abs() < 0.25);
    }
}
