//! The tree map (ADR 0090): every mountain conifer within about 5 km decided **once**, on the
//! CPU, from data at the tree, at the planet-fixed cells of ecology's level 21 lattice (about
//! 4.5 m, at most one tree each). The near instances ([`crate::near`]) and the stand shader's
//! traced spires read the same trees, so a tree has one position, height, width and species at
//! every distance.
//!
//! Where a tree stands (all terms from the terrain's own heights, no screen data):
//! - the cover the cell should carry: lidar tree cover on rock (ADR 0025 decision 7), the June
//!   cover of the conifer communities elsewhere, a few stragglers in the communities below;
//! - a suitability from the ground: draws and gullies at 8, 30 and 100 m, ledges (ground gentler
//!   than the face around it), soil pockets (the rock field's margin), shaded aspects, less on
//!   steep slabs, plus planet-fixed noise. The cover sets how much of the suitability's
//!   distribution holds trees, so trees pack into bands and the ground between stays bare.

use std::sync::Arc;

use glam::{DMat3, DVec2, DVec3, Vec2};
use stw_ecology::field::W_WATER;
use stw_planet_shape::ellipsoid::enu_basis;
use stw_planet_shape::{ecef_to_geodetic, finest_to_normal, geodetic_from_normal, geodetic_to_ecef, normal_from_geodetic, normal_to_key};
use stw_procgen_core::noise::pcg3d;
use stw_procgen_core::noise3::{LatticePoint3, gnoise3};

use crate::crowns::{self, Crown};
use crate::near::{CONIFERS, NearPlacement, SNAG, SNAG_TOP, crown_dims};
use crate::pass::FORM_STRIDE;
use crate::{COVER_TABLE_N, GNOISE3_RMS, pixel_cover};

/// Lattice level of the tree cells (ecology's leaf level).
pub const TREE_LEVEL: u32 = 21;
const SH: u32 = 32 - TREE_LEVEL;
/// Cells per side of the map (about 11 km) and of its skip blocks.
pub const MAP_N: usize = 2560;
pub const BLOCK: usize = 4;
/// Heights kept around a window for the ground terms (cells).
const PAD: usize = 25;
/// Tree cover inside a fully stocked band.
const BAND_COVER: f32 = 0.37;
/// Share of the cells of a fully stocked band that hold a tree.
const BAND_FILL: f32 = 0.97;
/// Tallest tree the map stores (m).
pub const MAX_TREE_M: f32 = 28.0;

/// Terrain height (ellipsoidal, m) at finest cube units.
pub type HeightKeyFn = Arc<dyn Fn(u8, u64, u64) -> f64 + Send + Sync>;

/// What the rock field says at a point (geology, ADR 0025).
#[derive(Clone, Copy, Debug)]
pub struct RockAt {
    /// Rock fraction of the 38 m cell.
    pub f: f32,
    /// Rest class 1: trees over rock ground.
    pub on_rock: bool,
    /// Lidar tree cover, where measured.
    pub cover: Option<f32>,
    /// Rock margin (degrees; positive rock, negative soil) of the 2.4 m sub-cell, if mapped.
    pub margin: Option<f32>,
}
/// Rock field at (face, i, j) in finest cube units.
pub type RockFn = Arc<dyn Fn(u32, u32, u32) -> Option<RockAt> + Send + Sync>;

/// One tree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapTree {
    /// Cell within the window.
    pub ci: u32,
    pub cj: u32,
    /// Position within the cell, 1 / 256 of it.
    pub jit: [u8; 2],
    pub height_m: f32,
    /// Crown radius at its base (m).
    pub radius_m: f32,
    /// Index into [`CONIFERS`]; [`CONIFERS`]`.len()` is a snag.
    pub species: u8,
    pub variant: u8,
    pub fade: u8,
    pub hash: u32,
    /// Ground height (m).
    pub ground: f32,
    pub site: crowns::Site,
    /// The crown its neighbours leave it (ADR 0178).
    pub crown: Crown,
}

/// Trees of the cells `[i0, i0 + n) x [j0, j0 + n)` of a cube face.
pub struct Window {
    pub face: u8,
    pub i0: u32,
    pub j0: u32,
    pub n: usize,
    pub trees: Vec<MapTree>,
}

pub(crate) fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn phi_inv(p: f32) -> f32 {
    (2.0 * p - 1.0).clamp(-0.9999, 0.9999).atanh() / 0.851
}

