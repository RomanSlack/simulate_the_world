//! Agreement of the terrain surface between its forms (hard rule 4): the mesh drawn at a
//! distance (selection, triangles and morph) against the finest surface the pages hold.
//!
//! `Drawn` is the f64 twin of what the GPU draws once everything is resident: the leaf of
//! `select::eval_node`, the vertices of `cs_generate`, the morph of `vs_main` and the
//! triangle split of `gpu::cluster_indices`. The tables come from
//! `cargo test --release -p stw-terrain --test landform_agree -- --ignored --nocapture`.

use std::collections::HashMap;

use glam::{DVec2, DVec3, DVec4};
use rayon::prelude::*;
use stw_planet_shape::{WGS84, ecef_to_geodetic, enu_basis, finest_to_normal, geodetic_to_ecef, normal_from_geodetic, normal_to_key};
use stw_procgen_core::CellKey;
use stw_terrain::Terrain;
use stw_terrain::height::page_finest_m;
use stw_terrain::morph::{face_x, morph_factor};
use stw_terrain::pages::{BORDER, PAGE_CELLS, PageKey, PageRef};
use stw_terrain::select::{Fate, View, eval_node};

const TARGET_PX: f64 = 4.0;
/// Finest surface compared with: the 1 m pages (level 23) and one octave.
const FINEST: u8 = 24;

/// A standpoint of the review set: name, lat, lon, height above ground, heading, pitch, vertical fov, height px.
type Stand = (&'static str, f64, f64, f64, f64, f64, f64, f64);
const STANDS: [Stand; 6] = [
    ("vv001", 40.604731, -111.934960, 1.7, 69.551, -0.1, 11.679, 2112.0),
    ("vv009", 40.518969, -111.900714, 1.7, 60.395, -5.85, 24.184, 1440.0),
    ("vv014", 40.684627, -111.797970, 5.0, 145.63, 14.64, 16.2, 1285.0),
    ("owner", 40.701214, -111.858794, 1.7, 156.0, 2.0, 60.0, 1080.0),
    ("valley-trees", 40.701214, -111.858794, 1.7, 200.0, 1.0, 15.0, 1080.0),
    ("olympus-air", 40.6560, -111.7900, 300.0, 95.0, -8.0, 45.0, 1080.0),
];

const CATMULL_ROM: f64 = 1.0 / 16.0;
const WEIGHTS: [f64; 3] = [CATMULL_ROM, 1.0 / 12.0, 1.0 / 8.0];

/// Height at a cell corner of a page's own level from the 4 x 4 cells around it.
fn corner(p: &PageRef, i: u64, j: u64, a: f64) -> f64 {
    let sh = 32 - p.key.level as u32;
    let x = (i >> sh) as i64 - (p.key.pi * PAGE_CELLS) as i64 + BORDER as i64;
    let y = (j >> sh) as i64 - (p.key.pj * PAGE_CELLS) as i64 + BORDER as i64;
    let w = [-a, 0.5 + a, 0.5 + a, -a];
    (0..16).map(|k| w[k % 4] * w[k / 4] * p.h_at(x - 2 + (k % 4) as i64, y - 2 + (k / 4) as i64)).sum()
}

struct Drawn<'a> {
    t: &'a Terrain,
    view: View,
    fates: HashMap<CellKey, (bool, PageKey)>,
    verts: HashMap<(u8, u8, u64, u64), f64>,
    /// Outer weight of the corner stencil (-a, 1/2 + a, 1/2 + a, -a) on data levels that have a
    /// finer page: 1/16 is Catmull-Rom (what is drawn), 1/12 the point value of cell means,
    /// 1/8 also lifts the triangles so that their mean is the ground's.
    a: f64,
    last: Option<(CellKey, PageKey)>,
}

impl<'a> Drawn<'a> {
    fn new(t: &'a Terrain, eye: DVec3, ppr: f64, a: f64) -> Self {
        // no culling: every node is asked as if in view
        let view = View { planes: [DVec4::new(0.0, 0.0, 0.0, 1.0); 4], ppr, eye, dh: 1e12 };
        Drawn { t, view, fates: HashMap::new(), verts: HashMap::new(), a, last: None }
    }

