//! A plant changes from its near to its far form without a one-frame switch (proposed ADR 0148);
//! twin of `shaders/dissolve.slang`.

/// Width of one plant's change, as a share of the whole hand-over range.
pub const BAND: f32 = 0.25;

/// 0: only the far form, 1: only the near form. `u`: the plant's hash (0..1), `f`: share of the
/// plants in their near form at this distance.
pub fn progress(u: f32, f: f32) -> f32 {
    ((f * (1.0 + BAND) - u) / BAND).clamp(0.0, 1.0)
}

/// Share of the near form's elements drawn.
pub fn near(s: f32) -> f32 {
    (2.0 * s).min(1.0)
}

/// Phase of the far form's pixel pattern in a frame; it only moves where TAA averages it.
pub fn phase(frame: u64, taa: bool) -> f32 {
    if taa { (frame % 64) as f32 } else { 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_plant_is_whole_at_both_ends_and_moves_in_small_steps() {
        for k in 0..256 {
            let u = (k as f32 + 0.5) / 256.0;
            assert_eq!(progress(u, 0.0), 0.0);
            assert_eq!(progress(u, 1.0), 1.0);
            let mut last = 0.0;
            for i in 0..=100 {
                let s = progress(u, i as f32 / 100.0);
                assert!(s >= last && s - last <= 0.0501, "{u} {i}: {last} to {s}");
                last = s;
            }
        }
    }

    #[test]
    fn shader_has_the_same_band() {
        let src = include_str!("../shaders/dissolve.slang");
        let v: f32 = src.split("DISSOLVE_BAND = ").nth(1).unwrap().split(';').next().unwrap().parse().unwrap();
        assert_eq!(v, BAND);
    }
}
