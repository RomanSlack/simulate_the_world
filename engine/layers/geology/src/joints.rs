//! The joint network of layered rock (scout-fracture, 2026-12-24): the CPU twin of
//! `shaders/joints.slang`. Rock is cut by three sets of planes, hierarchically: each block of
//! one level is split by hashed planes along its own three axes into the blocks of the next,
//! so a younger joint always ends on an older one (T junctions) and blocks tile space exactly.
//! One evaluation walks from the 64 m block down to the 10 cm block that holds the point and
//! returns height, gradient, crevice darkness and block identity of the same planes.
//!
//! Attitude and spacing are measured (tools/joint_survey.py): beds dip 52.7 deg toward 340.1
//! in the 1 m lidar, which the geologic map confirms; clefts run down the slabs.

use glam::{DVec3, Vec3};
use stw_procgen_core::noise::pcg3d;

/// Block sizes are integers in units of 2^-12 m, so every split is bit-identical everywhere.
const UNIT: f32 = 1.0 / 4096.0;
/// Widest over narrowest opening of a joint set's power law (exponent 0.8, sandstones).
const W_RATIO: f32 = 64.0;
/// (1 / W_RATIO)^0.8
const W_EPS: f32 = 0.035_897;
/// What a quiet slab (two blocks in five) keeps of its activity.
const QUIET: f32 = 1.0;
/// Mean share of activity a block passes on.
pub const ACT_MEAN: f32 = 0.6 + 0.4 * QUIET;
const ACT_MIN: f32 = 0.6 * QUIET;
/// Steps are highest across the joints that run down the slab.
const STEP: [f32; 3] = [1.0, 0.55, 0.8];
pub const LEVELS: usize = 6;
/// Chance (of 256) that a set leaves a block of the level above whole; 28 more for every quiet
/// slab around it, so broken rock gathers in zones.
const KEEP: [u32; LEVELS] = [0, 56, 80, 76, 84, 90];

/// One level: nominal joint spacing per set (m), widest opening per set (m), height jump
/// between neighbour blocks (m), random facet tilt, turn of the facet to the nearest joint
/// plane, tone range.
#[derive(Clone, Copy, Debug)]
pub struct Level {
    pub s: [f32; 3],
    pub w: [f32; 3],
    pub jump: f32,
    pub tilt: f32,
    pub snap: f32,
    pub tone: f32,
    /// How far its joints stray with the 8 m and the 2 m noise, in spacings.
    pub stray: [f32; 2],
}

pub const TABLE: [Level; LEVELS] = [
    Level { s: [64.0, 128.0, 32.0], w: [4.0, 2.0, 0.8], jump: 1.2, tilt: 0.0, snap: 0.0, tone: 0.10, stray: [0.0, 0.0] },
    Level { s: [20.0, 40.0, 8.0], w: [2.4, 1.2, 0.5], jump: 1.5, tilt: 0.05, snap: 0.25, tone: 0.14, stray: [0.05, 0.0] },
    Level { s: [6.0, 9.0, 2.5], w: [0.90, 0.576, 0.252], jump: 3.0, tilt: 0.20, snap: 0.35, tone: 0.20, stray: [0.07, 0.02] },
    Level { s: [1.6, 2.4, 0.7], w: [0.108, 0.081, 0.045], jump: 0.6, tilt: 0.20, snap: 0.45, tone: 0.20, stray: [0.0, 0.05] },
    Level { s: [0.42, 0.6, 0.2], w: [0.014, 0.010, 0.006], jump: 0.012, tilt: 0.14, snap: 0.40, tone: 0.18, stray: [0.0, 0.0] },
    Level { s: [0.11, 0.15, 0.06], w: [0.0035, 0.0025, 0.0015], jump: 0.003, tilt: 0.16, snap: 0.30, tone: 0.14, stray: [0.0, 0.0] },
];

/// Area share of open joints per level and set, at
/// activity 1 and full weathering: measured by the test `far_means_are_measured`.
pub const GAP_MEAN: [[f32; 3]; LEVELS] = [
    [0.003789, 0.000947, 0.001516],
    [0.003654, 0.000892, 0.001873],
    [0.003106, 0.001194, 0.002038],
    [0.000995, 0.000433, 0.000927],
    [0.000302, 0.000129, 0.000283],
    [0.000171, 0.000072, 0.000153],
];
/// Joints per metre in each set, weighted by activity, measured likewise.
pub const RATE: [[f32; 3]; LEVELS] = [
    [0.015625, 0.0078125, 0.03125],
    [0.02519, 0.01222, 0.06062],
    [0.05747, 0.03396, 0.13380],
    [0.15119, 0.08751, 0.34153],
    [0.35831, 0.21008, 0.78349],
    [0.80554, 0.47448, 1.69104],
];
/// Occlusion beside a joint, per unit of its open share (the integral of `draw`'s falloff).
const AO_PER_GAP: f32 = 0.72;
/// Weathered groove along a joint, open or shut, per metre of spacing.
const GROOVE: [f32; 3] = [0.020, 0.009, 0.009];
/// Occlusion of the grooves too small to see, per unit of groove, joints per metre and nominal spacing:
/// set so that `means_hold_at_every_footprint`.
const GROOVE_FAR: f32 = 1.4;

