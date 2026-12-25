//! Exact counts at every level: a cell's stems are shared among its four children in integers, so
//! the children always add up to the parent and nothing has to be simulated or stored.
//!
//! A root cell ([`ROOT_LEVEL`], about 71 m) gets its count from the data (the summed expected
//! stems of its site cells). Each split then follows the children's weights by systematic
//! sampling: with `c` the running sum of weights `w`, `W` their total and one hashed offset
//! `o < W`, child `k` gets `floor((n c[k+1] + o) / W) - floor((n c[k] + o) / W)`. The sum
//! telescopes to `n`, and a child's expected count is exactly `n w[k] / W`.

use stw_procgen_core::pcg4d;

/// Cells whose counts come from data; all finer levels are splits of them.
pub const ROOT_LEVEL: u8 = 17;
/// Splits below a root: stem cells are level 22 (about 2.2 m, at most one stem each).
pub const DEPTH: u32 = 5;
/// Stem cells per root side, and per root.
pub const SIDE: usize = 1 << DEPTH;
pub const LEAVES: usize = SIDE * SIDE;
/// The caller's data is read once per site cell: level 21, 2 x 2 stem cells.
pub const SITE_DEPTH: u32 = DEPTH - 1;
pub const SITE_SIDE: usize = 1 << SITE_DEPTH;
pub const SITES: usize = SITE_SIDE * SITE_SIDE;
const NODES: usize = base(DEPTH + 1);
/// Weights are scaled to at most this many bits, so `n W` fits 32 bits (the GPU has no more).
const W_BITS: u32 = 20;

/// Shares `n` among four children by weight, none above its capacity. Needs `n <= sum(cap)`.
pub fn split(n: u32, w: [u32; 4], cap: [u32; 4], hash: u32) -> [u32; 4] {
    debug_assert!(n <= cap.iter().sum() && n <= LEAVES as u32);
    let mut got = [0u32; 4];
    let mut left = n;
    // Each round either places everything or fills at least one more child.
    for round in 0..4 {
        if left > 0 {
            let room = |k: usize| cap[k] - got[k];
            let mut v: [u32; 4] = std::array::from_fn(|k| if room(k) > 0 { w[k] } else { 0 });
            if v == [0; 4] {
                v = std::array::from_fn(room);
            }
            let top = v.iter().fold(0, |a, b| a | b);
            let drop = (32 - top.leading_zeros()).saturating_sub(W_BITS - 2);
            // a positive weight stays positive
            let v = v.map(|x| if x > 0 { (x >> drop).max(1) } else { 0 });
            let total: u32 = v.iter().sum();
            let h = hash.rotate_left(8 * round);
            // a hashed order of the children, so no two of them are always counted together
            let flip = (h & 3) as usize;
            let mut acc = (h >> 2) % total;
            for q in 0..4 {
                let k = q ^ flip;
                let next = acc + left * v[k];
                let share = next / total - acc / total;
                acc = next;
                // the running sum keeps the asked share; what does not fit waits for a round
                got[k] += share.min(cap[k] - got[k]);
            }
            left = n - got.iter().sum::<u32>();
        }
    }
    got
}

/// Hash of the split of cell (level, i, j).
pub fn split_hash(seed: u32, face: u32, level: u32, i: u32, j: u32) -> [u32; 4] {
    pcg4d([i, j, face | level << 8, seed])
}

/// Stems of a root from the summed expectation of its leaves (1/256 stems), rounded up or down
/// by a hash so that the mean over roots is kept.
pub fn root_count(sum_q8: u32, open_leaves: u32, hash: u32) -> u32 {
    ((sum_q8 + (hash & 255)) >> 8).min(open_leaves)
}

/// Counts of one root at every level, coarse to fine: 1, 4, 16, 64, 256 and 1024 cells, each
/// level row by row. The finest level says which stem cells hold a stem.
pub struct RootCounts {
    n: [u16; NODES],
}

/// Offset of split depth `d` in [`RootCounts`].
const fn base(d: u32) -> usize {
    ((1usize << (2 * d)) - 1) / 3
}

