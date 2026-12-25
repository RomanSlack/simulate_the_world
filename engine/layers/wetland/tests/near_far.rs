//! Hard rule 4 in the marsh: single stems (`plants::build` and `blade` of `wetland.slang`)
//! against the distant stand (`canopy`), on one closed stand of level ground. `blade` and `canopy`
//! are ports; `the_port_is_the_shader` fails when a line they copy has changed.

use glam::{Vec2, Vec3};
use half::f16;
use stw_wetland::field::{N, WetField};
use stw_wetland::plants::{Plant, build};

const SRC: &str = include_str!("../shaders/wetland.slang");
/// Radians per pixel at 1080 lines and 50 degrees.
const PIXEL: f32 = 8.64e-4;
const TAU: f32 = std::f32::consts::TAU;

fn ss(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn hash2(x: i32, y: i32, s: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ s.wrapping_add(0x9e37_79b9).wrapping_mul(0xcb1a_b31f);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^ (h >> 16)
}
fn h01(a: u32, b: u32) -> f32 {
    (hash2(a as i32, b as i32, 77) >> 8) as f32 / 16_777_216.0
}
/// `wave_f`: value of the gradient noise, wavelength 256 / 2^k m, faded with the footprint.
fn wave(q: Vec2, k: i32, s: u32, foot: f32) -> f32 {
    let f = (1 << k) as f32 / 256.0;
    let keep = (1.0 / f / foot.max(1e-4) * 0.5 - 1.0).clamp(0.0, 1.0);
    let x = q * f;
    let (i, t) = (x.floor(), x - x.floor());
    let dir = |dx: i32, dy: i32| {
        let a = (hash2(i.x as i32 + dx, i.y as i32 + dy, s) >> 8) as f32 * (TAU / 16_777_216.0);
        Vec2::new(a.cos(), a.sin()).dot(t - Vec2::new(dx as f32, dy as f32))
    };
    let u = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let (a, b, d, e) = (dir(0, 0), dir(1, 0), dir(0, 1), dir(1, 1));
    keep * 1.7 * (a + (b - a) * u.x + (d - a) * u.y + (a - b - d + e) * u.x * u.y)
}

/// Level ground at 100.5 m, one 1,024 m square, with the same marsh and meadow density everywhere.
fn field(marsh: f32, meadow: f32) -> WetField {
    let n = 16 * N * N;
    let a = vec![[200.0, 0.0, 0.0, -2.0].map(f16::from_f32); n];
    let b = vec![[0.2, 0.5, marsh, meadow].map(f16::from_f32); n];
    WetField { i0: 0, j0: 0, cols: 4, rows: 4, slots: (1..=16).collect(), base: vec![100.0; 16], a, b, peak: vec![1.0; 16] }
}

#[derive(Clone, Copy, Debug, Default)]
struct Look {
    cover: f32,
    albedo: Vec3,
    /// Mean and highest tenth of the height above the feet of what is seen.
    height: f32,
    top: f32,
}

/// One blade of `blade` in wetland.slang without wind: quads as (centre, half-width vector) rows.
fn blade(p: &Plant, base: Vec3, leaf: u32, blades: u32, seg: u32, dist: f32, eye: Vec3) -> Option<(Vec<(Vec3, Vec3)>, Vec<Vec3>)> {
    let (seed, kind, dead, h) = (p.id[0], p.id[1] & 15, p.id[1] >= 16, p.pos[3]);
    let full: f32 = if kind == 2 { 8.0 } else { 11.0 };
    let keep = (full / dist).powf(1.5).min(1.0);
    let show = 1.0 - ss(0.80, 1.0, f32::from_bits(p.id[2]) / keep);
    if show <= 0.0 {
        return None;
    }
    let r = |k: u32| h01(seed, k + leaf * 8);
    let (r0, r1, r2, r3) = (r(1), r(2), r(3), r(4));
    let (a0, tilt, tilt_az) = (h01(seed, 1001) * TAU, h01(seed, 1002), h01(seed, 1003) * TAU);
    let bright = 0.80 + 0.40 * h01(seed, 1004);
    let straw = Vec3::new(0.265, 0.190, 0.100) * (0.75 + 0.5 * r3);
    let flat = |a: f32| Vec3::new(a.cos(), a.sin(), 0.0);
    let (mut fold, mut fold_t, mut foot, mut start, mut round) = (0.0f32, 1.0f32, Vec3::ZERO, 0.0f32, false);
    let (mut az, mut len, mut lean, mut droop, mut wide);
    let ts: Vec<f32> = (0..=seg).map(|s| s as f32 / seg as f32).collect();
    let mut alb: Vec<Vec3>;
    if kind == 0 {
        let order = leaf as f32;
        az = a0 + std::f32::consts::PI * (leaf & 1) as f32 + 0.7 * (r0 - 0.5);
        len = h * (1.02 - 0.055 * order + 0.10 * (r1 - 0.5));
        lean = 0.015 + 0.020 * order * (0.4 + r2);
        droop = 0.06 + 0.45 * r3 * r3 + 0.03 * order;
        wide = 0.0055 + 0.004 * h01(seed, 1005);
        foot = 0.014 * order * flat(az);
        let old = (0.07 * order - 0.38 + 0.8 * (r1 - 0.4)).clamp(0.0, 1.0);
        alb = ts.iter().map(|&t| {
            let c = (Vec3::new(0.071, 0.113, 0.046) * (0.82 + 0.36 * r2)).lerp(Vec3::new(0.20, 0.165, 0.075), old * ss(0.35, 1.0, t));
            c.lerp(c * Vec3::new(1.15, 1.1, 1.0), 1.0 - ss(0.0, 0.25, t))
        }).collect();
        if r0 > 0.80 && leaf > 1 {
            (fold, fold_t) = (1.3 + 1.2 * r1, 0.50 + 0.35 * r2);
        }
        if dead {
            alb = vec![straw; ts.len()];
            fold = if r1 > 0.35 { 1.4 + 1.3 * r2 } else { 0.0 };
            fold_t = 0.28 + 0.5 * r0;
            lean = 0.06 + 0.5 * r2 * r2;
        }
        let spike = leaf + 2 == blades && blades > 5;
        if leaf + 1 == blades || spike {
            if h01(seed, 1006) >= if dead { 0.45 } else { 0.30 } {
                return None;
            }
            (az, len, lean, droop, fold, fold_t, foot, round, wide) = (a0, h * if dead { 1.12 } else { 0.98 }, 0.03, 0.02, 0.0, 1.0, Vec3::ZERO, true, 0.0034);
            alb = vec![if dead { straw } else { Vec3::new(0.110, 0.130, 0.060) }; ts.len()];
            if spike {
                start = 0.80;
                wide = if dead { 0.0135 } else { 0.0088 };
                alb = vec![if dead { Vec3::new(0.36, 0.27, 0.165) } else { Vec3::new(0.095, 0.050, 0.025) }; ts.len()];
            }
        }
    } else if kind == 1 {
        az = a0 + 2.39996 * leaf as f32;
        foot = (0.05 + 0.13 * r0.sqrt()) * flat(az);
        (len, lean, droop, wide, round) = (h * (0.78 + 0.34 * r1), 0.02 + 0.13 * r2, 0.03 + 0.10 * r3, 0.0042, true);
        alb = ts.iter().map(|&t| (Vec3::new(0.062, 0.088, 0.042) * (0.8 + 0.5 * r1)).lerp(Vec3::new(0.140, 0.085, 0.045), ss(0.93, 0.97, t))).collect();
        if dead {
            alb = vec![straw * 0.9; ts.len()];
            lean += 0.4 * r3 * r3;
        } else if r3 > 0.86 {
            alb = vec![straw; ts.len()];
        }
    } else {
        az = a0 + 2.39996 * leaf as f32 + 0.6 * r0;
        foot = 0.05 * r1.sqrt() * flat(az);
        (len, lean, droop, wide) = (h * (0.62 + 0.55 * r2), 0.10 + 0.42 * r3, 0.5 + 0.9 * r0, 0.0024);
        let live = Vec3::new(0.092, 0.124, 0.047) * (0.78 + 0.5 * r1);
        alb = ts.iter().map(|&t| if dead || r1 > 0.80 { straw } else { live.lerp(Vec3::new(0.19, 0.155, 0.075), 0.5 * ss(0.55, 1.0, t)) }).collect();
    }
    let out = flat(az);
    let lean_all = 0.10 * tilt * tilt * flat(tilt_az);
    let mut pos = base + foot;
    let range = if start > 0.0 { 0.115 } else { 1.0 };
    if start > 0.0 {
        let ang = lean + droop * start * start * 0.4;
        pos += (ang.sin() * out + ang.cos() * Vec3::Z + start * lean_all) * (len * start);
    }
    let side0 = out.cross(Vec3::Z).normalize();
    let px = dist * PIXEL;
    let mut rows = Vec::with_capacity(ts.len());
    let dir = |k: u32| {
        let a = start + range * (k as f32 + 0.5) / seg as f32;
        let ang = lean + droop * a * a + if a > fold_t { fold } else { 0.0 };
        (ang.sin() * out + ang.cos() * Vec3::Z + lean_all).normalize()
    };
    for (k, &t) in ts.iter().enumerate() {
        if k > 0 {
            pos += dir(k as u32 - 1) * (len * range / seg as f32);
        }
        let tang = dir((k as u32).max(1) - 1);
        let tw = if kind == 0 { (r2 - 0.5) * 2.6 * t } else { 0.0 };
        let face = side0.cross(tang).normalize();
        let mut side = (tw.cos() * side0 + tw.sin() * face).normalize();
        if round {
            side = tang.cross(eye).normalize();
        }
        let mut taper = if round {
            (if kind == 1 { 1.0 - 0.45 * t.min(0.9) } else { 1.0 }) * ((1.0 - t) * 14.0).clamp(0.0, 1.0)
        } else {
            (1.03 - if kind == 2 { t * t } else { t.powi(5) }).clamp(0.0, 1.0)
        };
        if start > 0.0 {
            taper = (1.0 - (2.0 * t - 1.0).abs().powi(6)).clamp(0.0, 1.0).sqrt();
        }
        let w = wide * if kind == 1 { 1.0 + 1.2 * ss(0.90, 0.96, t) } else { 1.0 };
        let hw = (w * taper * show * (1.0 / keep).min(30.0)).max(0.36 * px * show).min((w * 1.6).max(0.85 * px));
        rows.push((pos, side * hw));
    }
    Some((rows, alb.iter().map(|c| *c * bright).collect()))
}

/// Side of the patch that is looked at (m).
const SIDE: f32 = 12.0;

/// The stems `d` metres north of the eye, seen from `el` radians above the horizon.
fn stems(f: &WetField, d: f32, el: f32) -> Look {
    let feet = 100.0 + 0.2 - 0.03; // still water, less what build() sinks
    let (e, n) = (512.0f64, 100.0f64);
    let run = d * el.cos();
    let eye = feet + f64::from(d * el.sin());
    let all = build(f, e, n, 100.0, eye);
    const PX: f32 = 0.004;
    let (ce, se) = (el.cos(), el.sin());
    let v = Vec3::new(0.0, -ce, se);
    let (w, h) = ((SIDE / PX) as usize, (SIDE * se / PX).max(1.0) as usize);
    let mut z = vec![(f32::MIN, Vec3::ZERO, 0.0f32); w * h];
    for (list, blades, seg) in [(&all.near, 11, 7), (&all.mid, 9, 3), (&all.far, 5, 2)] {
        for p in list {
            // patch coordinates: x across, y away from the eye, z up from the feet
            let base = Vec3::new((f64::from(p.pos[0]) + 512.0 - e) as f32, (f64::from(p.pos[1]) - n) as f32 - run, 0.0);
            if base.x.abs() > 0.5 * SIDE + 3.0 || base.y > 0.5 * SIDE + 3.0 || base.y < -0.5 * SIDE - 3.0 - 3.5 * ce / se.max(0.1) {
                continue;
            }
            for leaf in 0..blades {
                let Some((rows, alb)) = blade(p, base, leaf, blades, seg, d, v) else { continue };
                for k in 0..seg as usize {
                    let q = [rows[k].0 - rows[k].1, rows[k].0 + rows[k].1, rows[k + 1].0 + rows[k + 1].1, rows[k + 1].0 - rows[k + 1].1];
                    let s = q.map(|q| Vec3::new((q.x + 0.5 * SIDE) / PX, ((q.y + 0.5 * SIDE) * se + q.z * ce) / PX, q.dot(v)));
                    for t in [[0, 1, 2], [0, 2, 3]] {
                        let (a, b, c) = (s[t[0]], s[t[1]], s[t[2]]);
                        let area = (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
                        if area.abs() < 1e-9 {
                            continue;
                        }
                        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
                        for y in lo.y.max(0.0).floor() as usize..(hi.y.max(0.0).ceil() as usize).min(h) {
                            for x in lo.x.max(0.0).floor() as usize..(hi.x.max(0.0).ceil() as usize).min(w) {
                                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                                let w0 = ((b.x - fx) * (c.y - fy) - (c.x - fx) * (b.y - fy)) / area;
                                let w1 = ((c.x - fx) * (a.y - fy) - (a.x - fx) * (c.y - fy)) / area;
                                let w2 = 1.0 - w0 - w1;
                                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                                    continue;
                                }
                                let depth = w0 * a.z + w1 * b.z + w2 * c.z;
                                if depth > z[y * w + x].0 {
                                    let up = w0 * q[t[0]].z + w1 * q[t[1]].z + w2 * q[t[2]].z;
                                    z[y * w + x] = (depth, alb[k].lerp(alb[k + 1], 0.5), up);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let seen: Vec<_> = z.iter().filter(|p| p.0 > f32::MIN && p.2 >= 0.0).collect();
    let mut hs: Vec<f32> = seen.iter().map(|p| p.2).collect();
    hs.sort_by(f32::total_cmp);
    let c = seen.len().max(1) as f32;
    Look { cover: seen.len() as f32 / z.len() as f32, albedo: seen.iter().map(|p| p.1).sum::<Vec3>() / c, height: hs.iter().sum::<f32>() / c, top: hs.get(hs.len() * 9 / 10).copied().unwrap_or(0.0) }
}

/// `canopy` in wetland.slang: cover and reflectance over 400 m of the same stand. It lies on the
/// ground, so its height is 0.
fn canopy(marsh: f32, meadow: f32, d: f32, el: f32) -> Look {
    let (start, low, foot, mu) = (ss(45.0, 170.0, d), ss(18.0, 60.0, d), d * PIXEL, el.sin().max(0.05));
    let (mut cover, mut albedo, n) = (0.0f32, Vec3::ZERO, 30_000u32);
    for k in 0..n {
        let q = Vec2::new(h01(k, 5), h01(k, 6)) * 400.0;
        let w = |o: i32, s: u32| wave(q, o, s, foot);
        let a = w(5, 81);
        let lump = 0.4 * w(4, 86) + 0.3 * a + 0.35 * w(7, 82) + 0.35 * w(8, 83) + 0.3 * w(10, 84);
        let m = (marsh * (1.0 + 0.5 * lump)).clamp(0.0, 1.0);
        let cov_m = (1.0 - (-3.2 * m / (0.35 + 0.65 * mu)).exp()) * start;
        let cov_s = 0.88 * (meadow * (1.0 + 0.6 * lump)).clamp(0.0, 1.0) * low;
        let cov = cov_m.max(cov_s);
        let tall = cov_m / (cov_m + cov_s).max(1e-4);
        let old = (0.30 + 0.55 * a + 0.35 * w(3, 85)).clamp(0.0, 1.0);
        let reed = Vec3::new(0.072, 0.089, 0.039).lerp(Vec3::new(0.132, 0.106, 0.060), old);
        let alb = (Vec3::new(0.092, 0.098, 0.047) * (1.0 + 0.2 * a)).lerp(reed, tall) * 1.2 * (1.0 + 0.55 * lump);
        cover += cov / n as f32;
        albedo += alb * cov;
    }
    Look { cover, albedo: albedo / (cover * n as f32).max(1e-6), height: 0.0, top: 0.0 }
}

#[test]
fn the_port_is_the_shader() {
    for line in [
        "float keep = min(1.0, pow(full / max(dist, 0.01), 1.5));",
        "float show = 1.0 - smoothstep(0.80, 1.0, asfloat(pl.id.z) / keep);",
        "float hw = wide * taper * show * min(1.0 / keep, 30.0);",
        "hw = min(max(hw, 0.36 * px * show), max(wide * 1.6, 0.85 * px));",
        "wide = lerp(0.0055, 0.0095, h01(seed, 1005u));",
        "blade(v, i, 11u, 7u)",
        "blade(v, i, 9u, 3u)",
        "blade(v, i, 5u, 2u)",
        "float start = smoothstep(45.0, 170.0, dist);",
        "float low = smoothstep(18.0, 60.0, dist);",
        "float cov_m = (1.0 - exp(-3.2 * marsh / (0.35 + 0.65 * mu))) * start;",
        "float cov_s = 0.88 * saturate(s.meadow * (1.0 + 0.6 * lump)) * low;",
        "lerp(float3(0.072, 0.089, 0.039), float3(0.132, 0.106, 0.060), old)",
        "alb *= 1.2 * (1.0 + 0.55 * lump);",
    ] {
        assert!(SRC.contains(line), "wetland.slang no longer says `{line}`: bring this port up to date");
    }
}

/// Prints both sides at every distance; the numbers go to the lanes.
#[test]
#[ignore = "report, run with --ignored --nocapture"]
fn report() {
    for (name, marsh, meadow) in [("closed reeds", 1.0f32, 0.0f32), ("half reeds", 0.5, 0.0), ("sedge", 0.0, 1.0)] {
        let f = field(marsh, meadow);
        println!("== {name}");
        for el in [6f32, 20., 45.] {
            for d in [8f32, 15., 30., 44., 60., 89., 95., 120., 170., 250., 400.] {
                let (a, b) = (stems(&f, d, el.to_radians()), canopy(marsh, meadow, d, el.to_radians()));
                println!(
                    "  el {el:2} d {d:3}: stems cover {:.3} albedo {:.3?} height {:.2} top {:.2} | canopy cover {:.3} albedo {:.3?} | both {:.3}, gaps {:.3}",
                    a.cover, a.albedo.to_array(), a.height, a.top, b.cover, b.albedo.to_array(), 1.0 - (1.0 - a.cover) * (1.0 - b.cover), (1.0 - a.cover) * (1.0 - b.cover)
                );
            }
        }
    }
}
