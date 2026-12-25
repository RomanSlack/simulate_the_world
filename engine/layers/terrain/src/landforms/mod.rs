//! Landforms (ADR 0350, proposed): what the ground looks like between 32 m and 2 m where the survey
//! is coarser than that. Each generator answers a raw height and a weight for a place ([`Site`]).
//! They are blended here and written into ordinary height pages (levels 19 to 23), so the mesh, the
//! normals, the sun march, the plants, the rocks, the camera and the water all read the same ground.

pub mod site;

use site::{COARSE, Site};

use crate::height::{Terrain, page_finest_m};
use crate::pages::{BORDER, PAGE_CELLS, PageDir, PageKey, SIDE};

/// Level of the measured pages the relief is laid on, and the finest level written.
pub const BASE: u8 = 19;
pub const FINEST: u8 = 23;

pub type Raw = fn(&Site, [u32; 4]) -> f32;
pub type Weight = fn(&Site) -> f32;

pub struct Generator {
    pub name: &'static str,
    pub raw: Raw,
    pub weight: Weight,
}

/// Every generator wired so far.
pub const ALL: &[Generator] = &[];

/// Raw height of the blend and the share of the ground that has a landform, 0 to 1.
/// Weights that sum to more than 1 are scaled back to 1; what is left keeps the plain noise.
pub fn blend(gens: &[&Generator], s: &Site, seed: [u32; 4]) -> (f32, f32) {
    let (mut h, mut sum) = (0.0, 0.0);
    for g in gens {
        let w = (g.weight)(s);
        if w > 0.0 {
            h += w * (g.raw)(s, seed);
            sum += w;
        }
    }
    (h / sum.max(1.0) * s.face_fade(), sum.min(1.0))
}

/// 64 places spread over a level-18 cell (rank-1 lattice, as in [`site::zero_mean`]), as level-32 offsets.
fn lattice(k: u32) -> (u32, u32) {
    (k << 8 | (k * 27 & 63) << 2 | 2, (k * 19 & 63) << 8 | (k * 45 & 63) << 2 | 2)
}

/// Square of pages to write: `n` x `n` level-19 pages from page (`pi`, `pj`) of `face`.
#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub face: u8,
    pub pi: u32,
    pub pj: u32,
    pub n: u32,
}

/// The generated part of a region on its level-23 cells, rows along j: height added, and the share of
/// ground whose noise it replaces. The mean height added to a level-18 cell is zero. Both fall to zero
/// over the region's outermost level-18 cells, so it joins the surface around it.
pub fn relief(r: Region, site: &(dyn Fn(u32, u32) -> Site + Sync), gens: &[&Generator], seed: [u32; 4]) -> (Vec<f32>, Vec<f32>) {
    use rayon::prelude::*;
    let cells = (r.n * PAGE_CELLS / 2) as usize; // level-18 cells per side
    const SUB: usize = 1 << (FINEST as usize - COARSE as usize); // level-23 cells per level-18 cell
    let side = cells * SUB;
    let (ci0, cj0) = (r.pi * PAGE_CELLS / 2, r.pj * PAGE_CELLS / 2);
    let shift = 32 - COARSE;
    let mut h = vec![0.0f32; side * side];
    let mut share = vec![0.0f32; side * side];
    h.par_chunks_mut(side * SUB).zip(share.par_chunks_mut(side * SUB)).enumerate().for_each(|(cj, (h, share))| {
        for ci in 0..cells {
            let (i0, j0) = ((ci0 + ci as u32) << shift, (cj0 + cj as u32) << shift);
            let mean = (0..64).map(|k| lattice(k)).map(|(a, b)| blend(gens, &site(i0 + a, j0 + b), seed).0).sum::<f32>() / 64.0;
            for y in 0..SUB {
                for x in 0..SUB {
                    // the mean of 2 x 2 places: waves shorter than a cell must not alias
                    let (mut m, mut w) = (0.0, 0.0);
                    for q in 0..4u32 {
                        let s = site(i0 + x as u32 * 512 + 128 + (q & 1) * 256, j0 + y as u32 * 512 + 128 + (q >> 1) * 256);
                        let (v, c) = blend(gens, &s, seed);
                        let [a, b] = s.uv(COARSE).map(|t| 30.0 * t * t * (1.0 - t) * (1.0 - t));
                        m += v - mean * a * b;
                        w += c;
                    }
                    let edge = |c: usize, x: usize| {
                        let d = (c * SUB + x) as f32 + 0.5;
                        let t = ((d.min(side as f32 - d) / SUB as f32 - 1.0) / 2.0).clamp(0.0, 1.0);
                        t * t * (3.0 - 2.0 * t)
                    };
                    let e = edge(ci, x) * edge(cj, y) / 4.0;
                    h[y * side + ci * SUB + x] = m * e;
                    share[y * side + ci * SUB + x] = w * e;
                }
            }
        }
    });
    (h, share)
}

