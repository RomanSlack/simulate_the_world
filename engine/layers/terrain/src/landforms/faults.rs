//! Fault scarps along mapped traces (form-faults, stream 22). Sources, measurements and misses:
//! `docs/research/landforms/faults.md`.
//!
//! `Site` does not know where a fault runs, so the traces are an argument: [`Line`]s of vertices on the
//! FOOT of a scarp. The 30 m survey holds each scarp smeared out; this adds the difference between the
//! scarp as it stands (a face at the angle of repose, rounded by soil creep) and its smeared image.
//! Several lines near a place add up, as their offsets do.

mod site;
use site::{hash, unit, zero_mean, Ground, Relief, Site};

const STREAM: u32 = 22 * 256;
/// Steepest total slope of the face, rise over run: 35 degrees (derived, dry gravel; the natural fit
/// windows have medians of 0.56, Nephi, and 0.8, Bells Canyon).
const FACE: f32 = 0.70;
/// Wavelength of which 30 m radar pages hold half the power, m (band-30-10, measured).
pub const HALF: f32 = 80.0;
/// No line is felt beyond this distance, m.
pub const REACH: f32 = 90.0;

/// A point on the foot of a scarp. Walking the line, the dropped side is on the right.
#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    /// Address at level 32.
    pub i: u32,
    pub j: u32,
    /// Vertical offset of the ground, m. Must be 0 at both ends of a line.
    pub offset: f32,
    /// Diffusivity times age, m2: how far soil creep has rounded the edges. See [`KT`].
    pub kt: f32,
}
pub type Line<'a> = &'a [Vertex];

/// Rounding measured on natural scarps 8 to 35 m high (fit windows, standard deviation 4 m, 2 kt = s2).
/// With 1.1 m2 per 1,000 years (Hanks and others 1984) it is 7,300 years, the mean age of a scarp
/// that grew in many earthquakes since Lake Bonneville.
pub const KT: f32 = 8.0;

/// Offset of ground of a kind, m: the slip rate, 1.3 m per 1,000 years, times the age of the ground
/// (estimate; Little Cottonwood till stands 20 to 35 m high in lidar). For the table maker, where the
/// survey cannot say.
pub fn offset(ground: Ground) -> f32 {
    1.3 * match ground {
        Ground::Till | Ground::LakeBeds => 16.0,
        Ground::Colluvium => 8.0,
        Ground::Alluvium => 4.0,
        _ => 0.0, // on rock the fault is the mountain front itself
    }
}

/// What one line says about a place.
struct Near {
    /// Metres from the foot, positive on the dropped side.
    across: f32,
    offset: f32,
    kt: f32,
}

/// Nearest point of a line. Continuous: distance is, and offset and kt run without steps along it.
fn near(s: &Site, line: Line) -> Option<Near> {
    let at = |v: &Vertex| {
        let c = |a: u32, b: u32| a.wrapping_sub(b) as i32 as f32 / 16384.0;
        let (a, b) = (c(v.i, s.i), c(v.j, s.j));
        let m = s.metric;
        [a * m[0][0] + b * m[1][0], a * m[0][1] + b * m[1][1]]
    };
    let (mut best, mut out, mut side) = (REACH * REACH, None, 0.0);
    for w in line.windows(2) {
        let (p, q) = (at(&w[0]), at(&w[1]));
        let e = [q[0] - p[0], q[1] - p[1]];
        let l2 = (e[0] * e[0] + e[1] * e[1]).max(1e-6);
        let t = (-(p[0] * e[0] + p[1] * e[1]) / l2).clamp(0.0, 1.0);
        let d = [p[0] + t * e[0], p[1] + t * e[1]];
        let d2 = d[0] * d[0] + d[1] * d[1];
        // Side of the line, as a sine. At a shared corner the segment seen less from its end decides.
        let c = (e[0] * d[1] - e[1] * d[0]) / (l2 * d2.max(1e-12)).sqrt();
        if d2 < best * 0.999_99 || (d2 < best * 1.000_01 && c.abs() > f32::abs(side)) {
            best = d2.min(best);
            side = c;
            let mix = |a: f32, b: f32| a + (b - a) * t;
            out = Some(Near {
                across: d2.sqrt() * if c < 0.0 { -1.0 } else { 1.0 },
                offset: mix(w[0].offset, w[1].offset),
                kt: mix(w[0].kt, w[1].kt),
            });
        }
    }
    out
}

