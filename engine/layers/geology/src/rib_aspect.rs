//! CPU twin of `shaders/rib_aspect.slang`: how much of the rock field's rock shows, by slope
//! direction, slope and height (ADR 0120, next step). `STW_RIB_ASPECT=1` turns it on.

pub const RIB_BASE: f32 = -0.623;
pub const RIB_SOUTH: f32 = 1.325;
pub const RIB_EAST: f32 = -0.391;
pub const RIB_STEEP: f32 = 0.583;
pub const RIB_HEIGHT: f32 = 0.217;
pub const RIB_SOUTH_STEEP: f32 = 7.586;
pub const RIB_LOW_M: f32 = 1728.0;
pub const RIB_HIGH_M: f32 = 2792.0;
pub const RIB_FADE_M: f32 = 200.0;

/// `STW_RIB_ASPECT=1`: the rock share follows the slope direction. Off by default (not yet seen).
pub fn on() -> bool {
    std::env::var("STW_RIB_ASPECT").is_ok_and(|v| v == "1")
}

/// `south`, `east`: the unit normal's horizontal parts; `steep`: sin(slope); `h`: ellipsoidal height (m).
pub fn rib_kept(south: f32, east: f32, steep: f32, h: f32) -> f32 {
    let s = steep - 0.6;
    let z = RIB_BASE
        + RIB_SOUTH * south
        + RIB_EAST * east
        + RIB_STEEP * s
        + RIB_HEIGHT * (h.clamp(RIB_LOW_M, RIB_HIGH_M) - 2280.0) / 1000.0
        + RIB_SOUTH_STEEP * south * s;
    let k = 1.0 / (1.0 + (-z).exp());
    let t = ((h - RIB_HIGH_M) / RIB_FADE_M).clamp(0.0, 1.0);
    k + (1.0 - k) * t * t * (3.0 - 2.0 * t)
}

/// The bed noise's level above which a share `kept` of a unit normal variable lies.
pub fn rib_cut(kept: f32) -> f32 {
    -(kept / (1.0 - kept).max(1e-4)).ln() / 1.702
}
