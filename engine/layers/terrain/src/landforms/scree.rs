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
#![allow(clippy::approx_constant, clippy::manual_is_multiple_of, clippy::needless_range_loop, clippy::type_complexity)]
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
    (18, 5.0, 0.3), (19, 0.9, 0.4), (20, 0.27, 0.9), (21, 0.14, 1.4), (22, 0.075, 1.5), (23, 0.042, 1.4), (24, 0.028, 1.2),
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
/// Shorter edge of a cell of `level`, m.
fn edge(s: &Site, level: u32) -> f32 {
    let m = s.metric;
    m[0][0].hypot(m[0][1]).min(m[1][0].hypot(m[1][1])) * 0.5f32.powi(level as i32 - 18)
}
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

/// Median stone at the surface, m: the same law as `taluscones`, so the border does not show.
fn stone(s: &Site) -> f32 {
    let (top, toe) = match s.ground {
        Ground::Granite => (0.104, 0.59),
        Ground::Limestone | Ground::Shale => (0.069, 0.21),
        _ => (0.085, 0.35f32),
    };
    top * (toe / top).powf(((0.70 - s.slope()) / 0.45).clamp(0.0, 1.0))
}

/// Value and gradient noise on the corners of `level`; `al` weighs the gradients along the fall.
fn lumps(s: &Site, seed: [u32; 4], d: [f32; 2], level: u32, al: f32) -> f32 {
    let (ci, cj) = s.cell(level);
    let uv = s.uv(level);
    let size = edge(s, 18);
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

/// How rough the sheet is here, 0.4 to 2 times the median: patches of 32 m on sheets of 256 m.
fn patch(s: &Site, seed: [u32; 4]) -> f32 {
    let at = |level: u32| {
        let (ci, cj) = s.cell(level);
        let [u, v] = s.uv(level).map(|x| x * x * (3.0 - 2.0 * x));
        let k = |a: u32, b: u32| unit(hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), S + 1)[0]);
        (k(0, 0) * (1.0 - u) + k(1, 0) * u) * (1.0 - v) + (k(0, 1) * (1.0 - u) + k(1, 1) * u) * v - 0.5
    };
    0.97 * (1.1 * at(18) + 1.7 * at(15)).exp()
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
    for (level, a, al) in LUMPS { o.dh += a * lacks(48.0 * 0.5f32.powi(level as i32 - 18), half_wave) * lumps(s, seed, d, level, al); }
    let show = [lacks(24.0, half_wave), lacks(8.0, half_wave)];
    let e = edge(s, TRACK);
    for (x, y) in s.around(TRACK) {
        let r = hash(seed, s.face, TRACK, x, y, S + 2);
        let p = turn(s.from_cell(TRACK, x, y), d);
        for k in 0..2 {
            let (w, q) = (r[2 * k], r[2 * k + 1]);
            let l = (p[0] - e * (byte(w, 0) - 0.5) * 0.7) / (e * (0.55 + 0.35 * byte(w, 1)));
            if l.abs() >= 1.0 { continue; }
            let bend = (2.0 * byte(w, 3) - 1.0) * 5.0 * l * (1.0 - l * l) + (2.0 * byte(q, 2) - 1.0) * 2.5 * (1.0 - 2.0 * l * l);
            let half = if k == 0 { 3.5 + 5.0 * byte(q, 0) } else { 1.0 + 2.0 * byte(q, 0) };
            let v = (p[1] - e * (byte(w, 2) - 0.5) * 0.98 - bend) / half;
            if v.abs() >= 2.1 { continue; }
            // Few are deep: most have been filled again.
            let deep = half * show[k] * (0.06 + 0.16 * byte(q, 1) * byte(q, 1));
            if k == 0 && r[0] % 2 == 0 {
                // Old deposit: a low broad ridge along the fall.
                o.dh += 0.8 * deep * smooth(-1.0, -0.4, l) * (1.0 - smooth(0.6, 1.0, l)) * bump(v / 2.1);
                continue;
            }
            o.dh += track(l, v, deep);
            o.coarse *= 1.0 + 0.8 * bump((v.abs() - 1.45) / 0.65) * smooth(-0.5, 0.5, l);
        }
    }
    let e = edge(s, RUN);
    for (x, y) in s.around(RUN) {
        let r = hash(seed, s.face, RUN, x, y, S + 3);
        let p = turn(s.from_cell(RUN, x, y), d);
        let l = (p[0] - e * (byte(r[0], 0) - 0.5)) / (e * (0.6 + 0.4 * byte(r[0], 1)));
        let v = (p[1] - e * (byte(r[0], 2) - 0.5)) / (0.7 + 1.8 * byte(r[0], 3));
        let on = bump(l) * bump(v);
        o.dh += on * lacks(5.0, half_wave) * (0.03 + 0.13 * byte(r[1], 0));
        o.coarse *= 1.0 + 1.2 * on;
    }
    let e = edge(s, LOBE);
    for (x, y) in s.around(LOBE) {
        let r = hash(seed, s.face, LOBE, x, y, S + 4);
        let p = turn(s.from_cell(LOBE, x, y), d);
        if r[0] % 10 < 4 {
            let l = (p[0] - e * (byte(r[1], 0) - 0.5) * 0.8) / (e * (0.5 + 0.35 * byte(r[1], 1)));
            let half = 1.0 + 1.6 * byte(r[1], 3);
            let v = (p[1] - e * (byte(r[1], 2) - 0.5) * 0.8) / half;
            if l.abs() < 1.0 && v.abs() < 1.3 {
                let along = smooth(-1.0, 0.4, l) * (1.0 - smooth(0.7, 1.0, l));
                let cross = bump(v / 1.3) - 0.45 * (1.0 - smooth(0.1, 0.6, l)) * bump(v / 0.7);
                o.dh += along * cross * half * lacks(7.0, half_wave) * (0.10 + 0.12 * byte(r[0], 3));
                o.coarse *= 1.0 + 0.7 * along * cross * smooth(0.0, 0.7, l);
            }
        }
        // A rock step under every cell; it shows by as much as the mapped share of rock says.
        let out = smooth(0.0, 0.15, s.rock - 0.6 * unit(r[2]));
        if out > 0.0 {
            let l = (p[0] - e * (byte(r[3], 0) - 0.5) * 0.7) / (e * (0.3 + 0.3 * byte(r[3], 1)));
            let v = (p[1] - e * (byte(r[3], 2) - 0.5) * 0.7) / (e * (0.35 + 0.45 * byte(r[3], 3)));
            if l.abs() < 1.0 && v.abs() < 1.0 {
                let step = smooth(-1.0, 0.55, l) * (1.0 - smooth(0.6, 1.0, l)) * (1.0 - smooth(0.6, 1.0, v.abs()));
                o.dh += out * step * lacks(12.0, half_wave) * (0.3 + 0.6 * byte(r[0], 2));
                o.bare = o.bare.max(out * smooth(0.25, 0.6, step));
            }
        }
    }
    o.dh *= patch(s, seed);
    o
}

/// Height before the mean is taken out, m.
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { sheet(s, seed, HALF).dh }

pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    let o = sheet(s, seed, HALF);
    let dh = zero_mean(s, |p| raw(p, seed));
    // Estimate: sheets here are 0.4 m to 1 m thick; what stands out of the mean is stones too.
    let loose = (0.6 + 0.8 * dh).clamp(0.15, 1.2) * (1.0 - o.bare);
    Relief { dh, loose, d50: stone(s) * o.coarse.min(2.4) * (1.0 - o.bare) }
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
    /// Raw heights of 128 x 128 m, 1 m apart, rows running north.
    fn window(k: u32) -> Vec<f32> {
        (0..128 * 128).map(|c| raw(&place(k, f64::from(c % 128) + 0.5, f64::from(c / 128) + 0.5), SEED)).collect()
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

    /// Writes windows for the pictures and numbers in `scree.md`: SCREE_OUT=file, then `--ignored dump`.
    #[test]
    #[ignore]
    fn dump() {
        let path = std::env::var("SCREE_OUT").unwrap();
        let mut out = Vec::new();
        for k in 0..96 {
            for v in window(k) { out.extend(v.to_le_bytes()); }
        }
        std::fs::write(path, out).unwrap();
    }
}
