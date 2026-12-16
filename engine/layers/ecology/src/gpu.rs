//! GPU buffer layout of the community field (bindings of `shaders/ecology.slang`).
//!
//! Per (kind, level) a dense residency table over the bounding rectangle of its pages, like a
//! virtual-texture page table: `tables[(kind * 33 + level) * 6 ..][..6]` =
//! (face, pi0, pj0, npi, npj, slot_base), `npi == 0` when the level has no pages; then
//! `slots[slot_base + (pj - pj0) * npi + (pi - pi0)]` is the page's slot in `state` (4,096
//! words per page) or `cover` (16,384 words per page), or `u32::MAX` when not resident.
//! kind 0 = state, 1 = cover. `cover_table` holds 4 words per community (stratum 2k in the
//! low half of word k). A streaming engine fills slots from its page cache; this builder makes
//! every page of a `CommunityField` resident (tests, small regions).

use crate::field::CommunityField;
use crate::pages::PageSet;
use crate::{NUM_STRATA, PAGE};

pub const TABLE_WORDS: usize = 6;
pub const NOT_RESIDENT: u32 = u32::MAX;

#[derive(Clone, Debug, Default)]
pub struct GpuField {
    pub tables: Vec<u32>,
    pub slots: Vec<u32>,
    pub state: Vec<u32>,
    pub cover: Vec<u32>,
    pub cover_table: Vec<u32>,
}

fn add_level(set: &PageSet, entry: &mut [u32], slots: &mut Vec<u32>, data: &mut Vec<u32>) {
    let face = set.keys[0].0;
    assert!(
        set.keys.iter().all(|k| k.0 == face),
        "one face per level in this layout"
    );
    let pi0 = set.keys.iter().map(|k| k.1).min().unwrap();
    let pi1 = set.keys.iter().map(|k| k.1).max().unwrap();
    let pj0 = set.keys.iter().map(|k| k.2).min().unwrap();
    let pj1 = set.keys.iter().map(|k| k.2).max().unwrap();
    let (npi, npj) = (pi1 - pi0 + 1, pj1 - pj0 + 1);
    entry.copy_from_slice(&[face, pi0, pj0, npi, npj, slots.len() as u32]);
    let base = slots.len();
    slots.resize(base + (npi * npj) as usize, NOT_RESIDENT);
    let first_slot = (data.len() / set.page_words()) as u32;
    for (k, &(_, pi, pj)) in set.keys.iter().enumerate() {
        slots[base + ((pj - pj0) * npi + (pi - pi0)) as usize] = first_slot + k as u32;
    }
    data.extend_from_slice(&set.data);
}

impl GpuField {
    pub fn build(f: &CommunityField) -> GpuField {
        let mut g = GpuField {
            tables: vec![0; 2 * 33 * TABLE_WORDS],
            ..Default::default()
        };
        for (&l, set) in &f.state {
            if !set.keys.is_empty() {
                let o = l as usize * TABLE_WORDS;
                add_level(
                    set,
                    &mut g.tables[o..o + TABLE_WORDS],
                    &mut g.slots,
                    &mut g.state,
                );
            }
        }
        for (&l, set) in &f.cover {
            if !set.keys.is_empty() {
                let o = (33 + l as usize) * TABLE_WORDS;
                add_level(
                    set,
                    &mut g.tables[o..o + TABLE_WORDS],
                    &mut g.slots,
                    &mut g.cover,
                );
            }
        }
        for row in &f.cover_table {
            for k in 0..NUM_STRATA / 2 {
                g.cover_table
                    .push(row[2 * k] as u32 | (row[2 * k + 1] as u32) << 16);
            }
        }
        debug_assert_eq!(PAGE, 64);
        g
    }
}
