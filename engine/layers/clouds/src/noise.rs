//! Cloud noise: one tiling volume generated on the CPU, octave transforms, and the coverage
//! CDF tables (spec Decision 2; S9 verdict 4).
//!
//! * **Volume:** 128^3 texels x 4 channels (u8). Channel c is periodic gradient noise with 16
//!   cells per period (8 texels per cell), built from `procgen-core`'s hash (`grad3_index` of
//!   `octave_seed3`, the 12 `GRAD12` directions) with f64 basic operations only, then quantized:
//!   texels are bit-identical on every machine. Decoded as `(q - mean_c) / Q_SCALE`, where
//!   `mean_c` is the channel's own texel mean, so every channel is exactly zero-mean over the
//!   tile (a trilinear interpolant of a periodic lattice has the lattice mean).
//! * **Octaves** sample a channel at their own scale, rotation and offset (from integer hashes),
//!   so no two octaves share a lattice orientation and repetition is quasi-periodic.
//!   Coverage octaves (wavelengths 8, 4, 2, 1 km: none larger than the 28 km snapshot cell, the
//!   S9 fix) are sampled on the column (2D on the sphere); erosion octaves (800, 400, 200 m)
//!   are 3D.
//! * **Coverage CDF tables** make the coverage threshold exact at every level of detail:
//!   see [`CloudNoise::coverage`].

use stw_procgen_core::noise3::{GRAD12, NORM3, grad3_index, octave_seed3};
use stw_procgen_core::{LayerSeed, pcg4d};

pub const VOL_N: usize = 128;
pub const VOL_CELLS: u32 = 16;
pub const N_CHANNELS: usize = 4;
pub const Q_SCALE: f64 = 106.0;
/// Coverage octave wavelengths (m) and amplitudes, coarse to fine.
pub const COVER_LAMBDA_M: [f64; 4] = [8000.0, 4000.0, 2000.0, 1000.0];
pub const COVER_AMP: [f64; 4] = [1.0, 0.6, 0.36, 0.216];
/// Erosion octave wavelengths (m) and amplitudes (density factor 1 + sum a n, always > 0:
/// sum a x max|n| = 0.8 x 1.203 < 1).
pub const EROSION_LAMBDA_M: [f64; 3] = [800.0, 400.0, 200.0];
pub const EROSION_AMP: [f64; 3] = [0.4, 0.25, 0.15];
/// clouds-0012 cumulus billows: wavelengths (m) and amplitude per metre of wavelength.
pub const CU_BILLOW_LAMBDA_M: [f64; 8] = [1600.0, 800.0, 400.0, 200.0, 100.0, 50.0, 25.0, 12.5];
pub const CU_BILLOW_AMP: f64 = 0.2;
/// Billow amplitude of octave lambda: CU_BILLOW_AMP lambda (1600 m / lambda)^0.3, so small
/// octaves are relatively stronger than self-similar (cauliflower detail down to ~10 m;
/// clouds-0012 step 2).
pub fn cu_billow_amp_m(lambda_m: f64) -> f64 {
    CU_BILLOW_AMP * lambda_m * (1600.0 / lambda_m).powf(0.3)
}
/// clouds-0098 (ADR 0098) cumulus puffs: a cellular volume, bulges `1 - d^2 / R^2` around one jittered
/// feature point per cell (round lobes meeting in sharp creases). Channels hold 8, 16 and 32
/// cells per period, so one fetch returns three octaves a factor two apart.
pub const PUFF_CELLS: [u32; 3] = [8, 16, 32];
/// Largest wavelength (m) of each of the three puff fetches: 1600, 800, 400, then 200, 100, 50, then 25, 12.5 (6.25 unused).
pub const PUFF_LAMBDA_M: [f64; 3] = [1600.0, 200.0, 25.0];
/// Displacement (m) of each puff octave: 0.2 to 0.5 of its wavelength, more for the small ones.
pub const PUFF_AMP_M: [[f64; 3]; 3] = [[420.0, 330.0, 170.0], [80.0, 42.0, 22.0], [12.0, 6.5, 0.0]];
/// Bound on the outward puff displacement (m).
pub const PUFF_MAX_M: f64 = 460.0;
/// Cumulus coverage: the 2 and 1 km octaves may add cloud only near the 8 + 4 km field's own clouds.
/// Their outward push grows from zero to full over this range of the coarse field's excess (noise units).
pub const CU_GATE: [f64; 2] = [-0.06, 0.12];
/// Half-width of the never-realized uniform sub-pixel term nu that softens cloud edges.
pub const NU_HALF_WIDTH: f64 = 0.05;
/// Entries per CDF table.
pub const CDF_N: usize = 1024;
/// Samples used to build the CDF tables.
pub const CDF_SAMPLES: usize = 1 << 20;
/// Hash tags (word 0 of the seed key) for the octave transforms.
const TAG_COVER: u32 = 0xC100_0000;
const TAG_EROSION: u32 = 0xC200_0000;
const TAG_CDF: u32 = 0xC300_0000;
const TAG_PUFF: u32 = 0xC400_0000;

