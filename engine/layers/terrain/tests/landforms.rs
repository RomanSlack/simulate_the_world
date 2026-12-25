//! Generated pages (ADR 0350) on real measured pages. Skipped where the pages are not built.

use glam::DVec2;
use stw_procgen_core::LayerSeed;
use stw_terrain::landforms::site::{Site, hash, unit};
use stw_terrain::landforms::{self, BASE, FINEST, Generator, Region};
use stw_terrain::pages::{PAGE_CELLS, PageKey, SIDE};
use stw_terrain::{PageStore, Terrain};

fn open() -> Option<Terrain> {
    let store = PageStore::open(&PageStore::default_dir()).map_err(|e| eprintln!("no pages, skipped: {e}")).ok()?;
    let ls = LayerSeed::new(landforms_seed(), stw_terrain::height::LAYER_ID, stw_terrain::height::GENERATOR_VERSION, 3);
    Some(Terrain { store, ls, albedo: None })
}
fn landforms_seed() -> u64 { stw_terrain::height::WORLD_SEED }

/// The steepest of 400 level-19 pages spread over the coverage that have no finer page, also not at their edges.
fn steep(t: &Terrain) -> Region {
    let dir = &t.store.levels[&BASE].dir;
    let free = |d: &stw_terrain::pages::PageDir| (-1..=2i64).all(|y| (-1..=2i64).all(|x| {
        t.store.get(PageKey { level: BASE + 1, face: d.face, pi: (i64::from(d.pi) * 2 + x) as u32, pj: (i64::from(d.pj) * 2 + y) as u32 }).is_none()
    }));
    let d = dir.iter().step_by(dir.len() / 400).filter(|d| free(d)).max_by(|a, b| (a.hmax - a.hmin).total_cmp(&(b.hmax - b.hmin))).unwrap();
    eprintln!("page {d:?}");
    Region { face: d.face, pi: d.pi, pj: d.pj, n: 1 }
}

/// Rounded lumps, one in every level-20 cell: a raw mean far from zero on purpose.
fn lumps(s: &Site, seed: [u32; 4]) -> f32 {
    s.around(20).iter().map(|&(ci, cj)| {
        let d = s.from_cell(20, ci, cj);
        let r = (1.0 - (d[0] * d[0] + d[1] * d[1]) / 64.0).max(0.0);
        3.0 * r * r * unit(hash(seed, s.face, 20, ci, cj, 0)[0])
    }).sum()
}

