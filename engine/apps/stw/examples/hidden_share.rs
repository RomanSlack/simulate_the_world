//! How much of each plant and stone layer the ground hides, from the engine's own placement
//! and terrain heights (CPU only): `cargo run --release --example hidden_share`.
//!
//! "hidden" marches rays over the level 22 ground to the top and both sides of the top of each
//! instance that passes distance, size and frustum tests; "found" is what
//! `stw_render_core::skyline` drops with 3 pixels of slack; "wrong" is found but not hidden.
//! "leaves" weighs an instance by its height in pixels squared (what the leaf draws follow).
//! Grass and flowers are lattice points on the ground, 1 m apart, 0.5 m high.

use std::sync::Arc;
use std::time::Instant;

use glam::{DMat3, DVec3};
use stw_ecology::CommunityField;
use stw_planet_shape::cube::{finest_to_normal, normal_to_key};
use stw_planet_shape::ellipsoid::{enu_basis, geodetic_from_normal, normal_from_geodetic};
use stw_planet_shape::{cell_metrics, ecef_to_geodetic, geodetic_to_ecef};
use stw_render_core::skyline::{GroundMin, Skyline};
use stw_terrain::{AlbedoStore, Terrain};
use stw_terrain_micro::talus::{LAYERS, Talus, class_size, tile_level};

/// Name, lat, lon, heading, pitch, eye height, vertical fov, width, height.
type View = (&'static str, f64, f64, f64, f64, f64, f64, f64, f64);
const VIEWS: &[View] = &[
    ("owner", 40.701214, -111.858794, 156.0, 2.0, 1.7, 40.0, 1920.0, 1080.0),
    ("vv001", 40.604731, -111.93496, 69.551, -0.1, 1.7, 11.679, 2816.0, 2112.0),
    ("olympus-air", 40.6560, -111.7900, 95.0, -8.0, 300.0, 45.0, 1920.0, 1080.0),
    ("vv014", 40.684627, -111.79797, 145.63, 14.64, 5.0, 16.2, 1920.0, 1285.0),
];

struct Thing {
    foot: DVec3,
    r: f64,
    h: f64,
    px: f64,
}

/// `f` over 0..n in order, on 8 threads.
fn par<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let block = n.div_ceil(256).max(1);
    let mut parts: Vec<(usize, Vec<T>)> = std::thread::scope(|s| {
        let work = || {
            let mut out = Vec::new();
            loop {
                let a = next.fetch_add(block, std::sync::atomic::Ordering::Relaxed);
                if a >= n {
                    return out;
                }
                out.push((a, (a..(a + block).min(n)).map(&f).collect::<Vec<T>>()));
            }
        };
        let threads: Vec<_> = (0..8).map(|_| s.spawn(work)).collect();
        threads.into_iter().flat_map(|t| t.join().unwrap()).collect()
    });
    parts.sort_by_key(|p| p.0);
    parts.into_iter().flat_map(|p| p.1).collect()
}

