//! procgen-core-0007, scene `procgen-cube-edges`: lattice noise on both sides
//! of all 12 cube edges and around all 8 cube corners.
//!
//! Metric `procgen-core/face_seam_jump`: the largest value difference between
//! the two faces at the same edge point (f64 reference, limit from each side;
//! sampled at random wavelengths and positions, half of them inside the
//! cube-corner cells). Also measured: the parameter-space derivative mismatch
//! (unfolded, should be 0 except in cube-corner cells, which are C0 only) and
//! the normal kink of a displaced sphere under the S2 quadratic projection.

mod common;
use common::*;
use stw_procgen_core::key::FACE_AXES;
use stw_procgen_core::noise::*;
use stw_procgen_core::noise3::*;
use stw_procgen_core::{LayerSeed, canonicalize};

const M: u64 = 1 << 32;

/// Rotate a vector `rot` quarter turns counter-clockwise.
fn rotate(v: [f64; 2], rot: u8) -> [f64; 2] {
    let mut v = v;
    for _ in 0..rot {
        v = [-v[1], v[0]];
    }
    v
}

/// f64 noise at a finest-unit vertex (face, I, J) with I, J in [0, 2^32]:
/// coordinates equal to 2^32 are evaluated as the limit from inside the face
/// (unit 2^32 - 1, sub 1), so this is the face's own one-sided value.
fn one_sided(face: u8, ii: u64, jj: u64, w: u32, s: OctaveSeed) -> Sample<f64> {
    let (i, si) = if ii == M {
        (u32::MAX, 1.0)
    } else {
        (ii as u32, 0.0)
    };
    let (j, sj) = if jj == M {
        (u32::MAX, 1.0)
    } else {
        (jj as u32, 0.0)
    };
    gnoise_ref(face, i, j, [si, sj], w, s)
}

/// Whether (I, J) lies in a cube-corner cell of octave w (both coordinates
/// within half a wavelength of a face edge).
fn in_corner_cell(ii: u64, jj: u64, w: u32) -> bool {
    let h = 1u64 << (w - 1);
    let near = |c: u64| c < h || c > M - h;
    near(ii) && near(jj)
}

/// Random point on the far edges (I = 2^32 or J = 2^32) of every face: the
/// 12 cube edges each appear exactly once (S2 pairs a 0 side with a 2^32
/// side on every edge). Half the samples sit within half a wavelength of a
/// cube corner.
fn edge_points(n_per: usize) -> Vec<(u8, u64, u64, u32)> {
    let mut rng = Rng::new(0x5ea_0007);
    let mut out = Vec::new();
    for face in 0..6u8 {
        for far_i in [true, false] {
            for k in 0..n_per {
                let w = 1 + (rng.next() % 32) as u32;
                let h = 1u64 << (w - 1);
                let t = if k % 2 == 0 {
                    let d = rng.next() % h;
                    if rng.next() & 1 == 0 { d } else { M - d }
                } else {
                    rng.next() % (M + 1)
                };
                let (ii, jj) = if far_i { (M, t) } else { (t, M) };
                out.push((face, ii, jj, w));
            }
        }
    }
    out
}

#[test]
fn values_continuous_across_all_edges_and_corners() {
    let ls = LayerSeed::new(GOLDEN_WORLD, 9, 1, 3);
    let (mut jump, mut d_off, mut d_corner) = (0f64, 0f64, 0f64);
    let (mut n_corner, mut n) = (0, 0);
    for (face, ii, jj, w) in edge_points(20_000) {
        let s = octave_seed(&ls, w, 0);
        let c = canonicalize(face, ii, jj);
        let here = one_sided(face, ii, jj, w, s);
        if c.face >= 6 {
            continue; // orphan cube corner: covered by the corner test below
        }
        let there = gnoise_ref(c.face, c.i, c.j, [0.0; 2], w, s);
        jump = jump.max((here.v - there.v).abs());
        // Parameter-space derivatives, ours rotated into the owner's axes
        // (per wavelength, so all octaves compare on one scale).
        let size = (1u64 << w) as f64;
        let r = rotate([here.d_di, here.d_dj], c.rot);
        let dd = ((r[0] - there.d_di).abs()).max((r[1] - there.d_dj).abs()) * size;
        if in_corner_cell(ii, jj, w) {
            d_corner = d_corner.max(dd);
            n_corner += 1;
        } else {
            d_off = d_off.max(dd);
        }
        n += 1;
    }
    println!(
        "procgen-core/face_seam_jump (f64, {n} edge points, {n_corner} in cube-corner cells) = {jump:.3e} x amplitude"
    );
    println!(
        "  unfolded derivative mismatch per wavelength: {d_off:.3e} outside cube-corner cells, {d_corner:.3} inside (C0 only there)"
    );
    assert!(jump <= 1e-12, "{jump}");
    assert!(d_off <= 1e-12, "{d_off}");
}

