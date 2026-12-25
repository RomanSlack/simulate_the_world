//! ADR 0103 (standing steppe) as tests. `march` of `shaders/include/steppe.slang` has a CPU twin
//! here whose sizes are read out of the shader's own text, so a changed number is tested as it is,
//! and a changed formula fails with the line that is gone.

use super::{GROUND_N, GROUND_SHIFT, MatFrame, lattice_ij, steppe, steppe_frame};
use bytemuck::Zeroable;
use glam::{DVec2, DVec3};
use stw_ecology::landcover::{LandCover, shares};
use stw_planet_shape::{ecef_to_geodetic, geodetic_to_ecef};
use stw_procgen_core::noise::pcg3d;

const SRC: &str = include_str!("../shaders/include/steppe.slang");
const MATERIALS: &str = include_str!("../shaders/materials.slang");

/// The first `N` numbers after `mark` in the shader.
fn nums<const N: usize>(mark: &str) -> [f64; N] {
    let at = SRC.find(mark).unwrap_or_else(|| panic!("steppe.slang no longer says `{mark}`: update this twin with it"));
    let mut v = SRC[at + mark.len()..].split(|c: char| !(c.is_ascii_digit() || c == '.')).filter_map(|s| s.parse().ok());
    std::array::from_fn(|_| v.next().unwrap())
}

fn half01(x: u32) -> f64 {
    f64::from(x & 65535) / 65536.0
}

/// The sizes of one stratum, from the text of `march`.
struct Kind {
    shrub: bool,
    /// Lowest and tallest plant (m), radius over height from and to.
    h: [f64; 2],
    r: [f64; 2],
    /// Half height of a head over its top.
    bv: f64,
    /// Squared radius a head is cut at (its twigs' noise has zero mean).
    edge: f64,
    /// log2 of the cell in lattice units: plain and turned lattice.
    shift: [u32; 2],
}

fn kind(shrub: bool) -> Kind {
    let lo = nums::<1>(if shrub { "shrub ? lerp(" } else { "tall * tall) : lerp(" })[0];
    let hi = nums::<1>(if shrub { "float SHRUB_H = " } else { "float TUFT_H = " })[0];
    let r = nums::<4>("(shrub ? lerp(0.40");
    assert!(SRC.contains("hm * (shrub ? lerp(0.40, 0.78, wide) : lerp(0.30, 0.52, wide)), 0.47 * cell_m"));
    let bv = nums::<2>("float bv = shrub ? ");
    Kind {
        shrub,
        h: [lo, hi],
        r: if shrub { [0.40, r[0]] } else { [r[1], r[2]] },
        bv: bv[usize::from(!shrub)],
        edge: nums::<1>("float edge = ")[0],
        shift: if shrub { [10, 12] } else { [8, 10] },
    }
}

#[derive(Clone, Copy, Debug)]
struct Plant {
    /// Units of its lattice from the camera's lattice point.
    off: DVec2,
    h: f64,
    r: f64,
    wide: f64,
    tone: f64,
    /// A plant stands in a cell whose density byte is over this one.
    draw: u32,
    /// Node of the density grid it asks (finest units >> 12, absolute).
    node: [u32; 2],
    id: [u32; 2],
}

fn turn(p: [u32; 2]) -> [u32; 2] {
    let f = |a: u32, b: u32| a.wrapping_mul(4).wrapping_add(b.wrapping_mul(3));
    [f(p[0], p[1]), p[1].wrapping_mul(4).wrapping_sub(p[0].wrapping_mul(3))]
}

