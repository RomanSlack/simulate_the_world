//! Explicit wind waves for lakes (water-lakes-0005 step B): the CPU reference field.
//!
//! Spectrum (f64): the long-wave part is the Elfouhaily et al. (1997) B_l shape (a JONSWAP
//! peak with its high-frequency rolloff), its peak and energy fitted to the Hasselmann et
//! al. (1973) fetch laws (peak frequency 3.5 chi^-0.33 g / U, energy 1.6e-7 chi U^4 / g^2,
//! chi = g X / U^2): the peak wavenumber is solved so that the *frequency* spectrum peaks
//! at the law's f_p, and the amplitude so that the variance equals the law's energy. The
//! short waves are Elfouhaily's B_h at the same inverse wave age. Directional spreading:
//! Hasselmann et al. (1980) cos^2s(theta / 2). Depth: TMA (Bouws et al. 1985),
//! Kitaigorodskii's phi(omega_h) on the frequency spectrum.
//!
//! Synthesis (Tessendorf 2001): three 256^2 cascades with tile lengths L0 = 16 peak
//! wavelengths and ratios 7.31 and 7.97 (irrational-looking so tiles do not line up);
//! cascade c keeps |k| in [k_b(c-1), k_b(c)) with the boundary at half the cascade's
//! Nyquist, the last keeps up to its Nyquist; everything above goes to the BRDF (ocean
//! Decision 4). Every mode is one wave of fixed amplitude sqrt(2 Psi dk^2) (the spectrum's
//! energy exactly, no Rayleigh draw) and a phase from a `procgen-core` hash of the integer
//! wavevector index, cascade and body (discrete, bit-identical). Dispersion is quantized
//! to omega0 = 2 pi / 2,048 s; the phase of mode n at time t is n (t mod 2,048 s) / 2,048
//! cycles, with t mod 2,048 s reduced from integer `SimTime` ticks and n (whole seconds)
//! reduced mod 2,048 in integers, so the field is exact at any date and repeats every
//! 2,048 s.
//!
//! This home (water-lakes) is provisional: the ocean README places the wave machinery in
//! the shared `water_surface` module; the ocean's explicit waves are deferred (ocean-0008),
//! so lakes build it first here and it moves when the ocean needs it.

use stw_procgen_core::seed::{LayerSeed, rand01};

use crate::{LAYER_ID, NP_WORLD_SEED};

pub const G: f64 = 9.81;
const KM: f64 = 370.0; // rad/m, capillary-gravity minimum phase speed wavenumber
const CM: f64 = 0.23; // m/s
/// FFT size per cascade.
pub const N: usize = 256;
/// Looping period of the field (s) and its fundamental angular frequency.
pub const PERIOD_S: u64 = 2048;
pub const OMEGA0: f64 = 2.0 * std::f64::consts::PI / PERIOD_S as f64;
/// Tile length of cascade 0 in peak wavelengths, and the ratios between cascades.
pub const L0_PEAKS: f64 = 16.0;
pub const RATIOS: [f64; 2] = [7.31, 7.97];
/// Hash stream of wave phases ("WAVE").
pub const PHASE_STREAM: u32 = 0x5741_5645;
/// Generator version of the wave phases (bump on any change to the field).
pub const WAVES_VERSION: u32 = 1;

/// Hasselmann et al. 1973 (JONSWAP) deep-water fetch laws: (Hs m, Tp s) for 10 m wind
/// `u10` (m/s) over fetch `x` (m).
pub fn hasselmann73(u10: f64, x: f64) -> (f64, f64) {
    let chi = G * x / (u10 * u10);
    let e = 1.6e-7 * chi * u10.powi(4) / (G * G);
    let fp = 3.5 * chi.powf(-0.33) * G / u10;
    (4.0 * e.sqrt(), 1.0 / fp)
}

/// Deep-water dispersion with surface tension (Elfouhaily's form).
pub fn omega_deep(k: f64) -> f64 {
    (G * k * (1.0 + (k / KM) * (k / KM))).sqrt()
}

/// Dispersion at depth `h` (m, infinite for deep water).
pub fn omega(k: f64, h: f64) -> f64 {
    let t = if h.is_finite() { (k * h).tanh() } else { 1.0 };
    (G * k * t * (1.0 + (k / KM) * (k / KM))).sqrt()
}