/// Rotation, inverse period and offset of one octave: y = R x / P + o (periods).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OctaveXf {
    pub rot: [[f64; 3]; 3],
    pub inv_period_m: f64,
    pub offset: [f64; 3],
    pub channel: usize,
    pub amp: f64,
    pub lambda_m: f64,
}

impl OctaveXf {
    pub fn apply(&self, x: [f64; 3]) -> [f64; 3] {
        let r = &self.rot;
        std::array::from_fn(|i| {
            (r[i][0] * x[0] + r[i][1] * x[1] + r[i][2] * x[2]) * self.inv_period_m
                + self.offset[i]
        })
    }
}

/// Footprint weight of an octave: 0 when its wavelength is at most twice the footprint, 1 at
/// four times, linear in log2 between (procgen-core's band-limit rule).
pub fn octave_weight(lambda_m: f64, footprint_m: f64) -> f64 {
    if footprint_m <= 0.0 {
        return 1.0;
    }
    (lambda_m / (2.0 * footprint_m)).log2().clamp(0.0, 1.0)
}

/// The fine coverage octaves as they count where the coarse ones are `body` above the threshold.
fn cumulus_fine(body: f64, fine: f64) -> f64 {
    let t = ((body - CU_GATE[0]) / (CU_GATE[1] - CU_GATE[0])).clamp(0.0, 1.0);
    if fine > 0.0 { fine * t * t * (3.0 - 2.0 * t) } else { fine }
}

/// Threshold at which a column with coarse and fine octave sums is on a cumulus edge: the root t of
/// coarse - t + cumulus_fine(coarse - t, fine), which falls as t grows, so there is one.
fn cumulus_edge(coarse: f64, fine: f64) -> f64 {
    if fine <= 0.0 {
        return coarse + fine;
    }
    let (mut lo, mut hi) = (0.0, -CU_GATE[0]);
    for _ in 0..30 {
        let u = 0.5 * (lo + hi);
        if cumulus_fine(-u, fine) > u { lo = u } else { hi = u }
    }
    coarse + lo
}

/// A quantile table at u (0 to 1), linear between entries.
pub(crate) fn interp(table: &[f64], u: f64) -> f64 {
    let t = u.clamp(0.0, 1.0) * (CDF_N - 1) as f64;
    let i = (t.floor() as usize).min(CDF_N - 2);
    table[i] + (table[i + 1] - table[i]) * (t - i as f64)
}

/// One CDF table over [-r, r].
#[derive(Clone, Debug, PartialEq)]
pub struct Cdf {
    pub r: f64,
    pub v: Vec<f64>,
}

impl Cdf {
    pub fn eval(&self, x: f64) -> f64 {
        if x.is_infinite() {
            return if x > 0.0 { 1.0 } else { 0.0 };
        }
        let t = (x + self.r) / (2.0 * self.r) * (CDF_N - 1) as f64;
        if t <= 0.0 {
            return 0.0;
        }
        if t >= (CDF_N - 1) as f64 {
            return 1.0;
        }
        let i = t.floor() as usize;
        let f = t - i as f64;
        self.v[i] + (self.v[i + 1] - self.v[i]) * f
    }
}

