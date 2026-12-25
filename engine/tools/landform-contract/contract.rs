//! The contract every landform generator must keep, checked over random places on all six cube faces,
//! at cell corners and at cube-face edges, with the real metrics of the cube-sphere. Std only.
//! Heights are judged as `weight * dh`, which is what reaches the ground, except the zero mean.
//! Run it with `tools/landform-contract/run.sh <generator.rs>`.
use crate::site::*;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;

/// `raw` is the height before the mean is taken out: form-sum blends it and takes one mean per cell.
pub type Raw = fn(&Site, [u32; 4]) -> f32;
pub type Gen = (fn(&Site, [u32; 4]) -> Relief, fn(&Site) -> f32, Option<Raw>);
pub const SEED: [u32; 4] = [0x5EED, 54, 2026, 7];
const FULL: f64 = 4_294_967_296.0;
const UNIT: u32 = 14; // level-32 units per level-18 cell, log2
/// Step allowed between places 2.3 mm apart beyond the slope beside it, m. A kink at the foot of a steep
/// riser reaches 4 mm; a stamp cut off too early makes centimetres and more. Pages have 1.1 m cells.
const JUMP: f32 = 0.01;

// ---------------------------------------------------------------- the planet, as in planet-shape
fn uv(s: f64) -> f64 { if s >= 0.5 { (4.0 * s * s - 1.0) / 3.0 } else { (1.0 - 4.0 * (1.0 - s) * (1.0 - s)) / 3.0 } }
fn st(u: f64) -> f64 { if u >= 0.0 { 0.5 * (1.0 + 3.0 * u).sqrt() } else { 1.0 - 0.5 * (1.0 - 3.0 * u).sqrt() } }
fn normal(face: u8, s: f64, t: f64) -> [f64; 3] {
    let (u, v) = (uv(s), uv(t));
    let n = 1.0 / (1.0 + u * u + v * v).sqrt();
    let (a, b, c) = (n, u * n, v * n);
    match face { 0 => [a, b, c], 1 => [-b, a, c], 2 => [-b, -c, a], 3 => [-a, -c, -b], 4 => [c, -a, -b], _ => [c, b, -a] }
}
fn ecef(n: [f64; 3]) -> [f64; 3] {
    let (a, b) = (6_378_137.0f64, 6_356_752.314_245_179f64);
    let k = (a * a * (n[0] * n[0] + n[1] * n[1]) + b * b * n[2] * n[2]).sqrt();
    [a * a * n[0] / k, a * a * n[1] / k, b * b * n[2] / k]
}
fn key(n: [f64; 3]) -> (u8, f64, f64) {
    let m = n.map(f64::abs);
    let x = if m[0] > m[1] { if m[0] > m[2] { 0 } else { 2 } } else if m[1] > m[2] { 1 } else { 2 };
    let f = if n[x] < 0.0 { x as u8 + 3 } else { x as u8 };
    let (u, v) = match f {
        0 => (n[1] / n[0], n[2] / n[0]), 1 => (-n[0] / n[1], n[2] / n[1]), 2 => (-n[0] / n[2], -n[1] / n[2]),
        3 => (n[2] / n[0], n[1] / n[0]), 4 => (n[2] / n[1], -n[0] / n[1]), _ => (-n[1] / n[2], -n[0] / n[2]),
    };
    (f, st(u) * FULL, st(v) * FULL)
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }

struct Rng(u32, u32);
impl Rng {
    fn n(&mut self) -> u32 { self.1 += 1; pcg4d(pcg4d([self.0, self.1, 99, 1]))[0] }
    fn f(&mut self) -> f32 { unit(self.n()) }
    fn r(&mut self, a: f32, b: f32) -> f32 { a + (b - a) * self.f() }
}