/// What the caller knows of the point.
#[derive(Clone, Copy, Debug)]
pub struct JointIn {
    /// The point in the joint frame (rows of `frame`), 2^-8 m units and their fraction.
    pub p: [i32; 3],
    pub sub: Vec3,
    /// Unit normals of the three sets in the caller's axes: dip joints, strike joints, beds.
    pub frame: [Vec3; 3],
    /// Unit surface normal and fall line (zero where level), caller's axes.
    pub n: Vec3,
    pub fall: Vec3,
    /// Unit direction to the sun.
    pub sun: Vec3,
    /// Pixel footprint (m), its short axis.
    pub fp: f32,
    /// Along the surface, away from the eye: seen at a slant the footprint reaches
    /// sqrt(1 + dot(d, skew)^2) times further along `d`.
    pub skew: Vec3,
    /// 32 m and 2 m gradient noise: value, gradient per metre. They bend the planes.
    pub bend: (f32, Vec3),
    pub wiggle: (f32, Vec3),
    /// 8 m gradient noise, likewise: joints wander, and the great ones pinch and swell.
    pub pinch: (f32, Vec3),
    pub seed: u32,
    /// How many levels to walk: 3 stops at the 6 m blocks and leaves the rest to the caller.
    pub levels: usize,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct JointOut {
    /// Height over the macro surface (m) and its gradient (m per m, caller's axes, 3D: drop
    /// the part along `n` before use).
    pub height: f32,
    pub grad: Vec3,
    /// Share of the footprint that is open joint, and occlusion beside joints, both in [0, 1].
    pub gap: f32,
    pub ao: f32,
    /// Share of the footprint the steps between blocks leave in the sun.
    pub sun: f32,
    /// Zero-mean tones of the blocks, each in about [-1, 1]: brightness, stain.
    pub tone: f32,
    pub stain: f32,
    /// How broken the rock is here, 1 on average in unresolved rock's own units.
    pub act: f32,
    /// Slope variance of the facets too small for this footprint.
    pub sigma2: f32,
    /// Hash of the block at each level, the same wherever it is seen from; 0 where the block is
    /// too small for the footprint.
    pub id: [u32; LEVELS],
    /// Distance to the nearest joint this level cut (m).
    pub near: [f32; LEVELS],
    /// The block at each level: its size, and the point from its middle along the three sets (m).
    pub size: [Vec3; LEVELS],
    pub at: [Vec3; LEVELS],
}

struct State {
    f: [f32; 3],
    d: [u32; 3],
    g: [Vec3; 3],
    key: u32,
    act: f32,
    w: f32,
    /// Fades what the blocks inside add to the height to nothing at the joints around them.
    e: f32,
    /// How many of the blocks around this one are quiet slabs.
    calm: u32,
    o: JointOut,
    clear: f32,
    ao: f32,
    /// How far the facets so far have turned to the joint planes.
    turned: f32,
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Offset of a joint from its even spacing, in 1/256 of the spacing: at most 0.3.
pub(crate) fn jitter(word: u32) -> i32 {
    (((word >> 24) * 154) >> 8) as i32 - 76
}

/// Opening (share of the widest) of a joint: truncated power law, exponent 0.8. The joint
/// pinches where the noise is low; wide ones stay open longer.
pub fn opening(word: u32, pinch: f32) -> f32 {
    let u = ((word >> 12) & 0xfff) as f32 / 4096.0;
    let x = 1.0 - u * (1.0 - W_EPS);
    let p = smooth(-0.35, 0.35, pinch + 0.5 * (u - 0.5));
    (0.2 + 0.8 * p) / (W_RATIO * x * x.sqrt().sqrt())
}

/// A joint nearly parallel to the surface is a loose sheet, not a line: it fades from `c`, the
/// cosine between them.
fn cut(c: f32) -> f32 {
    smooth(0.10, 0.40, (1.0 - c * c).max(0.0).sqrt())
}

/// Into how many blocks set `a` cuts one that is `di` (2^-12 m) long.
pub(crate) fn parts(l: usize, a: usize, di: u32, rnd: u32, calm: u32) -> u32 {
    let s = (TABLE[l].s[a] * 4096.0) as u32;
    if (rnd >> 16) & 255 < KEEP[l] + 28 * calm.min(3) { 1 } else { ((di + (((rnd & 255) * (s >> 4)) >> 4)) / s).clamp(1, 4) }
}

/// Place (2^-12 m) of joint `k` of a block `di` long cut in `m`.
pub(crate) fn joint_at(di: u32, m: u32, k: u32, word: u32) -> u32 {
    (di * (256 * k as i32 + jitter(word)) as u32) / (256 * m)
}

/// How far the joints of a block lean over its width, in spacings: up to about 15 deg.
pub(crate) fn lean(rnd: u32) -> f32 {
    (((rnd >> 8) & 255) as f32 / 255.0 - 0.5) * 0.6
}

/// Two blocks in five are quiet slabs.
pub(crate) fn quiet(h: [u32; 3]) -> bool {
    (h[2] >> 24) < 102
}

/// Signed height jump across a joint, in [-1, 1).
fn jump(word: u32) -> f32 {
    (word & 0xfff) as f32 / 2048.0 - 1.0
}

/// A step drawn by shading alone has no parallax: where its block is hundreds of pixels wide it
/// would read as black paint, and the cliffs' geometry takes over. A tenth of it stays.
fn far(fp: f32, sp: f32) -> f32 {
    0.1 + 0.9 * smooth(0.004, 0.025, fp / sp)
}

/// What the split along one axis found: the distance x to the nearest joint (signed, along
/// the axis), that joint's word, the block's mean open share, and its offset.
struct Near {
    x: f32,
    word: u32,
    sp: f32,
    mean: Option<f32>,
    /// Joints in the block per spacing.
    joints: f32,
    /// Steps facing away from the sun, per metre.
    rise: f32,
    /// Height offset below the joint, before the level's amplitude.
    below: f32,
    joint: bool,
}

fn width(l: usize, a: usize, word: u32, i: &JointIn, act: f32, wet: f32) -> f32 {
    let pinch = if l < 2 { i.pinch.0 } else { i.wiggle.0 };
    TABLE[l].w[a] * opening(word, pinch) * act * wet
}

/// Draws one axis' nearest joint into the state: gap, occlusion, height and gradient.
fn draw(st: &mut State, l: usize, a: usize, r: Near, wet: f32, i: &JointIn) {
    let lv = &TABLE[l];
    let g = st.g[a];
    if r.joint {
        st.o.near[l] = st.o.near[l].min(r.x.abs() / g.length().max(0.1));
    }
    let gt = g - i.n * g.dot(i.n);
    let along = (gt / gt.length().max(0.1)).dot(i.skew);
    let seen = i.fp * (1.0 + along * along).sqrt();
    let fp = seen * gt.length().clamp(0.1, 1.5);
    let wa = smooth(1.25, 2.75, r.sp / fp);
    let k = st.act * wet;
    let far_gap = GAP_MEAN[l][a] * k;
    let mean_gap = r.mean.unwrap_or(far_gap);
    let (mut cov, mut occ, mut sh) = (0.0, 0.0, 0.0);
    // shadow of the step on its lower side: height times run over sun height, along the surface
    let gl = gt.length().max(0.1);
    let sn = i.sun.dot(i.n).max(0.2);
    let run = gt.dot(i.sun) / gl;
    let cut = cut(i.frame[a].dot(i.n));
    let shown = far(i.fp, lv.s[a]);
    let step = lv.jump * shown * STEP[a];
    let full = lv.jump * STEP[a] * cut * st.act * run.abs() / sn;
    let cast = full * shown;
    let groove = GROOVE[a] * st.act * cut;
    let w = if r.joint { width(l, a, r.word, i, st.act, wet) } else { 0.0 };
    let d = r.x.abs();
    if r.joint {
        cov = (((d + 0.5 * fp).min(0.5 * w) - (d - 0.5 * fp).max(-0.5 * w)) / fp).clamp(0.0, 1.0);
        let lam = 0.8 * w + groove * r.sp;
        let le = lam + 0.5 * fp;
        occ = (1.0 - cov) * 0.45 * (lam / le) * (-(d - 0.5 * w).max(0.0) / le).exp();
        let up = jump(r.word) * if run < 0.0 { -1.0 } else { 1.0 };
        let len = if r.x * run < 0.0 { (up.max(0.0) * cast).min((0.1 + 0.35 * shown) * r.sp / gl) } else { 0.0 };
        sh = ((len - d / gl) / seen + 0.5).clamp(0.0, 1.0) * (len / seen).clamp(0.0, 1.0);
    }
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    st.clear *= 1.0 - lerp(far_gap, lerp(mean_gap, cov, wa), st.w);
    st.ao *= 1.0 - lerp(AO_PER_GAP * far_gap + GROOVE_FAR * groove * RATE[l][a] * lv.s[a], lerp(AO_PER_GAP * mean_gap + 0.9 * groove * r.joints, occ, wa), st.w).min(1.0);
    // steps drawn lower than they are still take their share of the sun, evenly
    let mean_sh = (0.25 * RATE[l][a] * full * gl).min(0.45);
    let lost = mean_sh - (0.25 * RATE[l][a] * cast * gl).min(0.45);
    st.o.sun *= 1.0 - lerp(mean_sh, lerp((r.rise * full * gl).min(0.45), lost + sh * (1.0 - lost), wa), st.w);
    st.w *= wa;
    if !r.joint || st.w <= 0.0 {
        return;
    }
    // the step up or down to the next block, a riser rho wide on either side of the joint
    let s = if r.x < 0.0 { -1.0 } else { 1.0 };
    let rho = (0.5 * w).max(0.012 * r.sp).max(0.75 * fp).min(0.2 * r.sp);
    let q = (0.5 * r.x / rho + 0.5).clamp(0.0, 1.0);
    let amp = step * cut * st.act * st.w;
    let h = amp * (r.below + jump(r.word) * q * q * (3.0 - 2.0 * q));
    let dh = amp * jump(r.word) * 6.0 * q * (1.0 - q) / (2.0 * rho);
    // the open joint: walls to a floor three openings down
    let deep = (3.0 * w).min(0.5 * r.sp) * st.w * smooth(1.0, 2.0, w / fp);
    let wall = (0.25 * w).max(1e-6); // w is 0 where a joint lies along the surface
    let c = ((0.5 * w - d) / wall).clamp(0.0, 1.0);
    let hc = -deep * c * c * (3.0 - 2.0 * c);
    let dc = deep * 6.0 * c * (1.0 - c) / wall * s;
    // the weathered lip
    let rl = (0.04 * r.sp).min(0.12);
    let b = (1.0 - (d - 0.5 * w) / rl).clamp(0.0, 1.0);
    let lip = 0.25 * rl * st.w * smooth(1.0, 2.0, rl / fp);
    let hb = -lip * b * b;
    let db = if b < 1.0 { 2.0 * lip * b / rl * s } else { 0.0 };
    st.o.height += st.e * (h + hc + hb);
    st.o.grad += g * (st.e * (dh + dc + db));
    // a younger block's height ends at the older joint: inside the opening, or within half a
    // footprint of a shut one, where its slope would be noise and is left out of `grad`
    let t = (d / (0.5 * w).max(0.5 * fp)).min(1.0);
    st.e *= t * t * (3.0 - 2.0 * t);
}

/// The first level: an unbounded lattice of 2^b units per axis, `h` hashing plane numbers.
fn root(st: &mut State, a: usize, b: u32, i: &JointIn, wet: f32) -> u32 {
    let salt = [0x2545_f491u32, 0x9e37_79b9, 0x6c8e_9cf5][a];
    // blocks of a younger set start anywhere along the older joint they end on
    let shift = pcg3d([st.key, salt, 0x51]).map(|x| x & ((1 << b) - 1))[0];
    let amp = [2.2f32, 2.6, 0.9][a];
    let amp2 = [0.05f32, 0.06, 0.03][a];
    let u = i.sub[a] + (i.bend.0 * amp + i.wiggle.0 * amp2) * 256.0;
    st.g[a] = i.frame[a] + i.bend.1 * amp + i.wiggle.1 * amp2;
    let fl = u.floor();
    let c = (i.p[a].wrapping_add(fl as i32) as u32).wrapping_add(shift) ^ 0x8000_0000;
    let k = c >> b;
    let size = (1u32 << b) as f32;
    let f = (c & ((1 << b) - 1)) as f32 + (u - fl);
    let word = |k: u32| pcg3d([k ^ st.key, salt, 0x52])[0];
    let at = |w: u32| (jitter(w) * (1 << (b - 8))) as f32;
    let (w0, w1) = (word(k), word(k.wrapping_add(1)));
    let (b0, b1) = (at(w0), size + at(w1));
    let (kk, lo, hi, wl, wh) = if f < b0 {
        let w = word(k.wrapping_sub(1));
        (k.wrapping_sub(1), at(w) - size, b0, w, w0)
    } else if f >= b1 {
        let w = word(k.wrapping_add(2));
        (k.wrapping_add(1), b1, 2.0 * size + at(w), w1, w)
    } else {
        (k, b0, b1, w0, w1)
    };
    let below = f - lo < hi - f;
    st.f[a] = (f - lo) / 256.0;
    st.d[a] = (hi - lo) as u32 * 16;
    let x = if below { f - lo } else { f - hi } / 256.0;
    let r = Near { x, word: if below { wl } else { wh }, sp: size / 256.0, mean: None, joints: 1.0, rise: 0.0, below: 0.0, joint: true };
    draw(st, 0, a, r, wet, i);
    kk
}

/// Splits the block along axis `a` into up to four; `b` is the axis the joints lean along.
#[allow(clippy::too_many_arguments)]
fn split(st: &mut State, l: usize, a: usize, b: usize, h: [u32; 3], rnd: u32, i: &JointIn, wet: f32) -> (u32, [f32; 2]) {
    let di = st.d[a];
    let m = parts(l, a, di, rnd, st.calm);
    let d = di as f32 * UNIT;
    if m == 1 {
        draw(st, l, a, Near { x: 1e3, word: 0, sp: d, mean: Some(0.0), joints: 0.0, rise: 0.0, below: 0.0, joint: false }, wet, i);
        return (0, [0.0; 2]);
    }
    let sp = d / m as f32;
    // the joints of this block lean and curve their own way, up to about 15 deg
    let lean = lean(rnd) * sp;
    let db = st.d[b] as f32 * UNIT;
    let y = 2.0 * st.f[b] / db - 1.0;
    let t = st.f[a] / d;
    let bow = 4.0 * t * (1.0 - t);
    // and stray with the noise, so that no edge is a ruled line
    let [s8, s2] = TABLE[l].stray.map(|k| k * sp);
    let off = lean * y + s8 * i.pinch.0 + s2 * i.wiggle.0;
    let f = st.f[a] + off * bow;
    st.g[a] = st.g[a] * (1.0 + off * 4.0 * (1.0 - 2.0 * t) / d) + st.g[b] * (lean * bow * 2.0 / db) + (i.pinch.1 * s8 + i.wiggle.1 * s2) * bow;
    let at = |k: u32| joint_at(di, m, k, h[k as usize - 1]);
    let mut idx = 0;
    let (mut gap, mut mean, mut rise) = (0.0, 0.0, 0.0);
    let side = if (st.g[a] - i.n * st.g[a].dot(i.n)).dot(i.sun) < 0.0 { -1.0 } else { 1.0 };
    for k in 1..m {
        let bk = at(k) as f32 * UNIT;
        if f >= bk {
            idx = k;
        }
        let w = width(l, a, h[k as usize - 1], i, st.act, wet);
        gap += w / d;
        rise += (jump(h[k as usize - 1]) * side).max(0.0);
        mean += jump(h[k as usize - 1]) * (1.0 - bk / d);
    }
    let lo = if idx > 0 { at(idx) } else { 0 };
    let hi = if idx + 1 < m { at(idx + 1) } else { di };
    let (dl, dh) = (f - lo as f32 * UNIT, f - hi as f32 * UNIT);
    let low = idx > 0 && (idx + 1 == m || dl < -dh);
    let kn = if low { idx } else { idx + 1 };
    let below = (1..kn).map(|k| jump(h[k as usize - 1])).sum::<f32>() - mean;
    let r = Near { x: if low { dl } else { dh }, word: h[kn as usize - 1], sp, mean: Some(gap), joints: (m - 1) as f32 / m as f32, rise: rise / d, below, joint: true };
    draw(st, l, a, r, wet, i);
    st.f[a] = dl;
    st.d[a] = hi - lo;
    (idx, [gap, (m - 1) as f32 / d])
}

/// Slope variance of a level's facets.
fn facet_variance(lv: &Level) -> f32 {
    0.67 * lv.tilt * lv.tilt + 0.1 * lv.snap * lv.snap
}

/// The block's own look: identity, tone, facet, and how broken it is inside.
fn block(st: &mut State, l: usize, h: [u32; 3], i: &JointIn) {
    let lv = &TABLE[l];
    let u = |w: u32, s: u32| ((w >> s) & 255) as f32 / 127.5 - 1.0;
    st.o.id[l] = h[0];
    st.o.size[l] = Vec3::from_array(st.d.map(|d| d as f32 * UNIT));
    st.o.at[l] = Vec3::from_array(st.f) - 0.5 * st.o.size[l];
    st.key = h[0];
    st.o.tone += st.w * lv.tone * st.act * u(h[1], 0);
    st.o.stain += st.w * lv.tone * st.act * u(h[1], 8);
    // the facet: the joint plane nearest the surface, plus a small tilt of its own. Slopes are
    // coefficients along the three axes, zero at the block's middle
    let mut q = [0.0; 3];
    let mut sum = 0.0;
    for (k, q) in q.iter_mut().enumerate() {
        let c = i.frame[k].dot(i.n);
        *q = c * c * c * c * (1.3 + u(h[1], 16 + 4 * k as u32));
        sum += *q;
    }
    let mut turn = Vec3::ZERO; // the slope that lays the surface onto the plane
    for (k, q) in q.iter().enumerate() {
        let c = i.frame[k].dot(i.n);
        turn -= (i.frame[k] - i.n * c) * (q / sum * c / (c * c).max(0.09));
    }
    let snap = lv.snap * (1.0 - st.turned);
    st.turned += snap * st.w;
    turn *= snap / turn.length().max(1.0);
    if st.w > 0.0 {
        let (mut h0, mut g0) = (0.0, Vec3::ZERO);
        for k in 0..3 {
            let c = turn.dot(i.frame[k]) + lv.tilt * st.act * u(h[2], 8 * k as u32);
            h0 += c * (st.f[k] - 0.5 * st.d[k] as f32 * UNIT);
            g0 += st.g[k] * c;
        }
        st.o.height += st.e * st.w * h0;
        st.o.grad += g0 * (st.e * st.w);
    }
    st.o.sigma2 += (1.0 - st.w) * facet_variance(lv);
    let quiet = quiet(h);
    st.calm += quiet as u32;
    st.act = (st.act * (ACT_MEAN + (if quiet { QUIET } else { 1.0 } - ACT_MEAN) * st.w)).max(ACT_MIN);
}

pub fn joints(i: &JointIn) -> JointOut {
    walk(i, &mut |_, _, _| {})
}

/// [`joints`], telling `seen` each level's and set's open share of its block, the weight
/// (activity and weathering) in it, its joints per metre times activity, and activity.
fn walk(i: &JointIn, seen: &mut dyn FnMut(usize, usize, [f32; 4])) -> JointOut {
    let mut st = State {
        f: [0.0; 3],
        d: [0; 3],
        g: i.frame,
        key: i.seed,
        act: 1.0,
        w: 1.0,
        e: 1.0,
        calm: 0,
        o: JointOut { sun: 1.0, near: [1e3; LEVELS], ..Default::default() },
        clear: 1.0,
        ao: 1.0,
        turned: 0.0,
    };
    // water opens the joints whose trace runs down the fall line
    let wet = |a: usize| {
        let t = i.frame[a] - i.n * i.frame[a].dot(i.n);
        smooth(0.3, 0.8, 1.0 - (t / t.length().max(1e-3)).dot(i.fall).abs())
    };
    let wet = [wet(0), wet(1), wet(2)];
    let c = i.frame.map(|n| cut(n.dot(i.n)));
    let share = |low: f32| std::array::from_fn(|a| c[a] * (low + (1.0 - low) * wet[a]));
    let (big, mid): ([f32; 3], [f32; 3]) = (share(0.25), share(0.6));
    // oldest first: dip joints, then strike joints between them, then beds
    let k0 = root(&mut st, 0, 14, i, big[0]);
    st.key = pcg3d([k0, st.key, 0x53])[0];
    let k1 = root(&mut st, 1, 15, i, big[1]);
    st.key = pcg3d([k1, st.key, 0x54])[0];
    let k2 = root(&mut st, 2, 13, i, big[2]);
    let mut h = pcg3d([k2, st.key, 0x55]);
    block(&mut st, 0, h, i);
    for l in 1..i.levels {
        let wet = if l == 1 { big } else { mid };
        if st.w <= 0.0 {
            // too small to see from here: only the means are left
            for (a, wet) in wet.iter().enumerate() {
                st.clear *= 1.0 - GAP_MEAN[l][a] * st.act * wet;
                let c = i.frame[a].dot(i.n);
                st.ao *= 1.0 - AO_PER_GAP * GAP_MEAN[l][a] * st.act * wet - GROOVE_FAR * GROOVE[a] * st.act * cut(c) * RATE[l][a] * TABLE[l].s[a];
                let run = (i.frame[a].dot(i.sun) - c * i.n.dot(i.sun)).abs();
                st.o.sun *= 1.0 - (0.25 * RATE[l][a] * TABLE[l].jump * STEP[a] * cut(c) * st.act * run / i.sun.dot(i.n).max(0.2)).min(0.45);
            }
            st.o.sigma2 += facet_variance(&TABLE[l]);
            st.act = (st.act * ACT_MEAN).max(ACT_MIN);
            continue;
        }
        let salt = (l as u32) << 8;
        let rnd = pcg3d([h[0], h[1], salt]);
        let k = st.act;
        let mut split = |st: &mut State, l: usize, a: usize, b: usize, h: [u32; 3], rnd: u32, i: &JointIn, wet: f32| {
            let (n, [gap, rate]) = split(st, l, a, b, h, rnd, i, wet);
            seen(l, a, [gap, k * wet, rate * k, k]);
            n
        };
        let a = split(&mut st, l, 0, 1, pcg3d([h[0], salt, 1]), rnd[0], i, wet[0]);
        let b = split(&mut st, l, 1, 0, pcg3d([h[0], salt | a, 2]), rnd[1] ^ (a * 0x55), i, wet[1]);
        let c = split(&mut st, l, 2, 1, pcg3d([h[0], salt | a | b << 2, 3]), rnd[2] ^ ((a | b << 2) * 0x35), i, wet[2]);
        h = pcg3d([h[0], salt | a | b << 2 | c << 4, 4]);
        block(&mut st, l, h, i);
    }
    st.o.gap = 1.0 - st.clear;
    st.o.ao = 1.0 - st.ao;
    st.o.act = st.act;
    st.o
}

/// The measured attitude of the Mount Olympus quartzite (dip, dip azimuth in degrees): 1 m
/// lidar facets, 26 to 30 times uniform density; the geologic map's 48 bedding symbols within
/// 2 km average 48.4 toward 338.0 (UGS M-285DM).
pub const BED: (f64, f64) = (52.7, 340.1);

/// Unit normals of dip joints, strike joints and beds, in the axes of `east`, `north`, `up`.
pub fn joint_frame(east: DVec3, north: DVec3, up: DVec3) -> [DVec3; 3] {
    let (dip, az) = (BED.0.to_radians(), BED.1.to_radians());
    let toward = east * az.sin() + north * az.cos();
    let bed = up * dip.cos() + toward * dip.sin();
    let along = up.cross(toward).normalize();
    [along, bed.cross(along), bed]
}

#[cfg(test)]
mod tests {
    use super::*;
    use stw_procgen_core::noise::OctaveSeed;
    use stw_procgen_core::noise3::{LatticePoint3, OctaveSeed3, gnoise3, split_metres};

