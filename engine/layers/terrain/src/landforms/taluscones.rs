//! Talus cones and aprons: the relief from 32 m down to 0.5 m on fans of fallen rock.
//!
//! The body of a cone (apex under its chute, 34 to 37 degrees over the upper 60 % of the fall, easing
//! to 15 to 20 at the foot, cones 100 to 300 m wide that meet in hollows) is already in the level-18
//! surface. This file adds what that surface cannot hold, laid along its fall:
//! 1. furrows of debris flows: cut at the top, levees that grow downslope, a lobe where they end;
//! 2. low swells along the fall, 10 to 19 m wide;
//! 3. uneven ground of dumped stones, rougher across the fall than along it, a third stronger at the
//!    foot in wavelengths under 8 m.
//!
//! Directions come from the coarse gradient at the place itself, so furrows are straight lines from
//! the apex on a cone and join in the hollow between two cones without any search.
//! Numbers and sources: `docs/research/landforms/taluscones.md`.
#![allow(clippy::approx_constant, clippy::inconsistent_digit_grouping, clippy::manual_is_multiple_of, clippy::manual_range_contains, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]
use super::site;
use site::{Ground, Relief, Site, hash, unit, zero_mean};

/// Hash streams of lane 5.
const S: u32 = 5 * 256;
const FURROW: u32 = 17;
const SWELL: u32 = 18;

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// One at 0, zero with zero slope at 1 and beyond.
fn bump(x: f32) -> f32 {
    let t = (1.0 - x * x).max(0.0);
    t * t
}
fn byte(w: u32, k: u32) -> f32 { ((w >> (8 * k)) & 255) as f32 / 255.0 }

/// How far down the cone, 0 at the apex to 1 at the toe, read from the slope: cones are concave.
/// Linear in rise over run between 35 and 14 degrees, which also makes the logarithm of the stone
/// size linear (see [`d50`]).
fn foot(s: &Site) -> f32 { ((0.70 - s.slope()) / 0.45).clamp(0.0, 1.0) }

/// How much this landform belongs here. Needs steep ground above it that sheds rock.
pub fn weight(s: &Site) -> f32 {
    let g = s.slope();
    let slope = smooth(0.21, 0.38, g) * (1.0 - smooth(0.80, 0.93, g));
    // Cones bulge across the fall. Straight sheets of scree belong to `scree` by half (its weight is the
    // complement of these two terms: tell that lane before changing them).
    let bulge = 1.0 - 0.5 * smooth(-0.002, 0.004, s.curv[1]);
    let cliff = smooth(5.0, 30.0, s.cliff_above);
    // Gully lines bend by 0.010 to 0.018 per metre across the fall, talus carries under 0.1 of bare rock.
    let gully = smooth(0.006, 0.012, s.curv[1]);
    slope * bulge * cliff * (1.0 - gully) * (1.0 - smooth(0.05, 0.20, s.rock))
}

/// Median stone at the surface, m. It grows down the fall. Granite, limestone and shale: counted stones
/// (Gray 1971). The rest: the Sundial fan at Lake Blanche, quartzite, from its lidar. Fit: `bind-sorting`.
fn d50(s: &Site) -> f32 {
    let (top, toe) = match s.ground {
        Ground::Granite => (0.105, 0.72),
        Ground::Limestone | Ground::Shale => (0.065, 0.23),
        _ => (0.13, 0.48),
    };
    top * (toe / top as f32).powf(foot(s))
}

/// Place along (down the fall) and across it, m, from a vector (east, north).
fn turn(t: [f32; 2], d: [f32; 2]) -> [f32; 2] { [d[0] * t[0] + d[1] * t[1], d[1] * t[0] - d[0] * t[1]] }

