//! Blades, far tufts and canopy of one place, seen from the same eye: ground hidden, colour, height.
use super::contracts::*;
use super::*;

/// What a view shows of the plants over a rectangle of ground.
#[derive(Clone, Copy, Default, Debug)]
pub struct Seen {
    pub hidden: f32,
    pub lit: [f32; 3],
    pub refl: [f32; 3],
    pub sun: f32,
    /// Mean height of what is seen, and the height a tenth of it stands over (m).
    pub high: f32,
    pub tall: f32,
    /// Cover added up without overlap.
    pub load: f32,
    pub clumps: usize,
}

/// Picture of `clumps` over the ground `at` +- `half` in pixels of 5 mm, near over far.
pub fn look(s: &Scene, groups: &[Vec<Clump>; 4], eye: f32, at: [f32; 2], half: [f32; 2]) -> Seen {
    let mut e: Vec<[[f32; 4]; 6]> = Vec::new();
    let mut count = 0;
    for b in 0..4 {
        let tan = eye / at[1];
        let back = (1.6 / tan).min(at[1] - half[1] - 1.0);
        let mine: Vec<Clump> = groups[b].iter().filter(|c| { let r = s.root(c); (r[0] - at[0]).abs() < half[0] + 1.0 && r[1] < at[1] + half[1] + 1.0 && r[1] > at[1] - half[1] - 1.0 - back }).copied().collect();
        count += mine.len();
        let slots = [128, 64, 16, 6][b] * 8;
        for part in mine.chunks(524_288 / slots) {
            let mut t = s.clone();
            t.clumps = vec![0; b * CAPACITY as usize * 32];
            for c in part {
                t.clumps.extend_from_slice(bytemuck::bytes_of(&c.0));
                t.clumps.extend_from_slice(bytemuck::bytes_of(&c.1));
            }
            t.opt[1] = b as u32;
            let n = part.len();
            let o = t.run(Entry::Element, [n as u32, 1, slots as u32], 6 * slots * n);
            e.extend(o.probe.chunks_exact(6).filter(|p| p[0][3] > 0.0).map(|p| <[[f32; 4]; 6]>::try_from(p).unwrap()));
        }
    }
    let dist = |p: &[[f32; 4]; 6]| (0..3).map(|k| (p[0][k] + p[2][k]).powi(2)).sum::<f32>();
    e.sort_by(|a, b| dist(a).total_cmp(&dist(b)));
    // pinhole looking north: (u, w) = (east, up) / north
    let step = 0.005 / at[1];
    let vstep = 0.005 / (at[1] * at[1] / at[1].hypot(eye));
    let (n0, n1) = (at[1] - half[1], at[1] + half[1]);
    let (w0, w1) = (-eye / n0, -eye / n1);
    let reach = [at[0] - half[0], at[0] + half[0]];
    let us: Vec<f32> = [n0, n1].iter().flat_map(|n| reach.map(|e| e / n)).collect();
    let (u0, u1) = (us.iter().copied().fold(f32::MAX, f32::min), us.iter().copied().fold(f32::MIN, f32::max));
    let (nx, ny) = (((u1 - u0) / step).ceil() as i32, ((w1 - w0) / vstep).ceil() as i32);
    let mut clear = vec![1f32; (nx * ny) as usize];
    let mut out = Seen { clumps: count, ..Default::default() };
    let mut hist = vec![0f32; 400];
    let mut own = 0.0;
    let inside = |x: i32, y: i32| {
        let n = -eye / (w0 + (y as f32 + 0.5) * vstep);
        n > n0 && n < n1 && ((u0 + (x as f32 + 0.5) * step) * n - at[0]).abs() < half[0]
    };
    for p in &e {
        if p[..4].iter().any(|c| c[1] < 0.3) { continue; }
        let q: Vec<[f32; 2]> = p[..4].iter().map(|c| [(c[0] / c[1] - u0) / step, (c[2] / c[1] - w0) / vstep]).collect();
        let lim = |k: usize, m: i32| (q.iter().map(|c| c[k]).fold(f32::MAX, f32::min).floor().max(0.0) as i32, (q.iter().map(|c| c[k]).fold(f32::MIN, f32::max).ceil() as i32).min(m));
        let ((x0, x1), (y0, y1)) = (lim(0, nx), lim(1, ny));
        for y in y0..y1 {
            for x in x0..x1 {
                let c = [x as f32 + 0.5, y as f32 + 0.5];
                let side = |a: usize, b: usize| (q[b][0] - q[a][0]) * (c[1] - q[a][1]) - (q[b][1] - q[a][1]) * (c[0] - q[a][0]);
                let tri = |a, b, d| { let (i, j, k) = (side(a, b), side(b, d), side(d, a)); (i >= 0.0 && j >= 0.0 && k >= 0.0) || (i <= 0.0 && j <= 0.0 && k <= 0.0) };
                if !(tri(0, 1, 2) || tri(0, 2, 3)) || !inside(x, y) { continue; }
                let t = &mut clear[(y * nx + x) as usize];
                out.load += p[0][3];
                let w = *t * p[0][3];
                *t -= w;
                for (k, (r, l)) in p[4].iter().zip(&p[5]).take(3).enumerate() {
                    out.refl[k] += w * r;
                    out.lit[k] += w * l;
                }
                out.sun += w * p[3][3];
                out.high += w * p[1][3];
                hist[((p[1][3].max(0.0) * 100.0) as usize).min(399)] += w;
                own += w;
            }
        }
    }
    let mut px = 0.0;
    for y in 0..ny { for x in 0..nx { if inside(x, y) { px += 1.0; out.hidden += 1.0 - clear[(y * nx + x) as usize]; } } }
    out.hidden /= px;
    out.load /= px;
    let own = own.max(1e-6);
    for k in 0..3 { out.refl[k] /= own; out.lit[k] /= own; }
    out.sun /= own;
    out.high /= own;
    let mut top = 0.0;
    for k in (0..400).rev() { top += hist[k]; if top > 0.1 * own { out.tall = k as f32 * 0.01; break; } }
    out
}

