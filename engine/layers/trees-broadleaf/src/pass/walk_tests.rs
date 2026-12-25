//! The walk by blocks draws what a walk over every tree draws, and what both cost on the CPU.

use super::*;
use std::time::Instant;

struct Scene {
    lib: Vec<Archetype>,
    leaves: Vec<(u32, u32)>,
    ranges: Vec<[[Range; 2]; LODS]>,
}

impl Scene {
    /// The real crowns, and one extra shape. Made-up index ranges, different for every shape
    /// and LOD.
    fn new() -> Self {
        let (mut lib, mut leaves, mut at) = (Vec::new(), Vec::new(), 0);
        for c in library() {
            leaves.push((at, c.leaves.len() as u32));
            at += c.leaves.len() as u32;
            lib.push(c.arch);
        }
        let mut extra = library().swap_remove(0).arch;
        extra.species += SPECIES.len() as u8;
        lib.push(extra);
        let ranges = (0..lib.len() as u32).map(|a| std::array::from_fn(|l| [0, 1].map(|k| Range { first: 6 * (a * 8 + l as u32 * 2 + k), count: 6, base_vertex: 0 }))).collect();
        Scene { lib, leaves, ranges }
    }
}

const PX_ANGLE: f64 = 50.0 * std::f64::consts::PI / 180.0 / 1080.0;

/// A camera in the anchor's frame: place, heading (clockwise from north), pitch (radians).
#[derive(Clone, Copy)]
struct Pose {
    at: DVec3,
    heading: f64,
    pitch: f64,
}

/// 200 frames: 80 of flight at 30 m/s with a slow turn, 40 of a fast turn (12 degrees a frame),
/// a jump of 420 m, and 80 of flight 40 to 120 m over the ground.
fn path(start: DVec3, ground: &dyn Fn(f64, f64) -> f64) -> Vec<Pose> {
    (0..200)
        .map(|i| {
            let t = i as f64;
            let turned = (t - 80.0).clamp(0.0, 40.0) * 12f64.to_radians();
            let heading = 20f64.to_radians() + 0.004 * t + turned;
            let ahead = t.min(80.0) + (t - 120.0).max(0.0);
            let jump = if i >= 120 { DVec3::new(300.0, -294.0, 0.0) } else { DVec3::ZERO };
            let mut at = start + jump + DVec3::new(0.34, 0.94, 0.0) * 0.5 * ahead;
            at.z = ground(at.x, at.y) + if i < 120 { 1.7 + 0.1 * t.min(80.0) } else { 40.0 + (t - 120.0) };
            Pose { at, heading, pitch: if i < 120 { 0.07 } else { -0.25 } }
        })
        .collect()
}

/// The frame as `set_frame` hands it to the walk.
fn lens(enu: DMat3, anchor: DVec3, frame: usize, p: Pose, leaf_off: bool) -> Lens {
    let dir = DVec3::new(p.heading.sin() * p.pitch.cos(), p.heading.cos() * p.pitch.cos(), p.pitch.sin());
    let (ahead, up) = (enu * dir, enu * DVec3::Z);
    // The jitter of temporal anti-aliasing, half a pixel.
    let jitter = DMat4::from_translation(DVec3::new((frame % 3) as f64 / 1920.0 - 0.0005, (frame % 5) as f64 / 1080.0 - 0.001, 0.0));
    let view_proj = jitter * DMat4::perspective_infinite_reverse_rh(50f64.to_radians(), 16.0 / 9.0, 0.1) * DMat4::look_to_rh(DVec3::ZERO, ahead, up);
    let row = |i: usize| view_proj.row(i);
    let planes = [row(3) + row(0), row(3) - row(0), row(3) + row(1), row(3) - row(1)].map(|pl| pl / pl.truncate().length());
    let sun_dir = enu * DVec3::new(0.3, -0.5, 0.81).normalize();
    let camera = anchor + enu * p.at;
    let level = ahead - up * ahead.dot(up);
    let maps = [sun_matrix(camera, DVec3::ZERO, sun_dir, SUN_HALF_M), sun_matrix(camera, level * (0.6 * NEAR_HALF_M), sun_dir, NEAR_HALF_M)];
    Lens { cam: p.at, enu, planes, maps: Some(maps), sun_dir, px_angle: PX_ANGLE, leaf_off, fade_m: [900.0, 600.0], measured: false }
}