pub(crate) fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

fn centre(c: u32) -> u64 {
    ((c as u64) << SH) + (1 << (SH - 1))
}

/// Runs `f(row)` for every row on a few threads and returns the rows in order.
pub(crate) fn rows<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = std::env::var("RAYON_NUM_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(6usize).clamp(1, 16);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut all: Vec<(usize, T)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if k >= n {
                            return out;
                        }
                        out.push((k, f(k)));
                    }
                })
            })
            .collect();
        workers.into_iter().flat_map(|w| w.join().expect("tree map row")).collect()
    });
    all.sort_by_key(|r| r.0);
    all.into_iter().map(|r| r.1).collect()
}

/// Cell axes in metres east and north, per planet-fixed tile of cells: the ground gradient (rise
/// per metre east, north) from height steps along them must not depend on the window.
pub(crate) struct Axes {
    ti0: u32,
    tj0: u32,
    nt: u32,
    tiles: Vec<[Vec2; 2]>,
}

impl Axes {
    const TILE: u32 = 6;
    pub(crate) fn new(face: u8, i0: u32, j0: u32, n: usize) -> Self {
        const TILE: u32 = Axes::TILE;
        let axes = |ti: u32, tj: u32| {
            let (ci, cj) = ((ti << TILE) + (1 << (TILE - 1)), (tj << TILE) + (1 << (TILE - 1)));
            let at = |di: u32, dj: u32| {
                let (la, lo) = geodetic_from_normal(finest_to_normal(face, centre(ci + di), centre(cj + dj)));
                geodetic_to_ecef(la, lo, 0.0)
            };
            let enu = enu_basis(finest_to_normal(face, centre(ci), centre(cj)));
            let axis = |d: DVec3| Vec2::new(d.dot(enu.x_axis) as f32, d.dot(enu.y_axis) as f32);
            let o = at(0, 0);
            [axis(at(1, 0) - o), axis(at(0, 1) - o)]
        };
        let (ti0, tj0) = (i0 >> TILE, j0 >> TILE);
        let nt = (n as u32 >> TILE) + 2;
        let tiles: Vec<[Vec2; 2]> = (0..nt * nt).map(|k| axes(ti0 + k % nt, tj0 + k / nt)).collect();
        Axes { ti0, tj0, nt, tiles }
    }
    pub(crate) fn at(&self, ci: u32, cj: u32) -> [Vec2; 2] {
        self.tiles[(((cj >> Self::TILE) - self.tj0) * self.nt + (ci >> Self::TILE) - self.ti0) as usize]
    }
}

/// What the ground and the data say about trees at one cell.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Site {
    /// Map-view cover the cell should carry.
    pub cover: f32,
    pub on_rock: bool,
    pub needle: bool,
    pub group: f32,
    pub suit: f32,
    pub steep: f32,
    /// Rise over run of the ground at the cell.
    pub rise: f32,
    /// Cracks, ledges and pockets.
    pub hold: f32,
    pub noise: [f32; 2],
    pub ground: f32,
    /// Rise per metre east and north over about 60 m.
    pub far: Vec2,
    /// How deep the cell lies in a draw (about 100 m).
    pub draw: f32,
}

impl Site {
    pub(crate) fn stand(&self, measured: bool) -> crowns::Site {
        crowns::Site { grad: self.far.to_array(), rock: self.on_rock, measured }
    }
}

/// Ground heights of a window with [`PAD`] cells around it, and its summed areas.
pub(crate) struct Ground {
    w: usize,
    h: Vec<f32>,
    /// Millimetres, so that every window sums the same ground to the same number.
    sum: Vec<i64>,
}