/// Everything procedural the density function needs, built once per (world seed, version).
#[derive(Clone, Debug)]
pub struct CloudNoise {
    /// Texels, index ((z * N + y) * N + x) * 4 + channel.
    pub texels: Vec<u8>,
    pub channel_mean: [f64; N_CHANNELS],
    /// Per layer, coverage octaves (sampled on the column).
    pub cover: [[OctaveXf; 4]; 3],
    /// Per layer, erosion octaves (3D).
    pub erosion: [[OctaveXf; 3]; 3],
    /// Cellular volume, same indexing as `texels` (channel 3 is 0), and its channel means (0 to 1).
    pub puffs: Vec<u8>,
    pub puff_mean: [f64; 3],
    /// Per low and middle layer, the three puff fetches.
    pub puff: [[OctaveXf; 3]; 2],
    /// cdf[s]: CDF of D_s = sum over coverage octaves k >= s of a_k n_k, plus nu (s = 0..=4).
    pub cdf: Vec<Cdf>,
    /// Inverse CDF of D_0 at u = j / (CDF_N - 1); end points are exactly -r0 and +r0.
    pub inv_cdf0: Vec<f64>,
    /// Quantiles of the threshold at which a column is on the edge of a cumulus (`cumulus_excess`),
    /// so the gated field covers the same area as the full one.
    pub inv_cdf_cu: Vec<f64>,
    /// Quantiles of the 8 + 4 km octaves alone: the area of cumulus groups (thermals.rs).
    pub inv_cdf_group: Vec<f64>,
}

/// Max |decoded texel| bound used for table ranges: 128 / Q_SCALE (q - mean is within +-128).
pub const N_MAX: f64 = 128.0 / Q_SCALE;

fn unit_from_u32(s: u32) -> f64 {
    s as f64 * (1.0 / 4_294_967_296.0)
}

fn rotation_from_seed(s: [u32; 4]) -> [[f64; 3]; 3] {
    let q = s.map(|x| unit_from_u32(x) * 2.0 - 1.0);
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    let (w, x, y, z) = if n < 1e-3 {
        (1.0, 0.0, 0.0, 0.0)
    } else {
        (q[0] / n, q[1] / n, q[2] / n, q[3] / n)
    };
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - w * z),
            2.0 * (x * z + w * y),
        ],
        [
            2.0 * (x * y + w * z),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - w * x),
        ],
        [
            2.0 * (x * z - w * y),
            2.0 * (y * z + w * x),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
}

fn octave_xf(ls: &LayerSeed, tag: u32, layer: u32, k: u32, lambda: f64, amp: f64, ch: usize) -> OctaveXf {
    let s = ls.seed4_cell([tag | layer, k, 0], 0);
    let o = pcg4d(s);
    OctaveXf {
        rot: rotation_from_seed(s),
        inv_period_m: 1.0 / (VOL_CELLS as f64 * lambda),
        offset: [unit_from_u32(o[0]), unit_from_u32(o[1]), unit_from_u32(o[2])],
        channel: ch,
        amp,
        lambda_m: lambda,
    }
}

/// Periodic quintic gradient noise (f64) at cell coordinates `c` in [0, VOL_CELLS)^3.
fn periodic_gnoise(c: [f64; 3], s: &stw_procgen_core::noise3::OctaveSeed3) -> f64 {
    let n = VOL_CELLS;
    let i0 = c.map(|x| x.floor());
    let f: [f64; 3] = std::array::from_fn(|k| c[k] - i0[k]);
    let i0 = i0.map(|x| (x as i64).rem_euclid(n as i64) as u32);
    let fade = |t: f64| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let v: [f64; 8] = std::array::from_fn(|k| {
        let d = [(k & 1) as u32, (k >> 1 & 1) as u32, (k >> 2) as u32];
        let g = GRAD12[grad3_index(
            (i0[0] + d[0]) % n,
            (i0[1] + d[1]) % n,
            (i0[2] + d[2]) % n,
            s,
        )];
        g[0] as f64 * (f[0] - d[0] as f64)
            + g[1] as f64 * (f[1] - d[1] as f64)
            + g[2] as f64 * (f[2] - d[2] as f64)
    });
    let u = f.map(fade);
    let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
    let x00 = lerp(v[0], v[1], u[0]);
    let x10 = lerp(v[2], v[3], u[0]);
    let x01 = lerp(v[4], v[5], u[0]);
    let x11 = lerp(v[6], v[7], u[0]);
    lerp(lerp(x00, x10, u[1]), lerp(x01, x11, u[1]), u[2]) * NORM3 as f64
}

