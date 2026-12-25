//! Checks of the crown light table (proposed ADR 0188) that need no GPU.

use stw_materials::crown_light::*;

const PHOTONS: usize = 40_000;

/// Without absorption all the light caught leaves again; no order ever adds any.
#[test]
fn energy_is_kept() {
    for k in [BROAD, NEEDLE, SAGE] {
        for dome in [false, true] {
            for tau in [0.5, 2.0] {
                let f = field(&k, tau, dome, PHOTONS, 4, 3);
                let out: f32 = f.leaves.iter().sum();
                assert!(out <= f.caught * 1.0001, "{} R {tau}: {out} out of {} caught", k.name, f.caught);
                assert!(out > 0.85 * f.caught, "{} R {tau}: orders above the last hold {}", k.name, 1.0 - out / f.caught);
            }
        }
    }
}

/// A crown so thin that leaves do not shade each other: a random leaf in the sun gets a mean of
/// 1/4 per face, under the dome (irradiance 1) a face turned up gets nearly 1 and one turned down none.
#[test]
fn thin_crown_sees_the_bare_light() {
    let k = Kind { clump: 1, outward: 0.0, ..BROAD };
    let s = field(&k, 0.04, false, 400_000, 8, 5);
    let d = field(&k, 0.04, true, 400_000, 8, 5);
    // away from the axis, where the two flux directions are well apart
    let i = 2 * N_MU + 4;
    assert!((s.cells[i][0][0] - 0.25).abs() < 0.03, "sun {:?}", s.cells[i][0]);
    let [a, _, z] = d.cells[i][0];
    assert!((a + 0.5 * z - 1.0).abs() < 0.12 && (a - 0.5 * z).abs() < 0.12, "dome {:?}", d.cells[i][0]);
}

/// The hot spot: with the sun behind the eye every seen leaf is lit, and the share falls with the angle.
#[test]
fn hot_spot_is_lit() {
    let h = hot(&BROAD, 60_000, 6, 7);
    for ts in 1..5 {
        assert!(h[0][ts][2] > 0.99, "angle 0, depth {}: {}", HOT_TS_AT[ts], h[0][ts][2]);
        assert!(h[1][ts][2] > h[4][ts][2] && h[4][ts][2] > 0.8 * h[7][ts][2], "depth {}", HOT_TS_AT[ts]);
    }
}

/// Leaves on the sun's side get more scattered light than those on the far side.
#[test]
fn scattered_light_falls_across_the_crown() {
    let f = field(&BROAD, 4.0, false, PHOTONS, 4, 3);
    let (near, far) = (f.cells[4 * N_MU + 7][1][0], f.cells[4 * N_MU][1][0]);
    assert!(near > 4.0 * far, "{near} against {far}");
}
