//! procgen-core-0009: the options for the normal kink across cube edges,
//! measured on the terrain of the 0007 seam test (`tests/face_seams.rs`,
//! `normal_kink_under_quadratic_projection`): 11 plain octaves, 600 m
//! halving, wavelengths about 8.6 km down to 8 m, on a 6,371 km sphere under
//! the S2 quadratic projection, 24,000 random points on the 12 edges.
//!
//! Options (all f64, heights as functions of real face coordinates, normals
//! from one-sided second-order differences of 4 finest units on each face):
//! * `0-face2d`: the 0007 dual-lattice face noise (baseline).
//! * `1-ecef3d`: 3D lattice noise at the planet-fixed point (`noise3`),
//!   wavelength 2^(w-1) units of 2^-8 m = the same metres as 2D 2^w units.
//! * `2-blend-*`: per octave, blend the field seen through this face's chart
//!   with the field seen through the neighbour's chart (unfolded), weight 1/2
//!   on the edge falling to 1 over a band (per octave: c wavelengths; or a
//!   fixed band); faded out within 0.05 (uv) of cube corners.
//! * `3-warp`: shear-aware unfold: warp the along-edge coordinate so lines of
//!   constant coordinate are the great circles perpendicular to the edge
//!   (in gnomonic uv: lines through the opposite edge midpoint), over a band of
//!   0.05 (uv), faded out within 0.05 of cube corners (the shear there, 30 deg,
//!   is incompatible with keeping the perpendicular edge fixed).
//!
//! `cargo run --release -p stw-procgen-core --example seam_kink_options [-- render]`
//! prints the table and writes `out/procgen-core/kink_<option>.txt` (one kink
//! per line, degrees); `render` also writes hillshades across a cube edge
//! (`out/procgen-core/edge_<option>.f32`, 512 x 512).

use std::io::Write;
use stw_procgen_core::key::FACE_AXES;
use stw_procgen_core::noise::*;
use stw_procgen_core::noise3::*;
use stw_procgen_core::{LayerSeed, canonicalize};

const M: u64 = 1 << 32;
const MF: f64 = 4_294_967_296.0;
const R: f64 = 6_371_000.0;
const D_BAND: f64 = 0.05; // warp / fixed blend band, uv units
const D_CORNER: f64 = 0.05; // corner fade zone, uv units

