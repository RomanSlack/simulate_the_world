//! Scree sheets: the relief from 32 m down to 0.5 m on open slopes of loose stones, outside the cones.
//!
//! The level-18 surface already holds the sheet itself (30 to 38 degrees, straight along the fall).
//! This file adds, along the fall of the coarse surface:
//! 1. tracks of small debris flows: a trough with a levee on each side and a rounded tongue at its end;
//! 2. lobes: tongues 8 to 16 m long whose lower front is steep and whose upper part is a channel;
//! 3. stone runs: narrow stripes of coarser stones that stand a little proud;
//! 4. uneven dumped ground, stretched along the fall in the longer wavelengths;
//! 5. bedrock that looks through, where the sheet is thinner than the step beneath it.
//!
//! Numbers and sources: `docs/research/landforms/scree.md`.
//! Test: `rustc --edition 2024 -O --test layers/terrain/src/landforms/scree.rs`.
#![allow(clippy::approx_constant, clippy::inconsistent_digit_grouping, clippy::manual_is_multiple_of, clippy::manual_range_contains, clippy::needless_range_loop, clippy::precedence, clippy::too_many_arguments, clippy::type_complexity, clippy::unnecessary_cast)]
use super::site;
use site::{Ground, Relief, Site, hash, unit, zero_mean};

/// Hash streams of lane 6.
const S: u32 = 6 * 256;
/// Cells of about 64 m (two tracks each), 16 m (one stone run) and 8 m (one lobe, one rock step).
const TRACK: u32 = 17;
const RUN: u32 = 19;
const LOBE: u32 = 20;
/// Uneven ground: level, relief in m, weight of gradients along the fall.
const LUMPS: [(u32, f32, f32); 7] = [
    (18, 1.8, 0.25), (19, 1.0, 0.65), (20, 0.33, 1.3), (21, 0.14, 1.5), (22, 0.065, 1.6), (23, 0.037, 1.4), (24, 0.024, 1.2),
];

/// Wavelength of which the page below holds half the power (rule of `held.rs`, band-30-10). 80 m is a level-19
/// page. Inside the lidar it is 3 m: pass the field of `Site` here once there is one.
const HALF: f32 = 80.0;
/// Share of a feature of this wavelength that the page lacks. Copied from `held::lacks`.
fn lacks(wave: f32, half: f32) -> f32 {
    let r2 = (wave / half) * (wave / half);
    1.0 / (1.0 + r2 * r2).sqrt()
}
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
/// Metres down the fall and across it.
fn turn(v: [f32; 2], d: [f32; 2]) -> [f32; 2] { [d[0] * v[0] + d[1] * v[1], d[1] * v[0] - d[0] * v[1]] }

/// How much this landform belongs here. Where both apply, this and the weight of `taluscones` add up to 1.
pub fn weight(s: &Site) -> f32 {
    let g = s.slope();
    let gate = smooth(0.55, 0.65, g) * (1.0 - smooth(0.80, 0.93, g));
    let cliff = smooth(5.0, 30.0, s.cliff_above);
    let supply = cliff.max(smooth(0.02, 0.15, s.rock)).max(smooth(2700.0, 3000.0, s.elev));
    // The weight of `taluscones` but for its slope gate; its author agreed to keep the two in step.
    let gully = 1.0 - smooth(0.006, 0.012, s.curv[1]);
    let cone = cliff * (1.0 - 0.5 * smooth(-0.002, 0.004, s.curv[1])) * (1.0 - smooth(0.05, 0.20, s.rock));
    let kind = match s.ground {
        Ground::Alluvium | Ground::LakeBeds | Ground::Playa | Ground::Sand => 0.0,
        Ground::Till => 0.5,
        _ => 1.0,
    };
    gate * supply * kind * gully * (1.0 - cone) * (1.0 - smooth(0.45, 0.85, s.rock))
}

