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

use crate::mesh::VARIANTS;
use crate::species::{Habitat, NUM_HABITATS, SPECIES, Species, bloom, elevation, habitat};

/// A species' weight on ground with these habitat shares. Without groves (`clones::groves_on`)
/// aspen ground is an open slope: only what also grows in open meadow stands there, not the floor
/// of a shady grove.
fn weight(s: &Species, share: &[f32; NUM_HABITATS], groves: bool) -> f32 {
    let (aspen, meadow) = (Habitat::Aspen as usize, Habitat::Meadow as usize);
    (0..NUM_HABITATS).map(|h| share[h] * if h == aspen && !groves { s.habitat[aspen].min(s.habitat[meadow]) } else { s.habitat[h] }).sum()
}

/// Bloom window: texels per side and finest-unit shift (35 m texels, about 9 km across).
pub const WINDOW: u32 = 256;
pub const WINDOW_SHIFT: u32 = 14;
pub const WINDOW_LAYERS: usize = 4;
/// Placement cell, finest units (power of two).
pub const CELL: i64 = 128;
/// Height grid around the anchor: texels per side, finest units per texel (0.55 m).
const GRID: usize = 256;
const GRID_UNITS: i64 = 256;

/// Where no flower roots, such as a creek: surface normal and height (m) of the point.
pub type KeepOut = std::sync::Arc<dyn Fn(glam::DVec3, f64) -> bool + Send + Sync>;
/// Drift octaves (finest-unit shifts: 71, 18 and 4.4 m) and weights; shader twins.
pub(crate) const DRIFT: [(u32, f32); 3] = [(15, 0.375), (13, 0.375), (11, 0.25)];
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
    let x = drift_noise(species, i, j, 3);
    crate::species::smoothstep(thresh - EDGE, thresh + EDGE, x)
}

/// Nodes per side of the drift field.
pub const FIELD: u32 = 256;
/// Two sets of nodes: octaves summed, and nodes a set moves by. On the lattice of the finest octave
/// summed (4.4 m and 18 m), bilinear interpolation gives the sum exactly.
pub const FIELD_SETS: [(usize, i64); 2] = [(3, 64), (2, 32)];

/// Drift noise of every species around the camera, so that the far tint reads it instead of hashing
/// four lattice corners per species, octave and pixel. The coarse set serves pixels too wide for
/// the finest octave: each octave keeps its own fade (ADR 0010).
pub struct Field {
    /// First node of each set (finest unit >> shift of its lattice).
    pub at: [[i64; 2]; 2],
    /// Half floats, [`WINDOW_LAYERS`] layers of four species per set.
    pub texels: Vec<[u16; 4]>,
}

/// First node of a set around a finest-unit address.
pub fn field_at(set: usize, i: u64) -> i64 {
    let (octaves, snap) = FIELD_SETS[set];
    ((i >> DRIFT[octaves - 1].0) as i64).div_euclid(snap) * snap + snap / 2 - FIELD as i64 / 2
}

pub fn build_field(at: [[i64; 2]; 2]) -> Field {
    let n = FIELD as usize;
    let layer = n * n * WINDOW_LAYERS;
    let texels = (0..layer * FIELD_SETS.len())
        .into_par_iter()
        .with_min_len(4096)
        .map(|q| {
            let (set, q) = (q / layer, q % layer);
            let octaves = FIELD_SETS[set].0;
            let node = |c: i64, k: usize| ((c + k as i64) << DRIFT[octaves - 1].0) as u32;
            let (i, j) = (node(at[set][0], q % n), node(at[set][1], q / n % n));
            std::array::from_fn(|k| match SPECIES.get(q / (n * n) * 4 + k) {
                Some(_) => half::f16::from_f32(drift_noise(q / (n * n) * 4 + k, i, j, octaves)).to_bits(),
                None => 0,
            })
        })
        .collect();
    Field { at, texels }
}

/// Weighted sum of the first octaves.
fn drift_noise(species: usize, i: u32, j: u32, octaves: usize) -> f32 {
    DRIFT[..octaves].iter().map(|&(sh, a)| a * noise8(i, j, sh, salt(species))).sum()
}

/// Today's share of the drift density per species (elevation x habitat x bloom), 35 m texels.
pub struct Window {
    pub face: u8,
    /// First texel (level 32 - [`WINDOW_SHIFT`] cells).
    pub ci: i64,
    pub cj: i64,
    pub texels: Vec<[u8; 4]>,
}

pub fn build_window(t: &Terrain, field: &CommunityField, doy: f32, (face, ci, cj): (u8, i64, i64)) -> Window {
    let hab: Vec<Option<usize>> = stw_ecology::communities().iter().map(|c| habitat(&c.name).map(|h| h as usize)).collect();
    let groves = stw_ecology::clones::groves_on();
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
                    let w = weight(s, &share, groves);
                    *o = (255.0 * w * elevation(s, h) * bloom(s, doy, h)).round().min(255.0) as u8;
                }
            }
            out
        })
        .collect();
    let texels = (0..WINDOW_LAYERS).flat_map(|l| rows.iter().map(move |r| [r[l * 4], r[l * 4 + 1], r[l * 4 + 2], r[l * 4 + 3]])).collect();
    Window { face, ci, cj, texels }
}

