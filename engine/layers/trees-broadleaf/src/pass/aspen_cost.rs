//! What an aspen grove costs, counted on the CPU: the real placement and crowns, the choices of
//! `set_frame`, the leaves of leaves.slang (still air), and a raster of the camera's image and
//! of the tree sun map.
//! `cargo test --release -p stw-trees-broadleaf --lib aspen_cost -- --ignored --nocapture`

use super::*;
use crate::crown::{Crown, TWIG, frame, unoct};
use glam::{Mat3, Vec2, Vec3};

/// A stem: foot east, north and up of the site (m), species, height, appearance.
type Stem = (DVec3, u8, f32, [u32; 4]);

#[derive(Clone, Copy, Default)]
struct Trial {
    /// Fewer, larger leaves on crowns behind others: gain of `leaf_step` (0: off).
    gain: f32,
    /// Fewest leaves of an aspen are 24, not `ASPEN_FEWEST`.
    many: bool,
    /// Trees from near to far.
    sorted: bool,
    /// Draw the leaves from the other end of the list: an equally good sample, for the noise.
    other: bool,
    /// Sun map leaves of hidden crowns.
    caster: bool,
}

struct Raster {
    w: usize,
    h: usize,
    depth: Vec<f32>,
    light: Vec<Vec3>,
    layers: Vec<u16>,
    /// Triangles; without a pixel centre; pixels passing the depth test; 2 x 2 blocks shaded.
    tris: u64,
    empty: u64,
    passed: u64,
    quads: u64,
}

impl Raster {
    fn new(w: usize, h: usize, back: Vec3) -> Self {
        Self { w, h, depth: vec![0.0; w * h], light: vec![back; w * h], layers: vec![0; w * h], tris: 0, empty: 0, passed: 0, quads: 0 }
    }

    /// One triangle: x, y in pixels, z larger is nearer.
    fn tri(&mut self, p: [Vec3; 3], light: Vec3) {
        self.tris += 1;
        let (lo, hi) = (p[0].min(p[1]).min(p[2]), p[0].max(p[1]).max(p[2]));
        let (x0, y0) = ((lo.x - 0.5).ceil().max(0.0) as i64, (lo.y - 0.5).ceil().max(0.0) as i64);
        let (x1, y1) = (((hi.x - 0.5).floor() as i64).min(self.w as i64 - 1), ((hi.y - 0.5).floor() as i64).min(self.h as i64 - 1));
        let cross = |a: Vec3, b: Vec3, x: f32, y: f32| (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x);
        let area = cross(p[0], p[1], p[2].x, p[2].y);
        let mut any = false;
        if area != 0.0 && x0 <= x1 && y0 <= y1 {
            let mut y = y0 & !1;
            while y <= y1 {
                let mut x = x0 & !1;
                while x <= x1 {
                    let mut quad = false;
                    for (px, py) in [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)] {
                        if px < x0 || px > x1 || py < y0 || py > y1 {
                            continue;
                        }
                        let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
                        let b = [cross(p[1], p[2], fx, fy) / area, cross(p[2], p[0], fx, fy) / area, cross(p[0], p[1], fx, fy) / area];
                        if b[0] < 0.0 || b[1] < 0.0 || b[2] < 0.0 {
                            continue;
                        }
                        any = true;
                        let at = py as usize * self.w + px as usize;
                        self.layers[at] = self.layers[at].saturating_add(1);
                        let z = b[0] * p[0].z + b[1] * p[1].z + b[2] * p[2].z;
                        if z > self.depth[at] {
                            self.depth[at] = z;
                            self.light[at] = light;
                            self.passed += 1;
                            quad = true;
                        }
                    }
                    self.quads += quad as u64;
                    x += 2;
                }
                y += 2;
            }
        }
        self.empty += !any as u64;
    }

    fn covered(&self) -> usize {
        self.layers.iter().filter(|&&l| l > 0).count()
    }
}