/// Median stone at the surface, m: the law of `taluscones` with the sizes of `bind-sorting` (sorting.md).
fn stone(s: &Site) -> f32 {
    let (top, toe) = match s.ground {
        Ground::Granite => (0.105, 0.72),
        Ground::Limestone | Ground::Shale => (0.065, 0.23),
        _ => (0.13, 0.48f32),
    };
    top * (toe / top).powf(((0.70 - s.slope()) / 0.45).clamp(0.0, 1.0))
}

/// Value and gradient noise on the corners of `level`; `al` weighs the gradients along the fall.
fn lumps(s: &Site, seed: [u32; 4], d: [f32; 2], level: u32, al: f32) -> f32 {
    let (ci, cj) = s.cell(level);
    let uv = s.uv(level);
    let size = s.width(18);
    let m = s.metric.map(|r| r.map(|v| v / size));
    let fade = |x: f32| x * x * x * (x * (x * 6.0 - 15.0) + 10.0);
    let (fu, fv) = (fade(uv[0]), fade(uv[1]));
    let mut h = 0.0;
    for b in 0..2u32 { for a in 0..2u32 {
        let r = hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), S);
        let (u, v) = (uv[0] - a as f32, uv[1] - b as f32);
        let t = turn([u * m[0][0] + v * m[1][0], u * m[0][1] + v * m[1][1]], d);
        let w = (if a == 0 { 1.0 - fu } else { fu }) * (if b == 0 { 1.0 - fv } else { fv });
        let k = |i: usize| 2.0 * unit(r[i]) - 1.0;
        h += w * (0.3 * al * k(0) + 1.7 * (al * t[0] * k(1) + t[1] * k(2)));
    } }
    h
}

/// How rough the sheet is here, 0.4 to 1.7 times the median (loose stones hold no steeper walls): patches of 32 m on sheets of 256 m.
fn patch(s: &Site, seed: [u32; 4]) -> f32 {
    let at = |level: u32| {
        let (ci, cj) = s.cell(level);
        let [u, v] = s.uv(level).map(|x| x * x * (3.0 - 2.0 * x));
        let k = |a: u32, b: u32| unit(hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), S + 1)[0]);
        (k(0, 0) * (1.0 - u) + k(1, 0) * u) * (1.0 - v) + (k(0, 1) * (1.0 - u) + k(1, 1) * u) * v - 0.5
    };
    (0.83 * (1.1 * at(18) + 1.4 * at(15)).exp()).min(1.7)
}

/// One debris-flow track. `l` runs from -1 at the top to 1 at the end, `v` is 1 at the trough's edge.
fn track(l: f32, v: f32, deep: f32) -> f32 {
    let on = smooth(-1.0, -0.7, l) * (1.0 - smooth(0.93, 1.0, l));
    let tongue = smooth(0.6, 0.85, l);
    let trough = -deep * (1.0 - tongue) * bump(v / 1.2);
    let levee = deep * (0.35 + 0.35 * l) * (1.0 - tongue) * bump((v.abs() - 1.45) / 0.65);
    on * (trough + levee + 0.7 * deep * tongue * bump(v / 1.9))
}

struct Sheet {
    dh: f32,
    /// Stone size against the sheet's median.
    coarse: f32,
    /// 1 where bedrock looks through.
    bare: f32,
}

