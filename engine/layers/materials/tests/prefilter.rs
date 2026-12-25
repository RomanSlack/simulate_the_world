//! ADR 0010 and rules 4 and 9 on the shared ground detail (`Material::eval`, the twin of
//! `materials.slang`'s `mat_eval`; `gpu_parity.rs` holds the two together).
//!
//! A pixel of footprint f shows a box mean of the ground, so whatever f is: the patch mean stays,
//! the spread over the patch only falls, relief that is not drawn is in the roughness, and a small
//! step or a slightly wider pixel, which swap a few percent of the ground, change it a little.

use glam::DVec3;
use stw_materials::{MatSample, Material};
use stw_procgen_core::noise3::LatticePoint3;

/// 1 mm to 100 m, four per decade.
fn footprints() -> impl Iterator<Item = f64> {
    (0..=20).map(|k| 10f64.powf(-3.0 + 0.25 * k as f64))
}

/// Ground near Mount Olympus: the tangent plane's origin and axes (ECEF).
fn plane() -> (DVec3, DVec3, DVec3, DVec3) {
    let up = DVec3::new(-0.2813, -0.7044, 0.6517).normalize();
    let e = DVec3::Z.cross(up).normalize();
    (DVec3::new(-1_797_500.0, -4_500_300.0, 4_134_700.0), e, up.cross(e), up)
}

fn at(m: &Material, p: [f64; 2], f: f64) -> MatSample {
    let (o, e, n, _) = plane();
    m.eval(&LatticePoint3::from_metres((o + e * p[0] + n * p[1]).to_array()), f as f32)
}

/// Points spread evenly over a patch of 4 km (R2 sequence), the same for every footprint.
fn patch(n: usize) -> impl Iterator<Item = [f64; 2]> + Clone {
    (0..n).map(|k| [0.754_877_666, 0.569_840_291].map(|g| (0.5 + g * k as f64).fract() * 4000.0))
}

fn mean_sd(v: &[f64]) -> (f64, f64) {
    let m = v.iter().sum::<f64>() / v.len() as f64;
    (m, (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / v.len() as f64).sqrt())
}

fn lum(s: &MatSample) -> f64 {
    0.2126 * s.ratio[0] as f64 + 0.7152 * s.ratio[1] as f64 + 0.0722 * s.ratio[2] as f64
}

const N: usize = 2048;

/// Rule 4 and rule 9: one mean from 1 mm to 100 m; the contrast falls and never rises, and is
/// there as long as the coarsest octave (32 m) is resolved.
#[test]
fn mean_holds_and_contrast_only_falls() {
    let m = Material::talus_regolith();
    let mut last = f64::MAX;
    for f in footprints() {
        let s: Vec<MatSample> = patch(N).map(|p| at(&m, p, f)).collect();
        for c in 0..3 {
            let (mean, _) = mean_sd(&s.iter().map(|x| x.ratio[c] as f64).collect::<Vec<_>>());
            assert!((mean - 1.0).abs() < 0.02, "footprint {f:.3} m, channel {c}: mean {mean:.4}");
        }
        let (_, sd) = mean_sd(&s.iter().map(lum).collect::<Vec<_>>());
        eprintln!("footprint {f:8.3} m: contrast {sd:.4}");
        assert!(sd <= last * 1.01, "footprint {f:.3} m: contrast rises from {last:.4} to {sd:.4}");
        assert!(f > 8.0 || sd > 0.05, "footprint {f:.3} m: flat, contrast {sd:.4}");
        last = sd;
    }
}

/// An octave finer than two footprints changes nothing at all but the roughness.
#[test]
fn octaves_finer_than_the_footprint_are_silent() {
    let m = Material::talus_regolith();
    for f in footprints() {
        let mut coarse = m.clone();
        for o in coarse.octaves.iter_mut().filter(|o| ((1u32 << o.w) as f64 / 256.0) < 2.0 * f) {
            (o.albedo_std, o.warm_std) = (9.0, 9.0); // would shout if it were heard
            o.slope_rms = 0.0;
        }
        for p in patch(256) {
            let (a, b) = (at(&m, p, f), at(&coarse, p, f));
            assert_eq!((a.ratio, a.slope, a.sigma2), (b.ratio, b.slope, b.sigma2), "footprint {f:.3} m at {p:?}");
        }
    }
}

