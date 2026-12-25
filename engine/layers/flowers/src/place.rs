//! Where flowers stand: a pure function of (finest-unit integer address, species table, day,
//! community field, terrain). One candidate per cell of [`CELL`] finest units (0.28 m); drifts
//! are the planet-fixed value-noise fields the far shader reads too (`flowers.slang` fnoise).

use glam::{DMat2, DVec2};
use rayon::prelude::*;
use stw_ecology::CommunityField;
use stw_planet_shape::offset::OffsetAnchor;
use stw_procgen_core::{noise::LatticePoint, pcg4d};
use stw_terrain::Terrain;
use stw_water_lakes::Region;

use crate::community::{self, COMMUNITIES, PATCH_SHIFT, PATCHES, Site};
use crate::mesh::VARIANTS;
use crate::species::{Habitat, NUM_HABITATS, SPECIES, bloom, elevation, habitat};

/// Bloom window: texels per side and finest-unit shift (35 m texels, about 9 km across).
pub const WINDOW: u32 = 256;
pub const WINDOW_SHIFT: u32 = 14;
pub const WINDOW_LAYERS: usize = 4;
/// Placement cell, finest units (power of two).
pub const CELL: i64 = 128;
/// Height grid around the anchor: texels per side, finest units per texel (0.55 m).
const GRID: usize = 256;
const GRID_UNITS: i64 = 256;
/// Drift octaves (finest-unit shifts: 71, 18 and 4.4 m) and weights; shader twins.
const DRIFT: [(u32, f32); 3] = [(15, 0.375), (13, 0.375), (11, 0.25)];
/// Standard deviation of one bilinear octave of bytes, and of the weighted sum.
const NOISE_SD: f32 = 49.3;
/// Half width of a drift's edge in noise units.
pub const EDGE: f32 = 9.0;

#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Plant {
    pub pos: [f32; 4],
    pub pose: [f32; 4],
    pub info: [u32; 4],
}

pub fn salt(species: usize) -> u32 {
    0x6472 + species as u32 * 7
}

fn field_sd() -> f32 {
    NOISE_SD * DRIFT.iter().map(|d| d.1 * d.1).sum::<f32>().sqrt()
}

/// Noise threshold above which `share` of the ground lies (normal approximation).
pub fn threshold(share: f32) -> f32 {
    // Abramowitz and Stegun 26.2.23
    let p = share.clamp(0.001, 0.999);
    let (q, sgn) = if p < 0.5 { (p, 1.0) } else { (1.0 - p, -1.0) };
    let t = (-2.0 * q.ln()).sqrt();
    let z = t - (2.515517 + 0.802853 * t + 0.010328 * t * t) / (1.0 + 1.432788 * t + 0.189269 * t * t + 0.001308 * t * t * t);
    127.5 + field_sd() * z * sgn
}

pub(crate) fn noise8(i: u32, j: u32, shift: u32, salt: u32) -> f32 {
    let (ci, cj) = (i >> shift, j >> shift);
    let s = (1u32 << shift) as f32;
    let m = (1u32 << shift) - 1;
    let (x, y) = ((i & m) as f32 / s, (j & m) as f32 / s);
    let c = |a: u32, b: u32| (pcg4d([ci.wrapping_add(a), cj.wrapping_add(b), salt, shift])[0] & 255) as f32;
    let (a, b) = (c(0, 0) + (c(1, 0) - c(0, 0)) * x, c(0, 1) + (c(1, 1) - c(0, 1)) * x);
    a + (b - a) * y
}

/// Drift membership of a species at a finest-unit address, 0 to 1.
pub fn drift(species: usize, i: u32, j: u32, thresh: f32) -> f32 {
    let x: f32 = DRIFT.iter().map(|&(sh, a)| a * noise8(i, j, sh, salt(species))).sum();
    crate::species::smoothstep(thresh - EDGE, thresh + EDGE, x)
}

/// Today's share of the drift density per species (elevation x habitat x bloom), 35 m texels.
pub struct Window {
    pub face: u8,
    /// First texel (level 32 - [`WINDOW_SHIFT`] cells).
    pub ci: i64,
    pub cj: i64,
    pub texels: Vec<[u8; 4]>,
    /// The meadow communities of the same ground, when they are on (ADR 0195).
    pub meadow: Option<Meadow>,
}

