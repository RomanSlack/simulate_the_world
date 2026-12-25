//! Landforms (ADR 0350, proposed): what the ground looks like between 32 m and 2 m where the survey
//! is coarser than that. Each generator answers a raw height and a weight for a place ([`Site`]).
//! They are blended here and written into ordinary height pages (levels 19 to 23), so the mesh, the
//! normals, the sun march, the plants, the rocks, the camera and the water all read the same ground.

pub mod benches;
pub mod chutes;
pub mod cirques;
pub mod creep;
pub mod crests;
pub mod debrisflows;
pub mod deltas;
pub mod dunes;
pub mod falling;
pub mod fans;
pub mod fields;
pub mod flatirons;
pub mod gullies;
pub mod karst;
pub mod landslides;
pub mod ledges;
pub mod moraines;
pub mod nivation;
pub mod playa;
pub mod ribs;
pub mod rivers;
pub mod rockglaciers;
pub mod scree;
pub mod site;
pub mod slabs;
pub mod taluscones;
pub mod tors;
pub mod washes;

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

/// Generators whose lane reports a passed test of its own file. EDITED AFTER THE LAST COMPILE (2026-12-25 01:33):
/// this table and `ALL` were not built or run together in this state. Three kinds of evidence, kept apart: `own` =
/// the lane's test against lidar windows, often seen while tuning; `numbers` = check-forms 73a98ea18, medians of
/// eight drawn windows against four margins; `picture` = check-looks d961092ef, blind sheets (told apart: at a glance).
///
/// | landform | own | numbers | picture |
/// |---|---|---|---|
/// | moraines | passed | inside all four margins | told apart: round pits evenly spread, no ridge |
/// | cirques 4e711adad | passed | relief fits, direction and tails outside | older version told apart: fish scales |
/// | taluscones | passed | relief 0.53 to 0.59 of the lidar, direction outside | close twice, the best so far |
/// | creep | passed | none | close twice |
/// | debrisflows | passed | relief 1.4 times at 1 to 4 m, combed | close on a fan, told apart on open slopes |
/// | fans | passed | relief 0.56 to 0.64, combed | told apart: even braided threads, no trunk |
/// | chutes | passed | relief 0.48 to 0.58, combed | told apart: ruffles on a lake shore |
/// | washes | passed | none | told apart: pieces begin and end on level ground |
/// | scree | passed | none | told apart: bald areas |
/// | crests | passed | none | told apart (older version): a strip of fuzz |
/// | benches, dunes, flatirons, nivation, playa, rivers, rockglaciers, tors | passed | none | none |
/// | waiting: ribs | passed | inside all four margins | told apart outside Olympus; bind-drainage cefca8189: makes pits, rises downhill |
/// | waiting: gullies | passed | none | rejected: combed streaks, gullies on open spurs, pinched ends; newer d1e862ccd better, still told apart |
/// | waiting: ledges | passed | none | told apart; its lane: not ready as default, 1.6 times too strong on unseen ground |
/// | waiting: slabs | fails at 4, 8 and 16 m | none | told apart: paving |
/// | waiting: deltas | fails its window test | none | none |
/// | waiting: deltas, karst, landslides | not reported | none | none |
///
/// Pits at 30 to 40 degrees with ribs in: 0.5 % of the ground (limit 0.2 %), 4.0 per hectare, without ribs 0.3 (bind-drainage).
/// Built into the weights: a chute is smooth, so fans give way to it (gullies must too, when they come back); along
/// the beds ribs give way to flatirons.
pub const ALL: &[Generator] = &[
    Generator { name: "benches", raw: benches::raw, weight: benches::weight },
    Generator { name: "chutes", raw: chutes::raw, weight: chutes::weight },
    Generator { name: "cirques", raw: cirques::raw, weight: cirques::weight },
    Generator { name: "creep", raw: creep::raw, weight: creep::weight },
    Generator { name: "crests", raw: crests::raw, weight: crests::weight },
    Generator { name: "debrisflows", raw: debrisflows::raw, weight: debrisflows::weight },
    Generator { name: "dunes", raw: dunes::raw, weight: dunes::weight },
    Generator { name: "fans", raw: fans::raw, weight: |s| fans::weight(s) * (1.0 - chutes::weight(s)) },
    Generator { name: "flatirons", raw: flatirons::raw, weight: flatirons_on_quartzite },
    Generator { name: "moraines", raw: moraines::raw, weight: moraines::weight },
    Generator { name: "nivation", raw: nivation::raw, weight: nivation::weight },
    Generator { name: "playa", raw: playa::raw, weight: playa::weight },
    Generator { name: "rivers", raw: rivers::raw, weight: rivers::weight },
    Generator { name: "rockglaciers", raw: rockglaciers::raw, weight: rockglaciers::weight },
    Generator { name: "scree", raw: scree::raw, weight: scree::weight },
    Generator { name: "taluscones", raw: taluscones::raw, weight: taluscones::weight },
    Generator { name: "tors", raw: tors::raw, weight: tors::weight },
    Generator { name: "washes", raw: washes::raw, weight: washes::weight },
];

