//! The rock share by slope direction (ADR 0120, next step) on the CPU: against the measured table
//! (`rib_aspect_bins.csv`, from tools/rib_aspect_bins.py), without a jump, and its mean in the near pattern.

use stw_geology::rib_aspect::{self, rib_cut, rib_kept};

fn bins() -> Vec<[f64; 11]> {
    include_str!("rib_aspect_bins.csv")
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| l.split(',').map(|x| x.parse().unwrap()).collect::<Vec<f64>>().try_into().unwrap())
        .collect()
}

/// (area share of rock as seen, field, field times kept) over the bins `pick` takes.
fn shares(pick: impl Fn(&[f64; 11]) -> bool) -> (f64, f64, f64) {
    let (mut n, mut s) = (0.0, (0.0, 0.0, 0.0));
    for b in bins().iter().filter(|b| pick(b)) {
        let k = rib_kept(b[5] as f32, b[6] as f32, b[7] as f32, b[8] as f32) as f64;
        n += b[3];
        s = (s.0 + b[3] * b[9], s.1 + b[3] * b[4], s.2 + b[3] * b[4] * k);
    }
    (s.0 / n, s.1 / n, s.2 / n)
}

/// The shader's constants are the twin's.
#[test]
fn same_constants_as_the_shader() {
    let src = include_str!("../shaders/rib_aspect.slang");
    let get = |name: &str| -> f32 {
        let l = src.lines().find(|l| l.starts_with(&format!("static const float {name} = "))).unwrap_or_else(|| panic!("no {name}"));
        l.split(" = ").nth(1).unwrap().split(';').next().unwrap().parse().unwrap()
    };
    use rib_aspect::*;
    for (name, v) in [
        ("RIB_BASE", RIB_BASE),
        ("RIB_SOUTH", RIB_SOUTH),
        ("RIB_EAST", RIB_EAST),
        ("RIB_STEEP", RIB_STEEP),
        ("RIB_HEIGHT", RIB_HEIGHT),
        ("RIB_SOUTH_STEEP", RIB_SOUTH_STEEP),
        ("RIB_LOW_M", RIB_LOW_M),
        ("RIB_HIGH_M", RIB_HIGH_M),
        ("RIB_FADE_M", RIB_FADE_M),
    ] {
        assert_eq!(get(name), v, "{name}");
    }
}

/// The mean over all measured ground, over each direction and each height band is the image's.
#[test]
fn table_of_directions_and_heights() {
    let (seen, field, got) = shares(|_| true);
    println!("all: seen {seen:.3} field {field:.3} got {got:.3}");
    assert!((got - seen).abs() < 0.01, "mean {got} against {seen}");
    assert!(field > 2.0 * seen, "the field alone has twice the rock");
    for a in 0..8 {
        let (seen, _, got) = shares(|b| b[0] == a as f64);
        println!("direction {a}: seen {seen:.3} got {got:.3}");
        assert!((got - seen).abs() < 0.03, "direction {a}: {got} against {seen}");
        for h in 0..3 {
            let (seen, _, got) = shares(|b| b[0] == a as f64 && b[1] == h as f64);
            assert!((got - seen).abs() < 0.06, "direction {a} height {h}: {got} against {seen}");
        }
    }
    let (north, south) = (shares(|b| b[0] == 0.0).2, shares(|b| b[0] == 4.0).2);
    assert!(south > 4.0 * north, "south {south} north {north}");
}

/// No jump at any direction, slope or height, also not at north (0 = 360 deg) and not on flat ground.
#[test]
fn no_jump() {
    let at = |az: f32, slope: f32, h: f32| {
        let (a, s) = (az.to_radians(), slope.to_radians());
        rib_kept(-a.cos() * s.sin(), a.sin() * s.sin(), s.sin(), h)
    };
    for h in [1500.0f32, 1728.0, 2170.0, 2380.0, 2792.0, 2900.0, 2992.0, 3500.0] {
        for slope in 0..=90 {
            for az in 0..360 {
                let (az, slope) = (az as f32, slope as f32);
                let k = at(az, slope, h);
                // not 0, rock.slang divides by it; under 0.01 only on north walls near 90 deg, past the measured slopes
                assert!(k > 0.005 && k <= 1.0, "{az} {slope} {h}: {k}");
                assert!((at(az + 1.0, slope, h) - k).abs() < 0.03, "direction {az}, slope {slope}, height {h}");
                assert!((at(az, slope + 1.0, h) - k).abs() < 0.06, "slope {slope}, direction {az}, height {h}");
                assert!((at(az, slope, h + 1.0) - k).abs() < 0.01, "height {h}, direction {az}, slope {slope}");
            }
        }
        assert!((at(0.0, 0.0, h) - at(180.0, 0.0, h)).abs() < 1e-6, "flat ground has no direction");
    }
}

/// The near pattern buries rock where the bed noise (unit normal) lies under `rib_cut`, with rock.slang's
/// ramp of 52 deg per unit; over the masks' margins (1 to 15 deg) the share that stays is `kept`.
#[test]
fn near_pattern_keeps_the_mean() {
    for kept in [0.05f32, 0.1, 0.2, 0.4, 0.6, 0.8, 0.95] {
        let (cut, mut n, mut stays) = (rib_cut(kept), 0.0f64, 0.0f64);
        for i in -500..=500 {
            let z = i as f64 / 100.0;
            let w = (-0.5 * z * z).exp();
            for m in 0..8 {
                let margin = 1.0 + 2.0 * m as f64;
                n += w;
                stays += if margin - 52.0 * (cut as f64 + 0.15 - z).max(0.0) > 0.0 { w } else { 0.0 };
            }
        }
        assert!((stays / n - kept as f64).abs() < 0.03, "kept {kept}: {}", stays / n);
    }
}