/// Mean of each 2 x 2 block.
fn half(a: &[f32], side: usize) -> Vec<f32> {
    let k = side / 2;
    (0..k * k).map(|c| c % k * 2 + c / k * 2 * side).map(|o| (a[o] + a[o + 1] + a[o + side] + a[o + side + 1]) / 4.0).collect()
}

/// All pages of a region, finest level last. Without generators they hold the surface the engine
/// draws there today: the measured page and its noise octaves.
pub fn pages(t: &Terrain, r: Region, site: &(dyn Fn(u32, u32) -> Site + Sync), gens: &[&Generator], seed: [u32; 4]) -> Result<Vec<(u8, Vec<(PageDir, Vec<u16>)>)>, String> {
    use rayon::prelude::*;
    let sh = 32 - u32::from(BASE);
    for pj in r.pj..r.pj + r.n {
        for pi in r.pi..r.pi + r.n {
            let at = |p: u32| u64::from(p * PAGE_CELLS) << sh;
            let measured = (0..4u64).any(|q| t.store.levels.get(&(BASE + 1)).is_some() && {
                let half = u64::from(PAGE_CELLS / 2) << sh;
                t.store.deepest(r.face, at(pi) + (q & 1) * half, at(pj) + (q >> 1) * half, BASE + 1).is_some_and(|k| k.level > BASE)
            });
            if measured || t.store.get(PageKey { level: BASE, face: r.face, pi, pj }).is_none() {
                return Err(format!("level {BASE} page ({pi}, {pj}) of face {} is missing or has finer measured pages", r.face));
            }
        }
    }
    let (mut h, mut share) = relief(r, site, gens, seed);
    let mut side = (r.n * PAGE_CELLS) as usize << (FINEST - BASE);
    let mut out = vec![];
    for level in (BASE..=FINEST).rev() {
        let count = r.n << (level - BASE);
        let cell = 1u64 << (32 - level);
        let (i0, j0) = (u64::from(r.pi << (level - BASE)), u64::from(r.pj << (level - BASE)));
        let made: Vec<(PageDir, Vec<u16>)> = (0..count * count).into_par_iter().map(|c| {
            let (pi, pj) = (c % count, c / count);
            let mut v = Vec::with_capacity((SIDE * SIDE) as usize);
            for y in 0..SIDE as i64 {
                for x in 0..SIDE as i64 {
                    let local = |p: u32, x: i64| i64::from(p * PAGE_CELLS) + x - i64::from(BORDER);
                    let (a, b) = (local(pi, x), local(pj, y));
                    let i = ((i0 * u64::from(PAGE_CELLS)) as i64 + a) as u64 * cell + cell / 2;
                    let j = ((j0 * u64::from(PAGE_CELLS)) as i64 + b) as u64 * cell + cell / 2;
                    let key = t.store.deepest(r.face, i, j, BASE).expect("measured page");
                    let page = t.store.get(key).expect("page");
                    let m = page_finest_m(key);
                    let at = |v: u8| t.eval(&page, m, r.face, i, j, glam::DVec2::ZERO, v, 0.0).h_rel;
                    let plain = at(key.level);
                    let inside = a >= 0 && b >= 0 && (a as usize) < side && (b as usize) < side;
                    let (dh, w) = if inside { (h[b as usize * side + a as usize], share[b as usize * side + a as usize]) } else { (0.0, 0.0) };
                    v.push(plain + (at(level) - plain) * f64::from(1.0 - w) + f64::from(dh));
                }
            }
            quantize(r.face, (i0 as u32) + pi, (j0 as u32) + pj, &v)
        }).collect();
        out.push((level, made));
        if level > BASE {
            (h, share) = (half(&h, side), half(&share, side));
            side /= 2;
        }
    }
    out.reverse();
    Ok(out)
}

fn quantize(face: u8, pi: u32, pj: u32, v: &[f64]) -> (PageDir, Vec<u16>) {
    let range = |it: &mut dyn Iterator<Item = f64>| it.fold((f64::MAX, f64::MIN), |(a, b), h| (a.min(h), b.max(h)));
    let (lo, hi) = range(&mut v.iter().copied());
    let offset = (lo as f32).next_down();
    let scale = (((hi - f64::from(offset)) / 65535.0) as f32).next_up();
    let q = v.iter().map(|h| ((h - f64::from(offset)) / f64::from(scale)).round().clamp(0.0, 65535.0) as u16).collect();
    let side = SIDE as usize;
    let b = BORDER as usize;
    let (hmin, hmax) = range(&mut (b..side - b).flat_map(|y| (b..side - b).map(move |x| v[y * side + x])));
    (PageDir { face, pi, pj, offset, scale, hmin: hmin as f32, hmax: hmax as f32 }, q)
}

