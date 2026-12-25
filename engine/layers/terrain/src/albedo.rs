//! Land surface albedo pages (terrain-0011): diffuse albedo at the render channels
//! (linear Rec.709 primaries at 630 / 550 / 445 nm, ADR 0016) plus land coverage, on the
//! same cube-sphere page grid as the height pages, written by `tools/build_albedo.py`.
//!
//! A page is the 64 x 64 cells of level `P` under one level `P - 6` node plus a 2-cell
//! border (68 x 68 cell-centre samples, rows along j), u16 x 4 per sample: r, g, b, alpha
//! (value x 65535). rgb is not premultiplied; alpha is the share of the cell with a land
//! value (0 over the ocean). Every coarser cell is the area-weighted mean of its four
//! children (premultiplied), so the levels agree with each other (AGENTS.md rule 4).
//!
//! The pages are small (a few thousand), so they all live on the GPU at once: page `k` in
//! level order then directory order is tile `k` of one `Rgba8UnormSrgb` atlas
//! ([`AlbedoStore::atlas_cols`] tiles per row). Clusters sample it per pixel
//! (`terrain.draw_forward`), blending two pyramid levels with the CDLOD morph factor.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use glam::DVec3;
use memmap2::Mmap;
use rustc_hash::FxHashMap;
use stw_planet_shape::cube::normal_to_key;
use stw_planet_shape::normal_from_geodetic;

use crate::pages::{PageKey, PageStore, SIDE, check_set, warn_once};

/// u16 words per page (68 x 68 samples x rgba).
const PAGE_U16: usize = (SIDE * SIDE * 4) as usize;
const MAGIC: &[u8; 8] = b"STWAPG01";
/// Directory entry (face, pi, pj) and samples of one page in a level file.
const PAGE_BYTES: u64 = 12 + 2 * PAGE_U16 as u64;
/// Diffuse albedo of water (ADR 0016: Payne 1972), for the share of a region without land.
pub const WATER_ALBEDO: f32 = 0.06;

/// All pages of one level.
pub struct AlbedoLevel {
    pub level: u8,
    pub keys: Vec<(u8, u32, u32)>,
    index: FxHashMap<(u8, u32, u32), u32>,
    data: LevelData,
    /// Atlas tile of this level's first page.
    first: u32,
}

/// The samples of a level file, mapped instead of read whole (as the height pages,
/// terrain-0021): a set is up to 451 MB, and a fall day opens June as well for the trees.
struct LevelData {
    map: Mmap,
    /// Byte offset of the first sample.
    start: usize,
}

impl LevelData {
    fn page(&self, n: usize) -> &[u16] {
        let o = self.start + n * PAGE_U16 * 2;
        // the map is page-aligned and `start` (20 + 12 n) is even; the files are little-endian
        bytemuck::cast_slice(&self.map[o..o + PAGE_U16 * 2])
    }
}

/// The whole albedo pyramid.
pub struct AlbedoStore {
    pub root: PathBuf,
    pub levels: BTreeMap<u8, AlbedoLevel>,
    pub pages: u32,
    pub index: serde_json::Value,
}

/// Seasonal albedo sets (terrain-0016, ADR 0020 decision 3): directory under
/// `$STW_DATA/derived/terrain/albedo/` and the day of year at the centre of its windows.
/// v1 is the fall composite (windows centred on day 266 and 282), v2-june the early summer one
/// (169 and 177); v3-june (terrain-0017) is v2-june with June HLS 30 m reflectance in the AOI
/// and is preferred when present; v4-june (terrain-0022) is v3-june with the topographic
/// illumination of the overpass removed, preferred over both (ties go to the earlier entry);
/// v5-june (terrain-0033) is v4-june with the lidar cover un-mix, preferred over v4-june, and
/// v5-july (terrain-0035) the same recipe on 4 to 20 Jul (MODIS windows 190 and 196), so world
/// days 183 to 233 take July. The v6 sets (terrain-0038, `tools/wide_build.py`) are v1, v5-july
/// and v5-june with measured 3 km to 130 m colour for the land outside the Wasatch, preferred
/// over them. The first entry present is the default when no date is given.
pub const SEASONS: [(&str, u32); 9] = [
    ("v6-fall", 274),
    ("v1", 274),
    ("v6-july", 193),
    ("v5-july", 193),
    ("v6-june", 173),
    ("v5-june", 173),
    ("v4-june", 173),
    ("v3-june", 173),
    ("v2-june", 173),
];

