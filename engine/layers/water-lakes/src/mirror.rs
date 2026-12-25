//! What a lake reflects outside the frame (ADR 0099): a panorama of the generated terrain
//! seen from one water point, built on a worker thread from the same height and albedo pages
//! the terrain draws. Per direction (azimuth, elevation) it stores the first surface hit:
//! albedo, distance, normal and sun visibility, never a finished colour, so the shader
//! relights it every frame and corrects parallax for each water pixel by the distance.
//! The screen's own pixels win wherever the mirrored ray lands inside the frame.

use rayon::prelude::*;
use stw_planet_shape::normal_from_geodetic;
use stw_terrain::Terrain;

/// Azimuth columns (north, clockwise) and elevation rows (row centre v: elevation v^2 x MAX_EL).
pub const COLS: usize = 2048;
pub const ROWS: usize = 384;
/// Highest elevation stored (rad): above it the ray sees sky.
pub const MAX_EL: f64 = 1.25;
/// March range (m) and step share of the distance.
const RANGE_M: f64 = 45_000.0;
const STEP: f64 = 0.0075;
/// Sun visibility is marched on every 4th texel and interpolated.
const SUN_STRIDE: usize = 4;
const R_M: f64 = 6_371_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    /// Geodetic, radians, and the water level (m, ellipsoidal).
    pub lat: f64,
    pub lon: f64,
    pub level: f64,
}

#[derive(Clone, Copy, Default)]
struct Hit {
    /// Horizontal distance, 0 for sky.
    d: f64,
    albedo: [f32; 3],
    /// East, north.
    n: [f32; 2],
}

fn page_level(cell_m: f64) -> u8 {
    (10_007_543.0 / cell_m).log2().round().clamp(10.0, 21.0) as u8
}

impl Anchor {
    /// (lat, lon) in degrees at `d` m along the direction (east, north).
    fn at(&self, e: f64, n: f64) -> (f64, f64) {
        ((self.lat + n / R_M).to_degrees(), (self.lon + e / (R_M * self.lat.cos())).to_degrees())
    }

    fn height(&self, t: &Terrain, e: f64, n: f64, level: u8) -> (f64, glam::DVec3) {
        let (la, lo) = self.at(e, n);
        let (h, nn) = t.height_at(la, lo, level);
        // Earth curvature with standard refraction (k = 0.13).
        (h - self.level - (e * e + n * n) * 0.87 / (2.0 * R_M), nn)
    }
}

pub fn row_elevation(v: f64) -> f64 {
    v * v * MAX_EL
}

fn elevation_row(el: f64) -> f64 {
    (el.max(0.0) / MAX_EL).min(1.0).sqrt() * ROWS as f64 - 0.5
}

fn column(t: &Terrain, a: &Anchor, az: f64) -> Vec<Hit> {
    let (s, c) = az.sin_cos();
    let up = normal_from_geodetic(a.lat, a.lon);
    let east = glam::DVec3::new(-a.lon.sin(), a.lon.cos(), 0.0);
    let north = up.cross(east);
    let mut out = vec![Hit::default(); ROWS];
    let mut next = 0usize; // first row still open
    let (mut d, mut prev) = (2.0f64, (2.0f64, 0.0f64));
    while d < RANGE_M && next < ROWS {
        let level = page_level((d * 0.004).max(0.6));
        let (z, nn) = a.height(t, d * s, d * c, level);
        let el = z.atan2(d);
        let top = elevation_row(el);
        if el > 0.0 && top >= next as f64 {
            let (la, lo) = a.at(d * s, d * c);
            let g = normal_from_geodetic(la.to_radians(), lo.to_radians());
            let albedo = t.albedo.as_ref().and_then(|x| x.at_normal(g, level.min(20))).filter(|x| x.1 > 0.05).map_or([0.12, 0.13, 0.09], |x| x.0);
            let last = (top.floor() as usize).min(ROWS - 1);
            for (r, h) in out.iter_mut().enumerate().take(last + 1).skip(next) {
                // Interpolate the crossing between the two samples of this step.
                let e = row_elevation((r as f64 + 0.5) / ROWS as f64);
                let f = if el > prev.1 { ((e - prev.1) / (el - prev.1)).clamp(0.0, 1.0) } else { 1.0 };
                *h = Hit { d: prev.0 + f * (d - prev.0), albedo, n: [nn.dot(east) as f32, nn.dot(north) as f32] };
            }
            next = last + 1;
        }
        prev = (d, el);
        d += (d * STEP).max(0.8);
    }
    out
}

