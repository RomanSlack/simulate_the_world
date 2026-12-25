//! Height pages: the cube-sphere, cell-aligned pyramid written by
//! `tools/build_pages.py` (local stand-in for the data pipeline's pages, terrain-0005).
//!
//! A page is the 64 x 64 cells of level `P` under one level-`P - 6` node plus a 2-cell
//! border (68 x 68 cell-centre samples, rows along j, columns along i), u16 quantized:
//! `h = offset + scale * q`, ellipsoidal metres. Coarser levels are area-weighted means
//! of finer ones (built offline). Files: `index.json`, `L{P:02}.pages`.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use memmap2::Mmap;
use rustc_hash::FxHashMap;

pub const PAGE_CELLS: u32 = 64;
pub const BORDER: u32 = 2;
pub const SIDE: u32 = PAGE_CELLS + 2 * BORDER;
/// u32 words per page on the GPU (two u16 per word).
pub const PAGE_WORDS: u32 = SIDE * SIDE / 2;
/// The coarsest page level (one page per face).
pub const MIN_PAGE_LEVEL: u8 = 6;

/// Directory entry of one page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PageDir {
    pub face: u8,
    pub pi: u32,
    pub pj: u32,
    pub offset: f32,
    pub scale: f32,
    /// Interior (64 x 64) minimum and maximum, metres.
    pub hmin: f32,
    pub hmax: f32,
}

/// All pages of one level.
pub struct LevelPages {
    pub level: u8,
    pub dir: Vec<PageDir>,
    index: FxHashMap<(u8, u32, u32), u32>,
    /// The level file, memory-mapped (terrain-0021): page samples are read from disk on
    /// first touch and live in the OS file cache, not in this process's heap.
    map: Arc<Mmap>,
    /// Byte offset of the first page's samples in `map`.
    start: usize,
}

/// Identifies a page: level and node (face, pi, pj) at level - 6.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PageKey {
    pub level: u8,
    pub face: u8,
    pub pi: u32,
    pub pj: u32,
}

/// A page's directory entry and samples.
#[derive(Clone, Copy)]
pub struct PageRef<'a> {
    pub key: PageKey,
    pub dir: &'a PageDir,
    pub q: &'a [u16],
}

impl PageRef<'_> {
    /// Sample (x, y) in 0..68, clamped like the shader.
    pub fn q_at(&self, x: i64, y: i64) -> f64 {
        let x = x.clamp(0, SIDE as i64 - 1) as usize;
        let y = y.clamp(0, SIDE as i64 - 1) as usize;
        self.q[y * SIDE as usize + x] as f64
    }
    /// Height (m) of sample (x, y).
    pub fn h_at(&self, x: i64, y: i64) -> f64 {
        self.dir.offset as f64 + self.dir.scale as f64 * self.q_at(x, y)
    }
    /// The page's samples packed two per u32 (GPU layout).
    pub fn words(&self) -> Vec<u32> {
        self.q.chunks(2).map(|c| c[0] as u32 | ((c[1] as u32) << 16)).collect()
    }
}

/// The whole pyramid: directories in memory, samples memory-mapped.
pub struct PageStore {
    pub root: PathBuf,
    pub levels: BTreeMap<u8, LevelPages>,
    /// Generated pages (ADR 0350): they win over `levels`, and add places that have none there.
    pub landforms: BTreeMap<u8, LevelPages>,
    pub index: serde_json::Value,
}

impl PageStore {
    /// `$STW_DATA/derived/terrain/v6` (`tools/wide_build.py`), else `v4`: the 1 m lidar of the Valley View viewshed (29 tiles,
    /// terrain-0018), else `v2` (two lidar tiles, terrain-0004) on machines without v4, with
    /// a notice. Both carry page borders across cube-face edges (`tools/reborder_pages.py`).
    /// `STW_TERRAIN_PAGES` (a directory) overrides it, for A/B renders of page builds such as
    /// `rock1`, v4 with rebuilt cliffs (`tools/wasatch_rock.py`; off until ADR 0092 is accepted).
    pub fn default_dir() -> PathBuf {
        if let Some(d) = std::env::var_os("STW_TERRAIN_PAGES") {
            return PathBuf::from(d);
        }
        let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
        // terrain-0038: v4 with measured heights for the land around the Dive (levels 12 to 16)
        let v6 = data.join("derived/terrain/v6");
        if v6.join("index.json").exists() {
            return v6;
        }
        let v4 = data.join("derived/terrain/v4");
        if v4.join("index.json").exists() {
            return v4;
        }
        eprintln!("stw-terrain: {} missing, using pages v2 (lidar only at Twin Peaks)", v4.display());
        data.join("derived/terrain/v2")
    }

