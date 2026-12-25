//! Playa and mudflat (form-playa, hash stream 19 x 256). Relief is centimetres: the first test is that
//! it stays as flat as the lidar of a real lake flat. Sources, numbers and what is estimated:
//! `docs/research/landforms/playa.md`.
//!
//! `raw` holds what a height page can hold (32 m to 2 m): old shore lines, branching channels, giant
//! fissure polygons, plant mounds, wind streaks, the mud's own swell. `fine` holds salt ridges (2.3 m
//! polygons) and mud plates (0.6 m), which pages of 1.1 m average away.
#![allow(clippy::approx_constant, clippy::inconsistent_digit_grouping, clippy::manual_is_multiple_of, clippy::manual_range_contains, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]
#![allow(dead_code)]
use super::site;
use site::{hash, unit, zero_mean, Ground, Relief, Site};

const S: u32 = 19 * 256;
/// Heights in m. Tuned on the fit windows (lidar tiles 422_4434, 425_4430, 425_4431), never on the test tile.
const SWELL: [(u32, f32); 4] = [(19, 0.012), (20, 0.010), (21, 0.008), (22, 0.007)];
const STREAK: f32 = 0.012;
/// Metres of height per step in which one old shore line can lie.
const STRAND_STEP: f32 = 0.4;
/// Direction the strong wind blows to (east, north): from the south-south-west ahead of fronts. Estimate.
const WIND: [f32; 2] = [0.42, 0.91];

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// 1 at 0, 0 with zero slope from 1 on.
fn bump(r2: f32) -> f32 { let t = (1.0 - r2).max(0.0); t * t }

/// Four independent smooth fields, 0 to 1, from the corners of the cells of `level`.
fn fields(s: &Site, seed: [u32; 4], level: u32, stream: u32) -> [f32; 4] {
    let ((ci, cj), [u, v]) = (s.cell(level), s.uv(level));
    let (u, v) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
    let mut f = [0.0; 4];
    for (a, b, w) in [(0, 0, (1.0 - u) * (1.0 - v)), (1, 0, u * (1.0 - v)), (0, 1, (1.0 - u) * v), (1, 1, u * v)] {
        let h = hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), stream);
        for k in 0..4 { f[k] += w * unit(h[k]); }
    }
    f
}

/// The place moved by metres (east, north).
fn shifted(s: &Site, x: f32, y: f32) -> Site {
    let m = s.metric;
    let k = (1u32 << 14) as f32 / (m[0][0] * m[1][1] - m[0][1] * m[1][0]);
    s.moved(((x * m[1][1] - y * m[1][0]) * k) as i32, ((y * m[0][0] - x * m[0][1]) * k) as i32)
}

/// Metres to the border between the two nearest of the jittered points, one per cell of `level`. Every
/// other row is set off by half a cell, or the borders follow the grid. 5 x 5 cells: a point leaves the
/// middle of its cell by up to 0.6 widths.
fn polygon(s: &Site, seed: [u32; 4], level: u32, stream: u32) -> f32 {
    let m = s.metric;
    let k = 0.5f32.powi(level as i32 - 18);
    let (ci, cj) = s.cell(level);
    let (mut a, mut b) = (f32::MAX, f32::MAX);
    for q in 0..25u32 {
        let (x, y) = (ci.wrapping_add(q % 5).wrapping_sub(2), cj.wrapping_add(q / 5).wrapping_sub(2));
        let (h, d) = (hash(seed, s.face, level, x, y, stream), s.from_cell(level, x, y));
        let (u, v) = ((0.7 * unit(h[0]) - 0.6 + 0.5 * (y & 1) as f32) * k, (0.7 * unit(h[1]) - 0.35) * k);
        let (e, n) = (d[0] - u * m[0][0] - v * m[1][0], d[1] - u * m[0][1] - v * m[1][1]);
        let r = e * e + n * n;
        if r < a { (a, b) = (r, a); } else if r < b { b = r; }
    }
    (b.sqrt() - a.sqrt()) * 0.5
}