/// Trilinear values (0 to 255) of channels `chs` of a 128^3 RGBA8 volume at `y` (periods; wraps).
fn sample_volume<const C: usize>(texels: &[u8], y: [f64; 3], chs: [usize; C]) -> [f64; C] {
    let n = VOL_N as i64;
    let mut i0 = [0usize; 3];
    let mut i1 = [0usize; 3];
    let mut f = [0f64; 3];
    for k in 0..3 {
        let s = y[k] * VOL_N as f64 - 0.5;
        let fl = s.floor();
        f[k] = s - fl;
        let i = (fl as i64).rem_euclid(n);
        i0[k] = i as usize;
        i1[k] = ((i + 1) % n) as usize;
    }
    chs.map(|ch| {
        let t = |x: usize, y: usize, z: usize| texels[((z * VOL_N + y) * VOL_N + x) * N_CHANNELS + ch] as f64;
        let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
        let c00 = lerp(t(i0[0], i0[1], i0[2]), t(i1[0], i0[1], i0[2]), f[0]);
        let c10 = lerp(t(i0[0], i1[1], i0[2]), t(i1[0], i1[1], i0[2]), f[0]);
        let c01 = lerp(t(i0[0], i0[1], i1[2]), t(i1[0], i0[1], i1[2]), f[0]);
        let c11 = lerp(t(i0[0], i1[1], i1[2]), t(i1[0], i1[1], i1[2]), f[0]);
        lerp(lerp(c00, c10, f[1]), lerp(c01, c11, f[1]), f[2])
    })
}

impl CloudNoise {
    pub fn new(ls: &LayerSeed) -> CloudNoise {
        let texels = Self::volume(ls);
        let mut sums = [0u64; N_CHANNELS];
        for (k, &q) in texels.iter().enumerate() {
            sums[k % N_CHANNELS] += q as u64;
        }
        let nt = (VOL_N * VOL_N * VOL_N) as f64;
        let channel_mean = sums.map(|s| s as f64 / nt);
        let cover = std::array::from_fn(|l| {
            std::array::from_fn(|k| {
                octave_xf(ls, TAG_COVER, l as u32, k as u32, COVER_LAMBDA_M[k], COVER_AMP[k], k)
            })
        });
        let erosion = std::array::from_fn(|l| {
            std::array::from_fn(|k| {
                octave_xf(ls, TAG_EROSION, l as u32, k as u32, EROSION_LAMBDA_M[k], EROSION_AMP[k], k)
            })
        });
        let puffs = Self::puff_volume(ls);
        let mut sums = [0u64; 3];
        for t in puffs.chunks_exact(4) {
            for (s, &q) in sums.iter_mut().zip(t) {
                *s += q as u64;
            }
        }
        let puff_mean = sums.map(|s| s as f64 / (255.0 * nt));
        let puff = std::array::from_fn(|l| {
            std::array::from_fn(|k| {
                let mut o = octave_xf(ls, TAG_PUFF, l as u32, k as u32, PUFF_LAMBDA_M[k], 1.0, 0);
                o.inv_period_m = 1.0 / (PUFF_CELLS[0] as f64 * PUFF_LAMBDA_M[k]);
                o
            })
        });
        let mut me = CloudNoise {
            puffs,
            puff_mean,
            puff,
            texels,
            channel_mean,
            cover,
            erosion,
            cdf: Vec::new(),
            inv_cdf0: Vec::new(),
            inv_cdf_cu: Vec::new(),
            inv_cdf_group: Vec::new(),
        };
        me.build_tables(ls);
        me
    }

    /// The 128^3 x 4 texels: pure function of the layer seed (integer hash, f64 basic ops).
    pub fn volume(ls: &LayerSeed) -> Vec<u8> {
        let seeds: Vec<_> = (0..N_CHANNELS as u32)
            .map(|c| octave_seed3(ls, 1 + c, 7))
            .collect();
        let tpc = (VOL_N as u32 / VOL_CELLS) as f64; // texels per cell
        let mut out = vec![0u8; VOL_N * VOL_N * VOL_N * N_CHANNELS];
        for z in 0..VOL_N {
            for y in 0..VOL_N {
                for x in 0..VOL_N {
                    let c = [x, y, z].map(|i| (i as f64 + 0.5) / tpc);
                    for (ch, s) in seeds.iter().enumerate() {
                        let v = periodic_gnoise(c, s);
                        let q = (127.5 + Q_SCALE * v).round().clamp(0.0, 255.0) as u8;
                        out[((z * VOL_N + y) * VOL_N + x) * N_CHANNELS + ch] = q;
                    }
                }
            }
        }
        out
    }

