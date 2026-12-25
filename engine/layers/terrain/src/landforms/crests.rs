//! Ridge crests from 32 m down to 2 m (stream 11, docs/research/landforms/crests.md).
//!
//! 32 m cell means round a crest off over about 29 m to either side. The real one is two straight flanks
//! that meet in a small round: this file puts that section back, lets the crest line wander, and breaks
//! it into blocks along the joints. All sizes follow from the flank slope, which the coarse curvature
//! gives (lidar: slope = 14.5 m times curvature): steeper flanks have sharper and rougher crests.
#![allow(clippy::approx_constant, clippy::inconsistent_digit_grouping, clippy::manual_is_multiple_of, clippy::manual_range_contains, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]
#[cfg_attr(not(test), allow(unused_imports))]
use super::site;
use site::*;

const STREAM: u32 = 11 * 256;
/// How far from the line the coarse surface is bent, m.
const WIDE: f32 = 34.0;
/// The same for the curvature in `Site`, which form-place takes over 16 m cells with a (1 2 1) filter.
const SEEN: f32 = 47.0;
/// Bedding strike on the Wasatch front, azimuth 70.1 degrees (scout-fracture): blocks lie along it and,
/// every other level, square to it. (east, north).
const STRIKE: [f32; 2] = [0.940_3, 0.340_4];

/// The coarse crest nearest to a place, from the second-order surface around it.
#[derive(Clone, Copy, Debug)]
pub struct Crest {
    /// Slope of the flanks, rise over run.
    pub slope: f32,
    /// Unit vector (east, north) across the crest; its sign does not matter.
    pub n: [f32; 2],
    /// Metres to the crest line along `n`, up to [`SEEN`]: there is no crest.
    pub to: f32,
}

