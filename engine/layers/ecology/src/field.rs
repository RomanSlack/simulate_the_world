//! The community field: integer pages plus integer interpolation (CPU reference).
//!
//! State word (pages and GPU): `id0 | id1 << 10 | w0 << 20`. ids 0..1021 are rows of
//! `data/community_ids.csv`, 1022 is water, 1023 no data. The mixture is `w0 / 255` of `id0`
//! and `(255 - w0) / 255` of `id1`; `w0 >= 128`, so `id0` is the dominant community. A pure
//! cell has `id1 == id0` and `w0 == 255` (canonical: the builder never writes `w0 == 255` with
//! two different ids).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use stw_procgen_core::noise::LatticePoint;

use crate::pages::PageSet;
use crate::{AGE_UNSET, COARSEST_LEVEL, LEAF_LEVEL, NO_DATA, NUM_STRATA, SUCCESSION_UNSET, WATER};

/// Word-level id of water.
pub const W_WATER: u32 = 1022;
/// Word-level id of no data.
pub const W_NODATA: u32 = 1023;
/// State word of a cell without data.
pub const NODATA_WORD: u32 = W_NODATA | (W_NODATA << 10);

/// Community state of a cell (README "Outputs"). `succession` and `stand_age_yr` are
/// [`SUCCESSION_UNSET`] and [`AGE_UNSET`] until ecology-0007.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CommunityState {
    /// Dominant community first. Ids are `communities()` indices, [`WATER`] or [`NO_DATA`].
    pub ids: [u16; 2],
    /// Weight of `ids[0]` in units of 1/255 (128..=255 where there is data).
    pub w0_q8: u8,
    pub succession: u8,
    pub stand_age_yr: u16,
}

impl CommunityState {
    pub fn from_word(w: u32) -> CommunityState {
        let (a, b, w0) = unpack_state(w);
        let id = |x: u32| match x {
            W_WATER => WATER,
            W_NODATA => NO_DATA,
            x => x as u16,
        };
        CommunityState {
            ids: [id(a), id(b)],
            w0_q8: w0 as u8,
            succession: SUCCESSION_UNSET,
            stand_age_yr: AGE_UNSET,
        }
    }

    pub fn has_data(&self) -> bool {
        self.ids[0] != NO_DATA
    }
}

pub fn pack_state(id0: u32, id1: u32, w0: u32) -> u32 {
    id0 | (id1 << 10) | (w0 << 20)
}

pub fn unpack_state(w: u32) -> (u32, u32, u32) {
    (w & 1023, (w >> 10) & 1023, (w >> 20) & 255)
}

/// Integer blend of leaf states. `weights` are non-negative with sum <= 2^16. Each corner adds
/// `weight * w0` to its `id0` and `weight * (255 - w0)` to its `id1`; the result is the two
/// largest masses (ties to the lower id), `w0 = (255 m0 + (m0 + m1) / 2) / (m0 + m1)`, floor.
/// All masses stay below 2^24, so every product fits u32 (same arithmetic in ecology.slang).
pub fn interp_state(corners: &[u32; 4], weights: &[u32; 4]) -> u32 {
    let mut ids = [0u32; 8];
    let mut mass = [0u32; 8];
    let mut n = 0usize;
    let mut add = |id: u32, m: u32| {
        if m == 0 {
            return;
        }
        for k in 0..n {
            if ids[k] == id {
                mass[k] += m;
                return;
            }
        }
        ids[n] = id;
        mass[n] = m;
        n += 1;
    };
    for k in 0..4 {
        let (a, b, w0) = unpack_state(corners[k]);
        if weights[k] == 0 || a == W_NODATA {
            continue;
        }
        add(a, weights[k] * w0);
        add(b, weights[k] * (255 - w0));
    }
    if n == 0 {
        return NODATA_WORD;
    }
    let better = |k: usize, best: usize| {
        mass[k] > mass[best] || (mass[k] == mass[best] && ids[k] < ids[best])
    };
    let mut b0 = 0usize;
    for k in 1..n {
        if better(k, b0) {
            b0 = k;
        }
    }
    let mut b1 = usize::MAX;
    for k in 0..n {
        if k != b0 && (b1 == usize::MAX || better(k, b1)) {
            b1 = k;
        }
    }
    if b1 == usize::MAX {
        return pack_state(ids[b0], ids[b0], 255);
    }
    let (m0, m1) = (mass[b0], mass[b1]);
    let w0 = (255 * m0 + (m0 + m1) / 2) / (m0 + m1);
    pack_state(ids[b0], ids[b1], w0)
}