    /// The leaf the selection draws at (face, i, j), and its data page.
    fn leaf(&mut self, face: u8, i: u64, j: u64) -> (CellKey, PageKey) {
        if let Some((k, p)) = self.last {
            let (f, i0, j0, size) = k.footprint();
            if f == face && i.wrapping_sub(i0) < size && j.wrapping_sub(j0) < size {
                return (k, p);
            }
        }
        for level in 3u8..=29 {
            let k = CellKey::new(face, level, (i >> (32 - level)) as u32, (j >> (32 - level)) as u32);
            let (t, view) = (self.t, &self.view);
            let (split, page) = *self.fates.entry(k).or_insert_with(|| {
                let ev = eval_node(t, view, k, TARGET_PX);
                (matches!(ev.fate, Fate::Visible { ratio } if ratio > 1.0), ev.page)
            });
            if !split || level == 29 {
                self.last = Some((k, page));
                return (k, page);
            }
        }
        unreachable!()
    }

    /// Height of the drawn vertex (i, j) of cluster `k`.
    fn vertex(&mut self, k: CellKey, page: PageKey, i: u64, j: u64) -> f64 {
        let (f, v) = (k.face, k.level + 3);
        if let Some(&h) = self.verts.get(&(f, v, i, j)) {
            return h;
        }
        let t = self.t;
        let step = 1u64 << (32 - v);
        let (_, i0, j0, size) = k.footprint();
        let w = self.a;
        let finer = |p: PageKey| t.page_for(f, i0 + size / 2, j0 + size / 2, p.level + 1).level > p.level;
        let at = |page: PageKey, i: u64, j: u64, v: u8| {
            if w != CATMULL_ROM && v == page.level && finer(page) {
                return corner(&t.store.get(page).unwrap(), i, j, w);
            }
            t.eval(&t.store.get(page).unwrap(), page_finest_m(page), f, i, j, DVec2::ZERO, v, 0.0).h_rel
        };
        let h = at(page, i, j, v);
        let parent = if v > page.level { page } else { t.page_for(f, i0 + size / 2, j0 + size / 2, v - 1) };
        let (a, b) = ((i - i0) / step, (j - j0) / step);
        let up = |a: u64, b: u64| at(parent, i0 + a * step, j0 + b * step, v - 1);
        let hc = 0.5 * (up(a & !1, b & !1) + up(a + (a & 1), b + (b & 1)));
        let d = (WGS84.point_from_normal(finest_to_normal(f, i, j), h) - self.view.eye).length();
        let m = morph_factor(d, face_x(i), face_x(j), v as u32, self.view.ppr / TARGET_PX);
        let r = h + m * (hc - h);
        self.verts.insert((f, v, i, j), r);
        r
    }

    /// Height of the drawn mesh over the point with unit normal `n`, and its vertex level.
    fn height(&mut self, n: DVec3) -> (f64, u8) {
        let (key, sub) = normal_to_key(n, 32);
        let (i, j) = (key.i as u64, key.j as u64);
        let (k, page) = self.leaf(key.face, i, j);
        let v = k.level + 3;
        let step = 1u64 << (32 - v);
        let (a, b) = (i / step * step, j / step * step);
        let (u, w) = (((i - a) as f64 + sub.x) / step as f64, ((j - b) as f64 + sub.y) / step as f64);
        let (h00, h11) = (self.vertex(k, page, a, b), self.vertex(k, page, a + step, b + step));
        let h = if u > w {
            let h10 = self.vertex(k, page, a + step, b);
            h00 + u * (h10 - h00) + w * (h11 - h10)
        } else {
            let h01 = self.vertex(k, page, a, b + step);
            h00 + w * (h01 - h00) + u * (h11 - h01)
        };
        (h, v)
    }
}

fn fine(t: &Terrain, n: DVec3, level: u8) -> f64 {
    let (k, sub) = normal_to_key(n, 32);
    let page = t.page_for(k.face, k.i as u64, k.j as u64, level);
    t.eval(&t.store.get(page).unwrap(), page_finest_m(page), k.face, k.i as u64, k.j as u64, sub, level, 0.0).h_rel
}

fn quant(v: &mut [f64], p: f64) -> f64 {
    v.sort_by(f64::total_cmp);
    if v.is_empty() { f64::NAN } else { v[((v.len() - 1) as f64 * p).round() as usize] }
}

/// One visible sample of a ray.
struct Sample {
    r: f64,
    level: u8,
    drawn: [f64; 3],
    n: DVec3,
}

/// One azimuth: skyline elevation (rad) and distance of the finest and the drawn surface, samples.
struct Ray {
    sky: [(f64, f64); 4],
    samples: Vec<Sample>,
}

