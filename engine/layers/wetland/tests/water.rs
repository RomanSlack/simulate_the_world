//! Every layer learns from the same functions where water is (test-water): plants of all
//! placements stay out of it, and river, marsh and lakes agree where they meet. Real terrain,
//! rivers and communities; each test says what it skipped without them.

use std::sync::{Arc, OnceLock};

use glam::DVec3;
use stw_ecology::CommunityField;
use stw_planet_shape::{ecef_to_geodetic, geodetic_to_ecef, normal_from_geodetic, normal_to_key};
use stw_terrain::Terrain;
use stw_water_lakes::Region;
use stw_water_rivers::planform::{MarshMap, Plane};
use stw_water_rivers::{Rivers, roots};
use stw_wetland::field::WetField;

struct World {
    terrain: Arc<Terrain>,
    rivers: Arc<Rivers>,
    field: Arc<WetField>,
    plane: Plane,
}

/// The rivers and the marsh as the app loads them (`load_rivers` in apps/stw/src/engine.rs).
fn world() -> Option<&'static World> {
    static W: OnceLock<Option<World>> = OnceLock::new();
    W.get_or_init(|| {
        let (Ok(mut r), Ok(t)) = (Rivers::open(&stw_water_rivers::default_dir()), Terrain::open_default()) else {
            eprintln!("skipped: no river product or terrain");
            return None;
        };
        let plane = r.plane_axes();
        let ground = |e: f64, n: f64| {
            let (lat, lon) = plane.geodetic(e, n);
            t.height_at(lat, lon, 20).0
        };
        r.naturalize(&ground);
        let field = Arc::new(WetField::build(&r, &ground));
        let map = field.clone();
        r.natural.marsh = Some(MarshMap(Arc::new(move |e, n| map.at(e, n).map(|w| (w.still, w.cover())))));
        Some(World { terrain: Arc::new(t), rivers: Arc::new(r), field, plane })
    })
    .as_ref()
}

/// Bends of creeks at every height, the creek water-snow found full of oaks, the river and
/// its pools: (lat, lon) degrees.
fn sites(w: &World) -> Vec<(f64, f64)> {
    let mut out = vec![(40.622856, -111.755110)];
    for (lo, hi) in [(1_350.0, 1_550.0), (1_550.0, 1_800.0), (1_800.0, 2_200.0), (2_200.0, 2_800.0)] {
        let creeks: Vec<_> = w.rivers.segments.iter().filter(|s| (1.0..8.0).contains(&s.half_width()) && (lo..hi).contains(&s.b[0])).collect();
        out.extend((1..6).filter_map(|k| creeks.get(k * creeks.len() / 6)).map(|s| w.plane.geodetic(s.a[0].into(), s.a[1].into())));
    }
    let c = &w.rivers.natural.course;
    out.extend((1..5).map(|k| &c[k * c.len() / 5]).map(|p| w.plane.geodetic(p.e, p.n)));
    let o = &w.rivers.natural.oxbows;
    out.extend((1..4).map(|k| &o[k * o.len() / 4]).map(|o| (o.pts[o.pts.len() / 2].0, o.pts[o.pts.len() / 2].1)).map(|p| w.plane.geodetic(p.0, p.1)));
    out
}

type Rule = Arc<dyn Fn(DVec3) -> bool + Send + Sync>;

/// Roots of one placement around the sites: (all, those in water).
fn count(w: &World, at: &[(f64, f64)], name: &str, rule: &str, place: impl Fn(f64, f64) -> Vec<DVec3>) -> (usize, usize) {
    let (mut all, mut wet) = (0, 0);
    for &(lat, lon) in at {
        let p = place(lat, lon);
        all += p.len();
        wet += p.iter().filter(|p| w.rivers.distance_to_water_m(**p, 1.0) < 0.0).count();
    }
    eprintln!("{name:<22} {rule:<8} {all:>7} roots, {wet:>5} in water");
    (all, wet)
}

/// Without the rule plants stand in the water (or the test proves nothing), with it none does.
fn none_in_water(w: &World, at: &[(f64, f64)], name: &str, margin: f32, place: impl Fn(Option<Rule>, f64, f64) -> Vec<DVec3>) {
    let (_, before) = count(w, at, name, "no rule", |a, b| place(None, a, b));
    let r = w.rivers.clone();
    let rule: Rule = Arc::new(move |p| r.in_water(p, margin));
    let (all, wet) = count(w, at, name, "rule", |a, b| place(Some(rule.clone()), a, b));
    assert!(before > 0, "{name}: no plant near the water at any site");
    assert!(all > 0 && wet == 0, "{name}: {wet} of {all} in water");
}