/// Integral of the normal distribution with standard deviation `s` (Abramowitz and Stegun 26.2.16).
fn soft(u: f32, s: f32) -> f32 {
    let x = u.abs() / s;
    let g = 0.398_942_3 * (-0.5 * x * x).exp();
    let t = 1.0 / (1.0 + 0.332_67 * x);
    let tail = g * t * (0.436_183_6 + t * (-0.120_167_6 + t * 0.937_298));
    s * (g - x * tail) + u.max(0.0)
}

/// Drop from 0 above to 1 below at `x` metres from the foot, of a face `l` metres wide.
fn drop(x: f32, l: f32, s: f32) -> f32 { (soft(x + l, s) - soft(x, s)) / l }

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Run of the face, m. `slope` is the slope the scarp was laid on.
fn run(offset: f32) -> f32 { (offset / FACE).max(1.0) }

/// Gullies on the face: about one every 24 m, 0.4 to 0.8 m deep on a 20 m scarp (measured). m, 0 or less.
fn gullies(s: &Site, seed: [u32; 4]) -> f32 {
    let d = s.down();
    let reach = 1.2 * s.width(19);
    let mut h = 0.0f32;
    for (ci, cj) in s.around(19) {
        let r = hash(seed, s.face, 19, ci, cj, STREAM);
        if r[0] > u32::MAX / 10 * 3 { continue; }
        let (a, b) = (0.3 * (unit(r[1]) - 0.5), 0.3 * (unit(r[2]) - 0.5));
        let p = s.from_cell(19, ci, cj);
        let p = [p[0] - a * s.metric[0][0] - b * s.metric[1][0], p[1] - a * s.metric[0][1] - b * s.metric[1][1]];
        let (u, v) = (p[0] * d[0] + p[1] * d[1], p[0] * d[1] - p[1] * d[0]);
        let f = (1.0 - (u * u + v * v) / (reach * reach)).max(0.0);
        let wide = 2.5 + 2.5 * unit(r[3]);
        h -= f * f * (0.5 + unit(r[3])) / (1.0 + (v / wide).powi(2));
    }
    h
}

/// Height the scarps add, before the mean of the cell is taken out. `half`: the wavelength of which the
/// finest page here holds half the power ([`HALF`] outside the lidar, 3 m inside, where this goes quiet).
pub fn raw_at(s: &Site, lines: &[Line], half: f32, seed: [u32; 4]) -> f32 {
    let mut h = 0.0;
    let mut face = 0.0f32;
    let blur = half * 0.1325; // Gaussian page: exp(-(2 pi s / half)^2) = 1/2
    for n in lines.iter().filter_map(|l| near(s, l)) {
        let (l, own) = (run(n.offset), (2.0 * n.kt).max(0.25));
        let fade = 1.0 - smooth(0.6 * REACH, REACH, n.across.abs());
        h -= fade * n.offset * (drop(n.across, l, own.sqrt()) - drop(n.across, l, (own + blur * blur).sqrt()));
        // depth of the gullies: 3% of the scarp, strongest half way up
        let x = (n.across + 0.5 * l) / (0.5 * l + 2.0);
        face += 0.03 * n.offset * (1.0 - x * x).max(0.0);
    }
    if face > 0.0 {
        let r = 24.0 / half;
        h += face * gullies(s, seed) / (1.0 + r * r * r * r).sqrt();
    }
    h
}

/// How much fault scarps belong here: 1 near a line with an offset, 0 beyond its reach.
pub fn weight_at(s: &Site, lines: &[Line]) -> f32 {
    lines.iter().filter_map(|l| near(s, l))
        .map(|n| (1.0 - smooth(0.6 * REACH, REACH, n.across.abs())) * smooth(0.0, 0.5, n.offset))
        .fold(0.0, f32::max)
}

