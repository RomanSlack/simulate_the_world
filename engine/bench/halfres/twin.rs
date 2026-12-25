// CPU twin of lighting.local (fs_gather, fs_apply at b873cc37) and half-resolution variants, on dumped buffers.
// usage: half DIR STEM FRAMES THREADS [variants]
use std::f32::consts::PI;
type V = [f32; 3];
fn dot(a: V, b: V) -> f32 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
fn sub(a: V, b: V) -> V { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn add(a: V, b: V) -> V { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
fn mul(a: V, k: f32) -> V { [a[0] * k, a[1] * k, a[2] * k] }
fn cross(a: V, b: V) -> V { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn len(a: V) -> f32 { dot(a, a).sqrt() }
fn norm(a: V) -> V { mul(a, 1.0 / len(a).max(1e-30)) }
fn h2f(h: u16) -> f32 {
    let (s, e, m) = ((h >> 15) as u32, ((h >> 10) & 31) as u32, (h & 1023) as u32);
    let v = if e == 0 { m as f32 * 2f32.powi(-24) } else if e == 31 { 65504.0 } else { (1.0 + m as f32 / 1024.0) * 2f32.powi(e as i32 - 15) };
    if s == 1 { -v } else { v }
}
struct Sc { w: usize, h: usize, z: Vec<f32>, col: Vec<[f32; 4]>, tn: Vec<[f32; 4]>, inv: [f32; 16], sky: V, cam: V, rpp: f32, rad: [f32; 4], th: [f32; 4], steps: u32, near: f32 }
fn f32s(b: &[u8]) -> Vec<f32> { b.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect() }
fn half4(b: &[u8]) -> Vec<[f32; 4]> { b.chunks_exact(8).map(|c| std::array::from_fn(|i| h2f(u16::from_le_bytes([c[2 * i], c[2 * i + 1]])))).collect() }
fn rd(p: String) -> Vec<u8> { std::fs::read(&p).unwrap_or_else(|e| panic!("{p}: {e}")) }
impl Sc {
    fn pos(&self, x: i32, y: i32, z: f32) -> V {
        let nx = (x as f32 + 0.5) / self.w as f32 * 2.0 - 1.0;
        let ny = 1.0 - (y as f32 + 0.5) / self.h as f32 * 2.0;
        let m = &self.inv;
        let r = |i: usize| m[i] * nx + m[4 + i] * ny + m[8 + i] * z + m[12 + i];
        let w = r(3);
        [r(0) / w, r(1) / w, r(2) / w]
    }
    fn at(&self, x: i32, y: i32) -> usize { y as usize * self.w + x as usize }
    fn leaf_normal(&self, x: i32, y: i32, p: V, d: f32) -> V {
        let e: [V; 2] = std::array::from_fn(|a| {
            let (ox, oy) = if a == 0 { (1, 0) } else { (0, 1) };
            let z0 = self.z[self.at((x - ox).max(0), (y - oy).max(0))];
            let z1 = self.z[self.at((x + ox).min(self.w as i32 - 1), (y + oy).min(self.h as i32 - 1))];
            let f = (z1 - d).abs() < (z0 - d).abs();
            let (qx, qy) = if f { (x + ox, y + oy) } else { (x - ox, y - oy) };
            sub(self.pos(qx, qy, (if f { z1 } else { z0 }).max(1e-30)), p)
        });
        let n = cross(e[0], e[1]);
        let l = len(n);
        if l > 0.0 { mul(n, 1.0 / l) } else { [0.0; 3] }
    }
}
fn arc(h: f32, g: f32) -> f32 {
    let s = if h < 0.0 { -1.0 } else { 1.0 };
    let (a, gg) = (h.abs(), s * g);
    s * 0.25 * (gg.cos() - (2.0 * a - gg).cos() + 2.0 * a * gg.sin())
}
fn tile(px: u32, py: u32, k: u32) -> f32 {
    let (x, y) = (px.wrapping_add(k) & 3, py.wrapping_add(k >> 2) & 3);
    let b = ((x ^ y) & 1) * 8 + (y & 1) * 4 + (((x ^ y) >> 1) & 1) * 2 + ((y >> 1) & 1);
    b as f32 / 16.0
}
fn fract(x: f32) -> f32 { x - x.floor() }
fn round_even(x: f32) -> i32 { x.round_ties_even() as i32 }
/// (factor, ambient share, plant). `tx, ty`: tile coordinates (half texel in the half variants).
fn gather(s: &Sc, x: i32, y: i32, tx: u32, ty: u32, frame: u32) -> [f32; 3] {
    let depth = s.z[s.at(x, y)];
    if depth <= 0.0 { return [1.0; 3]; }
    let p = s.pos(x, y, depth);
    let d = len(p);
    let mut r_m = (d * s.rad[0]).clamp(s.rad[1], s.rad[2]);
    let r_px = (r_m / (d * s.rpp)).min(s.rad[3]);
    let fade = ((r_px - 3.0) / 5.0).clamp(0.0, 1.0);
    if fade <= 0.0 { return [1.0; 3]; }
    r_m = r_px * d * s.rpp;
    let v = mul(p, -1.0 / d);
    let up = norm(add(p, s.cam));
    let plant = s.col[s.at(x, y)][3] > 1.5;
    let tn = s.tn[s.at(x, y)];
    let mut n = up;
    if !plant && tn[3] > 0.5 {
        n = norm([tn[0] * 2.0 - 1.0, tn[1] * 2.0 - 1.0, tn[2] * 2.0 - 1.0]);
        if dot(n, v) < 0.0 { n = norm(sub(n, mul(v, dot(n, v) - 0.01))); }
    }
    let leaf = if plant { s.leaf_normal(x, y, p, depth) } else { [0.0; 3] };
    let dx = norm(sub(s.pos(x + 1, y, depth), p));
    let dy = norm(sub(s.pos(x, y + 1, depth), p));
    let f = (frame & 63) as f32;
    let golden = 0.61803399 * f;
    let ang = fract(tile(tx, ty, 0) + golden);
    let jit = fract(tile(tx, ty, 6) + 0.5 / 16.0 + golden * 1.324718);
    let edge = fract(tile(tx, ty, 11) + golden * 1.7548777);
    let (mut vis, mut wsum, mut bounce) = (0.0f32, 0.0f32, [0.0f32; 3]);
    for sl in 0..2 {
        let phi = (sl as f32 + ang) * PI / 2.0;
        let (dy2, dx2) = phi.sin_cos();
        let mut t = add(mul(dx, dx2), mul(dy, dy2));
        t = norm(sub(t, mul(v, dot(t, v))));
        let axis = cross(t, v);
        let pn = sub(n, mul(axis, dot(n, axis)));
        let w = len(pn).max(1e-4);
        let cg = (dot(pn, v) / w).clamp(-1.0, 1.0);
        let g = if dot(pn, t) < 0.0 { -cg.acos() } else { cg.acos() };
        let (lo, hi) = (g - 0.5 * PI, g + 0.5 * PI);
        let a0 = arc(lo, g);
        let inv = 1.0 / (arc(hi, g) - a0).max(1e-4);
        let mut hidden = 0u32;
        let mut from = [0.0f32; 3];
        for k in 0..2 * s.steps {
            let side = if k & 1 == 0 { 1.0 } else { -1.0 };
            let xx = ((k >> 1) as f32 + jit) / s.steps as f32;
            let r = side * (1.0 + (r_px - 1.0) * xx * xx);
            let (qx, qy) = (x + round_even(dx2 * r), y + round_even(dy2 * r));
            if qx < 0 || qy < 0 || qx >= s.w as i32 || qy >= s.h as i32 || (qx == x && qy == y) { continue; }
            let z = s.z[s.at(qx, qy)];
            if z <= 0.0 { continue; }
            let e = sub(s.pos(qx, qy, z), p);
            let l = len(e);
            let c = s.col[s.at(qx, qy)];
            let same = plant && c[3] > 1.5 && dot(leaf, e).abs() < s.th[1] + 0.15 * l;
            if !(l < r_m * (0.75 + 0.5 * edge) && l > 1e-5 && !same) { continue; }
            let th = (if c[3] > 1.5 { s.th[1] } else { s.th[0] }) + s.th[2] * d;
            let b = sub(e, mul(v, th));
            let hf = dot(e, t).atan2(dot(e, v));
            let hb = dot(b, t).atan2(dot(b, v));
            let (h0, h1) = (hf.min(hb).clamp(lo, hi), hf.max(hb).clamp(lo, hi));
            if (hf - hb).abs() < PI && h1 > h0 {
                let c0 = (arc(h0, g) - a0) * inv * 32.0;
                let c1 = (arc(h1, g) - a0) * inv * 32.0;
                let b0 = (c0 + edge).floor().clamp(0.0, 32.0) as u32;
                let b1 = (c1 + edge).floor().clamp(0.0, 32.0) as u32;
                if b1 > b0 {
                    let m = (if b1 - b0 >= 32 { u32::MAX } else { (1u32 << (b1 - b0)) - 1 }) << b0;
                    let fresh = (m & !hidden).count_ones() as f32;
                    hidden |= m;
                    for i in 0..3 { from[i] += c[i].min(8.0 * s.sky[i]) * fresh; }
                }
            }
        }
        vis += w * (1.0 - hidden.count_ones() as f32 / 32.0);
        for i in 0..3 { bounce[i] += from[i] * w / 32.0; }
        wsum += w;
    }
    std::array::from_fn(|i| { let k = vis / wsum + s.th[3] * bounce[i] / wsum / s.sky[i].max(1e-12); 1.0 + (k - 1.0) * fade })
}
fn par<T: Send + Clone + Default>(n: usize, w: usize, thr: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let mut out = vec![T::default(); n];
    let next = std::sync::atomic::AtomicUsize::new(0);
    let rows: Vec<std::sync::Mutex<&mut [T]>> = out.chunks_mut(w).map(std::sync::Mutex::new).collect();
    std::thread::scope(|s| for _ in 0..thr { s.spawn(|| loop {
        let y = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if y >= rows.len() { break }
        for (x, o) in rows[y].lock().unwrap().iter_mut().enumerate() { *o = f(y * w + x); }
    }); });
    drop(rows); out
}
fn wz(a: f32, b: f32) -> f32 { if b > 0.0 { (1.0 - (a / b - 1.0).abs() * 60.0).clamp(0.0, 1.0) } else { 0.0 } }
fn apply_full(s: &Sc, g: &[[f32; 3]], i: usize) -> [f32; 3] {
    let (x, y) = ((i % s.w) as i32, (i / s.w) as i32);
    let d = s.z[i];
    let (mut a, mut ws) = ([0.0f32; 3], 0.0f32);
    for j in 0..16 {
        let q = s.at((x + (j & 3) - 1).clamp(0, s.w as i32 - 1), (y + (j >> 2) - 1).clamp(0, s.h as i32 - 1));
        let w = if s.z[q] > 0.0 { wz(d, s.z[q]) + 1e-4 } else { 0.0 };
        for c in 0..3 { a[c] += g[q][c] * w; }
        ws += w;
    }
    a.map(|v| v / ws.max(1e-6))
}
#[derive(Clone, Copy, PartialEq)]
struct Var { rot: bool, plant: bool, slope: bool, taps: i32, fill: bool }
/// Half texel (hx, hy) stands for the pixel this returns.
fn pick(s: &Sc, hx: i32, hy: i32, frame: u32, rot: bool) -> (i32, i32) {
    let o = if rot { [(0, 0), (1, 1), (1, 0), (0, 1)][(frame & 3) as usize] } else { (0, 0) };
    ((2 * hx + o.0).min(s.w as i32 - 1), (2 * hy + o.1).min(s.h as i32 - 1))
}
/// Upsample: weights from depth (against the plane through the pixel when `slope`) and plant flag. Returns value and weight sum.
fn apply_half(s: &Sc, g: &[[f32; 3]], frame: u32, v: Var, i: usize) -> ([f32; 3], f32) {
    let (hw, hh) = ((s.w as i32 + 1) / 2, (s.h as i32 + 1) / 2);
    let (x, y) = ((i % s.w) as i32, (i / s.w) as i32);
    let d = s.z[i];
    let me = s.col[i][3] > 1.5;
    // slope of 1 / view depth is linear in screen space on a plane: z itself (reversed) is.
    let (mut gx, mut gy) = (0.0, 0.0);
    if v.slope {
        let q = |x: i32, y: i32| s.z[s.at(x.clamp(0, s.w as i32 - 1), y.clamp(0, s.h as i32 - 1))];
        let (a, b) = (q(x + 1, y) - d, d - q(x - 1, y));
        gx = if a.abs() < b.abs() { a } else { b };
        let (a, b) = (q(x, y + 1) - d, d - q(x, y - 1));
        gy = if a.abs() < b.abs() { a } else { b };
        let lim = d * 0.02; gx = gx.clamp(-lim, lim); gy = gy.clamp(-lim, lim);
    }
    let (mut a, mut ws, mut wd) = ([0.0f32; 3], 0.0f32, 0.0f32);
    let n = v.taps;
    let (bx, by) = if n % 2 == 0 { ((x + (x & 1)) / 2 - n / 2, (y + (y & 1)) / 2 - n / 2) } else { (x / 2 - n / 2, y / 2 - n / 2) };
    for j in 0..n * n {
        let (hx, hy) = ((bx + j % n).clamp(0, hw - 1), (by + j / n).clamp(0, hh - 1));
        let (qx, qy) = pick(s, hx, hy, frame, v.rot);
        let q = s.at(qx, qy);
        if s.z[q] <= 0.0 { continue; }
        let want = if v.slope { (d + gx * (qx - x) as f32 + gy * (qy - y) as f32).max(d * 0.5) } else { d };
        let mut w = wz(want, s.z[q]);
        if v.plant && (s.col[q][3] > 1.5) != me { w = 0.0; }
        wd += w;
        w += 1e-4;
        for c in 0..3 { a[c] += g[(hy * hw + hx) as usize][c] * w; }
        ws += w;
    }
    (a.map(|k| k / ws.max(1e-6)), wd)
}
fn lin(b: u8) -> f32 { let v = b as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }
fn enc(v: f32) -> f32 { 255.0 * if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 } }
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (dir, stem, frames, thr) = (&a[1], &a[2], a[3].parse::<u32>().unwrap(), a[4].parse::<usize>().unwrap());
    let u = rd(format!("{dir}/{stem}.local.bin"));
    let f = f32s(&u);
    let ui: Vec<u32> = u.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    let (w, h) = (ui[32] as usize, ui[33] as usize);
    let tn = rd(format!("{dir}/{stem}.tnormal.rgb10a2")).chunks_exact(4).map(|c| { let v = u32::from_le_bytes([c[0], c[1], c[2], c[3]]); [(v & 1023) as f32 / 1023.0, (v >> 10 & 1023) as f32 / 1023.0, (v >> 20 & 1023) as f32 / 1023.0, (v >> 30) as f32 / 3.0] }).collect();
    let mut s = Sc { w, h, z: f32s(&rd(format!("{dir}/{stem}.depth.f32"))), col: half4(&rd(format!("{dir}/{stem}.pre.f16x4"))), tn, inv: f[0..16].try_into().unwrap(), sky: [f[16], f[17], f[18]], cam: [f[20], f[21], f[22]], rpp: f[23], rad: f[24..28].try_into().unwrap(), th: f[28..32].try_into().unwrap(), steps: ui[35], near: 0.0 };
    let c = w * (h / 2) + w / 2; if s.z[c] > 0.0 { s.near = s.z[c] * len(s.pos((w / 2) as i32, (h / 2) as i32, s.z[c])); }
    println!("{dir} {w}x{h} sky {:?} rad {:?} th {:?} steps {} near {:.3} pre-share {:?}", s.sky, s.rad, s.th, s.steps, s.near, &s.col[c]);
    let ppm = rd(format!("{dir}/{stem}.ppm"));
    let px = &ppm[ppm.len() - w * h * 3..];
    let n = w * h;
    let cw: Vec<usize> = std::env::var("CROP").map_or(vec![0, 0, w, h], |v| v.split(',').map(|x| x.parse().unwrap()).collect());
    let inside = |x: usize, y: usize, m: usize| x + m >= cw[0] && y + m >= cw[1] && x < cw[0] + cw[2] + m && y < cw[1] + cw[3] + m;
    // classes: 0 ground, 1 plant, 2 depth edge, 3 next to the sky; -1 not touched by the pass
    let cls: Vec<i8> = par(n, w, thr, |i| {
        let d = s.z[i];
        if d <= 0.0 || !inside(i % w, i / w, 0) { return -1; }
        let (x, y) = ((i % w) as i32, (i / w) as i32);
        let (mut sky, mut edge) = (false, false);
        for j in 0..9 { let q = s.z[s.at((x + j % 3 - 1).clamp(0, w as i32 - 1), (y + j / 3 - 1).clamp(0, h as i32 - 1))]; sky |= q <= 0.0; edge |= q > 0.0 && (d / q - 1.0).abs() > 0.05; }
        if sky { 3 } else if edge { 2 } else if s.col[i][3] > 1.5 { 1 } else { 0 }
    });
    let share = |i: usize| { let o = s.col[i][3]; (if o > 1.5 { o - 2.0 } else { o }).clamp(0.0, 1.0) };
    let t0 = std::time::Instant::now();
    // truth: 64 frames of the full gather, unfiltered, on one pixel in 8 (a scattered mask)
    let mask = |i: usize| (i.wrapping_mul(2654435761) >> 13) & 7 == 0;
    let truth = par(n, w, thr, |i| { if cls[i] < 0 || !mask(i) { return [f32::NAN; 3]; }
        let (x, y) = ((i % w) as i32, (i / w) as i32); let mut a = [0.0f32; 3];
        for f in 0..64 { let g = gather(&s, x, y, x as u32, y as u32, f); for c in 0..3 { a[c] += g[c] / 64.0; } } a });
    println!("truth {:.1} s", t0.elapsed().as_secs_f32());
    let vars: Vec<(&str, Option<Var>, u32)> = vec![
        ("full (today)", None, 0), ("full, other frames", None, 32),
        ("half fixed 4x4 z", Some(Var { rot: false, plant: false, slope: false, taps: 4, fill: false }), 0),
        ("half rot 4x4 z", Some(Var { rot: true, plant: false, slope: false, taps: 4, fill: false }), 0),
        ("half rot 4x4 z+plant", Some(Var { rot: true, plant: true, slope: false, taps: 4, fill: false }), 0),
        ("half rot 4x4 plane+plant", Some(Var { rot: true, plant: true, slope: true, taps: 4, fill: false }), 0),
        ("half rot 3x3 z+plant", Some(Var { rot: true, plant: true, slope: false, taps: 3, fill: false }), 0),
        ("half rot 2x2 z+plant", Some(Var { rot: true, plant: true, slope: false, taps: 2, fill: false }), 0),
        ("half rot 3x3 z+plant+fill", Some(Var { rot: true, plant: true, slope: false, taps: 3, fill: true }), 0),
    ];
    let (hw, hh) = (w.div_ceil(2), h.div_ceil(2));
    let mut res: Vec<Vec<[f32; 6]>> = vec![]; // mean rgb, mean luma sq, holes
    let gf: Vec<Vec<[f32; 3]>> = (0..2 * frames).map(|k| { let f = if k < frames { k } else { 32 + k - frames }; par(n, w, thr, |i| if inside(i % w, i / w, 12) { gather(&s, (i % w) as i32, (i / w) as i32, (i % w) as u32, (i / w) as u32, f) } else { [1.0; 3] }) }).collect();
    println!("full gathers {:.1} s", t0.elapsed().as_secs_f32());
    for (_, v, f0) in &vars {
        let mut acc = vec![[0.0f32; 6]; n];
        for k in 0..frames {
            let f = f0 + k;
            let one: Vec<([f32; 3], f32)> = match v {
                None => { let g = &gf[(if *f0 == 0 { k } else { frames + k }) as usize]; par(n, w, thr, |i| if cls[i] < 0 { ([1.0; 3], 1.0) } else { (apply_full(&s, g, i), 1.0) }) }
                Some(v) => {
                    let g = par(hw * hh, hw, thr, |i| { let (hx, hy) = (i % hw, i / hw); let (x, y) = pick(&s, hx as i32, hy as i32, f, v.rot); if !inside(x as usize, y as usize, 12) { return [1.0; 3]; } gather(&s, x, y, hx as u32, hy as u32, f) });
                    par(n, w, thr, |i| { if cls[i] < 0 { return ([1.0; 3], 1.0); } let mut r = apply_half(&s, &g, f, *v, i); if v.fill && r.1 < 0.05 { r.0 = gf[k as usize][i]; } r })
                }
            };
            for (a, (o, wd)) in acc.iter_mut().zip(&one) { for c in 0..3 { a[c] += o[c] / frames as f32; } a[3] += o[1] * o[1] / frames as f32; a[4] += (*wd < 0.05) as u32 as f32 / frames as f32; }
        }
        res.push(acc);
    }
    println!("variants {:.1} s", t0.elapsed().as_secs_f32());
    // display levels: the picture's own pixel times the ratio of the factors
    let fac = |i: usize, k: &[f32], c: usize| 1.0 - share(i) + share(i) * k[c];
    let lev = |i: usize, k: &[f32], r: &[f32]| (0..3).map(|c| { let l = lin(px[3 * i + c]); (enc((l * fac(i, k, c) / fac(i, &res[0][i], c).max(0.02)).min(1.0)) - enc((l * fac(i, r, c) / fac(i, &res[0][i], c).max(0.02)).min(1.0))) }).fold(0.0f32, |a, b| if b.abs() > a.abs() { b } else { a });
    for cl in 0..4i8 {
        let cnt = cls.iter().filter(|&&c| c == cl).count();
        println!("-- {} : {:.1}% of the pixels", ["ground", "plant inside", "depth edge", "beside sky"][cl as usize], 100.0 * cnt as f32 / n as f32);
        if cnt == 0 { continue; }
        for (vi, (name, _, _)) in vars.iter().enumerate() {
            let mut out = String::new();
            for against_truth in [true, false] {
                let mut e: Vec<f32> = (0..n).filter(|&i| cls[i] == cl && (!against_truth || mask(i))).map(|i| if against_truth { lev(i, &res[vi][i], &truth[i]) } else { lev(i, &res[vi][i], &res[0][i]) }).collect();
                let m = e.len().max(1) as f32;
                let (bias, mean, vis) = (e.iter().sum::<f32>() / m, e.iter().map(|v| v.abs()).sum::<f32>() / m, e.iter().filter(|v| v.abs() > 3.0).count() as f32 / m * 100.0);
                e.iter_mut().for_each(|v| *v = v.abs()); e.sort_by(f32::total_cmp);
                let q = |p: f32| e.get((e.len() as f32 * p) as usize).copied().unwrap_or(0.0);
                out += &format!(" | {} bias {:+.2} mean {:.2} p99 {:.1} p99.9 {:.1} >3: {:.2}%", if against_truth { "truth" } else { "today" }, bias, mean, q(0.99), q(0.999), vis);
            }
            let (mut noise, mut hole, mut m) = (0.0f64, 0.0f64, 0.0f64);
            for i in 0..n { if cls[i] == cl { let r = &res[vi][i]; noise += (r[3] - r[1] * r[1]).max(0.0) as f64; hole += r[4] as f64; m += 1.0; } }
            println!("{name:26}{out} | frame noise {:.3} holes {:.2}%", (noise / m).sqrt(), 100.0 * hole / m);
        }
    }
}
