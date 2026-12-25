//! Half-resolution shading with a guided upsample (ADR 0308): CPU twin of
//! `shaders/halfres.slang`, which explains the method. Layers include the shader file (render-core's
//! `shaders/` is on their include path) and test their use of it against these functions.

/// Key of a half texel that carries nothing: sky, or farther than half floats reach.
pub const KEY_NONE: f32 = 65504.0;
pub const DEPTH_SHARPNESS: f32 = 60.0;
/// Same group at another distance: receding ground has rows without any fitting sample.
pub const FLOOR_SAME: f32 = 1e-2;
/// Keeps a pixel without any sample of its group defined.
pub const FLOOR_OTHER: f32 = 1e-4;

/// Size of the half target of a `w` x `h` view.
pub fn half_size(w: u32, h: u32) -> [u32; 2] {
    [w.div_ceil(2), h.div_ceil(2)]
}

/// Pixel of `size` that half texel `h` is shaded on in `frame`: four frames visit all of 2 x 2.
pub fn pick(h: [u32; 2], frame: u32, size: [u32; 2]) -> [u32; 2] {
    let k = frame & 3;
    let o = [(k == 1 || k == 2) as u32, (k == 1 || k == 3) as u32];
    std::array::from_fn(|i| (2 * h[i] + o[i]).min(size[i] - 1))
}

/// View distance in metres, negative for the second group (plants).
pub fn key(view_m: f32, second: bool) -> f32 {
    match view_m {
        d if d.is_nan() || d >= KEY_NONE => KEY_NONE,
        d if second => -d,
        d => d,
    }
}

pub fn weight(own: f32, key: f32) -> f32 {
    if key == KEY_NONE {
        return 0.0;
    }
    if own * key <= 0.0 {
        return FLOOR_OTHER;
    }
    (1.0 - (key / own - 1.0).abs() * DEPTH_SHARPNESS).clamp(0.0, 1.0) + FLOOR_SAME
}

/// First half texel of the `taps` x `taps` window around full-size pixel `px`.
pub fn first(px: [i32; 2], taps: i32) -> [i32; 2] {
    px.map(|p| if taps & 1 == 0 { (p + (p & 1)) / 2 - taps / 2 } else { p / 2 - taps / 2 })
}