/// Elfouhaily et al. 1997 curvature spectrum parts (B_l, B_h) and spreading Delta at
/// wavenumber `k` for wind `u10` and inverse wave age `om` (same as
/// `stw_ocean::spectrum::elfouhaily`, which returns only the sum).
pub fn elfouhaily_parts(k: f64, u10: f64, om: f64) -> (f64, f64, f64) {
    let c = omega_deep(k) / k;
    let kp = G * (om / u10) * (om / u10);
    let cp = omega_deep(kp) / kp;
    let z0 = 3.7e-5 * u10 * u10 / G * (u10 / cp).powf(0.9);
    let u_star = 0.41 * u10 / (10.0 / z0).ln();
    let lpm = (-1.25 * (kp / k) * (kp / k)).exp();
    let gamma = if om < 1.0 { 1.7 } else { 1.7 + 6.0 * om.log10() };
    let sigma = 0.08 * (1.0 + 4.0 / om.powi(3));
    let big_g = (-(((k / kp).sqrt() - 1.0).powi(2)) / (2.0 * sigma * sigma)).exp();
    let fp = lpm * gamma.powf(big_g) * (-om / 10f64.sqrt() * ((k / kp).sqrt() - 1.0)).exp();
    let bl = 0.5 * 6e-3 * om.sqrt() * cp / c * fp;
    let alpha_m = (0.01
        * if u_star < CM {
            1.0 + (u_star / CM).ln()
        } else {
            1.0 + 3.0 * (u_star / CM).ln()
        })
    .max(0.0);
    let fm = (-0.25 * (k / KM - 1.0).powi(2)).exp();
    let bh = 0.5 * alpha_m * CM / c * fm * lpm;
    let a0 = 2f64.ln() / 4.0;
    let am = 0.13 * u_star / CM;
    let delta = (a0 + 4.0 * (c / cp).powf(2.5) + am * (CM / c).powf(2.5)).tanh();
    (bl, bh, delta)
}

/// Kitaigorodskii depth factor phi(omega_h), omega_h = omega sqrt(h / g) (TMA).
pub fn tma_phi(w: f64, h: f64) -> f64 {
    if !h.is_finite() {
        return 1.0;
    }
    let wh = w * (h / G).sqrt();
    if wh <= 1.0 {
        0.5 * wh * wh
    } else if wh < 2.0 {
        1.0 - 0.5 * (2.0 - wh) * (2.0 - wh)
    } else {
        1.0
    }
}

/// Wind, fetch and depth of one wave field.
#[derive(Clone, Copy, Debug)]
pub struct WaveInput {
    /// 10 m wind speed (m/s).
    pub u10: f64,
    /// Direction the wind blows toward, radians counterclockwise from east.
    pub wind_dir: f64,
    /// Fetch along the wind (m).
    pub fetch_m: f64,
    /// Water depth (m), `f64::INFINITY` for deep water.
    pub depth_m: f64,
    /// Body id (separates hash streams of different lakes).
    pub body: u32,
}

/// The fitted directional spectrum of one wave field.
#[derive(Clone, Copy, Debug)]
pub struct Spectrum {
    pub input: WaveInput,
    /// Inverse wave age of the fitted peak, Omega = U sqrt(k_p / g).
    pub om: f64,
    /// Peak wavenumber of the long-wave part (rad/m).
    pub kp: f64,
    /// Scale on B_l that sets the variance to the energy law.
    pub bl_scale: f64,
    /// Peak angular frequency of the law (rad/s).
    pub wp: f64,
    /// Slope budget (ocean Decision 4): the energy of short waves is reweighted by
    /// 1 + r(k) (du cos^2 theta + dc sin^2 theta), r ramping from 0 at 1.5 k_p to 1 at
    /// 3 k_p (smoothstep in ln k), with (du, dc) solved so that the spectrum's mean
    /// square slopes along and across the wind equal the lake's total (`set_budget`).
    /// Zero until set. Feasible fits leave the peak energy untouched.
    pub du: f64,
    pub dc: f64,
    /// Energy retained if even the long waves alone exceed the slope budget.
    pub budget_scale: f64,
}

fn log_integral(f: impl Fn(f64) -> f64, k_lo: f64, k_hi: f64, n: usize) -> f64 {
    let (a, b) = (k_lo.ln(), k_hi.ln());
    let h = (b - a) / n as f64;
    (0..n).map(|i| f((a + (i as f64 + 0.5) * h).exp())).sum::<f64>() * h
}

impl Spectrum {
    /// Fit the spectrum to the fetch laws (deep-water laws; depth enters only through TMA).
    pub fn fit(input: WaveInput) -> Spectrum {
        let (hs, tp) = hasselmann73(input.u10, input.fetch_m);
        let wp = 2.0 * std::f64::consts::PI / tp;
        let mut s = Spectrum {
            input,
            om: 1.0,
            kp: wp * wp / G,
            bl_scale: 1.0,
            wp,
            du: 0.0,
            dc: 0.0,
            budget_scale: 1.0,
        };
        // Solve kp so that the frequency spectrum S(omega) of B_l peaks at wp (deep water).
        // The k-spectrum peak sits slightly above the frequency peak; a fixed-point
        // iteration on the ratio converges in a few steps.
        let mut kp = wp * wp / G;
        for _ in 0..30 {
            s.set_kp(kp);
            let w_peak = s.omega_peak_deep();
            let r = wp / w_peak;
            kp *= r * r;
            if (r - 1.0).abs() < 1e-7 {
                break;
            }
        }
        s.set_kp(kp);
        let e1 = s.variance_band(1e-4, 1e5);
        s.bl_scale = 0.0;
        let eh = s.variance_band(1e-4, 1e5);
        s.bl_scale = ((hs / 4.0).powi(2) - eh) / (e1 - eh);
        s
    }

    fn set_kp(&mut self, kp: f64) {
        self.kp = kp;
        self.om = self.input.u10 * (kp / G).sqrt();
    }