struct Shown {
    pos: Vec3,
    scale: f32,
    rot: Vec2,
    arch: usize,
    px: f32,
    dist: f32,
    lod: usize,
    bole: bool,
    leafy: bool,
    visible: bool,
    casts: bool,
    /// Share of the crown that the crowns in front leave open.
    open: f32,
}

/// Leaves a tree asks for in the camera's image or in the sun map.
fn asked(c: &Crown, t: &Shown, sun: bool, trial: Trial) -> f32 {
    let full = c.leaves.len() as f32 * t.scale.min(1.0).powi(2);
    let a = &c.arch;
    let want = if sun {
        let grow = if trial.caster { caster_grow(leaf_step(t.open)) } else { 1.0 };
        full * (SPECIES[a.species as usize].blade_m / (caster_leaf(t.dist) * grow)).powi(2)
    } else {
        let share = if a.species == QUAKING_ASPEN { (5.0 * a.crown_r.x * a.crown_r.z / (a.height_m * a.height_m)).min(1.0) } else { 1.0 };
        LEAVES_PER_PX2 * share * t.px * t.px * if trial.gain > 0.0 { leaf_share(leaf_step(t.open * trial.gain / crate::cover::GAIN)) } else { 1.0 }
    };
    let fewest = if sun || trial.many || a.species != QUAKING_ASPEN { 24.0f32 } else { ASPEN_FEWEST };
    want.clamp(fewest.min(full), full)
}

/// Growth of the sun map leaves of a crown the eye hardly sees.
fn caster_grow(step: u32) -> f32 {
    leaf_share(step).powf(-0.5).min(1.6)
}