#[test]
fn cube_corners_have_one_value() {
    // At each of the 8 cube corners, the three faces must agree; and along
    // each edge, close to the corner (inside the corner cell).
    let ls = LayerSeed::new(GOLDEN_WORLD, 9, 1, 3);
    let mut worst = 0f64;
    let mut corners_seen = std::collections::BTreeMap::new();
    for w in 1..=32u32 {
        let s = octave_seed(&ls, w, 0);
        let mut by_corner: std::collections::BTreeMap<(u8, u32, u32), Vec<f64>> =
            Default::default();
        for face in 0..6u8 {
            for (ii, jj) in [(0, 0), (M, 0), (0, M), (M, M)] {
                let c = canonicalize(face, ii, jj);
                by_corner
                    .entry((c.face, c.i, c.j))
                    .or_default()
                    .push(one_sided(face, ii, jj, w, s).v);
            }
        }
        assert_eq!(by_corner.len(), 8, "8 cube corners");
        for (k, vals) in &by_corner {
            assert_eq!(vals.len(), 3, "valence 3 at {k:?}");
            let spread = vals.iter().cloned().fold(f64::MIN, f64::max)
                - vals.iter().cloned().fold(f64::MAX, f64::min);
            worst = worst.max(spread);
            *corners_seen.entry(*k).or_insert(0) += 1;
        }
    }
    println!(
        "cube corners: max spread of the 3 faces' values = {worst:.3e} (8 corners x 32 octaves)"
    );
    assert!(worst <= 1e-12, "{worst}");
    assert_eq!(corners_seen.len(), 8);
}

#[test]
fn f32_path_continuous_across_edges() {
    // f32: just inside the far edge (sub = 1 - 2^-20) against the owner's
    // edge value; the true change is at most |slope| x 2^-20 units.
    let ls = LayerSeed::new(GOLDEN_WORLD, 9, 1, 3);
    let d = 2f32.powi(-20);
    let mut worst = 0f64;
    for (face, ii, jj, w) in edge_points(5_000) {
        let c = canonicalize(face, ii, jj);
        if c.face >= 6 || (ii == M && jj == M) {
            continue;
        }
        let s = octave_seed(&ls, w, 0);
        let (i, j, sub) = if ii == M {
            (u32::MAX, jj as u32, [1.0 - d, 0.0])
        } else {
            (ii as u32, u32::MAX, [0.0, 1.0 - d])
        };
        let a = gnoise(&LatticePoint { face, i, j, sub }, w, s);
        let b = gnoise(
            &LatticePoint {
                face: c.face,
                i: c.i,
                j: c.j,
                sub: [0.0; 2],
            },
            w,
            s,
        );
        let slope = a.d_di.abs().max(a.d_dj.abs()) as f64;
        worst = worst.max(((a.v - b.v).abs() as f64 - slope * d as f64).max(0.0));
    }
    println!("f32 face-edge jump beyond slope x distance = {worst:.3e}");
    assert!(worst <= 1e-6, "{worst}");
}

// ---- normal kink under the S2 quadratic projection (planet-shape's choice;
// reimplemented here as a test oracle: s2coords.h STtoUV and FaceUVtoXYZ).

fn st_to_uv(s: f64) -> (f64, f64) {
    if s >= 0.5 {
        ((4.0 * s * s - 1.0) / 3.0, 8.0 * s / 3.0)
    } else {
        (
            (1.0 - 4.0 * (1.0 - s) * (1.0 - s)) / 3.0,
            8.0 * (1.0 - s) / 3.0,
        )
    }
}