/// Value and gradient noise on the corners of `level`: `all` the same in every direction, `across`
/// only across the fall (its caller fades it out where the ground has no fall). RMS about 0.2.
fn lumps(s: &Site, seed: [u32; 4], t: [f32; 2], level: u32, all: f32, across: f32) -> f32 {
    let (ci, cj) = s.cell(level);
    let uv = s.uv(level);
    let size = s.metric[0][0].hypot(s.metric[0][1]);
    let m = s.metric.map(|r| r.map(|v| v / size));
    let fade = |x: f32| x * x * x * (x * (x * 6.0 - 15.0) + 10.0);
    let (fu, fv) = (fade(uv[0]), fade(uv[1]));
    let mut h = 0.0;
    for b in 0..2 { for a in 0..2 {
        let r = hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), S);
        let (u, v) = (uv[0] - a as f32, uv[1] - b as f32);
        let d = [u * m[0][0] + v * m[1][0], u * m[0][1] + v * m[1][1]];
        let w = (if a == 0 { 1.0 - fu } else { fu }) * (if b == 0 { 1.0 - fv } else { fv });
        let k = |i: usize| 2.0 * unit(r[i]) - 1.0;
        h += w * (all * (0.4 * k(0) + d[0] * k(1) + d[1] * k(2)) + across * turn(t, d)[1] * k(3));
    } }
    h
}

/// Debris-flow furrows and the hollows where two cones meet, 80 to 115 m long. Of ten cells of 64 m
/// three hold a furrow (7 to 14 m from levee to levee) and two a hollow (V-shaped, 18 to 30 m wide).
fn furrows(s: &Site, seed: [u32; 4], t: [f32; 2]) -> f32 {
    let size = s.width(FURROW);
    let mut h = 0.0;
    for (x, y) in s.around(FURROW) {
        let r = hash(seed, s.face, FURROW, x, y, S + 1);
        let kind = r[0] % 10;
        if kind > 4 { continue; }
        let c = s.from_cell(FURROW, x, y);
        let j = [byte(r[1], 0) - 0.5, byte(r[1], 1) - 0.5].map(|v| 2.0 * v);
        let d = turn(t, [c[0] - j[0] * s.metric[0][0] - j[1] * s.metric[1][0], c[1] - j[0] * s.metric[0][1] - j[1] * s.metric[1][1]]);
        let half = size * (0.65 + 0.25 * byte(r[1], 2));
        let l = d[0] / half;
        if l.abs() >= 1.0 { continue; }
        if kind > 2 {
            // Straight sides meet in a crease, shoulders above the mean make up for it.
            let u = d[1] / (9.0 + 6.0 * byte(r[1], 3));
            let v = 0.5 * bump(u / 2.2) - 1.25 * (1.0 - u.abs()).max(0.0) * bump(u);
            h += (1.2 + 2.3 * byte(r[2], 2)) * bump(l) * v;
            continue;
        }
        let w = 3.5 + 3.5 * byte(r[1], 3) * byte(r[1], 3);
        let bend = 0.28 * w * (d[0] * (0.10 + 0.08 * byte(r[2], 0)) + 6.3 * byte(r[2], 1)).sin();
        let u = (d[1] + bend) / w;
        if u.abs() >= 1.8 { continue; }
        // 0 at the upper end, 1 at the lower.
        let q = 0.5 + 0.5 * l;
        let depth = w * (0.10 + 0.14 * byte(r[2], 2));
        let cut = -bump(u / 0.85) * (1.0 - 0.7 * q);
        let side = if u < 0.0 { byte(r[3], 0) } else { byte(r[3], 1) };
        let levee = bump((u.abs() - 1.0) / 0.7) * (0.15 + 0.5 * q) * (0.4 + 1.2 * side);
        let lobe = 0.7 * bump(u / 1.5) * bump((l - 0.72) / 0.28);
        h += depth * smooth(1.0, 0.75, l.abs()) * (cut + levee + lobe);
    }
    h
}

/// Long low ridges and hollows down the fall, four to a cell of 32 m, 48 to 64 m long, the ridge itself
/// 10 to 19 m wide. Each has zero volume, so cell means stay small.
fn swells(s: &Site, seed: [u32; 4], t: [f32; 2]) -> f32 {
    let size = s.width(SWELL);
    let mut h = 0.0;
    for (x, y) in s.around(SWELL) {
        let c = s.from_cell(SWELL, x, y);
        for r in hash(seed, s.face, SWELL, x, y, S + 2) {
            let j = [byte(r, 0) - 0.5, byte(r, 1) - 0.5];
            let d = turn(t, [c[0] - j[0] * s.metric[0][0] - j[1] * s.metric[1][0], c[1] - j[0] * s.metric[0][1] - j[1] * s.metric[1][1]]);
            let k = byte(r, 2);
            let u = d[1] / (size * (0.42 + 0.36 * k));
            h += (2.0 * byte(r, 3) - 1.0) * bump(d[0] / (size * (0.75 + 0.25 * k))) * bump(u) * (1.0 - 7.0 * u * u);
        }
    }
    h
}

