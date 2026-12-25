//! Rock between 1 cm and 1 mm: crystals and grains (band lane band-10-1mm). CPU twin of
//! `shaders/rock_grain.slang`; measurements and sources in `docs/research/bands/band-10-1mm.md`.
//!
//! Three levels of cells of 3.9, 1.95 and 0.98 mm fill the rock's volume, so any broken face cuts
//! through them. One hashed cell is one grain: its mineral, how far it stands out and how its own
//! face is tilted. Neighbours meet in a narrow worn edge, so height and slope are continuous.
//! Which grain is where comes from the integer lattice alone.
//!
//! Needs only `std`: `rustc --edition 2024 -O --test`.
#![allow(dead_code)]

/// A place in the rock: ECEF in units of 2^-12 m (0.24 mm), and the fraction of a unit. The integers
/// wrap after 1049 km, which nobody can see.
#[derive(Clone, Copy, Debug)]
pub struct Fine {
    pub p: [i32; 3],
    pub sub: [f32; 3],
}

impl Fine {
    /// From procgen-core's lattice point (units of 2^-8 m), as the shader does.
    pub fn from_lattice(p: [i32; 3], sub: [f32; 3]) -> Fine {
        let s = sub.map(|x| x * 16.0);
        Fine { p: [0, 1, 2].map(|k| p[k].wrapping_shl(4).wrapping_add(s[k].floor() as i32)), sub: s.map(|x| x - x.floor()) }
    }
}

/// log2 of the cell size (units) per level: 3.9, 1.95 and 0.98 mm.
pub const LEVELS: [u32; 3] = [4, 3, 2];
/// Hash streams of the levels: lane 40 times 256, plus the level.
const STREAM: u32 = 40 * 256;
const JITTER: f32 = 0.7;
/// Sharpness of the edge between grains: neighbours change over about a sixteenth of a cell.
const SHARP: f32 = 8.0;
/// Share of the grains' slope variance that a lobe standing in for them needs. The worn edges are
/// narrow and steep, the faces flat: the highlight comes from the faces (fitted, test
/// `roughness_far_away_follows_from_the_grains`).
pub const LOBE: f32 = 0.6;
/// RMS of the height and of the slope along a line, per unit amplitude (test `calibration`).
pub const HEIGHT_RMS: f32 = 0.566;
pub const SLOPE_RMS: f32 = 1.749;

/// What a rock type is made of at this scale.
#[derive(Clone, Copy, Debug)]
pub struct Rock {
    /// Height amplitude per level (m).
    pub amp: [f32; 3],
    /// The level whose cells are the mineral grains.
    pub crystal: usize,
    /// Colour of each mineral over the rock's mean, and its share (of 256, cumulative).
    pub mineral: [[f32; 3]; 4],
    pub upto: [u32; 4],
    /// Slope variance (both axes) below 1 mm: what the lobe keeps at any distance.
    pub fine2: f32,
}

pub fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v = v.map(|x| x ^ (x >> 16));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

pub struct Cells {
    /// Height over the amplitude, and its gradient per cell.
    pub h: f32,
    pub grad: [f32; 3],
    /// The eight grains around the place: hash and share (sum 1).
    pub grain: [(u32, f32); 8],
}

