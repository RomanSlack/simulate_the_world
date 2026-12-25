//! Debris-flow tracks between the gully mouth and the fan: a bed between two levees, bundles of them
//! side by side, each ending in a blunt lobe with a boulder snout (hash stream 30 x 256).
//! Wavelengths 32 m to 2 m. Numbers and sources: `docs/research/landforms/debrisflows.md`.
//!
//! Each track is a stamp of its own, up to about 200 m long, laid along the fall at the place itself,
//! so tracks spread and close up with the slope. What the bed loses its levees hold.
#![allow(clippy::approx_constant, clippy::inconsistent_digit_grouping, clippy::manual_is_multiple_of, clippy::manual_range_contains, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]
use super::site;
use site::{Ground, Relief, Site, hash, unit, zero_mean};

const S: u32 = 30 * 256;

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

/// Cross-section of a flow track, for every generator that draws levees. `u`: distance from the middle
/// of the bed over half the distance between the two crests, signed. `bed`: depth of the bed under the old ground,
/// `levees`: height of the left and the right crest over it, same unit as the answer. Zero from |u| = 2 on.
/// Levees of `BALANCED` times the bed keep the mean height.
pub fn track(u: f32, bed: f32, levees: [f32; 2]) -> f32 {
    let a = u.abs();
    let side = if u < 0.0 { levees[0] } else { levees[1] };
    // The outer side is less steep than the inner one.
    let x = if a < 1.0 { (1.0 - a) / 0.6 } else { a - 1.0 };
    side * bump(x) - bed * bump(u / 0.9)
}
/// Areas under [`track`]: bed 0.9, two levees 0.8 each, times 16/15.
pub const BALANCED: f32 = 0.9 / 1.6;

/// Where the fall turns, a stamp laid along it is squeezed `along` metres from its middle: lower there,
/// and gone before it folds over.
fn squeeze(s: &Site, along: f32) -> f32 {
    let g = 1.0 + along * s.curv[1] / s.slope().max(0.05);
    smooth(0.15, 0.6, g) / g.max(1.0)
}

/// Metres along the fall `f` and across it from a stamp whose place in its cell is drawn by `at`;
/// `c`: from the middle of that cell, `k`: its side in level-18 cells.
fn offset(s: &Site, c: [f32; 2], k: f32, f: [f32; 2], at: u32) -> [f32; 2] {
    let (p, q) = (((at & 0xffff) as f32 / 65536.0 - 0.5) * k, ((at >> 16) as f32 / 65536.0 - 0.5) * k);
    let e = [c[0] - p * s.metric[0][0] - q * s.metric[1][0], c[1] - p * s.metric[0][1] - q * s.metric[1][1]];
    [e[0] * f[0] + e[1] * f[1], e[1] * f[0] - e[0] * f[1]]
}

/// One size of tracks: cells of `level`, `per` cell, half crest distance from `w[0]` to `w[1]` m.
struct Size { level: u32, per: u32, w: [f32; 2], stream: u32 }
const SIZES: [Size; 2] = [Size { level: 16, per: 4, w: [3.0, 8.0], stream: 0 }, Size { level: 17, per: 2, w: [2.0, 3.5], stream: 16 }];
/// Bed to crest over half the crest distance, least and most.
const DEEP: [f32; 2] = [0.05, 0.26];