/// Smooth hills around a place: every field of `Site` as a function of the address.
#[derive(Clone)]
struct World { face: u8, i: u32, j: u32, origin: [f64; 3], east: [f64; 3], north: [f64; 3], elev: f64, grad: [f64; 2], wave: [[f64; 4]; 4], soft: [[f64; 4]; 4], ground: Ground, edge: bool }
const GROUNDS: [Ground; 10] = [Ground::Quartzite, Ground::Granite, Ground::Limestone, Ground::Shale, Ground::Till, Ground::Colluvium, Ground::Alluvium, Ground::LakeBeds, Ground::Playa, Ground::Sand];
impl World {
    fn new(id: u32) -> World {
        let r = &mut Rng(id, 0);
        let face = (id % 6) as u8;
        let edge = id % 4 == 3;
        let (mut i, mut j) = (r.n(), r.n());
        if edge { // a cube-face edge, now and then a cube corner
            let end = |r: &mut Rng| if r.n() & 1 == 0 { r.n() >> 17 } else { !(r.n() >> 17) };
            match r.n() % 5 { 0 => { i = end(r); j = end(r); } 1 | 2 => i = end(r), _ => j = end(r) }
        }
        let n = normal(face, f64::from(i) / FULL, f64::from(j) / FULL);
        let l = n[0].hypot(n[1]).max(1e-12);
        let east = [-n[1] / l, n[0] / l, 0.0];
        let north = [n[1] * east[2] - n[2] * east[1], n[2] * east[0] - n[0] * east[2], n[0] * east[1] - n[1] * east[0]];
        // Heights: anywhere from the lake to the peaks, half of them on an old shoreline.
        let elev = if r.n() & 1 == 0 { r.r(1270.0, 3600.0) } else { [1280.0, 1295.0, 1350.0, 1460.0, 1552.0][r.n() as usize % 5] + r.r(-20.0, 20.0) };
        let (g, t) = (r.r(0.0, 1.0f32).powi(2) * 1.6, r.r(0.0, 6.3));
        let waves = |r: &mut Rng, a: [f32; 4]| [0, 1, 2, 3].map(|k| { let (l, t) = ([700.0, 330.0, 150.0, 90.0][k] * r.r(0.8, 1.25), r.r(0.0, 6.3)); let w = std::f32::consts::TAU / l;
            [f64::from(w * t.cos()), f64::from(w * t.sin()), f64::from(r.r(0.0, 6.3)), f64::from(a[k])] });
        let rough = r.r(0.1, 1.0);
        World { face, i, j, origin: ecef(n), east, north, elev: elev.into(), grad: [f64::from(g * t.cos()), f64::from(g * t.sin())],
            wave: waves(r, [40.0 * rough, 12.0 * rough, 3.0 * rough, 1.0 * rough]), soft: waves(r, [1.0; 4]), ground: GROUNDS[r.n() as usize % 10], edge }
    }
    fn xy(&self, face: u8, i: f64, j: f64) -> [f64; 2] {
        let d = sub(ecef(normal(face, i / FULL, j / FULL)), self.origin);
        [dot(d, self.east), dot(d, self.north)]
    }
    fn on(&self, face: u8, i: u32, j: u32) -> Site {
        let c = f64::from(1u32 << UNIT);
        // The metric is taken around the place itself, as form-place does: no step at cell edges.
        let p = |a: f64, b: f64| self.xy(face, f64::from(i) + a * c, f64::from(j) + b * c);
        let (a, b, d, e) = (p(-0.5, 0.0), p(0.5, 0.0), p(0.0, -0.5), p(0.0, 0.5));
        let [x, y] = self.xy(face, f64::from(i), f64::from(j));
        let (mut el, mut g, mut h) = (self.elev + self.grad[0] * x + self.grad[1] * y, self.grad, [0.0; 3]);
        for [kx, ky, t, a] in self.wave {
            let (sn, cs) = (kx * x + ky * y + t).sin_cos();
            el += a * sn; g[0] += a * kx * cs; g[1] += a * ky * cs;
            h[0] -= a * kx * kx * sn; h[1] -= a * kx * ky * sn; h[2] -= a * ky * ky * sn;
        }
        let q = |k: usize| { let [kx, ky, t, _] = self.soft[k]; (kx * x + ky * y + t).sin() };
        let l = g[0].hypot(g[1]).max(1e-12);
        let f = [-g[0] / l, -g[1] / l];
        Site {
            face, i, j, metric: [[(b[0] - a[0]) as f32, (b[1] - a[1]) as f32], [(e[0] - d[0]) as f32, (e[1] - d[1]) as f32]],
            elev: el as f32, grad: g.map(|v| v as f32),
            curv: [(h[0] * f[0] * f[0] + 2.0 * h[1] * f[0] * f[1] + h[2] * f[1] * f[1]) as f32, (h[0] * f[1] * f[1] - 2.0 * h[1] * f[0] * f[1] + h[2] * f[0] * f[0]) as f32],
            twist: ((h[2] - h[0]) * f[0] * f[1] + h[1] * (f[0] * f[0] - f[1] * f[1])) as f32,
            area: (7.0 + 4.0 * q(0) + 1.5 * q(3)).exp() as f32, above_channel: (40.0 + 35.0 * q(1) + 5.0 * q(2)) as f32,
            cliff_above: (150.0 * q(0) + 50.0 * q(2) + 50.0).max(0.0) as f32, ground: self.ground, rock: (0.5 + 0.7 * q(1)).clamp(0.0, 1.0) as f32,
        }
    }
    fn at(&self, i: u32, j: u32) -> Site { self.on(self.face, i, j) }
    fn random(&self, r: &mut Rng) -> Site { // within two cells of the middle, on the face
        let m = |v: u32, r: &mut Rng| (i64::from(v) + i64::from(r.n() >> 16) - 32768).clamp(0, i64::from(u32::MAX)) as u32;
        self.at(m(self.i, r), m(self.j, r))
    }
}