    /// The cellular volume (ADR 0098): integer-hashed feature points, f64 basic ops, so the
    /// texels are bit-identical everywhere whatever the thread count.
    pub fn puff_volume(ls: &LayerSeed) -> Vec<u8> {
        let mut out = vec![0u8; VOL_N * VOL_N * VOL_N * 4];
        for (ch, &cells) in PUFF_CELLS.iter().enumerate() {
            let n = cells as usize;
            let unit = 1.0 / 4_294_967_296.0;
            let base = ls.seed4_cell([TAG_PUFF, ch as u32, 1], 0);
            // feature point (cells) and 1 / R^2
            let points: Vec<[f64; 4]> = (0..n * n * n)
                .map(|i| {
                    let h = pcg4d([i as u32, ch as u32, base[0], base[1]]).map(|v| f64::from(v) * unit);
                    let r = 0.6 + 0.4 * h[3]; // at most one cell: the 27 neighbours hold every bulge
                    [h[0], h[1], h[2], 1.0 / (r * r)]
                })
                .collect();
            let scale = f64::from(cells) / VOL_N as f64;
            let points = &points;
            std::thread::scope(|sc| {
                for (z, slab) in out.chunks_exact_mut(VOL_N * VOL_N * 4 * 16).enumerate() {
                    sc.spawn(move || {
                        for (i, t) in slab.chunks_exact_mut(4).enumerate() {
                            let c = [i % VOL_N, i / VOL_N % VOL_N, z * 16 + i / (VOL_N * VOL_N)].map(|v| (v as f64 + 0.5) * scale);
                            let i0 = c.map(|v| v.floor());
                            let mut best = 0.0f64;
                            for k in 0..27 {
                                let d = [k % 3, k / 3 % 3, k / 9].map(|v| v as f64 - 1.0);
                                let q: [usize; 3] = std::array::from_fn(|a| (i0[a] + d[a]).rem_euclid(n as f64) as usize);
                                let f = &points[(q[2] * n + q[1]) * n + q[0]];
                                let mut d2 = 0.0;
                                for a in 0..3 {
                                    let x = i0[a] + d[a] + f[a] - c[a];
                                    d2 += x * x;
                                }
                                best = best.max(1.0 - d2 * f[3]);
                            }
                            t[ch] = (255.0 * best).round() as u8;
                        }
                    });
                }
            });
        }
        out
    }

    /// Trilinear sample of channel `ch` at `y` (periods; wraps), decoded to zero-mean noise.
    pub fn sample(&self, ch: usize, y: [f64; 3]) -> f64 {
        (sample_volume(&self.texels, y, [ch])[0] - self.channel_mean[ch]) / Q_SCALE
    }

