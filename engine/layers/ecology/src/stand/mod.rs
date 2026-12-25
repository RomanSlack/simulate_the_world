//! Stands: where the stems of a woody community stand, how big each is, and exact counts at every
//! level, as a pure integer function of the cell address, the seed and the data (no simulation).
//!
//! Real stands gather, and neighbours are alike in size, because seeds fall near parents and
//! whole patches start together after a fire, slide, windthrow or beetle outbreak. Three parts
//! reproduce that:
//! 1. **Cohorts** ([`cohort`]): patches of about 280, 70, 35 and 18 m with one hashed value each.
//!    Their sum sets the size of the trees in a patch, and (as a second, independent sum) how
//!    thickly it is stocked. Small trees stand closer (Reineke 1933 self-thinning).
//! 2. **Counts** ([`quota`]): a root cell's stems come from the data's cover alone; five integer
//!    splits place them. A view that only needs a count stops at any level and agrees exactly.
//! 3. **Neighbours**: a stem moves off a neighbour's crown inside its own cell, and one under a
//!    taller crown is held down. Both read only the 7 x 7 cells around it.
//!
//! Constants are fitted to 1 m lidar canopy heights of Mount Olympus and to Utah FIA plots
//! (README "Stands"); [`pattern`] measures them.

pub mod pattern;
pub mod quota;

use quota::{DEPTH, LEAVES, ROOT_LEVEL, RootCounts, SIDE, SITE_DEPTH, SITE_SIDE, SITES};
use stw_procgen_core::pcg4d;

/// Lattice level of the stem cells (at most one stem each, about 2.2 m) and of the site cells the
/// caller's data is read at.
pub const STEM_LEVEL: u8 = ROOT_LEVEL + DEPTH as u8;
pub const SITE_LEVEL: u8 = STEM_LEVEL - 1;
/// Levels of the cohort patches, coarse to fine.
pub const COHORT_LEVELS: [u8; 4] = [15, 17, 18, 19];
/// Cells around a stem that can change its position or height.
const REACH: i64 = 3;

/// How a kind of stand grows. All amounts are base-2 logarithms in 1/256.
#[derive(Clone, Copy, Debug)]
pub struct Habit {
    /// Spread of tree size over the cohort patches of each level.
    pub size: [i32; 4],
    /// Spread of stocking over the patches of each level.
    pub stocking: [i32; 4],
    /// Spread of size among the trees of one patch.
    pub single: i32,
    /// Fall of stem density with tree height: 256 halves the stems when height doubles.
    pub thinning: i32,
    /// Hashed spread of the weights at each split (71 m to 2.2 m).
    pub scatter: [i32; DEPTH as usize],
}

/// Subalpine and mixed conifer.
pub const CONIFER: Habit = Habit { size: [96, 68, 64, 80], stocking: [0, 50, 150, 170], single: 110, thinning: 250, scatter: [0, 90, 120, 150, 155] };

/// Quaking aspen: a clone's stems start together, so they are close to one height (Utah plots:
/// spread of height within a plot 0.22 of the mean, against 0.30 for spruce and fir), and gather
/// more. No lidar map of an aspen stand was measured.
pub const ASPEN: Habit = Habit { size: [70, 50, 20, 30], stocking: [0, 60, 190, 230], single: 72, thinning: 330, scatter: [0, 100, 150, 180, 160] };

/// What the caller's data says at one site cell.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Site {
    /// Stems expected in this cell if its trees had the site's usual height, in 1/256.
    pub stems_q8: u32,
    /// Preference among the cells of a root (base-2 logarithm in 1/256): cracks, draws, soil.
    pub prefer_q8: i32,
    /// Usual height of a grown tree here (m).
    pub height_m: f32,
}

/// One stem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stem {
    /// Stem cell (level 22) on the face.
    pub ci: u32,
    pub cj: u32,
    /// Position in the cell, 1/256 of it.
    pub jit: [u8; 2],
    pub height_m: f32,
    /// Size of the patch's trees against the site's usual height (base-2 logarithm in 1/256).
    pub cohort_q8: i32,
    /// A taller crown stands over it.
    pub under: bool,
    pub hash: u32,
}