/// Which community grows in every patch cell of the window, and what its plants need to know.
/// With it, `texels` holds [`MEADOW_LAYERS`] layers: the share of standing plants in flower per
/// species, then per community its share of the ground times its presence, then its presence.
pub struct Meadow {
    pub patches: Vec<u8>,
    /// Elevation (m) and herb cover per 35 m texel.
    ground: Vec<[f32; 2]>,
    doy: f32,
}
pub const MEADOW_LAYERS: usize = WINDOW_LAYERS + 2 * community::MAX / 4;

/// How much of a habitat the herbs cover at best (`Habitat` order; estimates).
const HERB_COVER: [f32; NUM_HABITATS] = [0.65, 0.80, 1.0, 0.95, 0.40, 0.60];

pub fn build_meadow_window(t: &Terrain, field: &CommunityField, doy: f32, (face, ci, cj): (u8, i64, i64)) -> Window {
    let hab: Vec<Option<usize>> = stw_ecology::communities().iter().map(|c| habitat(&c.name).map(|h| h as usize)).collect();
    let w = WINDOW as usize;
    let centre = |c: i64, k: usize| (((c + k as i64) << WINDOW_SHIFT) + (1i64 << (WINDOW_SHIFT - 1))) as u32;
    let height: Vec<f32> = (0..w * w).into_par_iter().map(|k| t.height_at_key(face, centre(ci, k % w) as u64, centre(cj, k / w) as u64, DVec2::ZERO, 18).0 as f32).collect();
    let off = OffsetAnchor::enu(face, centre(ci, w / 2) as u64, centre(cj, w / 2) as u64, 0.0);
    let u2l = unit_to_local(&off);
    let step = (u2l.determinant().abs().sqrt() * (1i64 << WINDOW_SHIFT) as f64) as f32;
    // which lattice step goes east and north here
    let east = |v: DVec2| if v.x.abs() > v.y.abs() { (0, v.x.signum() as i64) } else { (1, v.y.signum() as i64) };
    let (ai, aj) = (east(u2l.x_axis), east(u2l.y_axis));
    let groves = stw_ecology::clones::groves_on();
    let sites: Vec<(Site, [f32; 2])> = (0..w * w)
        .into_par_iter()
        .map(|k| {
            let (x, y) = ((k % w) as i64, (k / w) as i64);
            let c = field.community_at(LatticePoint { face, i: centre(ci, x as usize), j: centre(cj, y as usize), sub: [0.0; 2] }, 18);
            let w0 = c.w0_q8 as f32 / 255.0;
            let mut share = [0f32; NUM_HABITATS];
            for (id, w) in [(c.ids[0], w0), (c.ids[1], 1.0 - w0)] {
                if let Some(Some(h)) = hab.get(id as usize) {
                    share[*h] += w;
                }
            }
            // aspen ground without its trees is an open slope: meadow, not the dark floor of a grove
            if !groves {
                let grove = std::mem::take(&mut share[Habitat::Aspen as usize]);
                share[Habitat::Meadow as usize] += grove;
            }
            let h = height[k];
            let cover = share.iter().zip(HERB_COVER).map(|(a, b)| a * b).sum::<f32>().min(1.0);
            let mut site = Site::default();
            if cover > 0.0 {
                let at = |dx: i64, dy: i64| height[(y + dy).clamp(0, w as i64 - 1) as usize * w + (x + dx).clamp(0, w as i64 - 1) as usize];
                let mut n = [h; 5];
                for (axis, sgn, dx, dy) in [(ai.0, ai.1, 1, 0), (aj.0, aj.1, 0, 1)] {
                    n[1 + 2 * axis] = at(dx * sgn, dy * sgn);
                    n[2 + 2 * axis] = at(-dx * sgn, -dy * sgn);
                }
                site.wet = community::wetness(n, step);
                for (c, o) in COMMUNITIES.iter().zip(&mut site.suit) {
                    *o = (community::suitability(c, h, &share).min(1.0) * 255.0).round() as u8;
                }
            }
            (site, [h, cover])
        })
        .collect();
    let per = (WINDOW_SHIFT - PATCH_SHIFT) as i64;
    let (pi, pj) = (ci << per, cj << per);
    let patches: Vec<u8> = (0..(PATCHES * PATCHES) as usize)
        .into_par_iter()
        .map(|k| {
            let site = |i: u32, j: u32| {
                let f = |a: u32, c: i64| ((a >> WINDOW_SHIFT) as i64 - c).clamp(0, w as i64 - 1) as usize;
                sites[f(j, cj) * w + f(i, ci)].0
            };
            community::choose((pi + k as i64 % PATCHES as i64) as u32, (pj + k as i64 / PATCHES as i64) as u32, site)
        })
        .collect();
    let rows: Vec<[u8; 4 * MEADOW_LAYERS]> = (0..w * w)
        .into_par_iter()
        .map(|k| {
            let mut out = [0u8; 4 * MEADOW_LAYERS];
            let [h, cover] = sites[k].1;
            if cover <= 0.0 {
                return out;
            }
            let q = |x: f32| (x * 255.0).round().clamp(0.0, 255.0) as u8;
            for (s, o) in out.iter_mut().take(SPECIES.len()).enumerate() {
                *o = q(community::flowering(s, doy, h));
            }
            let mut count = [0u32; community::MAX + 1];
            let n = 1usize << per;
            for y in 0..n {
                for x in 0..n {
                    count[patches[(k / w * n + y) * PATCHES as usize + k % w * n + x] as usize] += 1;
                }
            }
            for (c, m) in COMMUNITIES.iter().enumerate() {
                let there = cover * community::leafy(crate::species::index(m.members[0].0), doy, h);
                out[4 * WINDOW_LAYERS + c] = q(there * count[c + 1] as f32 / (n * n) as f32);
                out[4 * WINDOW_LAYERS + community::MAX + c] = q(there);
            }
            out
        })
        .collect();
    let texels = (0..MEADOW_LAYERS).flat_map(|l| rows.iter().map(move |r| [r[l * 4], r[l * 4 + 1], r[l * 4 + 2], r[l * 4 + 3]])).collect();
    Window { face, ci, cj, texels, meadow: Some(Meadow { patches, ground: sites.iter().map(|s| s.1).collect(), doy }) }
}