    fn build_tables(&mut self, ls: &LayerSeed) {
        // Independent samples of every coverage octave (each at its own hashed coordinate) and
        // of nu. Distributions are the same for every layer (same channels and amplitudes).
        let m = CDF_SAMPLES;
        let mut d: Vec<Vec<f64>> = (0..5).map(|_| Vec::with_capacity(m)).collect();
        let mut cu = Vec::with_capacity(m);
        let mut group = Vec::with_capacity(m);
        let base = ls.seed4_cell([TAG_CDF, 0, 0], 0);
        for i in 0..m as u32 {
            let mut nk = [0f64; 4];
            for (k, n) in nk.iter_mut().enumerate() {
                let h = pcg4d([i, k as u32, base[0], base[1]]);
                let y = [unit_from_u32(h[0]), unit_from_u32(h[1]), unit_from_u32(h[2])];
                *n = COVER_AMP[k] * self.sample(k, y);
            }
            let h = pcg4d([i, 99, base[2], base[3]]);
            let nu = NU_HALF_WIDTH * (2.0 * unit_from_u32(h[3]) - 1.0);
            group.push(nk[0] + nk[1]);
            cu.push(nu + cumulus_edge(nk[0] + nk[1], nk[2] + nk[3]));
            let mut acc = nu;
            for s in (0..5).rev() {
                if s < 4 {
                    acc += nk[s];
                }
                d[s].push(acc);
            }
        }
        self.cdf = (0..5)
            .map(|s| {
                let v = &mut d[s];
                v.sort_by(|a, b| a.total_cmp(b));
                let r = NU_HALF_WIDTH + COVER_AMP[s..].iter().sum::<f64>() * N_MAX;
                let table = (0..CDF_N)
                    .map(|j| {
                        let x = -r + 2.0 * r * j as f64 / (CDF_N - 1) as f64;
                        // fraction of samples <= x
                        v.partition_point(|&a| a <= x) as f64 / m as f64
                    })
                    .collect();
                Cdf { r, v: table }
            })
            .collect();
        cu.sort_by(|a, b| a.total_cmp(b));
        group.sort_by(|a, b| a.total_cmp(b));
        let r0 = self.cdf[0].r;
        let quantiles = |v0: &[f64]| (0..CDF_N)
            .map(|j| {
                if j == 0 {
                    return -r0;
                }
                if j == CDF_N - 1 {
                    return r0;
                }
                let u = j as f64 / (CDF_N - 1) as f64;
                let pos = u * (m - 1) as f64;
                let i = pos.floor() as usize;
                v0[i] + (v0[i + 1] - v0[i]) * (pos - i as f64)
            })
            .collect();
        self.inv_cdf0 = quantiles(&d[0]);
        self.inv_cdf_cu = quantiles(&cu);
        self.inv_cdf_group = quantiles(&group);
    }

    /// Density of D_0 at x (central difference of its CDF table), for calibration steps.
    pub fn pdf0(&self, x: f64) -> f64 {
        self.pdf(0, x)
    }

    /// Density of D_s at x (central difference over 4 entries of its CDF table).
    pub fn pdf(&self, s: usize, x: f64) -> f64 {
        let h = 2.0 * self.cdf[s].r / (CDF_N - 1) as f64 * 4.0;
        (self.cdf[s].eval(x + h) - self.cdf[s].eval(x - h)) / (2.0 * h)
    }

    /// Inverse CDF of D_0 (piecewise linear).
    pub fn inv_cdf(&self, u: f64) -> f64 {
        interp(&self.inv_cdf0, u)
    }

    /// Coverage probability of layer `l` at column position `x_cov` (metres, see density.rs),
    /// for a target cloudy fraction `fc` (snapshot cover x height profile), at `footprint_m`.
    ///
    /// The full coverage field is n = sum_k a_k n_k + nu, cloudy where n > thr with
    /// thr = F_n^-1(1 - fc), so P(cloudy) = fc exactly. At a footprint where only the
    /// coarsest s octaves are resolved, the rest (D_s, plus nu which is never resolved) are
    /// integrated out: p_s = P(n > thr | n_0..n_{s-1}) = 1 - F_{D_s}(thr - sum_{k<s} a_k n_k).
    /// E[p_{s+1} | coarser octaves] = p_s, so adding an octave never changes the expected
    /// cover over an area, only how it is distributed (zero-mean band-limiting for a
    /// thresholded field). The octave in its fade band blends p_s and p_{s+1} linearly.
    ///
    /// Per-cell calibration (calibrate.rs): `fc0` is used where no octave is resolved (state
    /// 0, where p = fc0 exactly); once any is, the threshold is shifted by a per-state offset
    /// (noise units), `off[0]` at state 1 and `off[1]` at states 2 to 4, which removes the
    /// realized noise bias of the snapshot cell at that state.
    pub fn coverage(
        &self,
        l: usize,
        x_cov: [f64; 3],
        fc0: f64,
        fc: f64,
        off: [f64; 2],
        footprint_m: f64,
    ) -> f64 {
        let w: [f64; 4] = std::array::from_fn(|k| octave_weight(COVER_LAMBDA_M[k], footprint_m));
        let s = w.iter().take_while(|&&x| x >= 1.0).count();
        if s == 0 && w[0] <= 0.0 {
            return fc0.clamp(0.0, 1.0);
        }
        if fc <= 0.0 && fc0 <= 0.0 {
            return 0.0;
        }
        if fc >= 1.0 && fc0 >= 1.0 {
            return 1.0;
        }
        let mut out = [0.0];
        self.coverage_states(l, x_cov, fc0, &[fc], off, &w, s, &mut out, None);
        out[0]
    }

