//! Great walls as their own surface (ADR 0190): pure functions of planet-lattice addresses, the
//! terrain and the rock field.
//!
//! A height field stretches on a wall and has no roofs. Here the steep ground is meshed again in a
//! frame that lies in the wall (along the strike, up the dip, and out) and pushed outwards by what
//! the beds do: hard beds stand out with upright faces, weak ones recede under roofs, joints cut
//! buttresses and chimneys, and the set-back between two beds is a ledge. The push is a function of
//! the point's place in the bedding frame, not of the wall, so a corner shows the same beds on both
//! sides and every tile and level of detail samples one surface.
//!
//! The mesh starts and ends below the terrain, which stays underneath: the border is where the two
//! surfaces cross, so it is closed whatever the terrain's own level of detail.

use glam::{DVec2, DVec3, IVec3};
use stw_planet_shape::{cell_metrics, finest_to_normal, geodetic_from_normal, geodetic_to_ecef, CellKey};

use crate::talus::{GroundFn, RockFn};

/// Coarsest and finest tile levels (76 m and 9.5 m) and quads per side: cells of 2.4 to 0.3 m.
pub const COARSE: u8 = 17;
pub const FINE: u8 = 20;
pub const QUADS: usize = 32;
/// Vertices per side with the skirt around the tile.
pub const SIDE: usize = QUADS + 3;
/// Most a wall stands out from the terrain (m).
pub const OUT_MAX: f64 = 6.0;
/// How deep the mesh lies under ground that is no wall (m).
const SUNK: f64 = 0.9;
/// Level the wall's lie is measured at (nodes 4.8 m apart), and level of the ground it stands on.
const LIE: u8 = 21;
const BASE: u8 = 22;
/// Cells kept past the rim: how far the horizons look.
const PAD: usize = 7;
const W: usize = QUADS + 1 + 2 * PAD;

/// (level, face, i, j) of a tile.
pub type WallKey = (u8, u8, u32, u32);

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct WallVertex {
    /// From the tile's origin (ECEF axes, m).
    pub pos: [f32; 3],
    /// Shading normal, snorm 16 octahedral.
    pub normal: u32,
    /// Outward direction (snorm 8 x 3) and how far this point stands out (0 to 8 m).
    pub out: u32,
    /// Sine of the horizon in eight directions around `out`, 4 bits each, from the strike on.
    pub horizon: u32,
    /// Weathering (bits 0..8), wall share (8..16).
    pub mark: u32,
}

pub struct WallMesh {
    pub origin: DVec3,
    pub radius: f64,
    pub verts: Vec<WallVertex>,
}