    /// Omnidirectional wavenumber spectrum S(k) (m^3), deep-water shape with TMA.
    pub fn s_k(&self, k: f64) -> f64 {
        let (bl, bh, _) = elfouhaily_parts(k, self.input.u10, self.om);
        let mut s = (self.bl_scale * bl + bh) / (k * k * k);
        let h = self.input.depth_m;
        if h.is_finite() {
            // TMA: S(omega) phi(omega_h). With S_deep in k, S(k) at depth = S_deep(k_d)
            // dk_d/dk phi, k_d the deep wavenumber of the same frequency.
            let w = omega(k, h);
            let kd = deep_k(w);
            let dkd_dk = (omega(k * 1.0001, h) - omega(k * 0.9999, h))
                / (omega_deep(kd * 1.0001) - omega_deep(kd * 0.9999))
                * (kd / k);
            let (bl2, bh2, _) = elfouhaily_parts(kd, self.input.u10, self.om);
            s = (self.bl_scale * bl2 + bh2) / (kd * kd * kd) * dkd_dk * tma_phi(w, h);
        }
        s
    }

    /// Ramp of the slope-budget reweighting (0 below 1.5 k_p, 1 above 3 k_p).
    pub fn ramp(&self, k: f64) -> f64 {
        let x = ((k / (1.5 * self.kp)).ln() / 2f64.ln()).clamp(0.0, 1.0);
        x * x * (3.0 - 2.0 * x)
    }

    // At the joint bound cos² + sin² can exceed one by one ulp.
    fn weight(&self, ramp: f64, c: f64, s: f64) -> f64 {
        self.budget_scale * (1.0 + ramp * (self.du * c * c + self.dc * s * s)).max(0.0)
    }

    /// Unscaled angular slope moments between k_lo and k_hi: (up, cross, ramp-weighted
    /// cos^4, cos^2 sin^2, sin^4) of k^2 S(k) D(theta).
    fn slope_moments(&self, k_lo: f64, k_hi: f64) -> [f64; 5] {
        let (nk, nt) = (1500, 256);
        let (a, b) = (k_lo.ln(), k_hi.ln());
        let h = (b - a) / nk as f64;
        let dt = 2.0 * std::f64::consts::PI / nt as f64;
        let mut m = [0.0; 5];
        for i in 0..nk {
            let k = (a + (i as f64 + 0.5) * h).exp();
            let sk = self.s_k(k) * k * k * k * h * dt; // k^2 S(k) dk = k^3 S d ln k
            let r = self.ramp(k);
            for j in 0..nt {
                let th = -std::f64::consts::PI + (j as f64 + 0.5) * dt;
                let d = sk * self.spreading(k, th);
                let (c2, s2) = (th.cos() * th.cos(), th.sin() * th.sin());
                m[0] += d * c2;
                m[1] += d * s2;
                m[2] += d * r * c2 * c2;
                m[3] += d * r * c2 * s2;
                m[4] += d * r * s2 * s2;
            }
        }
        m
    }

    /// Solve the slope-budget reweighting so the whole spectrum's mean square slopes
    /// (along, across the wind) equal `total` (Cox-Munk times the fetch factor). Returns
    /// false if a weight would go negative. Then constrain the weights and
    /// reduce total energy if necessary. Peak frequency stays fixed, but
    /// significant wave height can fall below the fetch-law target.
    pub fn set_budget(&mut self, total: [f64; 2]) -> bool {
        let m = self.slope_moments(1e-4, 1e5);
        let (ru, rc) = (total[0] - m[0], total[1] - m[1]);
        let det = m[2] * m[4] - m[3] * m[3];
        let (mut du, mut dc) = ((ru * m[4] - rc * m[3]) / det, (rc * m[2] - ru * m[3]) / det);
        let ok = du >= -1.0 && dc >= -1.0;
        if !ok {
            // Clamp the offending weight to zero and refit the other component alone.
            if du < -1.0 {
                du = -1.0;
                dc = (rc + m[3]) / m[4];
            } else {
                dc = -1.0;
                du = (ru + m[3]) / m[2];
            }
        }
        // A short fetch can exhaust both components. The refit above may
        // itself require negative energy, so constrain the second weight too.
        self.du = du.max(-1.0);
        self.dc = dc.max(-1.0);
        self.budget_scale = 1.0;
        if !ok {
            // Preserve the peak frequency. Reduce energy only as far as
            // required for both resolved components to fit the total.
            let up = m[0] + self.du * m[2] + self.dc * m[3];
            let cross = m[1] + self.du * m[3] + self.dc * m[4];
            self.budget_scale = (total[0] / up).min(total[1] / cross).clamp(0.0, 1.0);
        }
        ok
    }