// ---------------------------------------------------------------- the checks
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rule { SameBits, RawDiffers, CellEdge, Jump, FaceEdge, ZeroMean, Finite, SmallChange, Ulp, FloatDecides, Panic, Address }

#[derive(Default)]
pub struct Report { pub fails: Vec<(Rule, String)>, pub info: Vec<String> }

fn hex(s: &Site) -> String { format!("face {} i {:#x} j {:#x} {:?} elev {} grad {:?} curv {:?} twist {} area {} chan {} cliff {} rock {}", s.face, s.i, s.j, s.ground, s.elev, s.grad, s.curv, s.twist, s.area, s.above_channel, s.cliff_above, s.rock) }

/// What reaches the ground: height, weight, loose debris, stone size.
fn out(g: Gen, s: &Site) -> [f32; 4] {
    let (r, w) = ((g.0)(s, SEED), (g.1)(s));
    let h = g.2.map_or(r.dh, |raw| raw(s, SEED) * s.face_fade());
    [w * h, w, w * r.loose, if w > 0.05 { r.d50 } else { 0.0 }]
}
fn bits(g: Gen, s: &Site) -> [u32; 4] { let r = (g.0)(s, SEED); [r.dh, r.loose, r.d50, (g.1)(s)].map(f32::to_bits) }

/// Worst value of `f` over `n` items on 12 threads; a panic becomes a message.
fn worst<T: Send + Clone>(n: u32, f: impl Fn(u32) -> Vec<(f32, T)> + Sync) -> Result<(Vec<(f32, T)>, u32), String> {
    let (best, panic) = (Mutex::new(Vec::<(f32, T)>::new()), Mutex::new(None));
    std::thread::scope(|sc| { for t in 0..12u32 { let (f, best, panic) = (&f, &best, &panic); sc.spawn(move || {
        for k in (t..n).step_by(12) {
            match catch_unwind(AssertUnwindSafe(|| f(k))) {
                Ok(v) => best.lock().unwrap().extend(v),
                Err(e) => { let m = e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default(); *panic.lock().unwrap() = Some(m); }
            }
        }
    }); } });
    if let Some(p) = panic.into_inner().unwrap() { return Err(p); }
    let mut v = best.into_inner().unwrap();
    let c = v.len() as u32;
    v.sort_by(|a, b| b.0.total_cmp(&a.0));
    v.truncate(1);
    Ok((v, c))
}