/// World days drawn from the 30 m July set with the plants' autumn on it (`season.surface`,
/// proposed ADR 0130) instead of the 500 m fall composite, which stays for the levels past the
/// season pass's reach ([`AlbedoStore::open_autumn`]).
pub const AUTUMN: std::ops::RangeInclusive<u32> = 234..=335;
/// The July set of autumn: the widest one present (v6-july: measured land outside the Wasatch).
const AUTUMN_SETS: [(&str, &str); 2] = [("v6-july", "v6-july with autumn"), ("v5-july", "v5-july with autumn")];
/// Coarsest level read from the July set in autumn (2.4 km cells).
const AUTUMN_MIN_LEVEL: u8 = 12;

/// Days between two days of the year, around the year end (365-day year).
fn day_distance(a: u32, b: u32) -> u32 {
    let d = a.abs_diff(b) % 365;
    d.min(365 - d)
}

impl AlbedoStore {
    /// The set for the fall ([`Self::dir_for_day`] without the override), else v1's path.
    pub fn default_dir() -> PathBuf {
        Self::pick(SEASONS[0].1).map_or_else(|| Self::data_root().join("v1"), |(p, _, _)| p)
    }

    fn data_root() -> PathBuf {
        let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
        data.join("derived/terrain/albedo")
    }