    fn omega_peak_deep(&self) -> f64 {
        // S(omega) = S(k) dk/domega on a fine log grid around kp, parabolic refinement.
        let n = 400;
        let mut best = (0.0, 0usize);
        let ks: Vec<f64> = (0..n)
            .map(|i| self.kp * (0.5f64).powf(1.0 - 2.0 * i as f64 / (n - 1) as f64))
            .collect();
        let sw: Vec<f64> = ks
            .iter()
            .map(|&k| {
                let (bl, _, _) = elfouhaily_parts(k, self.input.u10, self.om);
                let dwdk = (omega_deep(k * 1.0001) - omega_deep(k * 0.9999)) / (k * 0.0002);
                bl / (k * k * k) / dwdk
            })
            .collect();
        for (i, &v) in sw.iter().enumerate() {
            if v > best.0 {
                best = (v, i);
            }
        }
        let i = best.1.clamp(1, n - 2);
        let (y0, y1, y2) = (sw[i - 1], sw[i], sw[i + 1]);
        let d = 0.5 * (y0 - y2) / (y0 - 2.0 * y1 + y2);
        let lk = ks[i].ln() + d * (ks[i + 1].ln() - ks[i].ln());
        omega_deep(lk.exp())
    }

    /// Variance (m^2) between wavenumbers k_lo and k_hi.
    pub fn variance_band(&self, k_lo: f64, k_hi: f64) -> f64 {
        log_integral(|k| self.s_k(k) * k, k_lo, k_hi, 4000)
    }

    /// Mean square slopes (along the wind, across it) of the spectrum between wavenumbers
    /// k_lo and k_hi: integral of k^2 S(k) D(theta) (cos^2, sin^2) over theta and k.
    pub fn mss_band(&self, k_lo: f64, k_hi: f64) -> (f64, f64) {
        if k_hi <= k_lo {
            return (0.0, 0.0);
        }
        let (nk, nt) = (1500, 256);
        let (a, b) = (k_lo.ln(), k_hi.ln());
        let h = (b - a) / nk as f64;
        let dt = 2.0 * std::f64::consts::PI / nt as f64;
        let (mut up, mut cr) = (0.0, 0.0);
        for i in 0..nk {
            let k = (a + (i as f64 + 0.5) * h).exp();
            let sk = self.s_k(k) * k * k * k; // k^2 S(k) d k = k^3 S d ln k
            let r = self.ramp(k);
            let (mut cu, mut cc) = (0.0, 0.0);
            for j in 0..nt {
                let th = -std::f64::consts::PI + (j as f64 + 0.5) * dt;
                let (c, sn) = (th.cos(), th.sin());
                let d = self.spreading(k, th) * self.weight(r, c, sn);
                cu += d * th.cos() * th.cos();
                cc += d * th.sin() * th.sin();
            }
            up += sk * cu * dt;
            cr += sk * cc * dt;
        }
        (up * h, cr * h)
    }

    /// Hasselmann et al. 1980 spreading exponent s at wavenumber k.
    pub fn spread_s(&self, k: f64) -> f64 {
        let r = omega(k, self.input.depth_m) / self.wp;
        if r < 1.05 {
            6.97 * r.powf(4.06)
        } else {
            let cp = G / self.wp;
            9.77 * r.powf(-2.33 - 1.45 * (self.input.u10 / cp - 1.17))
        }
    }

    /// Directional spreading D(k, theta), theta from the wind direction, normalized over
    /// (-pi, pi].
    pub fn spreading(&self, k: f64, theta: f64) -> f64 {
        let s = self.spread_s(k).max(1e-4);
        let norm = (libm::lgamma(s + 1.0) - libm::lgamma(s + 0.5)).exp()
            / (2.0 * std::f64::consts::PI.sqrt());
        norm * (0.5 * theta).cos().abs().powf(2.0 * s)
    }

    /// Directional spectrum Psi(kx, ky) (m^4), kx east, ky north.
    pub fn psi(&self, kx: f64, ky: f64) -> f64 {
        let k = kx.hypot(ky);
        if k <= 0.0 {
            return 0.0;
        }
        let theta = ky.atan2(kx) - self.input.wind_dir;
        let (c, sn) = (theta.cos(), theta.sin());
        let w = self.weight(self.ramp(k), c, sn);
        self.s_k(k) * self.spreading(k, theta) / k * w
    }

    /// Peak wavelength (m) of the law's peak frequency, deep water.
    pub fn peak_wavelength(&self) -> f64 {
        2.0 * std::f64::consts::PI * G / (self.wp * self.wp)
    }

    /// Tile lengths of the three cascades (m), in steps of the square root of 2: the length places
    /// every crest, so following the wind exactly moved all waves at every step of the wind table.
    pub fn tile_lengths(&self) -> [f64; 3] {
        let l0 = (((L0_PEAKS * self.peak_wavelength()).log2() * 2.0).round() / 2.0).exp2();
        [l0, l0 / RATIOS[0], l0 / (RATIOS[0] * RATIOS[1])]
    }
}

fn deep_k(w: f64) -> f64 {
    // Invert omega_deep by Newton (gravity guess first).
    let mut k = w * w / G;
    for _ in 0..30 {
        let f = omega_deep(k) - w;
        let d = (omega_deep(k * 1.000001) - omega_deep(k)) / (k * 1e-6);
        let kn = (k - f / d).max(k * 0.5);
        if (kn - k).abs() < 1e-12 * k {
            return kn;
        }
        k = kn;
    }
    k
}