fn communities() -> Option<Arc<CommunityField>> {
    CommunityField::load(&CommunityField::default_dir().join("wasatch")).map(Arc::new).map_err(|e| eprintln!("skipped: ecology field: {e}")).ok()
}

#[test]
fn no_conifer_stands_in_water() {
    use stw_trees_conifer_stand::{map::RockAt, near::NearPlacement, pass};
    let (Some(w), Some(field)) = (world(), communities()) else { return };
    // On soil, and with every cell a rock cell: the thicket rule does not hold there.
    for rock in [false, true] {
        let name = if rock { "conifers on rock" } else { "conifers" };
        let trees = |taken: Option<Rule>, keep_out: Option<Rule>, lat: f64, lon: f64| -> Vec<DVec3> {
            let t = w.terrain.clone();
            let (octaves, crown_seed) = pass::seeds();
            let p = NearPlacement {
                field: field.clone(),
                forms: pass::forms_table(&|_| false, &[], 173.0, true),
                octaves,
                crown_seed,
                height_key: Arc::new(move |f, i, j| t.height_at_key(f, i, j, glam::DVec2::ZERO, 22).0),
                albedo: Arc::new(|_| None),
                rock: rock.then(|| Arc::new(|_, _, _| Some(RockAt { f: 0.4, on_rock: true, cover: Some(0.35), margin: Some(-3.0) })) as _),
                taken,
                keep_out,
            };
            p.trees_around(lat, lon, 90.0).into_iter().map(|t| t.0).collect()
        };
        // The rule as it was first merged (wetland 27ff44d9): asked at the cell centre, not on rock.
        let r = w.rivers.clone();
        let centre: Rule = Arc::new(move |p| r.in_water(p, roots::CONIFER_M));
        count(w, &sites(w), name, "centre", |a, b| trees(Some(centre.clone()), None, a, b));
        none_in_water(w, &sites(w), name, roots::CONIFER_M, |rule, a, b| trees(None, rule, a, b));
    }
}

#[test]
#[ignore = "the wasatch field has no broadleaf tree at these sites, so it proves nothing yet"]
fn no_broadleaf_tree_stands_in_water() {
    let (Some(w), Some(field)) = (world(), communities()) else { return };
    none_in_water(w, &sites(w), "broadleaf trees", roots::BROADLEAF_M, |rule, lat, lon| {
        let ground = |la: f64, lo: f64| {
            let h = w.terrain.height_at(la, lo, 22).0;
            let p = geodetic_to_ecef(la.to_radians(), lo.to_radians(), h);
            if rule.as_ref().is_some_and(|f| f(p)) { f64::NAN } else { h }
        };
        stw_trees_broadleaf::place::place(&field, lat, lon, 900.0, &ground).into_iter().map(|t| t.base).collect()
    });
}

/// The tree islands and willow scrub above the closed forest (`add_islands` in apps/stw asks the same rule).
#[test]
fn no_alpine_tree_stands_in_a_creek() {
    use stw_ecology::alpine::{Mix, ZONE_M, islands, willows};
    let Some(w) = world() else { return };
    let creeks: Vec<_> = w.rivers.segments.iter().filter(|s| (ZONE_M.0..2_950.0).contains(&s.b[0])).collect();
    let at: Vec<_> = (0..20).filter_map(|k| creeks.get(k * creeks.len() / 20)).map(|s| w.plane.geodetic(s.a[0].into(), s.a[1].into())).collect();
    let height = |la: f64, lo: f64| w.terrain.height_at(la, lo, 22).0;
    let ecef = |la: f64, lo: f64, h: f64| geodetic_to_ecef(la.to_radians(), lo.to_radians(), h);
    let lush = |_: f64, _: f64, _: f64, _: f32| Mix { w: 1.0, slab: 0.0, talus: 0.0, snow: 0.0, lush: 1.0 };
    for name in ["tree islands", "mountain willows"] {
        none_in_water(w, &at, name, roots::CONIFER_M, |rule, lat, lon| {
            let wet = |la: f64, lo: f64, h: f64| rule.as_ref().is_some_and(|f| f(ecef(la, lo, h)));
            let trees = if name == "tree islands" { islands(&height, &|_, _| 1.0, &wet, lat, lon, 90.0) } else { willows(&height, &lush, &wet, lat, lon, 90.0) };
            trees.iter().map(|t| ecef(t.lat, t.lon, t.h)).collect()
        });
    }
}

