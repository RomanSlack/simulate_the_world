//! Avalanche chutes, wavelengths 32 m to 0.5 m (stream 4 x 256): a scoured bed with low flutes down
//! the fall, and on the runout below it short leveed channels and lumps of debris.
//! Sources, lidar windows and numbers: docs/research/landforms/chutes.md.
#![allow(clippy::approx_constant, clippy::inconsistent_digit_grouping, clippy::manual_is_multiple_of, clippy::manual_range_contains, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]
#![allow(dead_code)]
use super::site;
use site::*;

const STREAM: u32 = 4 * 256;
/// Levels 17 (flutes and channels up to 110 m long, 25 to 30 m from one to the next) to 22 (2 m).
const TOP: u32 = 17;
const OCTAVES: u32 = 6;
/// Height of flutes and channels at level 17, m.
const FLUTE: f32 = 1.2;
const CHANNEL: f32 = 1.35;
/// Height of the lumps at level 18, m, and the factor per level: on the bed and on the runout.
const BED: [f32; 2] = [0.3, 0.57];
const RUN: [f32; 2] = [2.0, 0.52];

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// A hump: 1 at 0, zero with zero slope at 1.
fn hump(q: f32) -> f32 {
    let t = (1.0 - q).max(0.0);
    t * t
}

/// 1 on the scoured bed, 0 on the runout. Avalanches stop pushing up levees above about 25 degrees.
pub fn bed(s: &Site) -> f32 { smooth(0.34, 0.52, s.slope()) }

/// Height before the mean is taken out.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 {
    let m = &s.metric;
    let (down, bed) = (s.down(), bed(s));
    let mut h = 0.0;
    for k in 0..OCTAVES {
        let level = TOP + k;
        let size = 0.5f32.powi(k as i32 - 1);
        let w = s.width(level);
        let lump = |p: [f32; 2]| p[0] * p[1].powi(k as i32 - 1);
        let amp = lump(RUN) + (lump(BED) - lump(RUN)) * bed;
        // Drawn out down the fall at 32 m, round grains at 2 m.
        let fine = 0.25 * (k.max(1) - 1) as f32;
        let (long, wide) = (w * (0.95 - 0.25 * fine), w * (0.36 - 0.08 * bed) * (1.0 - fine) + w * 0.55 * fine);
        for (ci, cj) in s.around(level) {
            let r = hash(seed, s.face, level, ci, cj, STREAM);
            let d = s.from_cell(level, ci, cj);
            let (a, b) = ((unit(r[0]) - 0.5) * size, (unit(r[1]) - 0.5) * size);
            let d = [d[0] - a * m[0][0] - b * m[1][0], d[1] - a * m[0][1] - b * m[1][1]];
            let (u, v) = (d[0] * down[0] + d[1] * down[1], d[1] * down[0] - d[0] * down[1]);
            let high = 0.5 + 0.5 * unit(r[2]);
            if k > 0 {
                let sign = if r[3] & 1 == 0 { 1.0 } else { -1.0 };
                h += amp * sign * high * hump((u / long) * (u / long) + (v / wide) * (v / wide));
            }
            if k < 2 {
                let along = (2.0 * high - 0.9) * size * 0.5 * hump(u * u / (0.81 * w * w));
                // A low rib between two flutes; its section has mean zero.
                let x = v / (0.42 * w);
                h += FLUTE * bed * along * hump(x * x) * (1.0 - 7.0 * x * x);
                // A channel with a levee on either side, winding a little; mean zero again.
                let x = (v / (0.055 * w) + 0.6 * (6.0 * u / w + unit(r[3]) * std::f32::consts::TAU).sin()).abs();
                let e = (x - 1.5) / 0.8;
                h += CHANNEL * (1.0 - bed) * along * (0.625 * hump(e * e) - hump(x * x));
            }
        }
    }
    // Level ground has no fall to run along.
    h * smooth(0.04, 0.14, s.slope())
}

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    let dh = zero_mean(s, |p| raw(p, seed));
    let run = 1.0 - bed(s);
    // Estimates: what stands above the mean on the runout is debris, stones about a hand wide. The size does
    // not fade with the cover, or stones would shrink to nothing at its edge. `+ 0.0` turns -0 into 0.
    Relief { dh, loose: run * dh.max(0.0) + 0.0, d50: 0.1 }
}