    fn dir(az: f64, dip: f64) -> DVec3 {
        let (a, d) = (az.to_radians(), dip.to_radians());
        DVec3::new(a.sin() * d.sin(), a.cos() * d.sin(), d.cos())
    }

    /// Input at `at` (m; east, north, up) on a surface of normal `n`, noises as the shader has them.
    fn input(at: DVec3, n: DVec3, fp: f32) -> JointIn {
        let frame = joint_frame(DVec3::X, DVec3::Y, DVec3::Z);
        let (p, sub) = split_metres([frame[0].dot(at), frame[1].dot(at), frame[2].dot(at)]);
        let noise = |w: u32| {
            let s = gnoise3(&LatticePoint3::from_metres(at.to_array()), w, &OctaveSeed3 { s: [w, w * 7, w * 13], off: OctaveSeed([w * 0x9e37, w * 0x85eb, w]) });
            let fade = smooth(2.0, 4.0, (1u32 << w) as f32 / 256.0 / fp);
            (s.v * fade, Vec3::from_array(s.d) * (256.0 * fade))
        };
        let fall = (n * n.z - DVec3::Z).normalize_or_zero();
        JointIn {
            p,
            sub: DVec3::from_array(sub).as_vec3(),
            frame: frame.map(|v| v.as_vec3()),
            n: n.as_vec3(),
            fall: fall.as_vec3(),
            sun: dir(285.0, 68.8).as_vec3(),
            fp,
            skew: Vec3::ZERO,
            bend: noise(13),
            wiggle: noise(9),
            pinch: noise(11),
            seed: 1,
            levels: LEVELS,
        }
    }