#[test]
fn no_near_shrub_stands_in_water() {
    use stw_shrubs::{ShrubCover, near::NearPlacement};
    let (Some(w), Some(field)) = (world(), communities()) else { return };
    if ShrubCover::open(&ShrubCover::default_dir()).is_err() {
        eprintln!("skipped: no shrub cover");
        return;
    }
    none_in_water(w, &sites(w), "near shrubs", roots::SHRUB_M, |rule, lat, lon| {
        let t = w.terrain.clone();
        let mut p = NearPlacement::new(ShrubCover::open(&ShrubCover::default_dir()).unwrap(), field.clone(), Arc::new(move |la, lo| t.height_at(la, lo, 22).0));
        p.keep_out = rule;
        let h = w.terrain.height_at(lat, lon, 22).0;
        p.place(geodetic_to_ecef(lat.to_radians(), lon.to_radians(), h), 60.0).into_iter().map(|s| s.0).collect()
    });
}

#[test]
fn no_flower_stands_in_water() {
    use stw_flowers::place::{KeepOut, WINDOW, WINDOW_LAYERS, WINDOW_SHIFT, Window, place};
    let Some(w) = world() else { return };
    none_in_water(w, &sites(w), "flowers", roots::FLOWER_M, |rule, lat, lon| {
        let (k, _) = normal_to_key(normal_from_geodetic(lat.to_radians(), lon.to_radians()), 32);
        // Every kind in full bloom everywhere: the water rule alone decides.
        let c = |x: u32| (x as i64 >> WINDOW_SHIFT) - WINDOW as i64 / 2;
        let win = Window { face: k.face, ci: c(k.i), cj: c(k.j), texels: vec![[255; 4]; (WINDOW * WINDOW) as usize * WINDOW_LAYERS] };
        let keep = rule.map(|f| -> KeepOut {
            Arc::new(move |n: DVec3, h: f64| {
                let (la, lo) = stw_planet_shape::geodetic_from_normal(n);
                f(geodetic_to_ecef(la, lo, h))
            })
        });
        let (off, plants) = place(&w.terrain, &win, None, keep.as_ref(), (k.face, k.i.into(), k.j.into()), 25.0);
        plants.iter().map(|p| off.origin() + off.basis * DVec3::new(p.pos[0].into(), p.pos[1].into(), p.pos[2].into())).collect()
    });
}

/// Reeds and sedge are the plants that may: the marsh's own (emergent, plants.rs).
/// Everything else learns of its pools through the same distance.
#[test]
fn river_and_marsh_agree_with_the_segments() {
    let Some(w) = world() else { return };
    let (mut n, mut sign, mut step) = (0, 0, 0.0f64);
    for (k, p) in w.rivers.natural.course.iter().enumerate().step_by(3) {
        let (s, c) = (k as f64 * 2.4).sin_cos();
        for i in 0..24 {
            let (e, no) = (p.e + 4.0 * c * i as f64, p.n + 4.0 * s * i as f64);
            let Some(f) = w.field.at(e, no) else { continue };
            n += 1;
            let ch = w.rivers.channel_at_plane(e, no).filter(|c| c.half_width_m > 7.0);
            // 4 m texels: the waterline itself is known to about a metre.
            sign += usize::from(f.sd.abs() > 1.5 && (f.sd < 0.0) != ch.is_some());
            if let Some(ch) = ch.filter(|_| f.sd < -1.5) {
                step = step.max((ch.surface_h - f64::from(f.river_h)).abs());
            }
        }
    }
    eprintln!("{n} points: {sign} on the wrong side, river level off by {step:.3} m at most");
    assert!(n > 10_000);
    assert!(sign * 10_000 < n, "{sign} of {n} points in one river and out of the other");
    assert!(step < 0.15, "river level differs by {step} m");
}

#[test]
#[ignore = "bug: old loops cross the river at another level (wetland)"]
fn nothing_is_both_river_and_pool() {
    let Some(w) = world() else { return };
    let (mut both, mut fall) = (0, 0.0f32);
    for p in &w.rivers.natural.course {
        let Some(f) = w.field.at(p.e, p.n).filter(|f| f.sd < -1.5 && f.still < -1.5) else { continue };
        both += 1;
        fall = fall.max((f.still_h - f.river_h).abs());
    }
    assert_eq!(both, 0, "points of the river's midline in a pool, levels up to {fall} m apart");
}