/// Channels: depth in m. A trunk joins one point per level-16 cell (130 to 150 m) to its lowest neighbour;
/// points of level 20 (8 m) within a quarter of a trunk cell run to one of the neighbours nearer to the
/// trunk, all to the same favourite, so branches meet, always join and always deepen toward the trunk
/// (after Gaillard et al. 2019, "Dendry").
/// Who joins whom is decided in integers only (units of level 28, about 4 cm).
fn channels(s: &Site, seed: [u32; 4], trunk: f32) -> f32 {
    const T: i64 = 4096; // a trunk cell in level-28 units
    const CAP: i64 = T / 4;
    let (ti, tj) = s.cell(16);
    let mut h = [[0u32; 4]; 49];
    let mut p = [0u32; 49];
    // A slow tilt, one value per level-13 corner, makes trunks run on through several cells.
    let (gi, gj) = (ti.wrapping_sub(3) >> 3, tj.wrapping_sub(3) >> 3);
    let tilt: [u32; 9] = std::array::from_fn(|k| hash(seed, s.face, 13, gi.wrapping_add(k as u32 % 3), gj.wrapping_add(k as u32 / 3), S + 8)[0] & 1023);
    for k in 0..49u32 {
        let (x, y) = (ti.wrapping_add(k % 7).wrapping_sub(3), tj.wrapping_add(k / 7).wrapping_sub(3));
        let c = &mut h[k as usize];
        *c = hash(seed, s.face, 16, x, y, S + 9);
        let (a, b) = ((x >> 3).wrapping_sub(gi).min(1) as usize, (y >> 3).wrapping_sub(gj).min(1) as usize);
        let (u, v) = (x & 7, y & 7);
        p[k as usize] = (tilt[b * 3 + a] * (8 - u) * (8 - v) + tilt[b * 3 + a + 1] * u * (8 - v)
            + tilt[b * 3 + a + 3] * (8 - u) * v + tilt[b * 3 + a + 4] * u * v) / 16 + (c[2] & 1023);
    }
    let node = |k: usize| [(k as i64 % 7 - 3) * T + T / 4 + i64::from(h[k][0] % (T as u32 / 2)), (k as i64 / 7 - 3) * T + T / 4 + i64::from(h[k][1] % (T as u32 / 2))];
    // The place itself, in the same units from the corner of its trunk cell.
    let at = [(s.i & 0xFFFF) as f32 / 16.0, (s.j & 0xFFFF) as f32 / 16.0];
    let mut seg = [([0i64; 2], [0i64; 2]); 25];
    let mut n = 0;
    for y in 1..6usize { for x in 1..6usize {
        let k = y * 7 + x;
        let low = [k - 8, k - 7, k - 6, k - 1, k + 1, k + 6, k + 7, k + 8].into_iter().min_by_key(|&q| p[q]).unwrap_or(k);
        if p[low] >= p[k] { continue; }
        let (a, b) = (node(k), node(low));
        // Branch points used lie within 0.19 of a trunk cell, and look for a trunk within 0.25.
        let far = |q: usize| (a[q].min(b[q]) as f32) > at[q] + 0.46 * T as f32 || (a[q].max(b[q]) as f32) < at[q] - 0.46 * T as f32;
        if far(0) || far(1) { continue; }
        seg[n] = (a, b);
        n += 1;
    } }
    if n == 0 { return 0.0; }
    let m = s.metric.map(|r| r.map(|v| v / 1024.0));
    // Metres from the place to a line and how far along it.
    let reach = |a: [i64; 2], b: [i64; 2]| {
        let to = |q: [i64; 2]| { let (u, v) = (q[0] as f32 - at[0], q[1] as f32 - at[1]);
            [u * m[0][0] + v * m[1][0], u * m[0][1] + v * m[1][1]] };
        let (a, b) = (to(a), to(b));
        let d = [b[0] - a[0], b[1] - a[1]];
        let t = (-(a[0] * d[0] + a[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-6)).clamp(0.0, 1.0);
        let e = [a[0] + t * d[0], a[1] + t * d[1]];
        (e[0] * e[0] + e[1] * e[1], t)
    };
    let mut deep = 0.0f32;
    let wide = 1.4 + 7.0 * trunk;
    for &(a, b) in &seg[..n] { deep = deep.max(trunk * bump(reach(a, b).0 / (wide * wide))); }
    // Branch points: 5 x 5 cells of level 20, each with its distance to the trunk and the nearest point on it.
    let (bi, bj) = s.cell(20);
    let (oi, oj) = (i64::from(bi & 15) - 2, i64::from(bj & 15) - 2);
    let q: [([i64; 2], i64, [i64; 2], u32); 25] = std::array::from_fn(|k| {
        let (x, y) = (k as u32 % 5, k as u32 / 5);
        let c = hash(seed, s.face, 20, bi.wrapping_add(x).wrapping_sub(2), bj.wrapping_add(y).wrapping_sub(2), S + 10);
        let z = [(oi + i64::from(x)) * 256 + 64 + i64::from(c[0] & 127), (oj + i64::from(y)) * 256 + 64 + i64::from(c[1] & 127)];
        let (mut best, mut foot) = (CAP * CAP, z);
        for &(a, b) in &seg[..n] {
            let d = [b[0] - a[0], b[1] - a[1]];
            let l = d[0] * d[0] + d[1] * d[1];
            let t = ((z[0] - a[0]) * d[0] + (z[1] - a[1]) * d[1]).clamp(0, l);
            let f = [a[0] + d[0] * t / l, a[1] + d[1] * t / l];
            let r = (f[0] - z[0]).pow(2) + (f[1] - z[1]).pow(2);
            if r < best { (best, foot) = (r, f); }
        }
        (z, best, foot, c[2])
    });
    // The nearest branch left out keeps a quarter cell away.
    let lane = 0.25 * s.width(20);
    let near = |r: i64| { let t = 1.0 - (r as f32).sqrt() / CAP as f32; t * t.max(0.0).sqrt() };
    for y in 1..4usize { for x in 1..4usize {
        let k = y * 5 + x;
        let (z, r, foot, _) = q[k];
        if r >= CAP * CAP { continue; }
        let (to, end) = if r < 230 * 230 { (foot, 1.0) } else {
            let low = [k - 6, k - 5, k - 4, k - 1, k + 1, k + 4, k + 5, k + 6].into_iter().filter(|&w| q[w].1 < r).min_by_key(|&w| q[w].3);
            let Some(low) = low else { continue };
            (q[low].0, near(q[low].1))
        };
        let (d2, t) = reach(z, to);
        let d = 0.6 * trunk * (near(r) * (1.0 - t) + end * t);
        let w = (0.8 + 6.0 * d).min(lane);
        deep = deep.max(d * bump(d2 / (w * w)));
    } }
    deep
}

/// Old shore lines: at most one per 0.4 m of height, the same height everywhere, a low ridge with a
/// lower one below it. `wander` in m moves the line, `keep` 0 to 1 breaks it.
fn strand(s: &Site, seed: [u32; 4], wander: f32, keep: f32) -> f32 {
    let slope = s.slope();
    let amp = 1.0 - smooth(0.004, 0.006, slope);
    if amp <= 0.0 { return 0.0; }
    let k = (s.elev / STRAND_STEP).floor();
    let h = hash(seed, 0, 0, k as i32 as u32, 0, S + 11);
    if h[0] & 3 == 0 { return 0.0; }
    let z = (0.4 + 0.2 * unit(h[1])) * STRAND_STEP;
    let x = (s.elev - k * STRAND_STEP - z) / slope.max(3e-4);
    // The line may only wander where that cannot carry it out of its step of height.
    let x = x + wander * (1.0 - smooth(0.002, 0.004, slope));
    amp * keep * (0.05 + 0.07 * unit(h[2])) * (bump((x / 9.0).powi(2)) + 0.45 * bump(((x + 14.0) / 6.0).powi(2)))
}

/// Height added in m, before the cell mean is taken out.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 {
    let zone = fields(s, seed, 15, S);
    let veil = fields(s, seed, 17, S + 1);
    let bend = fields(s, seed, 19, S + 2);
    let w = shifted(s, 9.0 * (bend[0] - 0.5) + 30.0 * (veil[2] - 0.5), 9.0 * (bend[1] - 0.5) + 30.0 * (veil[3] - 0.5));
    let mut h = 0.0;
    for (k, (level, a)) in SWELL.into_iter().enumerate() {
        h += a * 2.0 * (if level == 19 { bend[2] } else { fields(s, seed, level, S + 2 + k as u32)[2] } - 0.5);
    }
    // Wind streaks: one noise of 8 m drawn out over 28 m.
    for t in -1i32..=1 {
        let d = 10.0 * t as f32;
        h += STREAK * 0.55 * (fields(&shifted(s, d * WIND[0], d * WIND[1]), seed, 20, S + 6)[0] - 0.5);
    }
    h += strand(s, seed, 44.0 * (veil[0] - 0.5) + 8.0 * (bend[3] - 0.5), smooth(0.25, 0.55, veil[1]));
    // Giant fissures: mostly healed, so a shallow trough.
    let open = smooth(0.58, 0.78, 0.75 * zone[2] + 0.25 * veil[1]);
    if open > 0.0 && s.ground == Ground::Playa { h -= 0.10 * open * bump((polygon(&w, seed, 17, S + 7) / 1.5).powi(2)); }
    // Channels: where a basin gathers water.
    let wet = smooth(0.64, 0.80, zone[0]);
    if wet > 0.0 { h -= channels(&w, seed, wet * (0.18 + 0.32 * smooth(4.0, 6.5, s.area.max(1.0).log10()))); }
    // Mounds of dust and roots under plants, on ground they have raised a little.
    let green = smooth(0.52, 0.80, 0.5 * zone[1] + 0.5 * veil[0]);
    if green > 0.0 {
        h += 0.04 * green;
        for (x, y) in s.around(20) {
            let (c, d) = (hash(seed, s.face, 20, x, y, S + 12), s.from_cell(20, x, y));
            let grown = (3.0 * (0.75 * green - unit(c[0]))).clamp(0.0, 1.0);
            if grown == 0.0 { continue; }
            let (e, n, u) = (d[0] - 6.0 * unit(c[1]) + 3.0, d[1] - 6.0 * unit(c[2]) + 3.0, unit(c[3]));
            let r = 1.6 + 3.0 * u * u;
            h += grown * (0.035 + 0.09 * u * u * u) * bump((e * e + n * n) / (r * r));
        }
    }
    h
}

