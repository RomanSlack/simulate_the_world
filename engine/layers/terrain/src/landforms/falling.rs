//! Keeps channels falling under any blend of landforms (bind-drainage). Measured in
//! `docs/research/landforms/drainage.md`; the same rule is `keep_falling` in `tools/drainage.py`.
//!
//! A wave of height a and length l along a channel of slope S dams it when 2 pi a / l > S. So where
//! water collects, heights are bent softly under 2 S + 0.05 m: 2 m is l / 2 pi for l of about 12 m.
//! It bounds how high a dam can get. It does not promise there is none.
#[cfg(not(feature = "in_crate"))]
#[path = "site.rs"]
mod site;
use site::Site;

/// No channel below the first contributing area, a channel from the second on, m2.
const CHANNEL: [f32; 2] = [3e3, 1e4];

/// `h` is the blend's raw height, m. Call it before the mean of the level-18 cell is taken out.
/// Needs `Site::area` of the real drainage: at a constant 1000 m2 it does nothing.
pub fn keep_falling(h: f32, s: &Site) -> f32 {
    if s.area <= CHANNEL[0] { return h; }
    let t = ((s.area / CHANNEL[0]).ln() / (CHANNEL[1] / CHANNEL[0]).ln()).min(1.0);
    let c = t * t * (3.0 - 2.0 * t);
    let q = h / (2.0 * s.slope() + 0.05);
    h * (1.0 - c + c / (1.0 + q * q).sqrt())
}

#[cfg(test)]
mod tests {
    use super::*;
    use site::Ground;

    /// Most that water must rise along a channel 128 m long with a wave of `a` m every 12 m on it.
    fn rise(a: f32, slope: f32, on: bool) -> f32 {
        let (mut low, mut most) = (f32::MAX, 0.0f32);
        for k in 0..512 {
            let x = k as f32 * 0.25;
            let s = Site { area: 2e4, ..Site::flat(x.into(), 0.0, [-slope, 0.0], Ground::Colluvium) };
            let h = a * (x * std::f32::consts::TAU / 12.0).sin();
            let z = (if on { keep_falling(h, &s) } else { h }) - slope * x;
            low = low.min(z);
            most = most.max(z - low);
        }
        most
    }
    #[test]
    fn a_dam_gets_lower_and_stays_bounded() {
        for slope in [0.05, 0.2, 0.6, 1.0] {
            let (before, after) = (rise(2.5, slope, false), rise(2.5, slope, true));
            assert!(after < 0.7 * before && after < 4.0 * slope + 0.1, "{slope}: {before} to {after}");
        }
    }
    #[test]
    fn hillsides_keep_their_relief_and_the_change_is_gradual() {
        let at = |area: f32| keep_falling(1.5, &Site { area, ..Site::flat(0.0, 0.0, [0.3, 0.0], Ground::Colluvium) });
        assert_eq!(at(3000.0), 1.5);
        assert!((at(1e4) - at(1e6)).abs() < 1e-6);
        for k in 0..200 { let a = 2900.0 + 40.0 * k as f32; assert!((at(a + 40.0) - at(a)).abs() < 0.02 && at(a + 40.0) <= at(a)); }
    }
}
