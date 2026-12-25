//! Ribs and gullies of 130 m to 38 m where the land has only a 30 m satellite surface (GLO-30 on
//! level-19 cells, no lidar). GLO-30 holds 15 to 50% of the relief of 38 to 76 m; the rest is
//! added here, on the level-19 grid, before any finer level is made from it. The `form-*`
//! generators start below 38 m, so nothing is counted twice.
//!
//! Water does it: hashed bumps decide where it starts, then a few rounds of flow and cutting
//! (stream power, area^0.5 x slope) join it into branching hollows that end in the valleys the
//! satellite did see, with ribs left between them. Drainage is followed at most
//! [`ROUNDS`] x ([`FLOW`] + 2) cells, so a window with a [`GUARD`] gives the same answer as any other
//! that overlaps it. Amounts are fitted to lidar (docs/research/bands/band-100-30.md).
//! Pure function of (address, seed, heights within the guard).
//!
//! Needs only `std`: `rustc --edition 2024 -O --test fill_100_30.rs`.
#![allow(dead_code)]

#[path = "site.rs"]
mod site;
use site::{hash, unit};

pub const LEVEL: u32 = 19;
/// Hash stream of lane band-100-30 (32 x 256).
pub const STREAM: u32 = 32 * 256;
/// Cells at the rim of a window that are read but not written.
pub const GUARD: usize = 136;
const ROUNDS: usize = 8;
const FLOW: usize = 11;

/// A square window of level-19 cells, row by row along j.
#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub n: usize,
    pub face: u8,
    /// Address of sample (0, 0) at level 19.
    pub i0: u32,
    pub j0: u32,
    /// Metres (east, north) per cell along i and along j.
    pub metric: [[f32; 2]; 2],
}

/// Cutting per round, m, at four cells of upstream area and a rise over run of 0.45. Steeper ground
/// is cut a little more than in proportion.
const CUT: f32 = 0.75;
/// Cutting stops growing here: larger valleys are in the survey already.
const FULL: f32 = 5.0;
/// How much of a cell's cutting is spread over its neighbours.
const WIDE: f32 = 0.2;
/// Share of the difference to the neighbours' mean that creeps away per round.
const CREEP: f32 = 0.05;
/// The satellite's own detail under 200 m, m RMS per rise over run, where the relief is added in
/// full, and how far quiet or rough ground may scale it.
const OWN: f32 = 13.0;
const CALM: (f32, f32) = (0.2, 2.0);
/// Height of the hashed bumps, m, per rise over run.
const BUMPS: f32 = 4.0;

/// Nothing under 5 degrees: there GLO-30 has roofs and trees, so too much relief already.
fn share(t: f32) -> f32 {
    let g = ((t - 0.0875) / (0.176 - 0.0875)).clamp(0.0, 1.0);
    g * g * (3.0 - 2.0 * g)
}

/// Gaussian of 3 cells (50 m), cut at 9 cells, rows then columns. The outer 9 cells are not valid.
fn smooth(h: &[f32], n: usize) -> Vec<f32> {
    let mut k = [0.0f64; 19];
    let mut s = 0.0;
    for (c, w) in k.iter_mut().enumerate() { let d = c as f64 - 9.0; *w = (-d * d / 18.0).exp(); s += *w; }
    let k = k.map(|w| w / s);
    // Summed in f64: a height of 3,000 m in f32 would lose millimetres.
    let mut a = vec![0.0f64; n * n];
    let mut b = vec![0.0f32; n * n];
    for y in 0..n { for x in 9..n - 9 { a[y * n + x] = (0..19).map(|c| k[c] * f64::from(h[y * n + x + c - 9])).sum(); } }
    for y in 9..n - 9 { for x in 9..n - 9 { b[y * n + x] = (0..19).map(|c| k[c] * a[(y + c - 9) * n + x]).sum::<f64>() as f32; } }
    b
}