/// Relief too fine for height pages, zero mean by itself to 1 mm: salt ridges round polygons of 2.3 m
/// in patches, and mud plates of 0.6 m with open cracks elsewhere. Not in `raw`; add it where the
/// sampling is 0.1 m or finer. Smaller plates (12 cm, 3 cm) belong to `soil`.
pub fn fine(s: &Site, seed: [u32; 4]) -> f32 {
    let salt = smooth(0.50, 0.70, fields(s, seed, 16, S + 13)[0]);
    let mut h = 0.0;
    if salt > 0.0 {
        let b = fields(s, seed, 22, S + 16);
        let e = polygon(&shifted(s, 1.2 * (b[0] - 0.5), 1.2 * (b[1] - 0.5)), seed, 22, S + 14);
        h += salt * (0.045 * bump((e / (0.16 + 0.24 * b[2])).powi(2)) - 0.0133);
    }
    if salt < 1.0 {
        let b = fields(s, seed, 24, S + 17);
        let e = polygon(&shifted(s, 0.3 * (b[0] - 0.5), 0.3 * (b[1] - 0.5)), seed, 24, S + 15);
        h += (1.0 - salt) * (0.0020 - 0.020 * bump((e / (0.012 + 0.020 * b[2])).powi(2)));
    }
    h
}

