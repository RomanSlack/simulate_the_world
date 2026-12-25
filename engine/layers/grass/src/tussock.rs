//! Library of whole tussocks (ADR 0175): every species gets [`VARIANTS`] plants made of strips.
//!
//! A leaf or stalk is an elastic strip held at the foot, bent by its own weight and by the crowd
//! of its neighbours ([`bend`]). Heads and awns are strips of their own. The strips of a plant are
//! ranked at random per kind, so a prefix of them is a fair sample: level `l` of detail draws a
//! prefix, each strip wider by the share left out. Per level and view sector the strips are listed
//! far to near, because they are blended by coverage.

use crate::species::{SPECIES, species_index};
use rayon::prelude::*;

pub const VARIANTS: usize = 5;
pub const LEVELS: usize = 5;
pub const SECTORS: usize = 8;
/// Strips and segments drawn per plant at each level (segments: shader TUFT_SEGS, BUCKET_SEGS).
pub const STRIPS: [usize; LEVELS] = [448, 160, 96, 48, 16];
pub const SEGS: [u16; LEVELS] = [5, 3, 2, 2, 2];
const HEAD: usize = 16;
/// Strands of a head seen from afar, and how many of them a level draws (shader TUFT_HEADS).
const HEAD_STRIPS: usize = 3;
const HEADS: [usize; LEVELS] = [3, 3, 3, 2, 1];
/// Points along a strip.
const NODES: usize = 6;
/// `float4`s per strip: the nodes, then (side, kind), then (random, plant part, length, cover).
const WORDS: usize = NODES + 2;

/// What a strip is (shader `TUFT_*`).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Leaf = 0,
    Thatch = 1,
    Culm = 2,
    /// Spikelets and awns, drawn near.
    Floret = 3,
    /// Strands that stand for the whole head, drawn far.
    Head = 4,
}

#[derive(Clone, Copy, PartialEq)]
enum Head {
    /// Wheatgrass: spikelets in two ranks, hardly overlapping.
    Spike,
    /// Ricegrass, sacaton: hair branches with a grain at the end.
    Open,
    /// Needle-and-thread: papery glumes and awns 10 to 16 cm long, spreading.
    Needle,
    /// Bluegrass: short branches held close.
    Narrow,
    /// Brome: nodding to one side, awned spikelets on threads.
    Nodding,
}

/// How a species is built. Ricegrass, needle-and-thread and fescue follow the measured tables of the
/// species lanes (docs/research/species/); the rest are estimates from the USDA Plant Guides.
/// `sag` is weight against stiffness, 12 rho g L^3 / (E t^2) at the mean leaf length
/// (a strip buckles under its own weight at 7.8).
struct Habit {
    code: &'static str,
    leaves: usize,
    width_m: f32,
    sag: [f32; 2],
    /// Angle from vertical at the foot (rad): middle of the tuft, edge.
    open: [f32; 2],
    thatch: usize,
    culms: usize,
    culm_w: f32,
    culm_sag: f32,
    head: Head,
    /// Share of the stalk that is the head.
    head_part: f32,
}

