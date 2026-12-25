//! Landscape bounce light (ADR 0171): sunlight and skylight reflected by the land around a
//! point, from metres past the screen pass's reach (ADR 0115) to tens of kilometres.
//!
//! A clipmap of [`LEVELS`] grids of `N` x `N` probes on the terrain's own cube-sphere cells
//! (level `finest` and coarser). Each probe marches [`RAYS`] fixed directions over the height
//! grids once ([`Clip::trace`]) and keeps only which cell each ray met, so a new sun, season or
//! snow cover needs [`Clip::solve`] alone. The result per probe is irradiance as a function of
//! the receiver's normal, `E(n) = c0 + c1 . n` (first-order spherical harmonics, corrected to be
//! exact on the ground's own normal), per unit of beam (sun part) and of open-sky irradiance (sky
//! part): the shader scales both by the frame's own sun, cloud and sky.
//!
//! Everything is a function of the cell addresses, the data and the sun direction (rule 3).

use glam::{DMat2, DMat3, DVec2, DVec3, Vec2, Vec3};
use stw_planet_shape::{WGS84, enu_basis, finest_to_normal, normal_to_key};

/// Probes per side of a level, levels, and rays per probe.
pub const N: usize = 192;
pub const LEVELS: usize = 7;
pub const RAYS: usize = 64;
/// Bounces followed. Ground sees at most about half its sky blocked, so what is left after k
/// bounces is below (albedo / 2)^k: 0.3% for fresh snow after 8.
const BOUNCES: usize = 8;
/// The origin of every level moves in steps of this many of its cells.
const SNAP: i64 = 16;
/// Probes sit this far above the ground (m): over brush and grass, below tree tops.
const LIFT_M: f32 = 2.0;
const MISS: u32 = u32::MAX;
const EARTH_R: f32 = 6.371e6;

/// The land the probes stand on. Coordinates are level-`level` cells, sample at c + 1/2.
pub trait Ground: Sync {
    fn height(&self, face: u8, level: u8, x: f64, y: f64) -> f32;
    /// Diffuse reflectance, linear rgb.
    fn albedo(&self, face: u8, level: u8, x: f64, y: f64) -> [f32; 3];
}

/// Where the clipmap's grids lie.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub face: u8,
    pub finest: u8,
    /// Cell address of each level's probe (0, 0).
    pub origin: [[i64; 2]; LEVELS],
}

impl Place {
    /// The grids around the ground under geodetic normal `n`, the finest at level `finest` (14 or
    /// more: a face must be wider than the coarsest grid). Near a face edge they stop at it.
    pub fn around(n: DVec3, finest: u8) -> Self {
        let (k, _) = normal_to_key(n, 32);
        let origin = std::array::from_fn(|l| {
            let sh = 32 - (finest as u32 - l as u32);
            let last = (1i64 << (32 - sh)) - N as i64;
            [k.i, k.j].map(|v| (((v as i64 >> sh) + SNAP / 2).div_euclid(SNAP) * SNAP - N as i64 / 2).clamp(0, last))
        });
        Self { face: k.face, finest, origin }
    }
}

/// A placed clipmap with its ground and the cells its rays met.
pub struct Clip {
    pub place: Place,
    /// Surface point of the frame's origin, its east, north, up basis (ECEF).
    pub centre: DVec3,
    pub enu: DMat3,
    /// Finest-unit address of the centre.
    unit: DVec2,
    /// East and north metres per finest-level cell step in i and j.
    m: DMat2,
    /// Finest-level cells from the centre -> probe index of each level: x / 2^l + off.
    off: [Vec2; LEVELS],
    cell_m: f32,
    h: Vec<f32>,
    nrm: Vec<Vec3>,
    top: f32,
    hits: Vec<u32>,
    dirs: [Vec3; RAYS],
}

/// One probe: c0, then c1 (ECEF axes), for the sun part (r, g, b) and the sky part (r, g, b).
pub type Probe = [[f32; 4]; 6];