/// What the plants of an 8 x 8 cell block share: density factor and flowering share per species.
type Block = ([f32; 4 * WINDOW_LAYERS], [f32; 4 * WINDOW_LAYERS]);

impl Window {
    /// Elevation and herb cover at a finest-unit address, bilinear.
    fn meadow_block(&self, m: &Meadow, i: i64, j: i64) -> Block {
        let s = (1i64 << WINDOW_SHIFT) as f32;
        let f = |x: i64, c: i64| ((x - (c << WINDOW_SHIFT)) as f32 / s - 0.5).clamp(0.0, WINDOW as f32 - 1.001);
        let (x, y) = (f(i, self.ci), f(j, self.cj));
        let (xi, yi) = (x as usize, y as usize);
        let (fx, fy) = (x - xi as f32, y - yi as f32);
        let g = |k: usize| {
            let v = |a: usize, b: usize| m.ground[(yi + b) * WINDOW as usize + xi + a][k];
            (v(0, 0) * (1.0 - fx) + v(1, 0) * fx) * (1.0 - fy) + (v(0, 1) * (1.0 - fx) + v(1, 1) * fx) * fy
        };
        let (h, cover) = (g(0), g(1));
        let per = |f: &dyn Fn(usize) -> f32| std::array::from_fn(|k| if k < SPECIES.len() { f(k) } else { 0.0 });
        (per(&|k| cover * community::leafy(k, m.doy, h)), per(&|k| community::flowering(k, m.doy, h)))
    }

    /// Community (index + 1) of a finest-unit address and its patch's random word.
    fn patch_at(&self, m: &Meadow, i: u32, j: u32) -> (u8, u32) {
        let ((ci, cj), r) = community::owner(i, j);
        let per = WINDOW_SHIFT - PATCH_SHIFT;
        let (x, y) = (ci as i64 - (self.ci << per), cj as i64 - (self.cj << per));
        let n = PATCHES as i64;
        (if (0..n).contains(&x) && (0..n).contains(&y) { m.patches[(y * n + x) as usize] } else { 0 }, r)
    }
}

