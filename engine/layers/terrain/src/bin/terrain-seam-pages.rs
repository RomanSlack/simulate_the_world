//! Page set whose lidar pages join the ground beside them (fault measured by `tests/lidar_border.rs`).
//!
//! `terrain-seam-pages BASE_DIR OUT_DIR`, then `STW_TERRAIN_PAGES=OUT_DIR` shows it.
//!
//! `tools/reborder_pages.py` lets a page run into the bare coarser surface at the edge of its coverage.
//! But the coarser ground beside it is drawn with noise octaves down to the vertex level, so the two part
//! by 1 m and more. Here the two rows of cells at such an edge, and the border beyond it, take the surface
//! that is drawn beside them; what that adds fades out over 70 m into the page.
//!
//! OUT_DIR gets new overlay files for levels 20 to 23, an index.json, and links to all files of BASE_DIR,
//! which stays as it is and has to stay where it is.

use std::io::Write;
use std::path::PathBuf;

use glam::DVec2;
use rayon::prelude::*;
use stw_procgen_core::LayerSeed;
use stw_terrain::height::{GENERATOR_VERSION, LAYER_ID, WORLD_SEED, page_finest_m};
use stw_terrain::pages::{BORDER, PAGE_CELLS, PageDir, PageKey, SIDE};
use stw_terrain::{PageStore, Terrain};

const FIRST: u8 = 20;
const LAST: u8 = 23;
const AROUND: [(i64, i64); 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

struct Level<'a> {
    t: &'a Terrain,
    level: u8,
    face: u8,
}

impl Level<'_> {
    fn key(&self, pi: i64, pj: i64) -> PageKey {
        PageKey { level: self.level, face: self.face, pi: pi as u32, pj: pj as u32 }
    }
    fn exists(&self, pi: i64, pj: i64) -> bool {
        let n = 1i64 << (self.level - 6);
        // no lidar page touches the edge of a cube face; beyond one nothing is missing
        !(0..n).contains(&pi) || !(0..n).contains(&pj) || self.t.store.get(self.key(pi, pj)).is_some()
    }
    fn missing(&self, pi: i64, pj: i64) -> Vec<(i64, i64)> {
        AROUND.into_iter().filter(|(a, b)| !self.exists(pi + a, pj + b)).collect()
    }
    /// Middle of a cell in level-32 units.
    fn at(&self, i: i64, j: i64) -> (u64, u64) {
        let sh = 32 - u32::from(self.level);
        (((i as u64) << sh) + (1 << (sh - 1)), ((j as u64) << sh) + (1 << (sh - 1)))
    }
    fn coarser(&self, i: i64, j: i64) -> u8 {
        let (a, b) = self.at(i, j);
        self.t.store.deepest(self.face, a, b, self.level).expect("global pages").level
    }
    /// The surface drawn from pages no finer than `from`: bare, and with its octaves down to this level.
    fn drawn(&self, from: u8, i: i64, j: i64) -> (f64, f64) {
        let (a, b) = self.at(i, j);
        let key = self.t.store.deepest(self.face, a, b, from).expect("global pages");
        let page = self.t.store.get(key).expect("page");
        let m = page_finest_m(key);
        let h = |v: u8| self.t.eval(&page, m, self.face, a, b, DVec2::ZERO, v, 0.0).h_rel;
        (h(key.level), h(self.level))
    }
    fn stored(&self, i: i64, j: i64) -> f64 {
        let n = i64::from(PAGE_CELLS);
        let page = self.t.store.get(self.key(i.div_euclid(n), j.div_euclid(n))).expect("page");
        page.h_at(i.rem_euclid(n) + i64::from(BORDER), j.rem_euclid(n) + i64::from(BORDER))
    }
    /// New height of a cell. A function of the cell alone, so pages agree on it in their borders.
    fn height(&self, i: i64, j: i64) -> f64 {
        let n = i64::from(PAGE_CELLS);
        let (pi, pj) = (i.div_euclid(n), j.div_euclid(n));
        if !self.exists(pi, pj) {
            return self.drawn(self.coarser(i, j), i, j).1;
        }
        let old = self.stored(i, j);
        let (x, y) = (i - pi * n, j - pj * n);
        let reach = n >> (LAST - self.level);
        let (mut most, mut sum, mut add) = (0.0f64, 0.0, 0.0);
        for (di, dj) in self.missing(pi, pj) {
            // cells between this one and the missing page, and the place nearest to that page in row `r`
            let from = |d: i64, v: i64| match d { -1 => v, 1 => n - 1 - v, _ => 0 };
            let row = |d: i64, v: i64, r: i64| match d { -1 => r, 1 => n - 1 - r, _ => v };
            let c = from(di, x).max(from(dj, y));
            if c >= reach {
                continue;
            }
            let outside = self.coarser(pi * n + row(di, x, -1), pj * n + row(dj, y, -1));
            let (bare, full) = self.drawn(outside, i, j);
            if c < 2 {
                return full;
            }
            let near = (pi * n + row(di, x, 1), pj * n + row(dj, y, 1));
            let gap = self.drawn(outside, near.0, near.1).0 - self.stored(near.0, near.1);
            let w = 1.0 - (c - 1) as f64 / (reach - 1) as f64;
            let w = w * w * (3.0 - 2.0 * w);
            most = most.max(w);
            sum += w * w;
            add += w * w * (full - bare + gap);
        }
        if sum > 0.0 { old + most * add / sum } else { old }
    }
    fn page(&self, d: &PageDir) -> (PageDir, Vec<u16>) {
        let (n, b, side) = (i64::from(PAGE_CELLS), i64::from(BORDER), i64::from(SIDE));
        let v: Vec<f64> = (0..side * side).map(|k| self.height(i64::from(d.pi) * n + k % side - b, i64::from(d.pj) * n + k / side - b)).collect();
        let range = |it: &mut dyn Iterator<Item = f64>| it.fold((f64::MAX, f64::MIN), |(a, b), h| (a.min(h), b.max(h)));
        let (lo, hi) = range(&mut v.iter().copied());
        let offset = (lo as f32).next_down();
        let scale = (((hi - f64::from(offset)) / 65535.0) as f32).next_up();
        let q = v.iter().map(|h| ((h - f64::from(offset)) / f64::from(scale)).round().clamp(0.0, 65535.0) as u16).collect();
        let (hmin, hmax) = range(&mut (0..n * n).map(|k| v[((k / n + b) * side + k % n + b) as usize]));
        (PageDir { offset, scale, hmin: hmin as f32, hmax: hmax as f32, ..*d }, q)
    }
}