/// Visible share of the sun at a hit point (soft over about 2 degrees).
fn sun_at(t: &Terrain, a: &Anchor, az: f64, d: f64, el: f64, sun: [f64; 3]) -> f32 {
    if sun[2] <= 0.0 {
        return 0.0;
    }
    let (e0, n0, z0) = (d * az.sin(), d * az.cos(), d * el.tan());
    let mut vis = 1.0f64;
    let mut s = (d * 0.01).max(6.0);
    while s < 9_000.0 && vis > 0.0 {
        let (z, _) = a.height(t, e0 + sun[0] * s, n0 + sun[1] * s, page_level((s * 0.06).max(d * 0.01).max(2.0)));
        vis = vis.min((z0 + sun[2] * s - z) / (0.035 * s) + 0.5);
        s *= 1.3;
    }
    vis.clamp(0.0, 1.0) as f32
}

/// IEEE half from f32 (values well inside the range). Subnormals matter: 1 / distance falls
/// below the smallest normal half at 16.4 km, and flushing it turned those mountains into sky.
pub fn half(x: f32) -> u16 {
    let b = x.to_bits();
    let sign = ((b >> 16) & 0x8000) as u16;
    let e = ((b >> 23) & 0xff) as i32 - 112;
    if e > 0 {
        sign | (((e as u32) << 10) | ((b >> 13) & 0x3ff)) as u16
    } else if e > -11 {
        sign | (((b & 0x7f_ffff) | 0x80_0000) >> (14 - e)) as u16
    } else {
        sign
    }
}

/// Two rgba16f layers, row 0 at the horizon: (albedo x cover, cover / distance) and
/// (normal east, north, sun visibility, cover), all premultiplied by cover.
/// `sun`: unit vector to the sun (east, north, up) at the anchor.
pub fn build(t: &Terrain, a: &Anchor, sun: [f64; 3]) -> Vec<u16> {
    let az = |x: usize| (x as f64 + 0.5) / COLS as f64 * std::f64::consts::TAU;
    let cols: Vec<Vec<Hit>> = (0..COLS).into_par_iter().map(|x| column(t, a, az(x))).collect();
    let (sw, sh) = (COLS / SUN_STRIDE, ROWS / SUN_STRIDE);
    let vis: Vec<f32> = (0..sw * sh)
        .into_par_iter()
        .map(|i| {
            let (x, y) = (i % sw * SUN_STRIDE + SUN_STRIDE / 2, i / sw * SUN_STRIDE + SUN_STRIDE / 2);
            let h = cols[x][y];
            if h.d == 0.0 { 1.0 } else { sun_at(t, a, az(x), h.d, row_elevation((y as f64 + 0.5) / ROWS as f64), sun) }
        })
        .collect();
    let sun_vis = |x: usize, y: usize| {
        let fx = (x as f32 + 0.5) / SUN_STRIDE as f32 - 0.5;
        let fy = ((y as f32 + 0.5) / SUN_STRIDE as f32 - 0.5).clamp(0.0, sh as f32 - 1.001);
        let (x0, y0) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0, fy - y0);
        let at = |i: i32, j: usize| vis[j.min(sh - 1) * sw + i.rem_euclid(sw as i32) as usize];
        let row = |j: usize| at(x0 as i32, j) * (1.0 - tx) + at(x0 as i32 + 1, j) * tx;
        row(y0 as usize) * (1.0 - ty) + row(y0 as usize + 1) * ty
    };
    let mut out = vec![0u16; COLS * ROWS * 8];
    let (l0, l1) = out.split_at_mut(COLS * ROWS * 4);
    for y in 0..ROWS {
        for (x, col) in cols.iter().enumerate() {
            let h = &col[y];
            if h.d > 0.0 {
                let o = (y * COLS + x) * 4;
                for c in 0..3 {
                    l0[o + c] = half(h.albedo[c]);
                }
                l0[o + 3] = half((1.0 / h.d) as f32);
                l1[o..o + 4].copy_from_slice(&[half(h.n[0]), half(h.n[1]), half(sun_vis(x, y)), half(1.0)]);
            }
        }
    }
    out
}

