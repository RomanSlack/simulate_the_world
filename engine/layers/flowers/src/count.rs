//! What the flower passes work on, counted on the CPU (fast-flowers): plants, triangles and pixels
//! by distance, and lattice hashes of the far tint. Twins of `cull_cs` and `drift_fs`; run with
//! `cargo test --release -p stw-flowers count -- --ignored --nocapture`.

use glam::{DMat4, DQuat, DVec2, DVec3, DVec4};
use rayon::prelude::*;
use stw_ecology::CommunityField;
use stw_planet_shape::{cube::normal_to_key, normal_from_geodetic};
use stw_terrain::Terrain;

use crate::mesh::{LODS, VARIANTS, build, projected};
use crate::pass::{R0_M, R1_M, SNAP, WINDOW_SNAP, bounds, plant_px, reach_at};
use crate::place::{DRIFT, EDGE, FIELD, WINDOW, WINDOW_SHIFT, build_window, field_at, noise8, place, salt, threshold, unit_to_local};
use crate::species::{SPECIES, smoothstep};

struct Pose {
    name: &'static str,
    /// lat, lon, heading, pitch (deg), eye (m), vertical field of view (deg)
    at: [f64; 6],
    doy: u32,
}
const POSES: &[Pose] = &[
    Pose { name: "flowers-meadow", at: [40.5800, -111.6150, 200., -8., 1.7, 40.], doy: 201 },
    Pose { name: "flowers-meadow down", at: [40.5800, -111.6150, 200., -35., 1.7, 40.], doy: 201 },
    Pose { name: "flowers-bench", at: [40.7000, -111.7900, 90., -4., 2.5, 40.], doy: 136 },
    Pose { name: "owner", at: [40.701214, -111.858794, 156., 2., 1.7, 40.], doy: 177 },
    Pose { name: "olympus-air", at: [40.6560, -111.7900, 95., -8., 300., 45.], doy: 178 },
    Pose { name: "albion from 400 m, straight down", at: [40.5800, -111.6150, 200., -89., 400., 45.], doy: 201 },
    Pose { name: "owner in winter", at: [40.701214, -111.858794, 156., 2., 1.7, 40.], doy: 15 },
];
const SIZE: [f64; 2] = [1920., 1080.];

struct Mesh {
    tris: usize,
    verts: usize,
    area: f32,
    bound: [f32; 2],
}

#[test]
#[ignore = "a measurement; needs terrain and ecology data"]
fn count() {
    let t = Terrain::open_default().unwrap();
    let field = CommunityField::load(&CommunityField::default_dir().join("wasatch")).unwrap();
    let meshes: Vec<Mesh> = (0..SPECIES.len() * VARIANTS * LODS)
        .into_par_iter()
        .map(|m| {
            let b = build(m / (VARIANTS * LODS), m / LODS % VARIANTS, m % LODS);
            let [f, g] = projected(&b, 0.6);
            Mesh { tris: b.idx.len() / 3, verts: b.vtx.len(), area: f + g, bound: bounds(&b.vtx) }
        })
        .collect();
    for (k, s) in SPECIES.iter().enumerate() {
        let of = |l: usize| (0..VARIANTS).map(|v| meshes[(k * VARIANTS + v) * LODS + l].tris).sum::<usize>() / VARIANTS;
        println!("{:7} triangles per level {:6} {:6} {:5} {:4}   bound {:?}", s.code, of(0), of(1), of(2), of(3), bound(&meshes, k));
    }
    for p in POSES {
        pose(&t, &field, &meshes, p);
    }
}

/// Of all forms and levels, as `Flowers::new`.
fn bound(meshes: &[Mesh], species: usize) -> [f32; 2] {
    let n = VARIANTS * LODS;
    meshes[species * n..][..n].iter().fold([0.0; 2], |a, m| [a[0].max(m.bound[0]), a[1].max(m.bound[1])])
}

