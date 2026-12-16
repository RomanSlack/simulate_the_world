//! Scene for S11: height field (mirror of common.wgsl), camera path, terrain page clipmap,
//! tree tiles and prototypes, grass disc rows. All discrete decisions use integers or the
//! CPU's f64 camera.

use glam::DVec3;

pub const UNITS_PER_M: f64 = 128.0; // lattice unit 1/128 m
pub const PAGE_QUADS: i64 = 64; // 64 x 64 quads = 64 clusters of 128 triangles
pub const PAGE_VERTS: u32 = 65 * 65;
pub const PAGE_TRIS: u32 = 64 * 64 * 2;
pub const MAX_LEVEL: i32 = 13; // quad 64 m, page 4 km, clipmap half-width 16 km
pub const TILE_M: f64 = 64.0;
pub const TILE_CELLS: i64 = 18; // 3.556 m candidate cells, 0.079 per m^2 before the cover mask
pub const PER_TILE: usize = (TILE_CELLS * TILE_CELLS) as usize;
pub const TREE_RANGE: f64 = 1500.0;
pub const LOD_DIST: [f64; 2] = [150.0, 500.0];
pub const GRASS_RANGE: f64 = 20.0;
pub const BLADE_CELL_M: f64 = 4.0 / UNITS_PER_M;

// ---------------------------------------------------------------- height field (f32 mirror)

fn pcg2d(v: [u32; 2]) -> [u32; 2] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(1_664_525));
    v[1] = v[1].wrapping_add(v[0].wrapping_mul(1_664_525));
    v = v.map(|x| x ^ (x >> 16));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(1_664_525));
    v[1] = v[1].wrapping_add(v[0].wrapping_mul(1_664_525));
    v.map(|x| x ^ (x >> 16))
}

pub fn pcg3d(v: [u32; 3]) -> [u32; 3] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v = v.map(|x| x ^ (x >> 16));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[2]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v
}

pub fn u01(h: u32) -> f32 {
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

fn grad8(h: u32) -> [f32; 2] {
    const S: f32 = 0.707_106_78;
    match h & 7 {
        0 => [1.0, 0.0],
        1 => [-1.0, 0.0],
        2 => [0.0, 1.0],
        3 => [0.0, -1.0],
        4 => [S, S],
        5 => [-S, S],
        6 => [S, -S],
        _ => [-S, -S],
    }
}

fn corner(cx: i32, cy: i32, k: u32) -> [f32; 2] {
    let h = pcg2d([(cx as u32) ^ k.wrapping_mul(0x9E37_79B9), (cy as u32).wrapping_add(k.wrapping_mul(0x85EB_CA6B))]);
    grad8(h[0])
}

fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn gnoise(ix: i32, iy: i32, fx: f32, fy: f32, k: u32) -> f32 {
    let cx = ix >> k;
    let cy = iy >> k;
    let inv = 1.0 / (1u32 << k) as f32;
    let sx = (ix.wrapping_sub(cx << k) as f32 + fx) * inv;
    let sy = (iy.wrapping_sub(cy << k) as f32 + fy) * inv;
    let g00 = corner(cx, cy, k);
    let g10 = corner(cx + 1, cy, k);
    let g01 = corner(cx, cy + 1, k);
    let g11 = corner(cx + 1, cy + 1, k);
    let n00 = g00[0] * sx + g00[1] * sy;
    let n10 = g10[0] * (sx - 1.0) + g10[1] * sy;
    let n01 = g01[0] * sx + g01[1] * (sy - 1.0);
    let n11 = g11[0] * (sx - 1.0) + g11[1] * (sy - 1.0);
    let u = fade(sx);
    let v = fade(sy);
    let a = n00 + (n10 - n00) * u;
    let b = n01 + (n11 - n01) * u;
    a + (b - a) * v
}

fn height_octaves(ix: i32, iy: i32, fx: f32, fy: f32, kmin: u32) -> f32 {
    let mut h = 0.0f32;
    for k in kmin..=20u32 {
        let lambda = (1u32 << k) as f32 * (1.0 / 128.0);
        let a = if k >= 16 { 0.12 } else { 0.05 };
        h += lambda * a * gnoise(ix, iy, fx, fy, k);
    }
    h
}

fn split_units(x_m: f64) -> (i32, f32) {
    let u = x_m * UNITS_PER_M;
    let i = u.floor();
    (i as i64 as i32, (u - i) as f32)
}

/// Terrain height (m) at scene position (x, y) in metres.
pub fn height(x: f64, y: f64) -> f64 {
    let (ix, fx) = split_units(x);
    let (iy, fy) = split_units(y);
    height_octaves(ix, iy, fx, fy, 5) as f64
}

/// Height without octaves shorter than 64 m (camera altitude reference at 447 m/s).
pub fn height_low(x: f64, y: f64) -> f64 {
    let (ix, fx) = split_units(x);
    let (iy, fy) = split_units(y);
    height_octaves(ix, iy, fx, fy, 13) as f64
}

// ---------------------------------------------------------------- camera path

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub pos: DVec3,
    pub heading_deg: f64, // clockwise from north
    pub pitch_deg: f64,
    pub segment: &'static str,
    pub time_s: f64,
}

