//! Brute-force reference for `tests/veg_aggregate.rs`: random spheroid crowns on a slope, every
//! view, sun and sky ray tested against every crown near it. No closed forms.
#![allow(dead_code, clippy::too_many_arguments, clippy::many_single_char_names)]
pub type V = [f64; 3];
pub fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: V, k: f64) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn norm(a: V) -> V {
    let l = dot(a, a).sqrt();
    mul(a, 1.0 / l)
}
pub struct Rng(pub u64);
impl Rng {
    pub fn f(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let x = self.0;
        let x = ((x >> 18) ^ x) >> 27;
        (x as u32) as f64 / 4294967296.0
    }
}
/// kind: 0 lit ground, 1 shaded ground, 2 lit crown, 3 shaded crown.
pub struct Img {
    pub w: usize,
    pub h: usize,
    pub px: f64,
    pub kind: Vec<u8>,
    pub cosl: Vec<f32>,
    pub sky: Vec<f32>,
}
struct Bins {
    ax: V,
    lo: f64,
    cell: f64,
    list: Vec<Vec<u32>>,
}
fn bins(c: &[(V, f64)], d: V, ext: f64) -> Bins {
    // axis in plane perpendicular to d
    let mut ax = [d[1], -d[0], 0.0];
    let l = (ax[0] * ax[0] + ax[1] * ax[1]).sqrt();
    ax = if l < 1e-6 { [1.0, 0.0, 0.0] } else { mul(ax, 1.0 / l) };
    let cell = ext * 0.5;
    let mut lo = 1e30;
    let mut hi = -1e30;
    for (p, _) in c {
        let x = dot(*p, ax);
        lo = x.min(lo);
        hi = x.max(hi);
    }
    lo -= ext;
    hi += ext;
    let n = ((hi - lo) / cell) as usize + 2;
    let mut list = vec![vec![]; n];
    for (i, (p, s)) in c.iter().enumerate() {
        let x = dot(*p, ax);
        let e = ext * s;
        let a = ((x - e - lo) / cell).max(0.0) as usize;
        let b = (((x + e - lo) / cell) as usize).min(n - 1);
        for bin in &mut list[a..=b] {
            bin.push(i as u32);
        }
    }
    Bins { ax, lo, cell, list }
}
/// r,b,hc crown; c map-view cover; v,l,n,up unit; image w x h pixels of size px (m) perpendicular to v.
pub fn trace(r: f64, b: f64, hc: f64, c: f64, v: V, l: V, n: V, up: V, w: usize, h: usize, px: f64, seed: u64, vary: f64) -> Img {
    // plane frame: z=n, y along v's in-plane direction
    let mut ey = sub(v, mul(n, dot(v, n)));
    if dot(ey, ey) < 1e-8 {
        ey = sub(l, mul(n, dot(l, n)));
    }
    if dot(ey, ey) < 1e-8 {
        ey = sub([1.0, 0.0, 0.0], mul(n, n[0]));
    }
    let ey = norm(ey);
    let ex = cross(ey, n);
    let to = |a: V| -> V { [dot(a, ex), dot(a, ey), dot(a, n)] };
    let (v, l, up) = (to(v), to(l), to(up));
    let cv = v[2];
    let top = hc + b;
    let wid = w as f64 * px;
    let len = h as f64 * px / cv;
    // crowns that can matter: ground positions within reach
    let tv = (1.0 / cv / cv - 1.0).max(0.0).sqrt();
    let cl = l[2].max(0.03);
    let tl = (1.0 / cl / cl - 1.0).max(0.0).sqrt();
    let reach = (top) * (tv + tl) * 1.05 + 4.0 * b.max(r) + top;
    let reachx = top * tl + 4.0 * r + top;
    let (x0, x1, y0, y1) = (-reachx, wid + reachx, -reach, len + reach);
    let e2 = if vary > 0.0 { 1.0 + vary * vary / 3.0 } else { 1.0 };
    let lam = -(1.0 - c).ln() / (std::f64::consts::PI * r * r * e2) * up[2]; // per plane area: horizontal density x cos slope
    let mut rng = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1);
    for _ in 0..8 {
        rng.f();
    }
    let mean = lam * (x1 - x0) * (y1 - y0);
    let nn = mean.round() as usize;
    let cr: Vec<(V, f64)> = (0..nn)
        .map(|_| {
            let s = 1.0 + vary * (2.0 * rng.f() - 1.0);
            (add([x0 + (x1 - x0) * rng.f(), y0 + (y1 - y0) * rng.f(), 0.0], mul(up, hc * s)), s)
        })
        .collect();
    let ext = r.max(b);
    let bv = bins(&cr, v, ext);
    let bl = bins(&cr, l, ext);
    let nd = 48usize;
    let dirs: Vec<V> = (0..nd)
        .map(|k| {
            let z = (k as f64 + 0.5) / nd as f64;
            let a = k as f64 * 2.399963;
            let q = (1.0 - z * z).sqrt();
            [q * a.cos(), q * a.sin(), z]
        })
        .filter(|d| d[2] > 0.04)
        .collect();
    let nd = dirs.len();
    let bs: Vec<Bins> = dirs.iter().map(|d| bins(&cr, *d, ext)).collect();
    let sr = r / b;
    let sc = |a: V| add(a, mul(up, dot(a, up) * (sr - 1.0)));
    let vs = sc(v);
    let ls = sc(l);
    let (va, la) = (dot(vs, vs), dot(ls, ls));
    let hit = |bi: &Bins, o: V, ds: V, a: f64, far: bool, skip: u32| -> Option<(f64, u32)> {
        let k = ((dot(o, bi.ax) - bi.lo) / bi.cell) as usize;
        if k >= bi.list.len() {
            return None;
        }
        let mut best: Option<(f64, u32)> = None;
        for &i in &bi.list[k] {
            if i == skip {
                continue;
            }
            let (p, s) = cr[i as usize];
            let q = sc(sub(o, p));
            let bb = dot(q, ds);
            let cc = dot(q, q) - r * r * s * s;
            let disc = bb * bb - a * cc;
            if disc <= 0.0 {
                continue;
            }
            let t = (-bb + disc.sqrt()) / a;
            if t <= 1e-6 {
                continue;
            }
            if far {
                if best.is_none_or(|x| t > x.0) {
                    best = Some((t, i));
                }
            } else {
                return Some((t, i));
            }
        }
        best
    };
    let dsc: Vec<(V, f64)> = dirs
        .iter()
        .map(|d| {
            let x = sc(*d);
            (x, dot(x, x))
        })
        .collect();
    let mut skyv = vec![0f32; w * h];
    let mut kind = vec![0u8; w * h];
    let mut cosl = vec![0f32; w * h];
    for j in 0..h {
        for i in 0..w {
            let o = [(i as f64 + rng.f()) * px, (j as f64 + rng.f()) * px / cv, 0.0];
            match hit(&bv, o, vs, va, true, u32::MAX) {
                Some((t, id)) => {
                    let p = add(o, mul(v, t));
                    let (c0, s) = cr[id as usize];
                    let q = sc(sub(p, c0));
                    let nn = norm(sc(mul(q, 1.0 / (r * s))));
                    let ndl = dot(nn, l);
                    cosl[j * w + i] = ndl as f32;
                    let dk = (rng.f() * nd as f64) as usize;
                    let ck = dot(nn, dirs[dk]);
                    if ck > 0.0 && hit(&bs[dk], p, dsc[dk].0, dsc[dk].1, false, id).is_none() {
                        skyv[j * w + i] = (2.0 * ck) as f32;
                    }
                    kind[j * w + i] = if ndl <= 0.0 || hit(&bl, p, ls, la, false, id).is_some() { 3 } else { 2 };
                }
                None => {
                    let dk = (rng.f() * nd as f64) as usize;
                    if hit(&bs[dk], o, dsc[dk].0, dsc[dk].1, false, u32::MAX).is_none() {
                        skyv[j * w + i] = (2.0 * dirs[dk][2]) as f32;
                    }
                    cosl[j * w + i] = l[2] as f32;
                    kind[j * w + i] = if l[2] <= 0.0 || hit(&bl, o, ls, la, false, u32::MAX).is_some() { 1 } else { 0 };
                }
            }
        }
    }
    Img { w, h, px, kind, cosl, sky: skyv }
}
pub struct Stat {
    pub gv: f64,
    pub kg: f64,
    pub crown_lit: f64,
    pub kc_dir: f64,
    pub kc_tr: f64,
    pub dg: f64,
    pub kc_sky: f64,
}
pub fn stat(im: &Img) -> Stat {
    let n = (im.w * im.h) as f64;
    let mut s = Stat { gv: 0.0, kg: 0.0, crown_lit: 0.0, kc_dir: 0.0, kc_tr: 0.0, dg: 0.0, kc_sky: 0.0 };
    for (k, c) in im.kind.iter().zip(&im.cosl) {
        match k {
            0 => {
                s.gv += 1.0;
                s.kg += 1.0
            }
            1 => s.gv += 1.0,
            2 => {
                s.crown_lit += 1.0;
                s.kc_dir += *c as f64
            }
            _ => {
                if *c < 0.0 {
                    s.kc_tr -= *c as f64
                }
            }
        }
    }
    for (k, y) in im.kind.iter().zip(&im.sky) {
        if *k < 2 { s.dg += *y as f64 } else { s.kc_sky += *y as f64 }
    }
    s.dg /= s.gv.max(1.0);
    s.kc_sky /= n;
    s.gv /= n;
    s.kg /= n;
    s.crown_lit /= n;
    s.kc_dir /= n;
    s.kc_tr /= n;
    s
}