fn pose(t: &Terrain, field: &CommunityField, meshes: &[Mesh], p: &Pose) {
    let [lat, lon, head, pitch, eye, fov] = p.at;
    let n = normal_from_geodetic(lat.to_radians(), lon.to_radians());
    let (k, _) = normal_to_key(n, 32);
    let snap = |x: u32| (x as u64 / SNAP) * SNAP + SNAP / 2;
    let (i0, j0) = (snap(k.i), snap(k.j));
    let w = |x: u64| (x as i64 >> WINDOW_SHIFT).div_euclid(WINDOW_SNAP) * WINDOW_SNAP - WINDOW as i64 / 2 + WINDOW_SNAP / 2;
    let t0 = std::time::Instant::now();
    let win = build_window(t, field, p.doy as f32, (k.face, w(i0), w(j0)));
    let t1 = std::time::Instant::now();
    let (off, plants) = place(t, &win, None, None, (k.face, i0, j0), R1_M as f64 + 9.0);
    let t2 = std::time::Instant::now();
    println!("\n== {} (day {}): {} plants placed; window {:.0} ms, placement {:.0} ms of 2 threads", p.name, p.doy, plants.len(), (t1 - t0).as_secs_f64() * 1e3, (t2 - t1).as_secs_f64() * 1e3);
    let u2l = unit_to_local(&off);
    let ground = |i: i64, j: i64| t.height_at_key(k.face, i as u64, j as u64, DVec2::ZERO, 20).0 - off.h_ref;
    let cxy = u2l * DVec2::new(k.i as f64 - i0 as f64, k.j as f64 - j0 as f64);
    let cam = DVec3::new(cxy.x, cxy.y, ground(k.i as i64, k.j as i64) + eye);
    // east-north-up camera: heading clockwise from north
    let (h, e) = (head.to_radians(), pitch.to_radians());
    let fwd = DVec3::new(h.sin() * e.cos(), h.cos() * e.cos(), e.sin());
    let right = fwd.cross(DVec3::Z).normalize();
    let up = right.cross(fwd);
    let view = DMat4::from_quat(DQuat::from_mat3(&glam::DMat3::from_cols(right, up, -fwd)).inverse());
    let vp = DMat4::perspective_infinite_reverse_rh(fov.to_radians(), SIZE[0] / SIZE[1], 0.05) * view;
    let ppr = SIZE[1] / (2.0 * (fov.to_radians() * 0.5).tan());
    let (sx, sy) = (vp.row(0).truncate().length(), vp.row(1).truncate().length());
    let hf = |u: u32| (u >> 8) as f32 / 16_777_216.0;
    let weight = |lod: [f32; 2], d: f64| 1.0 - smoothstep(lod[0], lod[1], d as f32);

    // plants: old and new tests, by distance and level
    let bins = [2.0, 5.0, 10.0, 20.0, 34.0, 58.1, 1e9];
    for new in [false, true] {
        let lod_range = if new { reach_at(plant_px(ppr, eye)) } else { [R0_M, R1_M] };
        let mut by = vec![[0f64; 6]; bins.len()];
        let mut lods = [[0f64; 3]; LODS];
        let (mut faded, mut tiny, mut in_frame) = (0usize, 0usize, 0usize);
        for q in &plants {
            let pos = DVec3::new(q.pos[0] as f64, q.pos[1] as f64, q.pos[2] as f64);
            let rel = pos + DVec3::Z * 0.25 - cam;
            let dh = rel.truncate().length();
            if hf(q.info[2]) >= weight(lod_range, dh) {
                faded += 1;
                continue;
            }
            let [cz, r] = bound(meshes, q.info[0] as usize).map(|x| (x * q.pos[3]) as f64);
            let c = vp * DVec4::from((pos + DVec3::Z * cz - cam, 1.0));
            let inside = c.w > -r && c.x.abs() <= c.w + r * (1. + sx * sx).sqrt() && c.y.abs() <= c.w + r * (1. + sy * sy).sqrt();
            let old = {
                let c = vp * DVec4::from((rel, 1.0));
                let mx = c.w * 1.02 + 1.6;
                !(c.w < -0.6 || c.x.abs() > mx || c.y.abs() > mx + 1.0)
            };
            in_frame += usize::from(inside && !old);
            if !(if new { inside } else { old }) {
                continue;
            }
            let d = rel.length();
            let px = 0.5 * ppr / d.max(0.05) * (0.86 + 0.28 * hf(q.info[2].wrapping_mul(2_654_435_769))) as f64;
            let lod = if px > 280. { 0 } else if px > 95. { 1 } else if px > 36. { 2 } else { 3 };
            let m = &meshes[(q.info[0] as usize * VARIANTS + q.info[1] as usize) * LODS + lod];
            let tall = SPECIES[q.info[0] as usize].stem_m as f64 * q.pos[3] as f64 * ppr / d;
            tiny += usize::from(tall < 1.0);
            let area = m.area as f64 * (q.pos[3] as f64 * ppr / d).powi(2);
            let b = bins.iter().position(|&x| d < x).unwrap();
            for (a, v) in by[b].iter_mut().zip([1., m.tris as f64, m.verts as f64, area, tall, if lod == 0 { 1. } else { 0. }]) {
                *a += v;
            }
            lods[lod][0] += 1.;
            lods[lod][1] += m.tris as f64;
            lods[lod][2] += m.verts as f64;
        }
        println!("-- {} cull: {} faded by distance, {} under a pixel tall, {} in the frame that the old test drops", if new { "new" } else { "old" }, faded, tiny, in_frame);
        for (b, x) in by.iter().enumerate().filter(|x| x.1[0] > 0.) {
            println!("   to {:5} m: {:6} plants, {:9} triangles, {:9} vertices, {:7.1} px per plant, {:6.1} px tall, {:6.2} triangles per px", bins[b], x[0], x[1], x[2], x[3] / x[0], x[4] / x[0], x[1] / x[3]);
        }
        println!("   levels (plants, triangles, vertices): {lods:?}");
    }

    // far tint: hashes per pixel on a coarse screen grid, terrain met by marching
    let l2u = u2l.inverse();
    let (nx, ny) = (128usize, 72usize);
    let thresh: Vec<f32> = SPECIES.iter().map(|s| threshold(s.drift_share)).collect();
    let rows: Vec<[f64; 8]> = (0..nx * ny)
        .into_par_iter()
        .map(|q| {
            let mut o = [0f64; 8];
            let (x, y) = (((q % nx) as f64 + 0.5) / nx as f64 * 2. - 1., 1. - ((q / nx) as f64 + 0.5) / ny as f64 * 2.);
            let dir = (fwd + right * (x / sx) + up * (y / sy)).normalize();
            let (mut d, mut last) = (0.3f64, 0.0f64);
            let mut hit = false;
            while d < 4300. {
                let c = cam + dir * d;
                let u = l2u * c.truncate();
                if c.z < ground(i0 as i64 + u.x as i64, j0 as i64 + u.y as i64) - (d * d) / (2. * 6.371e6) {
                    hit = true;
                    break;
                }
                last = d;
                d *= 1.03;
            }
            if !hit {
                return o;
            }
            d = 0.5 * (d + last);
            let c = cam + dir * d;
            let u = l2u * c.truncate();
            let (i, j) = (i0 as i64 + u.x as i64, j0 as i64 + u.y as i64);
            let b = win.at(i, j);
            o[0] = 1.; // pixels past the early outs
            let sin_e = (-dir.z).max(0.03);
            let foot = ((d / ppr * l2u.x_axis.length()).max(1.0) * (1. / sin_e.sqrt()).min(3.)) as f32;
            let keep = DRIFT.map(|(s, _)| (((1u32 << s) as f32 / foot - 1.) / 2.).clamp(0., 1.));
            let lost: f32 = (0..3).map(|k| DRIFT[k].1 * DRIFT[k].1 * (1. - keep[k] * keep[k])).sum();
            let hw = (EDGE * EDGE + 49.3 * 49.3 * lost * 4.5).sqrt();
            let clump = if 512. / foot > 1. { 4. } else { 0. };
            let single = if 192. / foot > 1. { 4. } else { 0. };
            o[1] = clump; // hashes before
            let inside = |set: usize, shift: u32| [(i, i0), (j, j0)].iter().all(|&(x, x0)| (0..FIELD as i64 - 1).contains(&((x >> shift) - field_at(set, x0))));
            // octaves the field holds for this pixel
            let done = if keep[2] >= 1.0 && inside(0, DRIFT[2].0) { 3 } else if keep[1] >= 1.0 && inside(1, DRIFT[1].0) { 2 } else { 0 };
            o[7] = f64::from(done > 0);
            for (s, sp) in SPECIES.iter().enumerate() {
                if b[s] <= 0.004 {
                    continue;
                }
                o[3] += 1.; // species in bloom here
                let lo = thresh[s] - hw;
                let rest = |k: usize| -> f32 { (k + 1..3).map(|r| DRIFT[r].1 * (127.5 + 127.5 * keep[r])).sum() };
                let (mut x, mut alive) = (0f32, true);
                for k in 0..3 {
                    let nv = if keep[k] > 0. { noise8(i as u32, j as u32, DRIFT[k].0, salt(s)) } else { 127.5 };
                    let h = if keep[k] > 0. { 4. } else { 0. };
                    o[1] += h;
                    if alive && k >= done {
                        o[2] += h;
                    }
                    x += DRIFT[k].1 * (127.5 + (nv - 127.5) * keep[k]);
                    alive &= x + rest(k) > lo;
                }
                assert!(alive == (smoothstep(thresh[s] - hw, thresh[s] + hw, x) > 0.) || alive, "{}: skipped a drift", sp.code);
                o[1] += single;
                if alive {
                    o[2] += single;
                    o[4] += 1.; // species with a drift here
                }
            }
            if o[3] > 0. {
                o[2] += clump;
                o[5] = 1.; // pixels where anything blooms
            }
            // plants stand whole: only their shade on the ground is wanted
            o[6] = f64::from(weight([R0_M, R1_M], (c - cam).truncate().length()) >= 1.);
            o
        })
        .collect();
    let s = rows.iter().fold([0f64; 8], |mut a, r| {
        a.iter_mut().zip(r).for_each(|(a, b)| *a += b);
        a
    });
    let px = SIZE[0] * SIZE[1] / (nx * ny) as f64 / 1e6;
    println!("-- tint: {:.2} M ground pixels within reach, {:.2} M with a species in bloom, {:.2} M nearer than {R0_M} m, {:.2} M read the field; species per pixel in bloom {:.1}, in a drift {:.1}", s[0] * px, s[5] * px, s[6] * px, s[7] * px, s[3] / s[5].max(1.), s[4] / s[5].max(1.));
    println!("   hashes per frame {:.1} M before, {:.1} M after", s[1] * px, s[2] * px);
}