/// Per column of `build`'s texels: (v of the skyline, 1 / distance there, 0, 0), zeros where the
/// column is open to the sea. Every row below the highest hit is covered, so that row is enough.
pub fn skyline(texels: &[u16]) -> Vec<u16> {
    let n = COLS * ROWS * 4;
    let mut out = vec![0u16; COLS * 4];
    for (x, o) in out.chunks_exact_mut(4).enumerate() {
        if let Some(r) = (0..ROWS).rev().find(|r| texels[n + (r * COLS + x) * 4 + 3] != 0) {
            o[0] = half((r + 1) as f32 / ROWS as f32);
            o[1] = texels[(r * COLS + x) * 4 + 3];
        }
    }
    out
}

/// Shore map: `SHORE_N`^2 cells of `SHORE_CELL_M` centred on the anchor.
pub const SHORE_N: usize = 512;
pub const SHORE_CELL_M: f64 = 1.25;

/// Distance (m) from each water cell to the drawn shoreline, 0 on land, row 0 south. The
/// regional raster's cells are 93 m, wider than a tarn's whole shallow shelf.
pub fn shore(t: &Terrain, a: &Anchor) -> Vec<f32> {
    let n = SHORE_N;
    let at = |i: usize| (i as f64 + 0.5 - n as f64 / 2.0) * SHORE_CELL_M;
    let wet: Vec<bool> = (0..n * n)
        .into_par_iter()
        .map(|k| {
            let (la, lo) = a.at(at(k % n), at(k / n));
            t.height_at(la, lo, 23).0 < a.level
        })
        .collect();
    distance(&wet, n)
}