impl Camera {
    pub fn forward(&self) -> DVec3 {
        let (h, p) = (self.heading_deg.to_radians(), self.pitch_deg.to_radians());
        DVec3::new(h.sin() * p.cos(), h.cos() * p.cos(), p.sin())
    }
    pub fn agl(&self) -> f64 {
        (self.pos.z - height(self.pos.x, self.pos.y)).max(0.1)
    }
}

pub const SUN_ELEV_DEG: f64 = 25.0;
pub const SUN_AZ_DEG: f64 = 135.0;

pub fn sun_dir() -> DVec3 {
    let (a, e) = (SUN_AZ_DEG.to_radians(), SUN_ELEV_DEG.to_radians());
    DVec3::new(a.sin() * e.cos(), a.cos() * e.cos(), e.sin())
}

/// Landing target: a sunlit clearing (nearest tree 34 m, slope 10 deg) with a tree edge 25 to
/// 45 m toward the sun (found by `find_land`). The first choice, (310, -140), was under canopy.
pub const LAND: [f64; 2] = [-737.5, -987.5];
pub const SEG_FRAMES: [(&str, u32); 4] = [("landing", 600), ("grass-sun", 200), ("grass-away", 200), ("stress", 1000)];
pub const DT: f64 = 0.01; // 100 frames per second of sim time

/// Camera for global frame index `f` (0..2000).
pub fn camera(f: u32) -> Camera {
    let t = f as f64 * DT;
    let land_ground = height(LAND[0], LAND[1]);
    let heading_land: f64 = 45.0; // sun on the right, shadows fall left across the view
    let fwd_xy = |hd: f64| (hd.to_radians().sin(), hd.to_radians().cos());
    if f < 600 {
        let s = f as f64 / 599.0;
        let agl = 1000.0 * (1.7f64 / 1000.0).powf(s);
        let back = 1.2 * (agl - 1.7);
        let (fx, fy) = fwd_xy(heading_land);
        let x = LAND[0] - fx * back;
        let y = LAND[1] - fy * back;
        let z = height(x, y).max(land_ground) + agl;
        let pitch = -40.0 + 25.0 * s;
        Camera { pos: DVec3::new(x, y, z), heading_deg: heading_land, pitch_deg: pitch, segment: "landing", time_s: t }
    } else if f < 1000 {
        let x = LAND[0];
        let y = LAND[1];
        let z = height(x, y) + 1.7;
        let (seg, hd, pitch) = if f < 800 { ("grass-sun", SUN_AZ_DEG, -12.0) } else { ("grass-away", SUN_AZ_DEG + 180.0, -20.0) };
        Camera { pos: DVec3::new(x, y, z), heading_deg: hd, pitch_deg: pitch, segment: seg, time_s: t }
    } else {
        let s = (f - 1000) as f64 * DT;
        let x = 0.0;
        let y = 2235.2 - 447.04 * s;
        let z = height_low(x, y) + 100.0;
        Camera { pos: DVec3::new(x, y, z), heading_deg: 180.0, pitch_deg: -15.0, segment: "stress", time_s: t }
    }
}

pub fn total_frames() -> u32 {
    SEG_FRAMES.iter().map(|s| s.1).sum()
}

// ---------------------------------------------------------------- terrain clipmap pages

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PageKey {
    pub level: i32,
    pub px: i64,
    pub py: i64,
}

impl PageKey {
    pub fn step_units(&self) -> i64 {
        1i64 << self.level
    }
    pub fn size_m(&self) -> f64 {
        (PAGE_QUADS * self.step_units()) as f64 / UNITS_PER_M
    }
    pub fn origin_units(&self) -> (i64, i64) {
        let s = PAGE_QUADS * self.step_units();
        (self.px * s, self.py * s)
    }
    pub fn origin_m(&self) -> (f64, f64) {
        let (x, y) = self.origin_units();
        (x as f64 / UNITS_PER_M, y as f64 / UNITS_PER_M)
    }
}

