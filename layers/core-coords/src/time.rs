//! Simulation time (`core-coords-0006`, Precision model point 7).
//!
//! [`SimTime`] is an i64 count of microseconds since J2000.0 TT
//! (2000-01-01 12:00:00 TT, JD 2451545.0 TT), +-292,271 years. Fixed-step
//! simulations advance by [`FIXED_STEP_US`] ticks, so replays are exact.
//!
//! The GPU never sees absolute time. It receives `t_rel`, f32 seconds since a
//! [`TimeAnchor`] that is rebased every [`REBASE_US`] (2048 s, so `t_rel` stays
//! below 2^11 s and its f32 spacing at or below 2^-13 s = 0.122 ms), and
//! per-phenomenon phases reduced exactly on the CPU ([`SimTime::phase`]).
//! Because a rebase restarts `t_rel` at 0, GPU code may use `t_rel` only for
//! differences within a frame (motion, ages) and never for periodic motion;
//! periodic motion uses phases.
//!
//! Conversion to UT1 and Earth rotation belong to `celestial`; only TT here.

/// Microseconds per second.
pub const US_PER_S: i64 = 1_000_000;
/// Microseconds per day (86,400 SI seconds; TT has no leap seconds).
pub const US_PER_DAY: i64 = 86_400 * US_PER_S;
/// One fixed simulation step: 10 ms.
pub const FIXED_STEP_US: i64 = 10_000;
/// Julian date of J2000.0 (TT).
pub const JD_J2000: f64 = 2_451_545.0;
/// Longest time between `t_rel` rebases: 2^11 s (34 min 8 s).
pub const REBASE_US: i64 = 2048 * US_PER_S;

/// Simulation time: microseconds since J2000.0 TT.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SimTime(pub i64);

impl SimTime {
    pub const J2000: SimTime = SimTime(0);

    pub fn from_days(days: i64) -> Self {
        SimTime(days * US_PER_DAY)
    }

    /// `n` fixed steps later.
    pub fn step(self, n: i64) -> Self {
        SimTime(self.0 + n * FIXED_STEP_US)
    }

    /// Julian date (TT). One f64 near 2.45e6 days resolves about 40 µs; use
    /// [`SimTime::as_jd_tt_split`] when that matters.
    pub fn as_jd_tt(self) -> f64 {
        let (day, frac) = self.as_jd_tt_split();
        day + frac
    }

    /// Julian date (TT) as (whole days counted from J2000.0 noon, plus
    /// JD_J2000; fraction of a day in [0, 1)). Both parts exact to f64.
    pub fn as_jd_tt_split(self) -> (f64, f64) {
        let d = self.0.div_euclid(US_PER_DAY);
        let r = self.0.rem_euclid(US_PER_DAY);
        (JD_J2000 + d as f64, r as f64 / US_PER_DAY as f64)
    }

    /// Phase in [0, 1] of a phenomenon with period `period_us` (whole
    /// microseconds, > 0), zero at J2000.0: `(ticks mod period) / period`,
    /// reduced exactly in integers, divided in f64 and rounded once to f32
    /// (error at most 6e-8 cycles at any time; 1.0 is the same as 0.0).
    pub fn phase(self, period_us: i64) -> f32 {
        assert!(period_us > 0);
        (self.0.rem_euclid(period_us) as f64 / period_us as f64) as f32
    }

    /// Phase for a period that is not a whole number of microseconds,
    /// `period = num / den` µs (for example a tropical year known to 0.1 µs):
    /// `(ticks den mod num) / num`, exact in i128.
    pub fn phase_rational(self, num: i64, den: i64) -> f32 {
        assert!(num > 0 && den > 0);
        let r = (self.0 as i128 * den as i128).rem_euclid(num as i128);
        (r as f64 / num as f64) as f32
    }
}

/// Origin of the GPU's relative time `t_rel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimeAnchor {
    pub origin: SimTime,
}