/// The curvature of the coarse surface falls from k0 on the line to 0 at `SEEN`, so gradient over
/// curvature is not the distance. With u = 1 - |to| / SEEN: g = k0 SEEN (1 - u u) / 2, k = k0 u, solved for u.
pub fn crest(s: &Site) -> Crest {
    let (d, [a, c], twist) = (if s.slope() < 1e-6 { [1.0, 0.0] } else { s.down() }, s.curv, s.twist);
    let k = ((a - c) * 0.5).hypot(twist) - (a + c) * 0.5;
    if k <= 1e-4 { return Crest { slope: 0.0, n: [1.0, 0.0], to: SEEN }; }
    let phi = 0.5 * (2.0 * twist).atan2(a - c) + std::f32::consts::FRAC_PI_2;
    let (y, x) = phi.sin_cos();
    let n = [x * d[0] - y * d[1], x * d[1] + y * d[0]];
    let g = -s.slope() * x;
    let q = g.abs() / (k * SEEN);
    let u = 1.0 / (q + (q * q + 1.0).sqrt());
    Crest { slope: g.abs() + 0.5 * k * u * SEEN, n, to: (SEEN * (1.0 - u)).copysign(g) }
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Blocks (sharp steps on rock) or lumps (soil): height and sideways shift, each about 1 rms in all.
/// 4 levels of 9 cells: 36 hashes, 36 exponentials.
fn blocks(s: &Site, seed: [u32; 4], hard: f32) -> (f32, [f32; 2]) {
    let edge = 3.0 + 6.0 * hard;
    let (mut h, mut w) = (0.0, [0.0; 2]);
    for (o, level) in [19u32, 20, 21, 22].into_iter().enumerate() {
        let size = s.width(level);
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
const HEIGHT: [f32; 4] = [4.4, 1.9, 0.5, 0.2];
const SHIFT_M: [f32; 4] = [3.6, 1.1, 0.3, 0.1];

/// The address `p` metres (east, north) away; only the address is used.
fn at(s: &Site, p: [f32; 2]) -> Site {
    let [a, b] = s.metric;
    let k = (1u32 << (32 - COARSE)) as f32 / (a[0] * b[1] - a[1] * b[0]);
    let (di, dj) = ((p[0] * b[1] - p[1] * b[0]) * k, (p[1] * a[0] - p[0] * a[1]) * k);
    Site { i: s.i.wrapping_add_signed(di.round() as i32), j: s.j.wrapping_add_signed(dj.round() as i32), ..*s }
}

/// Height added, m, before the mean of the level-18 cell is taken out.
pub fn raw_at(s: &Site, c: Crest, seed: [u32; 4]) -> f32 {
    let to = c.to;
    let t = (to.abs() / WIDE).min(1.0);
    let near = (1.0 - t * t).powi(2);
    if near < 1e-4 || c.slope < 0.03 { return 0.0; }
    let slope = c.slope.min(1.6);
    let hard = 0.5 * (s.rock + smooth(0.4, 0.9, slope));
    // Near the line a block is as high as where its fall line leaves the crest: a notch cuts through the
    // ridge, it does not pit the top.
    let a = to / (1.0 + (to / 6.0).powi(2));
    let (h, w) = blocks(&at(s, [a * c.n[0], a * c.n[1]]), seed, hard);
    let e = to + (w[0] * c.n[0] + w[1] * c.n[1]) * near;
    let soft = if s.ground == Ground::Shale { 1.5 } else { 1.0 };
    let r = (soft * ROUND * slope.powf(-0.8)).clamp(1.0, 8.0);
    // Two flanks with a round top of radius `r` come, the bent coarse section goes; equal at WIDE.
    let far = WIDE.hypot(r);
    let lift = far - 2.0 * WIDE / 3.0 + to * to * (1.0 - t / 3.0) / WIDE - e.hypot(r);
    // What the crest gains the flanks give, so little is left for the mean per cell to correct.
    let area = 2.0 * WIDE * (far - 5.0 * WIDE / 12.0) - WIDE * far - r * r * (WIDE / r).asinh();
    slope * (lift - area / (WIDE * 16.0 / 15.0) * near) + h * slope * near
}
/// Radius of the crest's round top at a flank slope of 1, m.
const ROUND: f32 = 2.0;

pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { raw_at(s, crest(s), seed) }

/// How much this place is a crest.
pub fn weight(s: &Site) -> f32 { weight_at(crest(s)) }
pub fn weight_at(c: Crest) -> f32 { smooth(0.05, 0.2, c.slope) * (1.0 - smooth(0.7 * WIDE, WIDE, c.to.abs())) }

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A straight ridge as 32 m cell means show it: flanks of `slope`, crest line through the origin at
    /// azimuth `az`, climbing by `plunge`. Site and coarse height `d` metres beside it, `l` along it.
    fn ridge(slope: f32, az: f32, plunge: f32, at: f64, d: f32, l: f32) -> (Site, f32) {
        let (al, n) = ([az.sin(), az.cos()], [az.cos(), -az.sin()]);
        let (k0, f0) = (2.0 * slope / WIDE, 2.0 * slope / SEEN);
        let (t, f) = (d.abs().min(WIDE), d.abs().min(SEEN));
        let (gn, k) = (-(f0 * (f - f * f / (2.0 * SEEN))).copysign(d), f0 * (1.0 - f / SEEN));
        let g = [0, 1].map(|c| gn * n[c] + plunge * al[c]);
        let mut s = Site::flat(at + f64::from(d * n[0] + l * al[0]), f64::from(d * n[1] + l * al[1]), g, Ground::Quartzite);
        let w = if s.slope() < 1e-6 { [1.0, 0.0] } else { s.down() };
        let (a, b) = (w[0] * n[0] + w[1] * n[1], w[0] * n[1] - w[1] * n[0]);
        (s.curv, s.twist, s.rock) = ([-k * a * a, -k * b * b], -k * a * b, smooth(0.4, 0.9, slope));
        let h = -k0 * (t * t / 2.0 - t * t * t / (6.0 * WIDE)) - slope * (d.abs() - t) + plunge * l;
        (s, h)
    }

    #[test]
    fn crest_line_is_found() {
        for (slope, az, plunge, d) in [(0.4, 0.3, 0.0, 5.0f32), (0.8, 1.9, 0.3, -11.0), (1.1, 4.0, -0.5, 20.0), (0.3, 2.5, 0.2, 0.5)] {
            let c = crest(&ridge(slope, az, plunge, 0.0, d, 3.0).0);
            assert!((c.slope - slope).abs() < 0.01 * slope, "slope {} for {slope}", c.slope);
            assert!((c.to.abs() - d.abs()).abs() < 0.05, "distance {} for {d}", c.to);
        }
    }

    /// Lidar crests of the `test` kilometre squares (3DEP 1 m, tiles x43y450, x43y451, x44y450; 112, 33 and
    /// 19 crests of 128 m, seeds 1 to 4 of `crests_along.py`), never used to choose a constant:
    /// flank slope (14.5 m times the coarse curvature on the line, measured), drop below the crest at 2, 4, 8, 12 m to the side, relief along the crest line in the
    /// 1, 2, 4, 8 m octaves. Margins, set before the first run of this test: drops 30%, octaves 40%.
    const LIDAR: [(f32, [f32; 4], [f32; 4]); 3] = [
        (0.36, [0.27, 0.76, 2.00, 3.45], [0.100, 0.181, 0.334, 0.490]),
        (0.70, [0.75, 2.15, 5.06, 7.88], [0.203, 0.352, 0.587, 0.944]),
        (1.00, [1.02, 2.88, 6.95, 10.93], [0.235, 0.400, 0.723, 1.059]),
    ];
    #[test]
    fn section_and_skyline_match_held_out_lidar() {
        let mut bad = vec![];
        for (slope, drops, along) in LIDAR {
            let (mut dr, mut oc, mut n) = ([0.0f64; 4], [0.0f64; 4], 0.0);
            for q in 0..24u32 {
                let az = q as f32 * 0.7;
                let h: Vec<Vec<f32>> = (0..128).map(|l| (-24..=24).map(|d| {
                    let (s, h) = ridge(WIDE / 2.0 * slope / 14.5, az, 0.0, f64::from(q) * 1000.0, d as f32, l as f32);
                    h + weight(&s) * raw(&s, [1, 2, 3, 4])
                }).collect()).collect();
                let mut line = vec![];
                for r in &h {
                    let m = (12..=36).fold(12, |m, i| if r[i] > r[m] { i } else { m });
                    for (o, x) in dr.iter_mut().zip([2usize, 4, 8, 12]) {
                        *o += f64::from(r[m] - 0.5 * (r[m - x] + r[m + x]));
                    }
                    line.push(r[m]);
                    n += 1.0;
                }
                for o in &mut oc {
                    let b: Vec<f32> = line.chunks(2).map(|c| 0.5 * (c[0] + c[1])).collect();
                    *o += line.iter().enumerate().map(|(i, v)| f64::from(v - b[i / 2]).powi(2)).sum::<f64>() / line.len() as f64 / 24.0;
                    line = b;
                }
            }
            let (dr, oc) = (dr.map(|v| (v / n) as f32), oc.map(|v| v.sqrt() as f32));
            println!("slope {slope}: drops {dr:.2?} lidar {drops:?}, along {oc:.3?} lidar {along:?}");
            for (a, b, margin) in dr.iter().zip(&drops).map(|(a, b)| (a, b, 0.3)).chain(oc.iter().zip(&along).map(|(a, b)| (a, b, 0.4))) {
                if (a / b - 1.0).abs() > margin { bad.push((slope, *a, *b)); }
            }
        }
        assert!(bad.is_empty(), "outside the margin (slope, made, lidar): {bad:?}");
    }

    #[test]
    fn quiet_away_from_crests() {
        let mut s = Site::flat(100.0, 50.0, [0.6, 0.0], Ground::Colluvium);
        assert_eq!(weight(&s) * raw(&s, [1; 4]), 0.0);          // a plane
        s.curv = [0.01, 0.02];
        assert_eq!(weight(&s) * raw(&s, [1; 4]), 0.0);          // a hollow
    }

    /// `tools/crests_strips.py` feeds the coarse surface of real lidar windows through the generator:
    /// records of 10 f32 (x, y, grad e, grad n, along, across, twist, elev, rock, 0) in, weight * raw out.
    #[test]
    fn grid_from_file() {
        let Ok(path) = std::env::var("STW_CRESTS_IN") else { return };
        let b = std::fs::read(&path).unwrap();
        let f: Vec<f32> = b.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
        let t = std::time::Instant::now();
        let out: Vec<u8> = f.chunks_exact(10).flat_map(|v| {
            let mut s = Site::flat(v[0].into(), v[1].into(), [v[2], v[3]], Ground::Quartzite);
            (s.curv, s.twist, s.elev, s.rock) = ([v[4], v[5]], v[6], v[7], v[8]);
            let c = crest(&s);
            (weight_at(c) * raw_at(&s, c, [1, 2, 3, 4])).to_le_bytes()
        }).collect();
        println!("{:.0} ns per call", t.elapsed().as_nanos() as f64 / (f.len() / 10) as f64);
        std::fs::write(path + ".out", out).unwrap();
    }
}
