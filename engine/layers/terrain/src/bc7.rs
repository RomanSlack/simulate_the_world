//! BC7 blocks for the albedo atlas: a quarter of the memory of `Rgba8UnormSrgb`, sampled and
//! filtered by the same hardware without a shader change.
//!
//! Two of the format's eight modes are enough for these pages. Mode 6 puts colour and alpha on
//! one line of 16 steps, which fits smooth land. Mode 5 gives alpha its own line, for coasts,
//! where coverage changes and colour does not. (Modes 1 and 7, two lines per block, doubled the
//! time and took the 99th percentile of the error only from 9 to 8 byte steps on level 11.)
//! Layout: Khronos Data Format Specification 1.3, chapter 20 (BPTC).

/// Interpolation weights (of 64) of 4 and 2 bit indices.
const W4: [u32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];
const W2: [u32; 4] = [0, 21, 43, 64];

type Block = [[u8; 4]; 16];

/// Texels (rows of 4) to one block, and its summed squared error in byte steps.
pub fn encode(px: &Block) -> ([u8; 16], u32) {
    let a = mode6(px);
    // half a step per value: nothing to gain
    if a.1 <= 16 {
        return a;
    }
    let b = mode5(px);
    if b.1 < a.1 { b } else { a }
}

/// Little-endian bit writer.
struct Bits(u128, u32);

impl Bits {
    fn put(&mut self, v: u32, n: u32) {
        self.0 |= (v as u128) << self.1;
        self.1 += n;
    }
}

fn lerp(a: u8, b: u8, w: u32) -> u8 {
    (((64 - w) * a as u32 + w * b as u32 + 32) >> 6) as u8
}

/// Ends of the line through `C` channels from `first`: the main axis of their covariance, cut at
/// the outermost texels.
fn line<const C: usize>(px: &Block, first: usize) -> [[f32; C]; 2] {
    let mut mean = [0f32; C];
    for p in px {
        for c in 0..C {
            mean[c] += p[first + c] as f32 / 16.0;
        }
    }
    let mut cov = [[0f32; C]; C];
    for p in px {
        let d: [f32; C] = std::array::from_fn(|c| p[first + c] as f32 - mean[c]);
        for a in 0..C {
            for b in 0..C {
                cov[a][b] += d[a] * d[b];
            }
        }
    }
    let top = (0..C).fold(0, |t, c| if cov[c][c] > cov[t][t] { c } else { t });
    let mut axis = cov[top];
    for _ in 0..4 {
        let next: [f32; C] = std::array::from_fn(|a| (0..C).map(|b| cov[a][b] * axis[b]).sum());
        let big = next.iter().fold(0f32, |m, v| m.max(v.abs()));
        if big <= 0.0 {
            return [mean, mean];
        }
        axis = next.map(|v| v / big);
    }
    let len2: f32 = axis.iter().map(|v| v * v).sum();
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for p in px {
        let t = (0..C).map(|c| (p[first + c] as f32 - mean[c]) * axis[c]).sum::<f32>() / len2;
        lo = lo.min(t);
        hi = hi.max(t);
    }
    [lo, hi].map(|t| std::array::from_fn(|c| mean[c] + t * axis[c]))
}

/// One line of a block: its stored ends (as decoded bytes), an index per texel, squared error.
struct Fit<const C: usize> {
    ends: [[u8; C]; 2],
    idx: [u8; 16],
    err: u32,
}

/// Fits a line to `C` channels from `first`. `store` rounds an end to what the mode can hold; the
/// ends are fitted again (least squares) to the indices found, twice.
fn fit<const C: usize, const N: usize>(px: &Block, first: usize, w: &[u32; N], store: impl Fn([f32; C]) -> [u8; C]) -> Fit<C> {
    let mut ends = line::<C>(px, first);
    let mut best = Fit { ends: [[0; C]; 2], idx: [0; 16], err: u32::MAX };
    for _ in 0..3 {
        let e = ends.map(&store);
        let d: [f32; C] = std::array::from_fn(|c| e[1][c] as f32 - e[0][c] as f32);
        let len2: f32 = d.iter().map(|v| v * v).sum();
        let k = if len2 > 0.0 { (N - 1) as f32 / len2 } else { 0.0 };
        let steps: [[u8; C]; N] = std::array::from_fn(|n| std::array::from_fn(|c| lerp(e[0][c], e[1][c], w[n])));
        let (mut idx, mut err) = ([0u8; 16], 0u32);
        // sums of the least squares fit: a and b are the weights of the two ends
        let (mut aa, mut ab, mut bb) = (0f32, 0f32, 0f32);
        let (mut pa, mut pb) = ([0f32; C], [0f32; C]);
        for (p, n) in px.iter().zip(&mut idx) {
            let t: f32 = (0..C).map(|c| (p[first + c] as f32 - e[0][c] as f32) * d[c]).sum();
            let i = ((t * k + 0.5).max(0.0) as usize).min(N - 1);
            *n = i as u8;
            let b = w[i] as f32 / 64.0;
            let a = 1.0 - b;
            aa += a * a;
            ab += a * b;
            bb += b * b;
            for c in 0..C {
                let v = p[first + c];
                err += (v.abs_diff(steps[i][c]) as u32).pow(2);
                pa[c] += a * v as f32;
                pb[c] += b * v as f32;
            }
        }
        if err < best.err {
            best = Fit { ends: e, idx, err };
        }
        let det = aa * bb - ab * ab;
        if err == 0 || det < 1e-3 {
            break;
        }
        ends = [std::array::from_fn(|c| (bb * pa[c] - ab * pb[c]) / det), std::array::from_fn(|c| (aa * pb[c] - ab * pa[c]) / det)];
    }
    // the format leaves out the top bit of the first index: turn the line round if it is set
    let last = N as u8 - 1;
    if best.idx[0] > last / 2 {
        best.ends.swap(0, 1);
        best.idx = best.idx.map(|i| last - i);
    }
    best
}

