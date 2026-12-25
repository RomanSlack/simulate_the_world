//! Wind-laid sand: dunes 32 m to 2 m, coppice mounds round shrubs, and (as a second function) wind
//! ripples. Measured on 1 m lidar at Knolls and Little Sahara, Utah: `docs/research/landforms/dunes.md`.
//!
//! One number decides the look: `supply`, how much sand lies here (0 to 1). 0.15 is a playa with a
//! few mounds, 0.4 a field of coppice mounds, 0.7 mounds grown together into vegetated dunes, 1 bare
//! moving dunes. The wind comes from ERA5 (see [`wind`]).
mod site;
use site::*;

const STREAM: u32 = 20 * 256;
/// Wavelength of which the finest page outside the lidar holds half the power, m (band-30-10).
const HALF: f32 = 80.0;

fn smooth(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
fn lacks(wave: f32, half: f32) -> f32 { let r = wave / half; let r2 = r * r; 1.0 / (1.0 + r2 * r2).sqrt() }

// ---- Wind -------------------------------------------------------------------------------------

/// Sand drift of ERA5 10 m wind, hourly 2016 to 2020: (east, north, total), the sum of U^2 (U - 6 m/s)
/// per hour (Fryberger and Dean 1979). Rows 39.5, 40.25, 41, 41.75 N; columns 114, 113.25, 112.5,
/// 111.75 W. (east, north) points where the sand goes; its length over the total is the constancy.
const DRIFT: [[[f32; 3]; 4]; 4] = [
    [[0.30, 0.80, 1.2], [0.50, 0.69, 1.5], [8.71, 12.43, 20.8], [0.06, 0.07, 0.1]],
    [[0.57, 0.10, 1.0], [1.37, 2.57, 10.4], [0.33, 0.86, 1.1], [0.01, 0.02, 0.03]],
    [[0.11, -0.03, 0.2], [3.59, -1.67, 16.5], [3.33, -5.33, 13.1], [-0.04, -0.01, 0.1]],
    [[1.27, -0.76, 2.0], [0.84, 0.23, 2.3], [0.20, 0.19, 0.8], [0.0, 0.0, 0.02]],
];

/// Latitude and longitude in degrees (S2 cube faces, quadratic projection, as planet-shape).
pub fn lat_lon(s: &Site) -> (f32, f32) {
    let f = |v: u32| {
        let t = v as f32 / 4_294_967_296.0;
        if t >= 0.5 { (4.0 * t * t - 1.0) / 3.0 } else { (1.0 - 4.0 * (1.0 - t) * (1.0 - t)) / 3.0 }
    };
    let (u, v) = (f(s.i), f(s.j));
    let p = match s.face {
        0 => [1.0, u, v], 1 => [-u, 1.0, v], 2 => [-u, -v, 1.0],
        3 => [-1.0, -v, -u], 4 => [v, -1.0, -u], _ => [v, u, -1.0],
    };
    (p[2].atan2(p[0].hypot(p[1])).to_degrees(), p[1].atan2(p[0]).to_degrees())
}

/// Where the sand goes: (east, north) unit vector and its constancy (0 every way, 1 one way).
/// Outside the table the nearest edge of it holds, so beyond the eastern Great Basin this is a guess.
pub fn wind(lat: f32, lon: f32) -> ([f32; 2], f32) {
    let (y, x) = (((lat - 39.5) / 0.75).clamp(0.0, 2.999), ((lon + 114.0) / 0.75).clamp(0.0, 2.999));
    let (r, c) = (y as usize, x as usize);
    let (fy, fx) = (y - r as f32, x - c as f32);
    let m = |k: usize| {
        let row = |r: usize| DRIFT[r][c][k] * (1.0 - fx) + DRIFT[r][c + 1][k] * fx;
        row(r) * (1.0 - fy) + row(r + 1) * fy
    };
    let (e, n) = (m(0) + 1e-3, m(1) + 1e-3);
    let l = e.hypot(n).max(1e-6);
    ([e / l, n / l], (l / m(2).max(1e-3)).min(1.0))
}

// ---- Shapes -----------------------------------------------------------------------------------

/// Heights (m) and shares of cells for one size of feature, at supply 0, 0.15, 0.4, 0.7 and 1.
struct Size { level: u32, share: [f32; 5], height: [f32; 5] }

const MOUNDS: [Size; 4] = [
    Size { level: 19, share: [0.0, 0.10, 0.45, 0.90, 0.25], height: [0.0, 0.18, 0.40, 0.75, 0.40] },
    Size { level: 20, share: [0.0, 0.16, 0.55, 0.90, 0.25], height: [0.0, 0.16, 0.22, 0.36, 0.18] },
    Size { level: 21, share: [0.0, 0.16, 0.55, 0.90, 0.25], height: [0.0, 0.07, 0.08, 0.15, 0.06] },
    Size { level: 22, share: [0.0, 0.16, 0.55, 0.90, 0.25], height: [0.0, 0.04, 0.04, 0.07, 0.03] },
];
const DUNES: [Size; 2] = [
    Size { level: 18, share: [0.0, 0.0, 0.15, 0.80, 1.00], height: [0.0, 0.0, 0.30, 0.85, 2.00] },
    Size { level: 19, share: [0.0, 0.0, 0.10, 0.60, 0.90], height: [0.0, 0.0, 0.20, 0.50, 0.90] },
];

fn at(k: &[f32; 5], supply: f32) -> f32 {
    const S: [f32; 5] = [0.0, 0.15, 0.4, 0.7, 1.0];
    let s = supply.clamp(0.0, 1.0);
    let n = (1..4).find(|&n| s < S[n]).unwrap_or(4);
    k[n - 1] + (k[n] - k[n - 1]) * (s - S[n - 1]) / (S[n] - S[n - 1])
}

/// How far a feature has grown, 0 to 1: the hash gives its place in the queue, the share moves the line.
fn grown(w: u32, share: f32) -> f32 { smooth((share * 1.15 - unit(w)) / 0.15) }

/// A dome with a tail down the wind. Neighbours meet in a sharp hollow: the highest one shows.
fn mounds(s: &Site, seed: [u32; 4], size: &Size, w: [f32; 2], supply: f32) -> f32 {
    let (share, top, width) = (at(&size.share, supply), at(&size.height, supply), s.width(size.level));
    if share <= 0.0 || top <= 0.0 { return 0.0; }
    let mut z = 0.0f32;
    for (ci, cj) in s.around(size.level) {
        let h = hash(seed, s.face, size.level, ci, cj, STREAM + size.level);
        let g = grown(h[0], share);
        if g <= 0.0 { continue; }
        let d = s.from_cell(size.level, ci, cj);
        // Up to 0.42 widths off centre; the tail reaches 1.05 widths.
        let d = [d[0] - (unit(h[1]) - 0.5) * 0.6 * width, d[1] - (unit(h[2]) - 0.5) * 0.6 * width];
        let (u, v) = (d[0] * w[0] + d[1] * w[1], d[1] * w[0] - d[0] * w[1]);
        let r = unit(h[3]);
        let b = width * (0.45 + 0.25 * r);
        let a = b * if u > 0.0 { 1.5 } else { 0.95 };
        let q = 1.0 - (u / a) * (u / a) - (v / b) * (v / b);
        if q > 0.0 { z = z.max(g * top * (0.45 + 1.1 * unit(h[0].rotate_left(16) ^ h[3])) * q * q.sqrt()); }
    }
    z
}

/// Dunes with a gentle windward side, a brink and a slip face. Each is a short bent wedge; where two
/// meet the higher one shows, so crest lines join and end like real ones instead of repeating.
fn dunes(s: &Site, seed: [u32; 4], size: &Size, w: [f32; 2], constancy: f32, supply: f32) -> f32 {
    let (share, top, width) = (at(&size.share, supply), at(&size.height, supply), s.width(size.level));
    if share <= 0.0 || top <= 0.0 { return 0.0; }
    let bare = smooth((supply - 0.7) / 0.3);
    let spread = 1.0 - 0.75 * constancy;
    let mut z = 0.0f32;
    for (ci, cj) in s.around(size.level) {
        let h = hash(seed, s.face, size.level, ci, cj, STREAM + 32 + size.level);
        let g = grown(h[0], share);
        if g <= 0.0 { continue; }
        let d = s.from_cell(size.level, ci, cj);
        let d = [d[0] - (unit(h[1]) - 0.5) * 0.6 * width, d[1] - (unit(h[2]) - 0.5) * 0.6 * width];
        let turn = (unit(h[3]) - 0.5) * 2.0 * spread;
        let n = 1.0 / (1.0 + turn * turn).sqrt();
        let w = [(w[0] - turn * w[1]) * n, (w[1] + turn * w[0]) * n];
        let (u, v) = (d[0] * w[0] + d[1] * w[1], d[1] * w[0] - d[0] * w[1]);
        let r = unit(h[0].rotate_left(16) ^ h[3]);
        let b = width * (0.60 + 0.28 * r);
        let q = v / b;
        let e = 1.0 - q * q;
        if e <= 0.0 { continue; }
        let k = unit(h[1].rotate_left(16) ^ h[2]);
        // Arms point up the wind where plants hold them (parabolic), either way on bare sand.
        let bend = (k - 0.75 + 0.3 * bare) * 0.55 * b;
        let line = bend * (q * q - 0.35) + 0.5 * b * (r - 0.5) * q * e;
        let height = g * top * (0.55 + 0.9 * unit(h[2].rotate_left(16) ^ h[3])) * e;
        // Tangents: windward 8 to 14 degrees; lee 18 to 24 under plants, 31 to 34 bare.
        let up = 0.14 + 0.11 * k;
        let down = (0.32 + 0.12 * r) * (1.0 - bare) + (0.60 + 0.07 * r) * bare;
        let round = 0.9 - 0.6 * bare;
        let t = u - line;
        let fall = 0.5 * (down - up) * t + 0.5 * (down + up) * ((t * t + round * round).sqrt() - round);
        z = z.max(height - fall);
    }
    z
}

/// Mean of the shapes above at a supply, so that a cell's own mean stays small. Fitted, see the test.
const MEAN: [f32; 5] = [0.0, 0.0, 0.0, 0.0, 0.0];

/// Height of wind-laid sand for a given wind, constancy and supply, before the cell mean is taken out.
pub fn shape(s: &Site, seed: [u32; 4], w: [f32; 2], constancy: f32, supply: f32, half: f32) -> f32 {
    let wave = |l: u32| s.width(l);
    let mut z = -at(&MEAN, supply) * lacks(wave(19), half);
    for m in &MOUNDS { z += lacks(1.5 * wave(m.level), half) * mounds(s, seed, m, w, supply); }
    let mut top = 0.0f32;
    for d in &DUNES { top = top.max(lacks(wave(d.level), half) * dunes(s, seed, d, w, constancy, supply)); }
    z + top
}

// ---- Where ------------------------------------------------------------------------------------

/// Smooth noise 0 to 1 between hashed corners of `level`.
fn patch(s: &Site, seed: [u32; 4], level: u32) -> f32 {
    let (ci, cj) = s.cell(level);
    let [u, v] = s.uv(level).map(smooth);
    let n = |a: u32, b: u32| unit(hash(seed, s.face, level, ci.wrapping_add(a), cj.wrapping_add(b), STREAM + 64 + level)[0]);
    (n(0, 0) * (1.0 - u) + n(1, 0) * u) * (1.0 - v) + (n(0, 1) * (1.0 - u) + n(1, 1) * u) * v
}

/// Sand lying here, 0 to 1 (estimate: the ground map says sand or not, the patches of 600 m and 150 m
/// are the sizes seen at Knolls).
pub fn supply(s: &Site, seed: [u32; 4]) -> f32 {
    let base = match s.ground { Ground::Sand => 0.65, Ground::LakeBeds => 0.22, Ground::Playa => 0.08, _ => 0.0 };
    if base == 0.0 { return 0.0; }
    let p = 0.65 * patch(s, seed, 14) + 0.35 * patch(s, seed, 16) - 0.5;
    (base * (1.0 + 1.7 * p)).clamp(0.0, 1.0)
}

/// How much this place belongs to the wind: loose ground, gentle slopes, no cliff above, not a channel.
pub fn weight(s: &Site) -> f32 {
    let g = match s.ground { Ground::Sand => 1.0, Ground::LakeBeds => 0.7, Ground::Playa => 0.35, _ => 0.0 };
    g * (1.0 - smooth((s.slope() - 0.18) / 0.22)) * smooth(s.above_channel / 1.5)
        * (1.0 - smooth(s.cliff_above / 40.0)) * (1.0 - s.rock.clamp(0.0, 1.0))
}

pub fn raw_held(s: &Site, seed: [u32; 4], half: f32) -> f32 {
    let q = supply(s, seed);
    if q <= 0.0 { return 0.0; }
    let (lat, lon) = lat_lon(s);
    let (w, c) = wind(lat, lon);
    shape(s, seed, w, c, q, half)
}
/// Height outside the lidar, before the cell mean is taken out (m).
pub fn raw(s: &Site, seed: [u32; 4]) -> f32 { raw_held(s, seed, HALF) }
pub fn relief(s: &Site, seed: [u32; 4]) -> Relief {
    Relief { dh: zero_mean(s, |p| raw(p, seed)), loose: supply(s, seed), d50: 0.0003 }
}

// ---- Ripples ----------------------------------------------------------------------------------

/// Wind ripples on bare sand: height (m), spacing 7 to 20 cm, height 0.04 to 0.05 of the spacing.
/// Phasor noise (Tricard et al. 2019): nine short waves are added as arrows and only the angle of the
/// sum is used, so crests keep their height, bend, fork and end. Mean zero to 1% of the height.
pub fn ripples(s: &Site, seed: [u32; 4]) -> f32 {
    const LEVEL: u32 = 24; // cells of 0.4 to 0.6 m: four spacings
    let (lat, lon) = lat_lon(s);
    let (w, _) = wind(lat, lon);
    let width = s.width(LEVEL);
    let wave = 0.07 + 0.13 * (0.5 * patch(s, seed, 18) + 0.5 * patch(s, seed, 21));
    let (mut c, mut n, mut total) = (0.0f32, 0.0f32, 0.0f32);
    for (ci, cj) in s.around(LEVEL) {
        let h = hash(seed, s.face, LEVEL, ci, cj, STREAM + 128);
        let d = s.from_cell(LEVEL, ci, cj);
        let d = [d[0] - (unit(h[0]) - 0.5) * 0.5 * width, d[1] - (unit(h[1]) - 0.5) * 0.5 * width];
        let k = 1.0 - (d[0] * d[0] + d[1] * d[1]) / (1.33 * width * width);
        if k <= 0.0 { continue; }
        let turn = (unit(h[2]) - 0.5) * 0.45;
        let along = d[0] * (w[0] - turn * w[1]) + d[1] * (w[1] + turn * w[0]);
        // Common phase of the wave train at the cell's middle keeps neighbours nearly in step.
        let p = std::f32::consts::TAU * (along / (wave * (0.93 + 0.14 * unit(h[3]))) + unit(h[3].rotate_left(16)) * 0.9);
        let k = k * k * k;
        (c, n, total) = (c + k * p.cos(), n + k * p.sin(), total + k);
    }
    let t = n.atan2(c) / std::f32::consts::TAU + 0.5; // 0 to 1 down the wind
    let up = 0.68; // share of the spacing taken by the windward side
    let saw = if t < up { t / up } else { (1.0 - t) / (1.0 - up) };
    let strength = smooth(4.0 * c.hypot(n) / total.max(1e-6));
    0.045 * wave * strength * (smooth(saw) - 0.5)
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: [u32; 4] = [11, 22, 33, 44];
    const N: usize = 256;

    /// The coarse surface: 8 x 8 means of 32 m lidar cells, drawn smooth (Catmull-Rom).
    fn coarse(b: &[f32; 64], x: f32, y: f32) -> f32 {
        let m = |x: i32, y: i32| {
            let e = |v: i32| (v.clamp(0, 7), (v - v.clamp(0, 7)) as f32);
            let ((x, ox), (y, oy)) = (e(x), e(y));
            let g = |x: i32, y: i32| b[(y * 8 + x) as usize];
            let gx = if ox < 0.0 { g(1, y) - g(0, y) } else { g(7, y) - g(6, y) };
            let gy = if oy < 0.0 { g(x, 1) - g(x, 0) } else { g(x, 7) - g(x, 6) };
            g(x, y) + ox * gx + oy * gy
        };
        let c = |t: f32, p: [f32; 4]| p[1] + 0.5 * t * (p[2] - p[0] + t * (2.0 * p[0] - 5.0 * p[1] + 4.0 * p[2] - p[3]
            + t * (3.0 * (p[1] - p[2]) + p[3] - p[0])));
        let (x, y) = (x / 32.0 - 0.5, y / 32.0 - 0.5);
        let (i, j) = (x.floor(), y.floor());
        c(y - j, [-1, 0, 1, 2].map(|r| c(x - i, [-1, 0, 1, 2].map(|k| m(i as i32 + k, j as i32 + r)))))
    }

    /// Our relief on a 256 m window (rows run south), mean taken out per 32 m cell.
    fn grid(supply: f32, w: [f32; 2], c: f32) -> Vec<f32> {
        let site = |x: f64, y: f64| Site::flat(x, -y, [0.0; 2], Ground::Sand);
        let f = |p: &Site| shape(p, SEED, w, c, supply, HALF);
        // The mean once per cell, read back from zero_mean at the middle, where its bump is 1.875 squared.
        let m: Vec<f32> = (0..64).map(|k| { let s = site((k % 8) as f64 * 32.0 + 16.0, (k / 8) as f64 * 32.0 + 16.0);
            (f(&s) - zero_mean(&s, f)) / 3.515_625 }).collect();
        (0..N * N).map(|k| {
            let (s, [u, v]) = { let s = site((k % N) as f64 + 0.5, (k / N) as f64 + 0.5); (s, s.uv(COARSE)) };
            let b = |t: f32| 30.0 * t * t * (1.0 - t) * (1.0 - t);
            f(&s) - m[k / N / 32 * 8 + k % N / 32] * b(u) * b(v)
        }).collect()
    }

    struct Window { name: &'static str, supply: f32, slopes: [f32; 6], octaves: [f32; 4], coarse: [f32; 64] }
    /// 1 m lidar, 256 m windows, centre in UTM 12 N; the "fit" ones were used for tuning, the others not.
    const WINDOWS: [Window; 7] = [
        // E312700 N4503400
        Window { name: "sparse", supply: 0.15, slopes: [0.2, 0.3, 0.6, 1.2, 2.3, 5.2], octaves: [0.013, 0.020, 0.026, 0.033], coarse: [
            0.5, 0.4, 0.4, 0.4, 0.4, 0.4, 0.4, 0.7, 0.5, 0.5, 0.5, 0.6, 0.6, 0.5, 0.5, 0.5,
            0.7, 0.7, 0.6, 0.7, 0.6, 0.6, 0.6, 0.5, 0.3, 0.0, 0.1, -0.0, 0.1, 0.4, 0.0, 0.4,
            0.0, -0.4, -0.4, -0.4, -0.4, -0.3, -0.3, -0.2, -0.5, -0.5, -0.5, -0.5, -0.5, -0.4, -0.4, -0.4,
            -0.5, -0.5, -0.5, -0.5, -0.5, -0.5, -0.4, -0.5, -0.6, -0.6, -0.5, -0.5, -0.5, -0.6, -0.5, -0.5,
        ] },
        // E311600 N4504850
        Window { name: "coppice", supply: 0.40, slopes: [0.8, 1.6, 3.1, 5.1, 7.2, 11.3], octaves: [0.038, 0.070, 0.121, 0.183], coarse: [
            2.2, 2.2, 1.4, 1.5, 0.8, 0.0, -0.0, -0.9, 0.1, 0.1, -0.3, 0.1, 0.1, 0.4, 0.1, -0.8,
            0.8, -0.2, -0.5, -0.4, -0.4, -0.2, -0.4, -0.6, 0.4, -0.1, -0.2, -0.2, -0.7, -0.8, -0.5, -1.3,
            0.4, 0.0, -0.3, 0.2, 0.3, -0.3, -0.8, -1.1, 0.3, 0.1, -0.0, 0.4, 0.3, -0.0, -0.6, -0.6,
            -0.1, -0.2, 0.3, 0.4, 0.6, -0.2, 0.0, 0.1, -0.4, -0.6, -0.3, -0.0, 0.2, -0.2, -0.0, 0.4,
        ] },
        // E310850 N4502850
        Window { name: "complex", supply: 0.70, slopes: [2.9, 5.2, 8.5, 12.8, 18.0, 28.0], octaves: [0.102, 0.184, 0.306, 0.438], coarse: [
            -1.2, -0.4, 1.0, -0.6, -1.2, -0.6, 1.4, 1.3, -1.1, -0.3, 0.5, 0.2, -0.1, -1.0, 1.1, 1.5,
            -1.6, -0.4, 0.4, 0.6, 1.1, 2.2, 0.9, 1.6, -2.2, -1.3, 0.1, 1.1, 1.4, 2.1, 0.9, 0.5,
            -2.8, -2.5, -1.7, 0.4, 2.6, 1.7, 0.2, -0.6, -2.6, -2.3, -1.0, -1.3, 1.3, 2.1, 1.0, -0.1,
            -1.6, -1.4, -0.0, 1.6, 0.7, 1.8, 1.7, 0.3, -1.8, -1.9, -1.1, 1.7, -0.8, -0.2, -0.6, -0.7,
        ] },
        // E381594 N4395206
        Window { name: "active", supply: 1.00, slopes: [4.2, 7.1, 10.7, 17.5, 23.8, 29.7], octaves: [0.112, 0.218, 0.404, 0.705], coarse: [
            1.2, -0.4, -0.7, 5.4, 5.0, 2.0, -0.9, -1.4, -2.2, 0.3, 2.5, -1.0, 0.9, 2.3, 3.4, 4.2,
            1.1, 2.7, 2.7, -3.6, -1.4, -1.4, -0.4, 1.9, -1.2, -0.8, -0.7, 2.0, 2.5, -2.5, -2.6, 0.7,
            1.8, -2.7, -4.7, -0.8, 1.7, 2.8, 4.4, 3.3, -0.4, 0.7, -0.8, -2.2, -3.1, 1.0, 3.4, 4.1,
            -4.8, -2.9, -2.7, -1.6, -4.1, -2.2, -1.5, 0.4, -5.1, -2.5, -2.5, 1.9, 1.3, -1.4, -0.4, -0.3,
        ] },
        // E309274 N4508700
        Window { name: "fit copp.", supply: 0.40, slopes: [1.1, 2.0, 3.6, 5.8, 8.5, 15.2], octaves: [0.046, 0.083, 0.134, 0.191], coarse: [
            -0.4, -0.6, -0.4, 0.4, 1.6, 0.8, -0.1, -0.3, -0.2, 0.1, -0.2, -0.1, 1.0, 2.1, 0.5, -0.5,
            0.4, 0.7, 0.3, 0.7, 1.2, 1.8, -0.3, -1.0, -0.1, 0.0, 0.7, 1.3, 0.9, 0.7, -0.5, -1.4,
            -0.7, -0.6, 0.0, 0.4, -0.1, -0.2, -0.1, -1.2, -0.3, -0.1, 0.4, 0.2, -0.1, -0.5, -0.3, -1.4,
            -0.5, 0.2, -0.1, 0.7, 0.4, -0.6, -0.5, -1.1, 0.2, -0.0, -1.2, 0.2, 0.4, -0.8, -0.7, -0.8,
        ] },
        // E310874 N4504246
        Window { name: "fit compl.", supply: 0.70, slopes: [2.5, 5.1, 8.5, 12.8, 17.2, 26.1], octaves: [0.096, 0.172, 0.287, 0.426], coarse: [
            0.3, 1.0, 0.8, -1.5, -0.2, -1.9, -0.8, -1.7, -0.1, -0.0, -0.1, -0.7, -0.9, -1.1, -1.7, -2.3,
            0.1, 1.8, 0.3, -0.4, -0.7, -1.6, -0.4, -2.4, 1.1, 1.2, 1.4, -0.5, -0.0, 0.4, 0.8, 0.1,
            0.1, -0.2, 0.2, -0.4, 0.4, 2.7, -0.4, 0.4, -0.9, -2.3, -2.8, -0.4, 0.7, 2.3, 0.0, -1.6,
            0.1, -3.4, -3.2, -0.1, 0.9, 2.8, 1.4, 1.2, -0.7, -2.1, 0.4, 3.9, 2.8, 3.6, 2.9, 1.2,
        ] },
        // E383994 N4397606
        Window { name: "fit active", supply: 1.00, slopes: [3.8, 6.5, 10.5, 15.4, 22.2, 30.3], octaves: [0.112, 0.216, 0.396, 0.666], coarse: [
            2.0, -0.4, -0.2, 1.8, 1.9, 4.0, 3.9, 1.6, 2.0, 0.6, -0.0, -0.7, 0.6, 2.0, 0.5, 1.7,
            -0.3, 2.5, 1.7, -1.7, 0.1, 1.8, -0.4, 2.7, -1.1, -1.3, -0.6, -0.6, 0.4, -0.3, -0.1, 2.0,
            -0.0, -2.6, -2.0, 0.2, 3.4, -0.6, -1.7, -1.8, -0.8, -0.2, 1.2, 2.8, 4.5, 0.4, -1.1, -2.0,
            -4.1, -1.0, 3.2, 0.9, 0.5, -2.8, -3.7, 0.7, -5.0, -3.6, 0.3, -2.4, -0.7, -3.6, -3.8, -0.4,
        ] },
    ];

    #[test]
    fn like_the_test_windows() {
        let (w, c) = wind(40.66, -113.23);
        let mut bad = vec![];
        for t in &WINDOWS {
            let d = grid(t.supply, w, c);
            let h: Vec<f32> = d.iter().enumerate().map(|(k, d)| d + coarse(&t.coarse, (k % N) as f32 + 0.5, (k / N) as f32 + 0.5)).collect();
            let (s, o) = (stats::slopes(&h, N, 1.0), stats::octaves(&d, N));
            println!("{:10} slopes {s:5.1?} lidar {:5.1?}\n{:10} octaves {:.3?} lidar {:.3?}", t.name, t.slopes, "", &o[..4], t.octaves);
            if let Ok(p) = std::env::var("DUNES_OUT") {
                std::fs::write(format!("{p}/{}.f32", t.name), h.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>()).unwrap();
            }
            if t.name.starts_with("fit") { continue; }
            // Two lidar windows of one kind differ by up to 25% (99% slope: 35%): that is the margin.
            for k in 2..6 { if (s[k] / t.slopes[k] - 1.0).abs() > if k == 5 { 0.35 } else { 0.25 } { bad.push(format!("{} slope {k}: {:.2} for {:.2}", t.name, s[k], t.slopes[k])); } }
            for k in 0..4 { if (o[k] / t.octaves[k] - 1.0).abs() > 0.25 { bad.push(format!("{} octave {k}: {:.3} for {:.3}", t.name, o[k], t.octaves[k])); } }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
}