/// How much an avalanche path belongs here: a steep open hollow that gathers snow, or the easier
/// ground below it. Narrow sharp hollows (over 0.012 per m across the fall) are gullies.
pub fn weight(s: &Site) -> f32 {
    let (g, across) = (s.slope(), s.curv[1]);
    let open = 1.0 - smooth(0.007, 0.013, across);
    // The middle of a wide flat floor has no curvature: there the water gathered from above tells.
    let gathers = 1.0 - (1.0 - smooth(0.0010, 0.0035, across)) * (1.0 - smooth(5e3, 2e4, s.area));
    let track = gathers * smooth(1e3, 5e3, s.area) * smooth(0.36, 0.50, g) * (1.0 - smooth(0.72, 0.90, g))
        * smooth(20.0, 80.0, s.cliff_above);
    // Water runs in threads over a cone, snow spreads: beside the thread height above it decides.
    let below = smooth(2e4, 6e4, s.area).max(0.5 - 0.5 * smooth(20.0, 50.0, s.above_channel));
    let runout = below * smooth(0.11, 0.17, g) * (1.0 - smooth(0.36, 0.50, g))
        * smooth(100.0, 200.0, s.cliff_above);
    // Snow deep enough every winter, and more of it out of the sun and the west wind (estimates).
    let snow = smooth(1700.0, 2200.0, s.elev) * (0.85 + 0.15 * s.aspect().cos());
    (track + runout) * open * snow * (1.0 - smooth(0.10, 0.40, s.rock))
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: [u32; 4] = [7, 11, 13, 17];

    /// The place `x`, `y` metres from the middle of a window whose surface has this gradient there
    /// and this curvature along and across the fall.
    fn at(w: usize, g: [f32; 2], curv: [f32; 2], x: f32, y: f32) -> Site {
        let s = Site { curv, ..Site::flat(4096.0 * w as f64 + 7.0, 2048.0 * w as f64 + 11.0, g, Ground::Colluvium) };
        s.moved((x / 32.0 * 16384.0) as i32, (y / 32.0 * 16384.0) as i32)
    }

    /// Takes the best quadratic surface out of a square window, and returns it.
    fn detrend(h: &mut [f32], n: usize) {
        let row = |c: usize| { let (x, y) = ((c % n) as f64 / n as f64 - 0.5, (c / n) as f64 / n as f64 - 0.5);
            [1.0, x, y, x * x, x * y, y * y] };
        let mut m = [[0.0f64; 7]; 6];
        for (c, v) in h.iter().enumerate() { let r = row(c);
            for i in 0..6 { for j in 0..6 { m[i][j] += r[i] * r[j]; } m[i][6] += r[i] * f64::from(*v); } }
        for i in 0..6 { let p = m[i];
            for (k, q) in m.iter_mut().enumerate() { if k != i { let f = q[i] / p[i]; for j in 0..7 { q[j] -= f * p[j]; } } } }
        for (c, v) in h.iter_mut().enumerate() { let r = row(c);
            *v -= (0..6).map(|i| r[i] * m[i][6] / m[i][i]).sum::<f64>() as f32; }
    }

    /// Lidar windows of 64 m in squares marked test: east, north (UTM 12), gradient, curvature along and
    /// across the fall, octaves (blocks of 1, 2, 4, 8 m, quadratic surface out), slope p50 and p90.
    type Window = (u32, u32, [f32; 2], [f32; 2], [f32; 4], [f32; 2]);
    const BEDS: [Window; 4] = [
        (442152, 4493520, [0.539, -0.314], [0.0019, 0.0027], [0.053, 0.095, 0.156, 0.202], [32.4, 34.8]),
        (442616, 4493664, [-0.141, -0.518], [0.0021, 0.0086], [0.049, 0.084, 0.140, 0.227], [29.3, 32.3]),
        (438360, 4494408, [0.426, 0.354], [0.0056, 0.0066], [0.061, 0.112, 0.204, 0.336], [31.0, 35.5]),
        (439448, 4493960, [-0.409, -0.347], [0.0028, 0.0045], [0.079, 0.146, 0.244, 0.399], [28.2, 32.6]),
    ];
    const RUNOUTS: [Window; 11] = [
        (443280, 4492300, [0.042, 0.243], [0.0009, -0.0003], [0.110, 0.187, 0.249, 0.301], [16.2, 23.8]),
        (443310, 4492250, [0.039, 0.219], [0.0001, -0.0003], [0.097, 0.156, 0.219, 0.280], [14.4, 21.7]),
        (443180, 4492240, [0.076, 0.198], [0.0007, -0.0013], [0.106, 0.183, 0.303, 0.431], [15.1, 22.9]),
        (441460, 4491860, [0.129, 0.188], [0.0000, 0.0048], [0.104, 0.183, 0.265, 0.358], [15.7, 23.3]),
        (441400, 4491800, [0.087, 0.125], [0.0012, 0.0045], [0.107, 0.184, 0.269, 0.409], [13.3, 21.0]),
        (441440, 4491810, [0.152, 0.112], [0.0007, 0.0008], [0.101, 0.169, 0.262, 0.357], [13.5, 20.9]),
        (441980, 4491950, [0.155, 0.313], [0.0019, 0.0012], [0.148, 0.252, 0.386, 0.599], [22.4, 32.3]),
        (438424, 4491560, [-0.043, 0.196], [0.0010, -0.0011], [0.128, 0.230, 0.370, 0.506], [15.0, 25.0]),
        (443304, 4492432, [0.090, 0.247], [0.0006, -0.0018], [0.171, 0.289, 0.465, 0.608], [19.3, 29.8]),
        (443380, 4492330, [0.002, 0.258], [0.0004, -0.0012], [0.106, 0.185, 0.313, 0.248], [16.9, 23.5]),
        (443210, 4492370, [0.123, 0.199], [0.0004, 0.0009], [0.153, 0.272, 0.453, 0.621], [17.7, 29.3]),
    ];
    fn median(mut v: Vec<f32>) -> f32 { v.sort_by(f32::total_cmp); (v[v.len() / 2] + v[(v.len() - 1) / 2]) / 2.0 }

    fn compare(windows: &[Window], margin: f32) {
        let n = 64;
        let (mut ours, mut real) = (vec![vec![]; 6], vec![vec![]; 6]);
        for (w, &(.., g, curv, oct, slope)) in windows.iter().enumerate() {
            let place = |c: usize| at(w, g, curv, (c % n) as f32 - 31.5, (c / n) as f32 - 31.5);
            let mut h: Vec<f32> = (0..n * n).map(|c| relief(&place(c), SEED).dh).collect();
            detrend(&mut h, n);
            let o = stats::octaves(&h, n);
            let base = at(w, g, curv, 0.0, 0.0).elev;
            for (c, v) in h.iter_mut().enumerate() { *v += place(c).elev - base; }
            let s = stats::slopes(&h, n, 1.0);
            for k in 0..4 { ours[k].push(o[k]); real[k].push(oct[k]); }
            for (k, q) in [(4, 2), (5, 4)] { ours[k].push(s[q]); real[k].push(slope[k - 4]); }
        }
        let m: Vec<(f32, f32)> = ours.into_iter().zip(real).map(|(a, b)| (median(a), median(b))).collect();
        println!("ours, lidar: {m:.3?}");
        for (a, b) in &m[..4] { assert!((a / b).ln().abs() < margin.ln(), "octave {a} against {b}"); }
        for (a, b) in &m[4..] { assert!((a - b).abs() < 5.0, "slope {a} against {b}"); }
    }

    // The bed windows and the last four runouts are blind. The first seven runouts were seen once: the first
    // constants were 1.9 times too rough there, and the second set was then fitted to more fit windows.
    // Margins were set before the first look at test windows: the spread of the fit windows round their
    // own median (bed 0.040 to 0.073 round 0.050, runout 0.087 to 0.169 round 0.143).
    #[test]
    fn bed_is_as_smooth_as_the_lidar() { compare(&BEDS, 1.5); }
    #[test]
    fn runout_is_as_rough_as_the_lidar() { compare(&RUNOUTS, 1.6); }

    #[test]
    fn mean_is_kept_and_edges_join() {
        for (g, c) in [([0.1, 0.55], 0), ([0.18, -0.1], 1), ([-0.3, 0.25], 2)] {
            let f = |x: f64, y: f64| relief(&Site::flat(32.0 * f64::from(c) + x, y, g, Ground::Colluvium), SEED).dh;
            let mut m = 0.0;
            for k in 0..4096 { m += f(f64::from(k % 64) * 0.5 + 0.25, f64::from(k / 64) * 0.5 + 0.25) / 4096.0; }
            assert!(m.abs() < 0.03, "mean {m}");
            for y in [3.0, 9.0, 21.0, 30.0] {
                assert!((f(31.998, y) - f(32.002, y)).abs() < 0.02);
                assert!((f(y, 31.998) - f(y, 32.002)).abs() < 0.02);
            }
        }
    }

    #[test]
    fn same_address_same_bits_and_no_nan() {
        for g in [[0.0, 0.0], [1e-7, 0.0], [0.2, 0.1], [3.0, 1.0]] {
            let s = Site::flat(12.3, 4.5, g, Ground::Till);
            assert_eq!(relief(&s, SEED).dh.to_bits(), relief(&s, SEED).dh.to_bits());
            assert!(relief(&s, SEED).dh.is_finite() && weight(&s).is_finite());
        }
        assert_ne!(raw(&Site::flat(12.3, 4.5, [0.2, 0.1], Ground::Till), SEED), raw(&Site::flat(12.3, 4.5, [0.2, 0.1], Ground::Till), [1, 2, 3, 4]));
    }

    #[test]
    fn weight_knows_the_places() {
        // form-place, 9610f4e31: elevation, slope, curvature along and across, area, above channel, cliff above, rock.
        let w = |f: [f32; 8]| weight(&Site { elev: f[0], curv: [f[2], f[3]], area: f[4], above_channel: f[5], cliff_above: f[6],
            rock: f[7], ..Site::flat(0.0, 0.0, [f[1], 0.0], Ground::Colluvium) });
        assert!(w([2203.8, 0.224, 0.00048, 0.00102, 136524.0, 1.4, 190.6, 0.0]) > 0.7); // cone, channels beside it
        assert!(w([2450.8, 0.411, 0.00193, -0.00089, 75749.0, 15.6, 293.6, 0.001]) > 0.7); // cone below a chute
        assert!(w([2665.2, 0.546, -0.00067, 0.00144, 5709.0, 151.5, 8.4, 0.0]) < 0.05); // smooth soil slope
        assert!(w([2373.0, 0.389, 0.00426, 0.01791, 193499.0, 0.8, 315.5, 0.013]) < 0.05); // gully, moved up 600 m into the snow
        assert!(w([2610.2, 0.704, -0.0029, -0.00673, 668.0, 399.0, 111.0, 0.222]) < 0.05); // crest
        assert!(w([1291.0, 0.002, -0.00018, -0.00017, 341.0, 0.5, 0.0, 0.0]) < 0.05); // floodplain
    }

    #[test]
    fn cost() {
        let t = std::time::Instant::now();
        let mut h = 0.0;
        for k in 0..20_000 { h += raw(&Site::flat(f64::from(k) * 0.7, 5.0, [0.3, 0.2], Ground::Colluvium), SEED); }
        println!("raw: {:.2} us a call ({h})", t.elapsed().as_secs_f64() * 1e6 / 20_000.0);
    }
}