/// Along the beds flatirons win over ribs, on quartzite only: on limestone and shale they are estimates.
fn flatirons_on_quartzite(s: &Site) -> f32 { if s.ground == site::Ground::Quartzite { flatirons::weight(s) } else { 0.0 } }

/// Compiled, but not fit as a default: only by name. The table above says why.
pub const WAITING: &[Generator] = &[
    Generator { name: "deltas", raw: deltas::raw, weight: deltas::weight },
    Generator { name: "gullies", raw: gullies::raw, weight: gullies::weight },
    Generator { name: "karst", raw: karst::raw, weight: karst::weight },
    Generator { name: "landslides", raw: landslides::raw, weight: landslides::weight },
    Generator { name: "ledges", raw: ledges::raw, weight: ledges::weight },
    Generator { name: "ribs", raw: ribs::raw, weight: |s| ribs::weight(s) * (1.0 - flatirons_on_quartzite(s)) },
    Generator { name: "slabs", raw: slabs::raw, weight: slabs::weight },
];

/// Raw height of the blend and the share of the ground that has a landform, 0 to 1.
/// Weights that sum to more than 1 are scaled back to 1; what is left keeps the plain noise.
/// Along channels the height is bent so that no landform dams the water ([`falling`]).
pub fn blend(gens: &[&Generator], s: &Site, seed: [u32; 4]) -> (f32, f32) {
    let (mut h, mut sum) = (0.0, 0.0);
    for g in gens {
        let w = (g.weight)(s);
        if w > 0.0 {
            h += w * (g.raw)(s, seed);
            sum += w;
        }
    }
    (falling::keep_falling(h / sum.max(1.0), s) * s.face_fade(), sum.min(1.0))
}

/// Square of pages to write: `n` x `n` level-19 pages from page (`pi`, `pj`) of `face`.
#[derive(Clone, Copy, Debug)]
pub struct Region {
    pub face: u8,
    pub pi: u32,
    pub pj: u32,
    pub n: u32,
}

/// Calls back with every kind of ground at a level-32 address and its share (shares sum to 1).
pub type Places<'a> = dyn Fn(u32, u32, &mut dyn FnMut(&Site, f32)) + Sync + 'a;

