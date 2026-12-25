//! Ridge crests from 32 m down to 2 m (stream 11, docs/research/landforms/crests.md).
//!
//! The coarse surface rounds a crest into a parabola about 30 m wide. The real one is two straight
//! flanks that meet in a small round: this file puts that section back, lets the crest line wander, and
//! breaks it into blocks along the joints. All sizes follow from the coarse curvature, because the flank
//! slope does (lidar: slope = 14 to 15 m times curvature), and steeper flanks have sharper, rougher crests.
#[cfg_attr(not(test), allow(unused_imports))]
mod site;
use site::*;

const STREAM: u32 = 11 * 256;
/// Half width of the coarse parabola, m (measured: median flank slope over curvature).
const HALF: f32 = 16.0;
/// Where the crest ends, m from its line.
const REACH: f32 = 28.0;
/// Bedding strike on the Wasatch front, azimuth 70.1 degrees (scout-fracture): blocks lie along it and,
/// every other level, square to it. (east, north).
const STRIKE: [f32; 2] = [0.940_3, 0.340_4];

/// The coarse crest nearest to a place, from the second-order surface around it.
#[derive(Clone, Copy, Debug)]
pub struct Crest {
    /// Curvature across the crest, 1/m, positive.
    pub k: f32,
    /// Unit vector (east, north) across the crest; its sign does not matter.
    pub n: [f32; 2],
    /// Metres along `n` from the place to the crest line.
    pub to: f32,
}

/// `twist`: mixed second derivative along the fall and along (-down.y, down.x), 1/m.
pub fn crest(s: &Site, twist: f32) -> Crest {
    let (d, [a, c]) = (s.down(), s.curv);
    let half = ((a - c) * 0.5).hypot(twist);
    let k = half - (a + c) * 0.5;
    let phi = 0.5 * (2.0 * twist).atan2(a - c) + std::f32::consts::FRAC_PI_2;
    let (y, x) = phi.sin_cos();
    let n = [x * d[0] - y * d[1], x * d[1] + y * d[0]];
    Crest { k, n, to: -s.slope() * x / k.max(1e-4) }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Blocks (sharp steps on rock) or lumps (soil): height and sideways shift, each about 1 rms in all.
/// 4 levels of 9 cells: 36 hashes, 36 exponentials.
fn blocks(s: &Site, seed: [u32; 4], hard: f32) -> (f32, [f32; 2]) {
    let edge = 3.0 + 11.0 * hard;
    let (mut h, mut w) = (0.0, [0.0; 2]);
    for (o, level) in [19u32, 20, 21, 22].into_iter().enumerate() {
        let size = s.metric[0][0].hypot(s.metric[0][1]) / (1u32 << (level - COARSE)) as f32;
        let along = if o % 2 == 0 { STRIKE } else { [-STRIKE[1], STRIKE[0]] };
        let (mut sum, mut v) = (0.05, [0.0f32; 3]);
        for (ci, cj) in s.around(level) {
            let r = hash(seed, s.face, level, ci, cj, STREAM);
            let p = s.from_cell(level, ci, cj);
            let x = p[0] / size - 0.5 * (unit(r[0]) - 0.5);
            let y = p[1] / size - 0.5 * (unit(r[1]) - 0.5);
            // blocks 1.5 times longer along the joint; nothing reaches past 1.25 cells
            let (l, q) = ((x * along[0] + y * along[1]) / 1.5, x * along[1] - y * along[0]);
            let d2 = l * l + q * q;
            let t = 1.0 - d2 / 0.69;
            if t > 0.0 {
                let g = t * t * (-edge * d2).exp();
                sum += g;
                let u = |b: u32| (b & 0xffff) as f32 / 32_768.0 - 1.0;
                v[0] += g * u(r[2]);
                v[1] += g * u(r[2] >> 16);
                v[2] += g * u(r[3]);
            }
        }
        h += HEIGHT[o] * v[0] / sum;
        w[0] += SHIFT_M[o] * v[1] / sum;
        w[1] += SHIFT_M[o] * v[2] / sum;
    }
    (h, w)
}
/// Per level 19 to 22: metres of height at a flank slope of 1, and metres of sideways shift.
const HEIGHT: [f32; 4] = [1.8, 1.35, 0.8, 0.45];
const SHIFT_M: [f32; 4] = [5.5, 2.5, 1.2, 0.6];

/// Height added, m, before the mean of the level-18 cell is taken out.
pub fn raw_at(s: &Site, c: Crest, seed: [u32; 4]) -> f32 {
    let near = 1.0 - (c.to / REACH).powi(2);
    if c.k < 0.003 || near <= 0.0 { return 0.0; }
    let slope = (HALF * c.k).min(1.6);
    let hard = 0.5 * (s.rock + smooth(0.4, 0.9, slope));
    let (h, w) = blocks(s, seed, hard);
    // The parabola goes, two flanks with a round top of radius `r` come. It ends smoothly at HALF.
    let inside = (1.0 - (c.to / HALF).powi(2)).max(0.0);
    let e = c.to + (w[0] * c.n[0] + w[1] * c.n[1]) * inside * inside;
    let soft = if s.ground == Ground::Shale { 1.5 } else { 1.0 };
    let r = (soft * 0.95 * slope.powf(-1.2)).clamp(0.5, 6.0);
    let lift = if inside > 0.0 { (c.to * c.to + HALF * HALF) / (2.0 * HALF) - e.hypot(r) } else { 0.0 };
    let far = HALF.hypot(r);
    let edge = HALF - far;
    let lift = if inside > 0.0 { lift - edge * (1.0 - inside) } else { 0.0 };
    // What the crest gains the flanks give: the area of the lift goes into a wide shallow lobe, so little
    // is left for the mean per cell to correct.
    let area = HALF * HALF * 4.0 / 3.0 - HALF * far - r * r * (HALF / r).asinh() - edge * HALF * 2.0 / 3.0;
    slope * (lift - area / (REACH * 16.0 / 15.0) * near * near) + h * slope.powf(1.2) * near * near
}

pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { raw_at(s, crest(s, 0.0), seed) }

/// How much this place is a crest: coarse curvature over about 1/100 m and within 28 m of the line.
pub fn weight(s: &Site) -> f32 { weight_at(crest(s, 0.0)) }
pub fn weight_at(c: Crest) -> f32 { smooth(0.006, 0.015, c.k) * (1.0 - smooth(20.0, REACH, c.to.abs())) }

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| weight(p) * raw(p, seed)), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `crests_check.py` feeds the coarse surface of real lidar windows through the generator:
    /// records of 10 f32 (x, y, grad e, grad n, along, across, twist, elev, rock, 0) in, weight * raw out.
    #[test]
    fn grid_from_file() {
        let Ok(path) = std::env::var("STW_CRESTS_IN") else { return };
        let b = std::fs::read(&path).unwrap();
        let f: Vec<f32> = b.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
        let t = std::time::Instant::now();
        let out: Vec<u8> = f.chunks_exact(10).flat_map(|v| {
            let mut s = Site::flat(v[0].into(), v[1].into(), [v[2], v[3]], Ground::Quartzite);
            (s.curv, s.elev, s.rock) = ([v[4], v[5]], v[7], v[8]);
            let c = crest(&s, v[6]);
            (weight_at(c) * raw_at(&s, c, [1, 2, 3, 4])).to_le_bytes()
        }).collect();
        println!("{:.0} ns per call", t.elapsed().as_nanos() as f64 / (f.len() / 10) as f64);
        std::fs::write(path + ".out", out).unwrap();
    }
}