/// Gradient (east, north), rise over run, by central differences.
fn grad(w: &Window, h: &[f32], x: usize, y: usize) -> [f32; 2] {
    let n = w.n;
    let di = (h[y * n + x + 1] - h[y * n + x - 1]) / 2.0;
    let dj = (h[(y + 1) * n + x] - h[(y - 1) * n + x]) / 2.0;
    let [[a, b], [c, d]] = w.metric;
    let det = a * d - b * c;
    [(di * d - dj * b) / det, (dj * a - di * c) / det]
}

/// Smooth hashed bumps, -1 to 1, on the corners of `lattice` cells.
fn bumps(w: &Window, lattice: u32, x: usize, y: usize, seed: [u32; 4]) -> f32 {
    let sh = LEVEL - lattice;
    let (i, j) = (w.i0.wrapping_add(x as u32), w.j0.wrapping_add(y as u32));
    let f = |v: u32| { let t = ((v & ((1 << sh) - 1)) as f32 + 0.5) / (1u32 << sh) as f32; t * t * (3.0 - 2.0 * t) };
    let c = |a, b| unit(hash(seed, w.face, lattice, (i >> sh) + a, (j >> sh) + b, STREAM)[0]) * 2.0 - 1.0;
    let (u, v) = (f(i), f(j));
    (c(0, 0) * (1.0 - u) + c(1, 0) * u) * (1.0 - v) + (c(0, 1) * (1.0 - u) + c(1, 1) * u) * v
}

const N8: [(isize, isize); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)];

/// Lets water run over `h` and cut it.
fn erode(w: &Window, h: &mut [f32]) {
    let n = w.n;
    let near: [f32; 8] = N8.map(|(a, b)| {
        let (a, b) = (a as f32, b as f32);
        1.0 / (a * w.metric[0][0] + b * w.metric[1][0]).hypot(a * w.metric[0][1] + b * w.metric[1][1])
    });
    let at = |c: usize, k: usize| (c as isize + N8[k].1 * n as isize + N8[k].0) as usize;
    let mut area = vec![1.0f32; n * n];
    let mut give = vec![[0.0f32; 8]; n * n];
    let mut fall = vec![0.0f32; n * n];
    let mut cut = vec![0.0f32; n * n];
    for _ in 0..ROUNDS {
        // Shares of a cell's water to each lower neighbour, by the fourth power of the slope.
        for y in 1..n - 1 { for x in 1..n - 1 {
            let c = y * n + x;
            let mut sum = 0.0;
            let mut best = 0.0f32;
            for k in 0..8 {
                let s = ((h[c] - h[at(c, k)]) * near[k]).max(0.0);
                best = best.max(s);
                give[c][k] = s * s * s * s;
                sum += give[c][k];
            }
            if sum > 0.0 { for g in &mut give[c] { *g /= sum; } }
            fall[c] = best;
        } }
        for _ in 0..FLOW {
            let mut next = vec![1.0f32; n * n];
            for y in 1..n - 1 { for x in 1..n - 1 {
                let c = y * n + x;
                // k ^ 1 is the opposite direction of k.
                next[c] += (0..8).map(|k| { let d = at(c, k); area[d] * give[d][k ^ 1] }).sum::<f32>();
            } }
            area = next;
        }
        for (d, (a, s)) in cut.iter_mut().zip(area.iter().zip(&fall)) { *d = CUT * (a.sqrt() - 1.0).min(FULL) * s * (0.8 + s * s).min(2.0); }
        let old = h.to_vec();
        for y in 1..n - 1 { for x in 1..n - 1 {
            let c = y * n + x;
            let mean = (0..8).map(|k| old[at(c, k)]).sum::<f32>() / 8.0;
            // A bed is wider than one cell: 1 2 1 across and along, half and half with the cell's own.
            let wide = (4.0 * cut[c] + 2.0 * (0..4).map(|k| cut[at(c, k)]).sum::<f32>() + (4..8).map(|k| cut[at(c, k)]).sum::<f32>()) / 16.0;
            let bed = cut[c] + WIDE * (wide - cut[c]);
            h[c] = old[c] - bed + CREEP * (mean - old[c]);
        } }
    }
}