const HABITS: [Habit; 11] = [
    Habit { code: "PSSP6", leaves: 150, width_m: 0.0024, sag: [3.0, 16.0], open: [0.06, 0.62], thatch: 52, culms: 13, culm_w: 0.0014, culm_sag: 1.6, head: Head::Spike, head_part: 0.17 },
    Habit { code: "POSE", leaves: 44, width_m: 0.0011, sag: [1.5, 9.0], open: [0.15, 1.0], thatch: 18, culms: 8, culm_w: 0.0008, culm_sag: 1.4, head: Head::Narrow, head_part: 0.20 },
    Habit { code: "ACHY", leaves: 84, width_m: 0.0008, sag: [1.5, 9.0], open: [0.05, 0.55], thatch: 24, culms: 10, culm_w: 0.0010, culm_sag: 1.6, head: Head::Open, head_part: 0.36 },
    Habit { code: "HECO26", leaves: 66, width_m: 0.0011, sag: [4.0, 22.0], open: [0.05, 0.55], thatch: 26, culms: 10, culm_w: 0.0010, culm_sag: 2.4, head: Head::Needle, head_part: 0.32 },
    Habit { code: "LECI4", leaves: 90, width_m: 0.0075, sag: [2.0, 14.0], open: [0.04, 0.40], thatch: 34, culms: 16, culm_w: 0.0028, culm_sag: 1.0, head: Head::Spike, head_part: 0.12 },
    Habit { code: "DISP", leaves: 86, width_m: 0.0022, sag: [0.5, 2.5], open: [0.20, 0.80], thatch: 20, culms: 4, culm_w: 0.0011, culm_sag: 0.6, head: Head::Narrow, head_part: 0.22 },
    Habit { code: "SPAI", leaves: 90, width_m: 0.0022, sag: [3.0, 16.0], open: [0.05, 0.60], thatch: 34, culms: 10, culm_w: 0.0013, culm_sag: 1.6, head: Head::Open, head_part: 0.36 },
    Habit { code: "CAGE2", leaves: 64, width_m: 0.0023, sag: [5.0, 26.0], open: [0.08, 0.65], thatch: 16, culms: 9, culm_w: 0.0010, culm_sag: 2.0, head: Head::Narrow, head_part: 0.08 },
    Habit { code: "BRMA4", leaves: 44, width_m: 0.0068, sag: [5.0, 24.0], open: [0.05, 0.50], thatch: 10, culms: 5, culm_w: 0.0016, culm_sag: 2.4, head: Head::Nodding, head_part: 0.22 },
    Habit { code: "VUOC", leaves: 30, width_m: 0.0009, sag: [1.0, 8.0], open: [0.0, 0.35], thatch: 6, culms: 14, culm_w: 0.0006, culm_sag: 1.2, head: Head::Narrow, head_part: 0.27 },
    Habit { code: "PASM", leaves: 60, width_m: 0.0030, sag: [0.8, 5.0], open: [0.05, 0.45], thatch: 22, culms: 3, culm_w: 0.0014, culm_sag: 1.0, head: Head::Spike, head_part: 0.15 },
];

struct Strip {
    /// xyz and full width (m).
    nodes: [[f32; 4]; NODES],
    side: [f32; 3],
    kind: Kind,
    rnd: f32,
    /// Random number shared by a stalk and its head.
    part: f32,
    len: f32,
    /// Share of the width that is plant.
    cover: f32,
}

pub struct Library {
    pub strips: Vec<[f32; 4]>,
    /// [`HEAD`] words: per species its size (summed leaf width against bluebunch wheatgrass: how far
    /// it keeps its detail), and last the species drawn as dry-patch annual and as sod.
    /// Then per species, variant and level: (first entry, entries, leaf widening, stalk widening);
    /// then the lists, one per sector: strip | 1 << 30 kept at the next level | 1 << 31 new here.
    pub lists: Vec<u32>,
}

struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / 16_777_216.0
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
}

/// Steps along a strip when solving for its shape.
const STEPS: usize = 30;