fn rows<T: Send>(out: &mut [T], row: usize, threads: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let per = (out.len() / row).div_ceil(threads.max(1)) * row;
    std::thread::scope(|s| {
        for (k, part) in out.chunks_mut(per).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (r, line) in part.chunks_mut(row).enumerate() {
                    f(k * per / row + r, line);
                }
            });
        }
    });
}

impl Clip {
    /// Reads the heights and marches every probe's rays.
    pub fn trace(place: Place, ground: &impl Ground, threads: usize) -> Self {
        let half = 1u64 << (31 - place.finest);
        let o = place.origin[0].map(|v| ((v + N as i64 / 2) as u64) << (32 - place.finest));
        let nc = finest_to_normal(place.face, o[0], o[1]);
        let centre = WGS84.point_from_normal(nc, 0.0);
        let enu = enu_basis(nc);
        // cell steps at the centre, over 64 cells each way
        let step = |di: i64, dj: i64| {
            let p = |s: i64| WGS84.point_from_normal(finest_to_normal(place.face, (o[0] as i64 + s * di) as u64, (o[1] as i64 + s * dj) as u64), 0.0);
            let d = enu.transpose() * (p(1) - p(-1));
            DVec2::new(d.x, d.y) / 128.0
        };
        let w = 64 * 2 * half as i64;
        let m = DMat2::from_cols(step(w, 0), step(0, w));
        let cell_m = m.determinant().abs().sqrt() as f32;
        let off = std::array::from_fn(|l| {
            let u = (1u64 << (32 - place.finest as u32 + l as u32)) as f64;
            Vec2::new((o[0] as f64 / u - place.origin[l][0] as f64 - 0.5) as f32, (o[1] as f64 / u - place.origin[l][1] as f64 - 0.5) as f32)
        });
        let golden = std::f32::consts::PI * (3.0 - 5f32.sqrt());
        let dirs = std::array::from_fn(|i| {
            let z = 1.0 - (2.0 * i as f32 + 1.0) / RAYS as f32;
            let (s, c) = (golden * i as f32).sin_cos();
            let r = (1.0 - z * z).sqrt();
            Vec3::new(r * c, r * s, z)
        });
        let mut h = vec![0f32; LEVELS * N * N];
        rows(&mut h, N, threads, |r, line| {
            let (l, j) = (r / N, r % N);
            for (i, v) in line.iter_mut().enumerate() {
                let c = [place.origin[l][0] + i as i64, place.origin[l][1] + j as i64];
                *v = ground.height(place.face, place.finest - l as u8, c[0] as f64 + 0.5, c[1] as f64 + 0.5);
            }
        });
        let top = h.iter().copied().fold(f32::MIN, f32::max);
        let mut c = Clip { place, centre, enu, unit: DVec2::new(o[0] as f64, o[1] as f64), m, off, cell_m, h, nrm: Vec::new(), top, hits: Vec::new(), dirs };
        let g = c.m.inverse().transpose();
        let nrm = (0..LEVELS * N * N)
            .map(|k| {
                let (l, j, i) = (k / (N * N), k / N % N, k % N);
                let at = |i: usize, j: usize| c.h[(l * N + j) * N + i] as f64;
                let (i0, i1, j0, j1) = (i.saturating_sub(1), (i + 1).min(N - 1), j.saturating_sub(1), (j + 1).min(N - 1));
                let d = DVec2::new((at(i1, j) - at(i0, j)) / (i1 - i0) as f64, (at(i, j1) - at(i, j0)) / (j1 - j0) as f64) / (1u32 << l) as f64;
                let s = g * d;
                Vec3::new(-s.x as f32, -s.y as f32, 1.0).normalize()
            })
            .collect();
        c.nrm = nrm;
        let mut hits = vec![MISS; LEVELS * N * N * RAYS];
        rows(&mut hits, N * RAYS, threads, |r, line| {
            for (i, probe) in line.chunks_mut(RAYS).enumerate() {
                for (hit, d) in probe.iter_mut().zip(&c.dirs) {
                    *hit = c.march(r / N, i, r % N, *d);
                }
            }
        });
        c.hits = hits;
        c
    }

