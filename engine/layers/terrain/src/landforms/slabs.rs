//! Granite slabs with sheeting joints (form-slabs, hash stream 9 x 256).
//!
//! Rock splits along sheets parallel to the ground where the surface is convex and squeezed (Martel
//! 2017). Steep joints cut the sheets into plates, and each plate has lost its own number of sheets.
//! So: smooth panels 15 to 50 m wide, steps between them that follow the traces of two joint sets, a
//! few long straight clefts, water grooves down the fall, and small flakes only on some plates. The
//! rest stays plain on purpose: a slab with noise all over it is wrong.
//! Numbers, sources and the lidar they are held to: `docs/research/landforms/slabs.md`.
#[cfg(not(feature = "in_crate"))]
#[path = "site.rs"]
mod site;
use site::{Ground, Relief, Site, hash, unit, zero_mean};

const STREAM: u32 = 9 * 256;
/// Normals (east, north, up) of the steep joints of the Little Cottonwood stock, measured by
/// `rock-granite` in the same lidar: dip 77 toward 148, 66 toward 21, 56 toward 263.
const JOINTS: [[f32; 3]; 3] = [[0.516, -0.826, 0.225], [0.327, 0.853, 0.407], [-0.823, -0.101, 0.559]];
/// Depth of the partings, m, and how many plates of 256 have lost 0, 1, 2, ... sheets
/// (`rock-granite`: a sheet is 0.30 m plus 0.32 of its depth thick, after Jahns' quarries).
const PARTING: [f32; 7] = [0.0, 0.30, 0.70, 1.22, 1.91, 2.82, 4.02];
const LOST: [u32; 7] = [64, 64, 48, 40, 24, 12, 4];
const MEAN_LOST: f32 = 0.77;
/// Distance between joints of the first and second set, m; how much a sheet thickens over one step; its
/// stray tilt; size of the small steps on broken plates.
const SPAN: [f32; 2] = [19.0, 36.0];
const LAP: f32 = 3.6;
const TILT: f32 = 1.2;
const FINE: f32 = 0.3;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// Two numbers from -1 to 1 out of one word.
fn pair(w: u32) -> [f32; 2] { [w >> 16, w & 0xffff].map(|v| v as f32 / 32768.0 - 1.0) }
/// Distance from a joint plane, m, for a step `d` (east, north) along the ground.
fn off(s: &Site, joint: [f32; 3], d: [f32; 2]) -> f32 {
    (joint[0] + joint[2] * s.grad[0]) * d[0] + (joint[1] + joint[2] * s.grad[1]) * d[1]
}
/// `d` less a hashed shift of up to `by` cells of `level` in both directions.
fn shifted(s: &Site, d: [f32; 2], level: u32, by: f32, w: u32) -> [f32; 2] {
    let k = by / (1u32 << (level - site::COARSE)) as f32;
    let [a, b] = pair(w).map(|v| v * k);
    [d[0] - a * s.metric[0][0] - b * s.metric[1][0], d[1] - a * s.metric[0][1] - b * s.metric[1][1]]
}

/// One number per whole step of a joint set: the planes stand `span` apart, each moved up to a third.
/// Returns the interval that holds `x`, its ends, the interval past the nearer end, and how much of
/// that neighbour shows here: one half on the plane, nothing beyond the joint's own ramp.
struct Cut { own: i32, lo: f32, hi: f32, next: i32, next_lo: f32, next_hi: f32, mix: f32 }
fn cut(key: [u32; 4], stream: u32, line: u32, x: f32, span: f32) -> Cut {
    let plane = |i: i32| hash(key, 0, 0, i as u32, line, stream);
    let at = |i: i32| (i as f32 + 0.33 * pair(plane(i)[0])[0]) * span;
    let i = (x / span).floor() as i32;
    let e = [at(i - 1), at(i), at(i + 1), at(i + 2)];
    // a plane moves less than half a step, so `x` lies in interval i - 1, i or i + 1
    let own = if x < e[1] { i - 1 } else if x >= e[2] { i + 1 } else { i };
    let (lo, hi) = (at(own), at(own + 1));
    let up = hi - x < x - lo;
    let next = if up { own + 1 } else { own - 1 };
    // most joints end a sheet sharply, some in a ramp
    let edge = 0.15 + span * (0.02 + 0.11 * unit(plane(if up { own + 1 } else { own })[1]).powi(2));
    Cut { own, lo, hi, next, next_lo: at(next), next_hi: at(next + 1),
        mix: 0.5 * (1.0 - smooth(0.0, edge, (x - lo).min(hi - x))) }
}