fn hash(v: [u32; 3]) -> [u32; 3] {
    stw_procgen_core::noise::pcg3d(v)
}
fn u01(h: u32) -> f64 {
    h as f64 / 4_294_967_296.0
}
fn ramp(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Vector value noise in [-1, 1] on cells of 2^w / 256 m.
fn vnoise(p: DVec3, w: u32, salt: u32) -> DVec3 {
    let u = p * 256.0;
    let f = u.floor();
    let (c, size) = (f.as_ivec3(), (1u32 << w) as f64);
    let cell = c >> w as i32;
    let t = ((c & ((1 << w) - 1)).as_dvec3() + (u - f)) / size;
    let t = t * t * (3.0 - 2.0 * t);
    let mut out = DVec3::ZERO;
    for k in 0..8 {
        let o = IVec3::new(k & 1, (k >> 1) & 1, k >> 2);
        let h = hash([(cell.x + o.x) as u32 ^ salt, (cell.y + o.y) as u32, (cell.z + o.z) as u32]);
        let g = |a: f64, o: i32| if o == 1 { a } else { 1.0 - a };
        out += DVec3::from_array(h.map(|h| (h >> 8) as f64)) * (g(t.x, o.x) * g(t.y, o.y) * g(t.z, o.z) / 8_388_608.0);
    }
    out - DVec3::ONE
}

/// Where the beds were measured: latitude, longitude, dip and dip azimuth (degrees). A wall takes
/// the nearest: Olympus from lidar facets (geology's BED_DIP), Lake Blanche read from the ledges
/// of Sundial in photos 06 and 12 (a guess to about 10 degrees until a map is in the data).
const BEDS: [(f64, f64, f64, f64); 2] = [(40.6566, -111.7712, 52.7, 340.1), (40.5980, -111.6850, 24.0, 50.0)];

/// Bedding frame: origin and unit normals of the two joint sets and the beds.
#[derive(Clone, Copy)]
struct Beds {
    anchor: DVec3,
    axes: [DVec3; 3],
}
fn beds(k: usize) -> Beds {
    let (la, lo) = (BEDS[k].0.to_radians(), BEDS[k].1.to_radians());
    let up = DVec3::new(la.cos() * lo.cos(), la.cos() * lo.sin(), la.sin());
    let east = DVec3::new(-lo.sin(), lo.cos(), 0.0);
    let north = up.cross(east);
    let (dip, az) = (BEDS[k].2.to_radians(), BEDS[k].3.to_radians());
    let toward = east * az.sin() + north * az.cos();
    let bed = up * dip.cos() + toward * dip.sin();
    let along = up.cross(toward).normalize();
    Beds { anchor: geodetic_to_ecef(la, lo, 2800.0), axes: [along, bed.cross(along), bed] }
}
impl Beds {
    fn local(&self, v: DVec3) -> DVec3 {
        DVec3::new(self.axes[0].dot(v), self.axes[1].dot(v), self.axes[2].dot(v))
    }
    fn world(&self, v: DVec3) -> DVec3 {
        self.axes[0] * v.x + self.axes[1] * v.y + self.axes[2] * v.z
    }
}

/// Jittered planes `size` apart: the slab x lies in, as (number, from, to).
fn slab(x: f64, size: f64, key: [u32; 2]) -> (i32, f64, f64) {
    let at = |k: i32| (k as f64 + 0.62 * (u01(hash([k as u32, key[0], key[1]])[0]) - 0.5)) * size;
    let mut k = (x / size).floor() as i32;
    if x < at(k) {
        k -= 1;
    } else if x >= at(k + 1) {
        k += 1;
    }
    (k, at(k), at(k + 1))
}

/// Mean thickness of the beds and spacing of both joint sets (m), coarse to fine.
const SIZE: [[f64; 3]; 3] = [[21.0, 27.0, 13.0], [6.5, 8.0, 3.6], [2.3, 2.9, 1.1]];

/// What the beds do at a place: how far they stand out, the slope of that in the bedding frame, the
/// nearest planes (bed, joint) of the finest level that shows, and the face's weathering.
struct Push {
    out: f64,
    slope: DVec3,
    /// Signed way to the nearest bed plane, and to the nearest joint of each set (m).
    near: DVec3,
    past: f64,
}

/// `retreat`: how far the ground falls back per metre across the beds, `show`: what of each level
/// the mesh can carry.
fn push(q: DVec3, retreat: f64, show: [f64; 3]) -> Push {
    let mut p = Push { out: 0.0, slope: DVec3::ZERO, near: DVec3::splat(1e9), past: 0.3 };
    let mut key = [0x57a1u32, 0];
    let mut calm = 1.0;
    let mut lean = [0.0, 0.0];
    for (l, s) in SIZE.iter().enumerate() {
        if show[l] <= 0.0 {
            break;
        }
        let salt = (l as u32 + 1) << 20;
        // beds run on through the joints of their own level, but not through those of the level above
        let (kz, z0, z1) = slab(q.z, s[2], [salt ^ 3, key[1]]);
        let bed = hash([kz as u32, salt, key[1]]);
        // the joints of each bed lean their own way
        if l < 2 {
            let h = hash([kz as u32, salt ^ 5, key[1]]);
            lean = [0.7 * (u01(h[0]) - 0.5), 0.7 * (u01(h[1]) - 0.5)];
        }
        let skew = [lean[0] * (q.z - z0), lean[1] * (q.z - z0)];
        // joints of the great beds are shared by two or three of them
        let own = if l == 0 { kz.div_euclid(2) as u32 } else { bed[2] };
        let (kx, x0, x1) = slab(q.x + skew[0], s[0], [salt ^ 1, own]);
        let (ky, y0, y1) = slab(q.y + skew[1], s[1], [salt ^ 2, own]);
        let h = hash([kx as u32 ^ bed[1], ky as u32, kz as u32 ^ salt]);
        let g = hash([h[0], h[1], salt ^ 7]);
        let w = show[l] * calm;
        let near = |a: f64, b: f64, x: f64| if x - a < b - x { a - x } else { b - x };
        if show[l] > 0.5 {
            let n = DVec3::new(near(x0, x1, q.x + skew[0]), near(y0, y1, q.y + skew[1]), near(z0, z1, q.z));
            for a in 0..3 {
                if n[a].abs() < p.near[a].abs() {
                    p.near[a] = n[a];
                }
            }
        }
        let weak = u01(bed[0]) < [0.24, 0.22, 0.15][l];
        // an upright face within the bed, so the ground's own slope becomes the ledge on top
        let upright = [0.42, 0.50, 0.08][l] * retreat * w;
        let face = u01(h[2]);
        match l {
            0 => {
                p.out += w * if weak { 0.15 } else { 0.5 + 2.1 * face };
                calm = if u01(g[2]) < 0.35 { 0.35 } else { 1.0 };
                // a chimney along some of the great joints, open at one side of the plane
                let open = |k: i32, a: u32| {
                    let c = hash([k as u32, own, salt ^ a]);
                    if u01(c[0]) < 0.45 { 0.35 + 1.3 * u01(c[1]) } else { 0.0 }
                };
                let gap = (q.x + skew[0] - x0 - open(kx, 11)).min(q.y + skew[1] - y0 - open(ky, 12));
                if gap < 0.0 {
                    p.out = 0.1;
                    p.past = 0.62;
                    return p;
                }
            }
            1 => {
                p.out += w * if weak { -0.75 } else { 1.0 * face - 0.2 };
                // the face it broke along
                let t = DVec3::new(u01(g[0]) - 0.5, u01(g[1]) - 0.5, 0.6 * (u01(g[2]) - 0.5)) * (0.34 * w);
                let mid = DVec3::new(0.5 * (x0 + x1) - skew[0], 0.5 * (y0 + y1) - skew[1], 0.5 * (z0 + z1));
                p.out += t.dot(q - mid);
                p.slope += t;
            }
            _ => p.out += w * if weak { -0.25 } else { 0.34 * face - 0.1 },
        }
        if !weak {
            p.out += upright * (q.z - z0 - 0.5 * (z1 - z0));
            p.slope.z += upright;
        }
        if l < 2 {
            p.past = if weak { 0.58 } else { [0.10, 0.28, 0.30, 0.42, 0.30, 0.45, 0.28, 0.85][(h[1] >> 29) as usize] };
        }
        key = [h[0], h[2]];
        if l == 0 {
            key[1] = bed[2]; // the smaller beds run on past the great joints
        }
    }
    let raw = p.out;
    p.out = raw.clamp(0.1, OUT_MAX - 0.5);
    if raw != p.out {
        p.slope = DVec3::ZERO;
    }
    p
}

/// How much of a wall the ground is: 0 on slopes that hold soil, 1 on rock of about 55 degrees.
pub fn wall_share(cos: f64, rock: f64, lith: u8) -> f64 {
    if lith < 2 {
        return 0.0;
    }
    ramp(0.70, 0.60, cos) * ramp(0.02, 0.16, rock + 0.5 * ramp(0.62, 0.5, cos))
}

pub struct Walls {
    ground: GroundFn,
    rock: RockFn,
    beds: [Beds; BEDS.len()],
}

/// A point of the wall before it is packed.
#[derive(Clone, Copy)]
struct Point {
    p: DVec3,
    n: DVec3,
    o: DVec3,
    out: f64,
    past: f64,
    share: f64,
}

impl Walls {
    pub fn new(ground: GroundFn, rock: RockFn) -> Self {
        Walls { ground, rock, beds: std::array::from_fn(beds) }
    }

    fn place(face: u8, i: i64, j: i64, h: f64) -> DVec3 {
        let (la, lo) = geodetic_from_normal(finest_to_normal(face, i as u64, j as u64));
        geodetic_to_ecef(la, lo, h)
    }

    /// Middle of a tile, and whether any of it is a wall.
    pub fn look(&self, key: WallKey) -> (DVec3, bool) {
        let (level, face, ti, tj) = key;
        let s = 1i64 << (32 - level);
        let (i0, j0) = (ti as i64 * s, tj as i64 * s);
        let (ci, cj) = (i0 + s / 2, j0 + s / 2);
        let mid = Self::place(face, ci, cj, (self.ground)(face, ci as u64, cj as u64, BASE).0);
        let steps = 1i64 << (LIE - level).max(1);
        let any = (0..=steps).any(|a| {
            (0..=steps).any(|b| {
                let (i, j) = ((i0 + a * s / steps) as u64, (j0 + b * s / steps) as u64);
                let cos = (self.ground)(face, i, j, LIE).1.dot(finest_to_normal(face, i, j));
                cos < 0.70 && {
                    let (r, l) = (self.rock)(face, i, j);
                    wall_share(cos, r, l) > 0.0
                }
            })
        });
        (mid, any)
    }

    pub fn tile(&self, key: WallKey) -> WallMesh {
        let (level, face, ti, tj) = key;
        let s = 1i64 << (32 - level as i64 - QUADS.trailing_zeros() as i64);
        let (i0, j0) = ((ti as i64) << (32 - level), (tj as i64) << (32 - level));
        let (ci, cj) = (i0 + s * QUADS as i64 / 2, j0 + s * QUADS as i64 / 2);
        let origin = Self::place(face, ci, cj, (self.ground)(face, ci as u64, cj as u64, BASE).0);
        let up = finest_to_normal(face, ci as u64, cj as u64);

        // the lie of the wall: normals and share on a fixed lattice, the same for every tile level
        let ls = 1i64 << (32 - LIE);
        let (a0, b0) = ((i0 - PAD as i64 * s).div_euclid(ls), (j0 - PAD as i64 * s).div_euclid(ls));
        let nl = ((((W - 1) as i64 * s) / ls) + 3) as usize;
        let lie: Vec<(DVec3, f64)> = (0..nl * nl)
            .map(|k| {
                let (i, j) = (((a0 + (k % nl) as i64) * ls) as u64, ((b0 + (k / nl) as i64) * ls) as u64);
                let n = (self.ground)(face, i, j, LIE).1;
                let (r, l) = (self.rock)(face, i, j);
                (n, wall_share(n.dot(up), r, l))
            })
            .collect();
        let lie_at = |i: i64, j: i64| {
            let (x, y) = ((i - a0 * ls) as f64 / ls as f64, (j - b0 * ls) as f64 / ls as f64);
            let (a, b) = (x as usize, y as usize);
            let (tx, ty) = (x - a as f64, y - b as f64);
            let (mut n, mut w) = (DVec3::ZERO, 0.0);
            for (k, g) in [(0, (1.0 - tx) * (1.0 - ty)), (1, tx * (1.0 - ty)), (nl, (1.0 - tx) * ty), (nl + 1, tx * ty)] {
                n += lie[b * nl + a + k].0 * g;
                w += lie[b * nl + a + k].1 * g;
            }
            (n.normalize(), w)
        };

        // the ground, and its step per cell
        let ground: Vec<DVec3> = (0..W * W)
            .map(|k| {
                let (i, j) = (i0 + ((k % W) as i64 - PAD as i64) * s, j0 + ((k / W) as i64 - PAD as i64) * s);
                Self::place(face, i, j, (self.ground)(face, i as u64, j as u64, BASE).0) - origin
            })
            .collect();
        let step = |x: usize, y: usize| {
            let g = |x: usize, y: usize| ground[y * W + x];
            let (x0, x1, y0, y1) = (x.max(1) - 1, (x + 1).min(W - 1), y.max(1) - 1, (y + 1).min(W - 1));
            ((g(x1, y) - g(x0, y)) / (x1 - x0) as f64, (g(x, y1) - g(x, y0)) / (y1 - y0) as f64)
        };
        let first = (0..BEDS.len()).min_by(|&a, &b| (self.beds[a].anchor - origin).length().total_cmp(&(self.beds[b].anchor - origin).length())).unwrap();
        let bed = &self.beds[first];
        let points: Vec<Point> = (0..W * W)
            .map(|k| {
                let (x, y) = (k % W, k / W);
                let (i, j) = (i0 + (x as i64 - PAD as i64) * s, j0 + (y as i64 - PAD as i64) * s);
                let (lie, share) = lie_at(i, j);
                self.point(bed, origin, up, ground[k], step(x, y), lie, share)
            })
            .collect();

        let mut verts = Vec::with_capacity(SIDE * SIDE);
        let mut radius = 0.0f64;
        for y in 0..SIDE {
            for x in 0..SIDE {
                let c = |v: usize| (v.max(1) - 1).min(QUADS) + PAD;
                let (cx, cy) = (c(x), c(y));
                let v = points[cy * W + cx];
                let skirt = x == 0 || y == 0 || x == SIDE - 1 || y == SIDE - 1;
                let cell = step(cx, cy).0.length().max(step(cx, cy).1.length());
                let p = if skirt { v.p - v.o * (0.6 + 0.8 * cell) } else { v.p };
                radius = radius.max(p.length());
                let horizon = if v.share > 0.0 { horizons(&points, step(cx, cy), cx, cy) } else { 0 };
                verts.push(WallVertex {
                    pos: p.as_vec3().to_array(),
                    normal: oct(v.n),
                    out: snorm8(v.o) | (((v.out / 8.0).clamp(0.0, 1.0) * 255.0) as u32) << 24,
                    horizon,
                    mark: (v.past * 255.0) as u32 | ((v.share * 255.0) as u32) << 8,
                });
            }
        }
        WallMesh { origin, radius, verts }
    }

    #[allow(clippy::too_many_arguments)]
    fn point(&self, bed: &Beds, origin: DVec3, up: DVec3, ground: DVec3, step: (DVec3, DVec3), lie: DVec3, share: f64) -> Point {
        let flat = lie - up * lie.dot(up);
        // out of the wall, nearly level: that is what makes an upright face and a roof
        let o = (flat.normalize_or(lie) + 0.18 * up).normalize();
        let n = step.0.cross(step.1).normalize();
        let n = if n.dot(up) < 0.0 { -n } else { n };
        if share <= 0.0 {
            return Point { p: ground - lie * SUNK, n, o, out: -SUNK, past: 0.3, share };
        }
        let rise = (up - lie * lie.dot(up)).normalize();
        let across = bed.axes[2].dot(rise);
        let retreat = (-o.dot(rise) / across.max(0.3)).clamp(0.0, 0.9) * ramp(0.05, 0.35, across);
        let at = bed.local(origin - bed.anchor + ground);
        let mut q = at + vnoise(at, 13, 0x91) * 1.7 + vnoise(at, 11, 0x92) * 0.65 + vnoise(at, 9, 0x93) * 0.16;
        // the widest step between two neighbours, across the beds and along them
        let cell = step.0.length().max(step.1.length());
        let show: [f64; 3] = std::array::from_fn(|l| 1.0 - ramp(0.42 * SIZE[l][2], 0.80 * SIZE[l][2], 0.7 * cell));
        let f = push(q, retreat, show);
        // a vertex near an edge moves onto it, on its own side, so edges are lines and not saw teeth
        let mut moved = DVec3::ZERO;
        let joint = if bed.axes[0].cross(lie).length() > bed.axes[1].cross(lie).length() { 0 } else { 1 };
        for a in [2, joint] {
            let e = bed.axes[a] - lie * lie.dot(bed.axes[a]);
            let l2 = e.length_squared();
            let reach = 0.52 * step.0.dot(bed.axes[a]).abs().max(step.1.dot(bed.axes[a]).abs());
            let d = f.near[a];
            if l2 > 0.12 && d.abs() < reach {
                q[a] += d - 0.012 * d.signum();
                moved += e * (d / l2);
            }
        }
        let f = push(q, retreat, show);
        let out = share * (f.out + 0.35) - SUNK * (1.0 - share);
        // the displaced surface's tangents
        let g = bed.world(f.slope) * share;
        let (ta, tb) = (n.cross(o).normalize_or(n.any_orthonormal_vector()), n);
        let tb = tb.cross(ta);
        let m = (ta + o * g.dot(ta)).cross(tb + o * g.dot(tb)).normalize();
        let m = if m.dot(n) < 0.0 { -m } else { m };
        Point { p: ground + moved + o * out, n: m, o, out, past: f.past, share }
    }
}

/// Sine of the horizon around a point's `out` in eight directions from the strike on.
fn horizons(points: &[Point], step: (DVec3, DVec3), x: usize, y: usize) -> u32 {
    let c = points[y * W + x];
    let (ts, tu) = tangents(c.o);
    let (aa, ab, bb) = (step.0.length_squared(), step.0.dot(step.1), step.1.length_squared());
    let det = (aa * bb - ab * ab).max(1e-9);
    let at = |fx: f64, fy: f64| {
        let (a, b) = ((fx as usize).min(W - 2), (fy as usize).min(W - 2));
        let (tx, ty) = (fx - a as f64, fy - b as f64);
        let g = |a: usize, b: usize| points[b * W + a].p;
        (g(a, b) * (1.0 - tx) + g(a + 1, b) * tx) * (1.0 - ty) + (g(a, b + 1) * (1.0 - tx) + g(a + 1, b + 1) * tx) * ty
    };
    let mut word = 0;
    for k in 0..8u32 {
        let (s, co) = (k as f64 * std::f64::consts::FRAC_PI_4).sin_cos();
        let d = ts * co + tu * s;
        // the way on the ground's lattice that leads there, one metre long
        let (da, db) = (step.0.dot(d), step.1.dot(d));
        let v = DVec2::new((bb * da - ab * db) / det, (aa * db - ab * da) / det);
        let most = (PAD as f64 - 1.0) / v.abs().max_element().max(1e-6);
        let mut h = 0.0f64;
        for r in [0.09, 0.2, 0.4, 0.68, 1.0] {
            let w = v * (r * most.min(12.0));
            let e = at(x as f64 + w.x, y as f64 + w.y) - c.p;
            h = h.max(e.dot(c.o) / e.length().max(0.05));
        }
        word |= ((h.clamp(0.0, 1.0) * 15.0).round() as u32) << (4 * k);
    }
    word
}

/// Along the strike and up the wall, for an outward direction (wall.slang does the same).
fn tangents(o: DVec3) -> (DVec3, DVec3) {
    // the planet's axis stands in for the vertical: the same on both sides of every border
    let ts = DVec3::Z.cross(o).normalize_or(DVec3::X);
    (ts, o.cross(ts))
}

fn oct(n: DVec3) -> u32 {
    let l = n.x.abs() + n.y.abs() + n.z.abs();
    let (mut x, mut y) = (n.x / l, n.y / l);
    if n.z < 0.0 {
        (x, y) = ((1.0 - y.abs()).copysign(x), (1.0 - x.abs()).copysign(y));
    }
    let q = |v: f64| ((v * 32767.0).round() as i32 as u32) & 0xffff;
    q(x) | q(y) << 16
}
fn snorm8(n: DVec3) -> u32 {
    let q = |v: f64| ((v * 127.0).round() as i32 as u32) & 0xff;
    q(n.x) | q(n.y) << 8 | q(n.z) << 16
}

/// Rough half width of a tile (m).
pub fn tile_reach(key: WallKey) -> f64 {
    let (a, b, _) = cell_metrics(CellKey::new(key.1, key.0, key.2, key.3));
    0.75 * a.max(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use stw_planet_shape::normal_to_key;

    /// A slope through the Lake Blanche anchor that falls west, upright share `deg`, flat below 20 m.
    fn walls(deg: f64) -> Walls {
        let (la0, lo0) = (BEDS[1].0.to_radians(), BEDS[1].1.to_radians());
        let o = geodetic_to_ecef(la0, lo0, 2800.0);
        let east = DVec3::new(-lo0.sin(), lo0.cos(), 0.0);
        let up = DVec3::new(la0.cos() * lo0.cos(), la0.cos() * lo0.sin(), la0.sin());
        let tilted = (up * deg.to_radians().cos() - east * deg.to_radians().sin()).normalize();
        let ground = move |f: u8, i: u64, j: u64, _: u8| {
            let (la, lo) = geodetic_from_normal(finest_to_normal(f, i, j));
            let x = (geodetic_to_ecef(la, lo, 2800.0) - o).dot(east);
            if x < -20.0 { (2800.0 - 20.0 * deg.to_radians().tan(), up) } else { (2800.0 + x * deg.to_radians().tan(), tilted) }
        };
        Walls::new(Arc::new(ground), Arc::new(|_, _, _| (0.8, 2)))
    }
    fn key(level: u8) -> WallKey {
        let o = beds(1).anchor;
        let k = normal_to_key(DVec3::new(o.x, o.y, o.z * 1.006_739_50).normalize(), level).0;
        (level, k.face, k.i, k.j)
    }
    fn at(m: &WallMesh, x: usize, y: usize) -> DVec3 {
        m.origin + glam::Vec3::from_array(m.verts[(y + 1) * SIDE + x + 1].pos).as_dvec3()
    }

    #[test]
    fn neighbours_share_their_border() {
        let w = walls(65.0);
        for level in COARSE..=FINE {
            let k = key(level);
            let (a, b, c) = (w.tile(k), w.tile((k.0, k.1, k.2 + 1, k.3)), w.tile((k.0, k.1, k.2, k.3 + 1)));
            for t in 0..=QUADS {
                assert!((at(&a, QUADS, t) - at(&b, 0, t)).length() < 2e-3, "level {level} i border {t}");
                assert!((at(&a, t, QUADS) - at(&c, t, 0)).length() < 2e-3, "level {level} j border {t}");
            }
        }
    }

    #[test]
    fn same_address_same_mesh() {
        let (a, b) = (walls(62.0), walls(62.0));
        assert_eq!(a.tile(key(19)).verts, b.tile(key(19)).verts);
    }

    /// Never higher over the ground, or farther out of it, than its limit; buried where it is no wall.
    #[test]
    fn stays_within_its_limit() {
        for deg in [30.0, 50.0, 60.0, 72.0] {
            let w = walls(deg);
            let up = finest_to_normal(key(19).1, (key(19).2 as u64) << 13, (key(19).3 as u64) << 13);
            for d in -2i64..=2 {
                let k = key(19);
                let k = (k.0, k.1, (k.2 as i64 + d) as u32, k.3);
                let m = w.tile(k);
                let s = 1i64 << (32 - 19 - 5);
                for y in 0..=QUADS {
                    for x in 0..=QUADS {
                        let (i, j) = (((k.2 as i64) << 13) + x as i64 * s, ((k.3 as i64) << 13) + y as i64 * s);
                        let g = Walls::place(k.1, i, j, (w.ground)(k.1, i as u64, j as u64, BASE).0);
                        let v = at(&m, x, y) - g;
                        // the vertex may slide along the ground by up to about half a cell
                        assert!(v.length() < OUT_MAX + 2.5, "{deg} deg: {} m", v.length());
                        let n = (w.ground)(k.1, i as u64, j as u64, LIE).1;
                        assert!(v.dot(n) < OUT_MAX, "{deg} deg: {} m out", v.dot(n));
                        if deg < 40.0 {
                            assert!(v.dot(up) < -0.5, "no wall, but {} m up", v.dot(up));
                        }
                    }
                }
            }
        }
    }

    /// A 65 degree slope gets upright faces, ledges and roofs.
    #[test]
    fn has_ledges_and_roofs() {
        let w = walls(65.0);
        let k = key(19);
        let (mut roof, mut ledge, mut upright, mut all) = (0, 0, 0, 0);
        for d in 0..3 {
            let m = w.tile((k.0, k.1, k.2 + d, k.3));
            let up = m.origin.normalize();
            for y in 0..QUADS {
                for x in 0..QUADS {
                    let (a, b, c) = (at(&m, x, y), at(&m, x + 1, y), at(&m, x, y + 1));
                    let mut f = (b - a).cross(c - a);
                    let o = {
                        let v = m.verts[(y + 1) * SIDE + x + 1].out;
                        DVec3::new((v as u8 as i8) as f64, ((v >> 8) as u8 as i8) as f64, ((v >> 16) as u8 as i8) as f64)
                    };
                    let area = f.length();
                    f /= area.max(1e-9);
                    let _ = o;
                    // the lattice is right handed on this face, so f points out of the ground
                    let z = f.dot(up);
                    all += 1;
                    roof += (z < -0.2) as u32;
                    ledge += (z > 0.75) as u32;
                    upright += (z.abs() < 0.2) as u32;
                }
            }
        }
        println!("roof {roof} ledge {ledge} upright {upright} of {all}");
        assert!(roof * 50 > all && ledge * 20 > all && upright * 5 > all, "roof {roof} ledge {ledge} upright {upright} of {all}");
    }
}
