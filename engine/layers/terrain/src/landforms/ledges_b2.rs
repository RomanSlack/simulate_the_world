//! Ledges on bedded rock as placed joint blocks (form-ledges-b2, hash stream 44 x 256).
//!
//! The rival `ledges.rs` remaps the coarse height along the bed normal. Here nothing is remapped:
//! every cell of five levels holds one block or, just as often, the niche a fallen block left. A
//! block is cut by the beds and the joint square to them, so its long side follows the trace of the
//! beds on the ground, its top lies back flatter than the slope and runs into it, and it ends at its
//! own two joints. A niche is the same shape turned about its middle: the mean is zero by symmetry.
//! Directions come from the slope at each place, so ledges bend with the coarse ground.
//! Measurements and limits: docs/research/landforms/ledges-b2.md.

#[cfg(not(feature = "in_crate"))]
#[path = "site.rs"]
mod site;
#[cfg(not(feature = "in_crate"))]
use site::{hash, unit, zero_mean, Ground, Relief, Site};
#[cfg(feature = "in_crate")]
use super::site::{hash, unit, zero_mean, Ground, Relief, Site};

const STREAM: u32 = 44 * 256;
/// Levels of the blocks (cells of about 32, 16, 8, 4, 2 m) and the size of their steps, as a share
/// of the step that would lay the whole top level with [`TREAD`].
const SETS: [(u32, f32); 6] = [(17, 0.90), (18, 1.00), (19, 0.75), (20, 0.50), (21, 0.35), (22, 0.30)];
/// Share of the slope a top keeps: rubble lies on it.
const TREAD: f32 = 0.35;
/// Ground flatter than this (rise over run) has no ledges.
const LOW: f32 = 0.50;
/// Spacing of the height samples, m, and the wavelength of which the coarse ground holds half.
const PAGE: f32 = 1.2;
const HALF: f32 = 80.0;

/// Dip, compass direction of the dip, how strongly beds show (sources: `ledges.rs`).
fn attitude(g: Ground) -> (f32, f32, f32) {
    match g {
        Ground::Quartzite => (52.7, 340.1, 1.0),
        Ground::Limestone => (18.0, 350.0, 1.25),
        Ground::Shale => (52.7, 340.1, 0.3),
        _ => (0.0, 0.0, 0.0),
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Share of a wave the coarse ground does not hold yet (band-30-10, `held.rs`).
fn lacks(wave: f32, half: f32) -> f32 { let r = wave / half; let r2 = r * r; 1.0 / (1.0 + r2 * r2).sqrt() }

/// Smooth value noise, -1 to 1, on the cells of `level`.
fn wander(s: &Site, seed: [u32; 4], level: u32, stream: u32) -> f32 {
    let (ci, cj) = s.cell(level);
    let [u, v] = s.uv(level).map(|t| t * t * (3.0 - 2.0 * t));
    let at = |a: u32, b: u32| 2.0 * unit(hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), stream)[0]) - 1.0;
    let (x, y) = (at(0, 0) + (at(1, 0) - at(0, 0)) * u, at(0, 1) + (at(1, 1) - at(0, 1)) * u);
    x + (y - x) * v
}