/// The dark patch of olympus-air (merge/changes/flowers-43c07f4f.md): what the tint draws there.
#[test]
#[ignore = "a measurement; needs terrain and ecology data"]
fn olympus_patch() {
    let t = Terrain::open_default().unwrap();
    let field = CommunityField::load(&CommunityField::default_dir().join("wasatch")).unwrap();
    let green: Vec<[[f32; 2]; 3]> = (0..SPECIES.len())
        .into_par_iter()
        .map(|k| {
            let m: Vec<_> = (0..VARIANTS).map(|v| build(k, v, LODS - 1)).collect();
            [10f32, 35., 80.].map(|el| m.iter().map(|m| projected(m, el.to_radians())).fold([0.; 2], |a, p| [a[0] + p[0] / 3., a[1] + p[1] / 3.]))
        })
        .collect();
    let [lat, lon, head, pitch, eye, fov] = POSES[4].at;
    let (k, _) = normal_to_key(normal_from_geodetic(lat.to_radians(), lon.to_radians()), 32);
    let (i0, j0) = (k.i as u64, k.j as u64);
    let w = |x: u64| (x as i64 >> WINDOW_SHIFT).div_euclid(WINDOW_SNAP) * WINDOW_SNAP - WINDOW as i64 / 2 + WINDOW_SNAP / 2;
    let win = build_window(&t, &field, 178., (k.face, w(i0), w(j0)));
    let off = stw_planet_shape::offset::OffsetAnchor::enu(k.face, i0, j0, t.height_at_key(k.face, i0, j0, DVec2::ZERO, 20).0);
    let l2u = unit_to_local(&off).inverse();
    let ground = |c: DVec3| {
        let u = l2u * c.truncate();
        t.height_at_key(k.face, (i0 as i64 + u.x as i64) as u64, (j0 as i64 + u.y as i64) as u64, DVec2::ZERO, 20).0 - off.h_ref - c.truncate().length_squared() / (2. * 6.371e6)
    };
    let (h, e) = (head.to_radians(), pitch.to_radians());
    let fwd = DVec3::new(h.sin() * e.cos(), h.cos() * e.cos(), e.sin());
    let right = fwd.cross(DVec3::Z).normalize();
    let up = right.cross(fwd);
    let tan = (fov.to_radians() * 0.5).tan();
    let groves = [500., 700., 900., 1100., 1300., 1400., 1450., 1480., 1500., 1525., 1560., 1620., 1700.];
    for x in groves {
        let y = 902.;
        let dir = (fwd + right * ((x / SIZE[0] * 2. - 1.) * tan * SIZE[0] / SIZE[1]) + up * ((1. - y / SIZE[1] * 2.) * tan)).normalize();
        let mut d = 5f64;
        while d < 6000. && ground(DVec3::Z * eye + dir * d) < eye + dir.z * d {
            d *= 1.002;
        }
        let u = l2u * (dir * d).truncate();
        let (i, j) = (i0 as i64 + u.x as i64, j0 as i64 + u.y as i64);
        let c = field.community_at(stw_procgen_core::noise::LatticePoint { face: k.face, i: i as u32, j: j as u32, sub: [0.; 2] }, 18);
        let names = c.ids.map(|id| stw_ecology::communities()[id as usize].name.as_str());
        let b = win.at(i, j);
        let el = (-dir.z).asin().to_degrees() as f32;
        let (mut tf, mut tg, mut lai) = (0f32, 0f32, 0f32);
        let mut who = Vec::new();
        for (s, sp) in SPECIES.iter().enumerate() {
            let lam = sp.density * b[s] * crate::place::drift(s, i as u32, j as u32, threshold(sp.drift_share));
            let at = |k: usize| green[s][0][k] + (green[s][1][k] - green[s][0][k]) * ((el - 10.) / 25.).clamp(0., 1.);
            tf += lam * at(0);
            tg += lam * at(1);
            lai += lam * green[s][2][1];
            if lam > 0.02 {
                who.push(format!("{} {lam:.2}/m2", sp.code));
            }
        }
        let all = tf + tg + 0.30;
        let hit = 1. - (-all / (-dir.z as f32)).exp();
        println!("x {x:5}: {d:6.0} m, el {el:4.1}, leaves cover {:.2}, flowers {:.2}, leaf area {lai:.2}; {} {:.2} / {}; {}", hit * tg / all, hit * tf / all, names[0], c.w0_q8 as f32 / 255., names[1], who.join(", "));
    }
}
