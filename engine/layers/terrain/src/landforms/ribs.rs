//! Ribs and buttresses on bare rock, 32 m down to 0.5 m (form-ribs, hash stream 2 x 256).
//!
//! On Mount Olympus the edges of the ribs do not follow the fall: they follow two fixed plane sets
//! (docs/research/landforms/ribs.md has the held-out numbers). So a rib here is no wave across the
//! slope but a stack of blocks: slabs between the planes of one steep set, each cut on its own by
//! the other set, each block standing forward or back and leaning a little by its own hash. A rib
//! then ends on a plane, steps sideways at the next one, and carries smaller ribs of the next set.
//! A gully is the same thing with the other sign, which is also what the lidar shows.

#[cfg(not(feature = "in_crate"))]
#[path = "site.rs"]
pub mod site;
#[cfg(not(feature = "in_crate"))]
use site::{hash, unit, zero_mean, Ground, Relief, Site};
#[cfg(feature = "in_crate")]
use super::site::{hash, unit, zero_mean, Ground, Relief, Site};

const STREAM: u32 = 2 * 256;
/// Planes are measured from the middle of a level-14 cell (about 512 m): near enough for f32.
const HOME: u32 = 14;
/// Two homes blend over this share of a cell on each side of their edge.
const SEAM: f32 = 0.03;
/// Mean thickness of the slabs, m.
const SLABS: [f32; 5] = [22.0, 9.0, 3.7, 1.5, 0.6];
/// Cells the broken patches of a set are drawn on, about four slabs wide. The largest set is everywhere.
const PATCH: [u32; 5] = [0, 18, 19, 20, 21];
/// Length of a block over its thickness.
const LONG: f32 = 1.6;
/// Farthest a block stands forward or back over its thickness.
const REACH: f32 = 0.42;
/// Farthest a block leans over its whole width: this makes facets and not steps.
const LEAN: f32 = 0.30;
/// Half width of the flank between two blocks, share of the slab.
const FLANK: f32 = 0.13;

/// Two plane sets as (dip, compass direction of the dip) in degrees, and how strongly they show.
fn planes(g: Ground) -> ([[f32; 2]; 2], f32) {
    match g {
        // Mount Olympus. The second set is joint set B of the drawn cracks (geology, joint_net); the
        // first was fitted on three lidar windows and holds on two others. The mapped beds
        // (52.7 toward 340.1) do not: see the note.
        Ground::Quartzite => ([[65.0, 340.0], [90.0, 107.9]], 1.0),
        _ => ([[65.0, 340.0], [90.0, 107.9]], 0.0),
    }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Wavelength (m) of which the finest page at the place holds half the power. 80 outside the lidar,
/// 3 inside it (band-30-10, held.rs). A constant until `Site` carries it.
const HALF_WAVE: f32 = 80.0;

/// Share of a wave's height the page does not hold (band-30-10, `held::lacks`).
fn lacks(wave: f32, half: f32) -> f32 {
    let r = wave / half;
    1.0 / (1.0 + r * r * r * r).sqrt()
}

fn normal([dip, az]: [f32; 2]) -> [f32; 3] {
    let ((sd, cd), (sa, ca)) = (dip.to_radians().sin_cos(), az.to_radians().sin_cos());
    [sa * sd, ca * sd, cd]
}

/// The irregular slab that holds `x` (mean thickness 1): number, lower face, upper face.
fn slab(x: f32, seed: [u32; 4], s: &Site, key: u32, stream: u32) -> (i32, f32, f32) {
    let at = |k: i32| k as f32 + 0.7 * unit(hash(seed, s.face, 0, k as u32, key, stream)[0]);
    let k = x.floor() as i32;
    let e = at(k);
    if x < e { (k - 1, at(k - 1), e) } else { (k, e, at(k + 1)) }
}

/// The neighbour across the nearest face and its share: half at the face, none past the flank.
fn beside(t: f32) -> (i32, f32) {
    if t < 0.5 { (-1, 0.5 * smooth(FLANK, 0.0, t)) } else { (1, 0.5 * smooth(1.0 - FLANK, 1.0, t)) }
}

/// Smooth value noise, -1 to 1, on the cells of `level`.
fn wander(s: &Site, seed: [u32; 4], level: u32, stream: u32) -> [f32; 2] {
    let (ci, cj) = s.cell(level);
    let [u, v] = s.uv(level).map(|t| t * t * (3.0 - 2.0 * t));
    let mut r = [0.0; 2];
    for (a, b, w) in [(0, 0, (1.0 - u) * (1.0 - v)), (1, 0, u * (1.0 - v)), (0, 1, (1.0 - u) * v), (1, 1, u * v)] {
        let h = hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), stream);
        r[0] += w * (2.0 * unit(h[0]) - 1.0);
        r[1] += w * (2.0 * unit(h[1]) - 1.0);
    }
    r
}