/// Height of the tracks, and the share of boulders from levees and snouts. `rough`: two noises that
/// push the edges about, m, and make the levees uneven.
fn tracks(s: &Site, seed: [u32; 4], z: &Size, rough: [f32; 2]) -> (f32, f32) {
    let f = s.down();
    let cell = s.width(z.level);
    let k = (site::COARSE as f32 - z.level as f32).exp2();
    let (mut h, mut b) = (0.0, 0.0);
    for (ci, cj) in s.around(z.level) {
        let c = s.from_cell(z.level, ci, cj);
        let at = hash(seed, s.face, z.level, ci, cj, S + z.stream);
        for n in 0..z.per {
            // Along the fall from -1 at the head to 1 at the snout, and metres across it.
            let [along, over] = offset(s, c, k, f, at[n as usize]);
            if along.abs() >= 0.8 * cell || over.abs() > 3.6 * z.w[1] + 6.0 { continue; }
            let r = hash(seed, s.face, z.level, ci, cj, S + z.stream + 1 + n);
            let l = along / (cell * (0.45 + 0.35 * byte(r[2], 0)));
            if l.abs() >= 1.0 { continue; }
            let x = over + rough[0];
            let big = byte(r[2], 1);
            let w = z.w[0] + (z.w[1] - z.w[0]) * big * big;
            if x.abs() > 3.6 * w { continue; }
            // A flow swings from side to side, about 9 to 15 crest distances a wave.
            let turn = l * cell * 0.6 / w * (0.22 + 0.13 * byte(r[2], 2)) + std::f32::consts::TAU * byte(r[2], 3);
            let u = (x + w * (0.9 * turn.sin() + 0.5 * (0.43 * turn).sin())) / w;
            if u.abs() >= 2.0 { continue; }
            // Many old and worn tracks, few fresh ones.
            let fresh = byte(r[3], 0);
            let deep = w * (DEEP[0] + (DEEP[1] - DEEP[0]) * fresh * fresh);
            // Cut at the head, built up toward the end, and a tongue where the flow stopped.
            let t = 0.5 + 0.5 * l;
            let bed = deep * (0.75 - 0.35 * t);
            let levee = |k: u32| deep * (0.2 + 0.35 * t) * (0.5 + byte(r[3], k)) * (1.0 + rough[1]).max(0.0);
            let ends = smooth(-1.0, -0.6, l) * smooth(1.0, 0.9, l) * squeeze(s, along);
            let tongue = 0.8 * deep * bump(u / 1.6) * smooth(0.55, 0.8, l);
            h += ends * (track(u, bed, [levee(1), levee(2)]) + tongue);
            b += ends * fresh * (bump((u.abs() - 1.0) / 0.6) * t + bump(u / 1.6) * smooth(0.6, 0.9, l));
        }
    }
    (h, b)
}

/// Tongues of older flows, broad and blunt, that later tracks run over: metres high.
fn lobes(s: &Site, seed: [u32; 4], push: f32) -> f32 {
    let f = s.down();
    let cell = s.width(LOBE.0);
    let k = (site::COARSE as f32 - LOBE.0 as f32).exp2();
    let mut h = 0.0;
    for (ci, cj) in s.around(LOBE.0) {
        let c = s.from_cell(LOBE.0, ci, cj);
        let at = [0, 1].map(|n| hash(seed, s.face, LOBE.0, ci, cj, S + 48 + n));
        for n in 0..LOBE.1 {
            let [along, over] = offset(s, c, k, f, at[n as usize / 4][n as usize % 4]);
            if along.abs() >= 0.85 * cell || (over + push).abs() >= 22.0 { continue; }
            let r = hash(seed, s.face, LOBE.0, ci, cj, S + 50 + n);
            let l = along / (cell * (0.5 + 0.35 * byte(r[2], 0)));
            // Blunt below, drawn out above.
            if l.abs() >= 1.0 { continue; }
            let l = l + 0.35 * (l * l - 1.0);
            let w = 9.0 + 13.0 * byte(r[2], 1);
            let u = (over + push) / w;
            // A swale on both sides, as deep as the tongue is high, keeps the mean.
            if u.abs() < 1.0 { h += LOBE.2 * squeeze(s, along) * (0.3 + byte(r[3], 0)) * bump(l) * bump(u) * (1.0 - 7.0 * u * u); }
        }
    }
    h
}
/// Level, tongues per cell, height in m.
const LOBE: (u32, u32, f32) = (16, 6, 1.4);