/// Ground of dumped stones per level: metres in every direction, metres across the fall only.
const LUMPS: [(u32, f32, f32); 6] = [(18, 0.9, 2.0), (19, 0.46, 0.30), (20, 0.36, 0.25), (21, 0.30, 0.15), (22, 0.23, 0.0), (23, 0.10, 0.0)];

/// Height before the cell mean is taken out, m.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 {
    let (f, t) = (foot(s), s.down());
    // What follows the fall fades out on ground too gentle to carry it.
    let run = smooth(0.25, 0.45, s.slope());
    let mut h = 0.0;
    if run > 0.0 {
        h = run * (furrows(s, seed, t) + 0.45 * swells(s, seed, t));
    }
    for (l, a, x) in LUMPS {
        let k = if l > 21 { 0.9 + 0.35 * f } else { 1.0 };
        h += k * lumps(s, seed, t, l, a, x * run);
    }
    h
}

/// Relief laid on the level-18 surface, thickness of the debris and size of its stones, all for a
/// place that is wholly talus: whoever blends landforms multiplies by [`weight`].
pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    let f = foot(s);
    // Thin under the wall, thickest at mid fall, thin again at the toe.
    let loose = 1.0 + 11.0 * 4.0 * f * (1.0 - f);
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose, d50: d50(s) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use site::stats;
    const SEED: [u32; 4] = [11, 22, 33, 44];

    /// A 128 m window of lidar: slope quantiles, octaves of the relief left after its smooth
    /// 32 m block means are taken off, roughness across over along the fall at 2 and 8 m, bends (see `Laid`), and the
    /// 8 x 8 block means (decimetres, rows run south) that the generator is laid on.
    struct Window { name: String, slopes: Vec<f32>, rest: Vec<f32>, coarse: Vec<f64> }
    fn windows(text: &str) -> Vec<Window> {
        text.lines().filter(|l| !l.trim().is_empty()).map(|l| {
            let p: Vec<&str> = l.split('|').collect();
            let v = |k: usize| p[k].split_whitespace().map(|x| x.parse::<f32>().unwrap()).collect::<Vec<_>>();
            Window { name: p[0].trim().into(), slopes: v(1), rest: [v(2), v(3), v(4)].concat(), coarse: spline(&v(5)) }
        }).collect()
    }
    /// Coefficients of the cubic B-spline whose 32 m block means are `m`.
    fn spline(m: &[f32]) -> Vec<f64> {
        let m: Vec<f64> = m.iter().map(|v| f64::from(*v) / 10.0).collect();
        let k = [1.0, 76.0, 230.0, 76.0, 1.0].map(|v: f64| v / 384.0);
        let at = |i: i32| i.clamp(0, 7) as usize;
        let mut c = m.clone();
        for _ in 0..150 {
            let mut e = vec![0.0; 64];
            for y in 0..8i32 { for x in 0..8i32 { for b in 0..5 { for a in 0..5 {
                e[(y * 8 + x) as usize] += k[a] * k[b] * c[at(y + b as i32 - 2) * 8 + at(x + a as i32 - 2)];
            } } } }
            for i in 0..64 { c[i] += m[i] - e[i]; }
        }
        c
    }
    /// Height at metres from the north-west corner of the 256 m field.
    fn height(c: &[f64], x: f64, y: f64) -> f64 {
        let w = |p: f64| { let i = p.floor(); let f = p - i;
            (i as i32, [(1.0 - f).powi(3), 3.0 * f.powi(3) - 6.0 * f * f + 4.0, -3.0 * f.powi(3) + 3.0 * f * f + 3.0 * f + 1.0, f.powi(3)].map(|v| v / 6.0)) };
        let ((i, u), (j, v)) = (w(x / 32.0 - 0.5), w(y / 32.0 - 0.5));
        let mut h = 0.0;
        for b in 0..4 { for a in 0..4 { h += u[a] * v[b] * c[((j + b as i32 - 1).clamp(0, 7) * 8 + (i + a as i32 - 1).clamp(0, 7)) as usize]; } }
        h
    }
    fn place(c: &[f64], x: f64, y: f64, shift: f64) -> Site {
        let h = |a: f64, b: f64| height(c, x + a, y + b);
        let g = [(h(1.0, 0.0) - h(-1.0, 0.0)) / 2.0, (h(0.0, -1.0) - h(0.0, 1.0)) / 2.0].map(|v| v as f32);
        let s = Site { cliff_above: 100.0, ..Site::flat(x + shift, -y, g, Ground::Colluvium) };
        // Second derivatives along and across the fall, over 8 m each way.
        let d = s.down().map(f64::from);
        let q = |u: f64, v: f64| h(8.0 * (u * d[0] - v * d[1]), -8.0 * (u * d[1] + v * d[0]));
        let k = |a: f64| (a / 64.0) as f32;
        Site { curv: [k(q(1.0, 0.0) + q(-1.0, 0.0) - 2.0 * q(0.0, 0.0)), k(q(0.0, 1.0) + q(0.0, -1.0) - 2.0 * q(0.0, 0.0))],
            twist: k((q(1.0, 1.0) + q(-1.0, -1.0) - q(1.0, -1.0) - q(-1.0, 1.0)) / 4.0), ..s }
    }
    /// The middle 160 m of a window at 1 m, coarse and relief apart, with one mean per level-18 cell as
    /// `form-sum` does it. `shift` moves it to other addresses.
    struct Laid<'a> { c: &'a [f64], shift: f64, coarse: Vec<f32>, relief: Vec<f32> }
    const N: usize = 160;
    fn lay(c: &[f64], shift: f64) -> Laid<'_> {
        let h = |x: f64, y: f64| raw(&place(c, x, y, shift), SEED);
        let means: Vec<f32> = (0..64).map(|k| (0..256).map(|q| h(f64::from(k % 8 * 32 + q % 16 * 2) + 1.0, f64::from(k / 8 * 32 + q / 16 * 2) + 1.0)).sum::<f32>() / 256.0).collect();
        let xy = (0..N * N).map(|k| (48.5 + (k % N) as f64, 48.5 + (k / N) as f64));
        let b = |t: f64| { let t = (t / 32.0).fract(); (30.0 * t * t * (1.0 - t) * (1.0 - t)) as f32 };
        Laid { c, shift, coarse: xy.clone().map(|(x, y)| height(c, x, y) as f32).collect(),
            relief: xy.map(|(x, y)| h(x, y) - means[(y / 32.0) as usize * 8 + (x / 32.0) as usize] * b(x) * b(y)).collect() }
    }
    impl Laid<'_> {
        /// Its middle 128 m.
        fn middle(v: &[f32]) -> Vec<f32> { (0..128 * 128).map(|k| v[(k / 128 + 16) * N + k % 128 + 16]).collect() }
        /// Relief `q` metres along (0) and across (1) the fall from a place, between samples as for the lidar.
        fn at(&self, x: f64, y: f64, q: [f64; 2]) -> f32 {
            let d = place(self.c, x, y, self.shift).down().map(f64::from);
            let (x, y) = (x + q[0] * d[0] + q[1] * d[1] - 48.5, y - q[0] * d[1] + q[1] * d[0] - 48.5);
            let (i, j, u, v) = (x as usize, y as usize, x.fract() as f32, y.fract() as f32);
            let g = |a, b| self.relief[(j + b) * N + i + a];
            (g(0, 0) * (1.0 - u) + g(1, 0) * u) * (1.0 - v) + (g(0, 1) * (1.0 - u) + g(1, 1) * u) * v
        }
        /// RMS difference over `l` metres across the fall over the same along it.
        fn ratio(&self, l: f64) -> f32 {
            let mut e = [0.0f32; 2];
            for k in 0..4096 {
                let (x, y) = (64.0 + f64::from(k % 64) * 2.0, 64.0 + f64::from(k / 64) * 2.0);
                e[0] += (self.at(x, y, [0.0, l / 2.0]) - self.at(x, y, [0.0, -l / 2.0])).powi(2);
                e[1] += (self.at(x, y, [l / 2.0, 0.0]) - self.at(x, y, [-l / 2.0, 0.0])).powi(2);
            }
            (e[0] / e[1]).sqrt()
        }
        /// How far the ground bends over 2, 4 and 8 m, m: h(+l) + h(-l) - 2 h, blind to tilt. For each
        /// length the median across the fall, the median along it, and quantile 0.98 across.
        fn bends(&self) -> Vec<f32> {
            [2.0, 4.0, 8.0].iter().flat_map(|&l| {
                let mut e = [[0.0, l], [l, 0.0]].map(|q| (0..4096).map(|k| {
                    let (x, y) = (64.0 + f64::from(k % 64) * 2.0, 64.0 + f64::from(k / 64) * 2.0);
                    (self.at(x, y, q) + self.at(x, y, q.map(|v| -v)) - 2.0 * self.at(x, y, [0.0; 2])).abs()
                }).collect::<Vec<f32>>());
                for v in &mut e { v.sort_by(f32::total_cmp); }
                [e[0][2048], e[1][2048], e[0][4014]]
            }).collect()
        }
    }
    /// Per window: slope quantiles; octaves, two ratios and nine bends in a row. Mean over `n` places.
    fn numbers(w: &Window, n: usize) -> (Vec<f32>, Vec<f32>) {
        let mut o = (vec![0.0; 6], vec![0.0; 16]);
        for k in 0..n {
            let g = lay(&w.coarse, 4096.0 * k as f64);
            let (c, r) = (Laid::middle(&g.coarse), Laid::middle(&g.relief));
            let h: Vec<f32> = c.iter().zip(&r).map(|(a, b)| a + b).collect();
            for (x, y) in o.0.iter_mut().zip(stats::slopes(&h, 128, 1.0)) { *x += y / n as f32; }
            let all = stats::octaves(&r, 128)[..5].iter().copied().chain([g.ratio(2.0), g.ratio(8.0)]).chain(g.bends()).collect::<Vec<_>>();
            for (x, y) in o.1.iter_mut().zip(all) { *x += y / n as f32; }
        }
        o
    }

    const CASES: &str = "\
441980 4494680 2876 | 28.9 30.5 32.3 34.0 35.4 38.6 | 0.060 0.105 0.176 0.301 0.422 | 1.27 1.32 | 0.098 0.068 0.441 0.193 0.127 0.824 0.363 0.233 1.469 | -469 -525 -551 -592 -611 -621 -637 -629 -319 -383 -428 -455 -462 -511 -582 -639 -150 -234 -260 -274 -283 -360 -467 -590 23 -55 -56 -68 -107 -203 -330 -435 208 151 153 134 69 -41 -154 -220 618 369 361 334 250 135 18 -79 1216 819 573 522 425 277 153 77 1524 1215 852 700 554 423 318 309
440510 4495270 2637 | 22.6 27.3 31.0 34.0 36.1 41.4 | 0.082 0.137 0.217 0.331 0.511 | 1.22 1.24 | 0.143 0.115 0.633 0.297 0.200 1.285 0.574 0.325 2.163 | 39 -92 -176 -231 -258 -247 -358 -483 215 85 -7 -71 -205 -256 -353 -480 373 259 145 1 -183 -299 -349 -482 568 421 224 25 -157 -315 -416 -530 719 495 268 48 -156 -336 -483 -536 869 494 270 55 -146 -330 -459 -516 1106 671 355 88 -114 -262 -358 -447 1317 967 579 183 2 -126 -259 -362
442850 4496670 2707 | 26.4 30.0 32.9 35.4 37.9 43.2 | 0.088 0.143 0.235 0.360 0.495 | 1.01 0.98 | 0.145 0.134 0.649 0.265 0.247 1.186 0.460 0.406 2.010 | -193 15 246 479 835 1175 1297 1263 -257 -63 138 344 530 656 927 1003 -357 -166 20 203 324 389 455 649 -476 -288 -99 35 115 173 228 311 -590 -406 -238 -155 -81 -19 35 130 -693 -537 -423 -333 -240 -158 -55 116 -756 -650 -550 -440 -332 -224 -117 31 -762 -662 -565 -465 -365 -267 -140 -2
443174 4492510 2525 | 26.8 30.1 32.9 35.4 37.7 42.8 | 0.083 0.129 0.185 0.285 0.458 | 1.04 1.40 | 0.145 0.166 0.586 0.263 0.256 1.002 0.462 0.326 1.867 | 884 860 900 853 794 730 534 421 579 581 581 567 543 507 380 241 309 324 320 339 314 269 188 56 73 103 116 131 105 58 -3 -140 -119 -85 -70 -74 -104 -132 -200 -319 -287 -246 -239 -270 -308 -325 -381 -431 -422 -394 -426 -462 -507 -517 -536 -511 -648 -628 -644 -668 -686 -668 -626 -583
438018 4491240 1958 | 22.9 27.1 30.5 33.4 35.6 39.6 | 0.080 0.132 0.200 0.263 0.342 | 1.27 1.36 | 0.152 0.140 0.631 0.312 0.252 1.221 0.550 0.396 2.071 | -538 -518 -492 -460 -433 -402 -380 -349 -530 -493 -443 -404 -361 -322 -308 -288 -446 -387 -321 -272 -249 -231 -209 -163 -325 -239 -149 -101 -81 -95 -86 -54 -164 -90 23 86 104 86 68 70 45 84 188 279 300 285 249 203 276 306 375 480 511 502 430 373 520 553 581 692 737 718 652 606
437860 4498570 2027 | 27.0 28.7 30.5 32.3 34.0 39.0 | 0.053 0.085 0.137 0.227 0.390 | 1.16 1.45 | 0.088 0.088 0.367 0.151 0.140 0.633 0.269 0.218 1.172 | 332 482 622 749 813 785 807 790 197 302 406 500 554 560 555 545 46 128 203 287 340 357 333 328 -119 -61 27 102 149 166 147 134 -290 -234 -152 -75 -31 -16 -52 -46 -454 -391 -320 -242 -201 -201 -271 -216 -592 -548 -481 -390 -346 -378 -475 -384 -711 -692 -623 -527 -481 -531 -662 -557
438854 4494846 3025 | 28.2 29.9 31.6 33.5 35.5 42.4 | 0.100 0.190 0.349 0.642 1.111 | 2.39 2.72 | 0.102 0.068 0.617 0.236 0.120 1.306 0.601 0.225 2.848 | -581 -554 -509 -475 -498 -575 -708 -830 -369 -355 -357 -354 -394 -428 -531 -626 -115 -155 -161 -194 -225 -272 -373 -504 83 36 34 -13 -44 -107 -221 -653 286 231 212 184 138 59 -63 -606 507 458 411 391 326 235 72 -454 736 694 637 600 523 435 183 -287 979 962 904 816 731 619 235 -125";

    /// Three cones of different size on a valley side, meeting in hollows: a place without lidar.
    fn apron(x: f64, y: f64, ground: Ground) -> Site {
        let h = |x: f64, y: f64| [(90.0, 40.0, 0.0), (250.0, 10.0, 25.0), (395.0, 55.0, -5.0)].iter().map(|&(a, b, z): &(f64, f64, f64)| {
            let r = (x - a).hypot(y - b) / 440.0;
            z - 440.0 * (0.72 * r - 0.20 * r * r * r)
        }).fold(0.0, |s, h: f64| s + (h / 4.0).exp()).ln() * 4.0;
        let g = [(h(x + 8.0, y) - h(x - 8.0, y)) / 16.0, (h(x, y - 8.0) - h(x, y + 8.0)) / 16.0].map(|v| v as f32);
        Site { cliff_above: 100.0, elev: h(x, y) as f32, ..Site::flat(x + 9000.0, -y, g, ground) }
    }

    #[test]
    fn mean_is_kept_on_even_ground() {
        // Limit 0.05 m: 64 points find the mean of a furrow only so well (site.rs reports 0.04 m at worst).
        let mut worst = 0.0f32;
        for c in 0..200 {
            let at = |x: f64, y: f64| relief(&Site::flat(f64::from(c) * 32.0 + x, y, [0.35, 0.5], Ground::Granite), SEED).dh;
            let m: f32 = (0..1024).map(|k| at(f64::from(k % 32) + 0.5, f64::from(k / 32) + 0.5)).sum::<f32>() / 1024.0;
            worst = worst.max(m.abs());
        }
        println!("largest cell mean on even ground {worst} m");
        assert!(worst < 0.05, "mean {worst} m");
    }
    #[test]
    fn edges_join_on_real_ground() {
        let mut worst = 0.0f32;
        for w in windows(CASES) { for b in 3..5 { for a in 3..5 {
            let at = |x: f64, y: f64| relief(&place(&w.coarse, x, y, 0.0), SEED).dh;
            let (x0, y0) = (f64::from(a) * 32.0, f64::from(b) * 32.0);
            let mut m = 0.0;
            for y in 0..32 { for x in 0..32 { m += at(x0 + f64::from(x) + 0.5, y0 + f64::from(y) + 0.5) / 1024.0; } }
            worst = worst.max(m.abs());
            for k in 0..32 {
                let q = f64::from(k) + 0.3;
                assert!((at(x0 - 1e-3, y0 + q) - at(x0 + 1e-3, y0 + q)).abs() < 0.01, "{} step at {k}", w.name);
                assert!((at(x0 + q, y0 - 1e-3) - at(x0 + q, y0 + 1e-3)).abs() < 0.01, "{} step at {k}", w.name);
            }
        } } }
        // `zero_mean` carries the gradient over the cell by the curvature at the place asked for, so on
        // folded ground a little is left. One mean per cell, taken with every point's own fields, leaves none.
        println!("largest cell mean on curved ground {worst} m");
        assert!(worst < 0.20, "cell mean {worst} m");
    }
    #[test]
    fn same_address_same_bits() {
        let s = Site { cliff_above: 60.0, ..Site::flat(1234.5, 77.25, [0.3, 0.55], Ground::Granite) };
        assert_eq!(relief(&s, SEED), relief(&s, SEED));
        assert_ne!(relief(&s, SEED).dh, relief(&s, [1, 2, 3, 4]).dh);
        assert_eq!(hash(SEED, 4, FURROW, 5, 6, S + 1), [2774643678, 2027929163, 4257037104, 3835738653]);
    }
    #[test]
    fn stones_grow_and_weight_is_soft() {
        // Gray 1971, table 6.3, middle of the top and foot tenth: igneous 9 to 12 cm and 53 to 65.
        let at = |g: f32, k| relief(&Site { cliff_above: 100.0, ..Site::flat(0.0, 0.0, [0.0, g], k) }, SEED);
        let (top, toe) = (at(0.69, Ground::Granite).d50, at(0.29, Ground::Granite).d50);
        assert!((0.09..0.12).contains(&top) && (0.53..0.65).contains(&toe), "{top} {toe}");
        let w = |g: f32, c: f32| weight(&Site { cliff_above: c, ..Site::flat(0.0, 0.0, [0.0, g], Ground::Colluvium) });
        assert!(w(0.1, 100.0) == 0.0 && w(1.0, 100.0) == 0.0 && w(0.6, 0.0) == 0.0 && w(0.6, 100.0) > 0.7);
        // Real fields at known places, from `fields.md` of lane form-place: slope, across, cliff, rock.
        let at = |g: f32, c: f32, cliff: f32, rock: f32| weight(&Site { curv: [0.0, c], cliff_above: cliff, rock, ..Site::flat(0.0, 0.0, [0.0, g], Ground::Colluvium) });
        for (v, name) in [(at(0.411, -0.00089, 293.6, 0.001), "cone below a chute"), (at(0.736, 0.00134, 282.7, 0.001), "apron below a wall"), (at(0.677, -0.00252, 380.1, 0.085), "sheet at pinnacles")] { assert!(v > 0.6, "{name}: {v}"); }
        for (v, name) in [(at(0.984, 0.00527, 74.5, 0.757), "ridge wall"), (at(0.686, 0.01418, 209.2, 0.55), "bedded ledges"), (at(0.389, 0.01791, 315.5, 0.013), "gully line"), (at(0.551, -0.00096, 0.6, 0.0), "soil slope"), (at(0.082, 0.00073, 164.2, 0.0), "cirque floor")] { assert!(v < 0.05, "{name}: {v}"); }
        for k in 0..1000 { let g = k as f32 * 1e-3; assert!((w(g, 100.0) - w(g + 1e-3, 100.0)).abs() < 0.02); }
    }
    /// Margins set before the first comparison with the test windows. Cones differ: over the six
    /// windows used for fitting the spread of an octave is up to 0.18 (natural logarithm), so the mean
    /// over seven others may be off by 1.3 times. Slopes: 1 degree at the median, 2 at quantiles 0.1
    /// to 0.9. Quantile 0.99 is blocks and outcrops, which other generators make: 5 degrees.
    #[test]
    fn held_out_lidar() {
        let ws = windows(CASES);
        assert_eq!(ws.len(), 7);
        let (mut slope, mut log) = ([0.0f32; 6], [0.0f32; 16]);
        for w in &ws {
            let (s, o) = numbers(w, 4);
            for k in 0..6 { slope[k] += (s[k] - w.slopes[k]) / 7.0; }
            for k in 0..16 { log[k] += (o[k] / w.rest[k]).ln() / 7.0; }
        }
        println!("slopes off by {slope:.2?} degrees; times lidar: octaves, ratios, bends {:.2?}", log.map(f32::exp));
        for (k, most) in [2.0, 2.0, 1.0, 2.0, 2.0, 5.0].iter().enumerate() { assert!(slope[k].abs() < *most, "slope quantile {k}: {}", slope[k]); }
        for (k, v) in log[..7].iter().enumerate() {
            // Known miss: blocks of 16 m stand 0.5 times as far out of their 32 m cell as in the lidar. More
            // noise there closes the gap and looks worse, see the note. A change in either direction shows here.
            let ok = if k == 4 { (0.45..0.77).contains(&v.exp()) } else { v.abs() < 1.3f32.ln() };
            assert!(ok, "number {k}: {} times lidar", v.exp());
        }
    }
    #[test]
    #[ignore = "prints the cost of a call"]
    fn cost() {
        let s: Vec<Site> = (0..100_000).map(|k| Site { cliff_above: 100.0, ..Site::flat(f64::from(k % 317) * 0.9, f64::from(k / 317) * 0.9, [0.3, 0.5], Ground::Granite) }).collect();
        let t = std::time::Instant::now();
        let h: f32 = s.iter().map(|s| raw(s, SEED)).sum();
        println!("raw {:.2} us a call ({h})", t.elapsed().as_secs_f64() * 10.0);
    }
    #[test]
    #[ignore = "writes the made-up apron: coarse height, relief, loose, stone size, 1 m, to STW_GRID"]
    fn draw_apron() {
        let rows: Vec<Vec<[f32; 4]>> = std::thread::scope(|t| (0..4).map(|q| t.spawn(move || (0..480 * 80).map(|k| {
            let s = apron(f64::from(k % 480), f64::from(q * 80 + k / 480) + 60.0, Ground::Granite);
            let r = relief(&s, SEED);
            [s.elev, r.dh, r.loose, r.d50]
        }).collect())).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect());
        let out: Vec<u8> = (0..4).flat_map(|k| rows.iter().flatten().flat_map(move |v| v[k].to_le_bytes())).collect();
        std::fs::write(format!("{}/apron.f32", std::env::var("STW_GRID").unwrap()), out).unwrap();
    }
    #[test]
    #[ignore = "prints the comparison; STW_WINDOWS names the file, STW_GRID an output folder"]
    fn report() {
        let ws = windows(&std::fs::read_to_string(std::env::var("STW_WINDOWS").unwrap()).unwrap());
        let mut m = [0.0f32; 16];
        for (n, w) in ws.iter().enumerate() {
            if let Ok(d) = std::env::var("STW_GRID") {
                let g = lay(&w.coarse, 4096.0 * n as f64);
                let b: Vec<u8> = Laid::middle(&g.coarse).iter().chain(&Laid::middle(&g.relief)).flat_map(|v| v.to_le_bytes()).collect();
                std::fs::write(format!("{d}/{}.f32", w.name.replace(' ', "_")), b).unwrap();
            }
            let (s, o) = numbers(w, 4);
            println!("{}\n  slopes {s:.1?}\n   lidar {:.1?}\n  rest  {o:.3?}\n  lidar {:.3?}", w.name, w.slopes, w.rest);
            for k in 0..16 { m[k] += (o[k] / w.rest[k]).ln() / ws.len() as f32; }
        }
        let m = m.map(f32::exp);
        println!("generator over lidar: octaves {:.2?} ratios {:.2?} bends 2 m {:.2?} 4 m {:.2?} 8 m {:.2?}", &m[..5], &m[5..7], &m[7..10], &m[10..13], &m[13..]);
    }
}