impl Ground {
    pub(crate) fn new(height: &HeightKeyFn, face: u8, i0: u32, j0: u32, n: usize) -> Self {
        let w = n + 2 * PAD;
        let h: Vec<f32> = rows(w, |y| (0..w).map(|x| height(face, centre(i0 + x as u32 - PAD as u32), centre(j0 + y as u32 - PAD as u32)) as f32).collect::<Vec<_>>()).concat();
        let mut sum = vec![0i64; (w + 1) * (w + 1)];
        for y in 0..w {
            let mut row = 0;
            for x in 0..w {
                row += (h[y * w + x] as f64 * 1e3).round() as i64;
                sum[(y + 1) * (w + 1) + x + 1] = sum[y * (w + 1) + x + 1] + row;
            }
        }
        Ground { w, h, sum }
    }
    /// Height at window cell (x, y), which may run into the pad.
    fn at(&self, x: i64, y: i64) -> f32 {
        self.h[(y + PAD as i64) as usize * self.w + (x + PAD as i64) as usize]
    }
    /// Mean height of the (2 r + 1)^2 cells around (x, y).
    fn mean(&self, x: i64, y: i64, r: i64) -> f32 {
        let (x0, y0) = ((x + PAD as i64 - r) as usize, (y + PAD as i64 - r) as usize);
        let (x1, y1, s) = (x0 + 2 * r as usize + 1, y0 + 2 * r as usize + 1, self.w + 1);
        ((self.sum[y1 * s + x1] - self.sum[y0 * s + x1] - self.sum[y1 * s + x0] + self.sum[y0 * s + x0]) as f64 / (1_000 * (2 * r + 1) * (2 * r + 1)) as f64) as f32
    }
    /// Bilinear height at a position within cell (x, y).
    pub(crate) fn within(&self, x: i64, y: i64, jit: [u8; 2]) -> f32 {
        let f = jit.map(|v| (v as f32 + 0.5) / 256.0 - 0.5);
        let (x0, y0) = (x - (f[0] < 0.0) as i64, y - (f[1] < 0.0) as i64);
        let t = f.map(|v| if v < 0.0 { v + 1.0 } else { v });
        let row = |yy: i64| self.at(x0, yy) + (self.at(x0 + 1, yy) - self.at(x0, yy)) * t[0];
        row(y0) + (row(y0 + 1) - row(y0)) * t[1]
    }
}

/// Species of a tree `height_m` tall from its hashes ([`CONIFERS`]`.len()` is a snag), the
/// height it still stands at, and whether its top is gone.
pub(crate) fn species(s: &Site, by_site: bool, pick: u32, h2: [u32; 3], height_m: f32) -> (u8, f32, bool) {
    // Species (FIA, Wasatch counties, 195 plots): subalpine fir leads the conifers from about
    // 2,400 m and outnumbers spruce over two to one; Douglas fir and white fir share the
    // slopes below, all in patches.
    let high = if s.needle { s.group > 0.5 } else { s.ground + 120.0 * s.noise[1] > 2_400.0 };
    // Douglas fir keeps to the shaded slopes and white fir to the sunny ones; spruce to the
    // moist draws and shade of the high forest (Silvics of North America).
    let shade = (-s.far.y).clamp(-1.0, 1.0);
    let place = if !by_site { 0.0 } else if high { 0.16 * shade + 0.12 * s.draw } else { -0.25 * shade };
    let second = if high { 0.28 } else { 0.5 } + 0.22 * s.noise[1] + place > unit(pick);
    // Dead tops and snags stand in patches (bark beetle, old fires) as well as singly. Of the
    // stems over 12.7 cm the same plots count 22% dead for subalpine fir, 38% for spruce, 14%
    // for Douglas fir and 20% for white fir; the young trees are nearly all alive.
    let (single, patch) = if high { (0.12, 0.40) } else { (0.08, 0.28) };
    let dead = unit(h2[1].rotate_left(13)) < (single + patch * smoothstep(0.3, 1.6, s.noise[1])) * smoothstep(3.0, 9.0, height_m);
    let species = if dead { CONIFERS.len() as u8 } else { 2 * high as u8 + second as u8 };
    // A quarter of the dead firs have lost their top (10 / 50 / 90% of the height left: 0.15,
    // 0.4, 0.8).
    let broken = dead && unit(h2[0].rotate_left(17)) < 0.24;
    let stands_m = if broken { height_m * (0.12 + 0.75 * unit(h2[1].rotate_left(21)).powf(1.4)) } else { height_m };
    (species, stands_m, broken)
}

/// The height a tree is stored with: the renderers cut a snag at [`SNAG_TOP`] of it.
pub(crate) fn given_height(stands_m: f32, broken: bool, variant: u8) -> f32 {
    if broken { (stands_m / SNAG_TOP[variant as usize]).max(1.8) } else { stands_m }
}