/// Shape of an elastic strip of length `len` clamped at angle `lean` from vertical: (out, up) at
/// `STEPS + 1` points. The moment at s is the load above it times its lever, so the curvature is
/// `sag * integral_s^1 (above(u) sin(angle) + push(u) cos(angle)) du`, zero at the tip; solved by
/// damped iteration. `push`: sideways load of the neighbours, in units of the strip's weight.
fn bend(len: f32, lean: f32, sag: f32, push: &[f32; STEPS + 1]) -> [[f32; 2]; STEPS + 1] {
    let ds = 1.0 / STEPS as f32;
    let mut angle = [lean; STEPS + 1];
    let mut side = [0f32; STEPS + 2];
    for i in (0..=STEPS).rev() {
        side[i] = side[i + 1] + push[i] * ds;
    }
    for _ in 0..80 {
        let mut curve = [0f32; STEPS + 2];
        for i in (0..=STEPS).rev() {
            // weight above, tapering leaf: (1 - s)^1.2 is close to its integral
            let above = (1.0 - i as f32 * ds).powf(1.2);
            curve[i] = curve[i + 1] + sag * (above * angle[i].sin() + side[i] * angle[i].cos()) * ds;
        }
        let mut a = lean;
        for i in 0..=STEPS {
            angle[i] += 0.35 * (a.clamp(-2.7, 2.7) - angle[i]);
            a += curve[i] * ds;
        }
    }
    let mut p = [[0f32; 2]; STEPS + 1];
    for i in 1..=STEPS {
        let a = 0.5 * (angle[i] + angle[i - 1]);
        p[i] = [p[i - 1][0] + a.sin() * len * ds, p[i - 1][1] + a.cos() * len * ds];
    }
    p
}

const RINGS: usize = 24;
const RING_M: f32 = 0.03;
/// Leaf length per ring and height band: what a neighbour leans on.
type Crowd = [[f32; RINGS]; RINGS];

fn crowd_push(crowd: &Crowd, r: f32, z: f32) -> f32 {
    let (i, k) = ((r / RING_M) as usize, (z.max(0.0) / RING_M) as usize);
    if i + 1 >= RINGS || k >= RINGS {
        return 0.0;
    }
    let mean = 0.5 * (crowd[k][i] + crowd[k][i + 1]) + 1e-3;
    ((crowd[k][i] - crowd[k][i + 1]) / mean).clamp(-0.3, 1.0) * 0.45
}

