//! Where generated pages (ADR 0350) meet the lidar: on the real border of the measured pages, at every
//! level, the two surfaces are compared at the same point, each from the page on its own side.
//! Skipped where the pages are not built.

use glam::DVec2;
use stw_procgen_core::LayerSeed;
use stw_terrain::height::{GENERATOR_VERSION, LAYER_ID, WORLD_SEED, page_finest_m};
use stw_terrain::landforms::site::{Site, hash, unit};
use stw_terrain::landforms::{self, BASE, FINEST, Generator, Region};
use stw_terrain::pages::{PAGE_CELLS, PageKey};
use stw_terrain::{PageStore, Terrain};

fn open() -> Option<Terrain> {
    let store = PageStore::open(&PageStore::default_dir()).map_err(|e| eprintln!("no pages, skipped: {e}")).ok()?;
    Some(Terrain { store, ls: LayerSeed::new(WORLD_SEED, LAYER_ID, GENERATOR_VERSION, 3), albedo: None })
}

/// Lumps of 8 m cells, up to 3 m high: rougher than any landform, so a missing fade shows.
fn lumps(s: &Site, seed: [u32; 4]) -> f32 {
    s.around(20).iter().map(|&(ci, cj)| {
        let d = s.from_cell(20, ci, cj);
        let r = (1.0 - (d[0] * d[0] + d[1] * d[1]) / 64.0).max(0.0);
        3.0 * r * r * unit(hash(seed, s.face, 20, ci, cj, 0)[0])
    }).sum()
}

fn measured(t: &Terrain, face: u8, i: u64, j: u64) -> bool {
    t.store.deepest(face, i, j, FINEST).is_some_and(|k| k.level > BASE)
}

/// Level-19 pages without lidar that touch some, with the side (0 west, 1 east, 2 south, 3 north).
fn border(t: &Terrain) -> Vec<(Region, u8)> {
    let sh = 32 - u32::from(BASE) + 6;
    let mut v = vec![];
    for d in &t.store.levels[&BASE].dir {
        let lidar = |x: i64, y: i64| (0..256u64).any(|q| { // the 16 x 16 level-23 pages below
            let at = |p: u32, d: i64, q: u64| ((i64::from(p) + d) as u64) << sh | (q * 2 + 1) << (sh - 5);
            measured(t, d.face, at(d.pi, x, q % 16), at(d.pj, y, q / 16))
        });
        if lidar(0, 0) { continue; }
        for (side, x, y) in [(0u8, -1i64, 0i64), (1, 1, 0), (2, 0, -1), (3, 0, 1)] {
            if lidar(x, y) { v.push((Region { face: d.face, pi: d.pi, pj: d.pj, n: 1 }, side)); }
        }
    }
    v
}