/// Twin of `leaf_vertex` in still air: hands each leaf's corners (from the eye, m) and light on.
fn leaves(scene: &Scene, t: &Shown, k: f32, sun_map: bool, other: bool, out: &mut impl FnMut([Vec3; 4], Vec3)) {
    let (c, sun, px_angle) = (&scene.lib[t.arch], scene.sun, scene.px_angle);
    let a = &c.arch;
    let s = &SPECIES[a.species as usize];
    let n = c.leaves.len();
    let full = n as f32 * t.scale.min(1.0).powi(2);
    let band = (0.2 * k).min(full - k);
    let area = full / (k - band * 2.0 / 3.0);
    let yaw = |v: Vec3| Vec3::new(v.x * t.rot.x - v.y * t.rot.y, v.x * t.rot.y + v.y * t.rot.x, v.z);
    let inv = t.rot / t.rot.length();
    let sl = Vec3::new(sun.x * inv.x + sun.y * inv.y, -sun.x * inv.y + sun.y * inv.x, sun.z);
    let resolved = (1.6 - area.sqrt() * 0.22).clamp(0.0, 1.0);
    for rank in 0..(k.ceil() as usize).min(n) {
        let grow = ((k - rank as f32) / band.max(1e-3)).clamp(0.0, 1.0);
        let rec = c.leaves[if other { n - 1 - rank } else { rank }].0;
        let code = rec[2] >> 8 & 255;
        let twig = code >= TWIG;
        let lp = c.origin + c.extent * Vec3::new((rec[0] & 65535) as f32, (rec[0] >> 16) as f32, (rec[1] & 65535) as f32) / 65535.0;
        let nrm = unoct(rec[1] >> 16 & 255, rec[1] >> 24);
        let (ta, bi) = frame(nrm);
        let ang = (rec[2] & 255) as f32 * std::f32::consts::TAU / 256.0;
        let along = ta * ang.cos() + bi * ang.sin();
        let mut across = nrm.cross(along);
        let mut len = s.blade_m * code as f32 / 128.0 * area.sqrt() * grow * t.scale.max(1.0);
        let off = yaw(lp * t.scale) + t.pos;
        let corner = |i: usize| -> Vec3 {
            let side = [0.0, 1.0, 0.0, -1.0][i];
            let u = [0.0, s.blade_at, 1.0, s.blade_at][i];
            let half = 0.5 * s.blade_w;
            along * (u - 0.4) + across * (side * half) + nrm * (side.abs() * half * 0.25 - 0.10 * u * u)
        };
        let mut q = std::array::from_fn(corner);
        if twig {
            if !sun_map {
                let view = Vec3::new(off.x * t.rot.x + off.y * t.rot.y, -off.x * t.rot.y + off.y * t.rot.x, off.z);
                across = (along.cross(view) + 1e-5 * across).normalize();
            }
            len = c.shoot_m * t.scale;
            q = std::array::from_fn(|i| {
                let side = if i == 1 || i == 2 { 1.0 } else { -1.0 };
                let u = if i >= 2 { 1.0 } else { 0.0 };
                let half = 0.0036 - 0.00065 * ((code - TWIG) as f32 + u);
                let hair = if sun_map { 0.0 } else { (0.35 * t.dist * px_angle).min(2.0 * half) };
                along * (u - 0.5) + across * (side * grow * (half * area).min(0.06).max(hair) / len)
            });
        }
        // Light: the crown's own shade (six stored depths), leaf faces, sky.
        let axis = |w: usize, b: u32| (rec[w] >> b & 255) as f32 / 28.0;
        let (dp, dn) = (Vec3::new(axis(2, 16), axis(3, 0), axis(3, 16)), Vec3::new(axis(2, 24), axis(3, 8), axis(3, 24)));
        let toward = Vec3::select(sl.cmpge(Vec3::ZERO), dp, dn);
        let clear = (-0.55 * toward.dot(sl * sl)).exp();
        let sky = 0.44 * (-0.8 * dp.z).exp() + 0.12 * ((-0.8 * dp.x).exp() + (-0.8 * dn.x).exp() + (-0.8 * dp.y).exp() + (-0.8 * dn.y).exp()) + 0.08 * (-0.8 * dn.z).exp();
        let light = if twig {
            Vec3::splat(0.13) * (0.4 * clear + 0.25 * sky)
        } else {
            let nw = yaw(nrm).normalize();
            let above = nw.dot(off) < 0.0;
            let (refl, trans) = (Vec3::from(if above { s.leaf_refl } else { s.leaf_under }), Vec3::from(s.leaf_trans));
            let nl = nw.dot(sun) * if above { 1.0 } else { -1.0 };
            let many = 0.75 * (1.0 - resolved);
            let (front, back) = (nl.max(0.0) * (1.0 - many) + 0.30 * many, (-nl).max(0.0) * (1.0 - many) + 0.20 * many);
            let up = if above { nw.z } else { -nw.z };
            clear * (refl * front + trans * back) + 0.25 * sky * (refl * (0.62 + 0.38 * up) + trans * (0.62 - 0.38 * up))
        };
        out(q.map(|v| off + yaw(v * len)), light);
    }
}

struct View {
    name: &'static str,
    eye: Vec3,
    pitch: f64,
    /// Rise of the ground to the north.
    slope: f64,
    size: (usize, usize),
}

const SITE: (f64, f64) = (40.632404, -111.642418);
const VIEWS: [View; 4] = [
    View { name: "inside", eye: Vec3::new(0.0, 0.0, 1.7), pitch: 4.0, slope: 0.0, size: (1920, 1080) },
    View { name: "inside, uphill", eye: Vec3::new(0.0, 0.0, 1.7), pitch: 18.0, slope: 0.4, size: (1920, 1080) },
    View { name: "from 200 m", eye: Vec3::new(-68.0, -188.0, 5.0), pitch: 0.0, slope: 0.47, size: (1920, 1080) },
    View { name: "from the air", eye: Vec3::new(0.0, -300.0, 500.0), pitch: -35.0, slope: 0.0, size: (1920, 1080) },
];

struct Scene {
    lib: Vec<Crown>,
    trees: Vec<Shown>,
    planes_px: (Mat3, f32),
    sun: Vec3,
    px_angle: f32,
    eye: Vec3,
    slope: f32,
    size: (usize, usize),
}