fn grow(h: &Habit, seed: u64) -> Vec<Strip> {
    let s = SPECIES.iter().find(|s| s.code == h.code).expect("species of a habit");
    let mut rng = Rng(seed);
    let mut out = Vec::new();
    struct Stem { foot: [f32; 2], az: f32, lean: f32, sag: f32, len: f32, curl: f32, thatch: bool }
    let stems: Vec<Stem> = (0..h.leaves + h.thatch)
        .map(|i| {
            let thatch = i >= h.leaves;
            let r = rng.f().sqrt();
            let az = rng.range(0.0, std::f32::consts::TAU);
            // Tillers come in small sheaves: leaves share a few feet.
            let foot = [r * az.cos() * s.base_r_m, r * az.sin() * s.base_r_m];
            let lean = h.open[0] + (h.open[1] - h.open[0]) * (0.25 * rng.f() + 0.75 * r) * rng.range(0.6, 1.15);
            let len = s.leaf_m * rng.range(0.42, 1.22);
            let sag = (h.sag[0] + (h.sag[1] - h.sag[0]) * rng.f().powi(2)) * (len / s.leaf_m).powi(3);
            Stem {
                foot,
                az: az + rng.range(-0.9, 0.9),
                lean: if thatch { rng.range(0.9, 1.5) } else { lean },
                sag: if thatch { 3.0 * sag + 4.0 } else { sag },
                len: if thatch { len * 0.9 } else { len },
                curl: rng.range(-1.0, 1.0),
                thatch,
            }
        })
        .collect();
    let mut crowd: Crowd = [[0.0; RINGS]; RINGS];
    for pass in 0..3 {
        let mut next: Crowd = [[0.0; RINGS]; RINGS];
        for st in &stems {
            let r0 = st.foot[0].hypot(st.foot[1]);
            let mut push = [0f32; STEPS + 1];
            let mut shape = bend(st.len, st.lean, st.sag, &push);
            if pass > 0 && !st.thatch {
                for (p, q) in push.iter_mut().zip(&shape) {
                    *p = crowd_push(&crowd, r0 + q[0], q[1]);
                }
                shape = bend(st.len, st.lean, st.sag.max(2.0), &push);
            }
            for q in &shape {
                let (i, k) = (((r0 + q[0]).abs() / RING_M) as usize, (q[1].max(0.0) / RING_M) as usize);
                if i < RINGS && k < RINGS {
                    next[k][i] += st.len / ((i as f32 + 0.5) * STEPS as f32);
                }
            }
            if pass == 2 {
                let rnd = rng.f();
                let (ca, sa) = (st.az.cos(), st.az.sin());
                let width = h.width_m * rng.range(0.65, 1.35);
                let rest = rng.range(0.002, 0.02);
                let nodes = std::array::from_fn(|n| {
                    let u = n as f32 / (NODES - 1) as f32;
                    let q = shape[n * STEPS / (NODES - 1)];
                    let across = st.curl * 0.16 * st.len * u * u; // leaves twist out of their plane
                    let taper = if n + 1 == NODES { 0.12 } else { (1.0 - u.powi(3)) * (0.75 + 0.5 * u).min(1.0) };
                    // what reaches the ground lies on it
                    let z = if n == 0 { -0.012 } else { q[1].max(rest * (0.4 + u)) };
                    [st.foot[0] + ca * q[0] - sa * across, st.foot[1] + sa * q[0] + ca * across, z, width * taper]
                });
                let tilt = rng.range(-0.9, 0.9);
                let side = [-sa * tilt.cos(), ca * tilt.cos(), tilt.sin()];
                out.push(Strip { nodes, side, kind: if st.thatch { Kind::Thatch } else { Kind::Leaf }, rnd, part: 0.0, len: st.len, cover: 1.0 });
            }
        }
        crowd = next;
    }
    for _ in 0..h.culms {
        let part = rng.f();
        let az = rng.range(0.0, std::f32::consts::TAU);
        let r = rng.f().sqrt();
        let len = s.culm_m * rng.range(0.62, 1.15);
        let lean = 0.02 + 0.34 * r * rng.f();
        let sag = h.culm_sag * rng.range(0.6, 1.4) * (len / s.culm_m).powi(3);
        let mut push = [0f32; STEPS + 1];
        push[STEPS - 1] = if h.head == Head::Nodding { 5.0 } else { 1.0 }; // the head hangs to one side
        let q = bend(len, lean, sag, &push);
        let (ca, sa) = (az.cos(), az.sin());
        let foot = [r * ca * s.base_r_m * 0.8, r * sa * s.base_r_m * 0.8];
        let at = |u: f32| -> [f32; 3] {
            let x = (u.clamp(0.0, 1.0) * STEPS as f32).min(STEPS as f32 - 1e-3);
            let (i, f) = (x as usize, x.fract());
            let (o, z) = (q[i][0] + (q[i + 1][0] - q[i][0]) * f, q[i][1] + (q[i + 1][1] - q[i][1]) * f);
            [foot[0] + ca * o, foot[1] + sa * o, z.max(0.01)]
        };
        let first = out.len();
        let mut add = |kind, rnd, pts: [[f32; 3]; NODES], w: [f32; NODES], side: [f32; 3], len: f32, cover: f32| {
            out.push(Strip { nodes: std::array::from_fn(|n| [pts[n][0], pts[n][1], pts[n][2], w[n]]), side, kind, rnd, part, len, cover });
        };
        let w = h.culm_w * rng.range(0.8, 1.2);
        let rnd = rng.f();
        add(Kind::Culm, rnd, std::array::from_fn(|n| at([0.0, 0.22, 0.46, 0.68, 0.86, 1.0][n])), std::array::from_fn(|n| w * (1.0 - 0.11 * n as f32)), [-sa, ca, 0.0], len, 1.0);
        let h0 = 1.0 - h.head_part;
        // whole head: (width, cover) of its outline
        let (hw, hc) = match h.head {
            Head::Spike => (w * 2.6, 0.75),
            Head::Open => (0.075, 0.085),
            Head::Needle => (0.11, 0.045),
            Head::Narrow => (0.007, 0.42),
            Head::Nodding => (0.034, 0.19),
        };
        for j in 0..HEAD_STRIPS {
            // strands spread through the head, together as wide as the plant matter in it
            let a = std::f32::consts::TAU * (j as f32 / HEAD_STRIPS as f32 + part);
            let out = 0.42 * hw;
            let pts = std::array::from_fn(|n| {
                let t = n as f32 / 5.0;
                let p = at(h0 + h.head_part * (0.15 * j as f32 + (1.0 - 0.15 * j as f32) * t));
                [p[0] + a.cos() * out * t, p[1] + a.sin() * out * t, p[2]]
            });
            let wide = hw * hc / HEAD_STRIPS as f32;
            add(Kind::Head, rnd, pts, [0.6, 1.0, 1.2, 1.1, 0.8, 0.3].map(|k| k * wide), [-sa, ca, 0.0], len * h.head_part, 1.0);
        }
        // near: florets, awns and hairs, each from a point on the axis along its own direction
        let n = match h.head { Head::Spike => 11, Head::Open => 13, Head::Needle => 12, Head::Narrow => 9, Head::Nodding => 7 };
        for i in 0..n {
            let u = h0 + h.head_part * (i as f32 + 0.3 + 0.4 * rng.f()) / n as f32;
            let (p, q) = (at(u - 0.01), at(u + 0.01));
            let d = std::array::from_fn::<f32, 3, _>(|c| q[c] - p[c]);
            let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6);
            let axis = d.map(|x| x / l);
            let turn = i as f32 * if h.head == Head::Spike { std::f32::consts::PI } else { 2.4 } + 6.28 * part + rng.range(-0.4, 0.4);
            let spread = [turn.cos(), turn.sin(), 0.0];
            let from = at(u);
            // (length, width, angle from the axis, droop) of the strip
            let mut twig = |rng: &mut Rng, from: [f32; 3], len: f32, wide: f32, open: f32, droop: f32, lens: bool| -> [f32; 3] {
                let dir: [f32; 3] = std::array::from_fn(|c| axis[c] * open.cos() + spread[c] * open.sin());
                let pts = std::array::from_fn(|n| {
                    let t = n as f32 / 5.0;
                    [from[0] + dir[0] * len * t, from[1] + dir[1] * len * t, from[2] + dir[2] * len * t - droop * len * t * t]
                });
                let width = std::array::from_fn(|n| wide * if lens { [0.35, 0.9, 1.0, 0.8, 0.5, 0.15][n] } else { 1.0 - 0.12 * n as f32 });
                add(Kind::Floret, rng.f(), pts, width, [-spread[1], spread[0], 0.0], len, 1.0);
                pts[5]
            };
            let small = 1.0 - 0.45 * i as f32 / n as f32;
            match h.head {
                Head::Spike => {
                    let big = (h.culm_w / 0.0014).min(1.6);
                    twig(&mut rng, from, 0.017 * small * big, 0.0021 * big, 0.17, 0.0, true);
                }
                Head::Open => {
                    let tip = twig(&mut rng, from, 0.060 * small * rng_len(part, i), 0.00030, 0.85, 0.12, false);
                    twig(&mut rng, tip, 0.0055, 0.0022, 0.6, 0.0, true);
                }
                Head::Needle => {
                    let tip = twig(&mut rng, from, 0.024, 0.0016, 0.35, 0.0, true);
                    twig(&mut rng, tip, 0.13 * rng_len(part, i).min(1.25), 0.00035, 0.75, 0.45, false);
                }
                Head::Narrow => {
                    twig(&mut rng, from, 0.011 * small, 0.0022, 0.42, 0.0, true);
                }
                Head::Nodding => {
                    let tip = twig(&mut rng, from, 0.022 * small, 0.00025, 0.7, 0.75, false);
                    let end = twig(&mut rng, tip, 0.021, 0.0027, 0.95, 0.85, true);
                    twig(&mut rng, end, 0.013, 0.00025, 0.75, 0.9, false);
                }
            }
        }
        debug_assert!(out.len() > first);
    }
    out
}