/// Blocks less niches of one level. `e`: unit vector across the traces of the beds. `bare`: how far
/// the place is inside an outcrop, 0 to 1.
fn blocks(s: &Site, seed: [u32; 4], level: u32, amount: f32, e: [f32; 2], bare: f32) -> f32 {
    let (w, slope, down) = (s.width(level), s.slope(), s.down());
    let (mut out, mut cut) = (0.0f32, 0.0f32);
    for (ci, cj) in s.around(level) {
        let h = hash(seed, s.face, level, ci, cj, STREAM + level);
        let r = |k: usize| (h[k / 2] >> (16 * (k % 2)) & 0xffff) as f32 / 65536.0;
        let m = s.from_cell(level, ci, cj);
        let k = (super_exp(level), r(0) - 0.5, r(1) - 0.5);
        let mut d = [m[0] - k.0 * (k.1 * s.metric[0][0] + k.2 * s.metric[1][0]), m[1] - k.0 * (k.1 * s.metric[0][1] + k.2 * s.metric[1][1])];
        let niche = h[1] & 1 == 1;
        if niche { d = [-d[0], -d[1]]; }
        if d[0] * d[0] + d[1] * d[1] > w * w { continue; }
        // half sides across and along the beds, together never longer than one cell
        let (lu, lv) = (w * (0.14 + 0.24 * r(3)), w * (0.40 + 0.45 * r(4)));
        // joints wander by up to 23 degrees; cheap turn, then unit length again
        let t = 0.85 * (r(5) - 0.5);
        let q = 1.0 / (1.0 + t * t).sqrt();
        let a = [(e[0] - t * e[1]) * q, (e[1] + t * e[0]) * q];
        let (x, y) = (d[0] * a[0] + d[1] * a[1], d[1] * a[0] - d[0] * a[1]);
        let (fx, fy) = (down[0] * a[0] + down[1] * a[1], down[1] * a[0] - down[0] * a[1]);
        // what the block's faces fall by, less what the ground falls by itself
        let steep = 1.6 + 3.4 * r(6) * r(6);
        let side = |x: f32, l: f32, f: f32| (l - x) * (steep - slope * f).max(1.0);
        let faces = side(x, lu, fx).min(side(-x, lu, -fx)).min(side(y, lv, fy)).min(side(-y, lv, -fy));
        // its top: flatter than the ground, a little askew
        let front = lu * fx.abs() + lv * fy.abs();
        let lie = (1.0 - TREAD) * slope;
        let stand = smooth(0.0, 0.40, bare - if level < 20 { 0.50 } else { 0.30 } * r(7));
        let high = amount * stand * lie * 2.0 * front * (0.45 + 0.55 * r(2));
        let top = high - lie * (front - x * fx - y * fy) * (0.5 + 0.5 * stand) + 0.35 * lie * ((r(4) * 7.0).fract() - 0.5) * x + 0.35 * lie * ((r(3) * 7.0).fract() - 0.5) * y;
        let v = faces.min(top);
        if niche { cut = cut.max(v); } else { out = out.max(v); }
    }
    out - cut
}

/// Cells of `level` per level-18 cell, inverted.
fn super_exp(level: u32) -> f32 { (18.0 - level as f32).exp2() }

/// Height the ledges add before the mean of the level-18 cell is taken out, m. `cell`: spacing of the
/// samples, m; smaller blocks fade out. `half`: wavelength of which the coarse ground holds half.
pub fn raw_at(s: &Site, seed: [u32; 4], cell: f32, half: f32) -> f32 {
    let (dip, az, shows) = attitude(s.ground);
    let rock = s.rock.clamp(0.0, 1.0);
    if shows * rock <= 0.0 || s.slope() <= LOW { return 0.0; }
    let ((sd, cd), (sa, ca)) = (dip.to_radians().sin_cos(), az.to_radians().sin_cos());
    // beds crossed per metre of map: its direction lies across their traces on the ground
    let g = [sa * sd + cd * s.grad[0], ca * sd + cd * s.grad[1]];
    let rate = g[0].hypot(g[1]);
    // sine of the angle between face and beds: a face along them is a slab
    let sin = rate / (1.0 + s.slope() * s.slope()).sqrt();
    let e = [g[0] / rate.max(1e-3), g[1] / rate.max(1e-3)];
    // rock comes in outcrops, on ribs rather than in hollows
    let lumps = 0.45 * wander(s, seed, 17, STREAM + 64) + 0.40 * wander(s, seed, 19, STREAM + 65) + 0.25 * wander(s, seed, 21, STREAM + 66);
    let share = 0.15 * ((1.0 - rock).max(0.01) / rock.max(0.01)).ln();
    let bare = smooth(-0.45, 0.25, lumps - share - 5.0 * s.curv[1].clamp(-0.03, 0.03)) * smooth(LOW, LOW + 0.25, s.slope());
    let amount = shows * smooth(0.0, 0.7, sin).sqrt();
    if bare * amount <= 0.0 { return 0.0; }
    SETS.iter().map(|&(level, high)| {
        let w = s.width(level);
        let live = smooth(1.2 * cell, 2.4 * cell, w) * lacks(1.2 * w, half);
        if live <= 0.0 { 0.0 } else { live * blocks(s, seed, level, high * amount, e, bare) }
    }).sum()
}

/// [`raw_at`] for height pages.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { raw_at(s, seed, PAGE, HALF) }

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |t| raw(t, seed)), ..Relief::default() }
}

/// How much ledges belong here (the same ground as `ledges.rs`).
pub fn weight(s: &Site) -> f32 {
    let shows = attitude(s.ground).2.min(1.0);
    shows * smooth(LOW, 0.8, s.slope()) * smooth(0.02, 0.15, s.rock)
}