impl NearPlacement {
    /// The trees of a window of cells. A pure function of the cells, the seeds and the data:
    /// any two windows agree where they overlap.
    pub fn trees(&self, face: u8, i0: u32, j0: u32, n: usize) -> Window {
        if !self.shaped {
            return self.placed(face, i0, j0, n);
        }
        // A crown needs its neighbours, wherever they were placed, and its whole block: place a
        // wider window, shape it, drop the margin.
        // (no cells, so no margin, before a cube face begins)
        let lo = |c: u32| (c / crowns::SIDE * crowns::SIDE).saturating_sub(crowns::MARGIN);
        let hi = |c: u32| ((c + n as u32 - 1) / crowns::SIDE + 1) * crowns::SIDE + crowns::MARGIN;
        let (a, b) = (lo(i0), lo(j0));
        let wide = (hi(i0) - a).max(hi(j0) - b) as usize;
        let mut w = self.placed(face, a, b, wide);
        let axes = Axes::new(face, a, b, wide);
        crowns::grow(&mut w.trees, wide, [a, b], |x, y| axes.at(a + x, b + y));
        w.trees.retain_mut(|t| {
            (t.ci, t.cj) = (t.ci.wrapping_sub(i0 - a), t.cj.wrapping_sub(j0 - b));
            t.ci < n as u32 && t.cj < n as u32
        });
        Window { i0, j0, n, ..w }
    }

    /// Where the trees stand, their heights and species: cell by cell, or in groups.
    fn placed(&self, face: u8, i0: u32, j0: u32, n: usize) -> Window {
        if self.groups.is_some() {
            return self.grouped(face, i0, j0, n);
        }
        let g = Ground::new(&self.height_key, face, i0, j0, n);
        let axes = Axes::new(face, i0, j0, n);
        let trees = rows(n, |y| {
            let mut out = Vec::new();
            for x in 0..n {
                if let Some(t) = self.tree(&g, &axes, face, [i0, j0], [x as u32, y as u32]) {
                    out.push(t);
                }
            }
            out
        })
        .concat();
        Window { face, i0, j0, n, trees }
    }