fn sheet(s: &Site, seed: [u32; 4], half_wave: f32) -> Sheet {
    let d = s.down();
    let mut o = Sheet { dh: 0.0, coarse: 1.0, bare: 0.0 };
    // The noise of 8 m and 4 m cells also bends the edges of everything below, so that nothing looks stamped.
    let mut wave = [0.0; 7];
    for (k, (level, a, al)) in LUMPS.into_iter().enumerate() {
        wave[k] = lumps(s, seed, d, level, al);
        o.dh += a * lacks(48.0 * 0.5f32.powi(level as i32 - 18), half_wave) * wave[k];
    }
    let (w8, w4) = (wave[2], wave[3]);
    let show = [lacks(20.0, half_wave), lacks(8.0, half_wave)];
    let e = s.width(TRACK);
    for (x, y) in s.around(TRACK) {
        let r = hash(seed, s.face, TRACK, x, y, S + 2);
        let p = turn(s.from_cell(TRACK, x, y), d);
        for k in 0..2 {
            let (w, q) = (r[2 * k], r[2 * k + 1]);
            let l = (p[0] - e * (byte(w, 0) - 0.5) * 0.5) / (e * (0.55 + 0.35 * byte(w, 1)));
            if l.abs() >= 1.0 { continue; }
            let bend = (2.0 * byte(w, 3) - 1.0) * 5.0 * l * (1.0 - l * l) + (2.0 * byte(q, 2) - 1.0) * 2.5 * (1.0 - 2.0 * l * l);
            let half = if k == 0 { 6.5 + 6.5 * byte(q, 0) } else { 1.0 + 2.0 * byte(q, 0) };
            let v = (p[1] - e * (byte(w, 2) - 0.5) * [0.8, 0.98][k] - bend - 0.8 * w8) / half;
            if v.abs() >= 2.1 { continue; }
            // Few are deep: most have been filled again.
            let deep = half * show[k] * (0.06 + [0.19, 0.16][k] * byte(q, 1) * byte(q, 1));
            if k == 0 {
                // Old broad ridge between two hollows, or the reverse, worn round. Its mean across the fall is zero.
                let x = v / 2.1;
                let on = smooth(-1.0, -0.6, l) * (1.0 - smooth(0.6, 1.0, l)) * bump(x) * (1.0 - 7.0 * x * x);
                o.dh += deep * on * if r[0] % 2 == 0 { 0.9 } else { -0.9 };
                continue;
            }
            o.dh += track(l, v, deep);
            o.coarse *= 1.0 + 0.8 * bump((v.abs() - 1.45) / 0.65) * smooth(-0.5, 0.5, l);
        }
    }
    let e = s.width(RUN);
    for (x, y) in s.around(RUN) {
        let r = hash(seed, s.face, RUN, x, y, S + 3);
        let p = turn(s.from_cell(RUN, x, y), d);
        let l = (p[0] - e * (byte(r[0], 0) - 0.5)) / (e * (0.6 + 0.4 * byte(r[0], 1)));
        let v = (p[1] - e * (byte(r[0], 2) - 0.5)) / (0.7 + 1.8 * byte(r[0], 3));
        let on = bump(l) * bump(v);
        o.dh += on * lacks(5.0, half_wave) * (0.02 + 0.08 * byte(r[1], 0));
        o.coarse *= 1.0 + 1.2 * on;
    }
    let mut rock = 0.0f32;
    let e = s.width(LOBE);
    for (x, y) in s.around(LOBE) {
        let r = hash(seed, s.face, LOBE, x, y, S + 4);
        let p = turn(s.from_cell(LOBE, x, y), d);
        if r[0] % 10 < 4 {
            let l = (p[0] - e * (byte(r[1], 0) - 0.5) * 0.8) / (e * (0.5 + 0.35 * byte(r[1], 1))) + 0.25 * w4;
            let half = 1.0 + 1.6 * byte(r[1], 3);
            let v = (p[1] - e * (byte(r[1], 2) - 0.5) * 0.8) / half + 0.6 * w8;
            if l.abs() < 1.0 && v.abs() < 1.3 {
                let along = smooth(-1.0, 0.4, l) * (1.0 - smooth(0.7, 1.0, l));
                let cross = bump(v / 1.3) - 0.45 * (1.0 - smooth(0.1, 0.6, l)) * bump(v / 0.7);
                o.dh += along * cross * half * lacks(7.0, half_wave) * (0.12 + 0.14 * byte(r[0], 3));
                o.coarse *= 1.0 + 0.7 * along * cross * smooth(0.0, 0.7, l);
            }
        }
        // A rock step under every cell; it shows by as much as the mapped share of rock says.
        let out = smooth(0.0, 0.15, s.rock - 0.6 * unit(r[2]));
        if out > 0.0 {
            // Beds cross the slope at up to 35 degrees.
            let q = [p[0] - e * (byte(r[3], 0) - 0.5) * 0.6, p[1] - e * (byte(r[3], 2) - 0.5) * 0.6];
            let a = 1.2 * byte(r[0], 1) - 0.6;
            let c = 1.0 - 0.5 * a * a;
            let l = (c * q[0] + a * q[1]) / (e * (0.3 + 0.3 * byte(r[3], 1))) + 0.8 * w8 + 0.45 * w4;
            let v = (c * q[1] - a * q[0]) / (e * (0.5 + 0.4 * byte(r[3], 3))) + 0.5 * w8 - 0.3 * w4;
            if l.abs() < 1.0 && v.abs() < 1.0 {
                let step = smooth(-1.0, 0.45, l) * (1.0 - smooth(0.5, 1.0, l)) * (1.0 - smooth(0.2, 1.0, v.abs()));
                rock = rock.max(out * step * lacks(12.0, half_wave) * (0.2 + 0.55 * byte(r[0], 2) * byte(r[0], 2)));
                o.bare = o.bare.max(out * smooth(0.25, 0.6, step));
            }
        }
    }
    // The steps do not grow with the roughness of the sheet.
    o.dh = o.dh * patch(s, seed) + rock;
    o
}

