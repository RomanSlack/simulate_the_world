#![allow(dead_code)]
pub mod gpu;

use std::path::PathBuf;

use stw_ecology::field::{NODATA_WORD, W_WATER};
use stw_ecology::{CommunityField, PageSet, pack_state};
use stw_procgen_core::pcg4d;

/// Synthetic field: level-21 leaves over 4 x 4 pages (256 x 256 cells) starting at page
/// (PI0, PJ0) on face 4, with blobs of 6 communities, ecotone weights, water and holes; levels
/// 18 to 20 hold unrelated random states and covers (parity tests only need valid words).
pub const PI0: u32 = 900;
pub const PJ0: u32 = 8400;
pub const NP: u32 = 4;

pub fn h(a: u32, b: u32, c: u32) -> u32 {
    pcg4d([a, b, c, 0x0E_C0_00_05])[0]
}

fn leaf_word(i: u32, j: u32) -> u32 {
    let r = h(i, j, 1);
    if r.is_multiple_of(97) {
        return NODATA_WORD;
    }
    let a = h(i >> 3, j >> 3, 2) % 6;
    let b = if r.is_multiple_of(5) {
        a
    } else {
        h((i + 4) >> 3, (j + 4) >> 3, 3) % 7
    };
    let a = if a == 5 { W_WATER } else { a };
    let b = if b == 6 { W_WATER } else { b };
    let w0 = if a == b { 255 } else { 128 + h(i, j, 4) % 128 };
    pack_state(a, b, w0)
}

pub fn synthetic_field() -> CommunityField {
    let mut f = CommunityField {
        cover_table: stw_ecology::table::cover_table(),
        ..Default::default()
    };
    for level in 18u8..=21 {
        let s = 21 - level as u32;
        let (p0, q0) = (PI0 >> s, PJ0 >> s);
        let n = (NP >> s).max(1);
        let mut set = PageSet {
            level,
            words: 1,
            ..Default::default()
        };
        let mut cov = PageSet {
            level,
            words: 4,
            ..Default::default()
        };
        for pi in p0..p0 + n {
            for pj in q0..q0 + n {
                set.keys.push((4, pi, pj));
                cov.keys.push((4, pi, pj));
            }
        }
        set.keys.sort();
        cov.keys.sort();
        for &(_, pi, pj) in &set.keys {
            for cj in 0..64 {
                for ci in 0..64 {
                    let (i, j) = (pi * 64 + ci, pj * 64 + cj);
                    let w = if level == 21 {
                        leaf_word(i, j)
                    } else {
                        leaf_word(i * 7 + level as u32, j * 3)
                    };
                    set.data.push(w);
                    for k in 0..4 {
                        cov.data.push(h(i, j, 10 + k + 4 * level as u32));
                    }
                }
            }
        }
        f.state.insert(level, set);
        if level < 21 {
            f.cover.insert(level, cov);
        }
    }
    f
}

/// Real pages: `$STW_ECOLOGY_FIELD`, else `$STW_DATA/derived/ecology/field/v2/dive`, else
/// `.../v2`. None (with a loud notice) when no build exists on this machine.
pub fn real_field_dir() -> Option<PathBuf> {
    let base = stw_ecology::CommunityField::default_dir();
    let cands = [
        std::env::var_os("STW_ECOLOGY_FIELD").map(PathBuf::from),
        Some(base.join("dive")),
        Some(base),
    ];
    for c in cands.into_iter().flatten() {
        if c.join("S21.pages").exists() {
            return Some(c);
        }
    }
    eprintln!(
        "NOTICE: no ecology field pages found (tools/build_field.py output); real-data checks skipped"
    );
    None
}

/// Level-21 box `[i0, j0, i1, j1)` of a cropped page set (`crop_level21` in its index.json).
pub fn field_crop(dir: &std::path::Path) -> Option<[u32; 4]> {
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("index.json")).ok()?).ok()?;
    let c = v.get("crop_level21")?.as_array()?;
    Some([0, 1, 2, 3].map(|k| c[k].as_u64().unwrap() as u32))
}