fn write_level(path: &std::path::Path, level: u8, pages: &[(PageDir, Vec<u16>)]) -> std::io::Result<()> {
    let mut f = std::io::BufWriter::new(std::fs::File::create_new(path)?);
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

fn main() -> Result<(), String> {
    let a: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let [base, out] = &a[..] else { return Err("usage: terrain-seam-pages BASE_DIR OUT_DIR".into()) };
    let err = |e: std::io::Error| e.to_string();
    let base = base.canonicalize().map_err(err)?;
    let mut index = PageStore::open(&base)?.index;
    std::fs::create_dir(out).map_err(|e| format!("{}: {e} (give a new folder)", out.display()))?;
    for f in std::fs::read_dir(&base).map_err(err)? {
        let f = f.map_err(err)?;
        if f.file_name() != "index.json" {
            std::os::unix::fs::symlink(f.path(), out.join(f.file_name())).map_err(err)?;
        }
    }
    let save = |index: &serde_json::Value| std::fs::write(out.join("index.json"), serde_json::to_string_pretty(index).expect("json")).map_err(err);
    index["seams"] = format!("terrain-seam-pages over {}", base.display()).into();
    save(&index)?;
    for level in FIRST..=LAST {
        // with the coarser levels as already joined: a finer page may end beside one of those
        let t = Terrain { store: PageStore::open(out)?, ls: LayerSeed::new(WORLD_SEED, LAYER_ID, GENERATOR_VERSION, 3), albedo: None };
        let Some(lp) = t.store.levels.get(&level) else { continue };
        let at = |d: &PageDir| (Level { t: &t, level, face: d.face }, i64::from(d.pi), i64::from(d.pj));
        // pages at the edge of the coverage, and those that hold cells of such pages in their border
        let edge: std::collections::HashSet<(u8, u32, u32)> = lp.dir.par_iter().filter(|d| { let (l, i, j) = at(d); !l.missing(i, j).is_empty() }).map(|d| (d.face, d.pi, d.pj)).collect();
        let todo: Vec<&PageDir> = lp.dir.iter().filter(|d| edge.contains(&(d.face, d.pi, d.pj)) || AROUND.iter().any(|(a, b)| edge.contains(&(d.face, (i64::from(d.pi) + a) as u32, (i64::from(d.pj) + b) as u32)))).collect();
        let pages: Vec<_> = todo.par_iter().map(|d| at(d).0.page(d)).collect();
        let name = format!("L{level:02}.seam.pages");
        write_level(&out.join(&name), level, &pages).map_err(err)?;
        let entry = index["levels"].as_array_mut().and_then(|l| l.iter_mut().find(|l| l["level"] == level)).ok_or("level missing in index.json")?;
        if entry.get("overlay").is_some() {
            return Err(format!("level {level} of {} already has an overlay", base.display()));
        }
        entry["overlay"] = name.into();
        save(&index)?;
        println!("level {level}: {} pages at the edge, {} written of {}", edge.len(), pages.len(), lp.dir.len());
    }
    Ok(())
}