/// Standard normal value of a hash in 1/256 (sum of its four bytes).
pub fn normal_q8(h: u32) -> i32 {
    let s = (h & 255) + (h >> 8 & 255) + (h >> 16 & 255) + (h >> 24);
    ((s as i32 - 510) * 443) >> 8
}

/// `2^(x / 256)` in 1/256, for x in -2048..=2048.
pub fn exp2_q8(x: i32) -> u32 {
    let x = x.clamp(-2048, 2048);
    let (whole, f) = (x >> 8, (x & 255) as u32);
    // 1 + f (0.6565 + 0.3435 f), within 0.3%; Q16
    let m = 65_536 + f * (168 + ((88 * f) >> 8));
    (if whole >= 0 { m << whole } else { m >> -whole }) >> 8
}

/// Trees much taller than the usual are rarer than much shorter ones: the tall side is cut to a
/// third beyond a quarter of a doubling.
fn settle(z: i32) -> i32 {
    if z > 64 { 64 + (z - 64) / 3 } else { z }
}

/// [`Site::stems_q8`] of a site cell of `area_m2` for a crown cover (0 to 1) by trees whose usual
/// height is `height_m`. Crowns overlap, so the cover saturates: `1 - exp(-stems x crown area)`.
/// `PACK` makes up for the trees that stand in clumps and under others.
pub fn stems_for_cover(cover: f32, height_m: f32, area_m2: f32) -> u32 {
    const PACK: f32 = 1.25;
    let crown = std::f32::consts::PI * crown_m(height_m).powi(2);
    (-(1.0 - cover.clamp(0.0, 0.95)).ln() * area_m2 / crown * PACK * 256.0).round() as u32
}

fn value_noise(face: u32, x: u32, y: u32, shift: u32, seed: u32) -> i32 {
    let (ci, cj) = (x >> shift, y >> shift);
    let (fx, fy) = ((x >> (shift - 6)) & 63, (y >> (shift - 6)) & 63);
    let v = |a: u32, b: u32| pcg4d([ci.wrapping_add(a), cj.wrapping_add(b), face | shift << 8, seed])[0] & 1023;
    ((v(0, 0) * (64 - fx) * (64 - fy) + v(1, 0) * fx * (64 - fy) + v(0, 1) * (64 - fx) * fy + v(1, 1) * fx * fy) >> 12) as i32 - 512
}

/// Hash of the patch of `level` that owns a point (finest units): the nearest of the jittered
/// cell centres, seen through a warp of half a cell, so edges wander and follow no grid.
pub fn patch(seed: u32, face: u32, i: u32, j: u32, level: u8) -> [u32; 4] {
    // patch cells of 1024 steps
    let sh = 32 - level as u32 - 10;
    let (px, py) = (i >> sh, j >> sh);
    let s = seed ^ (level as u32) << 24;
    let x = px as i32 + ((value_noise(face, px, py, 9, s ^ 1) * 3) >> 2);
    let y = py as i32 + ((value_noise(face, px, py, 9, s ^ 2) * 3) >> 2);
    let (ci, cj) = (x >> 10, y >> 10);
    let (mut best, mut own) = (i32::MAX, [0u32; 4]);
    for q in 0..9 {
        let (a, b) = (ci + q % 3 - 1, cj + q / 3 - 1);
        let h = pcg4d([a as u32, b as u32, face | (level as u32) << 8, seed]);
        let (dx, dy) = ((a << 10) + (h[0] & 1023) as i32 - x, (b << 10) + (h[0] >> 10 & 1023) as i32 - y);
        let d = dx * dx + dy * dy;
        if d < best {
            (best, own) = (d, h);
        }
    }
    own
}