    /// The ground and the data at a cell; none where no tree may stand.
    pub(crate) fn site(&self, g: &Ground, axes: &Axes, face: u8, origin: [u32; 2], c: [u32; 2]) -> Option<Site> {
        let (ci, cj) = (origin[0] + c[0], origin[1] + c[1]);
        let [ai, aj] = axes.at(ci, cj);
        let grad = |di: f32, dj: f32| Vec2::new(di * aj.y - dj * ai.y, dj * ai.x - di * aj.x) / ai.perp_dot(aj);
        let (fi, fj) = (centre(ci) as u32, centre(cj) as u32);
        let wd = self.field.state_word(face as u32, fi, fj, 20);
        let id0 = wd & 1023;
        if id0 >= W_WATER {
            return None;
        }
        let row = |r: usize| self.forms.get(id0 as usize * FORM_STRIDE + r).copied().unwrap_or([0.0; 4]);
        let (needle, group) = (row(7)[3] > 0.5, row(7)[1]);
        let rock = self.rock.as_ref().and_then(|r| r(face as u32, fi, fj));
        let (x, y) = (c[0] as i64, c[1] as i64);
        let ground = g.at(x, y);
        let normal = finest_to_normal(face, centre(ci), centre(cj));
        // Ground terms.
        let near = grad(0.5 * (g.at(x + 1, y) - g.at(x - 1, y)), 0.5 * (g.at(x, y + 1) - g.at(x, y - 1)));
        let far = grad((g.at(x + 7, y) - g.at(x - 7, y)) / 14.0, (g.at(x, y + 7) - g.at(x, y - 7)) / 14.0);
        let (slope, face_slope) = (near.length().atan().to_degrees(), far.length().atan().to_degrees());
        let cos = 1.0 / (1.0 + far.length_squared()).sqrt();
        let conc = |r: i64, scale: f32| ((g.mean(x, y, r) - ground) * cos / scale).clamp(-1.5, 1.5);
        let ledge = ((face_slope - slope) / 12.0).clamp(-1.5, 1.5);
        let pocket = rock.and_then(|r| r.margin).map_or(0.0, |m| (-m / 8.0).clamp(-1.0, 1.0));
        // North-facing ground (rises to the south) is moister.
        let shade = (-far.y).clamp(-1.0, 1.0);
        let steep = ((slope - 50.0) / 7.0).clamp(0.0, 3.0);
        // The cover this cell should carry.
        let on_rock = rock.is_some_and(|r| r.on_rock);
        let cover = if let Some(r) = rock.filter(|r| r.on_rock) {
            r.cover.unwrap_or(0.55 * (1.0 - r.f))
        } else if let Some(c) = rock.and_then(|r| r.cover).filter(|_| self.groups.is_some()) {
            // Lidar cover above 3 m; the conifers' part of it grows with height (canopy around tops
            // over 6 m, six Olympus tiles).
            c * (0.55 + 0.4 * smoothstep(1_800.0, 2_450.0, ground))
        } else if needle {
            let june = if row(2)[3] > 0.5 {
                let mut t = [0.0f32; COVER_TABLE_N];
                for (k, v) in t.iter_mut().enumerate() {
                    *v = row(3 + k / 4)[k % 4];
                }
                (self.albedo)(normal).map_or(0.0, |a| pixel_cover(a, &t))
            } else {
                row(0)[3]
            };
            // Low on the mountain the June cover is mostly oak and maple; the conifers keep to
            // the draws and shaded slopes and close in with height.
            june * smoothstep(1_750.0, 2_450.0, ground + 260.0 * shade + 200.0 * conc(24, 9.0)).max(0.12)
        } else {
            // Stragglers of the mixed-conifer belt in the oak, maple and aspen below and beside it.
            0.05 * smoothstep(1_650.0, 1_900.0, ground) * (1.0 - smoothstep(2_900.0, 3_200.0, ground))
        };
        if cover < 0.01 {
            return None;
        }
        let (la, lo) = geodetic_from_normal(normal);
        let here = geodetic_to_ecef(la, lo, ground as f64);
        // Trees on rock stay: the shrubs skip those cells (shrubs.slang, `stand_on_rock`).
        if !on_rock && self.taken.as_ref().is_some_and(|f| f(here)) {
            return None;
        }
        let noise = self.noise(here);
        let suit = (0.8 * conc(7, 2.5) + 0.7 * conc(24, 9.0) + 0.35 * conc(2, 0.5) + 0.45 * ledge + 0.45 * pocket + 0.4 * shade + 0.75 * noise[0]) / 1.35 - steep;
        let hold = 0.8 * pocket + 0.7 * ledge + 0.5 * conc(2, 0.5);
        Some(Site { cover, on_rock, needle, group, suit, steep, rise: near.length(), hold, noise, ground, far, draw: conc(24, 9.0) })
    }

    fn tree(&self, g: &Ground, axes: &Axes, face: u8, origin: [u32; 2], c: [u32; 2]) -> Option<MapTree> {
        let s = self.crown_seed;
        let h = pcg3d([(origin[0] + c[0]) ^ s[0], (origin[1] + c[1]) ^ s[1], (face as u32) ^ s[2]]);
        let h2 = pcg3d([h[0] ^ s[2], h[1] ^ s[0], h[2] ^ s[1]]);
        if unit(h[0]) > BAND_FILL {
            return None;
        }
        let site = self.site(g, axes, face, origin, c)?;
        let Site { cover, on_rock, group, suit, steep, hold, noise, ground, .. } = site;
        let cut = phi_inv(1.0 - (cover / BAND_COVER).min(0.97));
        // Cracks and pockets of the bare face between the bands: single small trees.
        let rooted = on_rock && hold + 0.25 * noise[0] > 0.45;
        // Young trees seed the band's fringe and fill its gaps.
        let fringe = suit > cut - 0.9 && steep < 0.5 && unit(h2[0].rotate_left(5)) < 0.45;
        let banded = unit(h[2]) < smoothstep(cut - 0.35, cut + 0.35, suit);
        if !(banded || fringe || rooted && unit(h[2]) < 0.45) {
            return None;
        }
        // Size: tall in the middle of a band, stunted at its edge, on rock and near timberline;
        // mixed ages everywhere, a few old trees standing over the rest.
        let vigour = if banded { smoothstep(-0.2, 1.5, suit - cut) } else { 0.0 };
        let thin = if on_rock { 0.8 } else { 1.0 };
        let tall = (if group > 0.5 { 17.5 } else { 20.0 }) * thin * (0.92 + 0.22 * noise[1]).clamp(0.6, 1.25) * (1.0 - 0.6 * smoothstep(2_750.0, 3_250.0, ground));
        let u = unit(h2[2]);
        let age = 0.27 + 0.65 * u + if u > 0.93 { 0.40 } else { 0.0 };
        let height_m = (tall * (0.42 + 0.58 * vigour) * age).clamp(1.8, MAX_TREE_M);
        let (species, stands_m, broken) = species(&site, self.shaped, h[1], h2, height_m);
        // bushy while short, broad at the bands' edges, slim inside
        let variant = if stands_m < 4.0 + 3.5 * unit(h[1].rotate_left(9)) { 3 } else { ((h[1] >> 3) & 1) + (vigour < 0.6) as u32 } as u8;
        let height_m = given_height(stands_m, broken, variant);
        let jit = [(h2[0] >> 24) as u8, (h2[1] >> 24) as u8];
        Some(MapTree {
            ci: c[0],
            cj: c[1],
            jit,
            height_m,
            radius_m: crown_dims(CONIFERS.get(species as usize).unwrap_or(&SNAG), variant as u32, height_m).0,
            species,
            variant,
            fade: (h2[0] >> 8) as u8,
            hash: h[1] ^ h2[2],
            ground: g.within(c[0] as i64, c[1] as i64, jit),
            site: site.stand(false),
            crown: Crown::default(),
        })
    }