impl Window {
    /// Bilinear density share of every species at a finest-unit address.
    pub(crate) fn at(&self, i: i64, j: i64) -> [f32; 4 * WINDOW_LAYERS] {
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
pub fn place(t: &Terrain, win: &Window, lakes: Option<&Region>, keep_out: Option<&KeepOut>, (face, i0, j0): (u8, u64, u64), radius_m: f64) -> (OffsetAnchor, Vec<Plant>) {
    let h_ref = t.height_at_key(face, i0, j0, DVec2::ZERO, 26).0;
    let off = OffsetAnchor::enu(face, i0, j0, h_ref);
    let u2l = unit_to_local(&off);
    if win.at(i0 as i64, j0 as i64).iter().all(|&w| w == 0.0) && win.texels.iter().all(|t| *t == [0; 4]) {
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
            if keep_out.is_some_and(|f| f(stw_planet_shape::finest_to_normal(face, i, j), h)) {
                return f64::NAN;
            }
            h
        })
        .collect();
    let thresh: Vec<f32> = SPECIES.iter().map(|s| threshold(s.drift_share)).collect();
    let unit_m = u2l.determinant().abs().sqrt();
    let half = (radius_m / (unit_m * CELL as f64)).ceil() as i64;
    let (bi, bj) = (i0 as i64 / CELL, j0 as i64 / CELL);
    let plants = (-half..=half)
        .into_par_iter()
        .flat_map_iter(|y| {
            let (heights, thresh) = (&heights, &thresh);
            let mut block = ([0f32; 4 * WINDOW_LAYERS], 0f32);
            (-half..=half).filter_map(move |x| {
                let (ci, cj) = (bi + x, bj + y);
                let (ui, uj) = (ci * CELL + CELL / 2, cj * CELL + CELL / 2);
                // bloom and cell area of the 8 x 8 cells around: by their address, never the anchor's
                if x == -half || ci.rem_euclid(8) == 0 {
                    let mid = |c: i64| (c.div_euclid(8) * 8 + 4).max(0) * CELL; // a face edge can lie within reach
                    let at = OffsetAnchor::enu(face, mid(ci) as u64, mid(cj) as u64, 0.0);
                    block = (win.at(mid(ci), mid(cj)), (unit_to_local(&at).determinant().abs() * (CELL * CELL) as f64) as f32);
                }
                let (dens, cell_m2) = &block;
                let h = pcg4d([ci as u32, cj as u32, 0x706c, face as u32]);
                let pick = (h[0] >> 8) as f32 / 16_777_216.0;
                // clumps within a drift: seedlings stand near their parents
                let clump = 0.25 + 1.5 * noise8(ui as u32, uj as u32, 9, 0x636c) / 255.0;
                let mut acc = 0.0;
                let mut chosen = None;
                for (k, s) in SPECIES.iter().enumerate() {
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
                let scale = 0.50 + 0.92 * r(g[0]);
                Some(Plant {
                    pos: [l.x as f32, l.y as f32, (z - h_ref) as f32 - 0.012, scale],
                    pose: [r(g[1]) * std::f32::consts::TAU, (r(g[2]) - 0.5) * 0.35, (r(g[3]) - 0.5) * 0.35, 0.0],
                    info: [k as u32, h[3] % VARIANTS as u32, g[0] ^ g[3], 0],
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
        let win = Window { face: k.face, ci: c(k.i), cj: c(k.j), texels };
        let set = |di: u64, dj: u64| {
            let (i0, j0) = (k.i as u64 + di * CELL as u64, k.j as u64 + dj * CELL as u64);
            let (off, plants) = place(&t, &win, None, None, (k.face, i0, j0), 30.0);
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

    /// The field read bilinearly is the noise itself, in both sets.
    #[test]
    fn field_holds_the_drift_noise() {
        let (i0, j0) = (1_834_567_890u32, 912_345_678u32);
        let f = build_field([0, 1].map(|s| [field_at(s, i0 as u64), field_at(s, j0 as u64)]));
        let n = FIELD as usize;
        for q in 0..8000u32 {
            let h = pcg4d([q, 7, 7, 7]);
            let set = q as usize % 2;
            let (octaves, k) = (FIELD_SETS[set].0, h[2] as usize % SPECIES.len());
            let shift = DRIFT[octaves - 1].0;
            let span = 80u32 << shift;
            let (i, j) = (i0 + h[0] % (2 * span) - span, j0 + h[1] % (2 * span) - span);
            let (x, y) = ((i as i64 >> shift) - f.at[set][0], (j as i64 >> shift) - f.at[set][1]);
            assert!(x >= 0 && y >= 0 && x < n as i64 - 1 && y < n as i64 - 1);
            let first = (set * WINDOW_LAYERS + k / 4) * n * n;
            let v = |a: usize, b: usize| half::f16::from_bits(f.texels[first + (y as usize + b) * n + x as usize + a][k % 4]).to_f32();
            let s = (1u32 << shift) as f32;
            let (tx, ty) = ((i % (1 << shift)) as f32 / s, (j % (1 << shift)) as f32 / s);
            let (a, b) = (v(0, 0) + (v(1, 0) - v(0, 0)) * tx, v(0, 1) + (v(1, 1) - v(0, 1)) * tx);
            let (got, want) = (a + (b - a) * ty, drift_noise(k, i, j, octaves));
            assert!((got - want).abs() < 0.1, "set {set}, species {k}: {got} {want}");
        }
    }

    #[test]
    fn no_grove_floor_on_open_slopes() {
        let mut aspen = [0.0; NUM_HABITATS];
        aspen[Habitat::Aspen as usize] = 1.0;
        for code in ["THFE", "MECI3"] {
            let s = &SPECIES[crate::species::index(code)];
            assert_eq!(weight(s, &aspen, true), 1.0);
            assert!(weight(s, &aspen, false) <= 0.1, "{code} carpets a slope without trees");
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