/// How much this landform belongs here, 0 to 1: kind of ground, and flat. The slope is that of the
/// level-18 surface; outside the lidar it carries the 30 m data's own noise, so the limit is generous.
pub fn weight(s: &Site) -> f32 {
    let ground = match s.ground { Ground::Playa => 1.0, Ground::LakeBeds => 0.7, Ground::Alluvium => 0.25, _ => 0.0 };
    ground * (1.0 - s.rock.clamp(0.0, 1.0)) * (1.0 - smooth(0.006, 0.02, s.slope()))
}

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose: 0.0, d50: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use site::stats;
    const SEED: [u32; 4] = [7, 11, 13, 17];

    fn at(x: f64, y: f64, slope: f32) -> Site {
        let mut s = Site::flat(x, y, [slope, 0.0], Ground::Playa);
        s.elev = 1283.0 + slope * x as f32;
        s.area = 1e5;
        s
    }
    fn quantile(v: &mut [f32], q: f64) -> f32 { v.sort_by(f32::total_cmp); v[((v.len() - 1) as f64 * q).round() as usize] }

    /// 128 x 128 heights 0.5 m apart on whole level-18 cells, cell means out as form-sum takes them out.
    fn window(c: u32) -> Vec<f32> {
        let (x0, y0) = (f64::from(c % 12) * 448.0, f64::from(c / 12) * 512.0);
        let mut h: Vec<f32> = (0..128 * 128).map(|k| raw(&at(x0 + f64::from(k % 128) * 0.5 + 0.25, y0 + f64::from(k / 128) * 0.5 + 0.25, 0.001), SEED)).collect();
        for q in 0..4 {
            let cell = |k: usize| k % 128 / 64 + k / 128 / 64 * 2 == q;
            let m = (0..h.len()).filter(|&k| cell(k)).map(|k| h[k]).sum::<f32>() / 4096.0;
            for k in 0..h.len() { if cell(k) { h[k] -= m; } }
        }
        h
    }

    /// Lidar of a natural lake flat (south shore of Utah Lake, UGRC 2013, 0.5 m), 64 m windows with a
    /// slope under 1 percent, minus the bilinear surface of their 32 m means. Octave relief in m for
    /// wavelengths of 1 to 2, 2 to 4, 4 to 8, 8 to 16 and 16 to 32 m.
    /// TEST tile valley_floor_424_4430 (UTM 12 N 424000 to 425000 E, 4430000 to 4431000 N), 139 windows.
    const TEST_MEDIAN: [f32; 5] = [0.0114, 0.0101, 0.0087, 0.0078, 0.0081];
    const TEST_Q90: [f32; 5] = [0.0134, 0.0151, 0.0175, 0.0206, 0.0238];
    /// Quietest tenth of fit tile 425_4430, taken as the instrument's noise.
    const NOISE: [f32; 5] = [0.0107, 0.0086, 0.0063, 0.0042, 0.0025];

    #[test]
    fn as_flat_as_the_lidar() {
        let (mut oct, mut low, mut high) = (vec![vec![]; 5], 0, 0);
        for c in 0..72 {
            let h = window(c);
            for (k, v) in stats::octaves(&h, 128).into_iter().take(5).enumerate() { oct[k].push(v); }
            low += h.iter().filter(|v| **v < -0.06).count();
            high += h.iter().filter(|v| **v > 0.06).count();
        }
        let n = (72 * 128 * 128) as f32;
        println!("below -6 cm {:.4} (fit 0.008 to 0.022, test 0.032), above 6 cm {:.4} (fit 0.016 to 0.024, test 0.041)", low as f32 / n, high as f32 / n);
        let mut bad = vec![];
        for k in 0..5 {
            let (m, q) = (quantile(&mut oct[k], 0.5), quantile(&mut oct[k], 0.9));
            let clean = |v: f32| (v * v - NOISE[k] * NOISE[k]).max(0.0).sqrt();
            println!("octave {k}: median {m:.4} (raw limit {:.4}, less noise {:.4}), q90 {q:.4} (less noise {:.4})", TEST_MEDIAN[k], clean(TEST_MEDIAN[k]), clean(TEST_Q90[k]));
            // Never rougher than the lidar with its noise.
            if m > TEST_MEDIAN[k] || q > TEST_Q90[k] * 1.5 { bad.push(format!("octave {k} too rough")); }
            // Within a factor 2 of the lidar less its noise: the four tiles differ among themselves by 2.
            // Shorter than 2 m the lidar is noise, so there is only the upper limit.
            if k > 0 { for (g, l) in [(m, clean(TEST_MEDIAN[k])), (q, clean(TEST_Q90[k]))] {
                if g < l / 2.0 || g > l * 2.0 { bad.push(format!("octave {k}: {g:.4} against {l:.4}")); }
            } }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }

    #[test]
    fn mean_edges_and_bits() {
        let mut worst = 0.0f32;
        for c in 0..40 {
            let (x, y) = (f64::from(c) * 352.0, f64::from(c % 7) * 992.0);
            let f = |a: f64, b: f64| relief(&at(x + a, y + b, 0.001), SEED).dh;
            let mut m = 0.0;
            for k in 0..1024 { m += f(f64::from(k % 32) + 0.5, f64::from(k / 32) + 0.5) / 1024.0; }
            worst = worst.max(m.abs());
            for t in 0..32 {
                let t = f64::from(t) + 0.3;
                assert!((f(-0.001, t) - f(0.001, t)).abs() < 0.001 && (f(t, -0.001) - f(t, 0.001)).abs() < 0.001, "edge of cell {c}");
            }
            assert_eq!(f(5.0, 6.0).to_bits(), f(5.0, 6.0).to_bits());
        }
        // 0.01 m is what site.rs asks of its own 64-point mean; narrow channels fall between the points.
        println!("largest cell mean {worst:.4} m");
        assert!(worst < 0.01);
    }

    /// No step anywhere: neighbours 2 cm apart differ by no more than a channel bank can.
    #[test]
    fn no_steps() {
        let (mut worst, mut fine_worst) = (0.0f32, 0.0f32);
        for l in 0..60 {
            let y = f64::from(l) * 137.31;
            let f = |k: u32| at(f64::from(k) * 0.02, y, 0.001);
            let (mut a, mut b) = (raw(&f(0), SEED), fine(&f(0), SEED));
            for k in 1..20_000 {
                let (s, t) = (raw(&f(k), SEED), fine(&f(k), SEED));
                (worst, fine_worst) = (worst.max((s - a).abs()), fine_worst.max((t - b).abs()));
                (a, b) = (s, t);
            }
        }
        println!("largest step over 2 cm: raw {worst:.4} m, fine {fine_worst:.4} m");
        assert!(worst < 0.012 && fine_worst < 0.022);
    }

    /// The channel net is worked out afresh at each place: everywhere it must be the same net.
    #[test]
    fn channels_are_one_net() {
        let (mut worst, mut hit) = (0.0f32, 0);
        for l in 0..60 {
            let mut a = 0.0;
            for k in 0..20_000 {
                let d = channels(&at(f64::from(k) * 0.02, f64::from(l) * 137.31, 0.0), SEED, 0.5);
                if k > 0 { worst = worst.max((d - a).abs()); }
                hit += u32::from(d > 0.02);
                a = d;
            }
        }
        println!("largest channel step over 2 cm {worst:.4} m, {:.3} of the line in a channel", hit as f32 / 1.2e6);
        // The steepest bank falls 1.54 x depth / width: 0.30 m in 2 m, 4.6 mm in 2 cm.
        assert!(worst < 0.005 && hit > 50_000);
    }

    #[test]
    fn fine_has_no_mean() {
        let (mut m, mut n) = ([0.0f64; 2], [0u32; 2]);
        for k in 0..1_000_000u32 {
            let s = at(f64::from(k % 1000) * 7.013, f64::from(k / 1000) * 7.013, 0.001);
            let salt = smooth(0.50, 0.70, fields(&s, SEED, 16, S + 13)[0]);
            for q in 0..2 { if salt == q as f32 { m[q] += f64::from(fine(&s, SEED)); n[q] += 1; } }
        }
        let m = [m[0] / f64::from(n[0]), m[1] / f64::from(n[1])];
        println!("fine mean: mud {:.5}, salt {:.5} m, salt share {:.2}", m[0], m[1], f64::from(n[1]) / 1e6);
        assert!(m[0].abs() < 0.001 && m[1].abs() < 0.001);
    }

    #[test]
    fn belongs_only_on_flat_playa() {
        let w = |g, s| weight(&Site::flat(0.0, 0.0, [s, 0.0], g));
        assert!(w(Ground::Playa, 0.001) == 1.0 && w(Ground::Playa, 0.03) == 0.0 && w(Ground::Quartzite, 0.0) == 0.0);
    }

    #[test]
    fn cost() {
        let t = std::time::Instant::now();
        let mut x = 0.0;
        for k in 0..400_000u32 { x += raw(&at(f64::from(k % 632) * 9.7, f64::from(k / 632) * 9.7, 0.001), SEED); }
        println!("{:.0} ns per raw call ({x:.1})", t.elapsed().as_nanos() as f64 / 4e5);
        let (t, mut n) = (std::time::Instant::now(), 0);
        for k in 0..400_000u32 {
            let s = at(f64::from(k % 632) * 9.7, f64::from(k / 632) * 9.7, 0.001);
            if fields(&s, SEED, 15, S)[0] > 0.56 { x += channels(&s, SEED, 0.3); n += 1; }
        }
        println!("channels: {n} calls, {:.0} ns each ({x:.1})", t.elapsed().as_nanos() as f64 / f64::from(n));
    }

    /// `PLAYA_OUT=file` writes 1000 x 1000 heights at 1 m for the picture, and FILE.fine beside it.
    #[test]
    fn picture() {
        let Ok(out) = std::env::var("PLAYA_OUT") else { return };
        let b: Vec<u8> = (0..1_000_000u32).flat_map(|k| raw(&at(f64::from(k % 1000), f64::from(k / 1000), 0.001), SEED).to_le_bytes()).collect();
        std::fs::write(&out, b).unwrap();
        // And 20 m of salt beside 20 m of mud, 5 cm apart, with `fine`.
        let salt = |x: f64| fields(&at(x, 40.0, 0.001), SEED, 16, S + 13)[0];
        let xs = (0..500).map(|k| f64::from(k) * 20.0);
        let edge = [xs.clone().max_by(|a, b| salt(*a).total_cmp(&salt(*b))).unwrap(), xs.min_by(|a, b| salt(*a).total_cmp(&salt(*b))).unwrap()];
        let b: Vec<u8> = (0..320_000u32).flat_map(|k| {
            let s = at(edge[(k / 160_000) as usize] + f64::from(k % 400) * 0.05, 30.0 + f64::from(k % 160_000 / 400) * 0.05, 0.001);
            (raw(&s, SEED) + fine(&s, SEED)).to_le_bytes()
        }).collect();
        std::fs::write(out + ".fine", b).unwrap();
    }
}