    /// Points spread over a slab `size` m wide.
    fn spread(count: u32, size: f64, n: DVec3) -> impl Iterator<Item = DVec3> {
        let u = DVec3::Z.cross(n).normalize();
        let v = n.cross(u);
        (0..count).map(move |k| {
            let h = pcg3d([k, 77, 5]).map(|x| (x as f64 / 4294967296.0 - 0.5) * size);
            u * h[0] + v * h[1] + n * 3.0
        })
    }

    #[test]
    fn far_means_are_measured() {
        let mut sum = [[[0.0f64; 4]; 3]; LEVELS];
        let (mut open, mut count, mut bad) = (0.0, 0, 0);
        for at in spread(150_000, 6000.0, dir(334.0, 49.0)) {
            let i = input(at, dir(334.0, 49.0), 1e-4);
            walk(&i, &mut |l, a, v| (0..4).for_each(|k| sum[l][a][k] += v[k] as f64));
            open += opening(pcg3d([count, 3, 9])[0], i.pinch.0) as f64;
            count += 1;
        }
        for l in 0..LEVELS {
            for a in 0..3 {
                let gap = if l == 0 { TABLE[0].w[a] as f64 * open / count as f64 / TABLE[0].s[a] as f64 } else { sum[l][a][0] / sum[l][a][1] };
                let rate = if l == 0 { 0.0 } else { sum[l][a][2] / sum[l][a][3] };
                println!("level {l} set {a}: gap {gap:.6} rate {rate:.5}");
                bad += (l > 0 && (RATE[l][a] as f64 / rate - 1.0).abs() > 0.08 || (GAP_MEAN[l][a] as f64 / gap - 1.0).abs() > 0.08) as u32;
            }
        }
        assert_eq!(bad, 0, "copy the printed means into GAP_MEAN and RATE, here and in joints.slang");
    }