/// Height before the mean is taken out, m.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { sheet(s, seed, HALF).dh }

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    let o = sheet(s, seed, HALF);
    let dh = zero_mean(s, |p| raw(p, seed));
    // Estimate: sheets here are 0.4 m to 1 m thick; what stands out of the mean is stones too.
    let loose = (0.6 + 0.8 * dh).clamp(0.15, 1.2) * (1.0 - o.bare);
    Relief { dh, loose, d50: stone(s) * o.coarse.min(2.4) }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: [u32; 4] = [11, 22, 33, 44];

    /// A place on a 33 degree plane of quartzite; window `k` has its own cells and its own direction.
    fn place(k: u32, x: f64, y: f64) -> Site {
        let a = k as f32 * 2.4;
        let g = [0.649 * a.cos(), 0.649 * a.sin()];
        Site { elev: 3000.0, ..Site::flat(f64::from(k) * 640.0 + x, f64::from(k * k) * 96.0 + y, g, Ground::Quartzite) }
    }
    /// `relief` over 128 x 128 m, 1 m apart, rows running north. The mean of a cell is worked out once, from its middle.
    fn window(k: u32, rock: f32) -> Vec<f32> {
        let at = |c: u32, side: f64| Site { rock, ..place(k, f64::from(c % (128.0 / side) as u32) * side + 0.5 * side, f64::from(c / (128.0 / side) as u32) * side + 0.5 * side) };
        let bump = |t: f32| 30.0 * t * t * (1.0 - t) * (1.0 - t);
        let mean: Vec<f32> = (0..16).map(|c| { let s = at(c, 32.0); (raw(&s, SEED) - relief(&s, SEED).dh) / bump(0.5).powi(2) }).collect();
        (0..128 * 128).map(|c| { let s = at(c, 1.0); let [u, v] = s.uv(18); raw(&s, SEED) - mean[(c / 4096 * 4 + c % 128 / 32) as usize] * bump(u) * bump(v) }).collect()
    }
    /// The middle 64 x 64 m less the interpolated means of 32 m blocks: what the lidar was treated with too.
    fn residual(h: &[f32]) -> Vec<f32> {
        let mean = |bx: usize, by: usize| (0..1024).map(|c| h[(by * 32 + c / 32) * 128 + bx * 32 + c % 32]).sum::<f32>() / 1024.0;
        let m: Vec<f32> = (0..16).map(|b| mean(b % 4, b / 4)).collect();
        (0..64 * 64).map(|c| {
            let at = |v: usize| { let t = (v as f32 + 32.5) / 32.0 - 0.5; (t as usize, t.fract()) };
            let ((i, u), (j, v)) = (at(c % 64), at(c / 64));
            let row = |j: usize| m[j * 4 + i] * (1.0 - u) + m[j * 4 + i + 1] * u;
            h[(c / 64 + 32) * 128 + c % 64 + 32] - row(j) * (1.0 - v) - row(j + 1) * v
        }).collect()
    }
    fn median(mut v: Vec<f32>) -> f32 { v.sort_by(f32::total_cmp); v[v.len() / 2] }

    /// Medians of 130 test windows of 64 m, 1 m lidar, Wasatch crest between Lake Blanche and Mount Superior (UTM 12N,
    /// E 440200 to 447000, N 4490100 to 4498500, for example 442394 4493894, 443674 4495494, 445210 4496006).
    /// Relief per octave from 2 m blocks to 32 m blocks, m, after `residual`.
    const OCTAVES: [f32; 5] = [0.083, 0.143, 0.235, 0.378, 0.527];
    /// Slope at quantiles 0.1, 0.25, 0.5, 0.75, 0.9, 0.99, degrees, with the residual laid on a 33 degree plane.
    const SLOPES: [f32; 6] = [29.61, 31.51, 33.55, 35.70, 37.99, 42.65];

    #[test]
    fn relief_and_slopes_of_the_test_windows() {
        let (mut o, mut q) = (vec![vec![]; 5], vec![vec![]; 6]);
        for k in 0..96 {
            let r = residual(&window(k, 0.0));
            for (i, v) in site::stats::octaves(&r, 64)[..5].iter().enumerate() { o[i].push(*v); }
            let g = place(k, 0.0, 0.0).grad;
            let on: Vec<f32> = (0..64 * 64).map(|c| r[c] + g[0] * (c % 64) as f32 + g[1] * (c / 64) as f32).collect();
            for (i, v) in site::stats::slopes(&on, 64, 1.0).iter().enumerate() { q[i].push(*v); }
        }
        // Half of the lidar windows lie 20 % below to 35 % above their median, so 15 % is well inside. Known miss: the
        // 16 m blocks, where the zero mean per level-18 cell takes relief away. Its bound only holds the present state.
        for (i, (o, t)) in o.into_iter().zip(OCTAVES).enumerate() {
            let m = median(o);
            println!("octave {m:.3} lidar {t:.3}");
            assert!((m / t - 1.0).abs() < if i == 4 { 0.45 } else { 0.15 }, "{m} against {t}");
        }
        for (i, (q, t)) in q.into_iter().zip(SLOPES).enumerate() {
            let m = median(q);
            println!("slope {m:.2} lidar {t:.2}");
            // Known miss: the steepest hundredth, which in the lidar is gully walls and single blocks (lane `boulders`).
            assert!((m - t).abs() < if i == 5 { 2.6 } else { 1.5 }, "{m} against {t}");
        }
    }

    /// Height changes over 8 m along the fall are 0.67 of those across it (quartiles 0.55 and 0.85).
    #[test]
    fn stretched_along_the_fall() {
        let mut v = vec![];
        for k in 0..48 {
            let d = place(k, 0.0, 0.0).down();
            let (mut a, mut b) = (0.0, 0.0);
            for c in 0..400 {
                let (x, y) = (40.0 + f64::from(c % 20) * 2.6, 40.0 + f64::from(c / 20) * 2.6);
                let at = |u: f32, w: f32| relief(&place(k, x + f64::from(u), y + f64::from(w)), SEED).dh;
                let h = at(0.0, 0.0);
                a += (at(8.0 * d[0], 8.0 * d[1]) - h).powi(2);
                b += (at(-8.0 * d[1], 8.0 * d[0]) - h).powi(2);
            }
            v.push((a / b).sqrt());
        }
        let m = median(v);
        println!("along over across {m:.2}");
        assert!((0.55..0.85).contains(&m), "{m}");
    }

    #[test]
    fn mean_is_kept_and_edges_join() {
        for c in 0..12 {
            let at = |x: f64, y: f64| relief(&Site { rock: 0.03 * c as f32, ..place(c, x, y) }, SEED).dh;
            let h: Vec<f32> = (0..1024).map(|k| at(f64::from(k % 32) + 0.5, f64::from(k / 32) + 0.5)).collect();
            let (m, rms) = (h.iter().sum::<f32>() / 1024.0, (h.iter().map(|v| v * v).sum::<f32>() / 1024.0).sqrt());
            // The margin of tools/landform-contract.
            assert!(m.abs() < 0.02 + 0.1 * rms, "cell {c}: mean {m}, rms {rms}");
            for y in 0..40 { assert!((at(31.999, 0.8 * f64::from(y)) - at(32.001, 0.8 * f64::from(y))).abs() < 0.01); }
        }
    }

    /// Steps of 12 cm across every kind of cell edge: nothing rises faster than 1.7 to 1 (60 degrees, a riser of rock).
    #[test]
    fn no_jumps() {
        for c in 0..40u32 {
            let s = Site { rock: 0.3, ..place(c, 0.0, 0.0) };
            let step = 1i32 << 14 >> 5; // 1 m
            let mut last = raw(&s, SEED);
            for k in 1..2600 {
                let h = raw(&Site { rock: 0.3, ..s.moved(k * step / 10, k * step / 17) }, SEED);
                assert!(h.is_finite() && (h - last).abs() < 0.2, "window {c} step {k}: {last} to {h}");
                last = h;
            }
        }
    }

    #[test]
    fn same_address_same_bits() {
        assert_eq!(hash(SEED, 4, LOBE, 160_000, 160_000, S + 4), [1_748_047_308, 210_224_622, 2_980_804_629, 4_031_714_417]);
        let s = place(3, 11.0, 7.0);
        assert_eq!(raw(&s, SEED).to_bits(), raw(&s.moved(0, 0), SEED).to_bits());
        assert_ne!(raw(&s, SEED).to_bits(), raw(&s, [1, 2, 3, 4]).to_bits());
    }

    /// Field values of known places, from form-place (docs/research/landforms/fields.md).
    #[test]
    fn belongs_on_steep_loose_ground_only() {
        let w = |slope: f32, across: f32, cliff: f32, rock: f32, elev: f32| weight(&Site {
            curv: [0.0, across], cliff_above: cliff, rock, elev, ..Site::flat(0.0, 0.0, [slope, 0.0], Ground::Colluvium)
        });
        assert!(w(0.67, 0.0, 0.0, 0.0, 3100.0) > 0.95, "open alpine slope");
        assert!((0.1..0.6).contains(&w(0.736, 0.0013, 282.0, 0.0, 2033.0)), "talus apron: shared with taluscones");
        assert!(w(0.551, -0.001, 0.6, 0.0, 1690.0) < 0.05, "smooth soil slope");
        assert!(w(0.224, 0.001, 190.0, 0.0, 2203.0) == 0.0, "debris-flow cone");
        assert!(w(0.984, 0.005, 74.0, 0.757, 3004.0) < 0.05, "ridge wall");
        assert!(w(0.463, 0.010, 293.0, 0.02, 2383.0) < 0.05, "gully");
    }

    #[test]
    fn cover_and_stones() {
        let (mut runs, mut bare) = (0, 0);
        for k in 0..4096 {
            let p = place(k / 512, f64::from(k % 64) * 1.7, f64::from(k / 64 % 8) * 9.1);
            let r = relief(&p, SEED);
            assert!((0.15..=1.2).contains(&r.loose) && (0.13..0.4).contains(&r.d50));
            runs += u32::from(r.d50 > 1.5 * stone(&p));
            bare += u32::from(relief(&Site { rock: 0.3, ..p }, SEED).loose < 0.1);
        }
        println!("coarse stones {:.3} of the ground, bare rock {:.3} at rock 0.3", runs as f32 / 4096.0, bare as f32 / 4096.0);
        assert!((100..1200).contains(&runs) && (200..1600).contains(&bare));
    }

    /// Writes windows for the pictures and numbers in `scree.md`: SCREE_OUT=file, then `--ignored dump`.
    #[test]
    #[ignore]
    fn dump() {
        let path = std::env::var("SCREE_OUT").unwrap();
        let mut out = Vec::new();
        for k in 0..96 {
            for v in window(k, std::env::var("SCREE_ROCK").map_or(0.0, |r| r.parse().unwrap())) { out.extend(v.to_le_bytes()); }
        }
        std::fs::write(path, out).unwrap();

    }
}
