//! What `terrain.draw_forward` costs in counts, on the CPU (no GPU, no timing): clusters
//! by fate, triangles by fate (behind the view, back-facing, no pixel centre, drawn), and
//! fragment and 2 x 2 quad shading per screen pixel for several draw orders, with and
//! without back-face culling. Converged residency: every selected cluster at its own page.
//!
//! `terrain-draw-count [--size WxH] [--pose LAT,LON,HEADING,PITCH,EYE,FOV] [--name NAME]`
//! Without `--pose`: owner, valley-trees, vv014 and olympus-air of `bench/swarm_set.sh`.

use glam::{DVec2, UVec2};
use rayon::prelude::*;
use stw_core_coords::{CameraState, near_plane, view_proj_rte_f64};
use stw_planet_shape::cube::finest_to_normal;
use stw_planet_shape::{WGS84, enu_basis, geodetic_to_ecef, normal_from_geodetic};
use stw_terrain::gpu::cluster_indices;
use stw_terrain::height::page_finest_m;
use stw_terrain::morph::{face_x, morph_factor};
use stw_terrain::select::{SelectParams, Selected, select};
use stw_terrain::Terrain;

/// A projected cluster: 81 grid and 32 skirt vertices as (x px, y px, near / w); w <= near: NaN.
struct Proj {
    v: Vec<[f32; 3]>,
    /// First of the two skirt sides that face the eye (`sides` in select.slang emit_draw).
    sides: usize,
    y0: i32,
    y1: i32,
}

/// `cs_generate` plus `vs_main` for one cluster, in f64.
fn project(t: &Terrain, cam: &CameraState, vp: &glam::DMat4, s: &Selected, target_px: f64) -> Proj {
    let v = s.key.level + 3;
    let (face, i0, j0, size) = s.key.footprint();
    let step = size / 8;
    let page = t.store.get(s.page).unwrap();
    let fm = page_finest_m(s.page);
    let ck = t.page_for(face, i0 + size / 2, j0 + size / 2, v - 1);
    let (cpage, cfm) = (t.store.get(ck).unwrap(), page_finest_m(ck));
    let at = |a: u64, b: u64| (i0 + a * step, j0 + b * step);
    let mut hc = [0.0f64; 25];
    for (k, h) in hc.iter_mut().enumerate() {
        let (i, j) = at(k as u64 % 5 * 2, k as u64 / 5 * 2);
        *h = t.eval(&cpage, cfm, face, i, j, DVec2::ZERO, v - 1, 0.0).h_rel;
    }
    let mut h = [0.0f64; 81];
    for (k, o) in h.iter_mut().enumerate() {
        let (a, b) = (k % 9, k / 9);
        let (i, j) = at(a as u64, b as u64);
        let f = t.eval(&page, fm, face, i, j, DVec2::ZERO, v, 0.0).h_rel;
        let c0 = hc[b / 2 * 5 + a / 2];
        let c1 = hc[b.div_ceil(2) * 5 + a.div_ceil(2)];
        let d = (WGS84.point_from_normal(finest_to_normal(face, i, j), f) - cam.pos).length();
        let m = morph_factor(d, face_x(i), face_x(j), v as u32, cam.px_per_rad() / target_px);
        *o = f + m * (0.5 * (c0 + c1) - f);
    }
    let skirt = (3.0 * s.cell_m).max(0.05);
    let edge = |k: usize| match k {
        0..8 => k,
        8..16 => (k - 8) * 9 + 8,
        16..24 => 72 + 8 - (k - 16),
        _ => (8 - (k - 24)) * 9,
    };
    let (w, hh) = (cam.viewport.x as f64, cam.viewport.y as f64);
    let out: Vec<[f32; 3]> = (0..113)
        .map(|k| {
            let (g, low) = if k < 81 { (k, 0.0) } else { (edge(k - 81), skirt) };
            let (i, j) = at((g % 9) as u64, (g / 9) as u64);
            let p = WGS84.point_from_normal(finest_to_normal(face, i, j), h[g] - low) - cam.pos;
            let c = *vp * p.extend(1.0);
            if c.w <= cam.near {
                return [f32::NAN; 3];
            }
            [((c.x / c.w * 0.5 + 0.5) * w) as f32, ((0.5 - c.y / c.w * 0.5) * hh) as f32, (c.z / c.w) as f32]
        })
        .collect();
    let ys = out.iter().filter(|p| !p[1].is_nan()).map(|p| p[1]);
    let (lo, hi) = ys.fold((f32::MAX, f32::MIN), |(l, h), y| (l.min(y), h.max(y)));
    // the eye's half of the tile in both lattice directions, from the upright planes
    let p = |a: u64, b: u64, up: f64| WGS84.point_from_normal(finest_to_normal(face, i0 + a * size / 2, j0 + b * size / 2), s.h_ref + up) - cam.pos;
    let c = p(1, 1, 0.0);
    let up = p(1, 1, 1000.0) - c;
    let (ti, tj) = (p(0, 1, 0.0) - c, p(1, 0, 0.0) - c);
    let eye = |n: glam::DVec3, t: glam::DVec3| (n.dot(t) > 0.0) == (n.dot(c) < 0.0);
    let sides = match (eye(tj.cross(up), ti), eye(ti.cross(up), tj)) {
        (false, true) => 0,
        (false, false) => 1,
        (true, false) => 2,
        (true, true) => 3,
    };
    Proj { v: out, sides, y0: lo.floor() as i32, y1: hi.ceil() as i32 }
}