/// Sites of the fixed sample whose bits two builds compare.
fn sample() -> Vec<Site> { (0..1200).map(|k| World::new(k % 240).random(&mut Rng(k, 77))).collect() }

pub fn dump(g: Gen) -> Vec<u32> { sample().iter().flat_map(|s| bits(g, s)).collect() }

/// Halves the way between two states, keeping the half with the larger change of output `o`, until
/// they are neighbours. A steep place shrinks to nothing, a jump stays.
fn bisect(g: Gen, o: usize, mut a: Site, mut b: Site, mid: impl Fn(&Site, &Site) -> Option<Site>) -> (f32, Site) {
    let (mut fa, mut fb) = (out(g, &a)[o], out(g, &b)[o]);
    for _ in 0..60 {
        let Some(m) = mid(&a, &b) else { break };
        let fm = out(g, &m)[o];
        if (fm - fa).abs() > (fb - fm).abs() { b = m; fb = fm; } else { a = m; fa = fm; }
        if (fa - fb).abs() < 1e-5 { break; }
    }
    ((fa - fb).abs(), a)
}
const FIELDS: [&str; 10] = ["grad east", "grad north", "elev", "curv along", "curv across", "area", "above_channel", "cliff_above", "rock", "twist"];
fn field(s: &mut Site, k: usize) -> &mut f32 {
    match k { 0 => &mut s.grad[0], 1 => &mut s.grad[1], 2 => &mut s.elev, 3 => &mut s.curv[0], 4 => &mut s.curv[1], 5 => &mut s.area, 6 => &mut s.above_channel, 7 => &mut s.cliff_above, 8 => &mut s.rock, _ => &mut s.twist }
}
fn get(s: &Site, k: usize) -> f32 { *field(&mut { *s }, k) }
fn with(s: &Site, k: usize, v: f32) -> Site { let mut p = *s; *field(&mut p, k) = v; p }

pub fn finite(g: Gen, rep: &mut Report) {
    let mut bad: Vec<String> = vec![];
    let mut n = 0;
    let mut most = 0.0f32;
    for (w, grad) in [[0.0; 2], [1e-7, 0.0], [0.0, -0.4], [0.7, 0.7], [5.0, -3.0], [1e3, 0.0], [0.0, 1e7], [-0.0, 0.0]].into_iter().enumerate() {
        for area in [0.0, 1.0, 1e12] { for curv in [[0.0; 2], [1.0, -1.0], [-1e3, 1e3]] { for cliff in [0.0, 3000.0] { for (elev, chan) in [(-430.0, 0.0), (0.0, 1e4), (1552.0, 0.0), (8848.0, 40.0)] {
            let id = n; n += 1;
            let world = World::new(id * 7 % 400 + w as u32);
            let base = world.random(&mut Rng(id, 3));
            let s = Site { grad, area, curv, twist: curv[1] * 0.5, cliff_above: cliff, elev, above_channel: chan, rock: (id % 3) as f32 * 0.5, ground: GROUNDS[id as usize % 10], ..base };
            match catch_unwind(AssertUnwindSafe(|| ((g.0)(&s, SEED), (g.1)(&s)))) {
                Err(_) => bad.push(format!("panic at {}", hex(&s))),
                Ok((r, w)) => {
                    if ![r.dh, r.loose, r.d50, w].iter().all(|v| v.is_finite()) || !(0.0..=1.0).contains(&w) || r.loose < 0.0 || r.d50 < 0.0 { bad.push(format!("{r:?} weight {w} at {}", hex(&s))); }
                    if grad[0].abs() < 10.0 && grad[1].abs() < 10.0 && curv[0].abs() < 10.0 { most = most.max(r.dh.abs()); }
                }
            }
        } } } }
    }
    if !bad.is_empty() { rep.fails.push((Rule::Finite, format!("{} of {n} extreme places give NaN, infinity, weight outside 0..1, negative debris or a panic; first: {}", bad.len(), bad[0]))); }
    rep.info.push(format!("largest |dh| on extreme but possible ground {most:.2} m"));
}