/// The placed trees around the site.
fn stems(v: &View) -> Option<Vec<Stem>> {
    let load = |d: &str| CommunityField::load(&CommunityField::default_dir().join(d)).ok();
    let mut field = load("valley")?;
    field.merge(load("dive")?);
    let (lat, lon) = SITE;
    let ground = |la: f64, _: f64| 2500.0 + v.slope * (la - lat) * 111_000.0;
    let placed = place(&field, lat, lon, RADIUS_M, &ground);
    let (rlat, rlon) = (lat.to_radians(), lon.to_radians());
    let anchor = stw_planet_shape::geodetic_to_ecef(rlat, rlon, 2500.0);
    let enu = stw_planet_shape::ellipsoid::enu_basis(normal_from_geodetic(rlat, rlon)).transpose();
    Some(placed.iter().map(|t| (enu * (t.base - anchor), t.species, t.height_m, t.look)).collect())
}

/// The trees of a view as `set_frame` takes them.
fn scene(v: &View, stems: &[Stem]) -> Scene {
    let lib = library();
    let (w, h) = (v.size.0 as f64, v.size.1 as f64);
    // The eye stands on the slope.
    let eye = DVec3::new(v.eye.x as f64, v.eye.y as f64, v.eye.z as f64 + if v.eye.z < 100.0 { v.slope * v.eye.y as f64 } else { 0.0 });
    let eye = if v.name == "from 200 m" { DVec3::new(eye.x, eye.y, 10.0) } else { eye };
    let dir = |az: f64, el: f64| {
        let (a, e) = (az.to_radians(), el.to_radians());
        DVec3::new(a.sin() * e.cos(), a.cos() * e.cos(), e.sin())
    };
    let (fw, sun) = (dir(20.0, v.pitch), dir(220.0, 68.0));
    let right = fw.cross(DVec3::Z).normalize();
    let up = right.cross(fw);
    let ty = 25.0f64.to_radians().tan();
    let tx = ty * w / h;
    let planes = [fw * tx + right, fw * tx - right, fw * ty + up, fw * ty - up].map(|p| p.normalize());
    let px_angle = 2.0 * ty / h;
    let sr = sun.cross(DVec3::Z).normalize();
    let su = sun.cross(sr);
    let mut trees = Vec::new();
    for &(foot, species, height_m, look) in stems {
        let mut arch = species as usize * VARIANTS as usize + (look[0] % VARIANTS) as usize;
        let mut a = &lib[arch].arch;
        let mut scale = height_m / a.height_m;
        let rel = foot - eye;
        let h = height_m as f64;
        let ang = stw_procgen_core::rand01(look[2]) * std::f32::consts::TAU;
        let mut rot = Vec2::from_angle(ang);
        let seed = look[3];
        let mut bole = true;
        let mut leafy = true;
        if a.species == QUAKING_ASPEN {
            leafy = !dead_stem(seed, scale);
            let (keep, u) = (clone_keep(rel.length()), clone_rank(seed));
            if u >= keep {
                continue;
            }
            let wide = if u < CLONE_KEEP_MIN as f32 { 1.0 } else { (6.0 * (1.0 - u / keep)).clamp(0.05, 1.0) };
            rot *= wide * (2.407 * (h as f32).powf(-0.31)).clamp(0.9, 1.4);
            bole = rel.length() < BOLE_M[0] + (BOLE_M[1] - BOLE_M[0]) * f64::from((u * 97.0).fract());
            if !bole {
                arch = QUAKING_ASPEN as usize * VARIANTS as usize + arch % ASPEN_OPEN as usize;
                a = &lib[arch].arch;
                scale = h as f32 / a.height_m;
            }
        }
        let p = rel + DVec3::Z * 0.5 * h;
        let r = a.bound_r as f64 * scale as f64;
        let visible = planes.iter().all(|q| q.dot(p) >= -r);
        let rs = r + 3.0;
        let casts = p.dot(sr).abs().max(p.dot(su).abs()) <= 256.0 + rs && planes.iter().all(|q| q.dot(p) + 1024.0 * (-q.dot(sun)).max(0.0) >= -rs);
        let px = h / p.length().max(1e-3) / px_angle;
        if px < MIN_PX || !(visible || casts) {
            continue;
        }
        let lod = if px > LOD_PX[0] { 0 } else if px > LOD_PX[1] { 1 } else { 2 };
        trees.push(Shown { pos: rel.as_vec3(), scale, rot, arch, px: px as f32, dist: p.length() as f32, lod, bole, leafy, visible, casts, open: 1.0 });
    }
    // Near to far for the cover, then back.
    let mut order: Vec<usize> = (0..trees.len()).collect();
    order.sort_by(|&a, &b| trees[a].dist.total_cmp(&trees[b].dist));
    let mut cover = Cover::default();
    for i in order {
        let t = &trees[i];
        if !(t.visible && t.leafy && t.dist < COVER_M) {
            continue;
        }
        let a = &lib[t.arch].arch;
        let wide = t.rot.length();
        let open = cover.add(t.pos + Vec3::Z * a.crown_c.z * t.scale, a.crown_r.x * t.scale * wide, a.crown_r.z * t.scale, a.k_ext / t.scale);
        trees[i].open = open;
    }
    let view = Mat3::from_cols(right.as_vec3(), up.as_vec3(), fw.as_vec3()).transpose();
    Scene { lib, trees, planes_px: (view, 1.0 / px_angle as f32), sun: sun.as_vec3(), px_angle: px_angle as f32, eye: eye.as_vec3(), slope: v.slope as f32, size: v.size }
}