    pub fn open(root: &Path) -> Result<Self, String> {
        // Machines can hold different page sets: say which mountain this is.
        eprintln!("stw-terrain: height pages from {}", root.display());
        let text = std::fs::read_to_string(root.join("index.json")).map_err(|e| format!("{}: {e}", root.display()))?;
        let index: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let mut levels = BTreeMap::new();
        for l in index["levels"].as_array().ok_or("index.json: no levels")? {
            let file = root.join(l["file"].as_str().ok_or("level without file")?);
            let mut lp = read_level(&file)?;
            if let Some(overlay) = l.get("overlay") {
                let patch = read_level(&root.join(overlay.as_str().ok_or("invalid terrain overlay")?))?;
                replace_pages(&file, &mut lp, patch)?;
            }
            levels.insert(lp.level, lp);
        }
        let mut store = PageStore { root: root.to_path_buf(), levels, landforms: BTreeMap::new(), index };
        // STW_LANDFORMS: 1 = the set in $STW_DATA/derived/terrain/landforms, a path = that set, 0 or unset = off.
        match std::env::var("STW_LANDFORMS").as_deref() {
            Err(_) | Ok("" | "0") => {}
            Ok("1") => {
                let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
                store.add_landforms(&data.join("derived/terrain/landforms"))?;
            }
            Ok(dir) => store.add_landforms(Path::new(dir))?,
        }
        Ok(store)
    }

    /// Adds the generated pages in `dir` (written by `terrain-landforms`).
    pub fn add_landforms(&mut self, dir: &Path) -> Result<(), String> {
        for level in 19..=23 {
            let l = read_level(&dir.join(format!("L{level:02}.pages")))?;
            if l.level != level || !self.levels.contains_key(&level) {
                return Err(format!("{}: wrong level", dir.display()));
            }
            self.landforms.insert(level, l);
        }
        eprintln!("stw-terrain: landform pages from {}", dir.display());
        Ok(())
    }

    /// The level file that holds `key`, and the page's number in it.
    fn find(&self, key: PageKey) -> Option<(&LevelPages, usize)> {
        [&self.landforms, &self.levels].into_iter().find_map(|set| {
            let l = set.get(&key.level)?;
            l.index.get(&(key.face, key.pi, key.pj)).map(|&n| (l, n as usize))
        })
    }

    pub fn finest_level(&self) -> u8 {
        *self.levels.keys().next_back().unwrap_or(&MIN_PAGE_LEVEL)
    }

    pub fn get(&self, key: PageKey) -> Option<PageRef<'_>> {
        let (lp, n) = self.find(key)?;
        let len = (SIDE * SIDE) as usize;
        let data: &[u16] = bytemuck::cast_slice(&lp.map[lp.start..]);
        Some(PageRef { key, dir: &lp.dir[n], q: &data[n * len..(n + 1) * len] })
    }

    /// The level file's map and the byte range of `key`'s samples in it (terrain-0021:
    /// the page loader copies or touches them on a worker thread).
    pub fn page_range(&self, key: PageKey) -> Option<(Arc<Mmap>, Range<usize>)> {
        let (lp, n) = self.find(key)?;
        let b = (SIDE * SIDE) as usize * 2;
        let o = lp.start + n * b;
        Some((lp.map.clone(), o..o + b))
    }

    /// The page of level `level` containing finest-unit point (face, I, J).
    pub fn key_at(level: u8, face: u8, i: u64, j: u64) -> PageKey {
        let sh = 32 - level as u32 + 6;
        let m = (1u64 << (level - 6)) - 1;
        PageKey { level, face, pi: ((i >> sh).min(m)) as u32, pj: ((j >> sh).min(m)) as u32 }
    }

    /// Deepest page level `<= max_level` with a page containing (face, I, J).
    pub fn deepest(&self, face: u8, i: u64, j: u64, max_level: u8) -> Option<PageKey> {
        for (&level, _) in self.levels.range(..=max_level).rev() {
            let k = Self::key_at(level, face, i, j);
            if self.get(k).is_some() {
                return Some(k);
            }
        }
        None
    }

    /// Total bytes of sample data (mapped; resident only once touched).
    pub fn bytes(&self) -> usize {
        self.levels.values().map(|l| l.map.len() - l.start).sum()
    }
}

#[cfg(target_endian = "big")]
compile_error!("page files are little-endian u16, mapped in place");

#[allow(unsafe_code)]
fn read_level(path: &Path) -> Result<LevelPages, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    // SAFETY: page files are written once by the offline tools and only read here; the
    // map is read-only. Truncating a file while an engine maps it is not supported (it
    // would fault like any memory-mapped reader).
    let map = unsafe { Mmap::map(&file) }.map_err(|e| format!("{}: {e}", path.display()))?;
    let bytes = &map[..];
    if bytes.len() < 20 || &bytes[..8] != b"STWTPG01" {
        return Err(format!("{}: bad magic", path.display()));
    }
    let u32_at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
    let f32_at = |o: usize| f32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
    let level = u32_at(8) as u8;
    let count = u32_at(12) as usize;
    let side = u32_at(16);
    if side != SIDE {
        return Err(format!("{}: side {side}, expected {SIDE}", path.display()));
    }
    let mut dir = Vec::with_capacity(count);
    let mut index = FxHashMap::default();
    for n in 0..count {
        let o = 20 + n * 28;
        let d = PageDir {
            face: u32_at(o) as u8,
            pi: u32_at(o + 4),
            pj: u32_at(o + 8),
            offset: f32_at(o + 12),
            scale: f32_at(o + 16),
            hmin: f32_at(o + 20),
            hmax: f32_at(o + 24),
        };
        index.insert((d.face, d.pi, d.pj), n as u32);
        dir.push(d);
    }
    let start = 20 + count * 28;
    let len = count * (SIDE * SIDE) as usize;
    if bytes.len() != start + len * 2 {
        return Err(format!("{}: size {} != {}", path.display(), bytes.len(), start + len * 2));
    }
    // samples are u16 in place: the map is page-aligned and `start` (20 + 28 n) is even
    Ok(LevelPages { level, dir, index, map: Arc::new(map), start })
}