/// Chamfer distance (within 2%) from wet cells to the nearest dry one, metres.
fn distance(wet: &[bool], n: usize) -> Vec<f32> {
    let mut d: Vec<f32> = wet.iter().map(|&w| if w { 1e6 } else { 0.0 }).collect();
    let near: [(i32, i32, f32); 8] = [(-1, 0, 1.0), (0, -1, 1.0), (-1, -1, 1.414), (1, -1, 1.414), (-2, -1, 2.236), (-1, -2, 2.236), (1, -2, 2.236), (2, -1, 2.236)];
    let mut pass = |k: usize, sign: i32| {
        let (x, y) = ((k % n) as i32, (k / n) as i32);
        for (dx, dy, w) in near {
            let (u, v) = (x + sign * dx, y + sign * dy);
            if u >= 0 && v >= 0 && u < n as i32 && v < n as i32 {
                d[k] = d[k].min(d[v as usize * n + u as usize] + w);
            }
        }
    };
    (0..n * n).for_each(|k| pass(k, 1));
    (0..n * n).rev().for_each(|k| pass(k, -1));
    d.iter().map(|&x| (x - 0.5).max(0.0) * SHORE_CELL_M as f32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halves_round_trip() {
        for (x, h) in [(1.0f32, 0x3c00u16), (0.5, 0x3800), (-0.25, 0xb400), (0.0, 0)] {
            assert_eq!(half(x), h);
        }
    }

    /// The mirror stores 1 / distance out to `RANGE_M`; 0 there reads as infinitely far.
    #[test]
    fn far_mountains_keep_their_distance() {
        for d in [500.0f32, 16_000.0, 17_000.0, 30_000.0, RANGE_M as f32] {
            let h = half(1.0 / d);
            let (e, m) = (i32::from(h >> 10), f32::from(h & 0x3ff));
            let back = if e == 0 { m * 2f32.powi(-24) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) };
            assert!((back * d - 1.0).abs() < 0.004, "{d} m stored as {} m", 1.0 / back);
        }
    }

    #[test]
    fn shore_distance_of_a_disc() {
        let n = 101;
        let wet: Vec<bool> = (0..n * n).map(|k| ((k % n) as f32 - 50.0).hypot((k / n) as f32 - 50.0) < 40.0).collect();
        let d = distance(&wet, n);
        let c = d[50 * n + 50] / SHORE_CELL_M as f32;
        assert!((c - 39.5).abs() < 1.2, "{c}");
        assert_eq!(d[0], 0.0);
    }

    /// The table against the search the shader used to run: nine halvings of v on the filtered
    /// cover, which ends within 1 / 512 below the true edge.
    #[test]
    fn skyline_is_the_edge_of_the_cover() {
        let top = |x: usize| if x % 97 < 9 { 0 } else { (x * 37) % ROWS + 1 }; // rows covered
        let mut m = vec![0u16; COLS * ROWS * 8];
        for x in 0..COLS {
            for r in 0..top(x) {
                m[(r * COLS + x) * 4 + 3] = half(1.0 / (100.0 + r as f32));
                m[(COLS * ROWS + r * COLS + x) * 4 + 3] = half(1.0);
            }
        }
        let sky = skyline(&m);
        let value = |h: u16| if h == 0 { 0.0 } else { (1.0 + f32::from(h & 0x3ff) / 1024.0) * 2f32.powi(i32::from(h >> 10) - 15) };
        for x in 0..COLS {
            let cover = |v: f32| {
                let y = (v * ROWS as f32 - 0.5).clamp(0.0, ROWS as f32 - 1.0);
                let at = |r: usize| f32::from(u8::from(r < top(x)));
                let r = y.floor() as usize;
                at(r) + (at((r + 1).min(ROWS - 1)) - at(r)) * y.fract()
            };
            let v = (1..=9).fold(0.0f32, |v, i| if cover(v + 0.5f32.powi(i)) > 0.5 { v + 0.5f32.powi(i) } else { v });
            let got = value(sky[4 * x]);
            assert!((-0.0005..0.0025).contains(&(got - v)), "column {x}: {got}, search {v}");
            assert_eq!(sky[4 * x + 1], if top(x) == 0 { 0 } else { half(1.0 / (99.0 + top(x) as f32)) });
        }
    }

    #[test]
    fn rows_invert_elevation() {
        for r in [0usize, 7, 100, ROWS - 1] {
            let el = row_elevation((r as f64 + 0.5) / ROWS as f64);
            assert!((elevation_row(el) - r as f64).abs() < 1e-9);
        }
    }

    /// Lake Blanche looks at Sundial Peak (summit about 25 degrees up to the SSE): the
    /// panorama holds it, and repeats bit for bit.
    #[test]
    fn blanche_sees_sundial() {
        let Ok(t) = Terrain::open_default() else { return };
        let a = Anchor { lat: 40.6058f64.to_radians(), lon: (-111.6929f64).to_radians(), level: 2684.6 };
        if t.height_at(40.6058, -111.6929, 20).0 > 2690.0 || t.height_at(40.6058, -111.6929, 20).0 < 2600.0 {
            return; // no fine terrain here
        }
        let az = 150f64.to_radians();
        let col = column(&t, &a, az);
        let top = col.iter().rposition(|h| h.d > 0.0).unwrap();
        let el = row_elevation((top as f64 + 0.5) / ROWS as f64).to_degrees();
        assert!((10.0..45.0).contains(&el), "skyline at {el} deg");
        assert!(col[..top].iter().all(|h| h.d > 0.0));
        let again = column(&t, &a, az);
        assert!(col.iter().zip(&again).all(|(p, q)| p.d == q.d && p.albedo == q.albedo));
    }

    /// STW_DUMP_MIRROR=FILE.ppm: albedo x lambert, top row highest (inspection only).
    #[test]
    fn dump() {
        let (Ok(out), Ok(t)) = (std::env::var("STW_DUMP_MIRROR"), Terrain::open_default()) else { return };
        let a = Anchor { lat: 40.6058f64.to_radians(), lon: (-111.6929f64).to_radians(), level: 2684.6 };
        let t0 = std::time::Instant::now();
        let m = build(&t, &a, [0.8, 0.1, 0.6]);
        println!("built in {:?}", t0.elapsed());
        let f = |h: u16| if h == 0 { 0.0 } else { f32::from_bits((((h as u32) & 0x7fff) << 13) + (112 << 23)) };
        let mut ppm = format!("P6 {COLS} {ROWS} 255\n").into_bytes();
        for y in (0..ROWS).rev() {
            for x in 0..COLS {
                let o = (y * COLS + x) * 4;
                let v = f(m[COLS * ROWS * 4 + o + 2]) * 0.8 + 0.2;
                for c in 0..3 {
                    ppm.push(((f(m[o + c]) * v).sqrt() * 255.0) as u8);
                }
            }
        }
        std::fs::write(out, ppm).unwrap();
    }
}