struct Counts {
    asked: f64,
    submitted: f64,
    raster: Raster,
}

/// Draws the trees of `sun` map or camera, in the order of the draws.
fn draw(s: &Scene, sun: bool, trial: Trial) -> Counts {
    let mut list: Vec<(&Shown, f32, usize)> = s
        .trees
        .iter()
        .filter(|t| t.leafy && if sun { t.casts } else { t.visible })
        .map(|t| {
            let c = &s.lib[t.arch];
            let k = asked(c, t, sun, trial);
            (t, k, leaf_level(c.leaves.len() as f32, (1.02 * k).max(9.0).min(c.leaves.len() as f32 * t.scale.min(1.0).powi(2) + 1.0)))
        })
        .collect();
    if trial.sorted {
        list.sort_by(|a, b| a.0.dist.total_cmp(&b.0.dist));
    }
    // One draw per crown and level, by the distance of its nearest tree.
    let mut near = std::collections::HashMap::new();
    for (t, _, l) in &list {
        let e = near.entry((t.arch, *l)).or_insert(f32::INFINITY);
        *e = t.pos.length_squared().min(*e);
    }
    list.sort_by_key(|(t, _, l)| (near[&(t.arch, *l)].max(1.0).log2() as i32, t.arch, *l));
    let mut r = if sun { Raster::new(2048, 2048, Vec3::ZERO) } else { Raster::new(s.size.0, s.size.1, Vec3::new(0.30, 0.42, 0.60)) };
    let (view, focal) = s.planes_px;
    let sr = s.sun.cross(Vec3::Z).normalize();
    let su = s.sun.cross(sr);
    let (mut asked, mut submitted) = (0.0, 0.0);
    for (t, k, l) in &list {
        let c = &s.lib[t.arch];
        asked += *k as f64;
        submitted += level_leaves(c.leaves.len() as u32, *l) as f64;
        leaves(s, t, *k, sun, trial.other, &mut |q, light| {
            let p = if sun {
                q.map(|v| Vec3::new((v.dot(sr) + 256.0) * 4.0, (v.dot(su) + 256.0) * 4.0, 1.0 + (v.dot(s.sun) + 1024.0) / 4096.0))
            } else {
                let c = q.map(|v| view * v);
                if c.iter().any(|v| v.z < 0.1) {
                    return;
                }
                c.map(|v| Vec3::new(s.size.0 as f32 * 0.5 + v.x / v.z * focal, s.size.1 as f32 * 0.5 - v.y / v.z * focal, 1.0 / v.z))
            };
            r.tri([p[0], p[1], p[2]], light);
            r.tri([p[0], p[2], p[3]], light);
        });
    }
    Counts { asked, submitted, raster: r }
}

