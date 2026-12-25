//! No place on the planet is less precise than another: the camera-relative path from f64 to
//! f32 (README, Precision model) at the poles, on the date line, on the far side and over a
//! cube corner, from 10 um to 100,000 km.

use glam::{DVec3, UVec2};
use stw_core_coords::{Anchor, AnchorOwner, AnchorRte, CameraState, near_plane, rel};
use stw_planet_shape::{enu_basis, geodetic_to_ecef, normal_from_geodetic};

const PLACES: [(f64, f64); 9] = [
    (40.7, -111.96),
    (90.0, 0.0),
    (-90.0, 0.0),
    (89.999_999_9, 123.0),
    (0.0, 180.0),
    (-16.8, -180.0),
    (71.0, 179.999_999_9),
    (-40.7, 68.04), // the far side of the Salt Lake Valley
    (35.264_389_7, 45.0),
];

const DIRS: [DVec3; 4] = [
    DVec3::new(0.6, 0.48, 0.64),
    DVec3::new(-0.8, 0.0, 0.6),
    DVec3::new(0.0, -0.6, 0.8),
    DVec3::Z,
];

fn anchor(lat: f64, lon: f64) -> Anchor {
    let (lat, lon) = (lat.to_radians(), lon.to_radians());
    Anchor {
        origin: geodetic_to_ecef(lat, lon, 1_300.0),
        basis: enu_basis(normal_from_geodetic(lat, lon)),
        owner: AnchorOwner::Free,
    }
}

/// Rounding to f32 moves nothing by more than 0.001 px, wherever the camera is.
#[test]
fn camera_relative_positions_are_equally_exact_everywhere() {
    for (lat, lon) in PLACES {
        let a = anchor(lat, lon);
        for dir in DIRS {
            for e in -5..=8 {
                let pos = a.to_world(dir * 10f64.powi(e));
                let exact = a.origin - pos;
                let up = exact.cross(DVec3::new(0.3, -0.5, 0.8));
                let near = near_plane(exact.length());
                let cam =
                    CameraState::look_to(pos, exact, up, 1.0, UVec2::new(1920, 1080), near);
                let px = |v: DVec3| (v - exact).length() / exact.length() * cam.px_per_rad();
                let got = px(rel(&a, &cam).as_dvec3());
                assert!(got < 1e-3, "({lat}, {lon}) at 1e{e} m: {got} px");
                let r = AnchorRte::new(&a, &cam).rel.map(f64::from);
                assert!(px(DVec3::new(r[0], r[1], r[2])) < 1e-3);
            }
        }
    }
}

/// Into an anchor's frame and out again: 4 nm, four steps of an f64 at the planet's size.
#[test]
fn an_anchor_frame_gives_a_place_back_everywhere() {
    for (lat, lon) in PLACES {
        let a = anchor(lat, lon);
        let turned = (a.basis.transpose() * a.basis - glam::DMat3::IDENTITY).to_cols_array();
        assert!(
            turned.iter().all(|x| x.abs() < 1e-15),
            "({lat}, {lon}): axes not square"
        );
        for dir in DIRS {
            for m in [1e-3, 1.0, 1e3, 1e5] {
                let off = (a.to_local(a.to_world(dir * m)) - dir * m).length();
                assert!(off < 4e-9, "({lat}, {lon}) at {m} m: {off:e} m");
            }
        }
    }
}