    /// Unit-variance noise at ECEF `p`: the bands' residual (16 to 64 m) and the patches of
    /// species and dead trees (64 to 256 m).
    fn noise(&self, p: DVec3) -> [f32; 2] {
        let u = p * 256.0;
        let ui = u.floor();
        let lp = LatticePoint3 { p: [ui.x as i32, ui.y as i32, ui.z as i32], sub: (u - ui).as_vec3().to_array() };
        let band = |lo: u32, hi: u32| {
            let (mut z, mut var) = (0.0f32, 0.0f32);
            for (w, amp, sd) in self.octaves.iter().filter(|o| (lo..=hi).contains(&o.0)) {
                z += amp * gnoise3(&lp, *w, sd).v;
                var += amp * amp;
            }
            z / (GNOISE3_RMS * var.sqrt())
        };
        [band(12, 14), band(15, 16)]
    }

    /// The trees within `radius_m` of (lat, lon) degrees, with their exact bases (ECEF).
    pub fn trees_around(&self, lat_deg: f64, lon_deg: f64, radius_m: f64) -> Vec<(DVec3, MapTree)> {
        let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
        let (k, _) = normal_to_key(normal_from_geodetic(la, lo), TREE_LEVEL as u8);
        let half = (radius_m / 3.4).ceil() as u32 + 2; // cells are 3.5 to 5.5 m
        let w = self.trees(k.face, k.i.saturating_sub(half), k.j.saturating_sub(half), 2 * half as usize);
        w.trees
            .iter()
            .filter_map(|t| {
                let f = |c: u32, j: u8| ((c as u64) << SH) + (((j as u64) * 2 + 1) << (SH - 9));
                let (la1, lo1) = geodetic_from_normal(finest_to_normal(w.face, f(w.i0 + t.ci, t.jit[0]), f(w.j0 + t.cj, t.jit[1])));
                let p = geodetic_to_ecef(la1, lo1, t.ground as f64);
                let d = p - geodetic_to_ecef(la, lo, t.ground as f64);
                (d.length() <= radius_m).then_some((p, *t))
            })
            .collect()
    }
}

/// A window's trees for tools/groups.py: latitude, longitude (f64, degrees), height, radius (f32),
/// species (u32).
fn dump(w: &Window) -> Vec<u8> {
    let f = |c: u32, j: u8| ((c as u64) << SH) + (((j as u64) * 2 + 1) << (SH - 9));
    let one = |t: &MapTree| {
        let (la, lo) = geodetic_from_normal(finest_to_normal(w.face, f(w.i0 + t.ci, t.jit[0]), f(w.j0 + t.cj, t.jit[1])));
        [&la.to_degrees().to_le_bytes()[..], &lo.to_degrees().to_le_bytes(), &t.height_m.to_le_bytes(), &t.radius_m.to_le_bytes(), &(t.species as u32).to_le_bytes()].concat()
    };
    w.trees.iter().flat_map(one).collect()
}