/// A stack of sheets cut by two joint sets, at `x` = distances (m) across both. `down`: how fast
/// those distances grow down the fall. Returns relief along the normal (m) and how broken the plate is.
fn stack(key: [u32; 4], stream: u32, x: [f32; 2], down: [f32; 2], span: [f32; 2]) -> [f32; 2] {
    let a = cut(key, stream, 0, x[0], span[0]);
    let mut out = [0.0; 2];
    for (i, lo, hi, w) in [(a.own, a.lo, a.hi, 1.0 - a.mix), (a.next, a.next_lo, a.next_hi, a.mix)] {
        if w <= 0.0 { continue; }
        let b = cut(key, stream + 1, i as u32, x[1], span[1]);
        for (j, jlo, jhi, w) in [(b.own, b.lo, b.hi, w * (1.0 - b.mix)), (b.next, b.next_lo, b.next_hi, w * b.mix)] {
            if w <= 0.0 { continue; }
            let h = hash(key, 0, 0, i as u32, j as u32, stream + 2);
            let mut r = h[1] & 255;
            let mut lost = 0;
            while r >= LOST[lost] { r -= LOST[lost]; lost += 1; }
            let (p, q) = ((x[0] - 0.5 * (lo + hi)) / span[0], (x[1] - 0.5 * (jlo + jhi)) / span[1]);
            let t = pair(h[2]);
            // a sheet thickens down the fall and ends there in a step over the next one
            let lap = LAP * (0.3 + 1.4 * unit(h[0])) * (down[0] * p + 0.4 * down[1] * q);
            out[0] += w * (MEAN_LOST - PARTING[lost] + lap + TILT * (t[0] * p + t[1] * q));
            out[1] += w * f32::from(u8::from(h[3] & 255 < 64));
        }
    }
    out
}

/// Plates in joint domains of about 70 m. `elev` is the height of `s` above sea level: a joint is a
/// plane in space, so its trace bends with the ground.
fn plates(s: &Site, seed: [u32; 4]) -> f32 {
    const LEVEL: u32 = 17;
    let (ci, cj) = s.cell(LEVEL);
    let [u, v] = s.uv(LEVEL);
    let mut near = [(0.0f32, [0.0f32; 2], [0u32; 4]); 9];
    let mut least = f32::MAX;
    for (k, n) in near.iter_mut().enumerate() {
        let (a, b) = ((k % 3) as u32, (k / 3) as u32);
        let (x, y) = (ci.wrapping_add(a).wrapping_sub(1), cj.wrapping_add(b).wrapping_sub(1));
        let h = hash(seed, s.face, LEVEL, x, y, STREAM);
        let c = s.from_cell(LEVEL, x, y);
        let [p, q] = pair(h[0]).map(|v| v * 0.6);
        let d = [c[0] - p * s.metric[0][0] - q * s.metric[1][0], c[1] - p * s.metric[0][1] - q * s.metric[1][1]];
        let far = off(s, JOINTS[0], d).abs().max(off(s, JOINTS[1], d).abs()) + 0.2 * d[0].hypot(d[1]);
        // pushed out of reach before the domain leaves the 3 x 3 cells
        let edge = (u + 0.5 - a as f32).abs().max((v + 0.5 - b as f32).abs());
        let far = far + 40.0 * smooth(1.05, 1.5, edge);
        *n = (far, c, h);
        least = least.min(far);
    }
    let (mut sum, mut z) = (0.0, 0.0);
    let fall = s.down();
    let cos = 1.0 / (1.0 + s.slope() * s.slope()).sqrt();
    for (far, c, h) in near {
        let w = ((-4.0 * (far - least)).exp() - 0.01).max(0.0);
        if w == 0.0 { continue; }
        let (m, n) = [(0, 1), (0, 1), (0, 1), (2, 1), (1, 0)][(h[1] % 5) as usize];
        let along = |k: usize| JOINTS[k][0] * c[0] + JOINTS[k][1] * c[1] + JOINTS[k][2] * s.elev;
        let down = [m, n].map(|k: usize| (2.0 * cos * off(s, JOINTS[k], fall)).clamp(-1.0, 1.0));
        let (a, b) = (along(m), along(n));
        // edges are not ruled lines
        let ph = pair(h[2]).map(|v| 3.14 * v);
        let a = a + 0.9 * (b * 0.16 + ph[0]).sin() + 0.3 * (b * 0.55 + ph[1]).sin();
        let big = stack(h, STREAM + 8, [a, b], down, SPAN);
        let small = if big[1] > 0.0 { FINE * big[1] * stack(h, STREAM + 16, [a, b], down, [3.0, 14.0])[0] } else { 0.0 };
        sum += w;
        z += w * (big[0] + small);
    }
    z / sum
}