/// Time of the field: `t mod 2,048 s` as whole seconds and a fraction, reduced exactly
/// from integer `SimTime` ticks (microseconds).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaveTime {
    pub secs: u32,
    pub frac: f64,
}

impl WaveTime {
    pub fn from_ticks(ticks_us: i64) -> WaveTime {
        let m = ticks_us.rem_euclid(PERIOD_S as i64 * 1_000_000);
        WaveTime {
            secs: (m / 1_000_000) as u32,
            frac: (m % 1_000_000) as f64 * 1e-6,
        }
    }

    /// Phase in cycles in [0, 1) of a mode with quantized frequency n omega0.
    pub fn cycles(&self, n: u32) -> f64 {
        let whole = (n as u64 * self.secs as u64) % PERIOD_S;
        let c = (whole as f64 + n as f64 * self.frac) / PERIOD_S as f64;
        c - c.floor()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct C64 {
    pub re: f64,
    pub im: f64,
}

impl C64 {
    fn mul(self, o: C64) -> C64 {
        C64 {
            re: self.re * o.re - self.im * o.im,
            im: self.re * o.im + self.im * o.re,
        }
    }
}

/// One cascade: tile length, band and its modes (amplitude times initial phase, and the
/// quantized frequency index).
#[derive(Clone, Debug)]
pub struct Cascade {
    pub l: f64,
    pub k_lo: f64,
    pub k_hi: f64,
    /// A e^{i phi} per grid cell (row-major, index (my mod N) N + (mx mod N)); 0 outside
    /// the band.
    pub h0: Vec<C64>,
    pub n_omega: Vec<u32>,
}

/// The three cascades of one body's field.
#[derive(Clone, Debug)]
pub struct WaveField {
    pub spectrum: Spectrum,
    pub cascades: Vec<Cascade>,
}

/// Field values on one cascade's grid at one time: elevation and slopes (row-major, x
/// east along a row, y north down the rows; sample (i, j) at (i, j) L / N).
pub struct CascadeGrid {
    pub l: f64,
    pub eta: Vec<f64>,
    pub sx: Vec<f64>,
    pub sy: Vec<f64>,
}

impl WaveField {
    pub fn new(spectrum: Spectrum) -> WaveField {
        let ls = spectrum.tile_lengths();
        let seed = LayerSeed::new(NP_WORLD_SEED, LAYER_ID, WAVES_VERSION, 4);
        let mut cascades = Vec::new();
        let kn = |l: f64| std::f64::consts::PI * N as f64 / l;
        for (c, &l) in ls.iter().enumerate() {
            let k_lo = if c == 0 { 0.0 } else { 0.5 * kn(ls[c - 1]) };
            let k_hi = if c == 2 { kn(l) } else { 0.5 * kn(l) };
            let dk = 2.0 * std::f64::consts::PI / l;
            let mut h0 = vec![C64::default(); N * N];
            let mut n_omega = vec![0u32; N * N];
            let half = N as i32 / 2;
            for my in -half..half {
                for mx in -half..half {
                    let (kx, ky) = (mx as f64 * dk, my as f64 * dk);
                    let k = kx.hypot(ky);
                    if k <= 0.0 || k < k_lo || k >= k_hi {
                        continue;
                    }
                    let a = (2.0 * spectrum.psi(kx, ky) * dk * dk).sqrt();
                    let s = seed.seed4(&[mx as u32, my as u32, c as u32, spectrum.input.body], PHASE_STREAM);
                    let phi = 2.0 * std::f64::consts::PI * rand01(s[0]) as f64;
                    let idx = (my.rem_euclid(N as i32) as usize) * N + mx.rem_euclid(N as i32) as usize;
                    h0[idx] = C64 { re: a * phi.cos(), im: a * phi.sin() };
                    let w = omega(k, spectrum.input.depth_m);
                    n_omega[idx] = ((w / OMEGA0).round() as u32).max(1);
                }
            }
            cascades.push(Cascade { l, k_lo, k_hi, h0, n_omega });
        }
        WaveField { spectrum, cascades }
    }

    /// Slope variances (along the wind, across it) of cascade `c`'s modes: sum of
    /// A^2 / 2 (k . e)^2 (exact for the discrete field).
    pub fn slope_var(&self, c: usize) -> [f64; 2] {
        let cas = &self.cascades[c];
        let dk = 2.0 * std::f64::consts::PI / cas.l;
        let (cw, sw) = (self.spectrum.input.wind_dir.cos(), self.spectrum.input.wind_dir.sin());
        let mut v = [0.0; 2];
        for (idx, h) in cas.h0.iter().enumerate() {
            let a2 = h.re * h.re + h.im * h.im;
            if a2 == 0.0 {
                continue;
            }
            let (ix, iy) = ((idx % N) as i32, (idx / N) as i32);
            let kx = (if ix >= N as i32 / 2 { ix - N as i32 } else { ix }) as f64 * dk;
            let ky = (if iy >= N as i32 / 2 { iy - N as i32 } else { iy }) as f64 * dk;
            let (ku, kc) = (kx * cw + ky * sw, -kx * sw + ky * cw);
            v[0] += 0.5 * a2 * ku * ku;
            v[1] += 0.5 * a2 * kc * kc;
        }
        v
    }

    /// Slope variance (along, across the wind) of the cascade as `lakes.slang` sees it:
    /// bilinear texture lookups at arbitrary points keep, per mode and axis, the fraction
    /// 1 - (1 - cos(k dx)) / 3 of its variance (the mean over the sub-texel offset), so a mode
    /// at 4 texels per wavelength keeps 2/3 per axis. The shader subtracts this from the slope
    /// budget, so the statistical residual makes up what interpolation smooths away
    /// (water-lakes-0005 step C: off-specular glint was 15 to 22% dark without it).
    pub fn sampled_slope_var(&self, c: usize) -> [f64; 2] {
        self.lowpass_slope_var(c, N)
    }

    /// Variance of the radial subset retained by the GPU long-wave transforms.
    pub(crate) fn lowpass_slope_var(&self, c: usize, radius: usize) -> [f64; 2] {
        let cas = &self.cascades[c];
        let dk = 2.0 * std::f64::consts::PI / cas.l;
        let (cw, sw) = (self.spectrum.input.wind_dir.cos(), self.spectrum.input.wind_dir.sin());
        let keep = |i: usize| 1.0 - (1.0 - (2.0 * std::f64::consts::PI * i as f64 / N as f64).cos()) / 3.0;
        let mut v = [0.0; 2];
        for (idx, h) in cas.h0.iter().enumerate() {
            let a2 = h.re * h.re + h.im * h.im;
            if a2 == 0.0 {
                continue;
            }
            let x = (idx % N).min(N - idx % N);
            let y = (idx / N).min(N - idx / N);
            if x * x + y * y > radius * radius { continue; }
            let (ix, iy) = ((idx % N) as i32, (idx / N) as i32);
            let kx = (if ix >= N as i32 / 2 { ix - N as i32 } else { ix }) as f64 * dk;
            let ky = (if iy >= N as i32 / 2 { iy - N as i32 } else { iy }) as f64 * dk;
            let (ku, kc) = (kx * cw + ky * sw, -kx * sw + ky * cw);
            let r = keep(idx % N) * keep(idx / N);
            v[0] += 0.5 * a2 * ku * ku * r;
            v[1] += 0.5 * a2 * kc * kc * r;
        }
        v
    }

    /// GPU mode table (`shaders/waves.slang` `Mode`): per cascade 256^2 x (h0 re, h0 im as
    /// f32 bits, n, 0), row-major (my, mx).
    pub fn gpu_modes(&self) -> Vec<[u32; 4]> {
        self.cascades
            .iter()
            .flat_map(|c| c.h0.iter().zip(&c.n_omega).map(|(h, &n)| [(h.re as f32).to_bits(), (h.im as f32).to_bits(), n, 0]))
            .collect()
    }

    /// Spectrum of cascade `c` at time `t`, times a per-mode factor f(kx, ky) (1 for
    /// elevation, i kx for the east slope, ...).
    fn spectrum_at(&self, c: usize, t: WaveTime, f: impl Fn(f64, f64) -> C64) -> Vec<C64> {
        let cas = &self.cascades[c];
        let dk = 2.0 * std::f64::consts::PI / cas.l;
        let mut out = vec![C64::default(); N * N];
        for (idx, o) in out.iter_mut().enumerate() {
            let h = cas.h0[idx];
            if h.re == 0.0 && h.im == 0.0 {
                continue;
            }
            let (ix, iy) = ((idx % N) as i32, (idx / N) as i32);
            let mx = if ix >= N as i32 / 2 { ix - N as i32 } else { ix };
            let my = if iy >= N as i32 / 2 { iy - N as i32 } else { iy };
            let ph = -2.0 * std::f64::consts::PI * t.cycles(cas.n_omega[idx]);
            let e = C64 { re: ph.cos(), im: ph.sin() };
            *o = h.mul(e).mul(f(mx as f64 * dk, my as f64 * dk));
        }
        out
    }

    /// Elevation only (cheaper, for time series).
    pub fn eta(&self, c: usize, t: WaveTime) -> Vec<f64> {
        let mut s = self.spectrum_at(c, t, |_, _| C64 { re: 1.0, im: 0.0 });
        ifft2(&mut s);
        s.iter().map(|z| z.re).collect()
    }

    pub fn grid(&self, c: usize, t: WaveTime) -> CascadeGrid {
        let mut e = self.spectrum_at(c, t, |_, _| C64 { re: 1.0, im: 0.0 });
        let mut sx = self.spectrum_at(c, t, |kx, _| C64 { re: 0.0, im: kx });
        let mut sy = self.spectrum_at(c, t, |_, ky| C64 { re: 0.0, im: ky });
        ifft2(&mut e);
        ifft2(&mut sx);
        ifft2(&mut sy);
        CascadeGrid {
            l: self.cascades[c].l,
            eta: e.iter().map(|z| z.re).collect(),
            sx: sx.iter().map(|z| z.re).collect(),
            sy: sy.iter().map(|z| z.re).collect(),
        }
    }
}

/// Bilinear periodic sample of a cascade grid at world position (x east, y north, m).
pub fn sample(grid: &[f64], l: f64, x: f64, y: f64) -> f64 {
    let u = (x / l * N as f64).rem_euclid(N as f64);
    let v = (y / l * N as f64).rem_euclid(N as f64);
    let (i0, j0) = (u.floor() as usize % N, v.floor() as usize % N);
    let (fu, fv) = (u - u.floor(), v - v.floor());
    let (i1, j1) = ((i0 + 1) % N, (j0 + 1) % N);
    let g = |i: usize, j: usize| grid[j * N + i];
    (g(i0, j0) * (1.0 - fu) + g(i1, j0) * fu) * (1.0 - fv) + (g(i0, j1) * (1.0 - fu) + g(i1, j1) * fu) * fv
}

/// In-place radix-2 complex FFT of length n (power of two), e^{+i} (inverse, unscaled).
pub fn fft1(a: &mut [C64], inverse: bool) {
    let n = a.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            a.swap(i, j);
        }
    }
    let sign = if inverse { 1.0 } else { -1.0 };
    let mut len = 2;
    while len <= n {
        let ang = sign * 2.0 * std::f64::consts::PI / len as f64;
        for start in (0..n).step_by(len) {
            for k in 0..len / 2 {
                let w = C64 { re: (ang * k as f64).cos(), im: (ang * k as f64).sin() };
                let u = a[start + k];
                let v = a[start + k + len / 2].mul(w);
                a[start + k] = C64 { re: u.re + v.re, im: u.im + v.im };
                a[start + k + len / 2] = C64 { re: u.re - v.re, im: u.im - v.im };
            }
        }
        len <<= 1;
    }
}

