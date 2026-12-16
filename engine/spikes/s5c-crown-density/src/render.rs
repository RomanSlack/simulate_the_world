//! Orthographic side-view rasterizer for evaluation: point-sampled coverage (so thin
//! needles and twigs cover pixels in proportion to their width on average, like a camera
//! pixel integrating them after downsampling) plus a simple depth-tested colour image.
//! Ephemeral output: never part of the replayed state.

use crate::arch::foliated;
use crate::{Species, Tree, hash4, mix64, sincos_bam};

pub struct Canvas {
    pub w: usize,
    pub h: usize,
    /// Metres per pixel.
    pub px_m: f64,
    /// World coordinate of the left edge (horizontal axis) and bottom edge (z), metres.
    pub x0: f64,
    pub z0: f64,
    pub depth: Vec<f32>,
    pub col: Vec<[u8; 3]>,
    pub hit: Vec<u8>,
}

const SKY: [u8; 3] = [214, 226, 238];

impl Canvas {
    pub fn new(w: usize, h: usize, px_m: f64, x0: f64, z0: f64) -> Canvas {
        Canvas { w, h, px_m, x0, z0, depth: vec![f32::INFINITY; w * h], col: vec![SKY; w * h], hit: vec![0; w * h] }
    }

    /// Capsule from a to b (horizontal, z, depth) with radius r, metres.
    pub fn capsule(&mut self, a: [f64; 3], b: [f64; 3], r: f64, c: [u8; 3]) {
        let to_px = |p: [f64; 3]| [(p[0] - self.x0) / self.px_m, (p[1] - self.z0) / self.px_m];
        let (pa, pb) = (to_px(a), to_px(b));
        let rp = r / self.px_m;
        let minx = (pa[0].min(pb[0]) - rp).floor().max(0.0) as i64;
        let maxx = (pa[0].max(pb[0]) + rp).ceil().min(self.w as f64 - 1.0) as i64;
        let miny = (pa[1].min(pb[1]) - rp).floor().max(0.0) as i64;
        let maxy = (pa[1].max(pb[1]) + rp).ceil().min(self.h as f64 - 1.0) as i64;
        if minx > maxx || miny > maxy {
            return;
        }
        let d = [pb[0] - pa[0], pb[1] - pa[1]];
        let dd = d[0] * d[0] + d[1] * d[1];
        let r2 = rp * rp;
        for y in miny..=maxy {
            let py = y as f64 + 0.5;
            for x in minx..=maxx {
                let px = x as f64 + 0.5;
                let t = if dd > 0.0 { (((px - pa[0]) * d[0] + (py - pa[1]) * d[1]) / dd).clamp(0.0, 1.0) } else { 0.0 };
                let qx = pa[0] + t * d[0] - px;
                let qy = pa[1] + t * d[1] - py;
                if qx * qx + qy * qy <= r2 {
                    let z = (a[2] + t * (b[2] - a[2])) as f32;
                    // image row 0 is the top
                    let i = (self.h - 1 - y as usize) * self.w + x as usize;
                    self.hit[i] = 1;
                    if z < self.depth[i] {
                        self.depth[i] = z;
                        self.col[i] = c;
                    }
                }
            }
        }
    }

    pub fn write_pgm(&self, path: &std::path::Path) {
        let mut v = format!("P5\n{} {}\n255\n", self.w, self.h).into_bytes();
        v.extend(self.hit.iter().map(|&h| h * 255));
        std::fs::write(path, v).unwrap();
    }
    pub fn write_ppm(&self, path: &std::path::Path) {
        let mut v = format!("P6\n{} {}\n255\n", self.w, self.h).into_bytes();
        for c in &self.col {
            v.extend_from_slice(c);
        }
        std::fs::write(path, v).unwrap();
    }
}

fn lerp_col(a: [f64; 3], b: [f64; 3], t: f64) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [(a[0] + (b[0] - a[0]) * t) as u8, (a[1] + (b[1] - a[1]) * t) as u8, (a[2] + (b[2] - a[2]) * t) as u8]
}

/// Project a world point (metres, tree base at origin) for view `v`:
/// v = 0 looks along +y (horizontal = x), v = 1 looks along +x (horizontal = -y).
fn proj(p: [f64; 3], v: u8) -> [f64; 3] {
    if v == 0 { [p[0], p[2], p[1]] } else { [-p[1], p[2], p[0]] }
}