/// Cover of a state from the community cover table: per stratum
/// `(w0 T[id0] + (255 - w0) T[id1] + 127) / 255`; water rows are 0.
pub fn blend_cover(w: u32, table: &[[u16; NUM_STRATA]]) -> Option<[u16; NUM_STRATA]> {
    let (a, b, w0) = unpack_state(w);
    if a == W_NODATA {
        return None;
    }
    let row = |x: u32| -> [u16; NUM_STRATA] {
        if x >= W_WATER {
            [0; NUM_STRATA]
        } else {
            table[x as usize]
        }
    };
    let (ta, tb) = (row(a), row(b));
    let mut out = [0u16; NUM_STRATA];
    for s in 0..NUM_STRATA {
        out[s] = ((w0 * ta[s] as u32 + (255 - w0) * tb[s] as u32 + 127) / 255) as u16;
    }
    Some(out)
}

/// Leaf index and 8-bit fraction of a finest-unit coordinate relative to level-21 cell centres:
/// the point lies between leaf centres `k` and `k + 1` at `f / 256`.
pub fn leaf_coord(c: u32) -> (i64, u32) {
    let k = (c >> 11) as i64;
    let f = c & 2047;
    if f >= 1024 {
        (k, (f - 1024) >> 3)
    } else {
        (k - 1, (f + 1024) >> 3)
    }
}

/// Centre of the level-`level` cell containing finest-unit coordinate `c` (level 32: `c`).
pub fn cell_centre(c: u32, level: u8) -> u32 {
    let s = 32 - level as u32;
    if s == 0 {
        return c;
    }
    ((c >> s) << s) + (1u32 << (s - 1))
}

fn missing(path: &Path) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::NotFound, format!("{} is missing from its set", path.display()))
}

#[derive(Clone, Debug, Default)]
pub struct CommunityField {
    /// State pages by level (12..=21).
    pub state: BTreeMap<u8, PageSet>,
    /// Cover pages by level (12..=20).
    pub cover: BTreeMap<u8, PageSet>,
    /// Cover table by community id.
    pub cover_table: Vec<[u16; NUM_STRATA]>,
}