pub fn build_window(t: &Terrain, field: &CommunityField, doy: f32, (face, ci, cj): (u8, i64, i64)) -> Window {
    let hab: Vec<Option<usize>> = stw_ecology::communities().iter().map(|c| habitat(&c.name).map(|h| h as usize)).collect();
    let n = (WINDOW * WINDOW) as usize;
    let rows: Vec<[u8; 4 * WINDOW_LAYERS]> = (0..n)
        .into_par_iter()
        .map(|k| {
            let half = 1i64 << (WINDOW_SHIFT - 1);
            let i = (((ci + (k as i64 % WINDOW as i64)) << WINDOW_SHIFT) + half) as u32;
            let j = (((cj + (k as i64 / WINDOW as i64)) << WINDOW_SHIFT) + half) as u32;
            let c = field.community_at(LatticePoint { face, i, j, sub: [0.0; 2] }, 18);
            let w0 = c.w0_q8 as f32 / 255.0;
            let mut share = [0f32; NUM_HABITATS];
            for (id, w) in [(c.ids[0], w0), (c.ids[1], 1.0 - w0)] {
                if let Some(Some(h)) = hab.get(id as usize) {
                    share[*h] += w;
                }
            }
            let mut out = [0u8; 4 * WINDOW_LAYERS];
            if share.iter().any(|&s| s > 0.0) {
                let h = t.height_at_key(face, i as u64, j as u64, DVec2::ZERO, 18).0.round() as f32;
                for (s, o) in SPECIES.iter().zip(&mut out) {
                    let w: f32 = share.iter().zip(&s.habitat).map(|(a, b)| a * b).sum();
                    *o = (255.0 * w * elevation(s, h) * bloom(s, doy, h)).round().min(255.0) as u8;
                }
            }
            out
        })
        .collect();
    let texels = (0..WINDOW_LAYERS).flat_map(|l| rows.iter().map(move |r| [r[l * 4], r[l * 4 + 1], r[l * 4 + 2], r[l * 4 + 3]])).collect();
    Window { face, ci, cj, texels, meadow: None }
}

impl Window {
    /// Bilinear density share of every species at a finest-unit address.
    fn at(&self, i: i64, j: i64) -> [f32; 4 * WINDOW_LAYERS] {
        let s = (1i64 << WINDOW_SHIFT) as f32;
        let f = |x: i64, c: i64| ((x - (c << WINDOW_SHIFT)) as f32 / s - 0.5).clamp(0.0, WINDOW as f32 - 1.001);
        let (x, y) = (f(i, self.ci), f(j, self.cj));
        let (xi, yi) = (x as usize, y as usize);
        let (fx, fy) = (x - xi as f32, y - yi as f32);
        let w = WINDOW as usize;
        std::array::from_fn(|k| {
            let v = |a: usize, b: usize| self.texels[(k / 4) * w * w + (yi + b) * w + xi + a][k % 4] as f32 / 255.0;
            (v(0, 0) * (1.0 - fx) + v(1, 0) * fx) * (1.0 - fy) + (v(0, 1) * (1.0 - fx) + v(1, 1) * fx) * fy
        })
    }
}

/// Finest-unit steps of an anchor to its local east and north metres.
pub fn unit_to_local(off: &OffsetAnchor) -> DMat2 {
    let st = 1i64 << 16;
    let bt = off.basis.transpose();
    let di = bt * stw_planet_shape::offset::rel_offset_f64_ecef(off, st, 0, DVec2::ZERO, 0.0) / st as f64;
    let dj = bt * stw_planet_shape::offset::rel_offset_f64_ecef(off, 0, st, DVec2::ZERO, 0.0) / st as f64;
    DMat2::from_cols(DVec2::new(di.x, di.y), DVec2::new(dj.x, dj.y))
}