/// Unscaled 2D inverse DFT of an N x N grid: out(j) = sum_m a(m) e^{+2 pi i m j / N}.
pub fn ifft2(a: &mut [C64]) {
    for row in a.chunks_mut(N) {
        fft1(row, true);
    }
    let mut col = vec![C64::default(); N];
    for i in 0..N {
        for j in 0..N {
            col[j] = a[j * N + i];
        }
        fft1(&mut col, true);
        for j in 0..N {
            a[j * N + i] = col[j];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deep(u10: f64, x: f64) -> WaveInput {
        WaveInput { u10, wind_dir: 0.3, fetch_m: x, depth_m: f64::INFINITY, body: 0 }
    }

    #[test]
    fn fft_matches_dft() {
        let mut a: Vec<C64> = (0..16).map(|i| C64 { re: (i as f64 * 0.7).sin(), im: i as f64 * 0.1 }).collect();
        let b = a.clone();
        fft1(&mut a, true);
        for (j, z) in a.iter().enumerate() {
            let mut s = C64::default();
            for (m, x) in b.iter().enumerate() {
                let ph = 2.0 * std::f64::consts::PI * (m * j) as f64 / 16.0;
                s.re += x.re * ph.cos() - x.im * ph.sin();
                s.im += x.re * ph.sin() + x.im * ph.cos();
            }
            assert!((s.re - z.re).abs() < 1e-9 && (s.im - z.im).abs() < 1e-9);
        }
    }

    #[test]
    fn short_fetch_tarn_produces_finite_modes() {
        // Twin Peaks cirques. The body table clamps missing fetch to 1 m,
        // explicit wave fitting to 10 m. The ramp budget can be infeasible.
        let u = 2.7;
        let mut s = Spectrum::fit(WaveInput { depth_m: 10.0, ..deep(u, 10.0) });
        let cm = stw_ocean::brdf::slope_variance_total([u as f32, 0.0], 0.0);
        let factor = crate::wind::fetch_factor(u, 1.0);
        assert!(!s.set_budget([cm[0] as f64 * factor, cm[1] as f64 * factor]));
        assert_eq!([s.du, s.dc], [-1.0; 2]);
        let field = WaveField::new(s);
        for (i, total) in cm[..2].iter().enumerate() {
            let resolved: f64 = (0..3).map(|c| field.sampled_slope_var(c)[i]).sum();
            assert!(resolved > 0.0 && resolved <= *total as f64 * factor, "component {i} variance {resolved}");
        }
    }

    /// Every wind and fetch a body row can ask for (0 m measured fetch included, as at the
    /// Twin Peaks tarns, which once reported NaN) gives finite modes inside the budget.
    #[test]
    fn slope_variance_is_finite_from_zero_fetch_up() {
        for u in [0.5, 0.9, 1.4, 2.7, 6.0, 12.0] {
            for measured in [0.0f64, 3.0, 72.0, 5e4] {
                for depth_m in [0.5, 10.0] {
                    let mut s = Spectrum::fit(WaveInput { depth_m, ..deep(u, measured.max(10.0)) });
                    let cm = stw_ocean::brdf::slope_variance_total([u as f32, 0.0], 0.0);
                    let f = crate::wind::fetch_factor(u, measured.max(1.0)) * crate::wind::calm(u);
                    s.set_budget([cm[0] as f64 * f, cm[1] as f64 * f]);
                    let field = WaveField::new(s);
                    for (i, &m) in cm.iter().enumerate().take(2) {
                        let v: f64 = (0..3).map(|c| field.sampled_slope_var(c)[i]).sum();
                        assert!(v.is_finite() && v >= 0.0 && v <= m as f64 * f * 1.02, "{u} m/s, {measured} m, {depth_m} m deep: {v}");
                    }
                }
            }
        }
    }

    #[test]
    fn spectrum_fits_laws() {
        for &(u, x) in &[(5.0, 1e3), (10.0, 1e4), (10.0, 5e4)] {
            let s = Spectrum::fit(deep(u, x));
            let (hs, tp) = hasselmann73(u, x);
            let e = s.variance_band(1e-4, 1e5);
            assert!(((4.0 * e.sqrt()) / hs - 1.0).abs() < 1e-3, "{u} {x}: {} vs {hs}", 4.0 * e.sqrt());
            assert!((s.omega_peak_deep() * tp / (2.0 * std::f64::consts::PI) - 1.0).abs() < 1e-3);
        }
    }

    #[test]
    fn spreading_normalized() {
        let s = Spectrum::fit(deep(10.0, 1e4));
        for &k in &[s.kp * 0.7, s.kp, s.kp * 3.0, s.kp * 30.0] {
            let n = 3600;
            let sum: f64 = (0..n)
                .map(|i| s.spreading(k, -std::f64::consts::PI + (i as f64 + 0.5) * 2.0 * std::f64::consts::PI / n as f64))
                .sum::<f64>()
                * 2.0 * std::f64::consts::PI / n as f64;
            assert!((sum - 1.0).abs() < 1e-3, "k {k}: {sum}");
        }
    }

    #[test]
    fn time_reduction_exact() {
        // One period later is the same field; reduction never loses whole seconds.
        let t = 836_000_000_000_000i64 + 123_456_789;
        let a = WaveTime::from_ticks(t);
        let b = WaveTime::from_ticks(t + PERIOD_S as i64 * 1_000_000);
        assert_eq!(a, b);
        assert_eq!(a.cycles(1), WaveTime::from_ticks(t).cycles(1));
        assert!((WaveTime { secs: 1024, frac: 0.0 }.cycles(3) - 0.5).abs() < 1e-15);
    }

    #[test]
    fn sampled_slope_var_matches_bilinear() {
        let f = WaveField::new(Spectrum::fit(deep(5.0, 1e3)));
        let t = WaveTime::from_ticks(836_000_000_123_456);
        for c in 0..3 {
            let g = f.grid(c, t);
            let (mut sum, mut n) = (0.0, 0usize);
            let mut h = 0x9e37_79b9_7f4a_7c15u64;
            let mut rnd = || {
                h ^= h << 13;
                h ^= h >> 7;
                h ^= h << 17;
                (h >> 11) as f64 / (1u64 << 53) as f64
            };
            for _ in 0..200_000 {
                let (x, y) = (rnd() * g.l, rnd() * g.l);
                let (a, b) = (sample(&g.sx, g.l, x, y), sample(&g.sy, g.l, x, y));
                sum += a * a + b * b;
                n += 1;
            }
            let (s, full) = (f.sampled_slope_var(c), f.slope_var(c));
            let (want, got) = (s[0] + s[1], sum / n as f64);
            assert!((got / want - 1.0).abs() < 0.03, "cascade {c}: sampled {got} vs predicted {want} (unfiltered {})", full[0] + full[1]);
        }
    }

    #[test]
    fn field_is_deterministic() {
        let f = WaveField::new(Spectrum::fit(deep(5.0, 1e3)));
        let g = WaveField::new(Spectrum::fit(deep(5.0, 1e3)));
        let t = WaveTime::from_ticks(836_000_000_123_456);
        let (a, b) = (f.eta(0, t), g.eta(0, t));
        assert_eq!(a, b);
    }

    /// The tile length places every crest. When it followed the wind exactly, all waves jumped
    /// each time the wind table advanced (every 6 minutes of world time).
    #[test]
    fn crests_stay_put_while_the_wind_changes() {
        for (key, fetch) in [("gsl", 20_000.0), ("utah", 8_000.0), ("tarns", 200.0)] {
            let tiles: Vec<f64> = (0..240)
                .filter_map(|i| {
                    let (u, _) = crate::wind::june_wind(key, i as f64 / 10.0);
                    let u = u * crate::wind::shelter(key);
                    (u >= 0.5).then(|| Spectrum::fit(deep(u, fetch)).tile_lengths()[0])
                })
                .collect();
            let jumps = tiles.windows(2).filter(|w| (w[1] / w[0] - 1.0).abs() > 1e-9).count();
            eprintln!("{key}: tile changes {jumps} times in {} wind steps, {:.1} to {:.1} m", tiles.len(), tiles.iter().copied().fold(f64::MAX, f64::min), tiles.iter().copied().fold(0.0, f64::max));
            assert!(jumps <= 12, "{key}: the waves jump {jumps} times a day");
        }
    }
}