/// One level at `q`, cells of 2^w units.
pub fn cells(q: &Fine, w: u32) -> Cells {
    let size = 1u32 << w;
    let c = q.p.map(|x| (x as u32).wrapping_sub(size >> 1));
    let f: [f32; 3] = [0, 1, 2].map(|k| ((c[k] & (size - 1)) as f32 + q.sub[k]) / size as f32);
    let s = f.map(|t| t * t * (3.0 - 2.0 * t));
    let ds = f.map(|t| 6.0 * t * (1.0 - t));
    let key = [0x2545_f491u32, 0x9e37_79b9, 0x6c8e_9cf5].map(|k| k.wrapping_add(STREAM + w));
    let (mut sum, mut h) = (0.0f32, 0.0f32);
    let (mut dsum, mut dh) = ([0.0f32; 3], [0.0f32; 3]);
    let mut grain = [(0, 0.0); 8];
    for k in 0..8u32 {
        let o = [k & 1, k >> 1 & 1, k >> 2];
        let id = [0, 1, 2].map(|a| ((c[a] >> w).wrapping_add(o[a]) & (u32::MAX >> w)) ^ key[a]);
        let j = pcg3d(id);
        let r = [0, 1, 2].map(|a| f[a] - o[a] as f32 - JITTER * (unit(j[a]) - 0.5));
        // the window is zero where a cell leaves the eight, so nothing jumps
        let win = [0, 1, 2].map(|a| if o[a] == 1 { s[a] } else { 1.0 - s[a] });
        let dwin = [0, 1, 2].map(|a| if o[a] == 1 { ds[a] } else { -ds[a] });
        let e = (-SHARP * (r[0] * r[0] + r[1] * r[1] + r[2] * r[2])).exp();
        let g = e * win[0] * win[1] * win[2];
        let dg = [
            e * dwin[0] * win[1] * win[2] - 2.0 * SHARP * r[0] * g,
            e * win[0] * dwin[1] * win[2] - 2.0 * SHARP * r[1] * g,
            e * win[0] * win[1] * dwin[2] - 2.0 * SHARP * r[2] * g,
        ];
        let a = pcg3d(j.map(|x| x ^ 0x5bd1_e995));
        // the grain's own face: how far out, and how tilted
        let t = [a[0] & 1023, a[0] >> 10 & 1023, a[0] >> 20 & 1023].map(|x| x as f32 / 511.5 - 1.0);
        let hi = 2.0 * unit(a[1]) - 1.0 + t[0] * r[0] + t[1] * r[1] + t[2] * r[2];
        sum += g;
        h += g * hi;
        for x in 0..3 {
            dsum[x] += dg[x];
            dh[x] += dg[x] * hi + g * t[x];
        }
        grain[k as usize] = (a[2], g);
    }
    let h = h / sum;
    Cells { h, grad: [0, 1, 2].map(|x| (dh[x] - dsum[x] * h) / sum), grain: grain.map(|(i, g)| (i, g / sum)) }
}