/// Blocks of every size at the distances `q` and `c` (m) from the two plane sets.
fn blocks(s: &Site, seed: [u32; 4], q: f32, c: f32, cut: [f32; 2], home: u32) -> f32 {
    let mut out = 0.0;
    for (k, &thick) in SLABS.iter().enumerate() {
        let st = STREAM + k as u32 * 8;
        // Slabs that cut the ground at a low angle are wide on it: the survey has those.
        let live = smooth(56.0, 28.0, thick / cut[0].max(1e-3)) * smooth(0.1, 0.5, cut[0]) * lacks(2.0 * thick, HALF_WAVE);
        // Rock is broken in patches with clean faces between them. Even relief looks like pleated cloth.
        let broken = if k == 0 { 1.0 } else { smooth(-0.1, 0.45, wander(s, seed, PATCH[k], st + 4)[0]) };
        let live = live * broken;
        if live <= 0.0 { continue; }
        let x = q / thick;
        let (n, lo, hi) = slab(x, seed, s, home, st);
        let (dn, wn) = beside((x - lo) / (hi - lo));
        let mut h = 0.0;
        for (m, w) in [(n, 1.0 - wn), (n + dn, wn)] {
            if w <= 0.0 { continue; }
            // each slab is cut on its own, so a rib stops or steps where its neighbour goes on
            let own = hash(seed, s.face, 1, m as u32, home, st + 1)[0];
            let y = c / (LONG * thick);
            let (b, a0, a1) = slab(y, seed, s, own, st + 2);
            let v = (y - a0) / (a1 - a0);
            let (db, wb) = beside(v);
            for (b, w2, v) in [(b, 1.0 - wb, v), (b + db, wb, if db < 0 { 1.0 } else { 0.0 })] {
                if w2 <= 0.0 { continue; }
                let r = hash(seed, s.face, 2, b as u32, own, st + 3).map(|z| 2.0 * unit(z) - 1.0);
                let t = if m == n { (x - lo) / (hi - lo) } else if dn < 0 { 1.0 } else { 0.0 };
                // squared: most blocks stand in line, a few stand well out
                h += w * w2 * (REACH * r[0] * r[0].abs() + LEAN * (r[1] * (t - 0.5) + r[2] * (v - 0.5)));
            }
        }
        out += live * thick * h;
    }
    out
}

