//! The step at the edge of the lidar: every side of a level-19 page without finer pages that touches some.
//! The surface is evaluated at the same point from the page on each side, as two clusters that share the
//! vertex do. `STW_SEAM_PAGES` names a set made by `terrain-seam-pages`; without it the test only prints
//! today's step (and passes: the fault is known). `STW_SEAM_LIST=FILE` writes one line per side and stops.

use glam::{DVec2, DVec3};
use rayon::prelude::*;
use stw_planet_shape::{finest_to_normal, geodetic_from_normal};
use stw_procgen_core::LayerSeed;
use stw_terrain::height::{GENERATOR_VERSION, LAYER_ID, WORLD_SEED, page_finest_m};
use stw_terrain::pages::PageDir;
use stw_terrain::{PageStore, Terrain};

const BASE: u8 = 19;
const FINEST: u8 = 23;
const SH: u32 = 32 - BASE as u32 + 6;
const POINTS: u64 = 256;

fn open(dir: &std::path::Path) -> Option<Terrain> {
    let store = PageStore::open(dir).map_err(|e| eprintln!("no pages, skipped: {e}")).ok()?;
    Some(Terrain { store, ls: LayerSeed::new(WORLD_SEED, LAYER_ID, GENERATOR_VERSION, 3), albedo: None })
}

fn measured(t: &Terrain, face: u8, (i, j): (u64, u64)) -> bool {
    t.store.deepest(face, i, j, FINEST).is_some_and(|k| k.level > BASE)
}

/// Pages and sides (0 west, 1 east, 2 south, 3 north along the cube face).
fn sides(t: &Terrain) -> Vec<(PageDir, u8)> {
    t.store.levels[&BASE].dir.par_iter().flat_map_iter(|d| {
        let lidar = |x: i64, y: i64| (0..256u64).any(|q| {
            let at = |p: u32, d: i64, q: u64| (((i64::from(p) + d) as u64) << SH) | ((q * 2 + 1) << (SH - 5));
            measured(t, d.face, (at(d.pi, x, q % 16), at(d.pj, y, q / 16)))
        });
        let free = !lidar(0, 0);
        [(0u8, -1i64, 0i64), (1, 1, 0), (2, 0, -1), (3, 0, 1)].into_iter().filter(|&(_, x, y)| free && lidar(x, y)).map(|(s, _, _)| (*d, s)).collect::<Vec<_>>()
    }).collect()
}

/// Height, slope along both axes and quantisation step at `p`, from the page that a cluster around `owner` uses.
fn eval(t: &Terrain, face: u8, p: (u64, u64), owner: (u64, u64), v: u8) -> (f64, [f64; 2], f64) {
    let key = t.page_for(face, owner.0, owner.1, v);
    let page = t.store.get(key).unwrap();
    let m = page_finest_m(key);
    let s = t.eval(&page, m, face, p.0, p.1, DVec2::ZERO, v, 0.0);
    (s.h_rel, [s.dh_di / m, s.dh_dj / m], f64::from(page.dir.scale))
}

#[derive(Default)]
struct Steps { h: Vec<f64>, g: Vec<f64>, natural_h: Vec<f64>, natural_g: Vec<f64>, quant: f64 }

/// A point on the side, the units just within and beyond it, and a point `d` units into the lidar.
type Edge = ((u64, u64), (u64, u64), (u64, u64));
fn edge(d: &PageDir, side: u8, k: u64) -> (Edge, impl Fn(u64) -> (u64, u64)) {
    let (i0, j0, size) = (u64::from(d.pi) << SH, u64::from(d.pj) << SH, 1u64 << SH);
    let a = (2 * k + 1) * (size / POINTS / 2);
    let far = side & 1 == 1;
    let place = move |x: u64| if side < 2 { (x, j0 + a) } else { (i0 + a, x) };
    let e = if side < 2 { i0 } else { j0 } + if far { size } else { 0 };
    let (within, beyond) = if far { (e - 1, e) } else { (e, e - 1) };
    ((place(e), place(within), place(beyond)), move |d| place(if far { e + d } else { e - d }))
}

fn steps(t: &Terrain, d: &PageDir, side: u8, v: u8) -> Steps {
    let mut o = Steps::default();
    for k in 0..POINTS {
        let ((p, within, beyond), into) = edge(d, side, k);
        if !measured(t, d.face, beyond) { continue; }
        let (x, y) = (eval(t, d.face, p, within, v), eval(t, d.face, p, beyond, v));
        o.h.push((x.0 - y.0).abs());
        o.g.push((x.1[0] - y.1[0]).hypot(x.1[1] - y.1[1]));
        o.quant = o.quant.max(0.5 * 1.5625 * (x.2 + y.2)); // Catmull-Rom weights: at most 1.25 per axis
        // what the ground does by itself: three points a cell apart, 70 to 200 m inside the lidar
        let cell = 1u64 << (32 - v.min(FINEST));
        let q = [0, 1, 2].map(|n| into((1 << 15) + ((k * 7919 % 512) << 7) + n * cell));
        if q.iter().all(|q| measured(t, d.face, *q)) {
            let q = q.map(|q| eval(t, d.face, q, q, v));
            o.natural_h.push((q[0].0 - 2.0 * q[1].0 + q[2].0).abs());
            o.natural_g.push((q[0].1[0] - q[1].1[0]).hypot(q[0].1[1] - q[1].1[1]));
        }
    }
    o
}