fn main() {
    let terrain = Arc::new(Terrain::open_for_day(Some(173)).expect("terrain"));
    let eco = CommunityField::default_dir();
    let mut own = CommunityField::load(&eco.join("valley")).expect("valley ecology");
    if stw_ecology::clones::groves_on() {
        own.merge(CommunityField::load(&eco.join("dive")).expect("dive ecology"));
    }
    let forest = Arc::new(CommunityField::load(&eco.join("wasatch")).expect("wasatch ecology"));
    let rock = Arc::new(stw_geology::RockField::open(&stw_geology::RockField::default_dir()).expect("rock"));
    let cover = |t: &Arc<Terrain>| {
        let t = t.clone();
        Arc::new(move |la: f64, lo: f64| t.height_at(la, lo, 22).0) as stw_shrubs::near::HeightFn
    };
    let shrubs = stw_shrubs::near::NearPlacement::new(stw_shrubs::ShrubCover::open(&stw_shrubs::ShrubCover::default_dir()).expect("shrubs"), forest.clone(), cover(&terrain));
    let taken = stw_shrubs::ShrubCover::open(&stw_shrubs::ShrubCover::default_dir()).unwrap();
    let conifers = {
        let (octaves, crown_seed) = stw_trees_conifer_stand::pass::seeds();
        let (th, ta) = (terrain.clone(), terrain.clone());
        let near = |n: &str| stw_trees_broadleaf::species::community_species(n).is_some();
        // The table's June calibration lives in the app; without it cover comes from the ecology table.
        Arc::new(stw_trees_conifer_stand::near::NearPlacement {
            field: forest.clone(),
            forms: stw_trees_conifer_stand::pass::forms_table(&near, &[], 173.0, true),
            octaves,
            crown_seed,
            height_key: Arc::new(move |f, i, j| th.height_at_key(f, i, j, glam::DVec2::ZERO, 22).0),
            taken: Some(Arc::new(move |p| taken.owns(p))),
            rock: None,
            albedo: Arc::new(move |n| ta.albedo.as_ref().and_then(|a: &AlbedoStore| a.at_normal(n, 32)).and_then(|(c, land)| (land > 0.0).then_some(c))),
        })
        .extra_trees(stw_trees_conifer_stand::near::PLACE_RADIUS_M, stw_trees_conifer_stand::pass::handover_m())
    };
    let talus = {
        let (t, r) = (terrain.clone(), rock.clone());
        Talus::new(Arc::new(move |f, i, j, l| t.height_at_key(f, i, j, glam::DVec2::ZERO, l)), Arc::new(move |f, i, j| r.share_at(f, i, j)))
    };
    println!("view | layer | in view | hidden | hidden, leaves | found | found, leaves | wrong");
    for &(name, lat, lon, heading, pitch, up_m, fov, w, h) in VIEWS {
        let (la0, lo0) = (lat.to_radians(), lon.to_radians());
        let ground = |la: f64, lo: f64| terrain.height_at(la.to_degrees(), lo.to_degrees(), 22).0;
        let eye = geodetic_to_ecef(la0, lo0, ground(la0, lo0) + up_m);
        // The layers' frame: the centre of the camera's level 14 cell.
        let (k, _) = normal_to_key(normal_from_geodetic(la0, lo0), 14);
        let (la, lo) = geodetic_from_normal(finest_to_normal(k.face, ((k.i as u64) << 18) | 1 << 17, ((k.j as u64) << 18) | 1 << 17));
        let anchor = geodetic_to_ecef(la, lo, 0.0);
        let enu: DMat3 = enu_basis(normal_from_geodetic(la, lo));
        let et = enu.transpose();
        let local = |p: DVec3| et * (p - anchor);
        // Ground height over the frame's plane at (e, n).
        let z = |e: f64, n: f64| {
            let (a, o, _) = ecef_to_geodetic(anchor + enu * DVec3::new(e, n, 0.0));
            local(geodetic_to_ecef(a, o, ground(a, o))).z
        };
        let cam = local(eye);
        let (sh, ch) = heading.to_radians().sin_cos();
        let (sp, cp) = f64::to_radians(pitch).sin_cos();
        let fwd = DVec3::new(sh * cp, ch * cp, sp);
        let right = DVec3::new(ch, -sh, 0.0);
        let upv = right.cross(fwd);
        let ty = (0.5 * f64::to_radians(fov)).tan();
        let tx = ty * w / h;
        let px_angle = 2.0 * ty / h;
        let in_view = |p: DVec3, r: f64| {
            let (x, y, d) = (p.dot(right), p.dot(upv), p.dot(fwd));
            [d * tx - x, d * tx + x].iter().all(|v| *v > -r * tx.hypot(1.0)) && [d * ty - y, d * ty + y].iter().all(|v| *v > -r * ty.hypot(1.0))
        };
        // Shape: base, radius share of the height.
        let thing = |foot: DVec3, r: f64, h: f64, min_px: f64| {
            let c = foot + DVec3::Z * 0.5 * h;
            let px = h / c.length().max(1.0) / px_angle;
            (px >= min_px && in_view(c, r.hypot(0.5 * h))).then_some(Thing { foot, r, h, px })
        };

        let t = Instant::now();
        let (half, cell) = (3_600.0, std::env::var("CELL_M").map_or(12.0, |v| v.parse().unwrap()));
        let n = GroundMin::side(half, cell) + 1;
        let zs: Vec<f32> = par(n * n, |k| { let [e, n] = GroundMin::at(half, cell, k); z(e, n) as f32 });
        let t_heights = t.elapsed();
        let t = Instant::now();
        let low = GroundMin::new(half, cell, &zs);
        let t_low = t.elapsed();
        let t = Instant::now();
        let sky = Skyline::new(&low, cam, 3.0 * px_angle);
        eprintln!("{name}: {} heights {t_heights:?} on all threads, cells {t_low:?}, skyline {:?}", n * n, t.elapsed());

        let mut layers: Vec<(&str, Vec<Thing>)> = Vec::new();
        let gd = |a: f64, b: f64| terrain.height_at(a, b, 22).0;
        let trees = stw_trees_broadleaf::place::place(&own, la.to_degrees(), lo.to_degrees(), stw_trees_broadleaf::pass::RADIUS_M, &gd);
        layers.push(("broadleaf trees", trees.iter().filter(|t| t.species != stw_trees_broadleaf::species::GAMBEL_OAK)
            .filter_map(|t| thing(local(t.base) - cam, 0.35 * t.height_m as f64, t.height_m as f64, stw_trees_broadleaf::pass::MIN_PX)).collect()));
        let near = (conifers.place)(la.to_degrees(), lo.to_degrees(), conifers.radius_m);
        layers.push(("conifers", near.iter().filter_map(|t| {
            let foot = local(t.base) - cam;
            let s = ((foot.length() - conifers.fade_m[0]) / (conifers.fade_m[1] - conifers.fade_m[0])).clamp(0.0, 1.0);
            if t.fade_u as f64 >= s * s * (3.0 - 2.0 * s) {
                return None;
            }
            thing(foot, 0.2 * t.height_m as f64, t.height_m as f64, 1.0)
        }).collect()));
        layers.push(("near shrubs", shrubs.place(eye, stw_shrubs::NEAR_FADE_M[0] as f64 + 24.0).iter().filter_map(|(b, s, u)| {
            let foot = local(*b) - cam;
            if *u >= stw_shrubs::near::near_fade(s.tint[3] > 0.5, foot.length() as f32) {
                return None;
            }
            thing(foot, s.up_r[3] as f64, s.pos_h[3] as f64, 0.0)
        }).collect()));
        for (label, a, b) in [("grass blades and flowers, ground to 54 m", 1.0, 54.0), ("far grass tufts, ground 54 to 285 m", 54.0, 285.0)] {
            layers.push((label, par(570 * 570, |k| {
                let (x, y) = ((k % 570) as f64 - 285.0, (k / 570) as f64 - 285.0);
                let foot = DVec3::new(x, y, z(cam.x + x, cam.y + y) - cam.z);
                let d = foot.length();
                if d < a || d > b { None } else { thing(foot, 0.3, 0.5, 0.0) }
            }).into_iter().flatten().collect()));
        }
        // Loose rock: tiles as talus_pass lists them, each block tested for the truth.
        let up = normal_from_geodetic(la0, lo0);
        let mut keys = Vec::new();
        for layer in 0..LAYERS as u8 {
            let far = (2.0 * class_size(layer) / (2.5 * px_angle)).min(3500.0);
            let level = tile_level(layer);
            let (c, _) = normal_to_key(up, level as u8);
            let (ds, dt, _) = cell_metrics(c);
            let step = 1u64 << (32 - level);
            let (ri, rj) = ((far / ds).ceil() as i64 + 1, (far / dt).ceil() as i64 + 1);
            for a in -ri..=ri {
                for b in -rj..=rj {
                    let (i, j) = ((c.i as i64 + a) as u64, (c.j as i64 + b) as u64);
                    let (la, lo) = geodetic_from_normal(finest_to_normal(c.face, i * step + step / 2, j * step + step / 2));
                    let p = local(geodetic_to_ecef(la, lo, ground(la, lo))) - cam;
                    let r = 1.2 * ds.max(dt) + 4.8 * class_size(layer);
                    if p.length() - r <= far && in_view(p, r) {
                        keys.push((layer, c.face, i as u32, j as u32));
                    }
                }
            }
        }
        layers.push(("loose rock", par(keys.len(), |k| {
            let k = &keys[k];
            let far = (2.0 * class_size(k.0) / (2.5 * px_angle)).min(3500.0);
            talus.tile(*k).iter().filter_map(|b| {
                let r = b.half.length();
                let foot = local(b.centre) - cam - DVec3::Z * r;
                if foot.length() > far { None } else { thing(foot, r, 2.0 * r, 0.0) }
            }).collect::<Vec<_>>()
        }).into_iter().flatten().collect()));
        talus.trim();

        for (label, list) in &layers {
            // at most 40,000 rays' worth per layer: every nth instance
            let nth = list.len().div_ceil(40_000).max(1);
            let t = Instant::now();
            let found: Vec<bool> = list.iter().map(|t| sky.hides(t.foot, t.r, t.h)).collect();
            let each = t.elapsed().as_nanos() as f64 / list.len().max(1) as f64;
            let sums = par(list.len().div_ceil(nth), |i| {
                let i = i * nth;
                let t = &list[i];
                let side = DVec3::new(-t.foot.y, t.foot.x, 0.0).normalize_or_zero() * t.r;
                let hidden = [0.0, -1.0, 1.0].iter().all(|&s| {
                    let p = t.foot + side * s + DVec3::Z * t.h;
                    let len = p.length();
                    let mut d = 1.0;
                    while d < len - t.r.max(1.0) {
                        let q = cam + p * (d / len);
                        if z(q.x, q.y) > q.z {
                            return true;
                        }
                        d += (0.008 * d).max(0.7);
                    }
                    false
                });
                let px2 = t.px * t.px;
                let b = |x: bool| x as u32 as f64;
                [1.0, b(hidden), px2, px2 * b(hidden), b(found[i]), px2 * b(found[i]), b(found[i] && !hidden)]
            }).into_iter().fold([0.0; 7], |a: [f64; 7], b| std::array::from_fn(|k| a[k] + b[k]));
            let pc = |a: f64, b: f64| if b > 0.0 { 100.0 * a / b } else { 0.0 };
            println!("{name} | {label} | {} | {:.1}% | {:.1}% | {:.1}% | {:.1}% | {} of {} ({each:.0} ns each)",
                list.len(), pc(sums[1], sums[0]), pc(sums[3], sums[2]), pc(sums[4], sums[0]), pc(sums[5], sums[2]), sums[6], sums[0]);
        }
    }
}