/// The plant of cell `c` (cells from the camera's), as `march` and `planted` compute it.
fn plant(k: &Kind, turned: bool, cam: [u32; 2], c: [i32; 2], cell_m: f64) -> Plant {
    let shift = k.shift[usize::from(turned)];
    let l = if turned { turn(cam) } else { cam };
    let id = [0, 1].map(|q| ((l[q] >> shift) as i32).wrapping_add(c[q]) as u32);
    let r = pcg3d([id[0], id[1], if k.shrub { 0x5b1d } else { 7 } + shift * 64]);
    let (tall, wide) = (half01(r[0] >> 8), half01(r[1] >> 16));
    let t = if k.shrub { tall * tall } else { tall };
    let h = k.h[0] + (k.h[1] - k.h[0]) * t;
    let rad = (h * (k.r[0] + (k.r[1] - k.r[0]) * wide)).min(0.47 * cell_m);
    let room = 0.5 - rad / cell_m;
    let cs = f64::from(1u32 << shift);
    let mask = (1u32 << shift) - 1;
    let o = l.map(|v| (v & mask) as i32);
    let cu = DVec2::new(f64::from(c[0]) + 0.5 + (half01(r[1]) * 2.0 - 1.0) * room, f64::from(c[1]) + 0.5 + (half01(r[2] >> 16) * 2.0 - 1.0) * room);
    let mut x = [0, 1].map(|q| c[q] * (1 << shift) - o[q]);
    if turned {
        x = [4 * x[0] - 3 * x[1], 3 * x[0] + 4 * x[1]].map(|v| v.div_euclid(25));
    }
    let node = [0, 1].map(|q| cam[q].wrapping_add(x[q] as u32).wrapping_add(r[q + 1] & 4095) >> 12);
    Plant { off: cu * cs - DVec2::new(f64::from(o[0]), f64::from(o[1])), h, r: rad, wide, tone: half01(r[2]), draw: r[0] >> 24, node, id }
}

/// A camera 1.7 m over the ellipsoid on the valley floor, `d` metres east and north of a stand.
fn camera(d: DVec2) -> (DVec3, MatFrame) {
    let p = geodetic_to_ecef(40.62f64.to_radians(), (-111.95f64).to_radians(), 1300.0);
    let (lat, lon, _) = ecef_to_geodetic(p);
    let east = DVec3::new(-lon.sin(), lon.cos(), 0.0);
    let north = stw_planet_shape::normal_from_geodetic(lat, lon).cross(east);
    let (lat, lon, _) = ecef_to_geodetic(p + east * d.x + north * d.y);
    let cam = geodetic_to_ecef(lat, lon, 1301.7);
    let mut f = MatFrame::zeroed();
    steppe_frame(&mut f, cam, DVec3::Z, (0.0, 1.0), None);
    (cam, f)
}

fn cam_ij(f: &MatFrame) -> [u32; 2] {
    [f.steppe_ij[0], f.steppe_ij[1]]
}

/// Edge of a lattice's unit (m).
fn unit(f: &MatFrame, turned: bool) -> f64 {
    f64::from(f.steppe_ei[3]) * if turned { 0.2 } else { 1.0 }
}

fn cells(n: i32) -> impl Iterator<Item = [i32; 2]> {
    (-n..n).flat_map(move |j| (-n..n).map(move |i| [i, j]))
}

fn cover(v: [u8; 4], size: u32) -> LandCover {
    let f = camera(DVec2::ZERO).1;
    LandCover { face: f.steppe_ij[2], origin: cam_ij(&f).map(|x| x / 16384 - size / 2), size: [size, size], rgba: v.repeat((size * size) as usize) }
}

/// "sagebrush (0.30 to 1.25 m) and bunchgrass (0.24 to 0.62 m)", "one plant kept inside each cell".
#[test]
fn plants_have_the_stated_height_and_stay_in_their_cell() {
    let f = camera(DVec2::ZERO).1;
    for (shrub, stated) in [(true, [0.30, 1.25]), (false, [0.24, 0.62])] {
        let k = kind(shrub);
        for turned in [false, true] {
            let shift = k.shift[usize::from(turned)];
            let cs = f64::from(1u32 << shift);
            let cell_m = cs * unit(&f, turned);
            let l = if turned { turn(cam_ij(&f)) } else { cam_ij(&f) };
            let (mut lo, mut hi) = (f64::MAX, 0.0f64);
            for c in cells(60) {
                let p = plant(&k, turned, cam_ij(&f), c, cell_m);
                (lo, hi) = (lo.min(p.h), hi.max(p.h));
                assert!(p.h >= stated[0] && p.h <= stated[1], "{p:?}");
                for q in 0..2 {
                    let at = p.off[q] + f64::from(l[q] & ((1 << shift) - 1)) - f64::from(c[q]) * cs;
                    let edge = p.r / cell_m * cs;
                    assert!(at - edge >= -1.0 && at + edge <= cs + 1.0, "out of its cell: {p:?}");
                }
            }
            assert!(lo < stated[0] + 0.02 && hi > 0.75 * stated[1], "{lo} to {hi} m, stated {stated:?}");
        }
    }
}