/// Share of a cell of size `c` (m) that footprint `fp` still resolves (quartzite.slang `qz_w`).
pub fn keep(c: f32, fp: f32) -> f32 {
    let t = ((c / fp - 2.0) / 2.0).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub struct Grain {
    /// Multiplies the rock's colour, mean 1.
    pub tone: [f32; 3],
    /// Height (m, mean 0) and gradient (per m) of the grains drawn.
    pub h: f32,
    pub grad: [f32; 3],
    /// Slope variance in the surface: drawn, and left to the lobe.
    pub drawn2: f32,
    pub left2: f32,
    /// alpha^2 of the GGX lobe: the finest slopes and the part of `left2` that widens a highlight.
    pub lobe2: f32,
    /// Lambert light lost on the drawn slopes, given back to the colour (as materials.slang).
    pub comp: f32,
}

pub fn rock_grain(q: &Fine, fp: f32, rock: &Rock) -> Grain {
    let mut o = Grain { tone: [1.0; 3], h: 0.0, grad: [0.0; 3], drawn2: 0.0, left2: rock.fine2, lobe2: rock.fine2, comp: 1.0 };
    for (l, w) in LEVELS.into_iter().enumerate() {
        let cell = (1u32 << w) as f32 / 4096.0;
        let k = keep(cell, fp);
        let v = 2.0 * (SLOPE_RMS * rock.amp[l] / cell).powi(2);
        // what is not drawn is not lost: k^2 of the variance is on the surface, the rest in the lobe
        o.drawn2 += k * k * v;
        o.left2 += (1.0 - k * k) * v;
        o.lobe2 += LOBE * (1.0 - k * k) * v;
        if k > 0.0 {
            let c = cells(q, w);
            o.h += k * rock.amp[l] * c.h;
            for x in 0..3 {
                o.grad[x] += k * rock.amp[l] / cell * c.grad[x];
            }
            if l == rock.crystal {
                for (id, g) in c.grain {
                    let m = rock.mineral[rock.upto.iter().position(|&u| (id & 255) < u).unwrap_or(3)];
                    for (tone, c) in o.tone.iter_mut().zip(m) {
                        *tone += k * g * (c - 1.0);
                    }
                }
            }
        }
    }
    o.comp = 1.0 / (1.0 - 0.5 * o.drawn2.min(0.8));
    o
}

/// Granite. Relief: fitted to the measured joint profile 4 (granite), checked on profile 5.
/// Minerals: rock-granite's shares and colours (quartz, plagioclase, potassium feldspar, dark),
/// at 0.7 of their contrast under the weathered face's thin film (estimate).
pub const GRANITE: Rock = Rock {
    amp: [0.205e-3, 0.151e-3, 0.111e-3],
    crystal: 0,
    mineral: [[0.825, 0.850, 0.878], [1.157, 1.171, 1.184], [1.214, 1.155, 1.104], [0.405, 0.401, 0.402]],
    upto: [67, 172, 228, 256],
    fine2: 0.114,
};
/// Quartzite. Relief: joint profile 7, a rough aplite, the closest measured rock (no quartzite in the
/// set: estimate). Sugar of 1 mm grains: glassy, milky, iron-filmed, a few dark (estimate).
pub const QUARTZITE: Rock = Rock {
    amp: [0.228e-3, 0.120e-3, 0.063e-3],
    crystal: 2,
    mineral: [[0.871, 0.912, 0.947], [1.150, 1.160, 1.170], [1.080, 0.995, 0.920], [0.500, 0.500, 0.500]],
    upto: [104, 188, 248, 256],
    fine2: 0.19,
};
/// Limestone. Relief: joint profile 3, a gneiss (estimate). Fine lime mud with 2 mm shell and spar.
pub const LIMESTONE: Rock = Rock {
    amp: [0.146e-3, 0.092e-3, 0.059e-3],
    crystal: 1,
    mineral: [[0.982, 0.986, 0.992], [1.180, 1.180, 1.180], [0.840, 0.840, 0.840], [1.020, 0.960, 0.880]],
    upto: [168, 212, 244, 256],
    fine2: 0.164,
};
/// Argillite and shale. Relief: joint profile 1, slate along its cleavage. The grains are clay, far
/// too small to see: a faint mottle.
pub const ARGILLITE: Rock = Rock {
    amp: [0.065e-3, 0.046e-3, 0.032e-3],
    crystal: 1,
    mineral: [[0.950, 0.950, 0.950], [1.050, 1.050, 1.050], [0.985, 1.000, 1.010], [1.030, 0.995, 0.970]],
    upto: [96, 192, 224, 256],
    fine2: 0.12,
};

#[cfg(test)]
mod tests {
    use super::*;

    const ROCKS: [(&str, Rock); 4] = [("granite", GRANITE), ("quartzite", QUARTZITE), ("limestone", LIMESTONE), ("argillite", ARGILLITE)];
    /// The laboratory profiles: rms (m) of block means of b less those of 2b, b = 0.5, 1, 2 mm.
    /// Barton and Choubey 1977, digitised in the Toronto thesis named in the note.
    const PROFILE_4_GRANITE: [f64; 3] = [0.050e-3, 0.078e-3, 0.107e-3];
    const PROFILE_5_GRANITE: [f64; 3] = [0.049e-3, 0.082e-3, 0.130e-3];

    fn at(n: u32) -> Fine {
        Fine { p: pcg3d([n, 77, 5]).map(|x| x as i32), sub: [0.3, 0.6, 0.1] }
    }
    /// `q` moved by `d` units.
    fn go(q: &Fine, d: [f64; 3]) -> Fine {
        let s = [0, 1, 2].map(|k| f64::from(q.sub[k]) + d[k]);
        Fine { p: [0, 1, 2].map(|k| q.p[k].wrapping_add(s[k].floor() as i32)), sub: s.map(|x| (x - x.floor()) as f32) }
    }
    fn dir(n: u32) -> [f64; 3] {
        let h = pcg3d([n, 3, 9]).map(|x| f64::from(unit(x)) * 2.0 - 1.0);
        let l = (h[0] * h[0] + h[1] * h[1] + h[2] * h[2]).sqrt();
        if !(0.1..=1.0).contains(&l) { dir(n.wrapping_add(1_000_003)) } else { h.map(|x| x / l) }
    }
    fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }
    fn norm(a: [f64; 3]) -> [f64; 3] {
        let l = dot(a, a).sqrt();
        a.map(|x| x / l)
    }

    #[test]
    fn unit_amplitudes_are_as_stated() {
        let (mut h2, mut s2) = (0.0f64, 0.0f64);
        for i in 0..200_000 {
            let c = cells(&at(i), 4);
            h2 += f64::from(c.h).powi(2) / 2e5;
            s2 += c.grad.iter().map(|g| f64::from(*g).powi(2)).sum::<f64>() / 6e5;
        }
        assert!((h2.sqrt() / f64::from(HEIGHT_RMS) - 1.0).abs() < 0.01, "height {}", h2.sqrt());
        assert!((s2.sqrt() / f64::from(SLOPE_RMS) - 1.0).abs() < 0.01, "slope {}", s2.sqrt());
    }

    /// 600 lines of 96 mm, 0.5 mm steps, as the laboratory profiles. The cells of 7.8 to 62 mm
    /// stand in for the neighbour band, growing by the same law: they lean on the 4 to 8 mm octave.
    fn octaves(r: &Rock) -> [f64; 3] {
        let g = f64::from(r.amp[0] / r.amp[1]);
        let mut e = [0.0; 3];
        for l in 0..600 {
            let (q, d) = (at(l + 9_000_000), dir(l));
            let h: Vec<f64> = (0..192)
                .map(|i| {
                    let p = go(&q, d.map(|x| x * f64::from(i) * 2.048));
                    let wide: f64 = (5..9).map(|w| f64::from(r.amp[0]) * g.powi(w - 4) * f64::from(cells(&p, w as u32).h)).sum();
                    f64::from(rock_grain(&p, 1e-4, r).h) + wide
                })
                .collect();
            for (o, b) in [1usize, 2, 4].into_iter().enumerate() {
                let m: Vec<f64> = h.chunks_exact(b).map(|c| c.iter().sum::<f64>() / b as f64).collect();
                e[o] += m.chunks_exact(2).map(|c| ((c[0] - c[1]) / 2.0).powi(2)).sum::<f64>() / (m.len() / 2) as f64 / 600.0;
            }
        }
        e.map(f64::sqrt)
    }
    /// Margin 25%, set before the run: a 96 mm profile holds 24 independent samples of the longest
    /// octave, so its own rms is known to 14% (one sigma).
    #[test]
    fn granite_is_as_rough_as_the_joint_it_was_not_fitted_to() {
        let e = octaves(&GRANITE);
        println!("granite, mm: {:.3?}", e.map(|x| x * 1e3));
        for k in 0..3 {
            assert!((e[k] / PROFILE_4_GRANITE[k] - 1.0).abs() < 0.10, "fit, octave {k}: {}", e[k] / PROFILE_4_GRANITE[k]);
            assert!((e[k] / PROFILE_5_GRANITE[k] - 1.0).abs() < 0.25, "test, octave {k}: {}", e[k] / PROFILE_5_GRANITE[k]);
        }
    }

    /// Height, slope and colour do not jump anywhere, and the slope is the height's own.
    #[test]
    fn continuous_and_slope_is_the_gradient() {
        for i in 0..40_000 {
            let q = at(i);
            let c = cells(&q, 3);
            for a in 0..3 {
                let mut d = [0.0; 3];
                d[a] = 0.02;
                let (x, y) = (cells(&go(&q, d), 3), cells(&go(&q, d.map(|v| -v)), 3));
                let slope = f64::from(x.h - y.h) / 0.04 * 8.0;
                assert!((slope - f64::from(c.grad[a])).abs() < 0.05 + 0.02 * slope.abs(), "{i} {a}: {slope} {}", c.grad[a]);
            }
        }
        // across every kind of cell border
        for i in 0..20_000 {
            let mut q = at(i);
            let a = (i % 3) as usize;
            q.p[a] = (q.p[a] >> 4 << 4) | ((i as i32 / 3 % 4) * 4);
            q.sub[a] = 0.0;
            let mut d = [0.0; 3];
            d[a] = -1e-4;
            let (x, y) = (rock_grain(&q, 1e-4, &GRANITE), rock_grain(&go(&q, d), 1e-4, &GRANITE));
            assert!((x.h - y.h).abs() < 1e-7 && (x.tone[1] - y.tone[1]).abs() < 3e-3, "{i}: {} {}", x.h - y.h, x.tone[1] - y.tone[1]);
        }
    }

    /// Mean height 0 and mean colour 1 at every footprint, and no slope variance lost on the way.
    #[test]
    fn every_distance_keeps_the_means() {
        for (name, r) in ROCKS {
            let share = |k: usize| (r.upto[k] - if k == 0 { 0 } else { r.upto[k - 1] }) as f32 / 256.0;
            for x in 0..3 {
                let m: f32 = (0..4).map(|k| share(k) * r.mineral[k][x]).sum();
                assert!((m - 1.0).abs() < 0.005, "{name}: minerals add up to {m}");
            }
            let total = r.fine2 + rock_grain(&at(1), 1e-4, &r).drawn2;
            for fp in [0.2e-3, 0.4e-3, 0.7e-3, 1.0e-3, 1.5e-3, 2.5e-3, 1.0] {
                let n = 60_000;
                let (mut t, mut h, mut s2) = ([0.0f64; 3], 0.0f64, 0.0f64);
                for i in 0..n {
                    let g = rock_grain(&at(i), fp, &r);
                    for (t, c) in t.iter_mut().zip(g.tone) {
                        *t += f64::from(c) / f64::from(n);
                    }
                    h += f64::from(g.h) / f64::from(n);
                    s2 += g.grad.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() * 2.0 / 3.0 / f64::from(n);
                    assert!((g.drawn2 + g.left2 - total).abs() < 1e-5);
                }
                assert!(t.iter().all(|x| (x - 1.0).abs() < 0.01), "{name} {fp}: colour {t:?}");
                assert!(h.abs() < 3e-6, "{name} {fp}: height {h}");
                let d = f64::from(rock_grain(&at(1), fp, &r).drawn2);
                assert!((s2 - d).abs() < 0.03 * f64::from(total), "{name} {fp}: slopes {s2} stated {d}");
            }
        }
    }

    /// Sun reflected by a dielectric GGX surface, as `mineral_sun` in app.slang (diffuse left out).
    fn gloss(n: [f64; 3], eye: [f64; 3], sun: [f64; 3], alpha: f64) -> f64 {
        let (nl, nv) = (dot(n, sun).max(0.0), dot(n, eye).max(0.0));
        if nl * nv <= 0.0 {
            return 0.0;
        }
        let h = norm([0, 1, 2].map(|k| eye[k] + sun[k]));
        let a2 = alpha * alpha;
        let q = 1.0 + (a2 - 1.0) * dot(n, h).max(0.0).powi(2);
        let vis = 0.5 / (nl * (nv * nv * (1.0 - a2) + a2).sqrt() + nv * (nl * nl * (1.0 - a2) + a2).sqrt()).max(1e-4);
        nl * (0.04 + 0.96 * (1.0 - dot(eye, h).max(0.0)).powi(5)) * a2 * vis / (q * q)
    }

    /// The lobe used far away against the sum over the grains drawn near: the same face, all its
    /// grains resolved, then none. `sun`, `eye`: angles from the normal; `turn`: between them.
    fn near_and_far(r: &Rock, sun: f64, eye: f64, turn: f64) -> [f64; 3] {
        let (n, t, b) = ([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let on = |a: f64, z: f64| [0, 1, 2].map(|k| n[k] * a.cos() + (t[k] * z.cos() + b[k] * z.sin()) * a.sin());
        let (s, e) = (on(sun.to_radians(), 0.0), on(eye.to_radians(), turn.to_radians()));
        let m = 15_000;
        let (mut spec, mut diff) = (0.0, 0.0);
        for i in 0..m {
            let g = rock_grain(&at(i), 1e-4, r);
            let f = norm([-f64::from(g.grad[0]), -f64::from(g.grad[1]), 1.0]);
            // seen from the eye, a facet counts by the area it shows
            let shown = (dot(f, e) / f[2]).max(0.0) / e[2];
            spec += shown * gloss(f, e, s, f64::from(g.lobe2).sqrt()) / f64::from(m);
            diff += shown * dot(f, s).max(0.0) / s[2] * f64::from(g.comp) / f64::from(m);
        }
        [spec, gloss(n, e, s, f64::from(rock_grain(&at(0), 1.0, r).lobe2).sqrt()), diff]
    }
    /// LOBE is fitted on granite with sun and eye at 30 and 45 degrees; the other rocks and angles
    /// are the check. Margin 12%: a highlight on dry rock is a twentieth of its light, so that is
    /// under 1% of what is seen.
    #[test]
    fn roughness_far_away_follows_from_the_grains() {
        for (name, r) in ROCKS {
            for (sun, eye, turn) in [(30.0, 30.0, 180.0), (45.0, 45.0, 180.0), (50.0, 20.0, 180.0), (50.0, 30.0, 90.0), (30.0, 10.0, 0.0), (60.0, 60.0, 180.0)] {
                let [near, far, _] = near_and_far(&r, sun, eye, turn);
                println!("{name} sun {sun} eye {eye} turn {turn}: near {near:.4} far {far:.4} ratio {:.2}", near / far);
                assert!((near / far - 1.0).abs() < 0.12, "{name} {sun} {eye} {turn}: {}", near / far);
            }
            // diffuse light, seen from all round: the same as the plain face within 3%
            for (sun, eye) in [(20.0, 30.0), (50.0, 30.0), (60.0, 45.0)] {
                let d = (0..8).map(|t| near_and_far(&r, sun, eye, f64::from(t) * 45.0)[2]).sum::<f64>() / 8.0;
                println!("{name} sun {sun} eye {eye}: diffuse {d:.3}");
                assert!((d - 1.0).abs() < 0.03, "{name} {sun} {eye}: diffuse {d}");
            }
        }
    }

    /// The shader's f32 path to the lattice: camera fraction plus 256 p, then 16 times finer.
    #[test]
    fn precision_holds_where_the_grains_show() {
        for (reach, most) in [(0.5f64, 0.01f64), (2.0, 0.01), (8.0, 0.04)] {
            let mut worst = 0.0f64;
            for i in 0..100_000 {
                let h = pcg3d([i, 8, 8]).map(|x| f64::from(x) / 4_294_967_296.0);
                let p = dir(i).map(|x| x * reach);
                let u = [0, 1, 2].map(|k| h[k] as f32 + p[k] as f32 * 256.0);
                let q = Fine::from_lattice(u.map(|x| x.floor() as i32), u.map(|x| x - x.floor()));
                for k in 0..3 {
                    let exact = (f64::from(h[k] as f32) + p[k] * 256.0) * 16.0;
                    worst = worst.max((f64::from(q.p[k]) + f64::from(q.sub[k]) - exact).abs());
                }
            }
            println!("within {reach} m: off by {worst:.5} units of 0.244 mm");
            assert!(worst < most, "{reach} m: {worst}");
        }
    }

    #[test]
    fn same_place_same_grain() {
        let mut sum = 0u32;
        for i in 0..10_000 {
            for w in LEVELS {
                for (id, _) in cells(&at(i), w).grain {
                    sum = sum.rotate_left(5) ^ id;
                }
            }
        }
        assert_eq!(sum, 0xccbc_d308, "{sum:#010x}");
        // the lattice wraps without a seam
        let (a, b) = (Fine { p: [i32::MAX, 5, 9], sub: [0.999_99, 0.5, 0.5] }, Fine { p: [i32::MIN, 5, 9], sub: [0.0, 0.5, 0.5] });
        assert!((rock_grain(&a, 1e-4, &GRANITE).h - rock_grain(&b, 1e-4, &GRANITE).h).abs() < 1e-7);
    }

    /// `shaders/rock_grain.slang` on the CPU against this file (tests/rock_grain_cpu/run.sh).
    #[test]
    #[ignore = "needs slangc: tests/rock_grain_cpu/run.sh"]
    fn shader_agrees() {
        use std::io::Write;
        let of = |l: i32| match l {
            5 => GRANITE,
            4 => ARGILLITE,
            3 => LIMESTONE,
            _ => QUARTZITE,
        };
        let n = 40_000u32;
        let places: Vec<([i32; 3], i32, [f32; 3], f32)> = (0..n)
            .map(|i| (pcg3d([i, 1, 2]).map(|x| x as i32), 2 + (i % 4) as i32, pcg3d([i, 3, 4]).map(unit), 0.2e-3 + 2e-3 * unit(pcg3d([i, 5, 6])[0])))
            .collect();
        let mut input = n.to_le_bytes().to_vec();
        places.iter().for_each(|(p, l, _, _)| p.iter().chain([l]).for_each(|x| input.extend(x.to_le_bytes())));
        places.iter().for_each(|(_, _, s, f)| s.iter().chain([f]).for_each(|x| input.extend(x.to_le_bytes())));
        let mut run = std::process::Command::new(std::env::var("STW_RG_PROBE").unwrap())
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut to = run.stdin.take().unwrap();
        std::thread::spawn(move || to.write_all(&input).unwrap());
        let out: Vec<f32> = run.wait_with_output().unwrap().stdout.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
        assert_eq!(out.len(), 8 * n as usize);
        let mut worst = [0.0f32; 3];
        for ((p, l, s, f), o) in places.iter().zip(out.chunks_exact(8)) {
            let g = rock_grain(&Fine::from_lattice(*p, *s), *f, &of(*l));
            for x in 0..3 {
                worst[0] = worst[0].max((o[x] - g.tone[x] * g.comp).abs());
                worst[1] = worst[1].max((o[4 + x] - g.grad[x]).abs());
            }
            worst[2] = worst[2].max((o[3] - g.lobe2).abs());
        }
        println!("shader against twin: colour {:.1e} slope {:.1e} lobe {:.1e}", worst[0], worst[1], worst[2]);
        assert!(worst.iter().all(|&w| w < 1e-4), "{worst:?}");
    }
}