    /// p_s (blended towards p_{s+1} by w[s]) for each target fraction in `fcs`; with `dout`,
    /// also -dp/d(delta) for a shift delta added to both offset slots (calibration's slope).
    #[allow(clippy::too_many_arguments)]
    fn coverage_states(
        &self,
        l: usize,
        x_cov: [f64; 3],
        fc0: f64,
        fcs: &[f64],
        off: [f64; 2],
        w: &[f64; 4],
        s: usize,
        out: &mut [f64],
        mut dout: Option<&mut [f64]>,
    ) {
        let mut partial = 0.0;
        for k in 0..s {
            let o = &self.cover[l][k];
            partial += o.amp * self.sample(o.channel, o.apply(x_cov));
        }
        let next = if s < 4 && w[s] > 0.0 {
            let o = &self.cover[l][s];
            Some(partial + o.amp * self.sample(o.channel, o.apply(x_cov)))
        } else {
            None
        };
        for (n, (&fc, p)) in fcs.iter().zip(out.iter_mut()).enumerate() {
            let thr = |st: usize| {
                if fc <= 0.0 {
                    f64::INFINITY
                } else if fc >= 1.0 {
                    f64::NEG_INFINITY
                } else {
                    self.inv_cdf(1.0 - fc) + off[st.clamp(1, 2) - 1]
                }
            };
            let p_s = if s == 0 {
                fc0.clamp(0.0, 1.0)
            } else {
                1.0 - self.cdf[s].eval(thr(s) - partial)
            };
            *p = match next {
                Some(nx) => p_s + (1.0 - self.cdf[s + 1].eval(thr(s + 1) - nx) - p_s) * w[s],
                None => p_s,
            };
            if let Some(d) = dout.as_deref_mut() {
                let finite = fc > 0.0 && fc < 1.0;
                let d_s = if s == 0 || !finite { 0.0 } else { self.pdf(s, thr(s) - partial) };
                d[n] = match next {
                    Some(nx) if finite => d_s + (self.pdf(s + 1, thr(s + 1) - nx) - d_s) * w[s],
                    _ => d_s,
                };
            }
        }
    }

    /// `coverage` for several target fractions at one point (shared octave sums), for
    /// footprints where at least the coarsest octave is fully resolved (calibration only).
    /// With `dout`, also the local slope -dp/d(offset) per target fraction.
    #[allow(clippy::too_many_arguments)]
    pub fn coverage_resolved_many(
        &self,
        l: usize,
        x_cov: [f64; 3],
        fcs: &[f64],
        off: [f64; 2],
        footprint_m: f64,
        out: &mut [f64],
        dout: Option<&mut [f64]>,
    ) {
        let w: [f64; 4] = std::array::from_fn(|k| octave_weight(COVER_LAMBDA_M[k], footprint_m));
        let s = w.iter().take_while(|&&x| x >= 1.0).count();
        assert!(s >= 1, "coverage_resolved_many needs the coarsest octave resolved");
        self.coverage_states(l, x_cov, 0.0, fcs, off, &w, s, out, dout);
    }

    /// Resolved coverage excess e = sum_k a_k n_k - thr (all four octaves, threshold of the
    /// finest state with its calibration offset): positive inside a cloudy column, about
    /// proportional to the distance from the column's edge (clouds-0012 cumulus shape).
    pub fn coverage_excess(&self, l: usize, x_cov: [f64; 3], fc: f64, off: [f64; 2]) -> f64 {
        if fc <= 0.0 {
            return -1e9;
        }
        if fc >= 1.0 {
            return 1e9;
        }
        let mut partial = 0.0;
        for o in &self.cover[l] {
            partial += o.amp * self.sample(o.channel, o.apply(x_cov));
        }
        partial - (self.inv_cdf(1.0 - fc) + off[1])
    }