/// "The marched steppe [is] fixed to the planet": the plants found from one place are the plants
/// found from another, to the bit that decides them and to 3 mm in place.
#[test]
fn every_camera_finds_the_same_plants() {
    let a = cam_ij(&camera(DVec2::ZERO).1);
    let u = unit(&camera(DVec2::ZERO).1, false);
    for shrub in [true, false] {
        let k = kind(shrub);
        for turned in [false, true] {
            let s = k.shift[usize::from(turned)];
            let cell_m = f64::from(1u32 << s) * unit(&camera(DVec2::ZERO).1, turned);
            for d in [[1, 0], [-7, 3], [4095, -4097], [-150_003, 222_222], [40_001, 9]] {
                let b = [0, 1].map(|q| a[q].wrapping_add_signed(d[q]));
                let l = if turned { [turn(a), turn(b)] } else { [a, b] };
                let step = [0, 1].map(|q| (l[1][q] >> s) as i32 - (l[0][q] >> s) as i32);
                let moved = DVec2::new(f64::from(l[1][0] as i32 - l[0][0] as i32), f64::from(l[1][1] as i32 - l[0][1] as i32));
                for c in cells(40) {
                    let p = plant(&k, turned, a, c, cell_m);
                    let q = plant(&k, turned, b, [c[0] - step[0], c[1] - step[1]], cell_m);
                    assert_eq!((p.id, p.draw, p.node), (q.id, q.draw, q.node), "cell {c:?} from {d:?}, turned {turned}");
                    assert!((p.off - q.off - moved).length() * u < 0.003 && p.h == q.h && p.r == q.r);
                }
            }
        }
    }
}

/// The shader counts cells in wrapping 32-bit integers. Where 4 I + 3 J or 4 J - 3 I passes 2^32 the
/// turned lattice would change its plants with the side the camera is on: no such line may cross
/// the land that has steppe.
#[test]
fn the_turned_lattice_does_not_wrap_in_the_valley() {
    let c = camera(DVec2::ZERO).1.steppe_ij;
    // 60 km of units on each side, seven units wide in the worst direction
    let reach = (60_000.0 / unit(&camera(DVec2::ZERO).1, false)) as i64 * 7;
    for v in [4 * i64::from(c[0]) + 3 * i64::from(c[1]), 4 * i64::from(c[1]) - 3 * i64::from(c[0])] {
        let r = v.rem_euclid(1 << 32);
        assert!(r > reach && r < (1 << 32) - reach, "wraps {:.0} km away", (r.min((1 << 32) - r)) as f64 / reach as f64 * 60.0);
    }
}