fn report(label: &str, c: &Counts) {
    let r = &c.raster;
    let (cov, all) = (r.covered(), r.w * r.h);
    let layers: u64 = r.layers.iter().map(|&l| l as u64).sum();
    println!(
        "  {label}: leaves asked {:.0} k, run {:.0} k | triangles {:.0} k, no pixel {:.0}% | cover {:.2}% | layers per covered pixel {:.1} | pixels passing depth {:.2} per covered, blocks shaded {:.0} k ({:.1} shader runs per covered pixel)",
        c.asked / 1e3,
        c.submitted / 1e3,
        r.tris as f64 / 1e3,
        100.0 * r.empty as f64 / r.tris as f64,
        100.0 * cov as f64 / all as f64,
        layers as f64 / cov as f64,
        r.passed as f64 / cov as f64,
        r.quads as f64 / 1e3,
        4.0 * r.quads as f64 / cov as f64
    );
}

/// Mean light of the leaf pixels, and the difference of two images: mean, RMS per pixel, RMS of
/// 8 x 8 blocks, as shares of the mean light.
fn compare(label: &str, a: &Raster, b: &Raster) {
    let lum = |v: Vec3| v.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    let mean = |r: &Raster| r.light.iter().zip(&r.layers).filter(|(_, l)| **l > 0).map(|(v, _)| *v).sum::<Vec3>() / r.covered() as f32;
    let (ma, mb) = (mean(a), mean(b));
    let n = a.light.len() as f32;
    let m = a.light.iter().map(|v| lum(*v)).sum::<f32>() / n;
    let d: Vec<f32> = a.light.iter().zip(&b.light).map(|(x, y)| lum(*y) - lum(*x)).collect();
    let rms = (d.iter().map(|x| x * x).sum::<f32>() / n).sqrt();
    let mut blocks = 0.0;
    for y in 0..a.h / 8 {
        for x in 0..a.w / 8 {
            let s: f32 = (0..64).map(|i| d[(y * 8 + i / 8) * a.w + x * 8 + i % 8]).sum::<f32>() / 64.0;
            blocks += s * s;
        }
    }
    let blocks = (blocks / (a.h / 8 * (a.w / 8)) as f32).sqrt();
    println!("  {label}: leaf colour {ma:.4} to {mb:.4}, cover {:+.2}%, image mean {:+.2}%, RMS {:.1}%, RMS of 8 px blocks {:.2}%", 100.0 * (b.covered() as f32 / a.covered() as f32 - 1.0), 100.0 * d.iter().sum::<f32>() / n / m, 100.0 * rms / m, 100.0 * blocks / m);
}

/// The ground that shows between the leaves within 250 m: is it sunlit? (-1: no such ground.)
fn ground_light(s: &Scene, cam: &Raster, map: &Raster) -> Vec<f32> {
    let (view, focal) = s.planes_px;
    let back = view.transpose();
    let sr = s.sun.cross(Vec3::Z).normalize();
    let su = s.sun.cross(sr);
    let (w, h) = s.size;
    (0..w * h)
        .map(|i| {
            let d = back * Vec3::new((i % w) as f32 + 0.5 - w as f32 * 0.5, h as f32 * 0.5 - (i / w) as f32 - 0.5, focal) / focal;
            let t = (s.slope * s.eye.y - s.eye.z) / (d.z - s.slope * d.y);
            let p = d * t;
            let (x, y) = (((p.dot(sr) + 256.0) * 4.0) as i64, ((p.dot(su) + 256.0) * 4.0) as i64);
            if cam.layers[i] > 0 || t <= 0.0 || p.length() > 250.0 || x < 0 || y < 0 || x >= 2048 || y >= 2048 {
                return -1.0;
            }
            (map.depth[y as usize * 2048 + x as usize] <= 1.0 + (p.dot(s.sun) + 1024.3) / 4096.0) as u32 as f32
        })
        .collect()
}