fn st_to_uv(s: f64) -> f64 {
    if s >= 0.5 {
        (4.0 * s * s - 1.0) / 3.0
    } else {
        (1.0 - 4.0 * (1.0 - s) * (1.0 - s)) / 3.0
    }
}
/// Inverse, valid beyond [-1, 1] (S2 UVtoST).
fn uv_to_st(u: f64) -> f64 {
    if u >= 0.0 {
        0.5 * (1.0 + 3.0 * u).sqrt()
    } else {
        1.0 - 0.5 * (1.0 - 3.0 * u).sqrt()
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
/// Unit direction at real face coordinates (finest units).
fn dir_at(face: u8, x: f64, y: f64) -> V3 {
    let ax = FACE_AXES[face as usize].map(|v| v.map(|c| c as f64));
    unit(add(
        add(ax[0], ax[1], st_to_uv(x / MF)),
        ax[2],
        st_to_uv(y / MF),
    ))
}
/// Unit direction and its derivatives per finest unit (analytic).
fn frame(face: u8, x: f64, y: f64) -> (V3, V3, V3) {
    let ax = FACE_AXES[face as usize].map(|v| v.map(|c| c as f64));
    let d = |s: f64| {
        if s >= 0.5 {
            8.0 * s / 3.0
        } else {
            8.0 * (1.0 - s) / 3.0
        }
    };
    let (u, v) = (st_to_uv(x / MF), st_to_uv(y / MF));
    let q = add(add(ax[0], ax[1], u), ax[2], v);
    let len = dot3(q, q).sqrt();
    let p = q.map(|c| c / len);
    let t = |e: V3, k: f64| add(e, p, -dot3(p, e)).map(|c| c / len * k / MF);
    (p, t(ax[1], d(x / MF)), t(ax[2], d(y / MF)))
}

struct Terrain {
    ls: LayerSeed,
    oct: Vec<(u32, f64)>, // (2D w, amplitude m)
}

/// 2D noise at real face coordinates on the face (x, y in [0, 2^32]).
fn g2(face: u8, x: f64, y: f64, w: u32, s: OctaveSeed) -> f64 {
    let split = |c: f64| {
        let i = c.floor().min((M - 1) as f64);
        (i as u32, c - i)
    };
    let (i, si) = split(x);
    let (j, sj) = split(y);
    gnoise_ref(face, i, j, [si, sj], w, s).v
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Opt {
    Face2d,
    Ecef3d,
    BlendOctave(f64), // band = c wavelengths
    BlendFixed,       // band D_BAND (uv)
    Warp,
}

impl Opt {
    fn name(self) -> String {
        match self {
            Opt::Face2d => "0-face2d".into(),
            Opt::Ecef3d => "1-ecef3d".into(),
            Opt::BlendOctave(c) => format!("2-blend-{c}wl"),
            Opt::BlendFixed => "2-blend-fixed".into(),
            Opt::Warp => "3-warp".into(),
        }
    }
}

/// 1 at r = 0 with zero slope, 0 for r >= 1.
fn lam(r: f64) -> f64 {
    let r = r.clamp(0.0, 1.0);
    1.0 - r * r * r * (r * (r * 6.0 - 15.0) + 10.0)
}
/// Corner fade along an edge: 1 for |c| <= 1 - D_BAND - D_CORNER, 0 for
/// |c| >= 1 - D_BAND, so the neighbour-chart point and the warped point stay
/// on the face.
fn kap(c: f64) -> f64 {
    lam((c.abs() - (1.0 - D_BAND - D_CORNER)) / D_CORNER)
}

/// Warp term of one edge: weight times the pencil shift, 0 where the weight
/// is 0 (avoids 0 x inf at the corners).
fn warp_term(dist: f64, along: f64, denom: f64) -> f64 {
    let wgt = lam(dist / D_BAND) * kap(along);
    if wgt == 0.0 {
        0.0
    } else {
        wgt * (2.0 * along / denom - along)
    }
}

/// The 4 edges of a face in uv: (sign, axis) with axis 0 = u edge (u = sign).
/// For each, the neighbour-chart point of (u, v) unfolded into this face's
/// st frame, the uv distance to the edge, and the along coordinate.
fn other_chart(u: f64, v: f64, axis: usize, sign: f64) -> ((f64, f64), f64, f64) {
    let (a, b) = if axis == 0 { (u, v) } else { (v, u) };
    let a = a * sign; // edge at a = 1
    let ss = 2.0 - uv_to_st(1.0 / a); // across, st, edge at 1
    let tt = uv_to_st(b / a);
    let ss = if sign > 0.0 { ss } else { 1.0 - ss };
    let st = if axis == 0 { (ss, tt) } else { (tt, ss) };
    (st, 1.0 - a, b)
}

impl Terrain {
    fn h(&self, opt: Opt, face: u8, x: f64, y: f64) -> f64 {
        match opt {
            Opt::Face2d => self
                .oct
                .iter()
                .map(|&(w, a)| a * g2(face, x, y, w, octave_seed(&self.ls, w, 0)))
                .sum(),
            Opt::Ecef3d => {
                let p = dir_at(face, x, y).map(|c| c * R);
                let (pi, sub) = split_metres(p);
                let c = pi.map(lattice_coord);
                self.oct
                    .iter()
                    .map(|&(w, a)| {
                        a * gnoise3_ref(c, sub, w - 1, &octave_seed3(&self.ls, w - 1, 0)).v
                    })
                    .sum()
            }
            Opt::Warp => {
                let (u, v) = (st_to_uv(x / MF), st_to_uv(y / MF));
                let dv = warp_term(1.0 - u, v, 1.0 + u) + warp_term(1.0 + u, v, 1.0 - u);
                let du = warp_term(1.0 - v, u, 1.0 + v) + warp_term(1.0 + v, u, 1.0 - v);
                let (xw, yw) = (uv_to_st(u + du) * MF, uv_to_st(v + dv) * MF);
                self.h(Opt::Face2d, face, xw, yw)
            }
            Opt::BlendOctave(_) | Opt::BlendFixed => {
                let (u, v) = (st_to_uv(x / MF), st_to_uv(y / MF));
                let mut total = 0.0;
                for &(w, a) in &self.oct {
                    let s = octave_seed(&self.ls, w, 0);
                    let band = match opt {
                        Opt::BlendOctave(c) => c * (1u64 << w) as f64 / MF * 8.0 / 3.0,
                        _ => D_BAND,
                    };
                    let own = g2(face, x, y, w, s);
                    let mut acc = 0.0;
                    let mut wsum = 0.0;
                    for (axis, sign) in [(0, 1.0), (0, -1.0), (1, 1.0), (1, -1.0)] {
                        let ((so, to), dist, along) = other_chart(u, v, axis, sign);
                        let l = 0.5 * lam(dist / band) * kap(along);
                        if l > 0.0 {
                            acc += l * g2(face, so * MF, to * MF, w, s);
                            wsum += l;
                        }
                    }
                    total += a * ((1.0 - wsum) * own + acc);
                }
                total
            }
        }
    }

    /// Height derivatives per finest unit at (x, y): one-sided at face edges.
    fn grad(&self, opt: Opt, face: u8, x: f64, y: f64) -> (f64, f64, f64) {
        const D: f64 = 4.0;
        let h0 = self.h(opt, face, x, y);
        let d1 = |c: f64, f: &dyn Fn(f64) -> f64| {
            if c + 2.0 * D > MF {
                (3.0 * h0 - 4.0 * f(c - D) + f(c - 2.0 * D)) / (2.0 * D)
            } else if c - 2.0 * D < 0.0 {
                (-3.0 * h0 + 4.0 * f(c + D) - f(c + 2.0 * D)) / (2.0 * D)
            } else {
                (f(c + D) - f(c - D)) / (2.0 * D)
            }
        };
        let dx = d1(x, &|xx| self.h(opt, face, xx, y));
        let dy = d1(y, &|yy| self.h(opt, face, x, yy));
        (h0, dx, dy)
    }

    fn normal(&self, opt: Opt, face: u8, x: f64, y: f64) -> (V3, f64) {
        let (h, dx, dy) = self.grad(opt, face, x, y);
        let (p, pi, pj) = frame(face, x, y);
        let ti = add(pi.map(|c| c * (R + h)), p, dx);
        let tj = add(pj.map(|c| c * (R + h)), p, dy);
        let n = unit(cross(ti, tj));
        let n = if dot3(n, p) < 0.0 { n.map(|c| -c) } else { n };
        // physical slope
        let gi = dx / (dot3(pi, pi).sqrt() * R);
        let gj = dy / (dot3(pj, pj).sqrt() * R);
        (n, (gi * gi + gj * gj).sqrt())
    }
}

/// SplitMix64 (test-input generator, as tests/common).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn f64(&mut self) -> f64 {
        (self.next() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }
}

fn pct(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * p) as usize]
}

