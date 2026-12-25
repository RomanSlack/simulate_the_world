//! ADR 0169: sky cover, continuity in time and depth of the plume cumulus (CPU reference).

mod common;
use common::{Rng, noise};
use stw_clouds::density::R_COV;
use stw_clouds::thermals::{Point, thermal_sigma};

/// Optical depth of a vertical column at direction `a` (radians along two great circles).
fn tau(a: [f64; 2], fc: f64, t: f64) -> f64 {
    let d = [a[0].cos() * a[1].cos(), a[0].sin() * a[1].cos(), a[1].sin()];
    let column = d.map(|x| x * R_COV);
    (0..52)
        .map(|k| {
            let z = 25.0 + 50.0 * k as f64;
            let air = d.map(|x| x * (R_COV + 5500.0 + z));
            50.0 * thermal_sigma(0, &Point { column, air, z }, fc, [0.0; 2], t, 20.0, 8.5e-6, noise())
        })
        .sum()
}

#[test]
fn plumes_keep_the_snapshot_cover() {
    for fc in [0.05, 0.12, 0.3, 0.6] {
        let mut rng = Rng::new(0x169);
        let n = 4000;
        let (mut covered, mut opaque) = (0.0, 0.0);
        for _ in 0..n {
            let t = tau([rng.f64() * 0.2, 0.6 + rng.f64() * 0.2], fc, 5000.0);
            covered += f64::from(u8::from(t > 0.3));
            opaque += 1.0 - (-t).exp();
        }
        let (covered, opaque) = (covered / f64::from(n), opaque / f64::from(n));
        println!("cover {fc}: columns with cloud {covered:.3}, mean opacity {opaque:.3}");
        assert!((opaque - fc).abs() < 0.03 + 0.25 * fc, "cover {fc} gives {opaque}");
    }
}

/// Half a second of cloud time never makes a cloud appear or vanish, five minutes do change the sky
/// (the control: without it the first check would also pass on a field that stands still).
#[test]
fn plumes_grow_without_popping() {
    let mut rng = Rng::new(0x170);
    let (mut worst, mut slow, mut thin) = (0f64, 0f64, 0);
    for _ in 0..1500 {
        let a = [rng.f64() * 0.05, 0.7 + rng.f64() * 0.05];
        let t = rng.f64() * 20_000.0;
        let o = |t| 1.0 - (-tau(a, 0.3, t)).exp();
        let now = o(t);
        thin += i32::from(now > 0.02 && now < 0.98);
        worst = worst.max((o(t + 0.5) - now).abs());
        slow = slow.max((o(t + 300.0) - now).abs());
    }
    println!("largest opacity change of a column: {worst:.6} in 0.5 s, {slow:.3} in 300 s; {thin} of 1500 columns are cloud edges");
    assert!(worst < 0.05, "{worst}");
    assert!(slow > 0.2 && thin > 0, "the check sees no change: {slow}, {thin} edges");
}