/// Lists of the walk over every tree, as `set_frame` filled them before the blocks (its code,
/// unchanged but for the names of the frame's inputs).
struct Old {
    buckets: Vec<Vec<Inst>>,
    leafy: Vec<Vec<Inst>>,
    near: Vec<Vec<Inst>>,
    extra: Vec<ExtInst>,
    all: Vec<Inst>,
    /// Aspens in the picture whose trunk is gone and that cast nothing in sight. Their wood went
    /// to the sun map all the same; the new lists leave it out.
    stray: Vec<Inst>,
}

const OLD_BUCKETS: usize = 2 * LODS + 1;

/// `mark`: also note the stray trunks (not in timings).
fn reference(s: &Scene, trees: &[PlacedTree], f: &Lens, mark: bool) -> Old {
    let (cam, enu, own) = (f.cam, f.enu, s.leaves.len());
    let n_arch = s.lib.len();
    let mut buckets: Vec<Vec<Inst>> = vec![Vec::new(); n_arch * OLD_BUCKETS];
    let mut leafy: Vec<Vec<Inst>> = vec![Vec::new(); LEAF_USES * own * LEAF_LEVELS];
    let mut near: Vec<Vec<Inst>> = vec![Vec::new(); n_arch];
    let mut extra = Vec::new();
    let mut stray = Vec::new();
    for &(pos, mut scale, rot, seed, mut arch, fade_u) in trees {
        let mut a = &s.lib[arch as usize];
        let h = a.height_m as f64 * scale as f64;
        let rel = DVec3::from_array(pos) - cam;
        if fade_u >= 0.0 {
            // The canopy envelope fades by distance even over short trees.
            let t = ((rel.length() - f.fade_m[0]) / (f.fade_m[1] - f.fade_m[0])).clamp(0.0, 1.0);
            if fade_u as f64 >= t * t * (3.0 - 2.0 * t) {
                continue;
            }
        }
        // Beyond CLONE_THIN_M (place.rs) a grove shows fewer of its stems.
        let mut rot = rot;
        let mut bole = true;
        let dead = a.species == QUAKING_ASPEN && dead_stem(seed, scale);
        if a.species == QUAKING_ASPEN {
            let (keep, u) = (clone_keep(rel.length()), clone_rank(seed));
            if u >= keep {
                continue;
            }
            // Stems grow in as they are reached; well inside CLONE_THIN_M all have their full
            // width. The ones left out are not made up for by wider crowns (flat plates from
            // afar): the stand's canopy closes between those that stay.
            let wide = if u < CLONE_KEEP_MIN as f32 { 1.0 } else { (6.0 * (1.0 - u / keep)).clamp(0.05, 1.0) };
            // Small aspens are broad, tall ones narrow: crown radius 0.349 h^0.69 (FVS Utah on
            // 8,746 Wasatch trees, scout-crowns' crown-allometry.md) over the mesh's 0.145 h.
            let broad = (2.407 * (h as f32).powf(-0.31)).clamp(0.9, 1.4);
            rot = rot.map(|v| v * wide * broad);
            // Where stems are thinned nothing hides the trunks a closed grove hides. A trunk
            // under a pixel leaves the picture, and its crown reaches down in its place.
            bole = rel.length() < BOLE_M[0] + (BOLE_M[1] - BOLE_M[0]) * f64::from((u * 97.0).fract());
            if !bole {
                arch = QUAKING_ASPEN as u32 * VARIANTS + arch % ASPEN_OPEN;
                a = &s.lib[arch as usize];
                scale = h as f32 / a.height_m;
            }
        }
        let centre = rel + DVec3::Z * 0.5 * h;
        let ecef = enu * centre;
        // Horizontal scale of measured crowns. Their bases, height
        // and azimuth stay fixed. Carry the scale in the yaw vector.
        let width = if f.measured && arch >= own as u32 {
            canopy::width(h as f32, a.crown_r.x * scale, seed)
        } else {
            1.0
        };
        let r = a.bound_r as f64 * scale as f64 * f64::from(width.max(1.0));
        let visible = f.in_view(ecef, r);
        let casts = f.in_shadow(ecef, r + 3.0); // 3 m: wind sway and the map's filter
        if !visible && !casts {
            continue;
        }
        let d = centre.length().max(1e-3);
        let px = h / d / f.px_angle;
        if px < MIN_PX {
            continue;
        }
        if arch >= own as u32 {
            let rel = [rel.x as f32, rel.y as f32, rel.z as f32];
            extra.push(ExtInst { rel, scale, rot, seed, arch: arch - own as u32, visible, casts: [f.in_shadow(ecef, r), f.in_near(ecef, r)] });
        }
        let inst = Inst { pos: [rel.x as f32, rel.y as f32, rel.z as f32, scale], rot: [rot[0]*width, rot[1]*width], seed, arch };
        let near_caster = arch < own as u32 && f.in_near(ecef, r);
        if near_caster {
            near[arch as usize].push(inst);
        }
        if (arch as usize) < own && !f.leaf_off && !dead {
            let n = s.leaves[arch as usize].1 as f32;
            let full = n * scale.min(1.0).powi(2);
            // The shader's count, with a margin for rounding.
            let level = |want: f32| {
                let k = (1.02 * want).max(25.0).min(full + 1.0);
                ((n / k).log2().floor().max(0.0) as usize).min(LEAF_LEVELS - 1)
            };
            let first = LEAF_USES * arch as usize * LEAF_LEVELS;
            if visible {
                // An aspen counts leaves by its crown's pixels, as in leaves.slang.
                let share = if a.species == QUAKING_ASPEN { (5.0 * a.crown_r.x * a.crown_r.z / (a.height_m * a.height_m)).min(1.0) } else { 1.0 };
                leafy[first + level(LEAVES_PER_PX2 * share * (px * px) as f32)].push(inst);
            }
            if casts {
                let blade = SPECIES[a.species as usize].blade_m;
                leafy[first + LEAF_LEVELS + level(full * (blade / CASTER_LEAF_M).powi(2))].push(inst);
                if near_caster {
                    leafy[first + 2 * LEAF_LEVELS + level(full * (blade / NEAR_CASTER_LEAF_M).powi(2))].push(inst);
                }
            }
        }
        if mark && visible && !casts && !bole {
            stray.push(inst);
        }
        let lod = if !visible || !bole { 2 * LODS } else { (if px > LOD_PX[0] { 0 } else if px > LOD_PX[1] { 1 } else { 2 }) + if casts { LODS } else { 0 } };
        buckets[arch as usize * OLD_BUCKETS + lod].push(inst);
    }
    let mut all = Vec::new();
    for (b, list) in buckets.iter().enumerate() {
        if b / OLD_BUCKETS < own {
            all.extend_from_slice(list);
        }
    }
    near.iter().chain(&leafy).for_each(|l| all.extend_from_slice(l));
    Old { buckets, leafy, near, extra, all, stray }
}