/// Twice the signed area in 1/256 px (positive: counter-clockwise with y up).
fn tri(p: &Proj, ix: &[u16]) -> Option<([[i64; 2]; 3], [f32; 3], i64)> {
    let q = [p.v[ix[0] as usize], p.v[ix[1] as usize], p.v[ix[2] as usize]];
    if q.iter().any(|a| a[0].is_nan() || a[0].abs() > 1e6 || a[1].abs() > 1e6) {
        return None;
    }
    let s = q.map(|a| [(a[0] * 256.0).round() as i64, (a[1] * 256.0).round() as i64]);
    let area = (s[1][0] - s[0][0]) * (s[2][1] - s[0][1]) - (s[2][0] - s[0][0]) * (s[1][1] - s[0][1]);
    Some((s, q.map(|a| a[2]), -area))
}

#[derive(Default, Clone, Copy)]
struct Shade {
    px: u64,
    quads: u64,
    tested: u64,
}

const BAND: i32 = 12;

/// Draws `order` with an exact early depth test; returns (shading counts, depth, owner).
fn raster(pr: &[Proj], order: &[u32], ix: &[Vec<u16>; 4], cull: bool, w: i32, h: i32) -> (Shade, Vec<f32>, Vec<u32>) {
    let bands: Vec<(Shade, Vec<f32>, Vec<u32>)> = (0..(h + BAND - 1) / BAND)
        .into_par_iter()
        .map(|b| {
            let (r0, r1) = (b * BAND, ((b + 1) * BAND).min(h));
            let mut depth = vec![0.0f32; (w * (r1 - r0)) as usize];
            let mut owner = vec![u32::MAX; depth.len()];
            let mut n = Shade::default();
            for &c in order {
                let p = &pr[c as usize];
                if p.y1 < r0 || p.y0 > r1 {
                    continue;
                }
                for t in ix[p.sides].chunks_exact(3) {
                    let Some((mut s, mut z, area)) = tri(p, t) else { continue };
                    if area == 0 || (cull && area < 0) {
                        continue;
                    }
                    if area > 0 {
                        s.swap(1, 2);
                        z.swap(1, 2);
                    }
                    let a2 = area.abs() as f64;
                    let mm = |k: usize| (s.iter().map(|q| q[k]).min().unwrap(), s.iter().map(|q| q[k]).max().unwrap());
                    let ((x0, x1), (y0, y1)) = (mm(0), mm(1));
                    let (px0, px1) = ((((x0 + 127) >> 8) as i32).max(0), (((x1 - 128) >> 8) as i32).min(w - 1));
                    let (py0, py1) = ((((y0 + 127) >> 8) as i32).max(r0), (((y1 - 128) >> 8) as i32).min(r1 - 1));
                    if px0 > px1 || py0 > py1 {
                        continue;
                    }
                    let e = |i: usize, x: i64, y: i64| {
                        let (p, q) = (s[(i + 1) % 3], s[(i + 2) % 3]);
                        let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
                        let v = dx * (y - p[1]) - dy * (x - p[0]);
                        // top-left rule: shared edges count once
                        (v, v > 0 || (v == 0 && (dy < 0 || (dy == 0 && dx > 0))))
                    };
                    for qy in (py0 >> 1)..=(py1 >> 1) {
                        for qx in (px0 >> 1)..=(px1 >> 1) {
                            let mut hit = false;
                            for k in 0..4 {
                                let (x, y) = (qx * 2 + (k & 1), qy * 2 + (k >> 1));
                                if x < px0 || x > px1 || y < py0 || y > py1 {
                                    continue;
                                }
                                let (cx, cy) = ((x as i64) * 256 + 128, (y as i64) * 256 + 128);
                                let (a, b, g) = (e(0, cx, cy), e(1, cx, cy), e(2, cx, cy));
                                if !(a.1 && b.1 && g.1) {
                                    continue;
                                }
                                n.tested += 1;
                                let d = ((a.0 as f64 * z[0] as f64 + b.0 as f64 * z[1] as f64 + g.0 as f64 * z[2] as f64) / a2) as f32;
                                let o = ((y - r0) * w + x) as usize;
                                if d > depth[o] {
                                    depth[o] = d;
                                    owner[o] = c;
                                    n.px += 1;
                                    hit = true;
                                }
                            }
                            n.quads += hit as u64;
                        }
                    }
                }
            }
            (n, depth, owner)
        })
        .collect();
    let mut s = Shade::default();
    let (mut d, mut o) = (Vec::new(), Vec::new());
    for (n, a, b) in bands {
        s = Shade { px: s.px + n.px, quads: s.quads + n.quads, tested: s.tested + n.tested };
        d.extend(a);
        o.extend(b);
    }
    (s, d, o)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let val = |k: &str| args.iter().position(|a| a == k).map(|i| args[i + 1].clone());
    let (w, h) = val("--size").map_or((1920u32, 1080u32), |s| s.split_once('x').map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap())).unwrap());
    let poses: Vec<(String, Vec<f64>)> = match val("--pose") {
        Some(p) => vec![(val("--name").unwrap_or("pose".into()), p.split(',').map(|x| x.parse().unwrap()).collect())],
        None => vec![
            ("owner".into(), vec![40.701214, -111.858794, 156.0, 2.0, 1.7, 40.0]),
            ("valley-trees".into(), vec![40.701214, -111.858794, 200.0, 1.0, 1.7, 15.0]),
            ("vv014".into(), vec![40.684627, -111.79797, 145.63, 14.64, 5.0, 16.2]),
            ("olympus-air".into(), vec![40.6560, -111.7900, 95.0, -8.0, 300.0, 45.0]),
        ],
    };
    let t = Terrain::open_default().expect("pages");
    let params = SelectParams::default();
    let ix = cluster_indices();
    let all: [Vec<u16>; 4] = std::array::from_fn(|_| ix.clone());
    // the grid and skirt sides q, q + 1 of 0 .. 3 (j = 0, i = 8, j = 8, i = 0), 48 indices each
    let two: [Vec<u16>; 4] = std::array::from_fn(|q| {
        let side = |k: usize| ix[384 + 48 * (k % 4)..432 + 48 * (k % 4)].to_vec();
        [ix[..384].to_vec(), side(q), side(q + 1)].concat()
    });
    for (name, p) in poses {
        let (lat, lon) = (p[0].to_radians(), p[1].to_radians());
        let ground = t.height_at(p[0], p[1], 32).0;
        let b = enu_basis(normal_from_geodetic(lat, lon));
        let (az, pi) = (p[2].to_radians(), p[3].to_radians());
        let dir = b.x_axis * (az.sin() * pi.cos()) + b.y_axis * (az.cos() * pi.cos()) + b.z_axis * pi.sin();
        let cam = CameraState::look_to(geodetic_to_ecef(lat, lon, ground + p[4]), dir, b.z_axis, p[5].to_radians(), UVec2::new(w, h), near_plane(p[4]));
        let vp = view_proj_rte_f64(&cam);
        let mut sel = Vec::new();
        let st = select(&t, &cam, &params, &mut sel);
        let pr: Vec<Proj> = sel.par_iter().map(|s| project(&t, &cam, &vp, s, params.target_px)).collect();

        // triangles by fate, grid and skirt
        #[derive(Default, Clone, Copy, Debug)]
        struct Fate {
            total: u64,
            off: u64,
            back: u64,
            empty: u64,
            front: u64,
        }
        let add = |a: [Fate; 2], b: [Fate; 2]| {
            let f = |x: Fate, y: Fate| Fate { total: x.total + y.total, off: x.off + y.off, back: x.back + y.back, empty: x.empty + y.empty, front: x.front + y.front };
            [f(a[0], b[0]), f(a[1], b[1])]
        };
        let fates = pr
            .par_iter()
            .map(|p| {
                let mut r = [Fate::default(); 2];
                for (k, c) in ix.chunks_exact(3).enumerate() {
                    let f = &mut r[(k >= 128) as usize];
                    f.total += 1;
                    let Some((s, _, area)) = tri(p, c) else {
                        f.off += 1;
                        continue;
                    };
                    let mm = |k: usize| (s.iter().map(|q| q[k]).min().unwrap(), s.iter().map(|q| q[k]).max().unwrap());
                    let ((x0, x1), (y0, y1)) = (mm(0), mm(1));
                    if x1 < 0 || y1 < 0 || x0 > w as i64 * 256 || y0 > h as i64 * 256 {
                        f.off += 1;
                    } else if area < 0 {
                        f.back += 1;
                    } else if (x0 + 127) >> 8 > (x1 - 128) >> 8 || (y0 + 127) >> 8 > (y1 - 128) >> 8 {
                        f.empty += 1; // no pixel centre in its box: the setup drops it
                    } else {
                        f.front += 1;
                    }
                }
                r
            })
            .reduce(|| [Fate::default(); 2], add);

        // draw orders: the selection's dispatches run coarse to fine, three levels each; the
        // order inside one is the GPU's (a hash here)
        let hash = |k: u32| (k ^ (k >> 15)).wrapping_mul(0x2c1b_3c6d).rotate_left(13).wrapping_mul(0x85eb_ca77);
        let mut emit: Vec<u32> = (0..sel.len() as u32).collect();
        emit.sort_by_key(|&k| ((sel[k as usize].key.level as u32 - 3) / 3, hash(k)));
        let mut level = emit.clone();
        level.sort_by_key(|&k| (std::cmp::Reverse(sel[k as usize].key.level), hash(k)));
        // distance buckets of select.slang
        let bucket = |k: u32| ((4.0 * sel[k as usize].dist + 1.0).log2() * 5.0).floor() as i32;
        let mut near = emit.clone();
        near.sort_by_key(|&k| (bucket(k), hash(k)));
        let mut exact = emit.clone();
        exact.sort_by(|&a, &b| sel[a as usize].dist.total_cmp(&sel[b as usize].dist));

        let (_, depth, owner) = raster(&pr, &emit, &all, false, w as i32, h as i32);
        let covered = depth.iter().filter(|d| **d > 0.0).count() as f64;
        let mut seen = vec![0u32; sel.len()];
        owner.iter().filter(|o| **o != u32::MAX).for_each(|&o| seen[o as usize] += 1);
        let visible = seen.iter().filter(|n| **n > 0).count();
        // is a tile behind `depth` over its whole screen box; `hiz`: over the at most 2 x 2 texels of the
        // depth pyramid level that hold the box
        let behind = |p: &Proj, depth: &[f32], hiz: bool| {
            if p.v.iter().any(|v| v[0].is_nan()) {
                return false;
            }
            let (mut a, mut z) = ([f32::MAX, f32::MAX, f32::MIN, f32::MIN], 0.0f32);
            for v in &p.v {
                a = [a[0].min(v[0]), a[1].min(v[1]), a[2].max(v[0]), a[3].max(v[1])];
                z = z.max(v[2]);
            }
            let (mut x0, mut x1) = ((a[0].floor().max(0.0)) as usize, (a[2].ceil().min(w as f32 - 1.0)).max(0.0) as usize);
            let (mut y0, mut y1) = ((a[1].floor().max(0.0)) as usize, (a[3].ceil().min(h as f32 - 1.0)).max(0.0) as usize);
            if x0 > x1 || y0 > y1 {
                return false;
            }
            if hiz {
                let t = (x1 - x0 + 1).max(y1 - y0 + 1).next_power_of_two();
                (x0, x1) = (x0 / t * t, ((x1 / t + 1) * t).min(w as usize) - 1);
                (y0, y1) = (y0 / t * t, ((y1 / t + 1) * t).min(h as usize) - 1);
            }
            (y0..=y1).all(|y| (x0..=x1).all(|x| depth[y * w as usize + x] > z))
        };
        let boxed = pr.par_iter().filter(|p| behind(p, &depth, false)).count();
        let n = sel.len();
        println!("== {name} {w}x{h}: {n} clusters ({} visited, {} frustum, {} horizon), ground covers {:.1}% of the screen", st.visited, st.culled_frustum, st.culled_horizon, 100.0 * covered / (w * h) as f64);
        println!("  clusters per level {:?}", st.per_level.iter().enumerate().filter(|(_, c)| **c > 0).collect::<Vec<_>>());
        println!("  clusters with a visible pixel {visible} ({:.0}%), hidden over their whole screen box {boxed} ({:.0}%)", 100.0 * visible as f64 / n as f64, 100.0 * boxed as f64 / n as f64);
        for (l, f) in ["grid", "skirt"].iter().zip(fates) {
            let q = |x: u64| 100.0 * x as f64 / f.total as f64;
            println!("  {l} triangles {:.2} M: off screen {:.0}%, back-facing {:.0}%, no pixel centre {:.0}%, front {:.0}%", f.total as f64 / 1e6, q(f.off), q(f.back), q(f.empty), q(f.front));
        }
        for (l, o) in [("emitted (coarse first)", &emit), ("level, fine first", &level), ("distance buckets", &near), ("exact distance", &exact)] {
            for cull in [false, true] {
                let (s, d2, _) = raster(&pr, o, &all, cull, w as i32, h as i32);
                let diff = d2.iter().zip(&depth).filter(|(a, b)| a != b).count();
                println!("  {l:<24} cull {:5}: {:.2} depth tests, {:.2} pixels, {:.2} quad invocations per covered pixel; {diff} pixels differ in depth", cull, s.tested as f64 / covered, s.px as f64 / covered, s.quads as f64 * 4.0 / covered);
            }
        }
        let (s, d2, _) = raster(&pr, &near, &two, true, w as i32, h as i32);
        let diff = d2.iter().zip(&depth).filter(|(a, b)| a != b).count();
        println!("  distance, cull, two skirt sides: {:.2} depth tests, {:.2} pixels, {:.2} quad invocations per covered pixel; {diff} pixels differ in depth", s.tested as f64 / covered, s.px as f64 / covered, s.quads as f64 * 4.0 / covered);
        // not in the engine yet: draw the nearest tiles, test the rest against their depth
        for share in [4, 2] {
            let (first, rest) = near.split_at(near.len() / share);
            let (_, d, _) = raster(&pr, first, &two, true, w as i32, h as i32);
            let gone = rest.par_iter().filter(|&&k| behind(&pr[k as usize], &d, true)).count();
            println!("  nearest 1/{share} drawn first, the rest tested against its depth pyramid: {:.0}% of all tiles dropped", 100.0 * gone as f64 / n as f64);
        }
    }
}