/// Uneven ground of old deposits: gradient noise on the corners of `level`, RMS about 0.2.
fn lumps(s: &Site, seed: [u32; 4], level: u32) -> f32 {
    let (ci, cj) = s.cell(level);
    let uv = s.uv(level);
    let fade = |x: f32| x * x * x * (x * (x * 6.0 - 15.0) + 10.0);
    let (fu, fv) = (fade(uv[0]), fade(uv[1]));
    let mut h = 0.0;
    for b in 0..2 { for a in 0..2 {
        let r = hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), S + 32);
        let w = (if a == 0 { 1.0 - fu } else { fu }) * (if b == 0 { 1.0 - fv } else { fv });
        let k = |i: usize| 2.0 * unit(r[i]) - 1.0;
        h += w * (0.4 * k(0) + (uv[0] - a as f32) * k(1) + (uv[1] - b as f32) * k(2));
    } }
    h
}
/// Metres of [`lumps`] per level (cells of 16, 8, 4, 2 m).
const LUMPS: [(u32, f32); 4] = [(19, 0.52), (20, 0.42), (21, 0.27), (22, 0.14)];

fn all(s: &Site, seed: [u32; 4]) -> (f32, f32) {
    // Without a fall there is no direction to lay a track along.
    let run = smooth(0.03, 0.12, s.slope());
    let n = LUMPS.map(|(l, _)| lumps(s, seed, l));
    let (mut h, mut b) = (0.0, 0.0);
    for (n, (_, a)) in n.iter().zip(LUMPS) { h += a * n; }
    if run > 0.0 {
        h += run * lobes(s, seed, 6.0 * n[0] + 2.0 * n[1]);
        for z in &SIZES {
            let t = tracks(s, seed, z, [4.5 * n[0] + 2.4 * n[1] + 0.8 * n[2], 2.0 * n[1] + 1.5 * n[2]]);
            h += run * t.0;
            b += run * t.1;
        }
    }
    (h, b)
}

/// Height before the mean is taken out, m.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { all(s, seed).0 }

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    let b = all(s, seed).1.min(1.0);
    // Estimates: old deposits 0.12 m, boulders on fresh levees and snouts 0.6 m.
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose: 1.0 + b, d50: 0.12 + 0.48 * b }
}

