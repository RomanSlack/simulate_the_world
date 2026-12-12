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
/// Cumulus cell field F (`CloudNoise::cumulus_cell_m`): standard deviation and mean horizontal
/// gradient per metre, measured by `valley_view noisestats` (layer 0, 90,000 points).
pub const CU_CELL_W: [f64; 4] = [0.0, 1.0, 1.0, 0.75];
pub const CU_CELL_STD: f64 = 0.4430;
pub const CU_CELL_GRAD: f64 = 9.1e-4;
/// Inward shift (m) of the cell edges that keeps the projected cumulus cover at the snapshot's
/// (`valley_view sizes`: 0.097 against the snapshot's 0.090).
pub const CU_CELL_BIAS_M: f64 = 170.0;

/// Inverse standard normal CDF (Acklam's rational approximation, relative error below 1.2e-9).
#[allow(clippy::excessive_precision)]
pub fn inv_norm(p: f64) -> f64 {
    const A: [f64; 6] = [-3.969683028665376e1, 2.209460984245205e2, -2.759285104469687e2, 1.383577518672690e2, -3.066479806614716e1, 2.506628277459239];
    const B: [f64; 5] = [-5.447609879822406e1, 1.615858368580409e2, -1.556989798598866e2, 6.680131188771972e1, -1.328068155288572e1];
    const C: [f64; 6] = [-7.784894002430293e-3, -3.223964580411365e-1, -2.400758277161838, -2.549732539343734, 4.374664141464968, 2.938163982698783];
    const D: [f64; 4] = [7.784695709041462e-3, 3.224671290700398e-1, 2.445134137142996, 3.754408661907416];
    let p = p.clamp(1e-9, 1.0 - 1e-9);
    let tail = |q: f64| (((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5]) / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0);
    if p < 0.02425 {
        tail((-2.0 * p.ln()).sqrt())
    } else if p > 1.0 - 0.02425 {
        -tail((-2.0 * (1.0 - p).ln()).sqrt())
    } else {
        let q = p - 0.5;
        let r = q * q;
        (((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5]) * q / (((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.0)
    }
}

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
    /// cdf[s]: CDF of D_s = sum over coverage octaves k >= s of a_k n_k, plus nu (s = 0..=4).
    pub cdf: Vec<Cdf>,
    /// Inverse CDF of D_0 at u = j / (CDF_N - 1); end points are exactly -r0 and +r0.
    pub inv_cdf0: Vec<f64>,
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
        let mut me = CloudNoise {
            texels,
            channel_mean,
            cover,
            erosion,
            cdf: Vec::new(),
            inv_cdf0: Vec::new(),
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

    /// Trilinear sample of channel `ch` at `y` (periods; wraps), decoded to zero-mean noise.
    pub fn sample(&self, ch: usize, y: [f64; 3]) -> f64 {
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
        let t = |x: usize, y: usize, z: usize| {
            self.texels[((z * VOL_N + y) * VOL_N + x) * N_CHANNELS + ch] as f64
        };
        let lerp = |a: f64, b: f64, t: f64| a + (b - a) * t;
        let c00 = lerp(t(i0[0], i0[1], i0[2]), t(i1[0], i0[1], i0[2]), f[0]);
        let c10 = lerp(t(i0[0], i1[1], i0[2]), t(i1[0], i1[1], i0[2]), f[0]);
        let c01 = lerp(t(i0[0], i0[1], i1[2]), t(i1[0], i0[1], i1[2]), f[0]);
        let c11 = lerp(t(i0[0], i1[1], i1[2]), t(i1[0], i1[1], i1[2]), f[0]);
        let q = lerp(lerp(c00, c10, f[1]), lerp(c01, c11, f[1]), f[2]);
        (q - self.channel_mean[ch]) / Q_SCALE
    }

    fn build_tables(&mut self, ls: &LayerSeed) {
        // Independent samples of every coverage octave (each at its own hashed coordinate) and
        // of nu. Distributions are the same for every layer (same channels and amplitudes).
        let m = CDF_SAMPLES;
        let mut d: Vec<Vec<f64>> = (0..5).map(|_| Vec::with_capacity(m)).collect();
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
        let v0 = &d[0];
        let r0 = self.cdf[0].r;
        self.inv_cdf0 = (0..CDF_N)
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
        let t = u.clamp(0.0, 1.0) * (CDF_N - 1) as f64;
        let i = (t.floor() as usize).min(CDF_N - 2);
        let f = t - i as f64;
        self.inv_cdf0[i] + (self.inv_cdf0[i + 1] - self.inv_cdf0[i]) * f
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

    /// Cumulus cell field (clouds-0012): approximate distance (m) from the edge of the cumulus
    /// cells of layer l at column point x_cov for cloud fraction fc, positive inside. The cells
    /// are the excursions of F = n_4km + n_2km + 0.75 n_1km (raw coverage octaves,
    /// `CU_CELL_W`) above the Gaussian quantile of 1 - fc; without the 8 km octave a cumulus
    /// layer becomes a population of 0.1 to 3 km clouds instead of a few 5 to 10 km blobs
    /// (`valley_view sizes`, 40 x 40 km in the view: 126 to 339 clouds, size slope -1.49 to
    /// -1.33 below 1 km and -1.36 to -2.38 above; Neggers et al. 2003: -1.70 below a 0.4 to
    /// 1.25 km break, steeper above). CU_CELL_BIAS_M keeps the projected cover at fc after the
    /// billows' outward push.
    pub fn cumulus_cell_m(&self, l: usize, x_cov: [f64; 3], fc: f64) -> f64 {
        if fc <= 0.0 {
            return -1e9;
        }
        if fc >= 1.0 {
            return 1e9;
        }
        (self.cumulus_cell_field(l, x_cov) - CU_CELL_STD * inv_norm(1.0 - fc)) / CU_CELL_GRAD - CU_CELL_BIAS_M
    }

    /// The cell field F = sum_k CU_CELL_W[k] n_k of the raw coverage octaves of layer l.
    pub fn cumulus_cell_field(&self, l: usize, x_cov: [f64; 3]) -> f64 {
        self.cover[l].iter().zip(CU_CELL_W).map(|(o, w)| if w != 0.0 { w * self.sample(o.channel, o.apply(x_cov)) } else { 0.0 }).sum()
    }

    /// Billow displacement (m) of the cumulus surface at x (clouds-0012): octaves at
    /// `CU_BILLOW_LAMBDA_M` with amplitudes `CU_BILLOW_AMP x lambda`, each `0.8 - |n| / 0.3`
    /// (round puffs, sharp creases), faded by footprint. The three erosion transforms serve
    /// the 800 / 400 / 200 m octaves, the 200 m one at 1/8 of its frequency the 1,600 m octave
    /// (splits wide coverage blobs into separate towers), and at 8x their frequency the 800
    /// and 400 m ones the 100 / 50 m octaves.
    pub fn billow(&self, l: usize, x: [f64; 3], footprint_m: f64) -> f64 {
        let mut d = 0.0;
        for (j, &lam) in CU_BILLOW_LAMBDA_M.iter().enumerate() {
            // Faded one octave earlier than the other noise (clouds-0012): the ridged term's
            // creases carry detail several times finer than lambda, which speckled distant
            // tops at lambda = 2 to 4 footprints. Its mean is about 0 (under 0.01 measured per
            // octave, `valley_view noisestats`), so fading keeps the mean surface.
            let w = octave_weight(0.5 * lam, footprint_m);
            if w <= 0.0 {
                continue;
            }
            let o = self.billow_octave(l, j);
            let n = self.sample(o.channel, o.apply(x));
            d += w * cu_billow_amp_m(lam) * (0.8 - n.abs() / 0.3);
        }
        d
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