pub fn check(g: Gen) -> Report {
    let mut rep = Report::default();
    let mut say = |rule: Rule, limit: f32, r: Result<(Vec<(f32, String)>, u32), String>, what: &str| match r {
        Err(p) => rep.fails.push((Rule::Panic, format!("{what}: {p}"))),
        Ok((v, n)) => if let Some((m, s)) = v.first() {
            if *m > limit || m.is_nan() { rep.fails.push((rule, format!("{what}: {m:.4} (limit {limit}) {s}"))) } else { rep.info.push(format!("{what}: worst {m:.5} of {n} (limit {limit})")) }
        },
    };
    // Places where the landform belongs: the 200 heaviest of 3000 worlds, and 40 others.
    let mut all: Vec<(f32, u32)> = (0..3000).map(|k| { let w = World::new(k); (catch_unwind(|| (g.1)(&w.at(w.i, w.j))).unwrap_or(0.0), k) }).collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    let heavy = all.iter().filter(|a| a.0 > 0.2).count();
    let mut home: Vec<World> = all[..200].iter().map(|a| World::new(a.1)).collect();
    // Edge worlds only test the face edge; the others come first.
    home.sort_by_key(|w| w.edge);
    let inner = home.iter().filter(|w| !w.edge).count() as u32;
    home.extend((5000..5040).map(World::new));
    let (home, wn) = (&home, home.len() as u32);

    // 1. Same address, same bits, in any order and on any thread.
    let s0 = sample();
    let first: Vec<[u32; 4]> = match catch_unwind(AssertUnwindSafe(|| s0.iter().map(|s| bits(g, s)).collect())) { Ok(v) => v, Err(_) => vec![] };
    if !first.is_empty() {
        say(Rule::SameBits, 0.0, worst(1200, |k| { let k = 1199 - k as usize; vec![(if bits(g, &s0[k]) == first[k] { 0.0 } else { 1.0 }, hex(&s0[k]))] }), "same address, other bits");
        let other = s0.iter().zip(&first).filter(|(s, f)| (g.0)(s, [9, 9, 9, 9]).dh.to_bits() != f[0]).count();
        let active = first.iter().filter(|f| f32::from_bits(f[0]).abs() > 1e-3).count();
        if active > 100 && other * 2 < active { say(Rule::Address, 0.0, Ok((vec![(1.0, String::new())], 1)), "the seed hardly changes the relief"); }
        let turned = s0.iter().zip(&first).filter(|(s, f)| (g.0)(&Site { face: (s.face + 1) % 6, ..**s }, SEED).dh.to_bits() != f[0]).count();
        if active > 100 && turned * 2 < active { say(Rule::Address, 0.0, Ok((vec![(1.0, String::new())], 1)), "the cube face hardly changes the relief"); }
    }
    if let Some(raw) = g.2 {
        say(Rule::RawDiffers, 0.001, worst(400, |k| { let s = home[(k % wn) as usize].random(&mut Rng(k, 900));
            vec![(((g.0)(&s, SEED).dh - zero_mean(&s, |p| raw(p, SEED))).abs(), hex(&s))] }), "relief().dh differs from zero_mean(raw), and only raw is built in, m");
    }
    // 2. No step across cell edges: the change over one unit at the edge against its neighbours.
    for level in 17..=27u32 {
        say(if level == 18 { Rule::CellEdge } else { Rule::Jump }, JUMP, worst(wn, |k| { let w = &home[k as usize]; let r = &mut Rng(k, 1000 + level);
            (0..4).map(|q| {
                let s = w.random(r); let size = 1u32 << (32 - level);
                let turn = |v: u32| (v & !(size - 1)).clamp(size.max(4), u32::MAX - size - 4) & !(size - 1);
                let e = if q & 1 == 0 { turn(s.i) } else { turn(s.j) };
                // Only the address moves: steps that come from fields are found by the field checks.
                let f = if q & 1 == 0 { w.at(e, s.j) } else { w.at(s.i, e) };
                let p = |d: u32| { let v = e.wrapping_add(d).wrapping_sub(2); out(g, &if q & 1 == 0 { Site { i: v, ..f } } else { Site { j: v, ..f } })[0] };
                let (a, b, c, d) = (p(0), p(1), p(2), p(3));
                ((c - b).abs() - (b - a).abs().max((d - c).abs()), hex(&s))
            }).collect() }), &format!("step across level-{level} cell edges, m"));
    }
    // 3. No jump anywhere along 8 m lines.
    for (o, name, limit) in [(0, "height", JUMP), (1, "weight", 0.01), (2, "debris", JUMP)] {
        say(Rule::Jump, limit, worst(wn * 2, |k| { let w = &home[(k / 2) as usize]; let r = &mut Rng(k, 2000);
            let a = w.random(r); let b = if k & 1 == 0 { w.at(a.i.saturating_add(4096), a.j) } else { w.at(a.i, a.j.saturating_add(4096)) };
            let (d, s) = bisect(g, o, a, b, |a, b| { let (i, j) = (a.i / 2 + b.i / 2 + (a.i & b.i & 1), a.j / 2 + b.j / 2 + (a.j & b.j & 1)); (a.i.abs_diff(b.i).max(a.j.abs_diff(b.j)) > 1).then(|| w.at(i, j)) });
            // Neighbours now: what the address alone changes, less its slope, and what is left when the
            // way between the two sets of fields is halved to the last place.
            let t = if k & 1 == 0 { w.at(s.i.saturating_add(1), s.j) } else { w.at(s.i, s.j.saturating_add(1)) };
            let h = |n: u32| out(g, &if k & 1 == 0 { Site { i: s.i.wrapping_add(n).wrapping_sub(1), ..s } } else { Site { j: s.j.wrapping_add(n).wrapping_sub(1), ..s } })[o];
            let by_address = (h(2) - h(1)).abs() - (h(1) - h(0)).abs().max((h(3) - h(2)).abs());
            let mix = |u: f32| { let mut p = s; for f in 0..10 { *field(&mut p, f) = get(&s, f) * (1.0 - u) + get(&t, f) * u; } p };
            let (mut lo, mut hi) = (0.0f32, 1.0f32);
            for _ in 0..20 { let m = (lo + hi) / 2.0; let c = out(g, &mix(m))[o]; if (c - out(g, &mix(lo))[o]).abs() > (out(g, &mix(hi))[o] - c).abs() { hi = m } else { lo = m } }
            let by_field = (out(g, &mix(lo))[o] - out(g, &mix(hi))[o]).abs();
            vec![(if d > limit { by_address.max(by_field) } else { 0.0 }, hex(&s))] }), &format!("jump of {name} between neighbours 2.3 mm apart"));
    }
    // 4. Cube-face edges: the same place seen from both faces.
    say(Rule::FaceEdge, JUMP, worst(600, |k| { let w = World::new(k * 4 + 3); let r = &mut Rng(k, 3000);
        let s = w.random(r);
        let v = [s.i, !s.i, s.j, !s.j]; let m = (0..4).min_by_key(|&q| v[q]).unwrap();
        let (mut i, mut j) = (s.i, s.j);
        match m { 0 => i = 0, 1 => i = u32::MAX, 2 => j = 0, _ => j = u32::MAX }
        let a = w.at(i, j);
        let (fi, fj) = (f64::from(i) + 0.5, f64::from(j) + 0.5);
        let (oi, oj) = match m { 0 => (fi - 1.0, fj), 1 => (fi + 1.0, fj), 2 => (fi, fj - 1.0), _ => (fi, fj + 1.0) };
        let (f, bi, bj) = key(normal(w.face, oi / FULL, oj / FULL));
        let c = |v: f64| v.clamp(0.0, FULL - 1.0) as u32;
        assert!(f != w.face, "contract: did not cross");
        let b = w.on(f, c(bi), c(bj));
        vec![((out(g, &a)[0] - out(g, &b)[0]).abs(), hex(&a))] }), "step across cube-face edges, m");
    // 5. Zero mean per level-18 cell.
    let rms = Mutex::new((0.0f64, 0u32));
    for real in [false, true] {
        say(Rule::ZeroMean, 0.02, worst(32.min(inner), |k| { let w = &home[k as usize]; let r = &mut Rng(k, 4000);
            let (i0, j0) = (w.i >> UNIT << UNIT, w.j >> UNIT << UNIT);
            let mid = Site { curv: [0.0; 2], twist: 0.0, ..w.at(i0 + 8192, j0 + 8192) }; // a plane
            let (mut m, mut q) = (0.0f64, 0.0f64);
            for c in 0..1024u32 {
                let (i, j) = (i0 + (c % 32) * 512 + (r.n() >> 23), j0 + (c / 32) * 512 + (r.n() >> 23));
                let s = if real { w.at(i, j) } else { mid.moved(i as i32 - mid.i as i32, j as i32 - mid.j as i32) };
                let h = f64::from(match g.2 { Some(raw) if real => raw(&s, SEED), _ => (g.0)(&s, SEED).dh }); m += h / 1024.0; q += h * h / 1024.0;
            }
            if let (true, Some(raw)) = (real, g.2) { for k in 0..64u32 { // the 64 places of site::zero_mean
                m -= f64::from(raw(&w.at(i0 + (k << 8 | (k * 27 & 63) << 2 | 2), j0 + ((k * 19 & 63) << 8 | (k * 45 & 63) << 2 | 2)), SEED)) / 64.0;
            } }
            if real { let mut t = rms.lock().unwrap(); t.0 += q; t.1 += 1; }
            vec![((m.abs() - 0.1 * q.sqrt()).max(0.0) as f32, format!("mean {m:.3} rms {:.3} {}", q.sqrt(), hex(&mid)))] }), if real { "mean of a cell beyond 10% of its rms, real fields, m" } else { "mean of a cell beyond 10% of its rms, on a plane, m" });
    }
    // 6. Fields: no jump, small changes stay small, one unit in the last place does nothing.
    for (f, name) in FIELDS.iter().enumerate() {
        for (o, what, limit) in [(0, "height", 0.003), (1, "weight", 0.01), (2, "debris", 0.003), (3, "stone size", 0.02)] {
            // Elevation has steps of 0.24 mm in f32, which a steep riser multiplies.
            let limit = if f == 2 && o == 0 { 0.01 } else { limit };
            say(Rule::FloatDecides, limit, worst(80, |k| { let w = &home[(k * 3 % wn) as usize]; let r = &mut Rng(k, 5000 + f as u32);
                let a = w.random(r);
                let v = get(&a, f);
                let to = match f { 0 | 1 => v + r.r(-0.4, 0.4), 2 => v + r.r(-15.0, 15.0), 3 | 4 | 9 => v + r.r(-0.03, 0.03), 5 => v * r.r(0.0, 1.0).exp2().powi(6), 8 => r.f(), _ => (v + r.r(-40.0, 40.0)).max(0.0) };
                let b = with(&a, f, to);
                let (d, s) = bisect(g, o, a, b, |a, b| { let (x, y) = (get(a, f), get(b, f)); let m = x + (y - x) * 0.5; (m != x && m != y).then(|| with(a, f, m)) });
                vec![(d, format!("{name} {} {}", get(&s, f), hex(&s)))] }), &format!("{what} jumps as {name} changes"));
        }
        let small = [0.001, 0.001, 0.01, 1e-5, 1e-5, 0.001, 0.01, 0.01, 0.001, 1e-5][f];
        // 1 cm of height may move the ground 10 cm: a riser of 84 degrees.
        say(Rule::SmallChange, if f == 2 { 0.1 } else { 0.05 }, worst(400, |k| { let a = home[(k % wn) as usize].random(&mut Rng(k, 6000 + f as u32)); let v = get(&a, f);
            let b = with(&a, f, if f == 5 { v * 1.001 } else { v + small });
            vec![((out(g, &a)[0] - out(g, &b)[0]).abs(), hex(&a))] }), &format!("height change when {name} changes by {}, m", if f == 5 { "0.1%".into() } else { small.to_string() }));
    }
    say(Rule::SmallChange, 0.05, worst(400, |k| { let a = home[(k % wn) as usize].random(&mut Rng(k, 6500));
        let b = Site { metric: a.metric.map(|r| r.map(|v| v * 1.00001)), ..a };
        vec![((out(g, &a)[0] - out(g, &b)[0]).abs(), hex(&a))] }), "height change when the metric changes by 0.001% (as between two cells), m");
    say(Rule::Ulp, 0.003, worst(1200, |k| { let r = &mut Rng(k, 7000); let a = home[(k % wn) as usize].random(r);
        let n = |v: f32, r: &mut Rng| if v == 0.0 { v } else { f32::from_bits(v.to_bits() + 1 - r.n() % 3) };
        let mut b = a; for f in 0..10 { *field(&mut b, f) = n(get(&a, f), r); }
        for q in 0..4 { b.metric[q / 2][q % 2] = n(a.metric[q / 2][q % 2], r); }
        vec![((out(g, &a)[0] - out(g, &b)[0]).abs(), hex(&a))] }), "height change when every field moves by one unit in the last place, m");
    // Reported, not judged: level ground is a point where the way down has no direction.
    let level = worst(200, |k| { let mut a = home[(k % wn) as usize].random(&mut Rng(k, 8000)); a.grad = [1e-4, 0.0]; let b = Site { grad: [-1e-4, 0.0], ..a }; vec![((out(g, &a)[0] - out(g, &b)[0]).abs(), String::new())] });
    finite(g, &mut rep);
    if let Ok((v, _)) = level { rep.info.push(format!("height change through level ground (slope -1e-4 to 1e-4) {:.4} m", v[0].0)); }
    let t = rms.into_inner().unwrap();
    rep.info.push(format!("{heavy} of 3000 random places have weight over 0.2; relief there {:.3} m rms", (t.0 / f64::from(t.1.max(1))).sqrt()));
    if heavy == 0 { rep.info.push("WARNING: the random places never reach this landform's home, a pass says little".into()); }
    rep
}