type V3 = [f64; 3];
fn add(a: V3, b: V3, k: f64) -> V3 {
    [a[0] + k * b[0], a[1] + k * b[1], a[2] + k * b[2]]
}
fn dot3(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(a: V3) -> V3 {
    let l = dot3(a, a).sqrt();
    a.map(|c| c / l)
}

/// Unit direction and its derivatives per finest unit along I and J.
fn frame(face: u8, ii: u64, jj: u64) -> (V3, V3, V3) {
    let ax = FACE_AXES[face as usize].map(|v| v.map(|c| c as f64));
    let (u, dus) = st_to_uv(ii as f64 / M as f64);
    let (v, dvt) = st_to_uv(jj as f64 / M as f64);
    let q = add(add(ax[0], ax[1], u), ax[2], v);
    let len = dot3(q, q).sqrt();
    let x = q.map(|c| c / len);
    let d = |e: V3, k: f64| add(e, x, -dot3(x, e)).map(|c| c / len * k / M as f64);
    (x, d(ax[1], dus), d(ax[2], dvt))
}

/// Outward normal of r = R + h at a vertex, from that face's parametrization.
fn normal(face: u8, ii: u64, jj: u64, h: &Sample<f64>) -> V3 {
    const R: f64 = 6_371_000.0;
    let (x, xi, xj) = frame(face, ii, jj);
    let ti = add(xi.map(|c| c * (R + h.v)), x, h.d_di);
    let tj = add(xj.map(|c| c * (R + h.v)), x, h.d_dj);
    let n = unit(cross(ti, tj));
    if dot3(n, x) < 0.0 { n.map(|c| -c) } else { n }
}

#[test]
fn normal_kink_under_quadratic_projection() {
    // Terrain: the gallery-91 amplitudes (11 octaves, 8.6 km to 8 m, 600 m
    // halving) with Plain octaves: ridged |n| has its own creases (n = 0),
    // which would mix a non-seam kink into this measurement.
    // Heights in metres. Kink = angle between the normals computed on the
    // two faces at the same edge point.
    let ls = LayerSeed::new(GOLDEN_WORLD, 11, 1, 3);
    let table: Vec<OctaveSpec> = (0..11)
        .map(|o| OctaveSpec {
            w: 22 - o,
            amp: 600.0 * 0.5f32.powi(o as i32),
            transform: Transform::Plain,
        })
        .collect();
    let fbm1 = |face: u8, ii: u64, jj: u64| {
        let (i, si) = if ii == M {
            (u32::MAX, 1.0)
        } else {
            (ii as u32, 0.0)
        };
        let (j, sj) = if jj == M {
            (u32::MAX, 1.0)
        } else {
            (jj as u32, 0.0)
        };
        let mut acc = Sample {
            v: 0.0,
            d_di: 0.0,
            d_dj: 0.0,
        };
        for o in &table {
            let n = gnoise_ref(face, i, j, [si, sj], o.w, octave_seed(&ls, o.w, 0));
            let (t, dt) = o.transform.apply(n.v);
            acc.v += o.amp as f64 * t;
            acc.d_di += o.amp as f64 * dt * n.d_di;
            acc.d_dj += o.amp as f64 * dt * n.d_dj;
        }
        acc
    };
    let mut kinks = Vec::new();
    let mut flat_kinks = Vec::new();
    let mut theta_max = 0f64;
    let mut low_theta_kinks = Vec::new();
    let mut slopes = Vec::new();
    let mut rng = Rng::new(0x41_0007);
    for face in 0..6u8 {
        for far_i in [true, false] {
            for _ in 0..2_000 {
                let t = 1 + rng.next() % (M - 1);
                let (ii, jj) = if far_i { (M, t) } else { (t, M) };
                let c = canonicalize(face, ii, jj);
                let ha = fbm1(face, ii, jj);
                let hb = fbm1(c.face, c.i as u64, c.j as u64);
                let na = normal(face, ii, jj, &ha);
                let nb = normal(c.face, c.i as u64, c.j as u64, &hb);
                kinks.push(dot3(na, nb).clamp(-1.0, 1.0).acos().to_degrees());
                // Same with h = 0: the bare sphere must have no kink.
                let z = Sample {
                    v: 0.0,
                    d_di: 0.0,
                    d_dj: 0.0,
                };
                let za = normal(face, ii, jj, &z);
                let zb = normal(c.face, c.i as u64, c.j as u64, &z);
                flat_kinks.push(dot3(za, zb).clamp(-1.0, 1.0).acos().to_degrees());
                // Angle of the across-edge parameter direction from the true
                // perpendicular to the edge (the cause of the kink).
                let (x, xi, xj) = frame(face, ii, jj);
                let (across, along) = if far_i { (xi, xj) } else { (xj, xi) };
                let perp = unit(cross(x, along));
                let theta = dot3(unit(across), perp).abs().clamp(0.0, 1.0).acos();
                theta_max = theta_max.max(theta);
                if theta.to_degrees() < 2.0 {
                    low_theta_kinks.push(*kinks.last().unwrap());
                }
                let (_, ui, uj) = frame(face, ii, jj);
                let gi = ha.d_di / dot3(ui, ui).sqrt() / 6_371_000.0;
                let gj = ha.d_dj / dot3(uj, uj).sqrt() / 6_371_000.0;
                slopes.push((gi * gi + gj * gj).sqrt());
            }
        }
    }
    let pct = |v: &mut Vec<f64>, p: f64| {
        v.sort_by(f64::total_cmp);
        v[((v.len() - 1) as f64 * p) as usize]
    };
    let flat_max = flat_kinks.iter().cloned().fold(0.0, f64::max);
    println!(
        "normal kink, bare sphere: max {flat_max:.2e} deg; parameter-line bend at edges: up to {:.1} deg from perpendicular",
        theta_max.to_degrees()
    );
    println!(
        "normal kink, 11-octave plain terrain (median slope {:.2}, p99 {:.2}): median {:.2} deg, p99 {:.2} deg, max {:.2} deg over {} edge points",
        pct(&mut slopes, 0.5),
        pct(&mut slopes, 0.99),
        pct(&mut kinks, 0.5),
        pct(&mut kinks, 0.99),
        pct(&mut kinks, 1.0),
        kinks.len()
    );
    let mut low = low_theta_kinks;
    println!(
        "  where the parameter lines cross within 2 deg of perpendicular ({} points): median {:.3} deg, max {:.3} deg",
        low.len(),
        pct(&mut low, 0.5),
        pct(&mut low, 1.0)
    );
    assert!(flat_max < 1e-4); // acos resolution near 1 is about 1e-6 deg
}

/// procgen-core-0009: the same terrain with 3D planet-fixed noise (`noise3`;
/// wavelength 2^(w-1) units of 2^-8 m, the same metres as the 2D octaves),
/// evaluated at the sphere point of each face's vertex. Height derivatives
/// per finest face unit come from the 3D gradient by the chain rule, as a
/// consumer computes them: dh/dI = grad . dP/dI.
fn fbm3_on_face(ls: &LayerSeed, face: u8, ii: u64, jj: u64, f32_path: bool) -> Sample<f64> {
    const R: f64 = 6_371_000.0;
    let (x, xi, xj) = frame(face, ii, jj);
    let pm = x.map(|c| c * R);
    let (mut v, mut g) = (0f64, [0f64; 3]);
    for o in 0..11u32 {
        let w = 21 - o;
        let a = 600.0 * 0.5f64.powi(o as i32);
        let s = octave_seed3(ls, w, 0);
        let n = if f32_path {
            let r = gnoise3(&LatticePoint3::from_metres(pm), w, &s);
            Sample3 {
                v: r.v as f64,
                d: r.d.map(|d| d as f64),
            }
        } else {
            let (p, sub) = split_metres(pm);
            gnoise3_ref(p.map(lattice_coord), sub, w, &s)
        };
        v += a * n.v;
        for (gk, dk) in g.iter_mut().zip(n.d) {
            *gk += a * dk;
        }
    }
    let per_unit = R / UNIT3_M; // dP/dI in 3D units = xi * R / UNIT3_M
    Sample {
        v,
        d_di: dot3(g, xi) * per_unit,
        d_dj: dot3(g, xj) * per_unit,
    }
}

#[test]
fn normal_kink_noise3_across_edges_and_corners() {
    let ls = LayerSeed::new(GOLDEN_WORLD, 11, 1, 3);
    // The 24,000 edge points of the 2D test, plus points stepping into every
    // cube corner along both far edges at distances 2^k units, k = 0..31
    // (inside the corner cell of every octave).
    let mut pts = Vec::new();
    let mut rng = Rng::new(0x41_0007);
    for face in 0..6u8 {
        for far_i in [true, false] {
            for _ in 0..2_000 {
                let t = 1 + rng.next() % (M - 1);
                pts.push(if far_i { (face, M, t) } else { (face, t, M) });
            }
        }
        for k in 0..32 {
            let d = 1u64 << k;
            pts.extend([
                (face, M, d),
                (face, M, M - d),
                (face, d, M),
                (face, M - d, M),
            ]);
        }
    }
    let (mut kinks, mut kinks32, mut jump) = (Vec::new(), 0f64, 0f64);
    for &(face, ii, jj) in &pts {
        let c = canonicalize(face, ii, jj);
        assert!(c.face < 6);
        let angle = |f32_path: bool| {
            let ha = fbm3_on_face(&ls, face, ii, jj, f32_path);
            let hb = fbm3_on_face(&ls, c.face, c.i as u64, c.j as u64, f32_path);
            let na = normal(face, ii, jj, &ha);
            let nb = normal(c.face, c.i as u64, c.j as u64, &hb);
            (
                dot3(na, nb).clamp(-1.0, 1.0).acos().to_degrees(),
                (ha.v - hb.v).abs(),
            )
        };
        let (k64, j64) = angle(false);
        kinks.push(k64);
        jump = jump.max(j64);
        kinks32 = kinks32.max(angle(true).0);
    }
    kinks.sort_by(f64::total_cmp);
    let max = *kinks.last().unwrap();
    println!(
        "procgen-core/seam_normal_kink_deg, noise3 ({} edge points incl. {} in cube corners): median {:.2e}, max {max:.2e} deg; f32 path max {kinks32:.2e} deg; value jump {jump:.2e} m",
        pts.len(),
        6 * 4 * 32,
        kinks[kinks.len() / 2]
    );
    assert!(max <= 1.0, "{max}");
    assert!(kinks32 <= 1.0, "{kinks32}");
}