/// Size and stocking of the cohort at a point (base-2 logarithms in 1/256, mean 0).
pub fn cohort(habit: &Habit, seed: u32, face: u32, i: u32, j: u32) -> [i32; 2] {
    let (mut size, mut stock) = (0, 0);
    for (k, &level) in COHORT_LEVELS.iter().enumerate() {
        if habit.size[k] != 0 || habit.stocking[k] != 0 {
            let h = patch(seed, face, i, j, level);
            size += (normal_q8(h[1]) * habit.size[k]) >> 8;
            stock += (normal_q8(h[2]) * habit.stocking[k]) >> 8;
        }
    }
    [size, stock]
}

/// Centre of a site cell in finest units.
fn centre(c: u32) -> u32 {
    (c << (32 - SITE_LEVEL as u32)) + (1 << (31 - SITE_LEVEL as u32))
}

/// A root cell worked out: its counts, and the cohort size and usual height of its site cells.
pub struct Root {
    pub counts: RootCounts,
    size: [i16; SITES],
    height_m: [f32; SITES],
}

/// Stems of root (i, j). `site` takes site cell (level 21) coordinates.
pub fn root(habit: &Habit, seed: u32, face: u32, i: u32, j: u32, site: &impl Fn(u32, u32) -> Site) -> Root {
    let (mut sum, mut w, mut size, mut height_m) = (0u32, [0u32; SITES], [0i16; SITES], [0.0f32; SITES]);
    for k in 0..SITES {
        let (ci, cj) = ((i << SITE_DEPTH) + (k % SITE_SIDE) as u32, (j << SITE_DEPTH) + (k / SITE_SIDE) as u32);
        let s = site(ci, cj);
        if s.stems_q8 > 0 {
            let [z, stock] = cohort(habit, seed, face, centre(ci), centre(cj));
            let mean = (s.stems_q8.min(1024) * exp2_q8(-((z * habit.thinning) >> 8))) >> 8;
            sum += mean;
            w[k] = ((mean.min(4096) as u64 * exp2_q8(stock + s.prefer_q8) as u64) >> 6).clamp(1, 1 << 20) as u32;
            size[k] = z as i16;
            height_m[k] = s.height_m;
        }
    }
    let jitter = |d: u32, h: u32| exp2_q8((normal_q8(h.wrapping_mul(0x9e37_79b1)) * habit.scatter[d as usize - 1]) >> 8);
    Root { counts: RootCounts::new(seed, face, i, j, sum, &w, jitter), size, height_m }
}

/// Crown radius (m) of a tree, for spacing.
fn crown_m(h: f32) -> f32 {
    pattern::crown_radius(h)
}