/// The satellite surface is rounded: 2 m too high at the foot of steep ground, 2 m too low on crests
/// (fit windows; form-hillfoot found the feet). The cutting mends the crests by itself. In hollows,
/// [`BEND`] times the curvature (over 1.5 cells) comes off, m2.
const BEND: f32 = 200.0;

/// What [`BEND`] adds at each cell, m.
fn unbend(w: &Window, h: &[f32], t: &[f32]) -> Vec<f32> {
    let n = w.n;
    let k = [0.0, 1.0, 2.0, 3.0, 4.0f64].map(|d| (-d * d / 4.5).exp());
    let sum = k[0] + 2.0 * (k[1] + k[2] + k[3] + k[4]);
    let line = |get: &dyn Fn(isize) -> f64| (-4..=4isize).map(|d| k[d.unsigned_abs()] * get(d)).sum::<f64>() / sum;
    let mut a = vec![0.0f64; n * n];
    let mut b = vec![0.0f64; n * n];
    for y in 0..n { for x in 4..n - 4 { a[y * n + x] = line(&|d| f64::from(h[y * n + x.wrapping_add_signed(d)])); } }
    for y in 4..n - 4 { for x in 4..n - 4 { b[y * n + x] = line(&|d| a[y.wrapping_add_signed(d) * n + x]); } }
    let [[e0, n0], [e1, n1]] = w.metric.map(|v| v.map(f64::from));
    let det = (e0 * n1 - n0 * e1).powi(2);
    let (ii, jj, ij) = ((e1 * e1 + n1 * n1) / det, (e0 * e0 + n0 * n0) / det, -(e0 * e1 + n0 * n1) / det);
    let mut out = vec![0.0f32; n * n];
    for y in 10..n - 10 { for x in 10..n - 10 {
        let c = y * n + x;
        let curv = ii * (b[c + 1] + b[c - 1] - 2.0 * b[c]) + jj * (b[c + n] + b[c - n] - 2.0 * b[c])
            + ij * (b[c + n + 1] + b[c - n - 1] - b[c + n - 1] - b[c - n + 1]) / 2.0;
        out[c] = -BEND * (curv as f32).max(0.0) * share(t[c]);
    } }
    out
}