fn main() {
    let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../out/procgen-core");
    std::fs::create_dir_all(&out).unwrap();
    let t = Terrain {
        ls: LayerSeed::new(0x4e50_3139_3931_2030, 11, 1, 3), // GOLDEN_WORLD, as the 0007 test
        oct: (0..11)
            .map(|o| (22 - o, 600.0 * 0.5f64.powi(o as i32)))
            .collect(),
    };
    let opts = [
        Opt::Face2d,
        Opt::Ecef3d,
        Opt::BlendOctave(0.5),
        Opt::BlendOctave(2.0),
        Opt::BlendFixed,
        Opt::Warp,
    ];
    let render = std::env::args().any(|a| a == "render");
    // Edge points exactly as the 0007 test draws them.
    let mut rng = Rng(0x41_0007);
    let mut pts = Vec::new();
    for face in 0..6u8 {
        for far_i in [true, false] {
            for _ in 0..2_000 {
                let t = 1 + rng.next() % (M - 1);
                pts.push(if far_i { (face, M, t) } else { (face, t, M) });
            }
        }
    }
    println!(
        "option | kink median / p99 / max (deg) | > 1 deg | median slope | rms(h) on edges / interior | w=14 rms mid-band / unblended | cpu ns per fbm (f64, loaded machine)"
    );
    for &opt in &opts {
        let res: Vec<(f64, f64)> = std::thread::scope(|sc| {
            let hs: Vec<_> = pts
                .chunks(pts.len().div_ceil(12))
                .map(|ch| {
                    let t = &t;
                    sc.spawn(move || {
                        ch.iter()
                            .map(|&(face, ii, jj)| {
                                let c = canonicalize(face, ii, jj);
                                let (na, slope) = t.normal(opt, face, ii as f64, jj as f64);
                                let (nb, _) = t.normal(opt, c.face, c.i as f64, c.j as f64);
                                (dot3(na, nb).clamp(-1.0, 1.0).acos().to_degrees(), slope)
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
        });
        let mut kinks: Vec<f64> = res.iter().map(|r| r.0).collect();
        let mut slopes: Vec<f64> = res.iter().map(|r| r.1).collect();
        let over = kinks.iter().filter(|&&k| k > 1.0).count();
        let mut f = std::io::BufWriter::new(
            std::fs::File::create(out.join(format!("kink_{}.txt", opt.name()))).unwrap(),
        );
        for k in &kinks {
            writeln!(f, "{k:.6}").unwrap();
        }
        // Statistics: rms of h at distance d inside an edge vs uniform
        // interior points: the whole terrain on the edges (d = 0), and one
        // octave (w = 14) in the middle of the option's blend band (where the
        // two charts decorrelate most), or at a quarter wavelength otherwise.
        let single = Terrain {
            ls: t.ls,
            oct: vec![(14, 1.0)],
        };
        let mut r2 = Rng(0x57a7_0009);
        let rms = |tt: &Terrain, opt: Opt, d: Option<f64>, r2: &mut Rng| {
            let mut s = 0.0;
            let n = 24_000;
            for k in 0..n {
                let face = (k % 6) as u8;
                let (x, y) = match d {
                    Some(d) => {
                        let a = (0.02 + 0.96 * r2.f64()) * MF; // away from corners
                        match r2.next() % 4 {
                            0 => (d, a),
                            1 => (MF - d, a),
                            2 => (a, d),
                            _ => (a, MF - d),
                        }
                    }
                    None => (r2.f64() * MF, r2.f64() * MF),
                };
                let h = tt.h(opt, face, x, y);
                s += h * h;
            }
            (s / n as f64).sqrt()
        };
        let s14 = (1u64 << 14) as f64;
        let d_band = match opt {
            Opt::BlendOctave(c) => 0.5 * c * s14,
            Opt::BlendFixed => 0.5 * D_BAND * 3.0 / 8.0 * MF,
            _ => 0.25 * s14,
        };
        let ratio_all = rms(&t, opt, Some(0.0), &mut r2) / rms(&t, opt, None, &mut r2);
        // Reference at the same distance: the unblended field of the same
        // lattice (2D options) or interior points (3D), with the same points.
        let one = rms(&single, opt, Some(d_band), &mut Rng(0x57a7_0014));
        let reference = match opt {
            Opt::Ecef3d => rms(&single, opt, None, &mut Rng(0x57a7_0014)),
            _ => rms(&single, Opt::Face2d, Some(d_band), &mut Rng(0x57a7_0014)),
        };
        let ratio_one = one / reference;
        let t0 = std::time::Instant::now();
        let mut sink = 0.0;
        let n_time = 20_000;
        for k in 0..n_time {
            sink += t.h(opt, (k % 6) as u8, r2.f64() * MF, r2.f64() * MF);
        }
        let ns = t0.elapsed().as_nanos() as f64 / n_time as f64;
        println!(
            "{:<14} | {:.3} / {:.2} / {:.2} | {over} | {:.3} | {ratio_all:.3} | {ratio_one:.3} | {ns:.0}{}",
            opt.name(),
            pct(&mut kinks, 0.5),
            pct(&mut kinks, 0.99),
            pct(&mut kinks, 1.0),
            pct(&mut slopes, 0.5),
            if sink.is_nan() { "!" } else { "" }
        );
    }
    uniformity(&t);
    if render {
        for opt in [Opt::Face2d, Opt::Ecef3d] {
            hillshade(&t, opt, &out);
        }
    }
}

/// Single octave (2D w = 14, about 33 m): rms physical slope and the ratio of
/// rms directional slopes along two orthogonal tangent directions, near a face
/// centre and near a cube corner (0.5% of the face from each).
fn uniformity(t: &Terrain) {
    let single = Terrain {
        ls: t.ls,
        oct: vec![(14, 1.0)],
    };
    for opt in [Opt::Face2d, Opt::Ecef3d] {
        let mut line = format!("uniformity {:<9}", opt.name());
        for (name, lo) in [("centre", 0.4975), ("corner", 0.0)] {
            let mut rng = Rng(0xc0_0009);
            let (mut s1, mut s2) = (0.0, 0.0);
            let n = 4_000;
            for k in 0..n {
                let face = (k % 6) as u8;
                let x = (lo + 0.005 * rng.f64()) * MF;
                let y = (lo + 0.005 * rng.f64()) * MF;
                let (_, dx, dy) = single.grad(opt, face, x, y);
                let (p, pi, pj) = frame(face, x, y);
                // Physical gradient: solve for g in the tangent plane with
                // g . pi R = dx, g . pj R = dy.
                let (a, b) = (pi.map(|c| c * R), pj.map(|c| c * R));
                let (aa, ab, bb) = (dot3(a, a), dot3(a, b), dot3(b, b));
                let det = aa * bb - ab * ab;
                let (ca, cb) = ((dx * bb - dy * ab) / det, (dy * aa - dx * ab) / det);
                let g = add(a.map(|c| c * ca), b, cb);
                let e1 = unit(a);
                let e2 = unit(cross(p, e1));
                s1 += dot3(g, e1).powi(2);
                s2 += dot3(g, e2).powi(2);
            }
            let (r1, r2) = ((s1 / n as f64).sqrt(), (s2 / n as f64).sqrt());
            line += &format!(
                " | {name}: rms slope {:.4}, directional ratio {:.3}",
                (r1 * r1 + r2 * r2).sqrt(),
                r1 / r2
            );
        }
        println!("{line}");
    }
}

/// Face and real finest-unit coordinates of a unit direction (inverse of the
/// S2 quadratic projection; the face is the largest component).
fn locate(d: V3) -> (u8, f64, f64) {
    let mut best = (0u8, f64::MIN);
    for f in 0..6u8 {
        let n = FACE_AXES[f as usize][0].map(|c| c as f64);
        if dot3(d, n) > best.1 {
            best = (f, dot3(d, n));
        }
    }
    let ax = FACE_AXES[best.0 as usize].map(|v| v.map(|c| c as f64));
    let (u, v) = (dot3(d, ax[1]) / best.1, dot3(d, ax[2]) / best.1);
    (best.0, uv_to_st(u) * MF, uv_to_st(v) * MF)
}

/// Lambert hillshade of a 24 km x 24 km square centred on a point of the face
/// 4 west edge about 40 km from a cube corner (parameter-line bend about 29
/// deg there), in a gnomonic tangent-plane view (true geometry: the edge is
/// the vertical centre line). Sun fixed in space 40 deg above the horizon,
/// from the upper left.
fn hillshade(t: &Terrain, opt: Opt, out: &std::path::Path) {
    const PX: usize = 512;
    let half = 12_000.0;
    let (p0, _, pj0) = frame(4, 0.0, 40_000.0 / 2.0e-3);
    let north = unit(add(pj0, p0, -dot3(pj0, p0))); // along the edge
    let east = unit(cross(north, p0)); // across, towards face 4 or away
    let (_, xe, _) = locate(unit(add(p0, east, 1e-4)));
    let east = if xe < 0.5 * MF {
        east
    } else {
        east.map(|c| -c)
    }; // +east into face 4
    let sun = unit(add(
        add(
            p0.map(|c| c * 40f64.to_radians().sin()),
            north,
            0.6 * 40f64.to_radians().cos(),
        ),
        east,
        -0.8 * 40f64.to_radians().cos(),
    ));
    let mut img = vec![0f32; PX * PX];
    std::thread::scope(|sc| {
        for (row_band, chunk) in img.chunks_mut(PX * 32).enumerate() {
            sc.spawn(move || {
                for (k, px) in chunk.iter_mut().enumerate() {
                    let (r, c) = (row_band * 32 + k / PX, k % PX);
                    let x = -half + (c as f64 + 0.5) * 2.0 * half / PX as f64;
                    let y = half - (r as f64 + 0.5) * 2.0 * half / PX as f64;
                    let d = unit(add(add(p0, east, x / R), north, y / R));
                    let (f, xx, yy) = locate(d);
                    let (n, _) = t.normal(opt, f, xx, yy);
                    *px = dot3(n, sun).max(0.0) as f32;
                }
            });
        }
    });
    let mut f = std::io::BufWriter::new(
        std::fs::File::create(out.join(format!("edge_{}.f32", opt.name()))).unwrap(),
    );
    for v in &img {
        f.write_all(&v.to_le_bytes()).unwrap();
    }
    println!("wrote edge_{}.f32", opt.name());
}
