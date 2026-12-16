//! Area-weighted pyramid: the rule and its check.
//!
//! Rule (tools/build_field.py): for levels 20 down to 12, a cell's cover is the area-weighted
//! mean of its children that have data, rounded half up (within 1e-9 of an exact half, f64 summation order may round either way), computed in f64 from the stored
//! children (level-21 children: the blended leaf cover). Child areas are
//! [`cell_area_weight`]. A cell's state is the two largest exact community area fractions of
//! its level-21 leaves (leaf mass = area x w0 / 255 for id0 and area x (1 - w0 / 255) for id1),
//! ties to the lower id, `w0 = round(255 m0 / (m0 + m1))`.

use crate::field::{CommunityField, NODATA_WORD, W_NODATA, blend_cover, unpack_state};
use crate::{COARSEST_LEVEL, LEAF_LEVEL, NUM_STRATA};

/// Relative unit-sphere area of cell (i, j) at `level`: gnomonic Jacobian times the quadratic
/// projection's derivative (planet-shape's cube mapping). Same expression, same operation order
/// as the builder. Only ratios between siblings matter; the WGS84 factor differs by less than
/// 1e-6 between siblings.
pub fn cell_area_weight(level: u8, i: u32, j: u32) -> f64 {
    let n = (1u64 << level) as f64;
    let xs = (i as f64 + 0.5) / n - 0.5;
    let ys = (j as f64 + 0.5) / n - 0.5;
    let u = 4.0 / 3.0 * xs * (1.0 + xs.abs());
    let v = 4.0 / 3.0 * ys * (1.0 + ys.abs());
    let du = 4.0 / 3.0 * (1.0 + 2.0 * xs.abs());
    let dv = 4.0 / 3.0 * (1.0 + 2.0 * ys.abs());
    let d = 1.0 + u * u + v * v;
    du * dv / (d * d.sqrt())
}

/// Result of checking one level against its children.
#[derive(Clone, Copy, Debug, Default)]
pub struct LevelCheck {
    pub level: u8,
    pub cells: u64,
    /// max over cells and strata of |stored - exact area-weighted mean| (Q16 units).
    pub max_abs_err: f64,
    /// cells where stored != floor(exact + 0.5) in some stratum (f64 summation-order ties).
    pub rule_mismatches: u64,
    /// cells with data whose children have none, or the reverse.
    pub validity_mismatches: u64,
}

fn child_cover(
    f: &CommunityField,
    level: u8,
    face: u32,
    i: u32,
    j: u32,
) -> Option<[u16; NUM_STRATA]> {
    if level == LEAF_LEVEL {
        return blend_cover(f.stored_state(level, face, i, j), &f.cover_table);
    }
    if f.stored_state(level, face, i, j) == NODATA_WORD {
        return None;
    }
    let w = f.cover.get(&level)?.cell(face, i, j)?;
    let mut out = [0u16; NUM_STRATA];
    for k in 0..4 {
        out[2 * k] = (w[k] & 0xFFFF) as u16;
        out[2 * k + 1] = (w[k] >> 16) as u16;
    }
    Some(out)
}

/// Checks every stored cover cell of `level` (12..=20) against its children.
/// `crop` is the level-21 box `[i0, j0, i1, j1)` of a cropped page set (the
/// `dive/` pages): cells not entirely inside it are skipped, since their
/// children outside the crop were not written.
pub fn check_cover_level(f: &CommunityField, level: u8, crop: Option<[u32; 4]>) -> LevelCheck {
    assert!((COARSEST_LEVEL..LEAF_LEVEL).contains(&level));
    let mut r = LevelCheck {
        level,
        ..Default::default()
    };
    let Some(pages) = f.cover.get(&level) else {
        return r;
    };
    for &(face, pi, pj) in &pages.keys {
        for cj in 0..64 {
            for ci in 0..64 {
                let (i, j) = (pi * 64 + ci, pj * 64 + cj);
                if !inside(crop, level, i, j) {
                    continue;
                }
                let here = child_cover(f, level, face, i, j);
                let mut num = [0f64; NUM_STRATA];
                let mut den = 0f64;
                for q in 0..4 {
                    let (a, b) = (2 * i + (q & 1), 2 * j + (q >> 1));
                    if let Some(c) = child_cover(f, level + 1, face, a, b) {
                        let w = cell_area_weight(level + 1, a, b);
                        den += w;
                        for s in 0..NUM_STRATA {
                            num[s] += c[s] as f64 * w;
                        }
                    }
                }
                match (here, den > 0.0) {
                    (None, false) => {}
                    (Some(c), true) => {
                        r.cells += 1;
                        let mut bad = false;
                        for s in 0..NUM_STRATA {
                            let exact = num[s] / den;
                            r.max_abs_err = r.max_abs_err.max((c[s] as f64 - exact).abs());
                            let half = ((exact - exact.floor()) - 0.5).abs() <= 1e-9;
                            bad |= c[s] as f64 != (exact + 0.5).floor()
                                && !(half && (c[s] as f64 - exact).abs() <= 0.5 + 1e-9);
                        }
                        r.rule_mismatches += bad as u64;
                    }
                    _ => r.validity_mismatches += 1,
                }
            }
        }
    }
    r
}