    /// Position of a probe in finest-level cells from the centre.
    fn cells(&self, l: usize, i: usize, j: usize) -> Vec2 {
        (Vec2::new(i as f32, j as f32) - self.off[l]) * (1u32 << l) as f32
    }

    /// The cell the ray from probe (l, i, j) along `d` (east, north, up) meets, or `MISS`.
    fn march(&self, l: usize, i: usize, j: usize, d: Vec3) -> u32 {
        let p = self.cells(l, i, j);
        let step = (self.m.inverse() * DVec2::new(d.x as f64, d.y as f64)).as_vec2();
        let z0 = self.h[(l * N + j) * N + i] + LIFT_M;
        let cell = self.cell_m * (1u32 << l) as f32;
        let flat = 1.0 - d.z * d.z;
        let mut t = 0.8 * cell;
        let mut k = l;
        loop {
            let z = z0 + d.z * t + flat * t * t / (2.0 * EARTH_R);
            if d.z >= 0.0 && z > self.top {
                return MISS;
            }
            while k + 1 < LEVELS && self.cell_m * (2u32 << k) as f32 <= 0.12 * t {
                k += 1;
            }
            let q = p + step * t;
            let (mut c, mut m) = (Vec2::ZERO, k);
            while m < LEVELS {
                c = q / (1u32 << m) as f32 + self.off[m];
                if c.min_element() >= 0.0 && c.max_element() < (N - 1) as f32 {
                    break;
                }
                m += 1;
            }
            if m == LEVELS {
                return MISS;
            }
            let (x, y) = (c.x as usize, c.y as usize);
            let (fx, fy) = (c.x - x as f32, c.y - y as f32);
            let o = (m * N + y) * N + x;
            let h = &self.h;
            let g = (h[o] * (1.0 - fx) + h[o + 1] * fx) * (1.0 - fy) + (h[o + N] * (1.0 - fx) + h[o + N + 1] * fx) * fy;
            if z < g {
                return (o + (fx >= 0.5) as usize + N * (fy >= 0.5) as usize) as u32;
            }
            t += (0.12 * t).max(0.5 * cell);
        }
    }

    /// Albedo of every probe's cell.
    pub fn albedo(&self, ground: &impl Ground, threads: usize) -> Vec<[f32; 3]> {
        let mut a = vec![[0f32; 3]; LEVELS * N * N];
        let p = self.place;
        rows(&mut a, N, threads, |r, line| {
            let (l, j) = (r / N, r % N);
            for (i, v) in line.iter_mut().enumerate() {
                *v = ground.albedo(p.face, p.finest - l as u8, (p.origin[l][0] + i as i64) as f64 + 0.5, (p.origin[l][1] + j as i64) as f64 + 0.5).map(|x| x.clamp(0.0, 0.98));
            }
        });
        a
    }