impl CommunityField {
    /// `$STW_DATA/derived/ecology/field/v2` (full AOI, on the pod; `valley/` and `dive/` crops
    /// locally). v2 (ecology-0009) refills woody communities that LANDFIRE BpS puts outside
    /// their natural envelope under the city; v1 (raw BpS) stays on disk for comparison.
    pub fn default_dir() -> PathBuf {
        let data = std::env::var_os("STW_DATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| "/data/stw".into());
        data.join("derived/ecology/field/v2")
    }

    /// [`Self::load`], and an error unless every state level down to `finest` is there. A reader
    /// that asks for a missing level gets "no data" everywhere: no trees, no shrubs, no word.
    pub fn load_to(dir: &Path, finest: u8) -> std::io::Result<CommunityField> {
        let f = Self::load(dir)?;
        match (COARSEST_LEVEL..=finest).find(|l| !f.state.contains_key(l)) {
            Some(l) => Err(missing(&dir.join(format!("S{l:02}.pages")))),
            None => Ok(f),
        }
    }

    /// Reads `S<LL>.pages` and `C<LL>.pages` from `dir`. A set may start and end at any level,
    /// but a gap between levels or a file that `index.json` names and is not there is an error.
    /// (The sizes in `valley/index.json` are those of the full field: do not check them.)
    pub fn load(dir: &Path) -> std::io::Result<CommunityField> {
        let mut f = CommunityField {
            cover_table: crate::table::cover_table(),
            ..Default::default()
        };
        for l in COARSEST_LEVEL..=LEAF_LEVEL {
            let s = dir.join(format!("S{l:02}.pages"));
            if s.exists() {
                f.state.insert(l, PageSet::read(&s)?);
            }
            let c = dir.join(format!("C{l:02}.pages"));
            if c.exists() {
                f.cover.insert(l, PageSet::read(&c)?);
            }
        }
        if f.state.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("no state pages in {}", dir.display()),
            ));
        }
        for (kind, set) in [("S", &f.state), ("C", &f.cover)] {
            let levels: Vec<u8> = set.keys().copied().collect();
            if let Some(w) = levels.windows(2).find(|w| w[1] != w[0] + 1) {
                return Err(missing(&dir.join(format!("{kind}{:02}.pages", w[0] + 1))));
            }
        }
        if let Ok(text) = std::fs::read(dir.join("index.json")) {
            let index: serde_json::Value = serde_json::from_slice(&text)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{}: {e}", dir.join("index.json").display())))?;
            for file in index["files"].as_array().into_iter().flatten().filter_map(|x| x["file"].as_str()) {
                if !dir.join(file).exists() {
                    return Err(missing(&dir.join(file)));
                }
            }
        }
        Ok(f)
    }

    /// Adds the pages of `other` that this field lacks (two crops of one build).
    pub fn merge(&mut self, other: CommunityField) {
        for (mine, theirs) in [(&mut self.state, other.state), (&mut self.cover, other.cover)] {
            for (level, set) in theirs {
                match mine.entry(level) {
                    std::collections::btree_map::Entry::Vacant(e) => {
                        e.insert(set);
                    }
                    std::collections::btree_map::Entry::Occupied(mut e) => e.get_mut().merge(&set),
                }
            }
        }
    }

    /// Stored state word of cell (face, i, j) at a stored level, or [`NODATA_WORD`].
    pub fn stored_state(&self, level: u8, face: u32, i: u32, j: u32) -> u32 {
        self.state
            .get(&level)
            .and_then(|p| p.cell(face, i, j))
            .map_or(NODATA_WORD, |w| w[0])
    }

    fn leaf(&self, face: u32, k: i64, l: i64) -> u32 {
        let n = 1i64 << LEAF_LEVEL;
        if k < 0 || l < 0 || k >= n || l >= n {
            return NODATA_WORD;
        }
        self.stored_state(LEAF_LEVEL, face, k as u32, l as u32)
    }

    /// State word of the level-`level` cell containing (face, i, j) (finest units).
    pub fn state_word(&self, face: u32, i: u32, j: u32, level: u8) -> u32 {
        if !(COARSEST_LEVEL..=32).contains(&level) {
            return NODATA_WORD;
        }
        if level <= LEAF_LEVEL {
            let s = 32 - level as u32;
            return self.stored_state(level, face, i >> s, j >> s);
        }
        let (kx, fx) = leaf_coord(cell_centre(i, level));
        let (ky, fy) = leaf_coord(cell_centre(j, level));
        let corners = [
            self.leaf(face, kx, ky),
            self.leaf(face, kx + 1, ky),
            self.leaf(face, kx, ky + 1),
            self.leaf(face, kx + 1, ky + 1),
        ];
        let weights = [
            (256 - fx) * (256 - fy),
            fx * (256 - fy),
            (256 - fx) * fy,
            fx * fy,
        ];
        interp_state(&corners, &weights)
    }

    /// Community mixture of the level-`level` cell containing `p` (README `community_at`).
    pub fn community_at(&self, p: LatticePoint, level: u8) -> CommunityState {
        CommunityState::from_word(self.state_word(p.face as u32, p.i, p.j, level))
    }

    /// Expected cover per stratum (Q16) of the level-`level` cell containing (face, i, j), or
    /// `None` without data.
    pub fn cover_words(&self, face: u32, i: u32, j: u32, level: u8) -> Option<[u16; NUM_STRATA]> {
        if !(COARSEST_LEVEL..=32).contains(&level) {
            return None;
        }
        if level >= LEAF_LEVEL {
            return blend_cover(self.state_word(face, i, j, level), &self.cover_table);
        }
        let s = 32 - level as u32;
        if self.stored_state(level, face, i >> s, j >> s) == NODATA_WORD {
            return None;
        }
        let w = self.cover.get(&level)?.cell(face, i >> s, j >> s)?;
        let mut out = [0u16; NUM_STRATA];
        for k in 0..4 {
            out[2 * k] = (w[k] & 0xFFFF) as u16;
            out[2 * k + 1] = (w[k] >> 16) as u16;
        }
        Some(out)
    }

    /// README `stratum_cover`: Q16 fractions of ground area per [`crate::Stratum`].
    pub fn stratum_cover(&self, p: LatticePoint, level: u8) -> Option<[u16; NUM_STRATA]> {
        self.cover_words(p.face as u32, p.i, p.j, level)
    }
}