fn mean(v: &[Seen]) -> Seen {
    let mut m = Seen::default();
    let h: f32 = v.iter().map(|s| s.hidden).sum::<f32>().max(1e-6);
    for s in v {
        let w = s.hidden / h;
        m.hidden += s.hidden / v.len() as f32;
        m.sun += w * s.sun; m.high += w * s.high; m.tall += w * s.tall; m.clumps += s.clumps;
        for k in 0..3 { m.lit[k] += w * s.lit[k]; m.refl[k] += w * s.refl[k]; }
    }
    m
}

/// Canopy over the same ground, `alone`: at full weight, as past the blades.
pub fn canopy(s: &Scene, at: [f32; 2], half: [f32; 2], alone: bool) -> Seen {
    let mut b = s.clone();
    if alone { (b.f.lod[0], b.f.lod[1]) = (0.01, 0.02); }
    b.f.debug[0] = 3.0;
    let c = b.ground(at, half, 24);
    b.f.debug[0] = 6.0;
    let l = b.ground(at, half, 24);
    let hidden = c.iter().map(|p| p.0[0]).sum::<f32>() / c.len() as f32;
    Seen { hidden, lit: std::array::from_fn(|k| l.iter().map(|p| p.0[k]).sum::<f32>() / l.len() as f32 / hidden.max(1e-6)), ..Default::default() }
}

const RECTS: [f32; 4] = [-15.0, -5.0, 5.0, 15.0];
const HALF: [f32; 2] = [2.5, 2.5];

fn show(n: &str, s: Seen) {
    let y = |c: [f32; 3]| luma(&c);
    println!("   {n:14} hidden {:.3}  lit Y {:.3} r/g {:.3} b/g {:.3}  refl {:.3} {:.3} {:.3}  sun share {:.2}  high {:.2} tall {:.2}  n {}", s.hidden, y(s.lit), s.lit[0] / s.lit[1], s.lit[2] / s.lit[1], s.refl[0], s.refl[1], s.refl[2], s.sun, s.high, s.tall, s.clumps);
}