fn compare_ground(label: &str, w: usize, a: &[f32], b: &[f32]) {
    let h = a.len() / w;
    let (mut n, mut la, mut lb, mut other) = (0.0f64, 0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b).filter(|(x, _)| **x >= 0.0) {
        n += 1.0;
        la += *x as f64;
        lb += *y as f64;
        other += (x != y) as u32 as f64;
    }
    let mut blocks = 0.0f64;
    for y in 0..h / 8 {
        for x in 0..w / 8 {
            let d: f32 = (0..64).map(|i| (y * 8 + i / 8) * w + x * 8 + i % 8).map(|i| b[i] - a[i]).sum();
            blocks += (d as f64 / 64.0).powi(2) * 64.0;
        }
    }
    println!("  ground, {label}: {:.1}% of the image, sunlit {:.2}% to {:.2}%, {:.2}% of its pixels change side, RMS of 8 px blocks {:.3}", 100.0 * n / a.len() as f64, 100.0 * la / n, 100.0 * lb / n, 100.0 * other / n, (blocks / n.max(1.0)).sqrt());
}

#[test]
#[ignore = "a measurement, about a minute"]
fn count() {
    use rayon::prelude::*;
    VIEWS.par_iter().for_each(|v| {
        let Some(all) = stems(v) else {
            println!("no ecology field");
            return;
        };
        let s = scene(v, &all);
        let n = |f: &dyn Fn(&&Shown) -> bool| s.trees.iter().filter(f).count();
        let bark = |sun: bool| s.trees.iter().filter(|t| t.bole && if sun { t.casts } else { t.visible }).map(|t| s.lib[t.arch].arch.bark[if sun { 2 } else { t.lod }].triangles()).sum::<usize>();
        let now = Trial { many: true, ..Trial::default() };
        let runs = [now, Trial { other: true, ..now }, Trial { sorted: true, many: false, ..now }, Trial { sorted: true, gain: 2.0, caster: true, many: false, ..now }, Trial { sorted: true, gain: 4.0, many: false, ..now }];
        let cam: Vec<Counts> = runs.par_iter().map(|t| draw(&s, false, *t)).collect();
        let sun: Vec<Counts> = [runs[0], runs[1], runs[3]].par_iter().map(|t| draw(&s, true, *t)).collect();
        // How much of the leaves belongs to crowns that end up with few pixels.
        let base = &cam[0];
        let list: Vec<&Shown> = s.trees.iter().filter(|t| t.leafy && t.visible).collect();
        let mut hid = [0.0f64; 9];
        for t in &list {
            hid[(leaf_step(t.open) / 12).min(8) as usize] += asked(&s.lib[t.arch], t, false, runs[0]) as f64;
        }
        let ring = |lo: f32, hi: f32| {
            let l: Vec<&&Shown> = list.iter().filter(|t| t.dist >= lo && t.dist < hi).collect();
            (l.len(), (l.iter().map(|t| asked(&s.lib[t.arch], t, false, runs[0]) as f64).sum::<f64>() / 1e3) as u64)
        };
        println!("== {}: stems in view {} (dead {}), casting {}, wood triangles {} k in view, {} k in the sun map", v.name, n(&|t| t.visible), n(&|t| t.visible && !t.leafy), n(&|t| t.casts), bark(false) / 1000, bark(true) / 1000);
        println!("  crowns and thousand leaves by distance <30 <60 <120 <230 <550 <3000 m: {:?}", [ring(0.0, 30.0), ring(30.0, 60.0), ring(60.0, 120.0), ring(120.0, 230.0), ring(230.0, 550.0), ring(550.0, 9e9)]);
        println!("  thousand leaves by share kept (steps of 12): {:.0?}", hid.map(|x| x / 1e3));
        report("camera, now", base);
        report("camera, 8 leaves at least", &cam[2]);
        report("camera, and gain 4", &cam[4]);
        report("camera, and gain 2", &cam[3]);
        report("sun map, now", &sun[0]);
        report("sun map, cover", &sun[2]);
        compare("noise (other leaves)", &base.raster, &cam[1].raster);
        compare("8 leaves at least", &base.raster, &cam[2].raster);
        compare("and gain 4", &base.raster, &cam[4].raster);
        compare("and gain 2", &base.raster, &cam[3].raster);
        // The same open ground in all three, so that only the map differs.
        let lit = [0, 1, 2].map(|i| ground_light(&s, &base.raster, &sun[i].raster));
        compare_ground("noise", s.size.0, &lit[0], &lit[1]);
        compare_ground("cover", s.size.0, &lit[0], &lit[2]);
    });
}