pub fn relief_at(s: &Site, lines: &[Line], half: f32, seed: [u32; 4]) -> Relief {
    // Fallen soil at the foot (estimate): a tenth of the offset, 1.5 m at most.
    let loose = lines.iter().filter_map(|l| near(s, l))
        .map(|n| (0.1 * n.offset).min(1.5) * (1.0 - (n.across / 12.0).powi(2)).max(0.0)).fold(0.0, f32::max);
    Relief { dh: zero_mean(s, |p| raw_at(p, lines, half, seed)), loose, d50: 0.0 }
}

/// The shared signatures. A place that knows no trace has no scarp.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { raw_at(s, &[], HALF, seed) }
pub fn weight(s: &Site) -> f32 { weight_at(s, &[]) }
pub fn relief(s: &Site, seed: [u32; 4]) -> Relief { relief_at(s, &[], HALF, seed) }

#[cfg(test)]
mod tests {
    use super::*;
    use site::stats;
    const SEED: [u32; 4] = [7, 11, 13, 17];

    fn v(x: f64, y: f64, offset: f32) -> Vertex {
        let s = Site::flat(x, y, [0.1, 0.0], Ground::Till);
        Vertex { i: s.i, j: s.j, offset, kt: KT }
    }
    /// A foot running north at x = 0 with a bend; the ground falls west, so it is walked southward.
    fn bent(h: f32) -> Vec<Vertex> {
        vec![v(0.0, 400.0, 0.0), v(0.0, 330.0, h), v(6.0, 60.0, h), v(-10.0, 0.0, h), v(0.0, -300.0, h), v(0.0, -400.0, 0.0)]
    }

    #[test]
    fn dropped_side_is_on_the_right_and_the_step_has_its_height() {
        let l = bent(12.0);
        let at = |x: f64| raw_at(&Site::flat(x, 200.0, [0.1, 0.0], Ground::Till), &[&l], 1e5, SEED);
        // With an endless blur the smeared image is flat, so the whole step is added.
        let step = at(45.0) - at(-45.0);
        assert!((step - 12.0).abs() < 0.8, "{step}");
    }
    #[test]
    fn inside_the_lidar_it_is_quiet() {
        let l = bent(20.0);
        for k in 0..400 {
            let s = Site::flat(f64::from(k) * 0.25 - 50.0, 100.0, [0.3, 0.0], Ground::Till);
            let h = raw_at(&s, &[&l], 3.0, SEED);
            assert!(h.abs() < 0.03, "{h}");
        }
    }
    #[test]
    fn no_steps_across_bends_and_ends_and_same_bits() {
        let l = bent(20.0);
        for y in [-399.0, -310.0, -3.0, 0.0, 2.0, 31.99, 58.0, 61.0, 331.0, 399.0] {
            let mut last: Option<f32> = None;
            for k in 0..7200 {
                let s = Site::flat(f64::from(k) * 0.025 - 90.0, y, [0.3, 0.0], Ground::Till);
                let h = raw_at(&s, &[&l], HALF, SEED);
                assert_eq!(h.to_bits(), raw_at(&s, &[&l], HALF, SEED).to_bits());
                if let Some(p) = last { assert!((h - p).abs() < 0.04f32, "{y} {k}: {p} {h}"); }
                last = Some(h);
            }
        }
        for x in [-30.0, -9.0, -2.0, 5.0, 20.0] {
            let mut last: Option<f32> = None;
            for k in 0..34000 {
                let h = raw_at(&Site::flat(x, f64::from(k) * 0.025 - 425.0, [0.3, 0.0], Ground::Till), &[&l], HALF, SEED);
                if let Some(p) = last { assert!((h - p).abs() < 0.04f32, "{x} {k}: {p} {h}"); }
                last = Some(h);
            }
        }
    }
    #[test]
    fn mean_is_kept() {
        let l = bent(8.0);
        for c in -2..2 {
            let mut m = 0.0;
            for k in 0..4096 {
                let (x, y) = ((k % 64) as f64 * 0.5 + 0.25 + f64::from(c) * 32.0, (k / 64) as f64 * 0.5 + 100.25);
                m += relief_at(&Site::flat(x, y - 4.0, [0.2, 0.0], Ground::Till), &[&l], HALF, SEED).dh / 4096.0;
            }
            assert!(m.abs() < 0.05, "{c}: {m}");
        }
    }
    #[test]
    fn soft_is_the_integral_of_the_normal_distribution() {
        assert!((soft(0.0, 2.0) - 0.797_885).abs() < 1e-4);
        assert!((soft(3.0, 2.0) - 3.058_61).abs() < 2e-3);
        assert!((soft(-3.0, 2.0) - 0.058_61).abs() < 2e-3);
    }