/// Relief to add, m, at every cell of the window. Zero within [`GUARD`] cells of its rim. `keep`
/// (1 where the heights are measured finely, 0 where this may write) must already fall off
/// smoothly; the relief is multiplied by `1 - keep`.
pub fn fill(w: &Window, h: &[f32], keep: impl Fn(usize, usize) -> f32, seed: [u32; 4]) -> Vec<f32> {
    let n = w.n;
    let base = smooth(h, n);
    let mut t = vec![0.0f32; n * n];
    for y in 10..n - 10 { for x in 10..n - 10 { let g = grad(w, &base, x, y); t[y * n + x] = g[0].hypot(g[1]); } }
    let bend = unbend(w, h, &t);
    let mut cur: Vec<f32> = h.iter().zip(&bend).map(|(h, b)| h + b).collect();
    for y in 0..n { for x in 0..n {
        cur[y * n + x] += BUMPS * t[y * n + x] * (bumps(w, 17, x, y, seed) + 0.5 * bumps(w, 18, x, y, seed));
    } }
    erode(w, &mut cur);
    for (c, (h, b)) in cur.iter_mut().zip(h.iter().zip(&bend)) { *c -= h + b; }
    // Ground that is even in the satellite's 40 to 200 m stays more even here too.
    let own: Vec<f32> = h.iter().zip(&base).map(|(a, b)| (a - b) * (a - b)).collect();
    let own = smooth(&own, n);
    // Leave the 150 m and longer waves of the survey alone.
    let low = smooth(&cur, n);
    let mut out = vec![0.0f32; n * n];
    for y in GUARD..n - GUARD { for x in GUARD..n - GUARD {
        let c = y * n + x;
        let calm = (own[c].max(0.0).sqrt() / (OWN * t[c].max(0.05))).clamp(CALM.0, CALM.1);
        out[c] = (bend[c] + (cur[c] - low[c]) * calm * share(t[c])) * (1.0 - keep(x, y));
    } }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    const SEED: [u32; 4] = [1, 2, 3, 4];
    const M: [[f32; 2]; 2] = [[0.0, -16.743], [15.656, 4.113]];

    /// A made hillside: a plane of rise `t` with hashed hills of 150 to 600 m, from the address alone.
    fn hill(n: usize, i0: u32, j0: u32, t: f32) -> (Window, Vec<f32>) {
        let w = Window { n, face: 4, i0, j0, metric: M };
        let h = (0..n * n).map(|c| {
            let (x, y) = (c % n, c / n);
            let east = ((i0 + x as u32) as f32 - 200_000.0) * M[0][0] + ((j0 + y as u32) as f32 - 400_000.0) * M[1][0];
            1500.0 + t * (east + 60.0 * bumps(&w, 15, x, y, SEED) + 160.0 * bumps(&w, 14, x, y, SEED) + 25.0 * bumps(&w, 16, x, y, SEED))
        }).collect();
        (w, h)
    }
    fn rms(v: impl Iterator<Item = f32>) -> f32 {
        let (s, n) = v.fold((0.0f64, 0), |(s, n), x| (s + f64::from(x * x), n + 1));
        (s / f64::from(n)).sqrt() as f32
    }

    #[test]
    fn overlapping_windows_agree_bit_for_bit() {
        let (a, ha) = hill(384, 200_000, 400_000, 0.53);
        let (b, hb) = hill(400, 200_037, 400_021, 0.53);
        let (fa, fb) = (fill(&a, &ha, |_, _| 0.0, SEED), fill(&b, &hb, |_, _| 0.0, SEED));
        let mut seen = 0;
        for y in GUARD + 21..384 - GUARD { for x in GUARD + 37..384 - GUARD {
            let v = fa[y * 384 + x];
            assert_eq!(v.to_bits(), fb[(y - 21) * 400 + x - 37].to_bits(), "cell {x} {y}");
            seen += usize::from(v != 0.0);
        } }
        assert!(seen > 6000, "{seen} cells written");
    }

    #[test]
    fn flat_ground_and_measured_ground_stay() {
        let (w, h) = hill(300, 200_000, 400_000, 0.02);
        assert!(fill(&w, &h, |_, _| 0.0, SEED).iter().all(|&v| v == 0.0));
        let (w, h) = hill(300, 200_000, 400_000, 0.53);
        assert!(fill(&w, &h, |_, _| 1.0, SEED).iter().all(|&v| v == 0.0));
    }

    /// Cliffs of 60 degrees and more must not feed the cutting until it runs away.
    #[test]
    fn steep_ground_stays_bounded() {
        for t in [1.0, 2.0, 4.0] {
            let (w, h) = hill(GUARD * 2 + 64, 200_000, 400_000, t);
            let f = fill(&w, &h, |_, _| 0.0, SEED);
            let top = f.iter().fold(0.0f32, |a, &v| a.max(v.abs()));
            println!("rise {t}: largest change {top:.1} m");
            assert!(top < 60.0 * t, "rise {t}: {top} m");
        }
    }

    /// The means that coarser pages show: 16 x 16 cells is a level-15 cell, 262 m. GLO-30's own error
    /// in waves of 300 to 600 m is 1.8 to 2.2 m on 12 to 28 degrees (measured); a quarter of it may move.
    #[test]
    fn coarse_means_are_kept() {
        let (w, h) = hill(GUARD * 2 + 128, 200_000 - 128, 400_000 - 128, 0.53);
        let f = fill(&w, &h, |_, _| 0.0, SEED);
        let at = |x: usize, y: usize| f[(y + GUARD) * w.n + x + GUARD];
        let all = rms((0..128 * 128).map(|c| at(c % 128, c / 128)));
        let mean = rms((0..64).map(|c| (0..256).map(|k| at(c % 8 * 16 + k % 16, c / 8 * 16 + k / 16)).sum::<f32>() / 256.0));
        println!("added {all:.2} m RMS, level-15 means {mean:.3} m");
        assert!(all > 1.0 && all < 8.0 && mean < 0.5, "added {all}, means {mean}");
    }
}