/// Value of `half` (rgb, key; `half_size` texels) at pixel `px` of a `size` view whose own key is `own`.
pub fn upsample(half: &[[f32; 4]], size: [u32; 2], px: [u32; 2], own: f32, taps: i32) -> [f32; 3] {
    let hs = half_size(size[0], size[1]).map(|v| v as i32);
    let f = first(px.map(|p| p as i32), taps);
    let (mut sum, mut ws) = ([0.0; 3], 0.0);
    for j in 0..taps * taps {
        let q = [(f[0] + j % taps).clamp(0, hs[0] - 1), (f[1] + j / taps).clamp(0, hs[1] - 1)];
        let t = half[(q[1] * hs[0] + q[0]) as usize];
        let w = weight(own, t[3]);
        for c in 0..3 {
            sum[c] += t[c] * w;
        }
        ws += w;
    }
    sum.map(|v| v / f32::max(ws, 1e-6))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: [u32; 2] = [32, 18];

    /// Shades `value` on the picked pixels of a view whose keys are `keys`, then upsamples it everywhere.
    fn round_trip(frame: u32, taps: i32, keys: impl Fn([u32; 2]) -> f32, value: impl Fn([u32; 2]) -> f32) -> Vec<f32> {
        let hs = half_size(SIZE[0], SIZE[1]);
        let half: Vec<[f32; 4]> = (0..hs[0] * hs[1])
            .map(|i| pick([i % hs[0], i / hs[0]], frame, SIZE))
            .map(|p| [value(p), 0.0, 0.0, keys(p)])
            .collect();
        (0..SIZE[0] * SIZE[1]).map(|i| [i % SIZE[0], i / SIZE[0]]).map(|p| upsample(&half, SIZE, p, keys(p), taps)[0]).collect()
    }

    #[test]
    fn four_frames_shade_every_pixel_once() {
        let hs = half_size(SIZE[0], SIZE[1]);
        let mut seen = vec![0; (SIZE[0] * SIZE[1]) as usize];
        for f in 0..4 {
            for i in 0..hs[0] * hs[1] {
                let p = pick([i % hs[0], i / hs[0]], f, SIZE);
                seen[(p[1] * SIZE[0] + p[0]) as usize] += 1;
            }
        }
        assert!(seen.iter().all(|&n| n == 1));
        // odd sizes stay inside the view
        assert_eq!(pick([2, 1], 1, [5, 3]), [4, 2]);
    }

    #[test]
    fn window_is_centred_on_the_pixel() {
        assert_eq!(first([8, 9], 4), [2, 3]); // half texels 2..=5 and 3..=6: pixels 4..=11 and 6..=13
        assert_eq!(first([8, 9], 2), [3, 4]);
        assert_eq!(first([8, 9], 3), [3, 3]);
        assert_eq!(first([0, 1], 4), [-2, -1]);
    }

    #[test]
    fn a_constant_comes_back_exactly() {
        for taps in 2..=4 {
            for v in round_trip(1, taps, |p| 5.0 + 0.01 * p[0] as f32, |_| 0.375) {
                assert!((v - 0.375).abs() < 1e-6, "{v}");
            }
        }
    }

    /// Near trunk at 5 m over a slope at 50 m, both wide enough to be sampled in every window.
    #[test]
    fn nothing_leaks_across_a_depth_edge() {
        for f in 0..4 {
            let near = |p: [u32; 2]| (10..14).contains(&p[0]);
            let out = round_trip(f, 4, |p| if near(p) { 5.0 } else { 50.0 }, |p| if near(p) { 1.0 } else { 0.0 });
            for (i, v) in out.iter().enumerate() {
                let want = near([i as u32 % SIZE[0], 0]) as u32 as f32;
                assert!((v - want).abs() < 0.02, "pixel {i}: {v}, wanted {want}");
            }
        }
    }

    /// Grass standing on ground at the same distance: only the group tells them apart.
    #[test]
    fn nothing_leaks_between_plants_and_ground() {
        for f in 0..4 {
            let plant = |p: [u32; 2]| p[0] % 8 < 4;
            let out = round_trip(f, 4, |p| key(20.0, plant(p)), |p| if plant(p) { 1.0 } else { 0.0 });
            for (i, v) in out.iter().enumerate() {
                let want = plant([i as u32 % SIZE[0], 0]) as u32 as f32;
                assert!((v - want).abs() < 0.02, "pixel {i}: {v}, wanted {want}");
            }
        }
    }

    /// Ground seen from 1.7 m, 80 m away: 3% farther per pixel row, so every second row has no
    /// sample at its own distance (found by rev-fast-core).
    #[test]
    fn receding_ground_does_not_mix_with_the_plants_on_it() {
        let plant = |p: [u32; 2]| p[0] % 4 < 2;
        let dist = |p: [u32; 2]| 1.7 / (0.02125 + 0.000646 * (p[1] as f32 - 9.0));
        for f in 0..4 {
            let out = round_trip(f, 4, |p| key(dist(p), plant(p)), |p| if plant(p) { 1.0 } else { 0.0 });
            for (i, v) in out.iter().enumerate() {
                let want = plant([i as u32 % SIZE[0], 0]) as u32 as f32;
                assert!((v - want).abs() < 0.04, "pixel {i}: {v}, wanted {want}");
            }
        }
    }

    #[test]
    fn sky_and_pixels_without_a_match_stay_defined() {
        assert_eq!(key(f32::INFINITY, true), KEY_NONE);
        assert_eq!(key(f32::NAN, false), KEY_NONE);
        assert_eq!(weight(5.0, KEY_NONE), 0.0);
        // a lone pixel at another distance falls back to the plain mean of its window
        let v = upsample(&[[0.5, 0.0, 0.0, 100.0]; 4], [4, 4], [1, 1], 2.0, 4);
        assert!((v[0] - 0.5).abs() < 1e-3, "{v:?}");
    }
}