/// Apply complete replacement pages once, before publishing the store. The CPU,
/// GPU uploader and asynchronous page loader then read the same immutable bytes.
#[allow(unsafe_code)]
fn replace_pages(path: &Path, base: &mut LevelPages, patch: LevelPages) -> Result<(), String> {
    if patch.level != base.level || patch.index.len() != patch.dir.len() {
        return Err("wrong terrain overlay level or duplicate page".into());
    }
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    // SAFETY: same immutable source as read_level. Writes are private to this mapping.
    let mut map = unsafe { memmap2::MmapOptions::new().map_copy(&file) }.map_err(|e| e.to_string())?;
    let size = (SIDE * SIDE * 2) as usize;
    for (i, &d) in patch.dir.iter().enumerate() {
        let key = (d.face, d.pi, d.pj);
        let n = *base.index.get(&key).ok_or_else(|| format!("no base page for {key:?}"))? as usize;
        base.dir[n] = d;
        let dst = base.start + n * size;
        let src = patch.start + i * size;
        map[dst..dst + size].copy_from_slice(&patch.map[src..src + size]);
    }
    base.map = Arc::new(map.make_read_only().map_err(|e| e.to_string())?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_changes_both_read_paths_without_writing_the_source() {
        let root = std::env::temp_dir().join(format!("stw-olympus-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let write = |name: &str, level: u32, pages: &[u32], value: u16| {
            let mut data = b"STWTPG01".to_vec();
            for word in [level, pages.len() as u32, SIDE] {
                data.extend(word.to_le_bytes());
            }
            for &i in pages {
                for word in [4, i, 0, (value as f32).to_bits(), 1.0f32.to_bits(), 0, 0] {
                    data.extend(word.to_le_bytes());
                }
            }
            data.extend(value.to_le_bytes().repeat(pages.len() * (SIDE * SIDE) as usize));
            std::fs::write(root.join(name), data).unwrap();
        };
        write("base", 23, &[1, 2], 10);
        write("rock", 23, &[2], 30);
        std::fs::write(root.join("index.json"), r#"{"levels":[{"file":"base","overlay":"rock"}]}"#).unwrap();
        let store = PageStore::open(&root).unwrap();
        for (pi, value) in [(1, 10u16), (2, 30)] {
            let key = PageKey { level: 23, face: 4, pi, pj: 0 };
            assert_eq!(store.get(key).unwrap().h_at(0, 0), 2.0 * f64::from(value));
            let (map, range) = store.page_range(key).unwrap();
            assert_eq!(&map[range][..2], &value.to_le_bytes());
        }
        drop(store);
        let base = read_level(&root.join("base")).unwrap();
        assert_eq!(base.dir[1].offset, 10.0);
        assert_eq!(&base.map[base.start..], 10u16.to_le_bytes().repeat(2 * (SIDE * SIDE) as usize));
        for (level, pages) in [(22, &[2][..]), (23, &[3]), (23, &[1, 1])] {
            write("rock", level, pages, 30);
            assert!(PageStore::open(&root).is_err());
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    /// terrain-0021: mapped samples equal the file's little-endian u16 read the old way
    /// (first, middle and last page of every level).
    #[test]
    fn mapped_samples_match_file() {
        let Ok(store) = PageStore::open(&PageStore::default_dir()) else {
            eprintln!("no pages, skipped");
            return;
        };
        let len = (SIDE * SIDE) as usize;
        for (l, lp) in &store.levels {
            use std::os::unix::fs::FileExt;
            let f = std::fs::File::open(store.root.join(format!("L{l:02}.pages"))).unwrap();
            let start = 20 + lp.dir.len() * 28;
            for n in [0, lp.dir.len() / 2, lp.dir.len() - 1] {
                let d = lp.dir[n];
                let page = store.get(PageKey { level: *l, face: d.face, pi: d.pi, pj: d.pj }).unwrap();
                let mut bytes = vec![0u8; len * 2];
                f.read_exact_at(&mut bytes, (start + n * len * 2) as u64).unwrap();
                let want: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                assert_eq!(page.q, &want[..], "level {l} page {n}");
            }
        }
    }
}