pub fn main_for(name: &str, g: Gen) {
    std::panic::set_hook(Box::new(|p| { static ONE: Mutex<u32> = Mutex::new(0); let mut n = ONE.lock().unwrap(); *n += 1; if *n <= 3 { eprintln!("  {p}"); } }));
    let arg: Vec<String> = std::env::args().collect();
    match arg[1].as_str() {
        "dump" => { // the unoptimised build, with overflow checks
            let mut rep = Report::default();
            finite(g, &mut rep);
            for (r, m) in &rep.fails { println!("FAIL {r:?} (debug build) {m}"); }
            match catch_unwind(AssertUnwindSafe(|| dump(g))) {
                Ok(v) => std::fs::write(&arg[2], v.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>()).unwrap(),
                Err(_) => println!("FAIL Panic in the debug build (see the message above)"),
            }
        }
        "compare" => { // the optimised build
            let Ok(b) = std::fs::read(&arg[2]) else { println!("no bits of the debug build to compare"); return };
            let a: Vec<u32> = b.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
            let c = dump(g);
            let n = a.iter().zip(&c).filter(|(a, c)| a != c).count();
            let d = a.iter().zip(&c).map(|(a, c)| (f32::from_bits(*a) - f32::from_bits(*c)).abs()).fold(0.0, f32::max);
            println!("{} -O0 against -O3: {n} of {} words differ, by at most {d}", if n == 0 { "ok  " } else { "FAIL SameBits" }, c.len());
        }
        _ => {
            let rep = check(g);
            for (r, m) in &rep.fails { println!("FAIL {r:?} {m}"); }
            if arg[1] == "all" { for m in &rep.info { println!("  {m}"); } } else { for m in rep.info.iter().rev().take(3) { println!("  {m}"); } }
            println!("{name}: {}", if rep.fails.is_empty() { "PASS".into() } else { format!("{} FAILS", rep.fails.len()) });
        }
    }
}