/// "0.1 to 0.2 shrubs per m2", and the shares the shader uses for its means count the same plants.
#[test]
fn spacing_is_the_density_the_mean_assumes() {
    let f = camera(DVec2::ZERO).1;
    let per_m2 = |k: &Kind| (0..2).map(|t| (f64::from(1u32 << k.shift[t]) * unit(&f, t == 1)).powi(-2)).sum::<f64>();
    let (shrub, tuft) = (per_m2(&kind(true)), per_m2(&kind(false)));
    let assumed = nums::<4>("float fs = 1.0 - exp(-shr * (");
    let grass = nums::<4>("float ft = 1.0 - exp(-grs * (");
    // numbers in order: per plant area from above, per cot, plants per m2
    assert!((shrub / assumed[2] - 1.0).abs() < 0.15, "{shrub:.3} cells per m2, the mean assumes {}", assumed[2]);
    assert!((tuft / grass[2] - 1.0).abs() < 0.15, "{tuft:.2} cells per m2, the mean assumes {}", grass[2]);
    // the share of cells with a plant is the density byte, and a sagebrush community gives 0.1 to 0.2
    let c = cover(shares("Inter-Mountain Basins Big Sagebrush Shrubland").map(|x| (x * 255.0 + 0.5) as u8), 128);
    let (k, cam) = (kind(true), cam_ij(&f));
    let (mut stands, mut n) = (0.0, 0.0);
    let mut nodes = std::collections::HashMap::new();
    for c0 in cells(150) {
        let p = plant(&k, false, cam, c0, 2.4);
        let d = *nodes.entry(p.node).or_insert_with(|| steppe::densities(&c, p.node[0] << 12, p.node[1] << 12, 0.0)[0]);
        stands += f64::from(u32::from(p.draw < u32::from(d)));
        n += 1.0;
    }
    let got = stands / n * shrub;
    assert!((0.08..0.22).contains(&got), "{got:.3} sagebrush per m2");
}

/// "plants thin out from 18 degrees" and none stand past "about 26 degrees".
#[test]
fn steep_ground_carries_no_plants() {
    let c = cover([128, 40, 12, 255], 128);
    let ij = cam_ij(&camera(DVec2::ZERO).1);
    let at = |deg: f64| steppe::densities(&c, ij[0], ij[1], (1.0 - deg.to_radians().cos()) as f32);
    assert_eq!(at(17.5)[..2], at(0.0)[..2]);
    assert!(at(22.0)[1] < at(0.0)[1] && at(22.0)[1] > 0, "{:?}", at(22.0));
    assert_eq!(at(26.5)[..2], [0, 0]);
}

/// "Forest, woodland, chaparral, alpine ground, rock, water and everything off the map have no
/// steppe": no plant is planted there either, whatever stands in the next cell.
#[test]
fn no_plants_off_the_map_or_in_the_forest() {
    let forest = cover([0; 4], 128);
    let c = cover([128, 40, 12, 255], 8);
    let ij = cam_ij(&camera(DVec2::ZERO).1);
    assert_eq!(steppe::densities(&forest, ij[0], ij[1], 0.0)[..2], [0, 0]);
    assert!(steppe::densities(&c, ij[0], ij[1], 0.0)[1] > 0);
    for d in [-5i32, 5, 40] {
        let off = [ij[0].wrapping_add_signed(d * 16384), ij[1]];
        assert_eq!(steppe::densities(&c, off[0], off[1], 0.0)[..2], [0, 0], "{d} cells from the middle of a map of 8");
        assert_eq!(steppe::densities(&c, ij[0], ij[1].wrapping_add_signed(d * 16384), 0.0)[..2], [0, 0]);
    }
}

/// "2.2 m nodes to 550 m, 8.8 m nodes to 2.2 km": spacing, reach, and the shader looks up no node the
/// grids do not hold.
#[test]
fn ground_grids_reach_as_stated() {
    let f = camera(DVec2::ZERO).1;
    let node = GROUND_SHIFT.map(|s| f64::from(1u32 << s) * unit(&f, false));
    assert!((node[0] - 2.2).abs() < 0.25 && (node[1] - 8.8).abs() < 1.0, "{node:?}");
    let reach = node.map(|m| m * GROUND_N as f64 / 2.0);
    assert!((reach[0] - 550.0).abs() < 70.0 && (reach[1] - 2200.0).abs() < 280.0, "{reach:?}");
    // the finer grid is left, and the coarser one faded out, at least two nodes before the edge
    let near = nums::<2>("max(q.x, q.y) < ");
    assert_eq!(near[1], f64::from(1u32 << GROUND_SHIFT[0]));
    let far = nums::<3>("return F.steppe_ej.w > -1e6 ? 1.0 - smooth01(");
    assert!(near[0] <= GROUND_N as f64 / 2.0 - 2.0 && far[1] <= GROUND_N as f64 / 2.0 - 2.0);
}