/// The generated part of a region on its level-23 cells, rows along j: height added, and the share of
/// ground whose noise it replaces. The mean height added to a level-18 cell is zero. Both fall to zero
/// over the region's outermost level-18 cells, so it joins the surface around it.
pub fn relief(r: Region, places: &Places, gens: &[&Generator], seed: [u32; 4]) -> (Vec<f32>, Vec<f32>) {
    use rayon::prelude::*;
    let cells = (r.n * PAGE_CELLS / 2) as usize; // level-18 cells per side
    let side = cells * SUB;
    let (i0, j0) = ((r.pi * PAGE_CELLS / 2) << (32 - COARSE), (r.pj * PAGE_CELLS / 2) << (32 - COARSE));
    let edge = |x: usize| {
        let d = x as f32 + 0.5;
        let t = ((d.min(side as f32 - d) / SUB as f32 - RIM as f32) / 2.0).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let mut h = vec![0.0f32; side * side];
    let mut share = vec![0.0f32; side * side];
    h.par_chunks_mut(side).zip(share.par_chunks_mut(side)).enumerate().for_each(|(y, (h, share))| {
        for x in 0..side {
            let e = edge(x) * edge(y) / 4.0;
            // the mean of 2 x 2 places: waves shorter than a cell must not alias
            for q in 0..if e > 0.0 { 4u32 } else { 0 } {
                places(i0 + x as u32 * 512 + 128 + (q & 1) * 256, j0 + y as u32 * 512 + 128 + (q >> 1) * 256, &mut |s, part| {
                    let (v, w) = blend(gens, s, seed);
                    h[x] += v * e * part;
                    share[x] += w * e * part;
                });
            }
        }
    });
    take_means_out(&mut h, cells);
    (h, share)
}

/// Level-23 cells per level-18 cell, and level-18 cells without relief along a region's rim.
const SUB: usize = 1 << (FINEST as usize - COARSE as usize);
const RIM: usize = 2;

/// Subtracts the smooth surface (a quadratic B-spline) that has the same mean as `h` over every
/// level-18 cell. A correction inside each cell alone, zero on its edges, draws a quilt of 32 m pillows
/// (form-benches). The fit takes a fixed number of steps (Richardson with Chebyshev weights: the spline's
/// means have factors between 1/9 and 1, so 12 steps leave 0.05%), so a cell depends on 12 around it.
fn take_means_out(h: &mut [f32], cells: usize) {
    use rayon::prelude::*;
    const STEPS: usize = 12;
    let side = cells * SUB;
    let mean: Vec<f32> = (0..cells * cells).into_par_iter().map(|c| {
        let row = |y: usize| (c / cells * SUB + y) * side + c % cells * SUB;
        (0..SUB).flat_map(|y| h[row(y)..row(y) + SUB].iter()).sum::<f32>() / (SUB * SUB) as f32
    }).collect();
    // The outermost coefficients stay 0, so nothing changes on the region's edge. The next ones are free although
    // their cells hold no relief: else the first cell with relief leaves a sixth of its mean there.
    let edge = |c: usize| [c % cells, c / cells].iter().any(|&x| x == 0 || x == cells - 1);
    let mut k = vec![0.0; cells * cells];
    for step in 0..STEPS {
        let weight = 9.0 / (5.0 + 4.0 * (std::f32::consts::PI * (step as f32 + 0.5) / STEPS as f32).cos());
        let old = k.clone();
        for c in (0..cells * cells).filter(|&c| !edge(c)) {
            // mean of the spline over the cell: 1/6, 2/3, 1/6 along each side
            let line = |c: usize| (old[c - 1] + 4.0 * old[c] + old[c + 1]) / 6.0;
            k[c] += weight * (mean[c] - (line(c - cells) + 4.0 * line(c) + line(c + cells)) / 6.0);
        }
    }
    h.par_chunks_mut(side).enumerate().for_each(|(y, h)| {
        let w = |x: usize| {
            let t = ((x % SUB) as f32 + 0.5) / SUB as f32;
            [0.5 * (1.0 - t) * (1.0 - t), 0.5 + t * (1.0 - t), 0.5 * t * t]
        };
        let (cy, wy) = (y / SUB, w(y));
        for (x, h) in h.iter_mut().enumerate() {
            let (cx, wx) = (x / SUB, w(x));
            for (b, wy) in wy.iter().enumerate() {
                for (a, wx) in wx.iter().enumerate() {
                    let (i, j) = ((cx + a).wrapping_sub(1), (cy + b).wrapping_sub(1));
                    if i < cells && j < cells { *h -= wy * wx * k[j * cells + i]; }
                }
            }
        }
    });
}

/// Mean of each 2 x 2 block.
fn half(a: &[f32], side: usize) -> Vec<f32> {
    let k = side / 2;
    (0..k * k).map(|c| c % k * 2 + c / k * 2 * side).map(|o| (a[o] + a[o + 1] + a[o + side] + a[o + side + 1]) / 4.0).collect()
}

/// A level and its pages: directory entry and samples.
pub type Level = (u8, Vec<(PageDir, Vec<u16>)>);

/// All pages of a region, finest level last. Without generators they hold the surface the engine
/// draws there today: the measured page and its noise octaves. Refuses ground that has finer measured
/// pages, unless `hide_survey` asks for the comparison of generated with measured ground.
pub fn pages(t: &Terrain, r: Region, places: &Places, gens: &[&Generator], seed: [u32; 4], hide_survey: bool) -> Result<Vec<Level>, String> {
    use rayon::prelude::*;
    let sh = 32 - u32::from(BASE);
    for pj in r.pj..r.pj + r.n {
        for pi in r.pi..r.pi + r.n {
            let at = |p: u32| u64::from(p * PAGE_CELLS) << sh;
            let measured = (0..4u64).any(|q| {
                let half = u64::from(PAGE_CELLS / 2) << sh;
                t.store.deepest(r.face, at(pi) + (q & 1) * half, at(pj) + (q >> 1) * half, BASE + 1).is_some_and(|k| k.level > BASE)
            });
            if (measured && !hide_survey) || t.store.get(PageKey { level: BASE, face: r.face, pi, pj }).is_none() {
                return Err(format!("level {BASE} page ({pi}, {pj}) of face {} is missing or has finer measured pages", r.face));
            }
        }
    }
    let (mut h, mut share) = relief(r, places, gens, seed);
    let mut side = ((r.n * PAGE_CELLS) as usize) << (FINEST - BASE);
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
        face, i, j, metric: m, elev, grad, curv: [along, hxx + hyy - along], twist: (x * x - y * y) * hxy + x * y * (hyy - hxx), area: 1000.0, above_channel: 50.0,
        cliff_above: 0.0, ground: site::Ground::Colluvium, rock: 0.0,
    }
}