/// Finest level for a camera at `agl` m: quads at most 4 px (0.0039 rad) at distance agl.
pub fn finest_level(agl: f64) -> i32 {
    let s = 0.0039 * agl.max(1.0) * UNITS_PER_M;
    (s.log2().floor() as i32).clamp(0, MAX_LEVEL)
}

/// The clipmap: per level an 8 x 8 page square around the camera (snapped to 2 pages),
/// minus the 4 x 4 block covered by the next finer level.
pub fn desired_pages(cam: DVec3, agl: f64) -> Vec<PageKey> {
    let lmin = finest_level(agl);
    let mut out = Vec::new();
    let center = |l: i32| -> (i64, i64) {
        let p = (PAGE_QUADS << l) as f64 / UNITS_PER_M;
        (2 * (cam.x / (2.0 * p)).round() as i64, 2 * (cam.y / (2.0 * p)).round() as i64)
    };
    for l in lmin..=MAX_LEVEL {
        let (cx, cy) = center(l);
        let hole = if l > lmin {
            let (hx, hy) = center(l - 1);
            Some((hx / 2 - 2, hy / 2 - 2))
        } else {
            None
        };
        for py in cy - 4..cy + 4 {
            for px in cx - 4..cx + 4 {
                if let Some((hx, hy)) = hole {
                    if px >= hx && px < hx + 4 && py >= hy && py < hy + 4 {
                        continue;
                    }
                }
                out.push(PageKey { level: l, px, py });
            }
        }
    }
    out
}

/// Shared index buffer of one page (u16, 64 x 64 quads).
pub fn page_indices() -> Vec<u16> {
    let mut v = Vec::with_capacity(64 * 64 * 6);
    for j in 0..64u16 {
        for i in 0..64u16 {
            let a = j * 65 + i;
            v.extend_from_slice(&[a, a + 1, a + 65, a + 1, a + 66, a + 65]);
        }
    }
    v
}

// ---------------------------------------------------------------- trees

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileKey {
    pub tx: i64,
    pub ty: i64,
}

impl TileKey {
    pub fn center(&self) -> (f64, f64) {
        ((self.tx as f64 + 0.5) * TILE_M, (self.ty as f64 + 0.5) * TILE_M)
    }
}

pub fn desired_tiles(cam: DVec3) -> Vec<TileKey> {
    let r = TREE_RANGE + TILE_M;
    let (x0, x1) = (((cam.x - r) / TILE_M).floor() as i64, ((cam.x + r) / TILE_M).floor() as i64);
    let (y0, y1) = (((cam.y - r) / TILE_M).floor() as i64, ((cam.y + r) / TILE_M).floor() as i64);
    let mut out = Vec::new();
    for ty in y0..=y1 {
        for tx in x0..=x1 {
            let k = TileKey { tx, ty };
            let (cx, cy) = k.center();
            if ((cx - cam.x).powi(2) + (cy - cam.y).powi(2)).sqrt() <= TREE_RANGE + 0.71 * TILE_M {
                out.push(k);
            }
        }
    }
    out
}

/// LOD of a tile from the f64 camera distance to its centre: 0, 1, 2, or 3 (no trees).
pub fn tile_lod(k: TileKey, cam: DVec3, center_z: f64) -> u32 {
    let (cx, cy) = k.center();
    let d = DVec3::new(cx, cy, center_z).distance(cam);
    if ((cx - cam.x).powi(2) + (cy - cam.y).powi(2)).sqrt() > TREE_RANGE {
        3
    } else if d < LOD_DIST[0] {
        0
    } else if d < LOD_DIST[1] {
        1
    } else {
        2
    }
}

/// Forest cover: low-frequency noise > 0 (about half the land), CPU only.
fn cover(x: f64, y: f64) -> bool {
    let (ix, fx) = split_units(x);
    let (iy, fy) = split_units(y);
    let n = gnoise(ix, iy, fx, fy, 17) + 0.5 * gnoise(ix, iy, fx, fy, 15);
    n > 0.0
}