impl TimeAnchor {
    pub fn new(origin: SimTime) -> Self {
        TimeAnchor { origin }
    }

    /// f32 seconds since the anchor, formed exactly in integers and f64 and
    /// rounded once.
    pub fn t_rel(&self, now: SimTime) -> f32 {
        ((now.0 - self.origin.0) as f64 / US_PER_S as f64) as f32
    }

    /// Rebases to `now` when `now` is [`REBASE_US`] or more past the origin
    /// (or before it). Returns true if it rebased; the caller must then treat
    /// `t_rel` as discontinuous for this frame.
    pub fn update(&mut self, now: SimTime) -> bool {
        let d = now.0 - self.origin.0;
        if !(0..REBASE_US).contains(&d) {
            self.origin = now;
            true
        } else {
            false
        }
    }
}

/// GPU-portable fixed-step determinism probe (`core-coords-0006`).
///
/// A state that a simulation built on [`SimTime`] would carry: the tick count,
/// exact phase residues for four periods (0.01 s, 3.333333 s, 10 min,
/// 66.7 min), the phases as 32-bit fixed point, and four f32 oscillators driven
/// by those phases, advanced with additions and multiplications only (no
/// division, no transcendentals). Each step mixes every word into a 32-bit
/// FNV-1a hash. `shaders/time_determinism.slang` runs the same loop on a GPU.
///
/// Measured: the CPU (two runs, two processes) and llvmpipe agree bit for
/// bit. The RTX 4070 SUPER agrees on every integer word but not on the f32
/// oscillators: its results equal the CPU computing `v DAMP + fx` as a fused
/// multiply-add (Slang emits `NoContraction`, which does not survive the
/// naga path to the driver) with subnormals flushed to zero (the 0.01 s
/// oscillator decays into subnormals). GPU f32 state is therefore not
/// replayable bit for bit; replayable state must be integer or CPU-owned.
pub mod determinism {
    use super::SimTime;

    pub const PERIODS_US: [u32; 4] = [10_000, 3_333_333, 600_000_000, 4_000_000_000];
    const C1: f32 = 0.001_953_125; // 2^-9
    const C2: f32 = 0.031_25; // 2^-5
    const DAMP: f32 = 1.0 - 1.0 / 4096.0; // exact in f32

    fn mix(h: u32, w: u32) -> u32 {
        (h ^ w).wrapping_mul(16_777_619)
    }

    /// 32-bit fixed-point phase `floor(r 2^32 / p)` for r < p < 2^32.
    pub fn phase_q32(r: u32, p: u32) -> u32 {
        ((r as u64) << 32).div_euclid(p as u64) as u32
    }

    /// Initial residues `start mod P` (what the CPU uploads to the GPU).
    pub fn residues(start: SimTime) -> [u32; 4] {
        PERIODS_US.map(|p| start.0.rem_euclid(p as i64) as u32)
    }

    /// Runs `steps` fixed steps from `start`; returns the final hash. The
    /// residues are recomputed from absolute ticks every step (the CPU's exact
    /// reduction), the GPU instead advances them incrementally; they must
    /// agree.
    pub fn run_cpu(start: SimTime, steps: u32) -> u32 {
        run_cpu_variant(start, steps, false)[0]
    }