fn rays(t: &Terrain, s: &Stand, count: usize, far: f64) -> Vec<Ray> {
    let &(_, lat, lon, agl, heading, _, fov, px) = s;
    let n0 = normal_from_geodetic(lat.to_radians(), lon.to_radians());
    let eye = geodetic_to_ecef(lat.to_radians(), lon.to_radians(), t.height_at(lat, lon, 32).0 + agl);
    let ppr = px * 0.5 / (fov.to_radians() * 0.5).tan();
    let half = (0.75 * px / ppr).atan(); // a 3:2 picture's half width
    let b = enu_basis(n0);
    (0..count)
        .into_par_iter()
        .map(|k| {
            let az = heading.to_radians() + half * (2.0 * (k as f64 + 0.5) / count as f64 - 1.0);
            let dir = b.x_axis * az.sin() + b.y_axis * az.cos();
            let mut d = WEIGHTS.map(|a| Drawn::new(t, eye, ppr, a));
            let mut sky = [(f64::MIN, 0.0); 4];
            let mut samples = Vec::new();
            let mut next = 60.0;
            let mut r = 60.0;
            while r < far {
                let a = r / 6_378_000.0;
                let n = (n0 * a.cos() + dir * a.sin()).normalize();
                let elev = |h: f64| {
                    let v = WGS84.point_from_normal(n, h) - eye;
                    v.dot(n0).atan2(v.dot(dir))
                };
                let hs = d.each_mut().map(|d| d.height(n));
                for (sky, h) in sky.iter_mut().zip([fine(t, n, FINEST), hs[0].0, hs[1].0, hs[2].0]) {
                    let e = elev(h);
                    if e > sky.0 {
                        *sky = (e, r);
                    }
                }
                if r >= next && sky[1].1 == r {
                    samples.push(Sample { r, level: hs[0].1, drawn: hs.map(|h| h.0), n });
                    next = r * 1.03;
                }
                r += (r * 4e-4).clamp(1.0, 5.0);
            }
            Ray { sky, samples }
        })
        .collect()
}

#[test]
#[ignore = "table"]
fn table_skyline_and_gaps() {
    let t = Terrain::open_default().unwrap();
    println!("pages {}", t.store.root.display());
    // (distance, px per rad, vertex level, reader height - drawn per reader level and stencil)
    let mut gaps: Vec<(f64, f64, u8, Vec<f64>)> = Vec::new();
    const READERS: [u8; 3] = [20, 22, 24];
    for s in &STANDS {
        let ppr = s.7 * 0.5 / (s.6.to_radians() * 0.5).tan();
        let rs = rays(&t, s, 60, 40_000.0);
        let mut far: Vec<f64> = rs.iter().map(|r| r.sky[0].1).collect();
        let mut line = format!("skyline {:12} ppr {ppr:6.0} ridge at {:6.0} m | drawn - finest, px (mean, p05, p50, p95)", s.0, quant(&mut far, 0.5));
        for (k, w) in ["1/16", "1/12", "1/8"].iter().enumerate() {
            let mut e: Vec<f64> = rs.iter().map(|r| (r.sky[k + 1].0 - r.sky[0].0) * ppr).collect();
            let mean = e.iter().sum::<f64>() / e.len() as f64;
            line += &format!(" | a {w}: {mean:+.2} {:+.2} {:+.2} {:+.2}", quant(&mut e, 0.05), quant(&mut e, 0.5), quant(&mut e, 0.95));
        }
        println!("{line}");
        let g: Vec<_> = rs
            .par_iter()
            .flat_map_iter(|r| r.samples.iter())
            .map(|p| (p.r, ppr, p.level, READERS.iter().flat_map(|&l| { let h = fine(&t, p.n, l); p.drawn.map(|d| h - d) }).collect::<Vec<f64>>()))
            .collect();
        gaps.extend(g);
    }
    println!("reader height - drawn mesh at visible points: mean m, p95 |m|, max |m|, p95 |px|");
    let bins = [60.0, 150.0, 400.0, 1000.0, 2500.0, 6000.0, 15000.0, 40000.0];
    for w in bins.windows(2) {
        let sel: Vec<_> = gaps.iter().filter(|g| g.0 >= w[0] && g.0 < w[1]).collect();
        let mut lv: Vec<f64> = sel.iter().map(|g| g.2 as f64).collect();
        println!("{:5.0} to {:5.0} m, {} points, vertex levels {:.0} to {:.0}", w[0], w[1], sel.len(), quant(&mut lv, 0.05), quant(&mut lv, 0.95));
        for (c, l) in READERS.iter().enumerate() {
            let mut line = format!("    L{l}");
            for (k, name) in ["1/16", "1/12", "1/8"].iter().enumerate() {
                let q = 3 * c + k;
                let mut a: Vec<f64> = sel.iter().map(|g| g.3[q].abs()).collect();
                let mut p: Vec<f64> = sel.iter().map(|g| g.3[q].abs() * g.1 / g.0).collect();
                let mean = sel.iter().map(|g| g.3[q]).sum::<f64>() / sel.len().max(1) as f64;
                line += &format!(" | a {name}: {mean:+.3} {:.2} {:.1} {:.2}", quant(&mut a, 0.95), quant(&mut a, 1.0), quant(&mut p, 0.95));
            }
            println!("{line}");
        }
    }
}