    /// What is wrong with each set of [`SEASONS`] (`None`: whole), looked up once per process.
    fn problems() -> &'static [Option<String>] {
        static P: std::sync::OnceLock<Vec<Option<String>>> = std::sync::OnceLock::new();
        P.get_or_init(|| SEASONS.iter().map(|(name, _)| check_set(&Self::data_root().join(name), MAGIC, PAGE_BYTES).err()).collect())
    }

    /// The whole set nearest `doy`; warns when the build would rather have had another.
    fn pick(doy: u32) -> Option<(PathBuf, &'static str, u32)> {
        let near = |i: &usize| day_distance(doy, SEASONS[*i].1);
        let problems = Self::problems();
        let best = (0..SEASONS.len()).min_by_key(near)?;
        let got = (0..SEASONS.len()).filter(|&i| problems[i].is_none()).min_by_key(near);
        if let Some(p) = &problems[best] {
            let instead = got.map_or("no whole set, land is neutral grey".into(), |i| format!("the older {}", Self::data_root().join(SEASONS[i].0).display()));
            warn_once(format!("land albedo {p}; using {instead}"));
        }
        got.map(|i| (Self::data_root().join(SEASONS[i].0), SEASONS[i].0, near(&i)))
    }

    /// The set for world day of year `doy` (1..=366): the one whose window centre is nearest
    /// among the whole sets on disk (ties go to the earlier entry). Returns (directory, name,
    /// days from the window centre); `None` if no set exists.
    /// `STW_ALBEDO_DIR` (an albedo set directory, e.g. terrain-0033's v5-june) overrides the
    /// choice for A/B runs.
    pub fn dir_for_day(doy: u32) -> Option<(PathBuf, &'static str, u32)> {
        if let Some(p) = std::env::var_os("STW_ALBEDO_DIR").map(PathBuf::from) {
            match check_set(&p, MAGIC, PAGE_BYTES) {
                Ok(()) => return Some((p, "STW_ALBEDO_DIR", 0)),
                Err(e) => warn_once(format!("STW_ALBEDO_DIR ignored: {e}")),
            }
        }
        if AUTUMN.contains(&doy) {
            let whole = |set: &str| check_set(&Self::data_root().join(set), MAGIC, PAGE_BYTES).is_ok();
            if let Some((set, name)) = AUTUMN_SETS.iter().find(|(set, _)| whole(set)) {
                return Some((Self::data_root().join(set), name, 0));
            }
        }
        Self::pick(doy)
    }

    pub fn open(root: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(root.join("index.json")).map_err(|e| format!("{}: {e}", root.display()))?;
        let index: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let mut levels = BTreeMap::new();
        let mut first = 0u32;
        let mut files: Vec<(u8, String)> = Vec::new();
        for l in index["levels"].as_array().ok_or("albedo index.json: no levels")? {
            let level = l["level"].as_u64().ok_or("level")? as u8;
            files.push((level, l["file"].as_str().ok_or("file")?.to_string()));
        }
        files.sort();
        for (_, f) in files {
            let mut lv = read_level(&root.join(f))?;
            lv.first = first;
            first += lv.keys.len() as u32;
            levels.insert(lv.level, lv);
        }
        Ok(AlbedoStore { root: root.to_path_buf(), levels, pages: first, index })
    }

    /// The July set with the fall composite ([`Self::default_dir`]) in its coarse levels, for the days of [`AUTUMN`].
    /// Both sets hold the same pages; a level whose pages differ keeps July.
    pub fn open_autumn(root: &Path) -> Result<Self, String> {
        let mut s = Self::open(root)?;
        if let Ok(fall) = Self::open(&Self::default_dir()) {
            for (level, lv) in fall.levels.into_iter().filter(|(l, _)| *l < AUTUMN_MIN_LEVEL) {
                if let Some(own) = s.levels.get_mut(&level).filter(|own| own.keys == lv.keys) {
                    own.data = lv.data;
                }
            }
        }
        Ok(s)
    }

    /// Atlas tiles per row (square atlas).
    pub fn atlas_cols(&self) -> u32 {
        (self.pages.max(1) as f64).sqrt().ceil() as u32
    }

    /// Atlas tile of page `key`, if it exists.
    pub fn tile(&self, key: PageKey) -> Option<u32> {
        let lv = self.levels.get(&key.level)?;
        lv.index.get(&(key.face, key.pi, key.pj)).map(|&n| lv.first + n)
    }

    /// The page of the deepest level `<= max_level` holding finest-unit point (face, I, J).
    pub fn deepest(&self, face: u8, i: u64, j: u64, max_level: u8) -> Option<PageKey> {
        let i = i.min((1 << 32) - 1);
        let j = j.min((1 << 32) - 1);
        for &level in self.levels.range(..=max_level).rev().map(|(l, _)| l) {
            let k = PageStore::key_at(level, face, i, j);
            if self.tile(k).is_some() {
                return Some(k);
            }
        }
        None
    }

    /// Samples of page `key`: 68 x 68 x [r, g, b, alpha], u16.
    pub fn samples(&self, key: PageKey) -> Option<&[u16]> {
        let lv = self.levels.get(&key.level)?;
        let &n = lv.index.get(&(key.face, key.pi, key.pj))?;
        Some(lv.data.page(n as usize))
    }

    /// Every page in atlas order: (tile, key).
    pub fn tiles(&self) -> impl Iterator<Item = (u32, PageKey)> + '_ {
        self.levels.values().flat_map(|lv| {
            lv.keys.iter().enumerate().map(move |(n, &(face, pi, pj))| (lv.first + n as u32, PageKey { level: lv.level, face, pi, pj }))
        })
    }

    /// Page `key` as `Rgba8UnormSrgb` bytes (rgb sRGB-encoded, alpha linear), rows along j.
    pub fn rgba8_srgb(&self, key: PageKey) -> Option<Vec<u8>> {
        let s = self.samples(key)?;
        let t = byte_tables();
        Some(s.chunks_exact(4).flat_map(|p| [t[p[0] as usize][0], t[p[1] as usize][0], t[p[2] as usize][0], t[p[3] as usize][1]]).collect())
    }

    /// Bilinear albedo (linear rgb, alpha) at geodetic normal `n` from the deepest page level
    /// `<= level` holding it, premultiplied weights (no darkening at coasts).
    pub fn at_normal(&self, n: DVec3, level: u8) -> Option<([f32; 3], f32)> {
        let (k, frac) = normal_to_key(n, 32);
        let (i, j) = (k.i as u64, k.j as u64);
        let pk = self.deepest(k.face, i, j, level)?;
        let s = self.samples(pk)?;
        let cells = 32 - pk.level as u32;
        // position in level-P cells from the page's sample origin (border included)
        let x = ((i as f64 + frac.x) / (1u64 << cells) as f64) - (pk.pi as f64 * 64.0 - 2.0) - 0.5;
        let y = ((j as f64 + frac.y) / (1u64 << cells) as f64) - (pk.pj as f64 * 64.0 - 2.0) - 0.5;
        let (x0, y0) = (x.floor().clamp(0.0, SIDE as f64 - 2.0), y.floor().clamp(0.0, SIDE as f64 - 2.0));
        let (tx, ty) = ((x - x0).clamp(0.0, 1.0), (y - y0).clamp(0.0, 1.0));
        let mut acc = [0.0f64; 4];
        for (dx, dy, w) in [(0, 0, (1.0 - tx) * (1.0 - ty)), (1, 0, tx * (1.0 - ty)), (0, 1, (1.0 - tx) * ty), (1, 1, tx * ty)] {
            let o = ((y0 as usize + dy) * SIDE as usize + x0 as usize + dx) * 4;
            let a = s[o + 3] as f64 / 65535.0;
            for c in 0..3 {
                acc[c] += w * a * s[o + c] as f64 / 65535.0;
            }
            acc[3] += w * a;
        }
        let a = acc[3];
        let rgb = if a > 1e-9 { [(acc[0] / a) as f32, (acc[1] / a) as f32, (acc[2] / a) as f32] } else { [0.0; 3] };
        Some((rgb, a as f32))
    }

    /// Mean diffuse albedo of the region within `radius_m` of the geodetic point (lat, lon)
    /// (radians), for the atmosphere's `SkyFrameInput::ground_albedo` (ADR 0016 decision 5):
    /// land from these pages, water ([`WATER_ALBEDO`]) where the pages have no land.
    /// Returns (rgb, land share). 15 x 15 samples on a disc, cosine-free equal weights,
    /// from the level whose cells are about radius / 8.
    pub fn regional_mean(&self, lat: f64, lon: f64, radius_m: f64) -> ([f32; 3], f32) {
        let cell_l0 = 6_371_000.0 * std::f64::consts::FRAC_PI_2; // level 0 cell edge, m
        let level = ((cell_l0 / (radius_m / 8.0)).log2().floor() as i64).clamp(6, 18) as u8;
        let c = normal_from_geodetic(lat, lon);
        let east = DVec3::new(-lon.sin(), lon.cos(), 0.0);
        let north = c.cross(east);
        let ang = radius_m / 6_371_000.0;
        let (mut land, mut rgb, mut n) = (0.0f64, [0.0f64; 3], 0.0f64);
        const K: i32 = 7;
        for b in -K..=K {
            for a in -K..=K {
                let (u, v) = (a as f64 / K as f64, b as f64 / K as f64);
                if u * u + v * v > 1.0 {
                    continue;
                }
                let d = (east * u + north * v) * ang;
                let p = (c * d.length().cos() + d.normalize_or_zero() * d.length().sin()).normalize();
                n += 1.0;
                if let Some((col, al)) = self.at_normal(p, level) {
                    land += al as f64;
                    for k in 0..3 {
                        rgb[k] += al as f64 * col[k] as f64;
                    }
                }
            }
        }
        let share = if n > 0.0 { land / n } else { 0.0 };
        let mean = std::array::from_fn(|k| ((rgb[k] + (n - land) * WATER_ALBEDO as f64) / n.max(1.0)) as f32);
        (mean, share as f32)
    }
}