fn put_indices(b: &mut Bits, idx: &[u8; 16], bits: u32) {
    for (n, &i) in idx.iter().enumerate() {
        b.put(i as u32, if n == 0 { bits - 1 } else { bits });
    }
}

fn mode6(px: &Block) -> ([u8; 16], u32) {
    // 7 bits per channel and one low bit for the four channels of an end
    let f = fit::<4, 16>(px, 0, &W4, |v| {
        let with = |p: f32| v.map(|x| ((x - p) * 0.5 + 0.5).clamp(0.0, 127.0) as u8 * 2 + p as u8);
        let off = |q: [u8; 4]| -> f32 { (0..4).map(|c| (q[c] as f32 - v[c]).powi(2)).sum() };
        let (even, odd) = (with(0.0), with(1.0));
        if off(even) <= off(odd) { even } else { odd }
    });
    let mut b = Bits(1 << 6, 7);
    for c in 0..4 {
        for e in f.ends {
            b.put(e[c] as u32 >> 1, 7);
        }
    }
    for e in f.ends {
        b.put(e[0] as u32 & 1, 1);
    }
    put_indices(&mut b, &f.idx, 4);
    (b.0.to_le_bytes(), f.err)
}

fn mode5(px: &Block) -> ([u8; 16], u32) {
    // colour: 7 bits, widened by repeating the top bit; alpha: 8 bits
    let rgb = fit::<3, 4>(px, 0, &W2, |v| v.map(|x| (x * (127.0 / 255.0) + 0.5).clamp(0.0, 127.0) as u8).map(|q| (q << 1) | (q >> 6)));
    let a = fit::<1, 4>(px, 3, &W2, |v| v.map(|x| (x + 0.5).clamp(0.0, 255.0) as u8));
    let mut b = Bits(1 << 5, 8); // no channel swap
    for c in 0..3 {
        for e in rgb.ends {
            b.put(e[c] as u32 >> 1, 7);
        }
    }
    for e in a.ends {
        b.put(e[0] as u32, 8);
    }
    put_indices(&mut b, &rgb.idx, 2);
    put_indices(&mut b, &a.idx, 2);
    (b.0.to_le_bytes(), rgb.err + a.err)
}

/// Texels of a mode 5 or mode 6 block (the only ones [`encode`] writes). Checked against
/// Pillow 11's own decoder on 57,600 blocks of the v6-fall pages: no texel differs.
#[cfg(test)]
pub(crate) fn decode(block: &[u8; 16]) -> Block {
    let mut bits = u128::from_le_bytes(*block);
    let mode = bits.trailing_zeros();
    bits >>= mode + 1;
    let mut take = |n: u32| {
        let v = (bits & ((1 << n) - 1)) as u32;
        bits >>= n;
        v
    };
    let mut out = [[0u8; 4]; 16];
    // the two ends of each channel as bytes, then (channels, index weights) of each index list
    let mut e = [[0u32; 2]; 4];
    let lists: &[(std::ops::Range<usize>, &[u32])] = match mode {
        5 => {
            assert_eq!(take(2), 0, "no channel swap");
            for c in e.iter_mut().take(3) {
                *c = std::array::from_fn(|_| take(7)).map(|q: u32| (q << 1) | (q >> 6));
            }
            e[3] = std::array::from_fn(|_| take(8));
            &[(0..3, &W2), (3..4, &W2)]
        }
        6 => {
            e = std::array::from_fn(|_| std::array::from_fn(|_| take(7) << 1));
            let low = [take(1), take(1)];
            e = e.map(|c| [c[0] | low[0], c[1] | low[1]]);
            &[(0..4, &W4)]
        }
        _ => panic!("mode {mode}"),
    };
    for (chans, w) in lists {
        let n = w.len().trailing_zeros();
        for (k, o) in out.iter_mut().enumerate() {
            let w = w[take(if k == 0 { n - 1 } else { n }) as usize];
            for c in chans.clone() {
                o[c] = lerp(e[c][0] as u8, e[c][1] as u8, w);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(a: &Block, b: &Block) -> u32 {
        a.iter().flatten().zip(b.iter().flatten()).map(|(&x, &y)| (x.abs_diff(y) as u32).pow(2)).sum()
    }

    /// What the encoder says it stored is what the block decodes to, and ramps, flat land, a coast
    /// and open sea stay within two steps of 255.
    #[test]
    fn blocks_decode_to_their_texels() {
        let ramp: Block = std::array::from_fn(|n| [60 + n as u8, 70 + n as u8, 40 + n as u8 / 2, 255]);
        let flat: Block = [[91, 102, 57, 255]; 16];
        let coast: Block = std::array::from_fn(|n| [90, 101, 60, if n % 4 < 2 { 255 } else { 0 }]);
        let sea: Block = [[124, 124, 124, 0]; 16];
        for px in [ramp, flat, coast, sea] {
            let (block, err) = encode(&px);
            let got = decode(&block);
            assert_eq!(error(&px, &got), err);
            for (a, b) in px.iter().flatten().zip(got.iter().flatten()) {
                assert!(a.abs_diff(*b) <= 2, "{px:?} became {got:?}");
            }
        }
        // any input: the reported error is the real one, in both modes
        let mut s = 1u32;
        for _ in 0..2000 {
            let px: Block = std::array::from_fn(|_| {
                std::array::from_fn(|_| {
                    s = s.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
                    (s >> 24) as u8
                })
            });
            for (block, err) in [mode5(&px), mode6(&px)] {
                assert_eq!(error(&px, &decode(&block)), err);
            }
        }
    }
}