    /// Lays the scarps on a smeared lidar window. FAULTS_DIR: a folder written by tools/faults/table.py.
    #[test]
    #[ignore = "needs a lidar window"]
    fn window() {
        let dir = std::env::var("FAULTS_DIR").unwrap();
        let read = |n: &str| -> Vec<f32> { std::fs::read(format!("{dir}/{n}")).unwrap()
            .chunks(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect() };
        let (t, c) = (read("truth.f32"), read("coarse.f32"));
        let n = t.len().isqrt();
        let text = std::fs::read_to_string(format!("{dir}/lines.txt")).unwrap();
        let lines: Vec<Vec<Vertex>> = text.split("\n\n").map(|b| b.lines().filter_map(|l| {
            let w: Vec<f64> = l.split_whitespace().map(|w| w.parse().unwrap()).collect();
            (w.len() == 4).then(|| Vertex { kt: w[3] as f32, ..v(w[0], w[1], w[2] as f32) })
        }).collect()).filter(|l: &Vec<Vertex>| l.iter().any(|v| v.offset > 0.0)).collect();
        let refs: Vec<Line> = lines.iter().map(|l| &l[..]).collect();
        let (mut zero, mut full, mut near) = (c.clone(), c.clone(), vec![0.0f32; n * n]);
        for y in 0..n { for x in 0..n {
            let q = |x: usize, y: usize| c[y.min(n - 1) * n + x.min(n - 1)];
            let g = [(q(x + 4, y) - q(x.saturating_sub(4), y)) / 8.0, (q(x, y + 4) - q(x, y.saturating_sub(4))) / 8.0];
            let s = Site { elev: q(x, y), ..Site::flat(x as f64 + 0.5, y as f64 + 0.5, g, Ground::Till) };
            near[y * n + x] = weight_at(&s, &refs);
            if near[y * n + x] > 0.0 {
                full[y * n + x] += raw_at(&s, &refs, HALF, SEED);
            }
        } }
        // `zero_mean` for a whole grid: each 32 m cell's mean taken once, over all its points.
        for y in 0..n / 32 * 32 { for x in 0..n / 32 * 32 {
            let (cx, cy) = (x / 32 * 32, y / 32 * 32);
            if x == cx && y == cy {
                let m: f32 = (0..1024).map(|k| (cy + k / 32) * n + cx + k % 32).map(|k| full[k] - c[k]).sum::<f32>() / 1024.0;
                let k = |t: usize| { let t = (t as f32 + 0.5) / 32.0; 30.0 * t * t * (1.0 - t) * (1.0 - t) };
                for b in 0..32 { for a in 0..32 { zero[(cy + b) * n + cx + a] = full[(cy + b) * n + cx + a] - m * k(a) * k(b); } }
            }
        } }
        let put = |n: &str, h: &[f32]| std::fs::write(format!("{dir}/{n}"), h.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        put("zero.f32", &zero); put("full.f32", &full); put("near.f32", &near);
        for (name, h) in [("lidar", &t), ("coarse", &c), ("zero mean", &zero), ("full", &full)] {
            let d: Vec<f32> = h.iter().zip(&c).map(|(a, b)| a - b).collect();
            println!("{name:10} slopes {:.1?} octaves over coarse {:.3?}", stats::slopes(h, n, 1.0), &stats::octaves(&d, n)[..6]);
        }
    }
}
