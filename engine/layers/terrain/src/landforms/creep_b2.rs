//! Soil-mantled slopes from 32 m down to 0.5 m, as one noise steered by the fall line (rival of `creep.rs`).
//!
//! Five octaves of gradient noise. The random gradient at every lattice point is stretched across the fall
//! and shortened down it, so relief lies in ribs and swales down the slope, round on level ground, without
//! turning the lattice itself (which would tear where the fall bends). One slow field makes places
//! rough or smooth in all octaves at once: that is what the lidar shows (correlation 0.8 to 0.98 between
//! octaves). Amplitudes are fitted, see docs/research/landforms/creep_b2.md.
#![allow(dead_code)]
#[cfg(not(feature = "in_crate"))]
#[path = "site.rs"]
mod site;
use site::{Ground, Relief, Site, hash, unit, zero_mean};

const STREAM: u32 = 43 * 256;
/// Wavelength of an octave in lattice steps (crest to crest, where the spectrum peaks).
const WAVE: f32 = 1.6;
/// RMS height of the octaves of levels 18 to 22 on a steep, straight, west-facing slope, m. Fitted.
pub const RMS: [f32; 5] = [0.92, 0.11, 0.055, 0.03, 0.018];
/// Gradient stretch across and down the fall on steep ground. Fitted.
pub const ACROSS: f32 = 1.4;
pub const DOWN: f32 = 0.4;
/// Spread of the roughness between places, natural log. Fitted.
pub const SPREAD: f32 = 0.5;
/// Half the distance the two long octaves are drawn out down the fall, lattice steps. Fitted.
pub const LONG: f32 = 0.4;
/// Share of the three long octaves that is folded: narrow hollows between broad noses. Fitted.
pub const FOLD: f32 = 0.35;

/// The lattice points (middles of the cells of `level`) around the place: words, metres from the point,
/// weight. Shifting the address by half a cell finds the four nearest without a float.
fn corners(s: &Site, seed: [u32; 4], level: u32, k: u32) -> [([u32; 4], [f32; 2], f32); 4] {
    let half = 1u32 << (31 - level);
    let p = Site { i: s.i.wrapping_sub(half), j: s.j.wrapping_sub(half), ..*s };
    let (ci, cj) = p.cell(level);
    let q = p.uv(level).map(|t| t * t * t * (t * (6.0 * t - 15.0) + 10.0));
    std::array::from_fn(|n| {
        let (a, b) = (n as u32 & 1, n as u32 >> 1);
        // Past the last cell of a face comes the first: both sides of the seam must ask for the same point.
        let (x, y) = ((ci + a) & ((1 << level) - 1), (cj + b) & ((1 << level) - 1));
        let w = if a == 0 { 1.0 - q[0] } else { q[0] } * if b == 0 { 1.0 - q[1] } else { q[1] };
        (hash(seed, s.face, level, x, y, STREAM + k), s.from_cell(level, x, y), w)
    })
}

/// Logarithm of the local roughness over the fitted median: normal, spread 1, about 60 m across.
fn patch(s: &Site, seed: [u32; 4]) -> f32 {
    let (mut v, mut n) = (0.0, 0.0);
    for (w, _, a) in corners(s, seed, 17, 0) {
        // Sum of four uniform words: near enough to normal, never beyond 3.5.
        v += a * (w.iter().map(|&x| unit(x)).sum::<f32>() - 2.0) * 3f32.sqrt();
        n += a * a;
    }
    (v / n.sqrt()).clamp(-2.0, 2.0)
}

/// Share of the steep-slope relief here, from the coarse fields.
fn law(s: &Site) -> f32 {
    let north = if s.slope() < 1e-6 { 0.0 } else { -s.grad[1] / s.slope() };
    let bend = 18.0 * s.curv[1].clamp(-0.03, 0.03) + 50.0 * s.curv[0].abs().min(0.02);
    (0.2 + 0.8 * (1.0 - (-s.slope() / 0.06).exp())) * (0.1 * north + bend).exp()
}

/// One octave: gradient noise of spread 1 whose lattice gradients are turned by the fall. `m` is the
/// symmetric matrix that stretches them (across: more, down: less), in metres.
fn octave(s: &Site, seed: [u32; 4], level: u32, m: [f32; 3]) -> f32 {
    let mut n = 0.0;
    for (w, p, q) in corners(s, seed, level, 1) {
        n += q * ((m[0] * p[0] + m[1] * p[1]) * (unit(w[0]) - 0.5) + (m[1] * p[0] + m[2] * p[1]) * (unit(w[1]) - 0.5));
    }
    n / (s.width(level) * 0.0868)
}

/// Height before the cell mean is taken out. `half`: wavelength of which the finest page at the place
/// holds half the power (band-30-10's rule), m.
pub fn raw_over(s: &Site, seed: [u32; 4], half: f32) -> f32 {
    let steep = 1.0 - (-s.slope() / 0.12).exp();
    let (a, b, d) = (1.0 + (ACROSS - 1.0) * steep, 1.0 + (DOWN - 1.0) * steep, s.down());
    let m = [a + (b - a) * d[0] * d[0], (b - a) * d[0] * d[1], a + (b - a) * d[1] * d[1]];
    // Level-32 steps per metre down the fall.
    let [e, g] = s.metric;
    let det = (e[0] * g[1] - e[1] * g[0]) / 16384.0;
    let step = [(d[0] * g[1] - d[1] * g[0]) / det, (d[1] * e[0] - d[0] * e[1]) / det];
    let rough = (SPREAD * patch(s, seed)).exp();
    let mut h = 0.0;
    for (k, rms) in RMS.iter().enumerate() {
        let level = 18 + k as u32;
        let cell = s.width(level);
        let mut n;
        if k < 2 {
            // The long octaves are drawn out: the mean of two places up and down the fall.
            let t = LONG * steep * cell;
            let (x, y) = ((t * step[0]) as i32, (t * step[1]) as i32);
            let at = |x: i32, y: i32| Site { i: s.i.wrapping_add_signed(x), j: s.j.wrapping_add_signed(y), ..*s };
            n = (octave(&at(x, y), seed, level, m) + octave(&at(-x, -y), seed, level, m)) * (0.5 + 0.12 * steep);
        } else {
            n = octave(s, seed, level, m);
        }
        // |n| has its creases in the hollows; 0.8 is its mean, 1.6 brings its spread back to 1.
        if k < 3 { n += FOLD * (1.6 * ((n * n + 0.02).sqrt() - 0.8) - n); }
        let r = WAVE * cell / half;
        h += rms * n / (1.0 + r * r * r * r).sqrt();
    }
    h * law(s) * rough
}

/// Height before the cell mean is taken out, m, where the survey's 30 m radar pages are the finest.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { raw_over(s, seed, 80.0) }

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose: 0.0, d50: 0.0 }
}

/// Soil and loose ground, not bare rock, up to the angle where soil no longer holds.
pub fn weight(s: &Site) -> f32 {
    let up = |a: f32, b: f32, x: f32| { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
    let kind = match s.ground { Ground::Playa | Ground::Sand => 0.0, Ground::Alluvium | Ground::LakeBeds => 0.6, _ => 1.0 };
    kind * up(0.02, 0.12, s.slope()) * (1.0 - up(0.78, 1.0, s.slope())) * (1.0 - up(0.05, 0.2, s.rock))
}