    /// The probes under a sun in direction `sun` (ECEF, unit) over ground of reflectance `rho`.
    pub fn solve(&self, sun: DVec3, rho: &[[f32; 3]], threads: usize) -> Vec<Probe> {
        let s = (self.enu.transpose() * sun).as_vec3();
        let count = LEVELS * N * N;
        // light that falls on each cell from sun and sky directly: (sun, sky)
        let mut first = vec![[0f32; 2]; count];
        rows(&mut first, N, threads, |r, line| {
            for (i, v) in line.iter_mut().enumerate() {
                let o = r * N + i;
                let n = self.nrm[o];
                let ndl = n.dot(s);
                let sunlit = ndl > 0.0 && s.z > 0.0 && self.march(r / N, i, r % N, s) == MISS;
                let sky: f32 = self.rays(o).filter(|(h, d)| *h == MISS && d.z > 0.0).map(|(_, d)| d.dot(n).max(0.0)).sum();
                *v = [if sunlit { ndl } else { 0.0 }, sky * 4.0 / RAYS as f32];
            }
        });
        // radiosity (reflected irradiance) of each cell per unit beam and unit sky
        type Out = [[f32; 3]; 2];
        let leave = |o: usize, e: &Out| -> Out { std::array::from_fn(|k| std::array::from_fn(|c| rho[o][c] * (first[o][k] + e[k][c]))) };
        let mut b: Vec<Out> = (0..count).map(|o| leave(o, &[[0.0; 3]; 2])).collect();
        for _ in 1..BOUNCES {
            let mut next = b.clone();
            rows(&mut next, N, threads, |r, line| {
                for (i, v) in line.iter_mut().enumerate() {
                    let o = r * N + i;
                    let mut e = [[0f32; 3]; 2];
                    for (h, d) in self.rays(o) {
                        let w = d.dot(self.nrm[o]) * 4.0 / RAYS as f32;
                        if h != MISS && w > 0.0 {
                            for k in 0..2 {
                                for c in 0..3 {
                                    e[k][c] += w * b[h as usize][k][c];
                                }
                            }
                        }
                    }
                    *v = leave(o, &e);
                }
            });
            b = next;
        }
        let axes = self.enu.as_mat3();
        let mut out = vec![Probe::default(); count];
        rows(&mut out, N, threads, |r, line| {
            for (i, v) in line.iter_mut().enumerate() {
                let n = self.nrm[r * N + i];
                let mut acc = [[0f32; 4]; 6];
                let mut exact = [0f32; 6];
                for (h, d) in self.rays(r * N + i).filter(|(h, _)| *h != MISS) {
                    for (q, a) in acc.iter_mut().enumerate() {
                        let x = b[h as usize][q / 3][q % 3];
                        a[0] += x;
                        a[1] += x * d.x;
                        a[2] += x * d.y;
                        a[3] += x * d.z;
                        exact[q] += x * d.dot(n).max(0.0) * 4.0 / RAYS as f32;
                    }
                }
                // First order alone gives a valley floor a third too much. Most receivers face
                // about as the ground does: make that normal exact, its opposite unchanged.
                *v = std::array::from_fn(|q| {
                    let a = acc[q];
                    let (c0, c1) = (a[0] / RAYS as f32, Vec3::new(a[1], a[2], a[3]) * (2.0 / RAYS as f32));
                    let fix = 0.5 * (exact[q] - c0 - c1.dot(n));
                    let d = axes * (c1 + n * fix);
                    [c0 + fix, d.x, d.y, d.z]
                });
            }
        });
        out
    }