/// One drawn instance: camera, sun map or fine sun map; pipeline; index range; the instance.
type Drawn = (u8, u8, [u32; 3], [u32; 8]);

fn drawn(map: u8, kind: Kind, r: Range, i: &Inst) -> Drawn {
    (map, kind as u8, [r.first, r.count, r.base_vertex as u32], bytemuck::cast(*i))
}

fn old_drawn(s: &Scene, o: &Old) -> Vec<Drawn> {
    let own = s.leaves.len();
    let mut out = Vec::new();
    for (b, list) in o.buckets.iter().enumerate().filter(|(b, _)| b / OLD_BUCKETS < own) {
        let (arch, lod) = (b / OLD_BUCKETS, b % OLD_BUCKETS);
        for i in list {
            if lod < 2 * LODS {
                out.push(drawn(0, Kind::Bark, s.ranges[arch][lod % LODS][0], i));
            }
            if lod >= LODS {
                out.push(drawn(1, Kind::Bark, s.ranges[arch][2][0], i));
            }
        }
    }
    for (arch, list) in o.near.iter().enumerate() {
        out.extend(list.iter().map(|i| drawn(2, Kind::Bark, s.ranges[arch][0][0], i)));
    }
    for (b, list) in o.leafy.iter().enumerate() {
        let (arch, used, level) = (b / (LEAF_USES * LEAF_LEVELS), b / LEAF_LEVELS % LEAF_USES, b % LEAF_LEVELS);
        let (first, n) = s.leaves[arch];
        let range = Range { first: 0, count: 6 * ((n >> level) + 1).min(n), base_vertex: 4 * first as i32 };
        let kind = if used > 0 || level > 0 { Kind::Leaves } else { Kind::NearLeaves };
        out.extend(list.iter().map(|i| drawn(used as u8, kind, range, i)));
    }
    out.sort_unstable();
    out
}