/// True if the level-`level` cell (i, j) lies entirely inside the level-21 box `crop`.
pub fn inside(crop: Option<[u32; 4]>, level: u8, i: u32, j: u32) -> bool {
    let Some([i0, j0, i1, j1]) = crop else {
        return true;
    };
    let s = (LEAF_LEVEL - level) as u32;
    let (a, b) = ((i as u64) << s, (j as u64) << s);
    let n = 1u64 << s;
    a >= i0 as u64 && b >= j0 as u64 && a + n <= i1 as u64 && b + n <= j1 as u64
}

/// Exact community masses of the level-`level` cell (i, j) from its leaves, sorted by id.
pub fn leaf_masses(f: &CommunityField, level: u8, face: u32, i: u32, j: u32) -> Vec<(u32, f64)> {
    let s = LEAF_LEVEL - level;
    let n = 1u32 << s;
    let mut m: Vec<(u32, f64)> = Vec::new();
    let mut add = |id: u32, v: f64| match m.binary_search_by_key(&id, |e| e.0) {
        Ok(k) => m[k].1 += v,
        Err(k) => m.insert(k, (id, v)),
    };
    for dj in 0..n {
        for di in 0..n {
            let (a, b) = ((i << s) + di, (j << s) + dj);
            let (x, y, w0) = unpack_state(f.stored_state(LEAF_LEVEL, face, a, b));
            if x == W_NODATA {
                continue;
            }
            let area = cell_area_weight(LEAF_LEVEL, a, b);
            let w = w0 as f64 / 255.0;
            add(x, area * w);
            add(y, area * (1.0 - w));
        }
    }
    m
}

/// Is the stored state of a coarse cell the rule's result for these masses? Ties within 1e-9
/// relative accept either order; w0 may differ by 1 at a rounding tie; a canonical pure cell
/// (`id1 = id0`, `w0 = 255`) is accepted where the second community rounds to 0.
pub fn state_matches(stored: u32, masses: &[(u32, f64)]) -> bool {
    let (a, b, w0) = unpack_state(stored);
    let mut v: Vec<(u32, f64)> = masses.iter().copied().filter(|e| e.1 > 0.0).collect();
    if v.is_empty() {
        return a == W_NODATA;
    }
    v.sort_by(|x, y| y.1.partial_cmp(&x.1).unwrap().then(x.0.cmp(&y.0)));
    let tol = 1e-9 * v[0].1;
    let ok_id = |id: u32, rank: usize| {
        v.iter()
            .any(|e| e.0 == id && (e.1 - v[rank].1).abs() <= tol)
    };
    if v.len() == 1 {
        return a == v[0].0 && b == v[0].0 && w0 == 255;
    }
    let m0 = v[0].1;
    let m1 = v[1].1;
    let expect = (255.0 * m0 / (m0 + m1)).round_ties_even().max(128.0);
    if a == b {
        // canonical pure cell: the second community rounded to 0 of 255
        return ok_id(a, 0) && w0 == 255 && expect >= 254.0;
    }
    ok_id(a, 0) && ok_id(b, 1) && (w0 as f64 - expect).abs() <= 1.0
}