fn quantile(v: &mut [f64], q: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    if v.is_empty() { 0.0 } else { v[((v.len() - 1) as f64 * q) as usize] }
}

/// Lat, lon (degrees) and height of the middle of a side, and the compass bearing from it into the lidar.
fn place(t: &Terrain, d: &PageDir, side: u8) -> [f64; 4] {
    let ((p, ..), into) = edge(d, side, POINTS / 2);
    let n = |q: (u64, u64)| finest_to_normal(d.face, q.0, q.1);
    let (c, e) = (n(p), n(into(1 << 16)) - n(p));
    let east = DVec3::new(-c.y, c.x, 0.0).normalize();
    let (lat, lon) = geodetic_from_normal(c);
    [lat.to_degrees(), lon.to_degrees(), eval(t, d.face, p, p, BASE).0, e.dot(east).atan2(e.dot(c.cross(east))).to_degrees().rem_euclid(360.0)]
}

/// Height and slope may step at the edge by what the ground itself changes from one cell to the next inside
/// the lidar (95% of the points), plus half a quantisation step of each page.
#[test]
fn the_lidar_joins_the_ground_beside_it() {
    let Some(old) = open(&PageStore::default_dir()) else { return };
    if !old.store.levels.contains_key(&FINEST) { return; }
    let new = std::env::var_os("STW_SEAM_PAGES").map(|d| open(std::path::Path::new(&d)).expect("STW_SEAM_PAGES"));
    let all = sides(&old);
    println!("{} sides of level-19 pages touch the lidar", all.len());
    if let Some(file) = std::env::var_os("STW_SEAM_LIST") {
        let mut list = String::from("page,side,lat,lon,height_ellipsoid_m,bearing_into_lidar_deg,points,step_p95_m,step_max_m,slope_p95,slope_max\n");
        for line in all.par_iter().map(|(d, side)| {
            let [lat, lon, h, b] = place(&old, d, *side);
            let mut s = steps(&old, d, *side, FINEST);
            format!("L19-{}-{}-{},{},{lat:.6},{lon:.6},{h:.1},{b:.0},{},{:.4},{:.4},{:.4},{:.4}\n", d.face, d.pi, d.pj, ["west", "east", "south", "north"][usize::from(*side)], s.h.len(),
                quantile(&mut s.h, 0.95), quantile(&mut s.h, 1.0), quantile(&mut s.g, 0.95), quantile(&mut s.g, 1.0))
        }).collect::<Vec<_>>() {
            list += &line;
        }
        std::fs::write(file, list).unwrap();
        return;
    }
    let mut bad = vec![];
    println!("level  set     height p95 / max m   limit     slope p95 / max   limit    worst side p95 m");
    for v in BASE..=26u8 {
        let mut limits = [0.0; 2];
        for (name, t) in [("before", Some(&old)), ("after", new.as_ref())] {
            let Some(t) = t else { continue };
            let mut s: Vec<Steps> = all.par_iter().map(|(d, side)| steps(t, d, *side, v)).collect();
            let join = |f: fn(&Steps) -> &Vec<f64>| s.iter().flat_map(|s| f(s).iter().copied()).collect::<Vec<_>>();
            let (mut h, mut g) = (join(|s| &s.h), join(|s| &s.g));
            if name == "before" {
                let quant = s.iter().map(|s| s.quant).fold(0.0, f64::max);
                let cell = 39.0 / f64::from(1u32 << (v.min(FINEST) - 18));
                limits = [quantile(&mut join(|s| &s.natural_h), 0.95) + quant, quantile(&mut join(|s| &s.natural_g), 0.95) + 2.0 * quant / cell];
            }
            let worst = s.iter_mut().map(|s| quantile(&mut s.h, 0.95)).fold(0.0, f64::max);
            let (ph, pg) = (quantile(&mut h, 0.95), quantile(&mut g, 0.95));
            let ok = ph <= limits[0] && pg <= limits[1];
            println!("{v:5}  {name:7} {ph:8.4} {:8.4} {:8.4}    {pg:8.4} {:8.4} {:8.4}   {worst:8.4}  {}", quantile(&mut h, 1.0), limits[0], quantile(&mut g, 1.0), limits[1], if ok { "ok" } else { "TOO MUCH" });
            if name == "after" && !ok { bad.push(v); }
            if v == FINEST {
                let mut top: Vec<_> = s.iter().zip(&all).map(|(s, (d, side))| (s.h.last().copied().unwrap_or(0.0), s.g.iter().copied().fold(0.0, f64::max), s.h.iter().filter(|h| **h > 0.5).count(), d.pi, d.pj, *side)).collect();
                top.sort_by(|a, b| b.0.total_cmp(&a.0));
                println!("       {} of {} points step more than 0.5 m; worst sides (height, slope, points, pi, pj, side): {:.3?}", h.iter().filter(|h| **h > 0.5).count(), h.len(), &top[..top.len().min(4)]);
            }
        }
    }
    assert!(bad.is_empty(), "too big a step at levels {bad:?}");
}