#[derive(Default)]
struct New {
    lists: Lists,
    all: Vec<Inst>,
    draws: Vec<Draw>,
    near_draws: Vec<Draw>,
}

impl New {
    fn frame(&mut self, s: &Scene, b: &Blocks, l: &Lens) {
        self.lists.fill(b, l, s.leaves.len());
        self.all.clear();
        self.draws.clear();
        self.near_draws.clear();
        assert_eq!(self.lists.draws(&s.ranges, &s.leaves, &mut self.all, &mut self.draws, &mut self.near_draws), 0);
    }

    fn drawn(&self, s: &Scene, stray: &[Inst]) -> Vec<Drawn> {
        let mut out: Vec<Drawn> = stray.iter().map(|i| drawn(1, Kind::Bark, s.ranges[i.arch as usize][2][0], i)).collect();
        for (draws, sun) in [(&self.draws, 1), (&self.near_draws, 2)] {
            for d in draws {
                for (map, r) in [(0, d.range), (sun, d.caster)] {
                    if r.count > 0 {
                        out.extend(self.all[d.instances.start as usize..d.instances.end as usize].iter().map(|i| drawn(map, d.kind, r, i)));
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }
}

fn sorted(list: impl Iterator<Item = [u32; 8]>) -> Vec<[u32; 8]> {
    let mut v: Vec<_> = list.collect();
    v.sort_unstable();
    v
}

/// Same trees, same levels, same draws for every frame of the path.
fn same_draws(s: &Scene, trees: &[PlacedTree], b: &Blocks, lenses: &[Lens]) {
    let mut new = New::default();
    for (k, l) in lenses.iter().enumerate() {
        let old = reference(s, trees, l, true);
        new.frame(s, b, l);
        let (o, n) = (old_drawn(s, &old), new.drawn(s, &old.stray));
        if o != n {
            let at = o.iter().zip(&n).position(|(a, b)| a != b).unwrap_or(o.len().min(n.len()));
            panic!("frame {k}: {} drawn before, {} now, first difference {:?} {:?}", o.len(), n.len(), o.get(at), n.get(at));
        }
        let counts: [usize; LODS] = std::array::from_fn(|lod| old.buckets.iter().enumerate().filter(|(i, _)| i % OLD_BUCKETS < 2 * LODS && i % OLD_BUCKETS % LODS == lod).map(|(_, v)| v.len()).sum());
        assert_eq!(counts, new.lists.drawn(), "frame {k}");
        let ext = |v: &[ExtInst]| sorted(v.iter().map(|e| [e.rel[0].to_bits(), e.rel[1].to_bits(), e.rel[2].to_bits(), e.scale.to_bits(), e.rot[0].to_bits(), e.rot[1].to_bits(), e.seed, e.arch << 3 | u32::from(e.visible) << 2 | u32::from(e.casts[0]) << 1 | u32::from(e.casts[1])]));
        assert_eq!(ext(&old.extra), ext(&new.lists.extra), "frame {k}");
        let close = |i: &&Inst| DVec3::new(i.pos[0] as f64, i.pos[1] as f64, i.pos[2] as f64).length_squared() < 4900.0;
        assert_eq!(sorted(old.buckets.iter().flatten().filter(close).map(|i| bytemuck::cast(*i))), sorted(new.lists.close.iter().map(|i| bytemuck::cast(*i))), "frame {k}");
    }
}

/// Made-up trees over hills: every crown shape, small and large, aspens of every rank, and extra
/// trees with a hand-over. Summer and winter.
#[test]
fn blocks_draw_what_every_tree_drew() {
    let s = Scene::new();
    let hill = |x: f64, y: f64| 300.0 * (x / 900.0).sin() * (y / 700.0).cos() + 0.1 * x;
    let trees: Vec<PlacedTree> = (0..60_000u32)
        .map(|i| {
            let [a, b, c] = stw_procgen_core::noise::pcg3d([i, 11, 7]);
            let [d, e, _] = stw_procgen_core::noise::pcg3d([i, 12, 8]);
            let u = stw_procgen_core::rand01;
            let (r, t) = (3000.0 * u(a) as f64, u(b) as f64 * std::f64::consts::TAU);
            let (x, y) = (r * t.cos(), r * t.sin());
            let arch = if i % 3 == 0 { QUAKING_ASPEN as u32 * VARIANTS + c % VARIANTS } else { c % s.lib.len() as u32 };
            let fade = if arch as usize == s.leaves.len() { u(d) } else { -1.0 };
            let yaw = u(e) * std::f32::consts::TAU;
            ([x, y, hill(x, y)], 0.1 + 1.2 * u(d.rotate_left(9)), [yaw.cos(), yaw.sin()], e ^ i << 16, arch, fade)
        })
        .collect();
    let blocks = Blocks::new(&trees, &s.lib, &s.leaves, false);
    assert_eq!(blocks.items.len(), trees.len());
    let anchor = stw_planet_shape::geodetic_to_ecef(0.7092, -1.9485, 0.0);
    let enu = stw_planet_shape::ellipsoid::enu_basis(normal_from_geodetic(0.7092, -1.9485));
    let poses = path(DVec3::ZERO, &hill);
    for winter in [false, true] {
        let lenses: Vec<Lens> = poses.iter().enumerate().map(|(k, p)| lens(enu, anchor, k, *p, winter)).collect();
        same_draws(&s, &trees, &blocks, if winter { &lenses[100..130] } else { &lenses });
    }
}

/// The real groves: same draws, then the time of both walks on this thread.
/// `STW_ASPEN=1 cargo test --release -p stw-trees-broadleaf --lib -- --ignored --nocapture grove_walk`
#[test]
#[ignore = "needs the ecology field and the terrain, and a quiet processor"]
fn grove_walk() {
    let dir = CommunityField::default_dir();
    let mut field = CommunityField::load_to(&dir.join("valley"), 21).expect("valley field");
    field.merge(CommunityField::load_to(&dir.join("dive"), 21).expect("dive field"));
    let terrain = stw_terrain::Terrain::open_default().expect("terrain");
    let height = |la: f64, lo: f64| terrain.height_at(la, lo, 22).0;
    let s = Scene::new();
    let cpu = std::fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    println!("{}", cpu.lines().find(|l| l.starts_with("model name")).unwrap_or("processor unknown"));
    for (name, lat, lon) in [("inside", 40.632404, -111.642418), ("edge", 40.626465, -111.641441)] {
        // The anchor `set_frame` takes.
        let (key, _) = normal_to_key(normal_from_geodetic(f64::to_radians(lat), f64::to_radians(lon)), ANCHOR_LEVEL);
        let sh = 32 - ANCHOR_LEVEL as u32;
        let (la, lo) = geodetic_from_normal(finest_to_normal(key.face, ((key.i as u64) << sh) | 1 << (sh - 1), ((key.j as u64) << sh) | 1 << (sh - 1)));
        let own = place(&field, la.to_degrees(), lo.to_degrees(), RADIUS_M, &height);
        let made = Instant::now();
        let p = to_placed(la, lo, &own, &[], s.leaves.len() as u32, &s.lib, &s.leaves, false);
        let made = made.elapsed();
        let start = p.enu.transpose() * (stw_planet_shape::geodetic_to_ecef(f64::to_radians(lat), f64::to_radians(lon), height(lat, lon)) - p.anchor);
        let ground = |x: f64, y: f64| {
            let (a, o, _) = stw_planet_shape::ecef_to_geodetic(p.anchor + p.enu * DVec3::new(x, y, start.z));
            let q = stw_planet_shape::geodetic_to_ecef(a, o, height(a.to_degrees(), o.to_degrees()));
            (p.enu.transpose() * (q - p.anchor)).z
        };
        let lenses: Vec<Lens> = path(start, &ground).iter().enumerate().map(|(k, q)| lens(p.enu, p.anchor, k, *q, false)).collect();
        let mut new = New::default();
        let (mut old_ms, mut new_ms) = (Vec::new(), Vec::new());
        // Frame after frame as in the app, seven times over: the first round warms up, then the
        // least of a frame's rounds, since the pod is shared; the middle of all rounds beside it.
        for _ in 0..7 {
            for l in &lenses {
                let t = Instant::now();
                std::hint::black_box(reference(&s, &p.trees, l, false).all.len());
                old_ms.push(t.elapsed().as_secs_f64() * 1e3);
            }
            for l in &lenses {
                let t = Instant::now();
                new.frame(&s, &p.blocks, l);
                std::hint::black_box(new.all.len());
                new_ms.push(t.elapsed().as_secs_f64() * 1e3);
            }
        }
        let old = reference(&s, &p.trees, &lenses[0], true);
        new.frame(&s, &p.blocks, &lenses[0]);
        println!("{name}: {} trees in {} blocks ({:.0} ms to sort), first frame: {} instances and {} draws before {}, stray trunks {}", p.trees.len(), p.blocks.blocks.len(), made.as_secs_f64() * 1e3, new.all.len(), new.draws.len() + new.near_draws.len(), old.all.len(), old.stray.len());
        for (what, ms) in [("every tree", &old_ms), ("by blocks ", &new_ms)] {
            let n = lenses.len();
            let at = |v: &[f64], q: f64| {
                let mut v = v.to_vec();
                v.sort_by(f64::total_cmp);
                v[((v.len() - 1) as f64 * q).round() as usize]
            };
            let least: Vec<f64> = (0..n).map(|k| ms[n..].iter().skip(k).step_by(n).copied().fold(f64::INFINITY, f64::min)).collect();
            println!("  {what}: least of 6: p50 {:.2} p99 {:.2} ms; all rounds: p50 {:.2} p99 {:.2} ms", at(&least, 0.5), at(&least, 0.99), at(&ms[n..], 0.5), at(&ms[n..], 0.99));
        }
        same_draws(&s, &p.trees, &p.blocks, &lenses);
        println!("  the same draws in all {} frames", lenses.len());
    }
}