fn bake(t: &Terrain, r: Region, gens: &[&Generator], name: &str) -> PageStore {
    let sh = 32 - u32::from(BASE);
    let mid = |p: u32| (p * PAGE_CELLS + PAGE_CELLS / 2) << sh;
    let m = landforms::metric(r.face, mid(r.pi), mid(r.pj));
    let levels = landforms::pages(t, r, &|i, j, f| f(&landforms::plain_site(t, r.face, m, i, j), 1.0), gens, t.ls.state, false).unwrap();
    let dir = std::env::temp_dir().join(format!("stw-landforms-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (l, p) in &levels {
        landforms::write_level(&dir.join(format!("L{l:02}.pages")), *l, p).unwrap();
    }
    let mut store = PageStore::open(&t.store.root).unwrap();
    store.add_landforms(&dir).unwrap();
    store
}

#[test]
fn without_generators_nothing_changes() {
    let Some(t) = open() else { return };
    let r = steep(&t);
    let new = Terrain { store: bake(&t, r, &[], "none"), ls: t.ls, albedo: None };
    for level in BASE..=FINEST {
        let sh = 32 - u32::from(level);
        let n = PAGE_CELLS << (level - BASE);
        let mut worst = 0.0f64;
        for k in 0..500u32 {
            let w = hash([7; 4], 0, u32::from(level), k, 0, 0);
            let at = |p: u32, w: u32| u64::from((p << (level - BASE)) * PAGE_CELLS + w % n) << sh | 1 << (sh - 1);
            let (i, j) = (at(r.pi, w[0]), at(r.pj, w[1]));
            assert_eq!(new.page_for(r.face, i, j, level).level, level);
            worst = worst.max((new.height_at_key(r.face, i, j, DVec2::ZERO, level).0 - t.height_at_key(r.face, i, j, DVec2::ZERO, level).0).abs());
        }
        eprintln!("level {level}: worst {worst:.5} m");
        assert!(worst < 0.02, "level {level}: {worst} m"); // u16 steps over a page of up to 1 km relief
    }
}

/// Mean height of level-18 cell (x, y) of the region on the finished pages of `level`.
fn cell_mean(s: &PageStore, r: Region, level: u8, x: u32, y: u32) -> f64 {
    let n = 1u32 << (level - 18);
    let at = |p: u32, c: u32| if level < BASE { p * PAGE_CELLS / 2 + c } else { ((p * PAGE_CELLS) << (level - BASE)) + c };
    let mut m = 0.0;
    for q in 0..n * n {
        let (i, j) = (at(r.pi, x * n + q % n), at(r.pj, y * n + q / n));
        let p = s.get(PageKey { level, face: r.face, pi: i / PAGE_CELLS, pj: j / PAGE_CELLS }).unwrap();
        m += p.h_at(i64::from(i % PAGE_CELLS) + 2, i64::from(j % PAGE_CELLS) + 2);
    }
    m / f64::from(n * n)
}

#[test]
fn relief_keeps_the_mean_and_pages_join() {
    let Some(t) = open() else { return };
    let r = steep(&t);
    let g = Generator { name: "lumps", raw: lumps, weight: |_| 0.7 };
    // `b` against `flat` is the relief alone: both take the same share of the plain noise away. `a` is today.
    let still = Generator { name: "flat", raw: |_, _| 0.0, weight: g.weight };
    let (a, flat, b) = (bake(&t, r, &[], "zero"), bake(&t, r, &[&still], "flat"), bake(&t, r, &[&g], "lumps"));
    let key = |level: u8, x: u32, y: u32| PageKey { level, face: r.face, pi: (r.pi << (level - BASE)) + x, pj: (r.pj << (level - BASE)) + y };
    let (p, q) = (a.get(key(FINEST, 8, 8)).unwrap(), b.get(key(FINEST, 8, 8)).unwrap());
    let moved = (0..4096).map(|c| (q.h_at(2 + c % 64, 2 + c / 64) - p.h_at(2 + c % 64, 2 + c / 64)).abs()).fold(0.0, f64::max);
    eprintln!("relief up to {moved:.2} m");
    assert!(moved > 0.3, "the relief does not arrive");
    // Every level-18 cell, on the finished pages of every level: the relief does not move its mean.
    // Taking noise away does (`noise`): the plain octaves are not free of a mean, and today's surface has them.
    // The second number is the distance to the measured level-18 height, today and with relief.
    for level in BASE..=FINEST {
        let (mut worst, mut off, mut inside, mut noise) = (0.0f64, [0.0f64; 2], 0.0f64, 0.0f64);
        let mut place = (0, 0);
        for c in 0..32 * 32 {
            let (x, y) = (c % 32, c / 32);
            let m = [&a, &b, &flat].map(|s| cell_mean(s, r, level, x, y));
            let data = cell_mean(&t.store, r, 18, x, y);
            let d = (m[1] - m[2]).abs();
            noise = noise.max((m[2] - m[0]).abs());
            if d > worst { (worst, place) = (d, (x, y)); }
            if (4..28).contains(&x) && (4..28).contains(&y) { inside = inside.max(d); }
            off = [0, 1].map(|k| off[k].max((m[k] - data).abs()));
        }
        eprintln!("level {level}: mean moved by {worst:.4} m at most, in cell {place:?} of 32; {inside:.4} m inside the rim; noise taken away moves it by {noise:.4} m; off the data {:.3} m today, {:.3} m with relief", off[0], off[1]);
        assert!(worst < 0.03, "level {level}: mean moved by {worst} m");
        assert!(off[1] < off[0] + 0.03);
    }
    // the border of a page is its neighbour's inside
    let q = b.get(key(FINEST, 9, 8)).unwrap();
    let p = b.get(key(FINEST, 8, 8)).unwrap();
    let end = i64::from(SIDE) - 4;
    for y in 0..i64::from(SIDE) {
        for x in 0..4 {
            assert!((p.h_at(end + x, y) - q.h_at(x, y)).abs() < 0.01);
        }
    }
    // same address, same bits
    assert_eq!(p.q, bake(&t, r, &[&g], "again").get(key(FINEST, 8, 8)).unwrap().q);
}
