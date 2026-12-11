//! Human-eye observer: adaptation over time, rod and cone vision, acuity, glare, and
//! the mapping of world luminance to a display's real luminance range.
//!
//! Every function is a pure function of its inputs; the time-varying part lives in
//! [`EyeState`], which the bench fixes per golden frame (README, "Determinism").

/// Light-adaptation time constant of cones, s (Krawczyk, Myszkowski and Seidel 2005,
/// who also use it for dark adaptation; here it is only the fast neural part).
pub const TAU_CONE_S: f64 = 0.1;
/// Light-adaptation time constant of rods, s (same source).
pub const TAU_ROD_S: f64 = 0.4;
/// Cone photopigment regeneration time constant, s (commonly quoted 100 to 120 s;
/// UNVERIFIED, no primary source found yet).
pub const TAU_CONE_PIGMENT_S: f64 = 110.0;
/// Rod recovery after a bleach, log10 units per second: the "S2" slope of 0.24 log10
/// units per minute (Lamb and Pugh 2004, Prog. Retin. Eye Res. 23:307; 2006, IOVS 47:5138).
pub const ROD_RECOVERY_LOG_PER_S: f64 = 0.24 / 60.0;
/// Lowest adaptation luminance cones reach, log10 cd/m^2 (the CIE 191 mesopic floor,
/// 0.005 cd/m^2, used as the cone plateau).
pub const CONE_FLOOR_LOG: f64 = -2.3;
/// Highest rod limit a bright bleach leaves, log10 cd/m^2. Not a measured rod
/// property: fitted so the rod-cone break after daylight falls at about 12 min, as after
/// the brightest pre-adaptation of Hecht, Haig and Chase 1937 (12 to 13 min; dimmer
/// pre-adaptation breaks earlier, which this model reproduces through the bleach margin).
pub const ROD_START_LOG: f64 = 0.6;
/// Lowest adaptation luminance, log10 cd/m^2 (absolute threshold region).
pub const ABSOLUTE_FLOOR_LOG: f64 = -6.0;
/// A scene that drops by less than this many log10 units below the light the eye was
/// in is handled by fast (neural) adaptation alone; larger drops wait for pigment
/// regeneration. Free parameter (UNVERIFIED), to be fitted to dark-adaptation data.
pub const BLEACH_MARGIN_LOG: f64 = 2.0;

/// Rod share of vision for a luminance (cd/m^2): sigma = 0.04 / (0.04 + L)
/// (Hunt 1995, as used by Krawczyk et al. 2005). 0.5 at 0.04 cd/m^2, 0.89 at 0.005,
/// 0.01 at 4.
pub fn rod_share(luminance: f64) -> f64 {
    0.04 / (0.04 + luminance.max(0.0))
}

/// Highest resolvable spatial frequency (cycles/deg) at adaptation luminance L
/// (Larson, Rushmeier and Piatko 1997, eq. 15, a fit to Shlaer 1937):
/// 17.25 atan(1.4 log10 L + 0.35) + 25.72.
pub fn acuity_cpd(adapt_luminance: f64) -> f64 {
    17.25 * (1.4 * adapt_luminance.max(1e-9).log10() + 0.35).atan() + 25.72
}

/// Gaussian blur sigma (degrees) whose MTF falls to 5% at the acuity limit.
pub fn acuity_sigma_deg(adapt_luminance: f64) -> f64 {
    (20f64.ln() / (2.0 * std::f64::consts::PI.powi(2))).sqrt() / acuity_cpd(adapt_luminance)
}

/// CIE general disability glare equation (Vos and van den Berg 1999, CIE 146:2002):
/// veiling luminance per unit illuminance at the eye, (cd/m^2)/lx = sr^-1, at angle
/// `theta_deg` from a glare source, for age `age` and eye pigmentation `p` (0 dark to
/// 1 light blue). Valid from 0.1 to 100 deg; clamped to that range.
pub fn glare_psf(theta_deg: f64, age: f64, p: f64) -> f64 {
    let t = theta_deg.clamp(0.1, 100.0);
    10.0 / t.powi(3) + (5.0 / (t * t) + 0.1 * p / t) * (1.0 + (age / 62.5).powi(4)) + 0.0025 * p
}