/// Long straight clefts along the joints, and grooves water has cut down the fall. Along the normal, m.
fn lines(s: &Site, seed: [u32; 4]) -> f32 {
    let mut z = 0.0;
    let down = s.down();
    let cos = 1.0 / (1.0 + s.slope() * s.slope()).sqrt();
    for (level, share) in [(18u32, 150u32), (20, 90)] {
        let (ci, cj) = s.cell(level);
        for k in 0..9u32 {
            let (x, y) = (ci.wrapping_add(k % 3).wrapping_sub(1), cj.wrapping_add(k / 3).wrapping_sub(1));
            let h = hash(seed, s.face, level, x, y, STREAM + 32 + level);
            if h[1] & 255 >= share { continue; }
            let d = shifted(s, s.from_cell(level, x, y), level, 0.12, h[0]);
            let cell = s.metric[0][0].hypot(s.metric[0][1]).min(s.metric[1][0].hypot(s.metric[1][1])) / (1u32 << (level - 18)) as f32;
            let r = (d[0] * d[0] + d[1] * d[1]) / (0.88 * cell).powi(2);
            if r >= 1.0 { continue; }
            let along = (1.0 - r) * (1.0 - r);
            let q = unit(h[2]);
            if level == 18 {
                let joint = JOINTS[(h[3] % 3) as usize];
                // a joint the slope lies in does not cut it
                let up = joint[2] - joint[0] * s.grad[0] - joint[1] * s.grad[1];
                let cuts = smooth(0.2, 0.6, (1.0 - (up * cos).powi(2)).max(0.0));
                let c = off(s, joint, d) / 0.45;
                z -= cuts * along * (0.2 + 1.3 * q * q) * (-c * c).exp();
            } else {
                let c = (d[0] * down[1] - d[1] * down[0]) / (0.3 + 0.4 * unit(h[3]));
                z -= along * (0.04 + 0.16 * q * q) * (-c * c).exp();
            }
        }
    }
    z
}

/// How well sheets part: 0.6 on hollow ground to 1.1 on strongly convex ground. Martel's
/// condition is curvature x stress > weight across the slope; 10 MPa and 26.5 kN/m3 assumed.
fn parting(s: &Site) -> f32 {
    let cos = 1.0 / (1.0 + s.slope() * s.slope()).sqrt();
    0.6 + 0.5 * smooth(-0.01, 0.03, -(s.curv[0] + s.curv[1]) - 0.0027 * cos)
}

fn raw(s: &Site, seed: [u32; 4]) -> f32 {
    // relief stands square to the slope; height is measured straight up
    (plates(s, seed) * parting(s) + lines(s, seed)) * (1.0 + s.slope() * s.slope()).sqrt()
}

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    // `zero_mean` moves the address only: the joint planes also need the height there
    let there = |p: &Site| {
        let [a, b] = [(p.i, s.i), (p.j, s.j)].map(|(p, s)| p.wrapping_sub(s) as i32 as f32 / (1u32 << (32 - site::COARSE)) as f32);
        let d = [a * s.metric[0][0] + b * s.metric[1][0], a * s.metric[0][1] + b * s.metric[1][1]];
        Site { elev: s.elev + s.grad[0] * d[0] + s.grad[1] * d[1], ..*p }
    };
    Relief { dh: zero_mean(s, |p| raw(&there(p), seed)), loose: 0.0, d50: 0.0 }
}

/// Bare granite between 24 and 65 degrees. Quartzite dip slopes are smooth because their beds lie in
/// the slope: they belong to `form-ledges`.
pub fn weight(s: &Site) -> f32 {
    if s.ground != Ground::Granite { return 0.0; }
    let t = s.slope();
    smooth(0.2, 0.6, s.rock) * smooth(0.45, 0.62, t) * (1.0 - smooth(1.6, 2.4, t))
}

#[cfg(test)]
mod tests {
    use super::*;
    use site::stats;
    const SEED: [u32; 4] = [11, 22, 33, 44];