/// sRGB transfer function (linear 0..1 to encoded 0..1).
pub fn srgb_encode(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }
}

/// (sRGB-encoded, linear) byte of every u16 sample. A set holds 170 million colour samples, and
/// the power function per sample took seconds at every start and season reload.
fn byte_tables() -> &'static [[u8; 2]] {
    static T: OnceLock<Vec<[u8; 2]>> = OnceLock::new();
    T.get_or_init(|| {
        (0..=u16::MAX)
            .map(|v| {
                let x = v as f32 / 65535.0;
                [(srgb_encode(x) * 255.0).round() as u8, (x * 255.0).round() as u8]
            })
            .collect()
    })
}

#[allow(unsafe_code)]
fn read_level(path: &Path) -> Result<AlbedoLevel, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    // SAFETY: a private read-only map of a page file the albedo builder never edits in place.
    let bytes = unsafe { Mmap::map(&file) }.map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() < 20 || &bytes[..8] != MAGIC {
        return Err(format!("{}: bad magic", path.display()));
    }
    let u32_at = |o: usize| u32::from_le_bytes(bytes[o..o + 4].try_into().unwrap());
    let level = u32_at(8) as u8;
    let count = u32_at(12) as usize;
    if u32_at(16) != SIDE {
        return Err(format!("{}: side {}, expected {SIDE}", path.display(), u32_at(16)));
    }
    let mut keys = Vec::with_capacity(count);
    let mut index = FxHashMap::default();
    for n in 0..count {
        let o = 20 + n * 12;
        let k = (u32_at(o) as u8, u32_at(o + 4), u32_at(o + 8));
        index.insert(k, n as u32);
        keys.push(k);
    }
    let start = 20 + count * 12;
    if bytes.len() != start + count * PAGE_U16 * 2 {
        return Err(format!("{}: size {} != {}", path.display(), bytes.len(), start + count * PAGE_U16 * 2));
    }
    Ok(AlbedoLevel { level, keys, index, data: LevelData { map: bytes, start }, first: 0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn season_distance_wraps() {
        assert_eq!(day_distance(177, 173), 4);
        assert_eq!(day_distance(341, 274), 67);
        assert_eq!(day_distance(5, 360), 10);
        // Valley View (2012-06-25, day 177) is June; vv001 (2015-07-05, day 186) and vv009
        // (2016-07-06, day 188) are July; the Dive (1 Oct, day 274) and the snow scene (7 Dec,
        // day 341) are fall.
        let near = |d| SEASONS.iter().min_by_key(|(_, c)| day_distance(d, *c)).unwrap().0;
        assert_eq!((near(177), near(186), near(188), near(274), near(341)), ("v6-june", "v6-july", "v6-july", "v6-fall", "v6-fall"));
        assert_eq!((near(182), near(183)), ("v6-june", "v6-july")); // 183 is a tie: the earlier entry (July) wins
        assert_eq!((near(233), near(234)), ("v6-july", "v6-fall"));
    }

    /// The table gives the bytes of the formula, and the mapped samples are the file's.
    #[test]
    fn atlas_bytes_equal_the_formula() {
        for (v, t) in byte_tables().iter().enumerate() {
            let x = v as u16 as f32 / 65535.0;
            assert_eq!(*t, [(srgb_encode(x) * 255.0).round() as u8, (x * 255.0).round() as u8]);
        }
        let Some(s) = store() else {
            eprintln!("no albedo pages: skipped");
            return;
        };
        for lv in s.levels.values() {
            let bytes = std::fs::read(s.root.join(format!("A{:02}.pages", lv.level))).unwrap();
            let start = 20 + lv.keys.len() * 12;
            for (n, &(face, pi, pj)) in lv.keys.iter().enumerate() {
                let page = &bytes[start + n * PAGE_U16 * 2..][..PAGE_U16 * 2];
                let got = s.samples(PageKey { level: lv.level, face, pi, pj }).unwrap();
                assert!(page.chunks_exact(2).zip(got).all(|(b, &v)| u16::from_le_bytes([b[0], b[1]]) == v), "level {} page {n}", lv.level);
            }
        }
    }

    fn store() -> Option<AlbedoStore> {
        AlbedoStore::open(&AlbedoStore::default_dir()).ok()
    }

    /// Pyramid rule on the pages as read: every parent cell equals the area mean of its
    /// four children within 1% (premultiplied, cells with land and albedo above 0.01).
    #[test]
    fn parent_is_mean_of_children() {
        let Some(s) = store() else {
            eprintln!("no albedo pages: skipped");
            return;
        };
        let mut worst = 0.0f64;
        let mut checked = 0u64;
        for (&level, lv) in &s.levels {
            let Some(fine) = s.levels.get(&(level + 1)) else { continue };
            for &(face, pi, pj) in lv.keys.iter().step_by(7) {
                let p = s.samples(PageKey { level, face, pi, pj }).unwrap();
                for (qi, qj) in [(0u32, 0u32), (1, 0), (0, 1), (1, 1)] {
                    let ck = PageKey { level: level + 1, face, pi: 2 * pi + qi, pj: 2 * pj + qj };
                    if !fine.index.contains_key(&(face, ck.pi, ck.pj)) {
                        continue;
                    }
                    let c = s.samples(ck).unwrap();
                    for y in (0..32).step_by(5) {
                        for x in (0..32).step_by(5) {
                            let po = ((y + qj * 32 + 2) * SIDE + x + qi * 32 + 2) as usize * 4;
                            let pa = p[po + 3] as f64 / 65535.0;
                            if pa < 0.5 {
                                continue;
                            }
                            // children: equal weights are within 1e-3 of the area weights at these levels
                            let mut m = [0.0f64; 4];
                            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                                let co = ((2 * y + dy + 2) * SIDE + 2 * x + dx + 2) as usize * 4;
                                let a = c[co + 3] as f64 / 65535.0;
                                for k in 0..3 {
                                    m[k] += 0.25 * a * c[co + k] as f64 / 65535.0;
                                }
                                m[3] += 0.25 * a;
                            }
                            for k in 0..3 {
                                let pv = pa * p[po + k] as f64 / 65535.0;
                                if pv > 0.01 {
                                    worst = worst.max((pv - m[k]).abs() / pv);
                                    checked += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(checked > 1000, "checked {checked}");
        assert!(worst < 0.01, "worst relative parent - mean(children) {worst}");
    }

    /// The Wasatch above the valley is darker than the valley floor and the salt flats
    /// west of the lake are bright (measured MODIS, not a tuned look).
    #[test]
    fn places_have_plausible_albedo() {
        let Some(s) = store() else {
            eprintln!("no albedo pages: skipped");
            return;
        };
        let at = |lat: f64, lon: f64, level: u8| s.at_normal(normal_from_geodetic(lat.to_radians(), lon.to_radians()), level).unwrap();
        let (forest, fa) = at(40.62, -111.70, 18); // Big Cottonwood Canyon, conifer
        assert!(fa > 0.99);
        let (salt, sa) = at(40.76, -113.85, 11); // Bonneville Salt Flats
        assert!(sa > 0.9);
        assert!(salt[1] > 2.0 * forest[1], "salt {salt:?} forest {forest:?}");
        let (_, ocean) = at(0.0, -140.0, 10);
        assert!(ocean < 0.01, "Pacific has no land albedo: alpha {ocean}");
        let (mean, land) = s.regional_mean(0.0f64.to_radians(), -140.0f64.to_radians(), 50_000.0);
        assert!(land < 0.01 && (mean[1] - WATER_ALBEDO).abs() < 1e-3, "open ocean region {mean:?} {land}");
    }
}
