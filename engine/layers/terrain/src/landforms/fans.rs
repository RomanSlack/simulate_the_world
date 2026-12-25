//! Alluvial fans, 32 m to 0.5 m (form-fans, hash stream 13 x 256). Measurements, sources and limits:
//! `docs/research/landforms/fans.md`.
//!
//! Streaks laid along the fall sum to a smooth field of ridges and swales. The floors of its swales
//! are the channels: lines down the fan that fork, join and die out. What a channel cuts builds its
//! levees, so it hardly moves the mean of its cell. A field of blunt-nosed streaks lays young rough
//! lobes, rimmed by levees, beside older smooth ground.
#[cfg(not(feature = "in_crate"))]
#[path = "site.rs"]
mod site;
use site::{hash, zero_mean, Ground, Relief, Site};

const STREAM: u32 = 13 * 256;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn bell(t: f32) -> f32 { (-t * t).exp() }

/// A sum of streaks: value, slope and curvature across the fall, a second value drawn from the same
/// streaks. The values have a spread of about 1; slope and curvature are per `wide`.
struct Streaks { v: f32, slope: f32, bend: f32, w: f32 }

/// Four streaks per cell of `level`, `len` metres up the fall, `len * snout` down it and `wide` to
/// either side. `len` may not pass the cell's width, so 3 x 3 cells hold all that reach here.
fn streaks(s: &Site, seed: [u32; 4], stream: u32, level: u32, len: f32, wide: f32, snout: f32) -> Streaks {
    let (d, m) = (s.down(), s.metric);
    let k = (f64::from(site::COARSE) - f64::from(level)).exp2() as f32;
    let (ci, cj) = s.cell(level);
    let mut o = Streaks { v: 0.0, slope: 0.0, bend: 0.0, w: 0.0 };
    for b in 0..3u32 { for a in 0..3u32 {
        let (x, y) = (ci.wrapping_add(a).wrapping_sub(1), cj.wrapping_add(b).wrapping_sub(1));
        let c = s.from_cell(level, x, y);
        for w in hash(seed, s.face, level, x, y, STREAM + stream) {
            let u = |n: u32| ((w >> n & 255) as f32 + 0.5) / 256.0 - 0.5;
            let (p, q) = (u(0) * k, u(8) * k);
            let e = [c[0] - p * m[0][0] - q * m[1][0], c[1] - p * m[0][1] - q * m[1][1]];
            let (l, r) = ((e[0] * d[0] + e[1] * d[1]) / len, (e[1] * d[0] - e[0] * d[1]) / wide);
            let l = if l > 0.0 { l / snout } else { l };
            let t = 1.0 - l * l - r * r;
            if t > 0.0 {
                let h = 2.0 * u(16);
                o.v += h * t * t * t;
                o.slope -= h * 6.0 * t * t * r;
                o.bend += h * 6.0 * t * (4.0 * r * r - t);
                o.w += 2.0 * u(24) * t * t * t;
            }
        }
    } }
    // Mean square of the sum: density x integral of t^6 over the streak (pi/7) x mean of h^2 (1/3).
    let cell = (m[0][0] * m[1][1] - m[0][1] * m[1][0]).abs() * k * k;
    let n = (cell * 21.0 / (4.0 * std::f32::consts::PI * len * wide * 0.5 * (1.0 + snout))).sqrt();
    Streaks { v: o.v * n, slope: o.slope * n, bend: o.bend * n, w: o.w * n }
}

/// Fainter where the fan flattens: relief goes with the square root of the slope (1 at 7 degrees).
fn strength(s: &Site) -> f32 { (s.slope() / 0.123).clamp(0.0, 2.0).sqrt() }