    /// Coverage excess of a cumulus layer and its 8 + 4 km part alone, both minus the threshold.
    /// The fine octaves cut into a cloud freely but add to it only near the coarse field's own edge,
    /// so they shape clouds and never make a small lone one.
    pub fn cumulus_excess(&self, l: usize, x_cov: [f64; 3], fc: f64, off: [f64; 2]) -> (f64, f64) {
        if fc <= 0.0 || fc >= 1.0 {
            let e = if fc <= 0.0 { -1e9 } else { 1e9 };
            return (e, e);
        }
        let o = |k: usize| self.cover[l][k].amp * self.sample(self.cover[l][k].channel, self.cover[l][k].apply(x_cov));
        let body = o(0) + o(1) - (interp(&self.inv_cdf_cu, 1.0 - fc) + off[1]);
        (body + cumulus_fine(body, o(2) + o(3)), body)
    }

    /// Billow displacement (m) of the cumulus surface at x (clouds-0012): octaves at
    /// `CU_BILLOW_LAMBDA_M` with amplitudes `CU_BILLOW_AMP x lambda`, each `0.8 - |n| / 0.3`
    /// (round puffs, sharp creases), faded by footprint. The three erosion transforms serve
    /// the 800 / 400 / 200 m octaves, the 200 m one at 1/8 of its frequency the 1,600 m octave
    /// (splits wide coverage blobs into separate towers), and at 8x their frequency the 800
    /// and 400 m ones the 100 / 50 m octaves.
    pub fn billow(&self, l: usize, x: [f64; 3], footprint_m: f64) -> f64 {
        self.billow_split(l, x, footprint_m).0
    }

    /// `billow` and its part from octaves of 200 m and longer (clouds-0015: the turrets of
    /// the cumulus top follow the coarse part, the fine octaves only roughen them).
    pub fn billow_split(&self, l: usize, x: [f64; 3], footprint_m: f64) -> (f64, f64) {
        let mut d = 0.0;
        let mut coarse = 0.0;
        for (j, &lam) in CU_BILLOW_LAMBDA_M.iter().enumerate() {
            let w = octave_weight(lam, footprint_m);
            if w <= 0.0 {
                continue;
            }
            let o = self.billow_octave(l, j);
            let n = self.sample(o.channel, o.apply(x));
            let v = w * cu_billow_amp_m(lam) * (0.8 - n.abs() / 0.3);
            d += v;
            if lam >= 200.0 {
                coarse += v;
            }
        }
        (d, coarse)
    }

    /// Puff displacement (m) of the cumulus surface at x and its 1600 to 400 m part (ADR 0098):
    /// three fetches of three cellular octaves, each faded by footprint, zero mean.
    pub fn puff(&self, l: usize, x: [f64; 3], footprint_m: f64) -> (f64, f64) {
        let mut d = 0.0;
        let mut coarse = 0.0;
        for (k, o) in self.puff[l].iter().enumerate() {
            let p = sample_volume(&self.puffs, o.apply(x), [0, 1, 2]);
            for c in 0..3 {
                if PUFF_AMP_M[k][c] > 0.0 {
                    let w = octave_weight(o.lambda_m / f64::from(1u32 << c), footprint_m);
                    d += w * PUFF_AMP_M[k][c] * (p[c] / 255.0 - self.puff_mean[c]);
                }
            }
            if k == 0 {
                coarse = d;
            }
        }
        (d, coarse)
    }

    /// Billow octave j of layer l: an erosion transform with its frequency scaled (a separate
    /// octave with its own anchor phase on the GPU, `gpu::param_words`).
    pub fn billow_octave(&self, l: usize, j: usize) -> OctaveXf {
        let (o, k) = match j {
            0 => (&self.erosion[l][2], 0.125),
            1..=3 => (&self.erosion[l][j - 1], 1.0),
            4 | 5 => (&self.erosion[l][j - 4], 8.0),
            6 => (&self.erosion[l][2], 8.0),
            _ => (&self.erosion[l][0], 64.0),
        };
        OctaveXf { inv_period_m: o.inv_period_m * k, lambda_m: CU_BILLOW_LAMBDA_M[j], ..*o }
    }

    /// Erosion factor 1 + sum w_j a_j n_j (always > 0; mean 1 at every footprint).
    pub fn erosion(&self, l: usize, x: [f64; 3], footprint_m: f64) -> f64 {
        let mut m = 1.0;
        for o in &self.erosion[l] {
            let w = octave_weight(o.lambda_m, footprint_m);
            if w > 0.0 {
                m += w * o.amp * self.sample(o.channel, o.apply(x));
            }
        }
        m
    }
}