/// Every flowering plant within `radius_m` of an anchor.
pub fn place(t: &Terrain, win: &Window, lakes: Option<&Region>, (face, i0, j0): (u8, u64, u64), radius_m: f64) -> (OffsetAnchor, Vec<Plant>) {
    let h_ref = t.height_at_key(face, i0, j0, DVec2::ZERO, 26).0;
    let off = OffsetAnchor::enu(face, i0, j0, h_ref);
    let u2l = unit_to_local(&off);
    if win.texels.iter().all(|t| *t == [0; 4]) {
        return (off, Vec::new());
    }
    // the height grid lies on multiples of its own step, whatever the anchor
    let grid0 = |x: u64| (x as i64).div_euclid(GRID_UNITS) * GRID_UNITS - GRID as i64 / 2 * GRID_UNITS;
    let (gi, gj) = (grid0(i0), grid0(j0));
    // heights; NaN where no forb roots (open water)
    let heights: Vec<f64> = (0..GRID * GRID)
        .into_par_iter()
        .map(|n| {
            let i = (gi + (n % GRID) as i64 * GRID_UNITS) as u64;
            let j = (gj + (n / GRID) as i64 * GRID_UNITS) as u64;
            let h = t.height_at_key(face, i, j, DVec2::ZERO, 26).0;
            if let Some(r) = lakes {
                let (lat, lon) = stw_planet_shape::geodetic_from_normal(stw_planet_shape::finest_to_normal(face, i, j));
                let (lat, lon) = (lat.to_degrees(), lon.to_degrees());
                if let Some((x, y)) = r.texel(lat, lon)
                    && let Some(b) = r.body(r.body[y * r.cols + x])
                    && h < b.surface_h(lat, lon, r.month) + 0.05
                {
                    return f64::NAN;
                }
            }
            h
        })
        .collect();
    let thresh: Vec<f32> = SPECIES.iter().map(|s| threshold(s.drift_share)).collect();
    let members: Vec<Vec<(usize, f32)>> = COMMUNITIES.iter().map(|c| c.members.iter().map(|m| (crate::species::index(m.0), m.1)).collect()).collect();
    let unit_m = u2l.determinant().abs().sqrt();
    let half = (radius_m / (unit_m * CELL as f64)).ceil() as i64;
    let (bi, bj) = (i0 as i64 / CELL, j0 as i64 / CELL);
    let plants = (-half..=half)
        .into_par_iter()
        .flat_map_iter(|y| {
            let (heights, thresh) = (&heights, &thresh);
            let mut block = (([0f32; 4 * WINDOW_LAYERS], [0f32; 4 * WINDOW_LAYERS]), 0f32);
            let members = &members;
            (-half..=half).filter_map(move |x| {
                let (ci, cj) = (bi + x, bj + y);
                let (ui, uj) = (ci * CELL + CELL / 2, cj * CELL + CELL / 2);
                // bloom and cell area of the 8 x 8 cells around: by their address, never the anchor's
                if x == -half || ci.rem_euclid(8) == 0 {
                    let mid = |c: i64| (c.div_euclid(8) * 8 + 4).max(0) * CELL; // a face edge can lie within reach
                    let at = OffsetAnchor::enu(face, mid(ci) as u64, mid(cj) as u64, 0.0);
                    let shares = match &win.meadow {
                        Some(m) => win.meadow_block(m, mid(ci), mid(cj)),
                        None => (win.at(mid(ci), mid(cj)), [1.0; 4 * WINDOW_LAYERS]),
                    };
                    block = (shares, (unit_to_local(&at).determinant().abs() * (CELL * CELL) as f64) as f32);
                }
                let ((dens, flowering), cell_m2) = &block;
                let h = pcg4d([ci as u32, cj as u32, 0x706c, face as u32]);
                let pick = (h[0] >> 8) as f32 / 16_777_216.0;
                // clumps within a drift: seedlings stand near their parents
                let clump = 0.25 + 1.5 * noise8(ui as u32, uj as u32, 9, 0x636c) / 255.0;
                let mut acc = 0.0;
                let mut chosen = None;
                let mut patch = (0u8, 0u32);
                if let Some(m) = &win.meadow {
                    // plants of two communities mix over about a metre at their border
                    let a = |v: u32| (v & 511).wrapping_sub(256);
                    patch = win.patch_at(m, (ui as u32).wrapping_add(a(h[1] >> 16)), (uj as u32).wrapping_add(a(h[2] >> 16)));
                    if patch.0 > 0 {
                        for &(k, d) in &members[patch.0 as usize - 1] {
                            acc += dens[k] * d * cell_m2 * (0.45 + 0.55 * clump);
                            if pick < acc {
                                chosen = Some(k);
                                break;
                            }
                        }
                    }
                }
                for (k, s) in SPECIES.iter().enumerate().filter(|_| win.meadow.is_none()) {
                    if dens[k] <= 0.0 {
                        continue;
                    }
                    acc += dens[k] * s.density * cell_m2 * clump * drift(k, ui as u32, uj as u32, thresh[k]);
                    if pick < acc {
                        chosen = Some(k);
                        break;
                    }
                }
                let k = chosen?;
                let g = pcg4d([h[1], h[2], k as u32, 0x7365]);
                let r = |v: u32| (v >> 8) as f32 / 16_777_216.0;
                let (fi, fj) = (ci * CELL + (h[1] % CELL as u32) as i64 - i0 as i64, cj * CELL + (h[2] % CELL as u32) as i64 - j0 as i64);
                let (sx, sy) = ((fi + i0 as i64 - gi) as f64 / GRID_UNITS as f64, (fj + j0 as i64 - gj) as f64 / GRID_UNITS as f64);
                if sx < 0.0 || sy < 0.0 || sx >= GRID as f64 - 1.0 || sy >= GRID as f64 - 1.0 {
                    return None;
                }
                let (xi, yi) = (sx as usize, sy as usize);
                let (fx, fy) = (sx - xi as f64, sy - yi as f64);
                let hh = |a: usize, b: usize| heights[(yi + b) * GRID + xi + a];
                let z = (hh(0, 0) * (1.0 - fx) + hh(1, 0) * fx) * (1.0 - fy) + (hh(0, 1) * (1.0 - fx) + hh(1, 1) * fx) * fy;
                let step = GRID_UNITS as f64 * (*cell_m2 as f64).sqrt() / CELL as f64;
                let slope = ((hh(1, 0) - hh(0, 0)).powi(2) + (hh(0, 1) - hh(0, 0)).powi(2)).sqrt() / step;
                // no roots in water (NaN) or on rock faces steeper than about 42 degrees
                if !(z.is_finite() && slope < 0.9) {
                    return None;
                }
                let l = u2l * DVec2::new(fi as f64, fj as f64);
                if l.length() > radius_m {
                    return None;
                }
                let (scale, info) = match win.meadow {
                    Some(_) => {
                        let flowers = r(pcg4d([g[0], g[1], 0x626c, 0x6d])[0]) < flowering[k];
                        // stands differ in height as well as the plants in them
                        let scale = community::plant_scale(r(g[0]), (patch.1 >> 8 & 255) as f32 / 255.0);
                        (scale, patch.0 as u32 - 1 | (flowers as u32) << 4 | (patch.1 & 255) << 8)
                    }
                    None => (0.50 + 0.92 * r(g[0]), 0),
                };
                Some(Plant {
                    pos: [l.x as f32, l.y as f32, (z - h_ref) as f32 - 0.012, scale],
                    pose: [r(g[1]) * std::f32::consts::TAU, (r(g[2]) - 0.5) * 0.35, (r(g[3]) - 0.5) * 0.35, 0.0],
                    info: [k as u32, h[3] % VARIANTS as u32, g[0] ^ g[3], info],
                })
            })
        })
        .collect();
    (off, plants)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rule 3: which plant stands where does not depend on the anchor it was built from.
    #[test]
    fn plants_do_not_depend_on_the_anchor() {
        let Ok(t) = Terrain::open_default() else {
            eprintln!("skipped: no terrain pages");
            return;
        };
        let n = stw_planet_shape::normal_from_geodetic(40.58f64.to_radians(), (-111.615f64).to_radians());
        let (k, _) = stw_planet_shape::cube::normal_to_key(n, 32);
        let c = |x: u32| (x as i64 >> WINDOW_SHIFT) - WINDOW as i64 / 2;
        let texels = (0..WINDOW * WINDOW * WINDOW_LAYERS as u32).map(|q| pcg4d([q, 5, 6, 7]).map(|h| h as u8)).collect();
        let win = Window { face: k.face, ci: c(k.i), cj: c(k.j), texels, meadow: None };
        let set = |di: u64, dj: u64| {
            let (i0, j0) = (k.i as u64 + di * CELL as u64, k.j as u64 + dj * CELL as u64);
            let (off, plants) = place(&t, &win, None, (k.face, i0, j0), 30.0);
            let inv = unit_to_local(&off).inverse();
            let mut v: Vec<_> = plants
                .iter()
                .filter_map(|p| {
                    let u = inv * DVec2::new(p.pos[0] as f64, p.pos[1] as f64);
                    let a = (u.x.round() as i64 + (di * CELL as u64) as i64, u.y.round() as i64 + (dj * CELL as u64) as i64);
                    (a.0.abs() < 9000 && a.1.abs() < 9000).then_some((a, p.info, p.pos[3].to_bits()))
                })
                .collect();
            v.sort();
            v
        };
        let a = set(0, 0);
        assert!(a.len() > 1000, "only {} plants", a.len());
        for (di, dj) in [(3, 0), (0, 5), (11, 7)] {
            assert!(a == set(di, dj), "anchor {di}, {dj} cells away changes the plants");
        }
    }

    #[test]
    fn drift_share_matches_the_table() {
        for (k, s) in SPECIES.iter().enumerate() {
            let t = threshold(s.drift_share);
            let n = 40_000u32;
            let m: f32 = (0..n)
                .map(|q| {
                    let h = pcg4d([q, 1, 2, 3]);
                    drift(k, h[0], h[1], t)
                })
                .sum::<f32>()
                / n as f32;
            assert!((m - s.drift_share).abs() < 0.05, "{}: {m} vs {}", s.code, s.drift_share);
        }
    }
}