/// Fewer leaves on hidden crowns must keep the picture: leaf area, cover and mean colour.
#[test]
fn hidden_crowns_keep_leaf_area_cover_and_colour() {
    let hash = |a: u32, b: u32| stw_procgen_core::rand01((a * 97 + b).wrapping_mul(0x9e37_79b9) ^ (a * 97 + b).wrapping_mul(0x846c_a68b).rotate_left(13));
    // A closed grove: a stem every 3.2 m, 9 to 16 m tall, 110 m around the eye.
    let grove: Vec<Stem> = (0..70 * 70u32)
        .map(|i| {
            let at = |k: u32, c: u32| (c as f64 - 34.7 + 0.8 * (hash(i, k) as f64 - 0.5)) * 3.2;
            let seed = (hash(i, 5) * 65_536.0) as u32;
            (DVec3::new(at(1, i % 70), at(2, i / 70), 0.0), QUAKING_ASPEN, 9.0 + 7.0 * hash(i, 3), [ASPEN_OPEN + i % 3, 0, (hash(i, 4) * 4e9) as u32, seed])
        })
        .collect();
    let s = scene(&View { name: "grove", eye: Vec3::new(0.0, 0.0, 1.7), pitch: 6.0, slope: 0.0, size: (640, 360) }, &grove);
    // The leaves drawn hold the crown's leaf area at every step.
    for t in s.trees.iter().filter(|t| t.leafy && t.visible).step_by(37) {
        let c = &s.lib[t.arch];
        let full = c.leaves.len() as f32 * t.scale.min(1.0).powi(2);
        for step in [0, 20, 50, 96] {
            let k = (asked(c, t, false, Trial::default()) * leaf_share(step)).clamp(ASPEN_FEWEST.min(full), full);
            let band = (0.2 * k).min(full - k);
            let held: f32 = (0..k.ceil() as u32).map(|r| ((k - r as f32) / band.max(1e-3)).clamp(0.0, 1.0).powi(2)).sum::<f32>() * full / (k - band * 2.0 / 3.0);
            assert!((held / full - 1.0).abs() < 0.04, "{held} of {full} at {k}");
        }
    }
    let old = Trial { sorted: true, many: true, ..Trial::default() };
    let new = Trial { many: false, gain: crate::cover::GAIN, ..old };
    let (now, cut) = (draw(&s, false, old), draw(&s, false, new));
    report("all leaves", &now);
    report("fewer on hidden crowns", &cut);
    compare("cover", &now.raster, &cut.raster);
    // Past 40 m most crowns stand behind others.
    let far = |trial: Trial| s.trees.iter().filter(|t| t.leafy && t.visible && t.dist > 40.0).map(|t| asked(&s.lib[t.arch], t, false, trial)).sum::<f32>();
    assert!(far(new) < 0.75 * far(old), "{} of {}", far(new), far(old));
    assert!((cut.raster.covered() as f32 / now.raster.covered() as f32 - 1.0).abs() < 0.01);
    let mean = |r: &Raster| r.light.iter().zip(&r.layers).filter(|(_, l)| **l > 0).map(|(v, _)| *v).sum::<Vec3>() / r.covered() as f32;
    let (a, b) = (mean(&now.raster), mean(&cut.raster));
    assert!(((b - a) / a).abs().max_element() < 0.02, "{a} {b}");
}
