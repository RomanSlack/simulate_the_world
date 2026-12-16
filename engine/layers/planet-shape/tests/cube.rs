//! planet-shape-0003 acceptance tests: S2 agreement and vertex exactness.

use stw_planet_shape::cube::{
    FINEST, face_uv_to_xyz, face_xyz_to_uv, finest_to_normal, finest_to_uv, normal_to_key,
};
use stw_planet_shape::{WGS84, normal_from_geodetic};

/// Compares `normal_to_key` with S2 level-30 cells from a CSV written by
/// tools/make_s2_fixture.py, at every level 0..=30. Returns (compared,
/// mismatches, skipped near a boundary).
pub fn compare_with_s2(csv: &str) -> (usize, usize, usize) {
    let (mut n, mut bad, mut skipped) = (0, 0, 0);
    for line in csv
        .lines()
        .filter(|l| !l.starts_with('#') && !l.starts_with("lat"))
    {
        let v: Vec<&str> = line.split(',').collect();
        let (lat, lon): (f64, f64) = (v[0].parse().unwrap(), v[1].parse().unwrap());
        let (face, i30, j30): (u8, u32, u32) = (
            v[2].parse().unwrap(),
            v[3].parse().unwrap(),
            v[4].parse().unwrap(),
        );
        let nrm = normal_from_geodetic(lat.to_radians(), lon.to_radians());
        for level in 0..=30u8 {
            let (k, frac) = normal_to_key(nrm, level);
            // "Away from cell boundaries": within 1e-9 of a cell edge at
            // this level the two libraries may round differently.
            if frac.min_element() < 1e-9 || frac.max_element() > 1.0 - 1e-9 {
                skipped += 1;
                continue;
            }
            n += 1;
            let shift = 30 - level;
            if (k.face, k.i, k.j) != (face, i30 >> shift, j30 >> shift) {
                bad += 1;
                if bad < 5 {
                    eprintln!(
                        "mismatch lat {lat} lon {lon} level {level}: ours {k:?}, S2 face {face} i {} j {}",
                        i30 >> shift,
                        j30 >> shift
                    );
                }
            }
        }
    }
    (n, bad, skipped)
}

#[test]
fn normal_to_key_agrees_with_s2() {
    let (n, bad, skipped) = compare_with_s2(include_str!("fixtures/s2_cells.csv"));
    eprintln!(
        "S2 oracle: {n} (point, level) pairs, {bad} mismatches, {skipped} skipped at boundaries"
    );
    assert_eq!(n + skipped, 4000 * 31);
    assert_eq!(bad, 0);
}

/// Exact inverse of `finest_to_uv` for the values a shared edge vertex can
/// take on the neighbouring face: +-1 or +-finest_to_uv(J).
fn uv_to_finest_exact(u: f64, j_candidates: &[u64]) -> Option<u64> {
    for &j in j_candidates {
        for cand in [j, FINEST - j] {
            if finest_to_uv(cand) == u {
                return Some(cand);
            }
        }
    }
    None
}

/// Every vertex on every face edge and corner, reached from each face that
/// contains it, gives a bit-identical normal and ECEF point.
#[test]
fn edge_and_corner_vertices_are_exact() {
    let along: Vec<u64> = vec![
        0,
        1,
        2,
        3,
        1 << 10,
        12_345_678,
        FINEST / 3,
        FINEST / 2 - 1,
        FINEST / 2,
        FINEST / 2 + 1,
        2 * (FINEST / 3) + 7,
        FINEST - 2,
        FINEST - 1,
        FINEST,
    ];
    let (mut checked, mut corners) = (0, 0);
    for face in 0..6u8 {
        for edge in 0..4 {
            for &a in &along {
                let (i, j) = match edge {
                    0 => (0, a),
                    1 => (FINEST, a),
                    2 => (a, 0),
                    _ => (a, FINEST),
                };
                let n = finest_to_normal(face, i, j);
                let p = WGS84.point_from_normal(n, 3453.0);
                let c = face_uv_to_xyz(face, finest_to_uv(i), finest_to_uv(j));
                let mut faces_with_point = 1;
                for g in (0..6u8).filter(|&g| g != face) {
                    // The cube point projects onto face g only if g's axis
                    // component of c is +-1 with the right sign.
                    let axis = (g % 3) as usize;
                    let want = if g < 3 { 1.0 } else { -1.0 };
                    if c[axis] != want {
                        continue;
                    }
                    let uv = face_xyz_to_uv(g, c);
                    let ig = uv_to_finest_exact(uv.x, &[0, a]).expect("u on neighbour");
                    let jg = uv_to_finest_exact(uv.y, &[0, a]).expect("v on neighbour");
                    let ng = finest_to_normal(g, ig, jg);
                    assert_eq!(ng, n, "face {face} ({i}, {j}) vs face {g} ({ig}, {jg})");
                    assert_eq!(WGS84.point_from_normal(ng, 3453.0), p);
                    faces_with_point += 1;
                    checked += 1;
                }
                assert!(faces_with_point >= 2, "edge vertex on only one face");
                if faces_with_point == 3 {
                    corners += 1;
                }
            }
        }
    }
    eprintln!("{checked} cross-face vertex pairs bit-identical, {corners} corner visits");
    // 6 faces x 4 edges x 14 samples, each seen from at least one neighbour.
    assert!(checked >= 6 * 4 * 14);
    // Each of the 8 corners is visited from 3 faces x 2 edges.
    assert_eq!(corners, 8 * 3 * 2);
}