    /// Rule 4: the same open share and tone from every distance.
    #[test]
    fn means_hold_at_every_footprint() {
        let n = dir(334.0, 49.0);
        let mut all = vec![];
        for fp in [0.003, 0.03, 0.2, 1.0, 4.0, 15.0, 60.0] {
            let (mut gap, mut ao, mut tone, mut sun) = (0.0, 0.0, 0.0, 0.0);
            let count = 120_000;
            for at in spread(count, 3000.0, n) {
                let o = joints(&input(at, n, fp));
                gap += o.gap as f64 / count as f64;
                ao += o.ao as f64 / count as f64;
                tone += o.tone as f64 / count as f64;
                sun += o.sun as f64 / count as f64;
            }
            println!("footprint {fp} m: gap {gap:.5} ao {ao:.5} tone {tone:.4} sun {sun:.4}");
            all.push([gap, ao]);
            assert!(tone.abs() < 0.01);
        }
        for k in 0..2 {
            let (lo, hi) = all.iter().fold((1.0f64, 0.0f64), |m, v| (m.0.min(v[k]), m.1.max(v[k])));
            assert!(hi / lo < 1.15, "{all:?}");
        }
    }

    /// `grad` is the slope of `height`, so normals, shadows and displacement agree.
    #[test]
    fn gradient_is_the_slope_of_the_height() {
        let n = dir(262.0, 68.0);
        let count = 4000;
        let (mut bad, mut steep) = (0, 0);
        for at in spread(count, 800.0, n) {
            // the noises as linear fields; the opening is taken as constant along the joint
            let mut i = input(at, n, 0.002);
            i.wiggle = (0.0, Vec3::ZERO);
            i.pinch.1 = Vec3::ZERO;
            let o = joints(&i);
            let g = o.grad - i.n * o.grad.dot(i.n);
            steep += (g.length() > 0.3) as u32;
            for t in [i.n.any_orthonormal_vector(), i.n.cross(i.n.any_orthonormal_vector())] {
                let e = 2e-4f32;
                let h = |s: f32| {
                    let mut k = i;
                    for a in 0..3 {
                        let u = i.sub[a] + s * i.frame[a].dot(t) * 256.0;
                        k.p[a] = i.p[a] + u.floor() as i32;
                        k.sub[a] = u - u.floor();
                    }
                    k.bend.0 += i.bend.1.dot(t) * s;
                    joints(&k).height as f64
                };
                let fd = (h(e) - h(-e)) / (2.0 * e as f64);
                bad += ((fd - g.dot(t) as f64).abs() > 0.03 + 0.05 * g.length() as f64) as u32;
            }
        }
        println!("{bad} of {} slopes differ, {steep} points on steps", 2 * count);
        assert!(bad < count / 20);
    }