#[test]
#[ignore = "prints a table, asserts nothing"]
fn tables() {
    let only = std::env::var("STW_XC_PROFILE").ok().map(|v| v.parse::<usize>().unwrap());
    for q in (0..NUM_PROFILES).filter(|q| only.is_none_or(|o| o == *q)) {
        for alt in if q == 4 { vec![1800.0f32, 2300.0] } else { vec![1300.0] } {
            for (d, el) in [(24.0f32, 5.0f32), (24.0, 10.0), (24.0, 30.0), (24.0, 60.0), (38.0, 5.0), (38.0, 10.0), (38.0, 30.0), (38.0, 60.0)] {
                let eye = d * el.to_radians().tan();
                let mut s = Scene::new(q, eye);
                s.f.debug[3] = alt;
                println!("profile {q} alt {alt} d {d} el {el}");
                let mut b = s.clone();
                (b.f.lod[0], b.f.lod[1]) = (d + 9.0, d + 10.0);
                b.window([0, 0]);
                let near = b.place().clumps;
                show("blades", mean(&RECTS.map(|e| look(&b, &near, eye, [e, d], HALF))));
                let mut w = s.clone();
                (w.f.lod[0], w.f.lod[1]) = (0.01, 0.02);
                let far = far_tufts(&w, d);
                show("far tufts", mean(&RECTS.map(|e| look(&w, &far, eye, [e, d], HALF))));
                show("canopy", mean(&RECTS.map(|e| canopy(&s, [e, d], HALF, true))));
            }
        }
    }
}

/// Sun that reaches the ground between the drawn tufts, against what the canopy's ground gets.
#[test]
#[ignore = "prints a table, asserts nothing"]
fn shadows() {
    for q in 0..NUM_PROFILES {
        for up in [10.0f32, 20.0, 35.0, 50.0, 70.0] {
            // looking down the sun's ray: ground that is seen is ground that is lit
            let d = 20.0f32.min(60.0 / up.to_radians().tan());
            let eye = d * up.to_radians().tan();
            let mut b = Scene::new(q, eye);
            if q == 4 { b.f.debug[3] = 2300.0; }
            (b.f.lod[0], b.f.lod[1]) = (d + 9.0, d + 10.0);
            b.window([0, 0]);
            let near = b.place().clumps;
            let lit = 1.0 - mean(&RECTS.map(|e| look(&b, &near, eye, [e, d], HALF))).hidden;
            let mut t = b.clone();
            t.light(up, NOON);
            t.window([0, 0]);
            t.tufts = t.place().emergent;
            let foot = t.run(Entry::Foot, [64, 64, 1], 64 * 64).probe;
            let m: [f32; 3] = std::array::from_fn(|k| foot.iter().map(|p| p[k]).sum::<f32>() / foot.len() as f32);
            println!("profile {q} sun {up}: lit ground, drawn blades {lit:.2}, tuft_foot {:.2} (sky {:.2}, thatch {:.2}), canopy ground 0.80", m[0], m[1], m[2]);
        }
    }
}

/// Whole colour (plants and the ground between them) of the canopy by distance, for the changes it
/// makes on its own past the blades. Rectangles grow with distance so patches average out.
#[test]
#[ignore = "prints a table, asserts nothing"]
fn canopy_by_distance() {
    for q in 0..NUM_PROFILES {
        for el in [5.0f32, 10.0, 30.0] {
            for d in [60.0f32, 150.0, 300.0, 600.0, 1500.0, 6000.0] {
                let mut s = Scene::new(q, d * el.to_radians().tan());
                if q == 4 { s.f.debug[3] = 2300.0; }
                let half = [(0.2 * d).max(30.0), 0.2 * d];
                let c = canopy(&s, [0.0, d], half, false);
                s.f.debug[0] = 0.0;
                let g = s.ground([0.0, d], half, 48);
                let whole: [f32; 3] = std::array::from_fn(|k| g.iter().map(|p| p.0[k]).sum::<f32>() / g.len() as f32);
                println!("profile {q} el {el} d {d}: hidden by grass {:.3}, grass Y {:.3} r/g {:.3} b/g {:.3}, whole Y {:.3} r/g {:.3} b/g {:.3}", c.hidden, luma(&c.lit), c.lit[0] / c.lit[1], c.lit[2] / c.lit[1], luma(&whole), whole[0] / whole[1], whole[2] / whole[1]);
            }
        }
    }
}