/// "Plant feet use one shared height grid": the foot the shader computes from the lattice frame is
/// the place on the planet that lattice point names. In height to 2 cm at 1 km; sideways by the frame's
/// stated d^2 / R.
#[test]
fn feet_stand_where_the_grid_says() {
    let (cam, f) = camera(DVec2::ZERO);
    let v = |a: [f32; 4]| DVec3::new(f64::from(a[0]), f64::from(a[1]), f64::from(a[2]));
    let up = v(f.steppe_up);
    let c = DVec2::new(f64::from(f.steppe_ij[0]) + f64::from(f.steppe_ri[3]), f64::from(f.steppe_ij[1]) + f64::from(f.steppe_rj[3]));
    let east = DVec3::new(-cam.y, cam.x, 0.0).normalize();
    let north = up.cross(east);
    for (d, high) in [(30.0, 0.002), (300.0, 0.005), (1000.0, 0.02), (2000.0, 0.08)] {
        for a in 0..8 {
            let (s, k) = (f64::from(a) * 0.785 + 0.1).sin_cos();
            let (lat, lon, _) = ecef_to_geodetic(cam + (east * k + north * s) * d);
            for h in [1290.0, 1300.0, 1330.0] {
                let real = geodetic_to_ecef(lat, lon, h) - cam;
                let off = lattice_ij(f.steppe_ij[2] as u8, cam + real) - c;
                let flat = v(f.steppe_ei) * off.x + v(f.steppe_ej) * off.y;
                let foot = flat + up * (h - 1301.7 - flat.dot(flat) / 12_742_000.0 - flat.dot(up));
                let miss = foot - real;
                assert!(miss.dot(up).abs() < high, "{d} m: {:.3} m in height", miss.dot(up));
                assert!((miss - up * miss.dot(up)).length() < 0.02 + 1.3 * d * d / 6.371e6, "{d} m: {miss:?}");
            }
        }
    }
}

/// "both reach below the ground so they never float" (steppe.slang): the lowest point of every head
/// is at or under the foot.
#[test]
#[ignore = "bug: sagebrush heads end 8% of their height above the ground; fixed by c082f3088 on swarm/valley-floor, drop this line with it"]
fn plants_stand_on_the_ground() {
    for shrub in [true, false] {
        let k = kind(shrub);
        assert!(2.0 * k.bv >= 1.0, "shrub {shrub}: a head reaches down to {:.2} of its height over the ground", 1.0 - 2.0 * k.bv);
    }
}

/// Hit or not for one ray at `g` = sine of its angle to level ground, through both lattices of a
/// stratum with density byte `d`, with unlimited steps. Twigs off: their noise has zero mean.
fn hits(k: &Kind, cam: [u32; 2], unit_m: f64, d: u32, g: f64, seed: u32) -> bool {
    let run = k.h[1] / g;
    let dir = DVec3::new((1.0 - g * g).sqrt(), 0.0, -g);
    let r = pcg3d([seed, 0x71, 0x9]);
    let az = half01(r[0]) * std::f64::consts::TAU;
    let start = DVec2::new(half01(r[1]) * 300.0, half01(r[2]) * 300.0);
    // in the ray's own axes: the ray runs along x from height h to 0
    (0..2).any(|t| {
        let turned = t == 1;
        let u = unit_m * if turned { 0.2 } else { 1.0 };
        let cell = f64::from(1u32 << k.shift[t]) * u;
        let (s, c) = az.sin_cos();
        let n = (run / cell).ceil() as i32 * 2 + 2;
        let mut seen = std::collections::HashSet::new();
        for i in 0..=n {
            let x = start + DVec2::new(c, s) * (run * f64::from(i) / f64::from(n));
            let at = (x / cell).floor().as_ivec2();
            for (a, b) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (0, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let id = [at.x + a, at.y + b];
                if !seen.insert(id) {
                    continue;
                }
                let l = if turned { turn(cam) } else { cam };
                let p = plant(k, turned, cam, id, cell);
                if p.draw >= d {
                    continue;
                }
                let base = l.map(|v| f64::from(v & ((1 << k.shift[t]) - 1)));
                let q = (p.off + DVec2::new(base[0], base[1])) * u - start;
                let foot = DVec3::new(q.x * c + q.y * s, q.y * c - q.x * s, 0.0);
                if head_hit(k, &p, foot, DVec3::new(0.0, 0.0, k.h[1]), dir) {
                    return true;
                }
            }
        }
        false
    })
}