    /// The survey's surface at `x`, `y` metres east and south of the window's corner: `v` holds 6 x 6
    /// control values of 32 m cells (rows run south), Catmull-Rom between them.
    fn coarse(v: &[f32; 36], x: f32, y: f32) -> f32 {
        let split = |p: f32| { let q = p / 32.0 + 1.5; (q.floor() as usize, q.fract()) };
        let w = |t: f32| [-0.5 * t + t * t - 0.5 * t * t * t, 1.0 - 2.5 * t * t + 1.5 * t * t * t,
            0.5 * t + 2.0 * t * t - 1.5 * t * t * t, -0.5 * t * t + 0.5 * t * t * t];
        let ((i, a), (j, b)) = (split(x), split(y));
        let (a, b) = (w(a), w(b));
        (0..16).map(|k| v[(j + k / 4 - 1) * 6 + i + k % 4 - 1] * a[k % 4] * b[k / 4]).sum()
    }
    /// 64 m of generated ground on the survey's surface, a height every metre as in the lidar.
    fn ground(v: &[f32; 36], place: u32) -> (Vec<f32>, Vec<f32>) {
        let (mut h, mut c) = (vec![0.0; 4096], vec![0.0; 4096]);
        for y in 0..64 { for x in 0..64 {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let z = coarse(v, px, py);
            let at = |a: f32, b: f32| coarse(v, (px + a).clamp(-16.0, 79.9), (py + b).clamp(-16.0, 79.9));
            let grad = [(at(1.0, 0.0) - at(-1.0, 0.0)) / 2.0, (at(0.0, -1.0) - at(0.0, 1.0)) / 2.0];
            let mut s = Site::flat(f64::from(px) + f64::from(place) * 640.0, 64.0 - f64::from(py), grad, Ground::Granite);
            s.curv = [(at(12.0, 0.0) + at(-12.0, 0.0) - 2.0 * z) / 144.0, (at(0.0, 12.0) + at(0.0, -12.0) - 2.0 * z) / 144.0];
            s.elev = z;
            s.rock = 1.0;
            let k = y * 64 + x;
            c[k] = z;
            h[k] = z + relief(&s, SEED).dh;
        } }
        (h, c)
    }
    /// Rms distance from the best plane in patches of 4 x 4 m, along the normal, sorted, m.
    fn quiet(h: &[f32]) -> Vec<f32> {
        let mut q: Vec<f32> = (0..256).map(|p| {
            let (px, py) = (p % 16 * 4, p / 16 * 4);
            let at = |k: usize| (h[(py + k / 4) * 64 + px + k % 4], (k % 4) as f32 - 1.5, (k / 4) as f32 - 1.5);
            let m = (0..16).map(|k| at(k).0).sum::<f32>() / 16.0;
            let gx = (0..16).map(|k| { let (z, x, _) = at(k); (z - m) * x }).sum::<f32>() / 20.0;
            let gy = (0..16).map(|k| { let (z, _, y) = at(k); (z - m) * y }).sum::<f32>() / 20.0;
            let e = (0..16).map(|k| { let (z, x, y) = at(k); (z - m - gx * x - gy * y).powi(2) }).sum::<f32>() / 16.0;
            (e / (1.0 + gx * gx + gy * gy)).sqrt()
        }).collect();
        q.sort_by(f32::total_cmp);
        q
    }
    /// Slope quantiles 0.1 to 0.99; relief off the survey's surface at 1, 2, 4, 8, 16 m; quiet
    /// quantiles 0.1, 0.5, 0.9; share of patches within 2, 4, 8 cm of a plane.
    fn numbers(v: &[f32; 36], places: std::ops::Range<u32>) -> [f32; 17] {
        let n = places.len() as f32;
        let mut m = [0.0; 17];
        for p in places {
            let (h, c) = ground(v, p);
            let d: Vec<f32> = h.iter().zip(&c).map(|(a, b)| a - b).collect();
            let q = quiet(&h);
            let share = |t: f32| q.iter().filter(|&&r| r < t).count() as f32 / 256.0;
            let mut all = stats::slopes(&h, 64, 1.0).to_vec();
            all.extend(&stats::octaves(&d, 64)[..5]);
            all.extend([q[25], q[127], q[229], share(0.02), share(0.04), share(0.08)]);
            for (a, b) in m.iter_mut().zip(all) { *a += b / n; }
        }
        m
    }

    /// Writes generated windows for the tuning script: SLABS_DIR holds V_*.txt control values.
    #[test]
    fn look() {
        let Ok(dir) = std::env::var("SLABS_DIR") else { return };
        let files: Vec<_> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().path())
            .filter(|f| f.file_name().unwrap().to_str().unwrap().starts_with("V_")).collect();
        std::thread::scope(|t| for part in files.chunks(files.len().div_ceil(4)) { t.spawn(move || for f in part {
            let name = f.file_name().unwrap().to_str().unwrap();
            let v: Vec<f32> = std::fs::read_to_string(f).unwrap().split_whitespace().map(|t| t.parse().unwrap()).collect();
            let v: [f32; 36] = v.try_into().unwrap();
            println!("{name} {:?}", numbers(&v, 0..3).map(|x| (x * 1000.0).round() / 1000.0));
            for p in 0..3 {
                let bytes: Vec<u8> = ground(&v, p).0.iter().flat_map(|x| x.to_le_bytes()).collect();
                std::fs::write(f.with_file_name(name.replace("V_", &format!("G{p}_")).replace(".txt", ".bin")), bytes).unwrap();
            }
        }); });
    }
}