/// Trees of a tile: per slot [x, y, z_base, height] and [cos yaw, sin yaw, 0, 0]; height 0 = empty.
pub fn tile_trees(k: TileKey) -> (Vec<[f32; 8]>, u32) {
    let cell = TILE_M / TILE_CELLS as f64;
    let mut out = vec![[0.0f32; 8]; PER_TILE];
    let mut n = 0;
    for j in 0..TILE_CELLS {
        for i in 0..TILE_CELLS {
            let gx = k.tx * TILE_CELLS + i;
            let gy = k.ty * TILE_CELLS + j;
            let h = pcg3d([gx as u32, gy as u32, 0x7EE5]);
            let x = (gx as f64 + u01(h[0]) as f64) * cell;
            let y = (gy as f64 + u01(h[1]) as f64) * cell;
            if !cover(x, y) {
                continue;
            }
            let h2 = pcg3d([h[2], h[0] ^ 0x1234_5678, h[1]]);
            let tall = 15.0 + 10.0 * u01(h2[0]) as f64;
            let yaw = std::f64::consts::TAU * u01(h2[1]) as f64;
            let z = height(x, y) - 0.5;
            out[(j * TILE_CELLS + i) as usize] =
                [x as f32, y as f32, z as f32, tall as f32, yaw.cos() as f32, yaw.sin() as f32, 0.0, 0.0];
            n += 1;
        }
    }
    (out, n)
}

/// Fir prototypes at unit height (scaled by tree height per instance). Returns per LOD
/// (vertices, indices). LOD0: 512 triangles (4 clusters), LOD1: 128 (1 cluster), LOD2: 24.
pub fn tree_prototypes() -> Vec<(Vec<[f32; 3]>, Vec<u32>)> {
    let mut lods = Vec::new();
    // (trunk sides, whorls, cards per whorl, card width); LOD2 is a cone instead of cards.
    for (sides, whorls, cards, cw) in [(8u32, 20u32, 12u32, 0.045f32), (4, 10, 6, 0.07)] {
        let mut v: Vec<[f32; 3]> = Vec::new();
        let mut ix: Vec<u32> = Vec::new();
        // Trunk: one band from 0 to 0.85, radius 0.012 -> 0.003 (of height).
        let base = v.len() as u32;
        for s in 0..sides {
            let a = std::f32::consts::TAU * s as f32 / sides as f32;
            v.push([0.012 * a.cos(), 0.012 * a.sin(), 0.0]);
            v.push([0.003 * a.cos(), 0.003 * a.sin(), 0.85]);
        }
        for s in 0..sides {
            let (a0, a1) = (base + 2 * s, base + 2 * ((s + 1) % sides));
            ix.extend_from_slice(&[a0, a1, a0 + 1, a1, a1 + 1, a0 + 1]);
        }
        // Crown: whorls of drooping needle-clump cards from the stem outward.
        for w in 0..whorls {
            let t = w as f32 / (whorls - 1) as f32; // 0 bottom, 1 top
            let z = 0.18 + 0.78 * t;
            let r = 0.22 * (1.0 - t) + 0.02;
            for c in 0..cards {
                let a = std::f32::consts::TAU * (c as f32 + 0.5 * (w % 2) as f32) / cards as f32;
                let (ca, sa) = (a.cos(), a.sin());
                let (px, py) = (-sa * cw * 0.5, ca * cw * 0.5);
                let b = v.len() as u32;
                v.push([px * 0.3, py * 0.3, z + 0.01]);
                v.push([-px * 0.3, -py * 0.3, z + 0.01]);
                v.push([ca * r + px, sa * r + py, z - 0.35 * r]);
                v.push([ca * r - px, sa * r - py, z - 0.35 * r]);
                ix.extend_from_slice(&[b, b + 1, b + 2, b + 1, b + 3, b + 2]);
            }
        }
        lods.push((v, ix));
    }
    // LOD2: trunk (4 sides = 8 triangles) + cone of 8 sides (8) + base cap (8) = 24 triangles.
    let mut v: Vec<[f32; 3]> = Vec::new();
    let mut ix: Vec<u32> = Vec::new();
    for s in 0..4u32 {
        let a = std::f32::consts::TAU * s as f32 / 4.0;
        v.push([0.012 * a.cos(), 0.012 * a.sin(), 0.0]);
        v.push([0.012 * a.cos(), 0.012 * a.sin(), 0.2]);
    }
    for s in 0..4u32 {
        let (a0, a1) = (2 * s, 2 * ((s + 1) % 4));
        ix.extend_from_slice(&[a0, a1, a0 + 1, a1, a1 + 1, a0 + 1]);
    }
    let apex = v.len() as u32;
    v.push([0.0, 0.0, 1.0]);
    let center = v.len() as u32;
    v.push([0.0, 0.0, 0.16]);
    let ring = v.len() as u32;
    for s in 0..8u32 {
        let a = std::f32::consts::TAU * s as f32 / 8.0;
        v.push([0.2 * a.cos(), 0.2 * a.sin(), 0.16]);
    }
    for s in 0..8u32 {
        let (r0, r1) = (ring + s, ring + (s + 1) % 8);
        ix.extend_from_slice(&[r0, r1, apex, r1, r0, center]);
    }
    lods.push((v, ix));
    lods
}