/// Blades, far tufts and canopy as swarm/autumn (01635a9e) cures them by day of year. Its three
/// shader lines are in the folder STW_XC_SHADERS names; its table arithmetic is repeated here.
#[test]
#[ignore = "prints a table, asserts nothing"]
fn by_day_of_year() {
    for q in 0..NUM_PROFILES {
        for alt in if q == 4 { vec![1800.0f32, 2300.0] } else { vec![1300.0] } {
            for (doy, f) in [(176, 0.0f32), (244, 0.5), (274, 0.93), (305, 1.0)] {
                let (d, el) = (38.0f32, 10.0f32);
                let eye = d * el.to_radians().tan();
                let mut s = Scene::new(q, eye);
                s.f.debug[3] = alt - 1500.0 * f;
                for (g, t) in s.species.iter_mut().zip(species::SPECIES) {
                    g.cured[3] = t.cured_share + (1.0 - t.cured_share) * f;
                    g.head[3] = f;
                }
                let (mut add, mut sum) = ([0f32; 3], 0f32);
                for (code, w) in species::PROFILES[q].slots {
                    let t = &species::SPECIES[species::species_index(code)];
                    let (a, c) = (w * t.crown_r_m * t.crown_r_m, species::clump_cure_slope(t));
                    for k in 0..3 { add[k] += a * c[k] * (1.0 - t.cured_share) * f; }
                    sum += a;
                }
                for (c, a) in s.profiles[q].canopy.iter_mut().zip(add) {
                    *c += a / sum;
                }
                s.profiles[q].cure[3] = f;
                println!("profile {q} alt {alt} day {doy}");
                let mut b = s.clone();
                (b.f.lod[0], b.f.lod[1]) = (d + 9.0, d + 10.0);
                b.window([0, 0]);
                let near = b.place().clumps;
                show("blades", mean(&RECTS.map(|e| look(&b, &near, eye, [e, d], HALF))));
                (b.f.lod[0], b.f.lod[1]) = (0.01, 0.02);
                let far = far_tufts(&b, d);
                show("far tufts", mean(&RECTS.map(|e| look(&b, &far, eye, [e, d], HALF))));
                show("canopy", mean(&RECTS.map(|e| canopy(&s, [e, d], HALF, true))));
            }
        }
    }
}

/// Far tufts in front of and on the ground looked at (nothing else would fit the clump buffer).
pub fn far_tufts(s: &Scene, d: f32) -> [Vec<Clump>; 4] {
    let mut t = s.clone();
    let (reach, side) = (0.5 * (d + 6.0), 22.0);
    let k = 1000.0;
    t.f.view_proj = [[0.0; 4]; 4];
    for c in 0..3 {
        t.f.view_proj[c][0] = t.f.basis_n[c] * k / reach;
        t.f.view_proj[c][1] = t.f.basis_e[c] * k / side;
    }
    t.f.view_proj[3] = [-k, 0.0, 0.0, k];
    t.place_far().clumps
}

/// Canopy cover at 38 m by view height for a row of `fill` values, to pick one.
#[test]
#[ignore = "prints a table, asserts nothing"]
fn fills() {
    for q in 0..NUM_PROFILES {
        for el in [5.0f32, 10.0, 30.0, 60.0] {
            let mut s = Scene::new(q, 38.0 * el.to_radians().tan());
            if q == 4 { s.f.debug[3] = 2300.0; }
            let row = [0.03f32, 0.05, 0.07, 0.09, 0.11, 0.13, 0.16, 0.20, 0.24, 0.28, 0.36, 0.50].map(|f| {
                s.profiles[q].canopy[3] = f;
                format!("{f:.2}: {:.3}", mean(&RECTS.map(|e| canopy(&s, [e, 38.0], HALF, true))).hidden)
            });
            println!("profile {q} el {el}  {}", row.join("  "));
        }
    }
}

/// `look` against two things known without it: a wall of one element, and the area `plant_probe`
/// adds up (what is hidden is never more than 1 - exp(-area) by much, and never over the area).
#[test]
fn look_measures_area() {
    if program().is_none() { return; }
    let (d, el) = (24.0f32, 30.0f32);
    let eye = d * el.to_radians().tan();
    let mut b = Scene::new(0, eye);
    (b.f.lod[0], b.f.lod[1]) = (d + 9.0, d + 10.0);
    b.window([0, 0]);
    let near = b.place().clumps;
    let half = [6.0, 4.0];
    let seen = look(&b, &near, eye, [0.0, d], half);
    let inside: Vec<Clump> = near[2].iter().filter(|c| { let r = b.root(c); r[0].abs() < half[0] && (r[1] - d).abs() < half[1] }).copied().collect();
    let area = b.plants(2, &inside).iter().map(|p| p[0][0]).sum::<f32>() / (4.0 * half[0] * half[1] * el.to_radians().sin());
    println!("area {area:.3}, drawn {:.3}, hidden {:.3}, 1 - exp(-area) {:.3}", seen.load, seen.hidden, 1.0 - (-area).exp());
    assert!((seen.load / area - 1.0).abs() < 0.08);
    assert!(seen.hidden < seen.load && seen.hidden < 1.02 * (1.0 - (-area).exp()));
}