/// Mean height, crest height, slope and Lambert light of one square of ground at every page level.
#[test]
#[ignore = "table"]
fn table_page_levels() {
    let t = Terrain::open_default().unwrap();
    for (name, lat, lon, half_m) in [("olympus", 40.6576, -111.7730, 900.0), ("twin peaks", 40.5939, -111.7208, 900.0), ("foothill", 40.6800, -111.7950, 600.0), ("valley", 40.6500, -111.8900, 600.0)] {
        let n0 = normal_from_geodetic(f64::to_radians(lat), f64::to_radians(lon));
        let b = enu_basis(n0);
        let o = geodetic_to_ecef(f64::to_radians(lat), f64::to_radians(lon), 0.0);
        const N: usize = 700;
        let normals: Vec<DVec3> = (0..N * N)
            .into_par_iter()
            .map(|k| {
                let (x, y) = ((k % N) as f64 / N as f64 * 2.0 - 1.0, (k / N) as f64 / N as f64 * 2.0 - 1.0);
                let (la, lo, _) = ecef_to_geodetic(o + (b.x_axis * x + b.y_axis * y) * half_m);
                normal_from_geodetic(la, lo)
            })
            .collect();
        println!("{name}: cell m | mean height minus L23 | crest (p99.9) | rms slope | light at sun 20, 45, 65 deg over eight azimuths, seen from above; at 45 deg seen from 15 deg up, sun behind, sun in front (L23 = 1)");
        let mut first: Option<(f64, f64, Vec<f64>)> = None;
        for level in (12..=23u8).rev() {
            let hn: Vec<(f64, DVec3)> = normals.par_iter().map(|&n| { let (k, sub) = normal_to_key(n, 32); t.height_at_key(k.face, k.i as u64, k.j as u64, sub, level) }).collect();
            let mean = hn.iter().map(|h| h.0).sum::<f64>() / hn.len() as f64;
            let mut hs: Vec<f64> = hn.iter().map(|h| h.0).collect();
            let crest = quant(&mut hs, 0.999);
            let slope = (hn.iter().map(|h| { let c = h.1.dot(n0); (1.0 - c * c) / (c * c) }).sum::<f64>() / hn.len() as f64).sqrt();
            let light = |el: f64, view: Option<f64>| {
                (0..8)
                    .map(|a| {
                        let az = a as f64 * std::f64::consts::FRAC_PI_4;
                        let dir = |az: f64, el: f64| b.x_axis * (az.sin() * el.cos()) + b.y_axis * (az.cos() * el.cos()) + b.z_axis * el.sin();
                        let s = dir(az, el.to_radians());
                        let v = view.map(|off| dir(az + off, 15f64.to_radians()));
                        let (mut num, mut den) = (0.0, 0.0);
                        for h in &hn {
                            let w = v.map_or(1.0, |v| h.1.dot(v).max(0.0) / h.1.dot(n0));
                            num += w * h.1.dot(s).max(0.0);
                            den += w;
                        }
                        num / den
                    })
                    .sum::<f64>()
                    / 8.0
            };
            let l = vec![light(20.0, None), light(45.0, None), light(65.0, None), light(45.0, Some(0.0)), light(45.0, Some(std::f64::consts::PI))];
            let f = first.get_or_insert((mean, crest, l.clone()));
            let r: Vec<String> = l.iter().zip(&f.2).map(|(a, b)| format!("{:.3}", a / b)).collect();
            println!("  L{level} {:7.1} | {:+.3} | {:+.2} | {slope:.3} | {}", 6_371_000.0 * std::f64::consts::FRAC_PI_2 / (1u64 << level) as f64, mean - f.0, crest - f.1, r.join(" "));
        }
    }
}