/// The stems of the cells `[i0, i0 + w) x [j0, j0 + h)` of a face, row by row. Any two windows
/// agree exactly where they overlap, and `Root::counts` of the roots inside agree with them.
/// `cell_m` is the edge of a stem cell (m), `site` the data at a site cell (level 21).
pub fn stems(habit: &Habit, seed: u32, face: u32, [i0, j0]: [u32; 2], [cols, rows]: [usize; 2], cell_m: f32, site: &impl Fn(u32, u32) -> Site) -> Vec<Stem> {
    let edge = 1i64 << STEM_LEVEL;
    let lo = |c: u32| (c as i64 - REACH).max(0) as u32 >> DEPTH;
    let hi = |c: u32, n: usize| (c as i64 + n as i64 - 1 + REACH).min(edge - 1) as u32 >> DEPTH;
    let (ri, rj) = (lo(i0), lo(j0));
    let (nx, ny) = ((hi(i0, cols) - ri + 1) as usize, (hi(j0, rows) - rj + 1) as usize);
    // First draft of every stem: a point in its cell and the height its cohort gives it.
    #[derive(Clone, Copy)]
    struct Draft {
        x: f32,
        y: f32,
        h: f32,
        z: i32,
        hash: u32,
    }
    let w = nx * SIDE;
    let mut draft: Vec<Option<Draft>> = vec![None; w * ny * SIDE];
    for r in 0..nx * ny {
        let (a, b) = (ri + (r % nx) as u32, rj + (r / nx) as u32);
        let root = root(habit, seed, face, a, b, site);
        for k in 0..LEAVES {
            let (x, y) = (k % SIDE, k / SIDE);
            if root.counts.at(DEPTH, x, y) == 0 {
                continue;
            }
            let (ci, cj) = ((a << DEPTH) + x as u32, (b << DEPTH) + y as u32);
            let h = pcg4d([ci, cj, face | 0x100, seed]);
            let c = y / 2 * SITE_SIDE + x / 2;
            let z = root.size[c] as i32 + ((normal_q8(h[1]) * habit.single) >> 8);
            draft[((r / nx) * SIDE + y) * w + (r % nx) * SIDE + x] = Some(Draft {
                x: (h[0] & 0xffff) as f32 / 65_536.0,
                y: (h[0] >> 16) as f32 / 65_536.0,
                h: root.height_m[c] * (settle(z) as f32 / 256.0).exp2(),
                z: root.size[c] as i32,
                hash: h[2],
            });
        }
    }
    let at = |x: i64, y: i64| if x < 0 || y < 0 || x >= w as i64 || y >= (ny * SIDE) as i64 { None } else { draft[y as usize * w + x as usize] };
    let mut out = Vec::new();
    for y in 0..rows {
        for x in 0..cols {
            let (gx, gy) = ((i0 - (ri << DEPTH)) as i64 + x as i64, (j0 - (rj << DEPTH)) as i64 + y as i64);
            let Some(d) = at(gx, gy) else { continue };
            let (mut px, mut py, mut cover) = (0.0f32, 0.0f32, 0.0f32);
            for q in 0..(2 * REACH + 1) * (2 * REACH + 1) {
                let (dx, dy) = (q % (2 * REACH + 1) - REACH, q / (2 * REACH + 1) - REACH);
                if (dx, dy) == (0, 0) {
                    continue;
                }
                if let Some(o) = at(gx + dx, gy + dy) {
                    let v = [(d.x - o.x - dx as f32) * cell_m, (d.y - o.y - dy as f32) * cell_m];
                    let dist = (v[0] * v[0] + v[1] * v[1]).sqrt().max(0.05);
                    // Both give way; the smaller one more.
                    let want = 0.35 * (crown_m(d.h) + crown_m(o.h));
                    if dist < want {
                        let push = (want - dist) * o.h / (d.h + o.h) / dist;
                        px += v[0] * push;
                        py += v[1] * push;
                    }
                    if o.h > d.h {
                        cover = cover.max(1.0 - dist / (1.5 * crown_m(o.h)));
                    }
                }
            }
            let jit = [d.x + px / cell_m, d.y + py / cell_m].map(|v| (v * 256.0).clamp(0.0, 255.0) as u8);
            out.push(Stem {
                ci: i0 + x as u32,
                cj: j0 + y as u32,
                jit,
                height_m: d.h * (1.0 - 0.5 * cover),
                cohort_q8: d.z,
                under: cover > 0.3,
                hash: d.hash,
            });
        }
    }
    out
}

/// The tallest stem of each site cell (level 21, 2 x 2 stem cells), for a map with room for one
/// tree per cell. The stems left out are shorter and stand within 6 m of the one kept.
/// `stems` as [`stems`] returns them for an even corner and size.
pub fn tallest(stems: &[Stem], [i0, j0]: [u32; 2], [cols, rows]: [usize; 2]) -> Vec<Stem> {
    let m = cols / 2;
    let mut best: Vec<Option<Stem>> = vec![None; m * (rows / 2)];
    for s in stems {
        let b = &mut best[((s.cj - j0) / 2) as usize * m + ((s.ci - i0) / 2) as usize];
        if b.is_none_or(|o| s.height_m > o.height_m) {
            *b = Some(*s);
        }
    }
    best.into_iter().flatten().collect()
}