impl RootCounts {
    /// The stems of root (i, j) by the weights of its site cells (row by row). `jitter` multiplies a node's weight
    /// by a hashed factor in 1/256 (its argument is the node's hash), which adds clustering at
    /// that node's size; site cells of weight 0 are closed.
    pub fn new(seed: u32, face: u32, i: u32, j: u32, sum_q8: u32, sites: &[u32; SITES], jitter: impl Fn(u32, u32) -> u32) -> Self {
        let mut w = [0u32; NODES];
        let mut cap = [0u16; NODES];
        for k in 0..LEAVES {
            let v = sites[k / SIDE / 2 * SITE_SIDE + k % SIDE / 2];
            w[base(DEPTH) + k] = v.min(1 << 20);
            cap[base(DEPTH) + k] = (v > 0) as u16;
        }
        for d in (0..DEPTH).rev() {
            let s = 1usize << d;
            for y in 0..s {
                for x in 0..s {
                    let k = base(d) + y * s + x;
                    for q in 0..4 {
                        let c = base(d + 1) + (2 * y + (q >> 1)) * 2 * s + 2 * x + (q & 1);
                        w[k] += w[c];
                        cap[k] += cap[c];
                    }
                }
            }
        }
        let level = ROOT_LEVEL as u32;
        let mut n = [0u16; NODES];
        n[0] = root_count(sum_q8, cap[0] as u32, split_hash(seed, face, level, i, j)[1]) as u16;
        for d in 0..DEPTH {
            let s = 1usize << d;
            for y in 0..s {
                for x in 0..s {
                    let k = base(d) + y * s + x;
                    if n[k] == 0 {
                        continue;
                    }
                    let h = split_hash(seed, face, level + d, (i << d) + x as u32, (j << d) + y as u32);
                    let c: [usize; 4] = std::array::from_fn(|q| base(d + 1) + (2 * y + (q >> 1)) * 2 * s + 2 * x + (q & 1));
                    let v: [u32; 4] = std::array::from_fn(|q| {
                        let v = w[c[q]];
                        if v == 0 { 0 } else { (((v as u64 * jitter(d + 1, h[2].rotate_left(8 * q as u32)) as u64) >> 8) as u32).max(1) }
                    });
                    let got = split(n[k] as u32, v, c.map(|c| cap[c] as u32), h[0]);
                    for q in 0..4 {
                        n[c[q]] = got[q] as u16;
                    }
                }
            }
        }
        RootCounts { n }
    }

    /// Stems of cell (x, y) of the `2^d` x `2^d` cells at depth `d` (level `ROOT_LEVEL + d`).
    pub fn at(&self, d: u32, x: usize, y: usize) -> u32 {
        self.n[base(d) + (y << d) + x] as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(k: u32) -> [u32; 4] {
        pcg4d([k, 1, 2, 3])
    }

    #[test]
    fn children_add_up_and_stay_within_room() {
        for k in 0..200_000u32 {
            let a = h(k);
            let b = h(k ^ 0x8000_0000);
            // weights over 22 bits of range, often zero
            let w = b.map(|v| if v & 3 == 0 { 0 } else { (v >> 10) >> (v >> 4 & 15) });
            let cap = a.map(|v| v % 65);
            let n = b[0] % (cap.iter().sum::<u32>() + 1);
            let got = split(n, w, cap, a[3]);
            assert_eq!(got.iter().sum::<u32>(), n, "w {w:?} cap {cap:?}");
            assert!((0..4).all(|q| got[q] <= cap[q]));
        }
    }

    #[test]
    fn a_child_gets_its_share_on_average() {
        let w = [1000u32, 3000, 500, 1500];
        let mut sum = [0u64; 4];
        for k in 0..60_000 {
            let g = split(7, w, [64; 4], h(k)[0]);
            for q in 0..4 {
                sum[q] += g[q] as u64;
                // systematic: never a whole stem away from the share
                assert!((g[q] as f64 - 7.0 * w[q] as f64 / 6000.0).abs() < 1.0);
            }
        }
        for q in 0..4 {
            let share = sum[q] as f64 / 60_000.0;
            assert!((share - 7.0 * w[q] as f64 / 6000.0).abs() < 0.02, "child {q}: {share}");
        }
    }

    #[test]
    fn every_level_of_a_root_holds_the_same_stems() {
        for k in 0..2_000u32 {
            let sites: [u32; SITES] = std::array::from_fn(|q| { let v = h(k * 256 + q as u32)[1]; if v & 7 == 0 { 0 } else { v >> 12 } });
            let c = RootCounts::new(5, 2, k, 77, h(k)[2] % 270_000, &sites, |_, h| 128 + (h & 255));
            let n = c.at(0, 0, 0);
            for d in 1..=DEPTH {
                let s = 1usize << d;
                for y in 0..s / 2 {
                    for x in 0..s / 2 {
                        let sum: u32 = (0..4).map(|q| c.at(d, 2 * x + (q & 1), 2 * y + (q >> 1))).sum();
                        assert_eq!(sum, c.at(d - 1, x, y));
                    }
                }
                let all: u32 = (0..s * s).map(|q| c.at(d, q % s, q / s)).sum();
                assert_eq!(all, n);
            }
            assert!((0..LEAVES).all(|q| c.at(DEPTH, q % SIDE, q / SIDE) <= (sites[q / SIDE / 2 * SITE_SIDE + q % SIDE / 2] > 0) as u32));
        }
    }
}
