//! The painted ground detail as `detail_main` uses it: `mat_eval`'s ratio with the relief's Lambert
//! loss put back and the clamp. `prefilter.rs` holds the ratio alone; here it is the light, over
//! 100,000 planet-fixed points per footprint. The last three lines of `light` repeat the shader's.

use glam::DVec3;
use stw_materials::Material;
use stw_procgen_core::noise3::{LatticePoint3, split_metres};

fn light(m: &Material, foot: f32, sun_deg: f64) -> ([f64; 3], f64, f64) {
    let up = DVec3::new(-1_828_830.0, -4_604_470.0, 4_126_500.0).normalize();
    let (e, o) = (
        up.cross(DVec3::Z).normalize(),
        DVec3::new(-1_828_830.0, -4_604_470.0, 4_126_500.0),
    );
    let n = up.cross(e);
    let sun = up * sun_deg.to_radians().sin() + e * sun_deg.to_radians().cos();
    let (mut lit, mut col, mut rough) = ([0.0; 3], 0.0, 0.0);
    let count = 100_000;
    for i in 1..=count {
        let (a, b) = (
            (i as f64 * 0.754_877_666_246_693).fract(),
            (i as f64 * 0.569_840_290_998_053).fract(),
        );
        let (p, sub) = split_metres((o + e * (a * 4000.0) + n * (b * 4000.0)).to_array());
        let s = m.eval(
            &LatticePoint3 {
                p,
                sub: sub.map(|v| v as f32),
            },
            foot,
        );
        let g = DVec3::from_array(s.slope.map(f64::from));
        let nn = (up - (g - up * g.dot(up))).normalize();
        let comp = 1.0 / (1.0 - 0.5 * s.sigma2.min(0.8));
        let k = nn.dot(sun).max(0.0) / up.dot(sun);
        for c in 0..3 {
            lit[c] += (s.ratio[c] * comp).clamp(0.25, 2.0) as f64 * k / count as f64;
        }
        col += (s.ratio[1] * comp).clamp(0.25, 2.0) as f64 / count as f64;
        rough += s.rough as f64 / count as f64;
    }
    (lit, col, rough)
}

#[test]
fn painted_detail_keeps_the_light_of_the_ground() {
    let m = Material::talus_regolith();
    for (sun, foot) in [(30.0, 0.002), (30.0, 0.3)] {
        let (l, c, r) = light(&m, foot, sun);
        println!(
            "sun {sun:2} deg, {foot:6.3} m a pixel: light {l:.4?}, colour {c:.4}, roughness {r:.3}"
        );
        assert!(
            l.iter().all(|v| (v - 1.0).abs() < 0.03),
            "sun {sun} deg, {foot} m a pixel: {l:.4?}"
        );
    }
}