/// A point is in a lake or in a river. Where a river enters a lake they share one level.
#[test]
#[ignore = "bug: 3,615 river segments run on inside five lakes at another level (water-rivers)"]
fn a_river_ends_where_its_lake_begins() {
    let Some(w) = world() else { return };
    let Ok(lakes) = Region::open(&stw_water_lakes::default_dir().join("m06")) else {
        eprintln!("skipped: no lakes");
        return;
    };
    let mut by_body = std::collections::BTreeMap::<String, (usize, usize, f64)>::new();
    for s in &w.rivers.segments {
        let (e, n) = (0.5 * f64::from(s.a[0] + s.a[2]), 0.5 * f64::from(s.a[1] + s.a[3]));
        let (lat, lon) = w.plane.geodetic(e, n);
        let ground = w.terrain.height_at(lat, lon, 22).0;
        if let Some((b, level)) = lakes.water_over(lat, lon, 6, ground) {
            let gap = 0.5 * f64::from(s.b[0] + s.b[1]) - level;
            let v = by_body.entry(b.name.clone()).or_default();
            v.0 += 1;
            v.1 += usize::from(gap.abs() > 0.3);
            v.2 = if gap.abs() > v.2.abs() { gap } else { v.2 };
        }
    }
    for (name, (n, off, gap)) in &by_body {
        eprintln!("{name:<20} {n:>5} segments inside the lake, {off:>5} over 0.3 m off its level, {gap:+.2} m at most");
    }
    let off: usize = by_body.values().map(|v| v.1).sum();
    assert_eq!(off, 0, "river segments inside a lake at another level");
}

/// The ground below a tarn's outlet is dry: flowers grow there, and none in the lake.
#[test]
#[ignore = "counts flowers at the edge of the spill rule, 0.65 m under the level, as in the water"]
fn flowers_grow_below_an_outlet_and_not_in_the_tarn() {
    use stw_flowers::place::{WINDOW, WINDOW_LAYERS, WINDOW_SHIFT, Window, place};
    let Some(w) = world() else { return };
    let Ok(lakes) = Region::open(&stw_water_lakes::default_dir().join("m06")).map(|r| Region { month: 8, ..r }) else {
        eprintln!("skipped: no lakes");
        return;
    };
    let b = lakes.bodies.iter().find(|b| b.name == "Lake Florence").unwrap().clone();
    let (mut below, mut wet, mut deepest) = (0, 0, 0.0f64);
    for k in 0..16 {
        let (s, c) = (k as f64 * std::f64::consts::FRAC_PI_8).sin_cos();
        let (lat, lon) = (40.605266 + 90.0 * s / 111_195.0, -111.696511 + 90.0 * c / 84_400.0);
        let (key, _) = normal_to_key(normal_from_geodetic(lat.to_radians(), lon.to_radians()), 32);
        let at = |x: u32| (x as i64 >> WINDOW_SHIFT) - WINDOW as i64 / 2;
        let win = Window { face: key.face, ci: at(key.i), cj: at(key.j), texels: vec![[255; 4]; (WINDOW * WINDOW) as usize * WINDOW_LAYERS] };
        let (off, plants) = place(&w.terrain, &win, Some(&lakes), None, (key.face, key.i.into(), key.j.into()), 25.0);
        for p in plants {
            let (la, lo, _) = ecef_to_geodetic(off.origin() + off.basis * DVec3::new(p.pos[0].into(), p.pos[1].into(), p.pos[2].into()));
            let (la, lo) = (la.to_degrees(), lo.to_degrees());
            let h = w.terrain.height_at(la, lo, 26).0;
            let masked = lakes.texel(la, lo).is_some_and(|(x, y)| lakes.body[y * lakes.cols + x] == b.id);
            below += usize::from(masked && h < b.level_m - 1.0);
            if let Some((_, level)) = lakes.water_over(la, lo, 8, h) {
                wet += 1;
                deepest = deepest.max(level - h);
            }
        }
    }
    eprintln!("Lake Florence in August: {below} flowers on the slope below the outlet, {wet} in the water, {deepest:.2} m deep at most");
    // The waterline of the 0.55 m height grid on a steep shore.
    assert!(below > 100 && deepest < 0.15, "{below} below the outlet, {deepest} m under water");
}

/// The steppe's damp ground is laid out along the bake (materials `load_cover`), the river
/// drawn is the regenerated one: how far apart they are.
#[test]
fn the_steppe_waters_the_river_that_is_drawn() {
    let Some(w) = world() else { return };
    let baked = Rivers::open(&stw_water_rivers::default_dir()).unwrap();
    let course = &w.rivers.natural.course;
    // `load_cover`: ground watered up to 35 + 18 half widths, at most 350 m, on each side.
    let (mut dry, mut worst) = (0, 0.0f32);
    for p in course {
        let d = baked.distance_to_water_plane(p.e, p.n, 3_000.0);
        dry += usize::from(d > 200.0);
        worst = worst.max(d);
    }
    eprintln!("river drawn over 200 m from the baked one at {dry} of {} points, {worst:.0} m at most", course.len());
    assert!(dry * 100 < course.len(), "{dry} of {} points", course.len());
}