/// Photopic threshold (cd/m^2) at adaptation luminance `la` (cd/m^2): Ferwerda,
/// Pattanaik, Shirley and Greenberg 1996, fit to Blackwell's data. Constants as
/// reproduced in later literature; UNVERIFIED against the original PDF (unreachable
/// 2026-12-10), checked by task camera-optics-0004.
pub fn tvi_photopic(la: f64) -> f64 {
    let x = la.max(1e-12).log10();
    let lt = if x <= -2.6 {
        -0.72
    } else if x >= 1.9 {
        x - 1.255
    } else {
        (0.249 * x + 0.65).powf(2.7) - 0.72
    };
    10f64.powf(lt)
}

/// Scotopic threshold (scotopic cd/m^2) at scotopic adaptation luminance `la_s`
/// (Ferwerda et al. 1996, fit to Hecht's rod data; same caveat as [`tvi_photopic`]).
pub fn tvi_scotopic(la_s: f64) -> f64 {
    let x = la_s.max(1e-12).log10();
    let lt = if x <= -3.94 {
        -2.86
    } else if x >= -1.44 {
        x - 0.395
    } else {
        (0.405 * x + 1.6).powf(2.18) - 2.86
    };
    10f64.powf(lt)
}

/// Ferwerda et al. 1996 display scale factors (m_cone, m_rod): world threshold at the
/// eye's adaptation maps to the display threshold at the display adaptation, for
/// cones (photopic) and rods (scotopic adaptation = photopic times the D65 S/P ratio).
pub fn ferwerda_scales(display_adapt: f64, world_adapt: f64) -> (f64, f64) {
    let td = tvi_photopic(display_adapt);
    (td / tvi_photopic(world_adapt), td / tvi_scotopic(world_adapt * crate::photometry::SP_RATIO_D65))
}

/// Ward 1994 contrast-preserving scale factor from world adaptation luminance to
/// display adaptation luminance (both cd/m^2): m = ((1.219 + L_da^0.4) / (1.219 + L_wa^0.4))^2.5.
pub fn ward_scale(display_adapt: f64, world_adapt: f64) -> f64 {
    ((1.219 + display_adapt.powf(0.4)) / (1.219 + world_adapt.max(1e-9).powf(0.4))).powf(2.5)
}

/// Time-varying adaptation state. Plain data: serialise it to pin a golden frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EyeState {
    /// Neural adaptation level, log10 cd/m^2: what the display mapping uses.
    pub adapt_log: f64,
    /// Cone pigment limit, log10 cd/m^2: the eye cannot adapt below this yet.
    pub cone_limit_log: f64,
    /// Rod pigment limit, log10 cd/m^2.
    pub rod_limit_log: f64,
}

impl EyeState {
    /// Fully adapted to a steady luminance (cd/m^2), as after a long time in it.
    pub fn steady(luminance: f64) -> Self {
        let l = luminance.max(1e-9).log10().max(ABSOLUTE_FLOOR_LOG);
        Self { adapt_log: l, cone_limit_log: (l - BLEACH_MARGIN_LOG).max(CONE_FLOOR_LOG), rod_limit_log: (l - BLEACH_MARGIN_LOG).clamp(ABSOLUTE_FLOOR_LOG, ROD_START_LOG) }
    }

    /// Adaptation luminance, cd/m^2.
    pub fn adapt_luminance(&self) -> f64 {
        10f64.powf(self.adapt_log)
    }

    /// Lowest level the eye can currently adapt to. Rods set it only once their limit
    /// is below the cone floor (they cannot beat cones in photopic light).
    pub fn limit_log(&self) -> f64 {
        if self.rod_determined() { self.rod_limit_log } else { self.cone_limit_log }
    }

    /// True when rods, not cones, limit sensitivity (after the rod-cone break).
    pub fn rod_determined(&self) -> bool {
        self.rod_limit_log < CONE_FLOOR_LOG && self.rod_limit_log < self.cone_limit_log
    }