    fn rays(&self, o: usize) -> impl Iterator<Item = (u32, Vec3)> + '_ {
        self.hits[o * RAYS..(o + 1) * RAYS].iter().copied().zip(self.dirs.iter().copied())
    }

    /// Texture coordinates of the finest level as an affine map of the position relative to
    /// `camera` (xyz, then w added), in probe index + 1/2; level l is (uv - 1/2 - off[0]) / 2^l
    /// + off[l] + 1/2, see [`Clip::level_offsets`].
    pub fn uv_map(&self, camera: DVec3) -> [[f32; 4]; 2] {
        let inv = self.m.inverse();
        let axis = |r: DVec2| self.enu.x_axis * r.x + self.enu.y_axis * r.y;
        [inv.row(0), inv.row(1)].map(|r| {
            let a = axis(r);
            let w = a.dot(camera - self.centre);
            [a.x as f32, a.y as f32, a.z as f32, w as f32]
        })
    }

    /// Probe index of the frame's origin in each level.
    pub fn level_offsets(&self) -> [[f32; 2]; LEVELS] {
        self.off.map(|o| o.to_array())
    }

    /// Finest-unit address of the frame's origin.
    pub fn origin_unit(&self) -> DVec2 {
        self.unit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVEL: u8 = 17;
    /// A spherical cap cut into flat ground: radius `r`, depth `d` (m), `cells` in metres.
    struct Bowl {
        at: DVec2,
        cell: f64,
        r: f64,
        d: f64,
        rho: f32,
    }
    impl Ground for Bowl {
        fn height(&self, _: u8, level: u8, x: f64, y: f64) -> f32 {
            let s = (1u64 << (32 - level)) as f64;
            let q = (DVec2::new(x, y) * s - self.at).length() / (1u64 << (32 - LEVEL)) as f64 * self.cell;
            let z = self.r - self.d - (self.r * self.r - q * q).max(0.0).sqrt();
            1000.0 + if q < self.r { z.min(0.0) as f32 } else { 0.0 }
        }
        fn albedo(&self, _: u8, _: u8, _: f64, _: f64) -> [f32; 3] {
            [self.rho, 0.5 * self.rho, 0.0]
        }
    }
    fn clip(r: f64, d: f64, rho: f32) -> (Clip, Bowl) {
        let n = stw_planet_shape::normal_from_geodetic(40.65f64.to_radians(), -111.77f64.to_radians());
        let place = Place::around(n, LEVEL);
        let flat = Bowl { at: DVec2::ZERO, cell: 1.0, r: 1.0, d: 0.0, rho };
        let c = Clip::trace(place, &flat, 4);
        let bowl = Bowl { at: c.origin_unit(), cell: c.cell_m as f64, r, d, rho };
        (Clip::trace(place, &bowl, 4), bowl)
    }
    fn at(p: &Probe, q: usize, n: Vec3) -> f32 {
        p[q][0] + Vec3::new(p[q][1], p[q][2], p[q][3]).dot(n)
    }

    /// Open flat ground lights nothing that faces up, and a wall with half its albedo.
    #[test]
    fn flat_ground_lights_walls_only() {
        let (c, g) = clip(1.0, 0.0, 0.8);
        let up = c.enu.z_axis;
        let sun = (up + c.enu.x_axis).normalize();
        let p = c.solve(sun, &c.albedo(&g, 4), 4)[(2 * N + N / 2) * N + N / 2];
        let (u, side) = (up.as_vec3(), c.enu.y_axis.as_vec3());
        assert!(at(&p, 3, u).abs() < 0.03, "up {}", at(&p, 3, u));
        assert!((at(&p, 3, side) - 0.4).abs() < 0.03, "wall {}", at(&p, 3, side));
        assert!((at(&p, 0, side) - 0.4 * 0.7071).abs() < 0.03, "sunlit {}", at(&p, 0, side));
        assert!((at(&p, 1, side) / at(&p, 0, side) - 0.5).abs() < 0.01);
    }

    /// Energy (ADR 0171): in a spherical bowl every point sees the same share F = d / 2r of its
    /// own wall, so the bounce is exactly rho F (1 - F) / (1 - rho F). White ground stays bounded.
    #[test]
    fn white_bowl_reaches_the_closed_form_and_no_more() {
        for rho in [0.5f32, 0.98] {
            let (r, d) = (4000.0, 3000.0);
            let (c, g) = clip(r, d, rho);
            let p = c.solve(c.enu.z_axis, &c.albedo(&g, 4), 4);
            let f = (d / (2.0 * r)) as f32;
            let want = rho * f * (1.0 - f) / (1.0 - rho * f);
            for (di, dj) in [(0usize, 0usize), (8, 0), (0, 12), (10, 10)] {
                let o = (N / 2 + dj) * N + N / 2 + di;
                let got = at(&p[o], 3, (c.enu.as_mat3() * c.nrm[o]).normalize());
                assert!((got / want - 1.0).abs() < 0.12, "rho {rho} at {di},{dj}: {got} want {want}");
            }
            let worst = p.iter().zip(&c.nrm).map(|(p, n)| at(p, 3, c.enu.as_mat3() * *n)).fold(0.0, f32::max);
            assert!(worst < 1.0, "rho {rho}: {worst} times the open sky");
        }
    }
}