/// `STW_CROWN_NEIGHBOURS=1`: crowns shaped by their neighbours (ADR 0178), else one profile per species.
pub fn shaped_crowns() -> bool {
    std::env::var("STW_CROWN_NEIGHBOURS").as_deref() == Ok("1")
}

/// Entries of [`GpuMap::words`]; the crowns are there only where they are shaped.
pub const fn map_words(shaped: bool) -> usize {
    MAP_N * MAP_N + (MAP_N / BLOCK) * (MAP_N / BLOCK) + if shaped { MAP_N * MAP_N / 2 } else { 0 }
}

/// The map as the stand shader reads it.
pub struct GpuMap {
    /// [`MAP_N`]^2 cells, the ([`MAP_N`] / [`BLOCK`])^2 skip blocks, then the cells' crowns
    /// ([`Crown::pack`]), two to an entry.
    pub words: Vec<[u32; 2]>,
    /// ECEF of the frame's origin, its east, north, up axes.
    pub anchor: DVec3,
    pub enu: DMat3,
    /// Cell coordinates of ground at (e, n) metres: c + Jx + quadratic (per axis:
    /// constant, e, n, ee, en, nn).
    pub cell_i: [f32; 6],
    pub cell_j: [f32; 6],
    /// Tree count.
    pub count: usize,
    /// Anchor's height.
    pub h0: f64,
}

/// Lowest base height a cell can store (m).
pub const MIN_BASE_M: f32 = -500.0;

/// Packs one tree: base height (0.1 m, 16 bits), height (0.125 m), radius (0.02 m); jitter
/// (8 + 8 bits), handover hash (8), variant (2), tint (3), species (3; 4 is a snag).
pub fn pack(t: &MapTree) -> [u32; 2] {
    let q = |v: f32, s: f32, m: u32| ((v / s).round().max(0.0) as u32).min(m);
    [
        q(t.ground - MIN_BASE_M, 0.1, 65_535) | q(t.height_m, 0.125, 255).max(1) << 16 | q(t.radius_m, 0.02, 255).max(1) << 24,
        t.jit[0] as u32 | (t.jit[1] as u32) << 8 | (t.fade as u32) << 16 | (t.variant as u32 | (t.hash & 7) << 2) << 24 | (t.species as u32) << 29,
    ]
}