// ---------------------------------------------------------------- grass

/// Rows of blade cells in the disc of radius `r` m around the camera blade cell:
/// [start index, dy, dx start, length]. Returns (rows, blade count).
pub fn grass_rows(r: f64) -> (Vec<[i32; 4]>, u32) {
    let n = (r / BLADE_CELL_M).floor() as i32;
    let mut rows = Vec::new();
    let mut start = 0i32;
    if n <= 0 {
        return (vec![[0, 0, 0, 0]], 0);
    }
    for dy in -n..=n {
        let w = (((n * n - dy * dy) as f64).sqrt()).floor() as i32;
        rows.push([start, dy, -w, 2 * w + 1]);
        start += 2 * w + 1;
    }
    (rows, start as u32)
}

pub fn max_blades() -> u32 {
    grass_rows(GRASS_RANGE).1
}

pub fn grass_indices(blades: u32) -> Vec<u32> {
    let mut v = Vec::with_capacity(blades as usize * 15);
    for b in 0..blades {
        let o = b * 7;
        v.extend_from_slice(&[o, o + 1, o + 2, o + 1, o + 3, o + 2, o + 2, o + 3, o + 4, o + 3, o + 5, o + 4, o + 4, o + 5, o + 6]);
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Search for LAND: a sunlit clearing (no tree within 20 m) with a tree edge 25 to 45 m
    /// toward the sun, so tree shadows reach the grass in the grass-sun view.
    /// `cargo test --release find_land -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn find_land() {
        let mut trees = Vec::new();
        for ty in -20..20 {
            for tx in -20..20 {
                for t in tile_trees(TileKey { tx, ty }).0 {
                    if t[3] > 0.0 {
                        trees.push((t[0] as f64, t[1] as f64, t[3] as f64));
                    }
                }
            }
        }
        let sun = sun_dir();
        let saz = sun.x.atan2(sun.y);
        let mut found = 0;
        for j in 0..240 {
            for i in 0..240 {
                let (x, y) = (-1000.0 + 5.0 * i as f64 + 2.5, -1000.0 + 5.0 * j as f64 + 2.5);
                let mut near = f64::MAX;
                let mut edge = false;
                for &(tx, ty, _) in &trees {
                    let d = ((tx - x).powi(2) + (ty - y).powi(2)).sqrt();
                    near = near.min(d);
                    let az = (tx - x).atan2(ty - y);
                    let daz = (az - saz + 3.0 * std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
                    if (25.0..45.0).contains(&d) && daz.abs() < 0.5 {
                        edge = true;
                    }
                }
                if near < 20.0 || !edge {
                    continue;
                }
                let z0 = height(x, y);
                let slope = ((height(x + 1.0, y) - height(x - 1.0, y)).hypot(height(x, y + 1.0) - height(x, y - 1.0)) / 2.0).atan().to_degrees();
                let mut lit = true;
                let mut s = 2.0;
                while s < 2000.0 {
                    let p = DVec3::new(x, y, z0 + 0.3) + sun * s;
                    if height(p.x, p.y) > p.z {
                        lit = false;
                        break;
                    }
                    s *= 1.05;
                }
                if lit && slope < 15.0 {
                    println!("candidate {x} {y} slope {slope:.1} nearest tree {near:.1} m");
                    found += 1;
                    if found > 15 {
                        return;
                    }
                }
            }
        }
    }
    #[test]
    fn clipmap_hole_inside_ring() {
        for &(x, y, agl) in &[(0.0, 0.0, 1.7), (123.4, -987.6, 1.7), (0.0, 2000.0, 100.0), (300.0, -100.0, 1000.0)] {
            let pages = desired_pages(DVec3::new(x, y, 0.0), agl);
            let l0 = finest_level(agl);
            let n = (MAX_LEVEL - l0) as usize;
            assert_eq!(pages.len(), 64 + 48 * n, "at {x},{y}");
        }
    }
}