/// 0 on old smooth ground, 1 on a young lobe, and the levee along the lobe's rim, m.
fn lobes(s: &Site, seed: [u32; 4]) -> (f32, f32) {
    let v = streaks(s, seed, 0, 17, 64.0, 22.0, 0.4).v;
    let t = (v - 0.3) / 0.45;
    (smooth(-0.3, 1.0, t), 0.10 * (bell((t - 0.5) / 0.4) - 0.5 * bell((t + 0.4) / 0.4) - 0.5 * bell((t - 1.4) / 0.4)))
}

fn channels(s: &Site, seed: [u32; 4], sway: f32) -> f32 {
    const WIDE: f32 = 16.0;
    let f = streaks(s, seed, 1, 17, 64.0, WIDE, 1.0);
    // The floor of a swale: slope across the fall is nil and the ground bends up on both sides.
    let there = smooth(0.8, 4.0, f.bend);
    let t = WIDE * f.slope / f.bend.max(0.8) + sway;
    // Cut and narrow where the water runs now, shallow and wide where it left.
    let live = smooth(0.0, 1.8, f.w);
    let (depth, half) = (0.14 + 0.70 * live, 4.0 - 1.6 * live);
    let (out, wide) = (half * 2.3, half * 1.2);
    let levee = depth * half / (2.0 * wide);
    0.13 * f.v + there * (levee * (bell((t - out) / wide) + bell((t + out) / wide)) - depth * bell(t / half))
}

fn coarse(s: &Site, seed: [u32; 4]) -> f32 {
    let (young, rim) = lobes(s, seed);
    let bars = streaks(s, seed, 2, 19, 16.0, 6.5, 1.0);
    rim + channels(s, seed, 1.3 * bars.w) + (0.06 + 0.05 * young) * bars.v
}

/// Relief of an alluvial fan, 32 m to 0.5 m.
pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    let (young, _) = lobes(s, seed);
    let fine = (0.017 + 0.016 * young) * streaks(s, seed, 3, 21, 4.0, 2.6, 1.0).v
        + (0.007 + 0.006 * young) * streaks(s, seed, 4, 23, 1.0, 0.8, 1.0).v;
    Relief { dh: strength(s) * (zero_mean(s, |p| coarse(p, seed)) + fine), loose: 0.0, d50: 0.0 }
}

/// How much a place belongs to a fan: gravel ground that falls 1.5 to 12 degrees.
pub fn weight(s: &Site) -> f32 {
    let g = match s.ground { Ground::Alluvium => 1.0, Ground::Colluvium => 0.4, _ => 0.0 };
    g * smooth(0.02, 0.05, s.slope()) * (1.0 - smooth(0.16, 0.24, s.slope())) * (1.0 - s.rock.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: [u32; 4] = [11, 22, 33, 44];

    /// `FANS_IN` holds n x n records (gradient east, north) as f32, 0.5 m apart, rows running south
    /// from the point (`FANS_X`, `FANS_Y`); writes dh to `FANS_OUT`. For the hillshades.
    #[test]
    #[ignore]
    fn dump() {
        let v = |k: &str| std::env::var(k).unwrap();
        let (x0, y0): (f64, f64) = (v("FANS_X").parse().unwrap(), v("FANS_Y").parse().unwrap());
        let g: Vec<f32> = std::fs::read(v("FANS_IN")).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        let n = (g.len() / 2).isqrt();
        let mut out = vec![0f32; n * n];
        let rows = n.div_ceil(4);
        std::thread::scope(|t| for (k, part) in out.chunks_mut(rows * n).enumerate() {
            let g = &g;
            t.spawn(move || for (c, o) in part.iter_mut().enumerate() {
                let (x, y) = (c % n, c / n + k * rows);
                let at = |a: f64| (a + 0.5) * 0.5;
                let i = (y * n + x) * 2;
                *o = relief(&Site::flat(x0 + at(x as f64), y0 - at(y as f64), [g[i], g[i + 1]], Ground::Alluvium), SEED).dh;
            });
        });
        std::fs::write(v("FANS_OUT"), out.iter().flat_map(|f| f.to_le_bytes()).collect::<Vec<_>>()).unwrap();
    }
}