/// The ray against the heads of a plant: ellipsoids, cut at `edge`.
fn head_hit(k: &Kind, p: &Plant, foot: DVec3, a: DVec3, d: DVec3) -> bool {
    (0..if k.shrub { 4 } else { 1 }).any(|b| {
        let v = (p.wide * 7.31 + f64::from(b) * 0.618).fract();
        let an = p.tone * 6.2832 + 2.0944 * f64::from(b);
        let (out, br, top) = match (k.shrub, b) {
            (false, _) => (0.0, p.r, p.h),
            (true, 0) => (0.0, 0.62 * p.r, p.h),
            _ => (0.46 * p.r, p.r * (0.40 + 0.14 * v), p.h * (0.60 + 0.35 * v)),
        };
        let bv = k.bv * top;
        let s = DVec3::new(1.0, 1.0, br / bv);
        let c = foot + DVec3::new(an.cos() * out, an.sin() * out, top - bv);
        let (rs, ds) = ((a - c) * s, d * s);
        let t = -rs.dot(ds) / ds.length_squared();
        let m2 = ((rs + ds * t) / br).length_squared();
        let enter = t - ((1.0 - m2).max(0.0) / ds.length_squared()).sqrt() * br;
        t > 0.0 && m2 < k.edge && (a + d * enter).z > 0.0
    })
}