/// Relief is either drawn or in the roughness: the total slope variance is one number. The hand-over
/// of coarse relief to the terrain mesh is switched off, since the mesh draws what is missing there.
#[test]
fn relief_not_drawn_is_in_the_roughness() {
    let mut m = Material::talus_regolith();
    m.relief_out = (1e9, 2e9);
    let up = plane().3;
    let want = m.octaves.iter().map(|o| (o.slope_rms as f64).powi(2)).sum::<f64>() + (m.base_rough as f64).powi(2);
    for f in footprints() {
        let s: Vec<MatSample> = patch(N).map(|p| at(&m, p, f)).collect();
        let drawn = s.iter().map(|x| {
            let g = DVec3::from_array(x.slope.map(|v| v as f64));
            (g - up * g.dot(up)).length_squared()
        });
        let total = drawn.sum::<f64>() / N as f64 + (s[0].rough as f64).powi(2);
        eprintln!("footprint {f:8.3} m: roughness {:.4} with the drawn relief {:.4} of {:.4}", s[0].rough, total.sqrt(), want.sqrt());
        assert!((total / want - 1.0).abs() < 0.01, "footprint {f:.3} m: slope variance {total:.4} of {want:.4}");
    }
}

/// 2% more footprint, or a step of a sixteenth of it, is hardly seen anywhere.
#[test]
fn no_jump_as_the_footprint_widens_or_slides() {
    let m = Material::talus_regolith();
    let base = mean_sd(&patch(N).map(|p| lum(&at(&m, p, 1e-3))).collect::<Vec<_>>()).1;
    let mut f = 1e-3;
    while f < 100.0 {
        for p in patch(16) {
            let a = at(&m, p, f);
            for (what, b) in [("wider", at(&m, p, 1.02 * f)), ("beside", at(&m, [p[0] + f / 16.0, p[1]], f))] {
                let d = (lum(&a) - lum(&b)).abs() / base;
                assert!(d < 0.15, "footprint {f:.4} m, {what}: {d:.3} of the contrast at {p:?}");
                assert!((a.rough - b.rough).abs() < 0.01, "footprint {f:.4} m, {what}: roughness {} to {}", a.rough, b.rough);
            }
        }
        f *= 1.02;
    }
}

/// A grazing pixel is a long strip. The shader widens the footprint by 1 / cos, up to 4 times
/// (`max(cosi, 0.25)`): the mean holds at every angle, and down to that limit (14 degrees over the
/// ground) no more contrast is drawn than the strip averages to.
#[test]
fn grazing_strips_are_not_sharper_than_their_mean() {
    let m = Material::talus_regolith();
    let w = 0.02;
    for cos in [1.0f64, 0.5, 0.25, 0.1] {
        let f = w / cos.max(0.25);
        let long = w / cos;
        let (mut drawn, mut strip) = (Vec::new(), Vec::new());
        for p in patch(300) {
            drawn.push(lum(&at(&m, p, f)));
            // the strip's mean, from pixels a fraction of its width
            let k = (2.0 * long / w).ceil() as usize;
            let mut t = 0.0;
            for i in 0..k {
                for j in [-0.25, 0.25] {
                    t += lum(&at(&m, [p[0] + ((i as f64 + 0.5) / k as f64 - 0.5) * long, p[1] + j * w], w / 2.0));
                }
            }
            strip.push(t / (2 * k) as f64);
        }
        let ((md, sd), (ms, ss)) = (mean_sd(&drawn), mean_sd(&strip));
        eprintln!("cos {cos}: drawn {md:.4} +- {sd:.4}, strip {ms:.4} +- {ss:.4}");
        assert!((md / ms - 1.0).abs() < 0.02, "cos {cos}: mean {md:.4}, strip {ms:.4}");
        assert!(cos < 0.25 || sd < 1.05 * ss, "cos {cos}: contrast {sd:.4}, strip {ss:.4}");
    }
}