    /// A surface lying exactly on a joint plane, a quiet slab, has no opening there: every output
    /// must still be a number.
    #[test]
    fn slabs_on_a_joint_plane_are_finite() {
        for n in joint_frame(DVec3::X, DVec3::Y, DVec3::Z) {
            for at in spread(2000, 300.0, n) {
                for fp in [0.003, 0.1, 3.0] {
                    let o = joints(&input(at, n, fp));
                    let sum = o.height + o.grad.dot(Vec3::ONE) + o.gap + o.ao + o.sun + o.tone + o.stain + o.act + o.sigma2;
                    assert!(sum.is_finite(), "{o:?}");
                }
            }
        }
    }

    /// Blocks nest: points of one block share every larger block, and the same place gives the
    /// same block whatever the footprint.
    #[test]
    fn blocks_nest_and_keep_their_names() {
        let n = dir(334.0, 49.0);
        let u = DVec3::Z.cross(n).normalize();
        for at in spread(3000, 500.0, n) {
            let (a, b) = (joints(&input(at, n, 0.004)), joints(&input(at + u * 0.4, n, 0.004)));
            for l in 1..LEVELS {
                assert!(a.id[l] != b.id[l] || a.id[l - 1] == b.id[l - 1]);
            }
            let far = joints(&input(at, n, 0.4));
            for l in 0..3 {
                assert!(far.id[l] == 0 || far.id[l] == a.id[l], "level {l}");
            }
        }
    }

    /// Clefts across the slabs come as often as in the 1 m lidar (tools/joint_survey.py): one
    /// deeper than 0.3 m (opening over 0.1 m) every 36 m along strike, over 1 m every 100 to 180 m.
    #[test]
    fn clefts_are_as_rare_as_in_the_lidar() {
        let n = dir(334.0, 49.0);
        let u = DVec3::Z.cross(n).normalize();
        let v = n.cross(u);
        let (step, mut line) = (0.04, 0.0);
        let mut wide = [0u32; 2];
        for row in 0..12 {
            let mut run = 0.0;
            for k in 0..15_000 {
                let o = joints(&input(u * (k as f64 * step) + v * (row as f64 * 97.0), n, step as f32));
                line += step;
                if o.gap > 0.5 {
                    run += step;
                } else {
                    wide[0] += (run > 0.1) as u32;
                    wide[1] += (run > 0.33) as u32;
                    run = 0.0;
                }
            }
        }
        let every = wide.map(|w| line / w.max(1) as f64);
        println!("a cleft over 0.1 m every {:.0} m, over 0.33 m every {:.0} m", every[0], every[1]);
        assert!((18.0..72.0).contains(&every[0]) && (70.0..360.0).contains(&every[1]));
    }
}