/// "Each stratum fades to its projected mean (Boolean canopy)": the share of rays that meet a plant
/// is the share the mean assumes, from straight down to 1 degree.
#[test]
fn the_mean_covers_what_the_plants_cover() {
    let f = camera(DVec2::ZERO).1;
    let u = unit(&f, false);
    let mut bad = Vec::new();
    for shrub in [true, false] {
        let k = kind(shrub);
        let [a, b, n, _] = nums::<4>(if shrub { "float fs = 1.0 - exp(-shr * (" } else { "float ft = 1.0 - exp(-grs * (" });
        for share in if shrub { [0.15, 0.45] } else { [0.35, 0.65] } {
            for g in [1.0, 0.5, 0.2, 0.07, 0.03] {
                let rays = 3000;
                let got = (0..rays).filter(|&s| hits(&k, cam_ij(&f), u, (share * 256.0) as u32, g, s)).count() as f64 / f64::from(rays);
                let cot = (1.0f64 - g * g).sqrt() / g;
                let mean = 1.0 - (-share * (a + b * cot) * n).exp();
                eprintln!("{} share {share:.2} sine {g:.2}: plants {got:.3}, mean {mean:.3}", if shrub { "sage " } else { "grass" });
                if (got - mean).abs() > 0.10 {
                    bad.push(format!("shrub {shrub} share {share} sine {g}: {got:.3} against {mean:.3}"));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// "before its plants fall under a pixel": the fade ends while the mean plant is still a pixel wide.
#[test]
fn plants_fade_before_they_are_a_pixel() {
    for (shrub, mark) in [(true, "float ws = known * (1.0 - smooth01("), (false, "float wt = known * (1.0 - smooth01(")] {
        let k = kind(shrub);
        let end = nums::<2>(mark)[1];
        let t = if shrub { 1.0 / 3.0 } else { 0.5 }; // mean of tall^2, tall
        let h = k.h[0] + (k.h[1] - k.h[0]) * t;
        let size = (h * h * (k.r[0] + k.r[1])).sqrt(); // mean of height and width
        assert!(end <= size, "shrub {shrub}: drawn until a pixel is {end} m, the mean plant is {size:.2} m");
    }
}

/// Sagebrush, grass and bare soil share a pixel: each part lies in 0 to 1 and they sum to one.
#[test]
fn sage_grass_and_soil_sum_to_one() {
    // the two blends that make them parts of one whole
    assert!(SRC.contains("o.ratio = lerp(soil * 0.8, straw * 0.98, ft);") && SRC.contains("float3 mean_r = lerp(o.ratio, sage * 1.02, fs);"));
    let ([a, b, n, _], [c, d, m, _]) = (nums::<4>("float fs = 1.0 - exp(-shr * ("), nums::<4>("float ft = 1.0 - exp(-grs * ("));
    for shr in [0.0f64, 0.3, 1.0] {
        for grs in [0.0f64, 0.5, 1.0] {
            for g in [1.0f64, 0.1, 0.004] {
                let cot = (1.0 - g * g).sqrt() / g;
                let (fs, ft) = (1.0 - (-shr * (a + b * cot) * n).exp(), 1.0 - (-grs * (c + d * cot) * m).exp());
                let parts = [fs, (1.0 - fs) * ft, (1.0 - fs) * (1.0 - ft)];
                assert!(parts.iter().all(|p| (0.0..=1.0).contains(p)) && (parts.iter().sum::<f64>() - 1.0).abs() < 1e-12);
            }
        }
    }
    // and what lib.rs bakes never passes a whole cell
    for v in [[255u8; 4], [215, 240, 0, 255], [66, 13, 191, 255]] {
        let c = cover(v, 64);
        let ij = cam_ij(&camera(DVec2::ZERO).1);
        for q in cells(20) {
            let d = steppe::densities(&c, ij[0].wrapping_add_signed(q[0] * 9973), ij[1].wrapping_add_signed(q[1] * 9973), 0.0);
            assert!(d[1] < 255, "bare soil left between the tussocks: {d:?}");
        }
    }
}

/// "A ray that skims a nearer rise is marched there first (16 samples of the grid find it)": rises
/// 3 m high and 80 m through, 1 m under the ray, wherever they stand before ground 1 km away.
#[test]
#[ignore = "bug: samples lie 47% of the distance apart, so most such rises are missed and their plants are cut off"]
fn a_nearer_rise_is_found() {
    let [first] = nums::<1>("float from = 0.0, to = far;\n    float t = ");
    assert!(SRC.contains("float k = pow(max(far / 3.0, 1.0), 1.0 / 15.0);") && SRC.contains("i < 16u"));
    let far: f64 = 1000.0;
    let k = (far / first).powf(1.0 / 15.0);
    let mut missed = Vec::new();
    let mut n = 0;
    for at in (60..900).step_by(20).map(f64::from) {
        n += 1;
        // ground under the ray by `gap` metres: 1 m at the top of the rise, 4 m away from it
        let gap = |t: f64| 4.0 - 3.0 * (-((t - at) / 40.0).powi(2)).exp();
        if !(0..16).any(|i| gap(first * k.powi(i)) < kind(true).h[1]) {
            missed.push(at);
        }
    }
    assert!(missed.is_empty(), "{} of {n} rises missed: {missed:?}", missed.len());
}

/// "It is shading only: no depth and no geometry."
#[test]
fn the_steppe_writes_no_depth() {
    for s in [SRC, MATERIALS] {
        assert!(!s.contains("SV_Depth") && !s.contains("[shader(\"vertex\")]"));
    }
}

/// "`Materials::sage_near` holds [the hand-over], and it stays at 0 until those crowns are merged": when
/// `shrubs` draws sagebrush, the app has to hold the marched one back, or the ground carries both.
#[test]
fn sagebrush_is_drawn_once() {
    let read = |p: &str| std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(p)).unwrap();
    let drawn = read("../shrubs/src/lib.rs").contains("pub const SAGE_ON: bool = true") || std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../shrubs/src/steppe.rs").exists();
    let held = read("../../apps/stw/src/engine.rs").contains("sage_near.set(");
    assert_eq!(drawn, held, "shrubs draws sagebrush: {drawn}; the app holds the marched one back: {held}");
}