/// Render one tree. `height_m` sets the scale: the image is `size` pixels tall and covers
/// 1.08 x height, with the base 2% above the bottom edge.
pub fn render_tree(t: &Tree, year: u16, sp: &Species, view: u8, size: usize, height_m: f64) -> Canvas {
    let px_m = height_m * 1.08 / size as f64;
    let mut cv = Canvas::new(size, size, px_m, -(size as f64) * px_m / 2.0, -0.02 * height_m);
    let base = t.nodes[0].pos;
    let w = |p: [i32; 3]| [(p[0] - base[0]) as f64 / 1e6, (p[1] - base[1]) as f64 / 1e6, (p[2] - base[2]) as f64 / 1e6];
    let bark_young = [96.0, 92.0, 86.0];
    let bark_old = [118.0, 116.0, 112.0];
    let dead_col = [158.0, 152.0, 144.0]; // weathered silver-grey dead wood
    for nd in &t.nodes[1..] {
        let a = w(t.nodes[nd.parent as usize].pos);
        let b = w(nd.pos);
        let age = year.saturating_sub(nd.born) as f64;
        let c = if nd.dead { lerp_col(dead_col, dead_col, 0.0) } else { lerp_col(bark_young, bark_old, age / 40.0) };
        cv.capsule(proj(a, view), proj(b, view), nd.radius as f64, c);
    }
    let hmax = height_m.max(0.01);
    for (i, nd) in t.nodes.iter().enumerate().skip(1) {
        if !foliated(nd, year, sp) {
            continue;
        }
        let a = w(t.nodes[nd.parent as usize].pos);
        let b = w(nd.pos);
        let age = year.saturating_sub(nd.born) as f64;
        let rel = (b[2] / hmax).clamp(0.0, 1.0);
        let shade = 1.0 - 0.45 * (age / sp.needle_years as f64);
        let g0 = [46.0 * shade, 74.0 * shade, 52.0 * shade];
        let g1 = [62.0 * shade, 96.0 * shade, 70.0 * shade];
        let col = lerp_col(g0, g1, rel);
        if sp.cfg.needles {
            needles(&mut cv, t, i as u32, a, b, rel, col, sp, view);
        } else {
            let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            let wdt = if sp.cfg.star {
                // S5c: silhouette width = STAR x total needle area per metre of shoot
                // (needle model x total/projected). Sun shoots (upper crown or steep) are
                // clumped tighter (lower STAR) than shade shoots, as in the needle renderer.
                let sun = rel > 0.6 || d[2] / len.max(1e-9) > 0.7;
                let star = if sun { sp.star_sun } else { sp.star_shade };
                star * sp.needles_per_m * sp.needle_len_m * sp.needle_w_m * sp.total_over_proj
            } else {
                // S5 diagnostic convention: a band about as wide as a fir spray.
                (0.5 * len).clamp(0.015, 0.05)
            };
            cv.capsule(proj(a, view), proj(b, view), wdt / 2.0, col);
        }
    }
    cv
}

/// Needles along one foliated segment, generated at render time from the shoot (never
/// stored). Spiral phyllotaxis at the golden angle; sun shoots (upper crown) carry needles
/// curved upward all round the shoot, shade shoots twist them into two flat ranks.
#[allow(clippy::too_many_arguments)]
fn needles(cv: &mut Canvas, t: &Tree, node: u32, a: [f64; 3], b: [f64; 3], rel: f64, col: [u8; 3], sp: &Species, view: u8) {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if len < 1e-4 {
        return;
    }
    let f = [d[0] / len, d[1] / len, d[2] / len];
    // perpendicular basis: h horizontal, u = f x h
    let mut h = [-f[1], f[0], 0.0];
    let hl = (h[0] * h[0] + h[1] * h[1]).sqrt();
    if hl < 1e-6 {
        h = [1.0, 0.0, 0.0];
    } else {
        h = [h[0] / hl, h[1] / hl, 0.0];
    }
    let u = [f[1] * h[2] - f[2] * h[1], f[2] * h[0] - f[0] * h[2], f[0] * h[1] - f[1] * h[0]];
    let u = if u[2] < 0.0 { [-u[0], -u[1], -u[2]] } else { u };
    let count = (len * sp.needles_per_m).round() as u64;
    let key = mix64(t.key ^ node as u64);
    let sun = rel > 0.6 || f[2] > 0.7;
    let nl = sp.needle_len_m * if sun { 0.85 } else { 1.0 };
    let r = sp.needle_w_m / 2.0;
    for k in 0..count {
        let hsh = hash4(key, k, 0x6e, 0);
        let s = (k as f64 + 0.5) / count as f64;
        let p = [a[0] + d[0] * s, a[1] + d[1] * s, a[2] + d[2] * s];
        // golden-angle spiral (2^32 * 0.381966)
        let phi = (k as u32).wrapping_mul(1_640_531_527).wrapping_add(hsh as u32 >> 8);
        let (sf, cf) = sincos_bam(phi);
        let mut rad = [h[0] * cf + u[0] * sf, h[1] * cf + u[1] * sf, h[2] * cf + u[2] * sf];
        if sun {
            // curve upward: bias toward +z
            rad = [rad[0] * 0.6, rad[1] * 0.6, rad[2] * 0.6 + 0.55];
        } else {
            // two ranks in the shoot's horizontal plane, slightly raised
            let side = if cf >= 0.0 { 1.0 } else { -1.0 };
            rad = [h[0] * side + u[0] * 0.25, h[1] * side + u[1] * 0.25, h[2] * side + u[2] * 0.25];
        }
        let fwd = 0.45 + 0.2 * ((hsh >> 40) & 0xff) as f64 / 255.0;
        let dir = [rad[0] + f[0] * fwd, rad[1] + f[1] * fwd, rad[2] + f[2] * fwd];
        let dl = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt();
        let lk = nl * (0.8 + 0.4 * ((hsh >> 16) & 0xff) as f64 / 255.0);
        let e = [p[0] + dir[0] / dl * lk, p[1] + dir[1] / dl * lk, p[2] + dir[2] / dl * lk];
        cv.capsule(proj(p, view), proj(e, view), r, col);
    }
}