impl NearPlacement {
    /// The map centred on the block nearest to a point.
    pub fn gpu_map(&self, lat: f64, lon: f64) -> GpuMap {
        let (k, _) = normal_to_key(normal_from_geodetic(lat, lon), TREE_LEVEL as u8);
        let o = |c: u32| c.saturating_sub(MAP_N as u32 / 2) & !(BLOCK as u32 - 1);
        let w = self.trees(k.face, o(k.i), o(k.j), MAP_N);
        if let Some(path) = std::env::var_os("STW_TREE_DUMP") {
            let _ = std::fs::write(path, dump(&w));
        }
        let nb = MAP_N / BLOCK;
        let mut words = vec![[0u32; 2]; map_words(self.shaped)];
        let mut tops = vec![f32::MIN; nb * nb];
        for t in &w.trees {
            let c = t.cj as usize * MAP_N + t.ci as usize;
            words[c] = pack(t);
            if self.shaped {
                words[MAP_N * MAP_N + nb * nb + c / 2][c % 2] = t.crown.pack();
            }
            let b = &mut tops[t.cj as usize / BLOCK * nb + t.ci as usize / BLOCK];
            *b = b.max(t.ground + t.height_m + 0.2);
        }
        for (b, top) in tops.iter().enumerate() {
            words[MAP_N * MAP_N + b] = [top.to_bits(), 0];
        }
        // The frame: a tangent plane at the window's middle at the ground there.
        let (la, lo) = geodetic_from_normal(finest_to_normal(k.face, centre(o(k.i) + MAP_N as u32 / 2), centre(o(k.j) + MAP_N as u32 / 2)));
        let h0 = (self.height_key)(k.face, centre(o(k.i) + MAP_N as u32 / 2), centre(o(k.j) + MAP_N as u32 / 2));
        let anchor = geodetic_to_ecef(la, lo, h0);
        let enu = enu_basis(normal_from_geodetic(la, lo));
        let cell = |e: f64, n: f64| -> DVec2 {
            let (a, b, _) = ecef_to_geodetic(anchor + enu.x_axis * e + enu.y_axis * n);
            let (q, sub) = normal_to_key(normal_from_geodetic(a, b), 32);
            let s = (1u64 << SH) as f64;
            DVec2::new((q.i as f64 + sub.x) / s - o(k.i) as f64, (q.j as f64 + sub.y) / s - o(k.j) as f64)
        };
        const D: f64 = 3_000.0;
        let c = cell(0.0, 0.0);
        let (e1, e0, n1, n0) = (cell(D, 0.0), cell(-D, 0.0), cell(0.0, D), cell(0.0, -D));
        let en = (cell(D, D) - cell(D, -D) - cell(-D, D) + cell(-D, -D)) / (4.0 * D * D);
        let terms = [c, (e1 - e0) / (2.0 * D), (n1 - n0) / (2.0 * D), (e1 + e0 - 2.0 * c) / (2.0 * D * D), en, (n1 + n0 - 2.0 * c) / (2.0 * D * D)];
        GpuMap { words, anchor, enu, cell_i: terms.map(|t| t.x as f32), cell_j: terms.map(|t| t.y as f32), count: w.trees.len(), h0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packing_keeps_a_tree() {
        let t = MapTree { ci: 1, cj: 2, jit: [7, 250], height_m: 17.3, radius_m: 1.46, species: 3, variant: 1, fade: 201, hash: 0xabcd_ef12, ground: 2_345.67, site: crowns::Site::default(), crown: Crown::default() };
        let w = pack(&t);
        assert!(((w[0] & 0xffff) as f32 * 0.1 + MIN_BASE_M - t.ground).abs() < 0.06);
        assert!(((w[0] >> 16 & 255) as f32 * 0.125 - t.height_m).abs() < 0.07);
        assert!(((w[0] >> 24) as f32 * 0.02 - t.radius_m).abs() < 0.011);
        assert_eq!((w[1] & 255, w[1] >> 8 & 255, w[1] >> 16 & 255, w[1] >> 29), (7, 250, 201, 3));
    }

    #[test]
    fn rows_come_back_in_order() {
        assert_eq!(rows(100, |k| k * k), (0..100).map(|k| k * k).collect::<Vec<_>>());
    }

    #[test]
    fn overlapping_windows_hold_the_same_trees() {
        use stw_ecology::pages::PageSet;
        const FACE: u8 = 2;
        const O: u32 = 1_300_000; // a level-21 cell
        // Community 0 without a form everywhere; the rock field carries the trees.
        let page = |c: u32| c / 2 / 64;
        let keys: Vec<_> = (page(O - 64)..=page(O + 700)).flat_map(|i| (page(O - 64)..=page(O + 700)).map(move |j| (FACE as u32, i, j))).collect();
        let state = PageSet { level: 20, words: 1, data: vec![0; keys.len() * 64 * 64], keys };
        let field = stw_ecology::CommunityField { state: [(20, state)].into(), cover: Default::default(), cover_table: Vec::new() };
        let (octaves, crown_seed) = crate::pass::seeds();
        let p = NearPlacement {
            field: Arc::new(field),
            forms: Vec::new(),
            octaves,
            crown_seed,
            height_key: Arc::new(|_, i, j| {
                let (x, y) = ((i >> SH) as f64 - O as f64, (j >> SH) as f64 - O as f64);
                2_300.0 + 1.7 * x + 40.0 * (y / 23.0).sin() + 6.0 * (x / 5.0 + y / 9.0).sin()
            }),
            albedo: Arc::new(|_| None),
            rock: Some(Arc::new(|_, _, _| Some(RockAt { f: 0.5, on_rock: true, cover: Some(0.3), margin: Some(-2.0) }))),
            taken: None,
            groups: None,
            shaped: true,
        };
        let words = |i0: u32, j0: u32, n: usize| -> std::collections::BTreeMap<(u32, u32), [u32; 3]> {
            p.trees(FACE, i0, j0, n).trees.iter().map(|t| ((i0 + t.ci, j0 + t.cj), [pack(t)[0], pack(t)[1], t.crown.pack()])).collect()
        };
        let mut big = words(O, O, 640);
        let small = words(O + 301, O + 77, 200);
        big.retain(|k, _| (O + 301..O + 501).contains(&k.0) && (O + 77..O + 277).contains(&k.1));
        assert!(small.len() > 2_000, "{} trees", small.len());
        assert_eq!(small, big);
    }
}
