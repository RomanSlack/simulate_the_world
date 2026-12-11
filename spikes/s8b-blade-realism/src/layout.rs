//! CPU mirror of the discrete parts of epidermis.wgsl: hashing, file and slot
//! lookup, cell kind and cell key. Used to place the zoom target on a stoma and
//! to check that GPU and CPU make the same discrete decisions. Keep in sync.

pub const K_STOMA: u32 = 4;
const NW: i32 = 21;
const VEIN_P: f32 = 270.0;
const VEIN_H: f32 = 135.0;
const S_LONG: i32 = 90;
const S_COST: i32 = 150;
const S_STOM: i32 = 96;
const L_STOMA: f32 = 34.0;
const L_SILICA: f32 = 10.0;
pub const STOMATAL_FILE: i32 = 18;

pub struct Layout {
    pub au: i32,
    pub seed: u32,
}

fn lowbias32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^= x >> 16;
    x
}
fn rnd(h: u32) -> f32 {
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}
fn wall_nom(k: i32) -> f32 {
    const W: [f32; 24] = [
        -153.0, -135.0, -117.0, -102.25, -86.25, -71.0, -55.75, -41.75, -27.75, -12.5, -7.5, -2.5, 2.5, 7.5,
        12.5, 27.75, 41.75, 55.75, 71.0, 86.25, 102.25, 117.0, 135.0, 153.0,
    ];
    W[(k + 1).clamp(0, 23) as usize]
}
fn file_type(k: i32) -> u32 {
    if k == 2 || k == 18 {
        1
    } else if (8..=12).contains(&k) {
        2
    } else {
        0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub ck: u32,
    pub ckey: u32,
    pub cfile: u32,
    pub vc: f32,
    pub w: f32,
    pub fu: f32,
}

impl Layout {
    fn h3(&self, a: u32, b: u32, c: u32) -> u32 {
        lowbias32(a ^ lowbias32(b ^ lowbias32(c ^ lowbias32(self.seed))))
    }
    fn split_u(&self, r: f32, s: i32) -> (i32, f32) {
        let q = self.au.div_euclid(s);
        let x = (self.au - q * s) as f32 + r;
        let fl = (x / s as f32).floor();
        (q + fl as i32, x - fl * s as f32)
    }
    fn wall_at(&self, i: i32, k: i32, r: f32) -> f32 {
        let (mut i, mut k) = (i, k);
        if k >= NW {
            i += 1;
            k -= NW;
        }
        if k < 0 {
            i -= 1;
            k += NW;
        }
        let id = (i * NW + k) as u32;
        let minw = (wall_nom(k) - wall_nom(k - 1)).min(wall_nom(k + 1) - wall_nom(k));
        let jit = (rnd(self.h3(id, 0x57a11, 1)) - 0.5) * 0.3 * minw;
        let lam_i = 9 + (self.h3(id, 0x57a11, 2) % 5) as i32;
        let lam = lam_i as f32;
        let ph = rnd(self.h3(id, 0x57a11, 3)) * std::f32::consts::TAU;
        let (_, sx) = self.split_u(r, lam_i);
        let arg = std::f32::consts::TAU * sx / lam + ph;
        let mut amp = if (8..=13).contains(&k) { 0.02 } else { 0.10 } * minw;
        if [2, 3, 18, 19].contains(&k) {
            amp = 0.05 * minw;
        }
        amp *= 0.7 + 0.5 * rnd(self.h3(id, 0x57a11, 5));
        let ph2 = rnd(self.h3(id, 0x57a11, 6)) * std::f32::consts::TAU;
        let lm_i = 31 + 3 * lam_i;
        let (_, smx) = self.split_u(r, lm_i);
        amp *= 0.2 + 0.8 * (0.5 + 0.5 * (std::f32::consts::TAU * smx / lm_i as f32 + ph2).sin());
        let (snk, snx) = self.split_u(r, 1024);
        let a0 = rnd(self.h3(id, snk as u32, 4));
        let a1 = rnd(self.h3(id, (snk + 1) as u32, 4));
        let f = snx / 1024.0;
        let sf = f * f * (3.0 - 2.0 * f);
        let drift = (a0 + (a1 - a0) * sf - 0.5) * 0.3 * minw;
        i as f32 * VEIN_P + wall_nom(k) + jit + drift + amp * (arg.sin() + 0.3 * (2.0 * arg + ph2).sin())
    }
    fn bnd_l(&self, f: u32, k: i32) -> f32 {
        let h = self.h3(f, k as u32, 0x11);
        if k.rem_euclid(4) != 0 && (h & 0xffff) >= 16384 {
            return -1.0;
        }
        10.0 + 70.0 * rnd(self.h3(f, k as u32, 0x12))
    }
    fn off_c(&self, f: u32, k: i32) -> f32 {
        10.0 + 40.0 * rnd(self.h3(f, k as u32, 0x21))
    }
    fn has_prickle(&self, fc: u32, k: i32) -> bool {
        rnd(self.h3(fc, k as u32, 0x23)) < 0.6
    }
    fn has_st(&self, f: u32, k: i32) -> bool {
        k.rem_euclid(5) == 0 || rnd(self.h3(f, k as u32, 0x31)) < 0.9
    }
    fn off_s(&self, f: u32, k: i32) -> f32 {
        20.0 + 22.0 * rnd(self.h3(f, k as u32, 0x32))
    }

    /// Same as `cell_at` in epidermis.wgsl (discrete parts plus file centre).
    pub fn cell_at(&self, r: f32, v: f32) -> Cell {
        let i = ((v + VEIN_H) / VEIN_P).floor() as i32;
        let loc = v - i as f32 * VEIN_P;
        let mut k = 0;
        for j in 1..NW {
            if wall_nom(j) <= loc {
                k = j;
            }
        }
        let mut lo = self.wall_at(i, k, r);
        let mut hi = self.wall_at(i, k + 1, r);
        if v < lo {
            hi = lo;
            k -= 1;
            lo = self.wall_at(i, k, r);
        } else if v >= hi {
            lo = hi;
            k += 1;
            hi = self.wall_at(i, k + 1, r);
        }
        let mut pi = i;
        if k < 0 {
            k += NW;
            pi -= 1;
        }
        if k >= NW {
            k -= NW;
            pi += 1;
        }
        let f = (pi * NW + k) as u32;
        let mut c = Cell { ck: 0, ckey: 0, cfile: f, vc: 0.5 * (lo + hi), w: hi - lo, fu: 0.0 };
        match file_type(k) {
            0 => {
                let (sk, sx) = self.split_u(r, S_LONG);
                let mut pk = sk;
                for j in 0..=4 {
                    let b = self.bnd_l(f, sk - j);
                    if b >= 0.0 && b - (j * S_LONG) as f32 <= sx {
                        pk = sk - j;
                        break;
                    }
                }
                c.ckey = self.h3(f, pk as u32, 0x13);
                c.ck = if k == 0 || k == 20 { 7 } else { 0 };
            }
            2 => {
                let (sk, sx) = self.split_u(r, S_COST);
                let o = self.off_c(f, sk);
                if sx < o {
                    c.ckey = self.h3(f, sk as u32, 0x22);
                    c.ck = 1;
                } else if sx < o + L_SILICA {
                    c.ckey = self.h3(f, sk as u32, 0x24);
                    c.ck = if k == 10 && self.has_prickle(f, sk) { 6 } else { 2 };
                    c.fu = sx - (o + 0.5 * L_SILICA);
                } else {
                    c.ckey = self.h3(f, (sk + 1) as u32, 0x22);
                    c.ck = 1;
                }
            }
            _ => {
                let (sk, sx) = self.split_u(r, S_STOM);
                let st0 = self.has_st(f, sk);
                let o0 = self.off_s(f, sk);
                if st0 && sx >= o0 && sx < o0 + L_STOMA {
                    c.ck = K_STOMA;
                    c.fu = sx - (o0 + 0.5 * L_STOMA);
                    c.ckey = self.h3(f, sk as u32, 0x33);
                } else {
                    let mut pk = sk;
                    if !(st0 && sx >= o0 + L_STOMA) {
                        for j in 1..=5 {
                            if self.has_st(f, sk - j) {
                                pk = sk - j;
                                break;
                            }
                        }
                    }
                    c.ckey = self.h3(f, pk as u32, 0x34);
                    c.ck = 5;
                }
            }
        }
        c
    }

    /// Centre (absolute u, v in um) of the first stoma at or after u0 in the
    /// stomatal file STOMATAL_FILE of vein period `period`.
    pub fn find_stoma(&self, u0: f64, period: i32) -> (f64, f64) {
        let f = (period * NW + STOMATAL_FILE) as u32;
        let mut k = (u0 / S_STOM as f64).floor() as i32;
        while !self.has_st(f, k) {
            k += 1;
        }
        let uc = k as f64 * S_STOM as f64 + self.off_s(f, k) as f64 + 0.5 * L_STOMA as f64;
        let r = (uc - self.au as f64) as f32;
        let vc = 0.5 * (self.wall_at(period, STOMATAL_FILE, r) + self.wall_at(period, STOMATAL_FILE + 1, r));
        (uc, vc as f64)
    }

    /// Centre of the first prickle at or after u0 over vein `period` (for a closeup).
    pub fn find_prickle(&self, u0: f64, period: i32) -> (f64, f64) {
        let fc = (period * NW + 10) as u32;
        let mut k = (u0 / S_COST as f64).floor() as i32;
        while !self.has_prickle(fc, k) {
            k += 1;
        }
        (k as f64 * S_COST as f64 + self.off_c(fc, k) as f64 + 0.5 * L_SILICA as f64, period as f64 * VEIN_P as f64)
    }
}