/// Height the ribs add before the mean of the level-18 cell is taken out, m.
/// `s.elev` and `s.grad` must be those of the coarse surface at this very place.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 {
    let (sets, shows) = planes(s.ground);
    let amount = shows * s.rock.clamp(0.0, 1.0) * smooth(0.45, 0.9, s.slope());
    if amount <= 0.0 { return 0.0; }
    let n = sets.map(normal);
    let up = (1.0 + s.grad[0] * s.grad[0] + s.grad[1] * s.grad[1]).sqrt();
    // sine of the angle between a plane set and the ground
    let cut = n.map(|n| (n[0] + n[2] * s.grad[0]).hypot(n[1] + n[2] * s.grad[1]) / up);
    let (w0, w1) = (wander(s, seed, 17, STREAM + 250), wander(s, seed, 20, STREAM + 251));
    let bend = [2.0 * w0[0] + 0.35 * w1[0], 2.0 * w0[1] + 0.35 * w1[1]];
    let (hi, hj) = s.cell(HOME);
    let uv = s.uv(HOME);
    let side = |t: f32| if t < 0.5 { (-1i32, 0.5 * smooth(SEAM, 0.0, t)) } else { (1, 0.5 * smooth(1.0 - SEAM, 1.0, t)) };
    let ((di, wi), (dj, wj)) = (side(uv[0]), side(uv[1]));
    let mut dh = 0.0;
    for (a, b, w) in [(0, 0, (1.0 - wi) * (1.0 - wj)), (di, 0, wi * (1.0 - wj)), (0, dj, (1.0 - wi) * wj), (di, dj, wi * wj)] {
        if w <= 0.0 { continue; }
        let (ci, cj) = (hi.wrapping_add_signed(a), hj.wrapping_add_signed(b));
        let e = s.from_cell(HOME, ci, cj);
        let dot = |n: [f32; 3]| n[0] * e[0] + n[1] * e[1] + n[2] * s.elev;
        let home = hash(seed, s.face, HOME, ci, cj, STREAM)[0];
        dh += w * blocks(s, seed, dot(n[0]) + bend[0], dot(n[1]) + bend[1], cut, home);
    }
    // blocks stand out square to the face; the height field sees that along the vertical
    amount * dh * up.min(2.0)
}

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), ..Relief::default() }
}

/// How much ribs belong here: bare jointed rock steeper than loose stone lies.
pub fn weight(s: &Site) -> f32 {
    planes(s.ground).1.min(1.0) * smooth(0.45, 0.9, s.slope()) * smooth(0.02, 0.15, s.rock)
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: [u32; 4] = [11, 22, 33, 44];

    /// Bare quartzite on a plane that falls along `grad`, 1800 m high at its corner.
    fn face(x: f64, y: f64, grad: [f32; 2]) -> Site {
        let s = Site::flat(x, y, grad, Ground::Quartzite);
        Site { rock: 1.0, elev: 1800.0 + x as f32 * grad[0] + y as f32 * grad[1], ..s }
    }

    #[test]
    fn mean_is_kept_and_edges_join() {
        for c in 0..24 {
            let g = [[1.2, 0.3], [-0.4, -1.1], [0.9, -0.9]][c % 3];
            let at = |x: f64, y: f64| relief(&face(c as f64 * 32.0 + x, y, g), SEED).dh;
            let m: f32 = (0..4096).map(|k| at(f64::from(k % 64) * 0.5 + 0.25, f64::from(k / 64) * 0.5 + 0.25)).sum::<f32>() / 4096.0;
            assert!(m.abs() < 0.15, "cell {c}: mean {m}");
            for y in 0..32 { let y = f64::from(y) + 0.5; assert!((at(31.9995, y) - at(32.0005, y)).abs() < 0.02, "cell {c} at {y}"); }
        }
    }
    #[test]
    fn no_tears() {
        // 1 cm steps across blocks, home edges and slab faces: never steeper than a flank can be
        let mut top = 0.0f32;
        for k in 0..60_000 {
            let (x, y) = (f64::from(k) * 0.01, 200.0 + f64::from(k) * 0.0037);
            let (a, b) = (raw(&face(x, y, [1.0, 0.4]), SEED), raw(&face(x + 0.01, y, [1.0, 0.4]), SEED));
            top = top.max((a - b).abs());
        }
        assert!(top < 0.15, "a jump of {top} m in 1 cm");
    }
    #[test]
    fn same_place_same_bits_and_quiet_elsewhere() {
        let s = face(12.3, 45.6, [1.0, 0.4]);
        assert_eq!(relief(&s, SEED), relief(&s, SEED));
        assert_ne!(relief(&s, SEED), relief(&s, [1, 2, 3, 4]));
        assert_eq!(weight(&Site { rock: 0.0, ..s }), 0.0);
        assert_eq!(weight(&Site { grad: [0.3, 0.0], ..s }), 0.0);
        assert_eq!(weight(&Site { ground: Ground::Till, ..s }), 0.0);
        assert!(weight(&Site { grad: [0.9, 0.55], rock: 0.6, ..s }) > 0.95);
    }
}