/// How much tracks belong here: below steep ground, on planar or bulging slopes of about 10 to 22 degrees.
/// Gentler ground is `fans` (which fades out by the same two slopes), steeper `taluscones`, a trunk
/// channel on gentle ground `washes`.
pub fn weight(s: &Site) -> f32 {
    let g = s.slope();
    let ground = match s.ground { Ground::Playa | Ground::Sand | Ground::LakeBeds => 0.0, _ => 1.0 };
    let (a, b) = match s.ground { Ground::Alluvium | Ground::Colluvium => (0.18, 0.30), _ => (0.12, 0.22) };
    let slope = smooth(a, b, g) * (1.0 - smooth(0.34, 0.46, g));
    let trunk = smooth(5e4, 2e5, s.area) * (1.0 - smooth(0.14, 0.30, g));
    ground * slope * (1.0 - trunk) * smooth(50.0, 300.0, s.cliff_above)
        * (1.0 - smooth(0.002, 0.010, s.curv[1])) * (1.0 - s.rock.clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use site::stats;
    const SEED: [u32; 4] = [11, 22, 33, 44];
    /// Side of the laid square, m; it starts 32 m inside the 256 m window.
    const N: usize = 192;

    /// Coefficients of the cubic B-spline whose 32 m block means are `m` (as in taluscones.rs).
    fn spline(m: &[f64]) -> Vec<f64> {
        let k = [1.0, 76.0, 230.0, 76.0, 1.0].map(|v: f64| v / 384.0);
        let at = |i: i32| i.clamp(0, 7) as usize;
        let mut c = m.to_vec();
        for _ in 0..150 {
            let mut e = vec![0.0; 64];
            for y in 0..8i32 { for x in 0..8i32 { for b in 0..5 { for a in 0..5 {
                e[(y * 8 + x) as usize] += k[a] * k[b] * c[at(y + b as i32 - 2) * 8 + at(x + a as i32 - 2)];
            } } } }
            for i in 0..64 { c[i] += m[i] - e[i]; }
        }
        c
    }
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
        // Curvature over 16 m, along and across the fall.
        let (l, z) = (g[0].hypot(g[1]).max(1e-6), h(0.0, 0.0));
        let (dx, dy) = (f64::from(g[0] / l) * 8.0, f64::from(-g[1] / l) * 8.0);
        let curv = [(h(dx, dy) + h(-dx, -dy) - 2.0 * z) / 64.0, (h(-dy, dx) + h(dy, -dx) - 2.0 * z) / 64.0].map(|v| v as f32);
        Site { cliff_above: 400.0, curv, ..Site::flat(x + shift, -y, g, Ground::Colluvium) }
    }
    fn xy() -> impl Iterator<Item = (f64, f64)> { (0..N * N).map(|k| (32.5 + (k % N) as f64, 32.5 + (k / N) as f64)) }

    /// What is compared, from the coarse surface and the relief on it, both N x N at 1 m:
    /// slope quantiles and octaves of the middle 128 m; RMS difference across over along the fall at 4, 8
    /// and 16 m; share of places (in 100) in the bed of a levee pair, the same turned by 90 degrees; median
    /// height bed to crest and median half distance of the crests, m.
    #[derive(Debug, Clone, PartialEq)]
    struct Numbers { slopes: Vec<f32>, octaves: Vec<f32>, ratio: Vec<f32>, pairs: Vec<f32> }
    fn numbers(c: &[f64], r: &[f32]) -> Numbers {
        let base: Vec<f32> = xy().map(|(x, y)| height(c, x, y) as f32).collect();
        let mid = |f: &dyn Fn(usize) -> f32| (0..128 * 128).map(|k| f((k / 128 + 32) * N + k % 128 + 32)).collect::<Vec<_>>();
        let slopes = stats::slopes(&mid(&|k| base[k] + r[k]), 128, 1.0).to_vec();
        let octaves = stats::octaves(&mid(&|k| r[k]), 128)[..5].to_vec();
        let at = |x: f32, y: f32| { let (i, j) = (x.floor(), y.floor()); let (u, v) = (x - i, y - j); let k = j as usize * N + i as usize;
            (1.0 - v) * ((1.0 - u) * r[k] + u * r[k + 1]) + v * ((1.0 - u) * r[k + N] + u * r[k + N + 1]) };
        let (mut e, mut hit, mut n) = ([[0.0f32; 2]; 3], [vec![], vec![]], 0);
        for y in (28..N - 28).step_by(3) { for x in (28..N - 28).step_by(3) {
            let (px, py) = (x as f32, y as f32);
            let d = place(c, 32.5 + x as f64, 32.5 + y as f64, 0.0).down();
            let along = [d[0], -d[1]]; // rows run south
            n += 1;
            for t in 0..2 {
                let a = if t == 0 { along } else { [-along[1], along[0]] };
                let o = [-a[1], a[0]];
                for (k, l) in [4.0, 8.0, 16.0].iter().enumerate() {
                    e[k][t] += (at(px + o[0] * l / 2.0, py + o[1] * l / 2.0) - at(px - o[0] * l / 2.0, py - o[1] * l / 2.0)).powi(2);
                }
                let mut p = [0.0f32; 37];
                for (k, v) in p.iter_mut().enumerate() { for l in [-8.0, -4.0, 0.0, 4.0, 8.0] {
                    let q = k as f32 - 18.0;
                    *v += at(px + a[0] * l + o[0] * q, py + a[1] * l + o[1] * q) / 5.0;
                } }
                if let Some(v) = pair(&p) { hit[t].push(v); }
            }
        } }
        let med = |k: usize| { let mut v: Vec<f32> = hit[0].iter().map(|h| h[k]).collect(); v.sort_by(f32::total_cmp); if v.is_empty() { 0.0 } else { v[v.len() / 2] } };
        let share = |t: usize| 100.0 * hit[t].len() as f32 / n as f32;
        Numbers { slopes, octaves, ratio: e.iter().map(|e| (e[0] / e[1]).sqrt()).collect(), pairs: vec![share(0), share(1), med(0), med(1)] }
    }
    /// A bed at the middle of the profile between two crests 2 to 11 m off, from which the ground falls
    /// at least 0.2 m again OUTSIDE within 7 m: gullies have no outside. Bed to lower crest, half distance.
    fn pair(p: &[f32; 37]) -> Option<[f32; 2]> {
        let low = p[17..20].iter().copied().fold(f32::MAX, f32::min);
        let (mut rise, mut wide) = (f32::MAX, 0.0);
        for side in [1i32, -1] {
            let q = |k: i32| p[(18 + side * k) as usize];
            let k = (2..12).max_by(|a, b| q(*a).total_cmp(&q(*b))).unwrap();
            if k == 11 || (0..k).any(|i| q(i) < low) { return None; }
            let out = (k + 1..=k + 7).map(q).fold(f32::MAX, f32::min);
            if q(k) - out < 0.2 { return None; }
            rise = rise.min(q(k) - low);
            wide += k as f32 / 2.0;
        }
        (rise > 0.1).then_some([rise, wide])
    }
    /// As form-sum lays it: raw at every place, one mean per 32 m cell taken out once.
    fn laid(c: &[f64], shift: f64) -> Vec<f32> {
        let mut h: Vec<f32> = xy().map(|(x, y)| raw(&place(c, x, y, shift), SEED)).collect();
        let k = |t: usize| { let t = ((t % 32) as f32 + 0.5) / 32.0; 30.0 * t * t * (1.0 - t) * (1.0 - t) };
        for b in (0..N).step_by(32) { for a in (0..N).step_by(32) {
            let m = (0..1024).map(|q| h[(b + q / 32) * N + a + q % 32]).sum::<f32>() / 1024.0;
            for q in 0..1024 { h[(b + q / 32) * N + a + q % 32] -= m * k(q / 32) * k(q % 32); }
        } }
        h
    }
    fn mean(v: &[Numbers]) -> Numbers {
        let m = |f: &dyn Fn(&Numbers) -> &Vec<f32>| (0..f(&v[0]).len()).map(|k| v.iter().map(|n| f(n)[k]).sum::<f32>() / v.len() as f32).collect();
        Numbers { slopes: m(&|n| &n.slopes), octaves: m(&|n| &n.octaves), ratio: m(&|n| &n.ratio), pairs: m(&|n| &n.pairs) }
    }
    fn line(n: &Numbers) -> String {
        let f = |v: &[f32], p: usize| v.iter().map(|x| format!("{x:.p$}")).collect::<Vec<_>>().join(" ");
        format!("{} | {} | {} | {}", f(&n.slopes, 1), f(&n.octaves, 3), f(&n.ratio, 2), f(&n.pairs, 2))
    }

    /// `DF_IN` lists 256 m windows of 1 m lidar (f32, rows run south) written by
    /// `tools/landform_debrisflows.py cut`. Prints a line for CASES each and writes N x N of coarse, lidar and generator.
    #[test]
    #[ignore]
    fn measure() {
        let files = std::env::var("DF_IN").unwrap();
        let all: Vec<_> = std::thread::scope(|t| files.split_whitespace().map(|f| t.spawn(move || {
            let h: Vec<f32> = std::fs::read(f).unwrap().chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
            let m0 = h.iter().map(|v| f64::from(*v)).sum::<f64>() / 65536.0;
            let m: Vec<f64> = (0..64).map(|q| (0..1024).map(|k| f64::from(h[(q / 8 * 32 + k / 32) * 256 + q % 8 * 32 + k % 32])).sum::<f64>() / 1024.0 - m0).map(|v| (v * 10.0).round() / 10.0).collect();
            let c = spline(&m);
            let lidar: Vec<f32> = xy().map(|(x, y)| (f64::from(h[y as usize * 256 + x as usize]) - m0 - height(&c, x, y)) as f32).collect();
            let gens: Vec<Vec<f32>> = (0..4).map(|k| laid(&c, 4096.0 * f64::from(k))).collect();
            let base: Vec<f32> = xy().map(|(x, y)| height(&c, x, y) as f32).collect();
            let out: Vec<u8> = base.iter().chain(&lidar).chain(&gens[0]).flat_map(|v| v.to_le_bytes()).collect();
            std::fs::write(format!("{f}.out"), out).unwrap();
            let name = f.rsplit('/').next().unwrap().trim_end_matches(".f32").replace('_', " ");
            println!("{name} | {} | {}", line(&numbers(&c, &lidar)), m.iter().map(|v| format!("{:.0}", v * 10.0)).collect::<Vec<_>>().join(" "));
            (numbers(&c, &lidar), mean(&gens.iter().map(|g| numbers(&c, g)).collect::<Vec<_>>()))
        })).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect());
        for (a, b) in &all { println!("lidar {}\nmine  {}", line(a), line(b)); }
        let (a, b): (Vec<_>, Vec<_>) = all.into_iter().unzip();
        println!("MEAN lidar {}\nMEAN mine  {}", line(&mean(&a)), line(&mean(&b)));
    }

    /// Five windows no number above was chosen on (test squares, high Wasatch, 1 m lidar of 2020): centre
    /// E N (UTM 12 N) | slopes | octaves | ratios | pairs, all of the lidar | its 32 m block means, dm.
    const CASES: &str = "\
443200 4492310 | 10.0 12.9 16.6 21.0 25.6 38.2 | 0.130 0.227 0.346 0.415 0.386 | 1.92 1.68 1.24 | 5.91 0.99 0.69 7.00 | 428 394 364 318 307 299 329 363 183 174 158 143 171 212 258 277 -37 -10 16 65 108 146 174 190 -172 -104 -49 -2 42 74 96 108 -198 -154 -113 -60 -22 0 13 30 -250 -207 -159 -119 -86 -73 -58 -45 -310 -259 -209 -185 -158 -145 -130 -113 -358 -315 -267 -260 -225 -214 -197 -181
442785 4496550 | 13.4 16.3 19.7 24.0 28.7 35.2 | 0.109 0.183 0.250 0.277 0.367 | 1.66 1.36 1.15 | 7.42 0.61 0.38 6.00 | -315 -175 -2 182 362 460 532 594 -373 -259 -105 60 191 275 363 434 -376 -289 -184 -68 31 140 246 355 -373 -287 -196 -96 3 106 207 305 -369 -291 -202 -110 -14 79 177 292 -370 -297 -221 -135 -46 42 141 262 -379 -310 -232 -160 -72 35 182 341 -344 -289 -223 -102 32 137 260 437
438400 4494250 | 21.0 23.6 26.2 28.6 30.9 35.3 | 0.101 0.176 0.266 0.396 0.564 | 1.84 1.60 1.42 | 6.05 0.38 0.35 5.50 | -552 -435 -314 -189 -62 55 167 266 -588 -462 -329 -193 -58 74 206 329 -608 -491 -356 -210 -61 93 246 390 -585 -475 -362 -228 -84 69 220 400 -488 -433 -344 -217 -81 60 211 385 -331 -296 -273 -151 -21 118 293 584 -163 -135 -143 -26 112 280 504 948 7 44 140 281 377 596 953 1337
441270 4491870 | 17.8 21.5 25.5 29.7 34.1 43.6 | 0.153 0.260 0.376 0.463 0.514 | 1.82 1.76 1.42 | 6.90 3.73 0.55 5.50 | 685 620 565 510 466 476 445 428 455 414 381 348 324 323 309 228 241 211 211 196 180 176 182 107 65 45 59 51 47 36 6 -29 -62 -89 -77 -83 -82 -88 -141 -185 -178 -218 -217 -225 -213 -203 -244 -276 -311 -329 -354 -366 -345 -318 -311 -330 -448 -474 -492 -483 -454 -416 -380 -367
443330 4492320 | 10.4 13.0 16.2 19.8 23.9 31.7 | 0.110 0.180 0.246 0.308 0.376 | 1.83 1.66 1.43 | 5.39 0.38 0.32 5.50 | 275 251 266 301 303 322 344 357 111 150 195 216 209 221 233 232 44 80 113 128 126 131 134 132 -23 10 32 45 46 44 41 38 -89 -65 -49 -34 -31 -37 -43 -51 -153 -137 -124 -111 -106 -114 -127 -133 -222 -213 -196 -180 -175 -182 -198 -213 -290 -280 -264 -247 -248 -252 -264 -279";
    fn windows() -> Vec<(Numbers, Vec<f64>)> {
        CASES.lines().map(|l| {
            let p: Vec<Vec<f32>> = l.split('|').map(|q| q.split_whitespace().map(|x| x.parse().unwrap()).collect()).collect();
            let m: Vec<f64> = p[5].iter().map(|v| f64::from(*v) / 10.0).collect();
            (Numbers { slopes: p[1].clone(), octaves: p[2].clone(), ratio: p[3].clone(), pairs: p[4].clone() }, spline(&m))
        }).collect()
    }
    /// Margins set before the generator was first laid on these windows, on the mean over the five:
    /// slopes 2 degrees up to quantile 0.9 and 5 at 0.99 (blocks are not ours); octaves of 2 to 32 m
    /// 1.3 times (the four fit windows differ among themselves by 1.6 to 1.9); across over along 1.25 times;
    /// share of levee pairs 1.5 times and at least 2.5 times the control; their height 1.4 times, their half
    /// distance 1 m. The octave of 32 to 64 m is only printed: taking out the mean of 32 m cells empties it.
    #[test]
    fn held_out_lidar() {
        let ws = windows();
        assert_eq!(ws.len(), 5);
        let mine: Vec<Numbers> = std::thread::scope(|t| ws.iter().map(|(_, c)| t.spawn(|| mean(&[0, 1, 2, 3].map(|k| numbers(c, &laid(c, 4096.0 * f64::from(k))))))).collect::<Vec<_>>().into_iter().map(|h| h.join().unwrap()).collect());
        for ((l, _), m) in ws.iter().zip(&mine) { println!("lidar {}\nmine  {}", line(l), line(m)); }
        let (l, m) = (mean(&ws.iter().map(|w| w.0.clone()).collect::<Vec<_>>()), mean(&mine));
        println!("MEAN lidar {}\nMEAN mine  {}", line(&l), line(&m));
        let mut bad = vec![];
        let mut near = |what: &str, a: f32, b: f32, times: f32| if (a / b).ln().abs() > times.ln() { bad.push(format!("{what}: {a} against {b}")); };
        for k in 0..4 { near(&format!("octave {k}"), m.octaves[k], l.octaves[k], 1.3); }
        for k in 0..3 { near(&format!("ratio {k}"), m.ratio[k], l.ratio[k], 1.25); }
        near("share of pairs", m.pairs[0], l.pairs[0], 1.5);
        near("levee height", m.pairs[2], l.pairs[2], 1.4);
        for k in 0..6 { let d = (m.slopes[k] - l.slopes[k]).abs(); if d > if k < 5 { 2.0 } else { 5.0 } { bad.push(format!("slope quantile {k}: off by {d}")); } }
        if (m.pairs[3] - l.pairs[3]).abs() > 1.0 { bad.push("levee distance".into()); }
        if m.pairs[0] < 2.5 * m.pairs[1] { bad.push("pairs do not stand out of the roughness".into()); }
        assert!(bad.is_empty(), "{bad:?}");
    }
    #[test]
    fn mean_is_kept_and_edges_join() {
        let mut worst = 0.0f32;
        for (_, c) in windows() { for (a, b) in [(3.0, 3.0), (4.0, 3.0), (3.0, 4.0)] {
            let at = |x: f64, y: f64| relief(&place(&c, x, y, 0.0), SEED).dh;
            let (x0, y0) = (a * 32.0, b * 32.0);
            let m: f32 = (0..256).map(|k| at(x0 + f64::from(k % 16) * 2.0 + 1.0, y0 + f64::from(k / 16) * 2.0 + 1.0)).sum::<f32>() / 256.0;
            worst = worst.max(m.abs());
            for k in 0..32 {
                let q = f64::from(k) + 0.3;
                assert!((at(x0 - 1e-3, y0 + q) - at(x0 + 1e-3, y0 + q)).abs() < 0.01);
                assert!((at(x0 + q, y0 - 1e-3) - at(x0 + q, y0 + 1e-3)).abs() < 0.01);
            }
        } }
        println!("largest cell mean {worst} m");
        assert!(worst < 0.10, "cell mean {worst} m");
    }
    #[test]
    fn levees_hold_what_the_bed_lost() {
        let sum = |l: f32| (0..4000).map(|k| track(k as f32 * 1e-3 - 2.0, 1.0, [l, l])).sum::<f32>() * 1e-3;
        assert!(sum(BALANCED).abs() < 2e-3 && sum(1.1 * BALANCED) > 0.05, "{}", sum(BALANCED));
        assert!(track(0.0, 1.0, [0.5; 2]) == -1.0 && track(2.0, 1.0, [0.5; 2]) == 0.0);
        assert!(track(1.0, 1.0, [0.3, 0.5]) == 0.5 && track(-1.0, 1.0, [0.3, 0.5]) == 0.3);
    }
    #[test]
    fn same_address_same_bits() {
        let s = Site { cliff_above: 300.0, ..Site::flat(1234.5, 77.25, [0.2, 0.25], Ground::Colluvium) };
        assert_eq!(relief(&s, SEED), relief(&s, SEED));
        assert_ne!(raw(&s, SEED), raw(&s, [1, 2, 3, 4]));
    }
    #[test]
    fn weight_is_soft_and_in_its_place() {
        let w = |g: f32, cliff: f32, area: f32, bend: f32| weight(&Site { cliff_above: cliff, area, curv: [0.0, bend], ..Site::flat(0.0, 0.0, [0.0, g], Ground::Colluvium) });
        assert!(w(0.3, 400.0, 1e4, 0.0) == 1.0);
        assert!(w(0.05, 400.0, 1e4, 0.0) == 0.0 && w(0.7, 400.0, 1e4, 0.0) == 0.0 && w(0.3, 20.0, 1e4, 0.0) == 0.0);
        assert!(w(0.3, 400.0, 1e4, 0.02) == 0.0 && w(0.14, 400.0, 1e6, 0.0) == 0.0);
        for k in 0..1000 { let g = k as f32 * 1e-3; assert!((w(g, 300.0, 1e4, 0.0) - w(g + 1e-3, 300.0, 1e4, 0.0)).abs() < 0.03); }
    }
    #[test]
    #[ignore]
    fn cost() {
        let s: Vec<Site> = (0..40_000).map(|k| Site { cliff_above: 300.0, ..Site::flat(f64::from(k % 200), f64::from(k / 200), [0.2, 0.25], Ground::Colluvium) }).collect();
        let t = std::time::Instant::now();
        let m = s.iter().map(|s| raw(s, SEED)).sum::<f32>();
        println!("{:.2} us a call, mean {}", t.elapsed().as_secs_f64() * 1e6 / s.len() as f64, m / s.len() as f32);
    }
}