fn bake(t: &Terrain, r: Region, gens: &[&Generator], name: &str) -> Terrain {
    let mid = |p: u32| (p * PAGE_CELLS + PAGE_CELLS / 2) << (32 - u32::from(BASE));
    let m = landforms::metric(r.face, mid(r.pi), mid(r.pj));
    let levels = landforms::pages(t, r, &|i, j, f| f(&landforms::plain_site(t, r.face, m, i, j), 1.0), gens, t.ls.state, false).unwrap();
    let dir = std::env::temp_dir().join(format!("stw-border-{name}-{}-{}-{}", r.pi, r.pj, std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (l, p) in &levels { landforms::write_level(&dir.join(format!("L{l:02}.pages")), *l, p).unwrap(); }
    let mut store = PageStore::open(&t.store.root).unwrap();
    store.add_landforms(&dir).unwrap();
    Terrain { store, ls: t.ls, albedo: None }
}

fn quantile(v: &mut [f64], q: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    v[((v.len() - 1) as f64 * q) as usize]
}

/// Height and slope (rise over run, both axes) at a point of level `v`, from the page that owns (oi, oj).
fn eval(t: &Terrain, face: u8, (i, j): (u64, u64), (oi, oj): (u64, u64), v: u8) -> (f64, [f64; 2], f64, u8) {
    let key = t.page_for(face, oi, oj, v);
    let page = t.store.get(key).unwrap();
    let m = page_finest_m(key);
    let s = t.eval(&page, m, face, i, j, DVec2::ZERO, v, 0.0);
    (s.h_rel, [s.dh_di / m, s.dh_dj / m], f64::from(page.dir.scale), key.level)
}

/// Steps in height (m) and slope at 95% and at most, over points on one side of the regions, by level.
/// `natural` compares neighbouring cells of the lidar 40 to 300 m inside instead of the two sides.
struct Steps { h: Vec<f64>, g: Vec<f64>, natural_h: Vec<f64>, natural_g: Vec<f64>, quant: f64 }

fn steps(t: &Terrain, r: Region, side: u8, v: u8, only_lidar: bool) -> Steps {
    let sh = 32 - u32::from(BASE) + 6;
    let size = 1u64 << sh;
    let (i0, j0) = (u64::from(r.pi) << sh, u64::from(r.pj) << sh);
    let mut o = Steps { h: vec![], g: vec![], natural_h: vec![], natural_g: vec![], quant: 0.0 };
    for k in 0..512u64 {
        // a vertex of level 26 or the level itself, along the edge
        let a = (k * 2 + 1) * (size >> 10);
        let e = if side & 1 == 0 { 0 } else { size };
        let (p, inside, outside) = {
            let (within, beyond) = if side & 1 == 0 { (e, e.wrapping_sub(1)) } else { (e - 1, e) };
            if side < 2 { ((i0 + e, j0 + a), (i0 + within, j0 + a), (i0.wrapping_add(beyond), j0 + a)) } else { ((i0 + a, j0 + e), (i0 + a, j0 + within), (i0 + a, j0.wrapping_add(beyond))) }
        };
        if only_lidar != measured(t, r.face, outside.0, outside.1) { continue; }
        let (x, y) = (eval(t, r.face, p, inside, v), eval(t, r.face, p, outside, v));
        o.h.push((x.0 - y.0).abs());
        o.g.push((x.1[0] - y.1[0]).hypot(x.1[1] - y.1[1]));
        // Catmull-Rom weights sum to at most 1.25 in size per axis; half a step of each page
        o.quant = o.quant.max(0.5 * 1.5625 * (x.2 + y.2));
        if only_lidar {
            // the ground itself: three points one cell apart, across the edge's direction, in the lidar
            let c = 1u64 << (32 - v.min(FINEST));
            let into = |d: u64| { let d = (1 << 14) + (k * 7919 % 512 << 7) + d; if side & 1 == 0 { e.wrapping_sub(d) } else { e + d } };
            let at = |d: u64| if side < 2 { (i0.wrapping_add(into(d)), j0 + a) } else { (i0 + a, j0.wrapping_add(into(d))) };
            let q = [at(0), at(c), at(2 * c)];
            if q.iter().all(|q| measured(t, r.face, q.0, q.1)) {
                let q = q.map(|q| eval(t, r.face, q, q, v));
                o.natural_h.push((q[0].0 - 2.0 * q[1].0 + q[2].0).abs());
                o.natural_g.push((q[0].1[0] - q[1].1[0]).hypot(q[0].1[1] - q[1].1[1]));
            }
        }
    }
    o
}

/// Rule: at the border, height and slope may step by what the ground does from one cell to the next inside
/// the lidar (at 95% of the points), plus half a quantisation step of each page.
#[test]
fn generated_pages_join_the_lidar() {
    let Some(t) = open() else { return };
    let all = border(&t);
    let g = Generator { name: "lumps", raw: lumps, weight: |_| 0.7 };
    let count = std::env::var("BORDER_PAGES").ok().and_then(|v| v.parse().ok()).unwrap_or(24);
    let pick: Vec<_> = all.iter().step_by((all.len() / count).max(1)).collect();
    let sh = 32 - u32::from(BASE) + 6;
    let part = |l: u8| all.iter().filter(|(r, s)| { // sides where the page across has lidar at this level at some places only
        let n = (0..16u64).filter(|q| { let a = (q * 2 + 1) << (sh - 5); let (i, j) = (u64::from(r.pi) << sh, u64::from(r.pj) << sh);
            let p = match s { 0 => (i - 1, j + a), 1 => (i + (1 << sh), j + a), 2 => (i + a, j - 1), _ => (i + a, j + (1 << sh)) };
            t.store.deepest(r.face, p.0, p.1, FINEST).is_some_and(|k| k.level >= l) }).count(); n > 0 && n < 16 }).count();
    eprintln!("{} sides of level-19 pages touch the lidar; partly at level 20: {}, 21: {}, 22: {}, 23: {}; {} tested", all.len(), part(20), part(21), part(22), part(23), pick.len());
    let stores: Vec<[Terrain; 2]> = pick.iter().map(|(r, _)| [bake(&t, *r, &[], "plain"), bake(&t, *r, &[&g], "lumps")]).collect();
    let mut bad = vec![];
    println!("level  what            step height p95 / max m   limit    step slope p95 / max   limit");
    for v in 19..=26u8 {
        let mut nat = (vec![], vec![]);
        let mut quant = 0.0f64;
        for (what, w) in [("today", 0usize), ("pages, no forms", 1), ("pages, forms", 2)] {
            let (mut h, mut g) = (vec![], vec![]);
            for ((r, side), s) in pick.iter().zip(&stores) {
                let q = steps(if w == 0 { &t } else { &s[w - 1] }, *r, *side, v, true);
                h.extend(q.h); g.extend(q.g); quant = quant.max(q.quant);
                if w == 0 { nat.0.extend(q.natural_h); nat.1.extend(q.natural_g); }
            }
            let (lh, lg) = (quantile(&mut nat.0, 0.95) + quant, quantile(&mut nat.1, 0.95) + 2.0 * quant / (39.0 / f64::from(1u32 << (v.min(FINEST) - 18))));
            let (ph, pg) = (quantile(&mut h, 0.95), quantile(&mut g, 0.95));
            let ok = ph <= lh && pg <= lg;
            println!("{v:5}  {what:15} {ph:9.4} {:9.4} {lh:9.4}    {pg:9.4} {:9.4} {lg:9.4}  {}", quantile(&mut h, 1.0), quantile(&mut g, 1.0), if ok { "ok" } else { "TOO MUCH" });
            if w > 0 && !ok { bad.push((v, what)); }
        }
    }
    // The other sides: against ground that keeps its level-19 page.
    println!("against plain ground:");
    for v in 19..=26u8 {
        let (mut h, mut g) = (vec![], vec![]);
        for ((r, _), s) in pick.iter().zip(&stores) { for side in 0..4 { let q = steps(&s[1], *r, side, v, false); h.extend(q.h); g.extend(q.g); } }
        println!("{v:5}  pages, forms    {:9.4} {:9.4}              {:9.4} {:9.4}", quantile(&mut h, 0.95), quantile(&mut h, 1.0), quantile(&mut g, 0.95), quantile(&mut g, 1.0));
    }
    assert!(bad.is_empty(), "too big a step at {bad:?}");
}

/// The mean over each level-18 cell (the 30 m data) read back from finished, quantised pages.
#[test]
fn finished_pages_keep_the_mean_of_every_data_cell() {
    let Some(t) = open() else { return };
    let all = border(&t);
    let g = Generator { name: "lumps", raw: lumps, weight: |_| 0.7 };
    let mut worst = [[0.0f64; 3]; 5];
    let (mut squares, mut cells) = ([[0.0f64; 4]; 5], 0.0);
    let mut most = 0.0f64;
    for (r, _) in all.iter().step_by((all.len() / 8).max(1)) {
        let [a, b] = [bake(&t, *r, &[], "plain"), bake(&t, *r, &[&g], "lumps")];
        for level in BASE..=FINEST {
            let mean = |s: &Terrain, l: u8, cx: u32, cy: u32| {
                let n = 1u32 << (l - 18);
                (0..n * n).map(|q| {
                    let (x, y) = (cx * n + q % n, cy * n + q / n);
                    let k = PageKey { level: l, face: r.face, pi: (r.pi << (l - BASE)) + x / PAGE_CELLS, pj: (r.pj << (l - BASE)) + y / PAGE_CELLS };
                    s.store.get(k).unwrap().h_at(i64::from(x % PAGE_CELLS) + 2, i64::from(y % PAGE_CELLS) + 2)
                }).sum::<f64>() / f64::from(n * n)
            };
            let w = &mut worst[usize::from(level - BASE)];
            for c in 0..32 * 32 {
                let (x, y) = (c % 32, c / 32);
                let (pa, pb) = (mean(&a, level, x, y), mean(&b, level, x, y));
                w[0] = w[0].max((pb - pa).abs()); // what the landforms add
                w[1] = w[1].max((pb - mean(&t, BASE, x, y)).abs()); // against the data
                w[2] = w[2].max((pa - mean(&t, BASE, x, y)).abs()); // of which interpolation and noise, today's too
                // the bare interpolation of the level-19 page over the cell, 8 x 8 places
                let bare = (0..64u64).map(|q| {
                    let at = |p: u32, c: u32, q: u64| (u64::from(p * 32 + c) << 14) + q * 2048 + 1024;
                    let (i, j) = (at(r.pi, x, q % 8), at(r.pj, y, q / 8));
                    eval(&t, r.face, (i, j), (i, j), BASE).0
                }).sum::<f64>() / 64.0;
                let d = mean(&t, BASE, x, y);
                let s = &mut squares[usize::from(level - BASE)];
                for (s, e) in s.iter_mut().zip([pb - pa, pb - d, pa - d, bare - d]) { *s += e * e; }
                if level == BASE { cells += 1.0; }
            }
        }
        most = most.max(b.store.landforms[&FINEST].dir.iter().map(|d| f64::from(d.scale)).fold(0.0, f64::max));
    }
    for (k, w) in worst.iter().enumerate() {
        println!("level {}: landforms move the mean of a 30 m cell by at most {:.4} m; against the data {:.3} m, without landforms {:.3} m", k + 19, w[0], w[1], w[2]);
    }
    for (k, s) in squares.iter().enumerate() {
        let s = s.map(|s| (s / cells).sqrt());
        println!("level {} rms over {cells} cells: landforms {:.4} m, against the data {:.4}, without landforms {:.4}, bare interpolation {:.4}", k + 19, s[0], s[1], s[2], s[3]);
    }
    println!("largest quantisation step at level 23: {most:.4} m");
    assert!(worst.iter().all(|w| w[0] < 0.03), "landforms move the mean");
}