    /// Advances by `dt_s` seconds of simulation time while looking at a scene whose
    /// metered luminance is `target` (cd/m^2). Uses simulation time, never wall clock.
    pub fn step(&mut self, target: f64, dt_s: f64) {
        let tl = target.max(1e-9).log10().max(ABSOLUTE_FLOOR_LOG);
        // Pigment limits: bleaching raises them quickly; regeneration lowers them slowly.
        let bleach = tl - BLEACH_MARGIN_LOG;
        let up = 1.0 - (-dt_s / TAU_ROD_S).exp();
        if bleach > self.cone_limit_log {
            self.cone_limit_log += (bleach - self.cone_limit_log) * up;
        } else {
            let goal = bleach.max(CONE_FLOOR_LOG);
            self.cone_limit_log = goal + (self.cone_limit_log - goal) * (-dt_s / TAU_CONE_PIGMENT_S).exp();
        }
        let rod_bleach = bleach.min(ROD_START_LOG);
        if rod_bleach > self.rod_limit_log {
            self.rod_limit_log += (rod_bleach - self.rod_limit_log) * up;
        } else {
            self.rod_limit_log = (self.rod_limit_log - ROD_RECOVERY_LOG_PER_S * dt_s).max(rod_bleach.max(ABSOLUTE_FLOOR_LOG));
        }
        // Neural adaptation follows the target, but not below the pigment limit.
        let goal = tl.max(self.limit_log());
        let sigma = rod_share(10f64.powf(self.adapt_log));
        let tau = sigma * TAU_ROD_S + (1.0 - sigma) * TAU_CONE_S;
        self.adapt_log = goal + (self.adapt_log - goal) * (-dt_s / tau).exp();
    }
}

/// Display the eye observer maps onto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    /// Peak white luminance, cd/m^2 (typical office SDR monitor about 200 to 300).
    pub peak_cd_m2: f64,
}

impl Display {
    /// Display adaptation luminance: half the peak (Ward 1994; Ferwerda et al. 1996).
    pub fn adapt_luminance(&self) -> f64 {
        0.5 * self.peak_cd_m2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acuity_matches_known_points() {
        // Daylight acuity near 50 cpd (about 0.6 arcmin), scotopic under 3 cpd.
        assert!((acuity_cpd(100.0) - 47.5).abs() < 1.0);
        assert!(acuity_cpd(1e-4) < 3.0);
    }

    #[test]
    fn glare_falls_with_angle_and_rises_with_age() {
        assert!(glare_psf(1.0, 25.0, 0.5) > glare_psf(10.0, 25.0, 0.5) * 50.0);
        assert!(glare_psf(10.0, 70.0, 0.5) > glare_psf(10.0, 25.0, 0.5) * 1.5);
    }

    #[test]
    fn threshold_models_are_continuous_and_weber_in_daylight() {
        for f in [tvi_photopic as fn(f64) -> f64, tvi_scotopic] {
            let mut prev = f(1e-7);
            let mut x = -7.0;
            while x < 5.0 {
                x += 0.01;
                let v = f(10f64.powf(x));
                // The published scotopic fit has a 0.012 log step at 1e-1.44.
                assert!(v >= prev * 0.97 && v / prev < 1.1, "jump at 1e{x}");
                prev = v;
            }
        }
        // Weber's law in daylight: threshold proportional to adaptation (about 5.6%).
        assert!((tvi_photopic(1000.0) / 1000.0 - 10f64.powf(-1.255)).abs() < 1e-12);
    }

    #[test]
    fn small_drops_adapt_in_seconds() {
        let mut e = EyeState::steady(1000.0);
        for _ in 0..200 {
            e.step(100.0, 0.01); // 2 s in shade one log unit darker
        }
        assert!((e.adapt_log - 2.0).abs() < 0.05, "{e:?}");
    }

    /// Dark adaptation after a full bleach: rod-cone break and time to approach the
    /// dark-sky level. README metric `optics.dark_adaptation_err`.
    #[test]
    fn dark_adaptation_landmarks() {
        let mut e = EyeState::steady(5000.0);
        let dark = 1.7e-4; // moonless natural night sky (celestial README)
        let (mut t, mut brk, mut reach) = (0.0, None, None);
        while t < 3600.0 {
            e.step(dark, 1.0);
            t += 1.0;
            if brk.is_none() && e.rod_determined() {
                brk = Some(t / 60.0);
            }
            if reach.is_none() && e.adapt_log < dark.log10() + 0.1 {
                reach = Some(t / 60.0);
            }
        }
        let (brk, reach) = (brk.unwrap(), reach.unwrap());
        println!("rod-cone break {brk:.1} min; within 0.1 log of the dark sky after {reach:.1} min");
        assert!((11.0..=13.5).contains(&brk), "rod-cone break at {brk} min");
        assert!(reach > 10.0, "dark adaptation too fast: {reach} min");
    }
}