/// Writes one level file (`STWTPG01`, the format of [`crate::pages`]).
pub fn write_level(path: &std::path::Path, level: u8, pages: &[(PageDir, Vec<u16>)]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path)?);
    f.write_all(b"STWTPG01")?;
    for w in [u32::from(level), pages.len() as u32, SIDE] {
        f.write_all(&w.to_le_bytes())?;
    }
    for (d, _) in pages {
        for w in [u32::from(d.face), d.pi, d.pj, d.offset.to_bits(), d.scale.to_bits(), d.hmin.to_bits(), d.hmax.to_bits()] {
            f.write_all(&w.to_le_bytes())?;
        }
    }
    for (_, q) in pages {
        f.write_all(bytemuck::cast_slice(q))?;
    }
    f.flush()
}

/// Metres (east, north) per level-18 cell along i and j at a level-32 address.
pub fn metric(face: u8, i: u32, j: u32) -> [[f32; 2]; 2] {
    let half = 1i64 << (31 - COARSE);
    let n = |di: i64, dj: i64| stw_planet_shape::finest_to_normal(face, (i64::from(i) + di) as u64, (i64::from(j) + dj) as u64);
    let c = n(0, 0);
    let east = glam::DVec3::new(-c.y, c.x, 0.0).normalize();
    let north = c.cross(east);
    let step = |a: glam::DVec3, b: glam::DVec3| {
        let (la, lo) = stw_planet_shape::geodetic_from_normal(a);
        let (lb, lp) = stw_planet_shape::geodetic_from_normal(b);
        let d = stw_planet_shape::geodetic_to_ecef(lb, lp, 0.0) - stw_planet_shape::geodetic_to_ecef(la, lo, 0.0);
        [d.dot(east) as f32, d.dot(north) as f32]
    };
    [step(n(-half, 0), n(half, 0)), step(n(0, -half), n(0, half))]
}

/// Stand-in for form-place (ADR 0351): height, gradient and curvature of the measured page; every other
/// field is a neutral constant. `m` is the metric at the middle of the region.
pub fn plain_site(t: &Terrain, face: u8, m: [[f32; 2]; 2], i: u32, j: u32) -> Site {
    let one = f64::from(1u32 << (32 - COARSE));
    let det = m[0][0] * m[1][1] - m[0][1] * m[1][0];
    let at = |i: u32, j: u32| {
        let key = t.store.deepest(face, i.into(), j.into(), BASE).expect("global pages");
        let page = t.store.get(key).expect("page");
        let e = t.eval(&page, 1.0, face, i.into(), j.into(), glam::DVec2::ZERO, key.level, 0.0);
        let (a, b) = ((e.dh_di * one) as f32, (e.dh_dj * one) as f32);
        (e.h_rel as f32, [(a * m[1][1] - b * m[0][1]) / det, (b * m[0][0] - a * m[1][0]) / det])
    };
    let (elev, grad) = at(i, j);
    let d = 1u32 << (31 - COARSE); // half a level-18 cell to each side
    let (e, w) = (at(i.saturating_add(d), j).1, at(i.saturating_sub(d), j).1);
    let (n, s) = (at(i, j.saturating_add(d)).1, at(i, j.saturating_sub(d)).1);
    // second derivatives along the cells, then turned to the fall
    let (gi, gj) = ([e[0] - w[0], e[1] - w[1]], [n[0] - s[0], n[1] - s[1]]);
    let hxx = (gi[0] * m[1][1] - gj[0] * m[0][1]) / det;
    let hxy = (gj[0] * m[0][0] - gi[0] * m[1][0]) / det;
    let hyy = (gj[1] * m[0][0] - gi[1] * m[1][0]) / det;
    let len = grad[0].hypot(grad[1]).max(1e-6);
    let (x, y) = (grad[0] / len, grad[1] / len);
    let along = hxx * x * x + 2.0 * hxy * x * y + hyy * y * y;
    Site {
        face, i, j, metric: m, elev, grad, curv: [along, hxx + hyy - along], area: 1000.0, above_channel: 50.0,
        cliff_above: 0.0, ground: site::Ground::Colluvium, rock: 0.0,
    }
}