    /// As [`run_cpu`]; `fused` evaluates `v DAMP + fx` as one fused
    /// multiply-add, which is what a GPU compiler does when it contracts
    /// (the other products are by powers of two and exact either way).
    /// Returns the same words as the shader: [hash, integer-only hash,
    /// x0, v0, ..., x3, v3 bits].
    pub fn run_cpu_variant(start: SimTime, steps: u32, fused: bool) -> [u32; 10] {
        let mut h: u32 = 2_166_136_261;
        let mut hi: u32 = 2_166_136_261;
        let mut x = [0.25f32; 4];
        let mut v = [0.0f32; 4];
        let mut t = start;
        for _ in 0..steps {
            t = t.step(1);
            h = mix(h, t.0 as u32);
            h = mix(h, (t.0 >> 32) as u32);
            hi = mix(mix(hi, t.0 as u32), (t.0 >> 32) as u32);
            for k in 0..4 {
                let p = PERIODS_US[k];
                let r = t.0.rem_euclid(p as i64) as u32;
                let q = phase_q32(r, p);
                // Forcing in [-0.5, 0.5): 24-bit phase, exact in f32.
                let f = (q >> 8) as f32 * (1.0 / 16_777_216.0) - 0.5;
                let fx = (f - x[k]) * C1;
                v[k] = if fused {
                    v[k].mul_add(DAMP, fx)
                } else {
                    v[k] * DAMP + fx
                };
                x[k] += v[k] * C2;
                h = mix(h, r);
                h = mix(h, q);
                hi = mix(mix(hi, r), q);
                h = mix(h, x[k].to_bits());
                h = mix(h, v[k].to_bits());
            }
        }
        let mut out = [0u32; 10];
        out[0] = h;
        out[1] = hi;
        for k in 0..4 {
            out[2 + 2 * k] = x[k].to_bits();
            out[3 + 2 * k] = v[k].to_bits();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jd_of_j2000_and_split() {
        assert_eq!(SimTime::J2000.as_jd_tt(), JD_J2000);
        let t = SimTime(-US_PER_DAY / 2); // 2000-01-01 00:00 TT
        assert_eq!(t.as_jd_tt_split(), (JD_J2000 - 1.0, 0.5));
        assert_eq!(t.as_jd_tt(), 2_451_544.5);
    }

    #[test]
    fn phase_is_exact_reduction() {
        let t = SimTime(1_234_567_890_123);
        assert!((t.phase(1_000_000) - 0.890_123).abs() < 1e-7);
        assert_eq!(SimTime(-1).phase(4), 0.75);
        // A rational period equal to an integer one gives the same phase.
        assert_eq!(t.phase_rational(3_000_000, 1), t.phase(3_000_000));
        assert_eq!(t.phase_rational(6_000_000, 2), t.phase(3_000_000));
    }

    #[test]
    fn t_rel_rebases_and_stays_fine() {
        let mut a = TimeAnchor::new(SimTime::from_days(-6_574_365)); // about 18,000 years ago
        let mut now = a.origin;
        let mut max_t = 0.0f32;
        let mut rebases = 0;
        for _ in 0..1_000_000 {
            now = now.step(1);
            if a.update(now) {
                rebases += 1;
            }
            let t = a.t_rel(now);
            max_t = max_t.max(t);
        }
        // 10^6 steps of 10 ms = 10,000 s: four rebases at 2048 s.
        assert_eq!(rebases, 4);
        assert!(max_t < 2048.0 && (max_t - 2047.99).abs() < 1e-3, "{max_t}");
        // f32 spacing just below 2048 s.
        let ulp = f32::from_bits(2047.99f32.to_bits() + 1) - 2047.99f32;
        assert!(ulp <= 1.23e-4, "{ulp}");
    }

    #[test]
    fn determinism_probe_is_stable() {
        let a = determinism::run_cpu(SimTime(123_456_789), 10_000);
        let b = determinism::run_cpu(SimTime(123_456_789), 10_000);
        assert_eq!(a, b);
        assert_ne!(a, determinism::run_cpu(SimTime(123_456_790), 10_000));
    }

    /// Golden replay hash: 10^6 fixed steps from 18,000 tropical years before
    /// J2000, recorded on the reference machine (x86-64, and identical on
    /// llvmpipe). Any other machine running this test checks bit identity.
    #[test]
    fn determinism_golden_hash() {
        let start = SimTime(-18_000 * 31_556_925_216);
        assert_eq!(determinism::run_cpu(start, 1_000_000), 0xed83_f2ab);
    }
}