/// A length factor fixed per branch.
fn rng_len(part: f32, i: usize) -> f32 {
    0.6 + 0.8 * (part * 97.0 + i as f32 * 0.618).fract()
}

fn habit(code: &str) -> &'static Habit {
    HABITS.iter().find(|h| h.code == code).expect("habit of a species")
}

pub fn library() -> Library {
    let plants: Vec<Vec<Strip>> = (0..SPECIES.len() * VARIANTS)
        .into_par_iter()
        .map(|n| grow(habit(SPECIES[n / VARIANTS].code), (n / VARIANTS * 64 + n % VARIANTS) as u64 ^ 0x7455_5353_0c4b))
        .collect();
    let mut strips = Vec::new();
    let n_heads = SPECIES.len() * VARIANTS * LEVELS;
    let mut heads = vec![[0u32; 4]; n_heads];
    let mut lists: Vec<u32> = Vec::new();
    let mut all = vec![0u32; HEAD];
    assert!(SPECIES.len() <= HEAD - 2);
    all[HEAD - 2] = species_index("VUOC") as u32;
    all[HEAD - 1] = species_index("PASM") as u32;
    for (sp, s) in SPECIES.iter().enumerate() {
        let h = habit(s.code);
        all[sp] = (h.leaves as f32 * h.width_m / 0.36).sqrt().to_bits();
        for v in 0..VARIANTS {
            let plant = &plants[sp * VARIANTS + v];
            let first = (strips.len() / WORDS) as u32;
            let of = |k: Kind| plant.iter().enumerate().filter(move |(_, s)| s.kind == k).map(|(i, _)| i);
            let (leaf, dead): (Vec<_>, Vec<_>) = (of(Kind::Leaf).collect(), of(Kind::Thatch).collect());
            let (culm, head): (Vec<_>, Vec<_>) = (of(Kind::Culm).collect(), of(Kind::Head).collect());
            // strips of a level: (leaves, thatch, stalks); a stalk brings its head
            let kept = |l: usize| -> [usize; 3] {
                let share = [1.0, 1.0, 0.7, 0.45, 0.25][l];
                let c = ((h.culms as f32 * share).ceil() as usize).min(STRIPS[l] / (3 * (1 + HEADS[l]))).max(1);
                let room = STRIPS[l] - (1 + HEADS[l]) * c;
                let all = h.leaves + h.thatch;
                let n = if l == 0 { all } else { all.min(room) };
                let t = (n as f32 * h.thatch as f32 / all as f32).round() as usize;
                [n - t, t, c]
            };
            for l in 0..LEVELS {
                let k = kept(l);
                let next = if l + 1 < LEVELS { kept(l + 1) } else { k };
                let mut list: Vec<(usize, u32)> = Vec::new();
                for (ids, n, m) in [(&leaf, k[0], next[0]), (&dead, k[1], next[1]), (&culm, k[2], next[2])] {
                    list.extend(ids[..n].iter().enumerate().map(|(i, &id)| (id, u32::from(i < m) << 30)));
                }
                let below = HEADS[(l + 1).min(LEVELS - 1)];
                list.extend(head[..HEAD_STRIPS * k[2]].iter().enumerate().filter(|(i, _)| i % HEAD_STRIPS < HEADS[l]).map(|(i, &id)| {
                    let stays = i / HEAD_STRIPS < next[2] && i % HEAD_STRIPS < below;
                    (id, u32::from(stays) << 30 | u32::from(l == 0) << 31)
                }));
                if l == 0 {
                    list.extend(of(Kind::Floret).map(|id| (id, 0)));
                }
                assert!(list.len() <= STRIPS[l], "{} level {l}: {} strips", h.code, list.len());
                let base = (HEAD + 4 * n_heads + lists.len()) as u32;
                heads[(sp * VARIANTS + v) * LEVELS + l] =
                    [base, list.len() as u32, (h.leaves as f32 / k[0] as f32).to_bits(), (h.culms as f32 / k[2] as f32).to_bits()];
                for sector in 0..SECTORS {
                    let a = sector as f32 * std::f32::consts::TAU / SECTORS as f32;
                    let near = |id: usize| {
                        let p = &plant[id].nodes[3];
                        p[0] * a.cos() + p[1] * a.sin() + 0.4 * p[2]
                    };
                    list.sort_by(|x, y| near(x.0).total_cmp(&near(y.0)).then(x.0.cmp(&y.0)));
                    lists.extend(list.iter().map(|(id, flags)| (first + *id as u32) | flags));
                }
            }
            for s in plant {
                strips.extend_from_slice(&s.nodes);
                strips.push([s.side[0], s.side[1], s.side[2], s.kind as u32 as f32]);
                strips.push([s.rnd, s.part, s.len, s.cover]);
            }
        }
    }
    all.extend(heads.into_iter().flatten());
    all.extend(lists);
    Library { strips, lists: all }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A light strip stays straight; a heavy one hangs; the length is kept.
    #[test]
    fn strips_bend_by_weight() {
        let none = [0f32; STEPS + 1];
        let tip = |sag| bend(0.4, 0.3, sag, &none)[STEPS];
        let (stiff, soft) = (tip(0.01), tip(15.0));
        assert!((stiff[0] - 0.4 * 0.3f32.sin()).abs() < 1e-3);
        assert!(soft[1] < 0.75 * stiff[1] && soft[0] > stiff[0], "{stiff:?} {soft:?}");
        let p = bend(0.4, 0.3, 25.0, &none);
        let len: f32 = p.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
        assert!((len - 0.4).abs() < 1e-3);
    }

    /// Every level covers the same leaf area, and every list names strips of its own plant once.
    #[test]
    fn levels_keep_leaf_area() {
        let lib = library();
        let n = lib.strips.len() / WORDS;
        assert!(lib.strips.iter().flatten().all(|x| x.is_finite()));
        for (sp, s) in SPECIES.iter().enumerate() {
            let mut area = [0f32; LEVELS];
            for v in 0..VARIANTS {
                for (l, area) in area.iter_mut().enumerate() {
                    let h = &lib.lists[HEAD + 4 * ((sp * VARIANTS + v) * LEVELS + l)..][..4];
                    let list = &lib.lists[h[0] as usize..][..h[1] as usize];
                    let mut ids: Vec<_> = list.iter().map(|e| e & 0xfffff).collect();
                    ids.sort_unstable();
                    ids.dedup();
                    assert!(ids.len() == list.len() && *ids.last().unwrap() < n as u32);
                    for &id in &ids {
                        let s = &lib.strips[id as usize * WORDS..][..WORDS];
                        if s[6][3] < 1.5 {
                            *area += s[7][2] * s[2][3] * f32::from_bits(h[2]) / VARIANTS as f32;
                        }
                    }
                }
            }
            let old = s.leaves as f32 * s.leaf_m * 0.8 * s.width_m * 0.95;
            eprintln!("{}: leaf area per plant by level {:?} cm2, blades of grass-0002 {:.0}", s.code, area.map(|a| (a * 1e4).round()), old * 1e4);
            assert!(area.iter().all(|a| (a / area[0] - 1.0).abs() < 0.2), "{}: {area:?}", s.code);
        }
        eprintln!("{} strips, {} KB", n, (lib.strips.len() * 16 + lib.lists.len() * 4) / 1024);
    }
}