/// Brightness of the plants by the side the sun is on, as a share of a white level ground's.
#[test]
#[ignore = "prints a table, asserts nothing"]
fn by_sun_side() {
    let white = |s: &Scene, up: f32| luma(&s.f.sun_w) * up.to_radians().sin() + luma(&s.f.sky_w);
    for q in [0, 2, 3] {
        for up in [20.0f32, 45.0] {
            for (name, e, n) in [("ahead", 0.0f32, 1.0f32), ("beside", 1.0, 0.0), ("behind", 0.0, -1.0)] {
                let (d, el) = (30.0f32, 5.0f32);
                let eye = d * el.to_radians().tan();
                let mut s = Scene::new(q, eye);
                s.light(up, if up < 30.0 { LOW } else { NOON });
                let (sn, c) = up.to_radians().sin_cos();
                for k in 0..3 { s.f.sun[k] = s.f.basis_u[k] * sn + (s.f.basis_e[k] * e + s.f.basis_n[k] * n) * c; }
                let mut b = s.clone();
                (b.f.lod[0], b.f.lod[1]) = (d + 9.0, d + 10.0);
                b.window([0, 0]);
                let near = b.place().clumps;
                let two = [RECTS[1], RECTS[2]];
                let w = white(&s, up);
                let g = mean(&two.map(|e| look(&b, &near, eye, [e, d], HALF)));
                (b.f.lod[0], b.f.lod[1]) = (0.01, 0.02);
                let far = far_tufts(&b, d);
                let f = mean(&two.map(|e| look(&b, &far, eye, [e, d], HALF)));
                let c = mean(&two.map(|e| canopy(&s, [e, d], HALF, true)));
                println!("profile {q} sun {up} {name}: blades {:.3}, far tufts {:.3}, canopy {:.3}", luma(&g.lit) / w, luma(&f.lit) / w, luma(&c.lit) / w);
            }
        }
    }
}

/// Rule 4 at the blades' end (22 to 54 m): ground hidden by blades, and by canopy alone and with the
/// far tufts over it, at 38 m.
fn at_the_end_of_the_blades(q: usize, el: f32) -> [f32; 3] {
    let d = 38.0;
    let eye = d * el.to_radians().tan();
    let mut b = Scene::new(q, eye);
    let (two, half) = ([RECTS[1], RECTS[2]], HALF); // one square alone is off by 0.09
    let c = mean(&two.map(|e| canopy(&b, [e, d], half, true))).hidden;
    (b.f.lod[0], b.f.lod[1]) = (d + 9.0, d + 10.0);
    b.window([0, 0]);
    let near = b.place().clumps;
    let g = mean(&two.map(|e| look(&b, &near, eye, [e, d], half))).hidden;
    (b.f.lod[0], b.f.lod[1]) = (0.01, 0.02);
    let far = far_tufts(&b, d);
    let f = mean(&two.map(|e| look(&b, &far, eye, [e, d], half))).hidden;
    [g, c, 1.0 - (1.0 - c) * (1.0 - f)]
}

/// From a standing eye the canopy hides what the blades hid.
#[test]
fn a_standing_eye_sees_the_same_cover() {
    if program().is_none() {
        return;
    }
    for q in [0, 2, 3] {
        let [blades, canopy, _] = at_the_end_of_the_blades(q, 5.0);
        println!("profile {q}: blades {blades:.3}, canopy {canopy:.3}");
        assert!((canopy - blades).abs() < 0.08, "profile {q}: blades {blades:.3}, canopy {canopy:.3}");
    }
}

/// The same from a hill or the air, far tufts included. 2026-12-25: 0.10 to 0.28 too much.
#[test]
#[ignore = "fails until `fill` is fitted again with the far tufts counted"]
fn a_view_from_above_sees_the_same_cover() {
    let mut bad = Vec::new();
    for q in 0..NUM_PROFILES {
        for el in [10.0, 30.0] {
            let [blades, canopy, both] = at_the_end_of_the_blades(q, el);
            println!("profile {q} at {el} deg: blades {blades:.3}, canopy {canopy:.3}, with far tufts {both:.3}");
            if (both - blades).abs() > 0.06 {
                bad.push((q, el, blades, both));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
