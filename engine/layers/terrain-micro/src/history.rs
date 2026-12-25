//! CPU twin of the ground history (ADR 0182, `shaders/include/ground_history.slang`): the same
//! integer steps, for the tests and for anyone who needs the field without a GPU.

/// Texels of a cell, of its rim, and of the whole patch that is computed.
pub const CORE: usize = 64;
pub const RIM: usize = 44;
pub const SIDE: usize = CORE + 2 * RIM;
/// Finest units (2^-11 m) per texel and per cell.
pub const TEXEL_UNITS: i32 = 64;
pub const CELL_UNITS: i32 = 4096;
/// Stride of each step.
pub const STRIDES: [i32; 20] = [4, 4, 4, 4, 4, 4, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1];
const WIND: [i32; 2] = [90, 60];

/// Bed height (1/64 mm); pebbles and litter (1024 = mean); water; movement; what stands here
/// and its shelter (0 to 255).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Texel {
    pub bed: i32,
    pub stone: i32,
    pub litter: i32,
    pub water: i32,
    pub moved: i32,
    pub stands: i32,
    pub shelter: i32,
}

fn mix(x: u32) -> u32 {
    let mut x = x ^ (x >> 16);
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// `s_hash` of soil_gen.slang.
pub fn hash(c: [i32; 2], salt: u32) -> u32 {
    mix(salt ^ mix(c[0] as u32 ^ mix(c[1] as u32 ^ 0x9E37_79B9)))
}

fn noise(p: [i32; 2], k: u32, salt: u32) -> i32 {
    let c = p.map(|v| v >> k);
    let w = p.map(|v| {
        let f = ((v & ((1 << k) - 1)) << 8) >> k;
        (f * f * (768 - 2 * f)) >> 16
    });
    let v = |x, y| (hash([c[0] + x, c[1] + y], salt) & 255) as i32 - 128;
    ((v(0, 0) * (256 - w[0]) + v(1, 0) * w[0]) * (256 - w[1]) + (v(0, 1) * (256 - w[0]) + v(1, 1) * w[0]) * w[1]) >> 16
}

fn start(p: [i32; 2], seed: u32, (stands, shelter): (i32, i32)) -> Texel {
    let n = |k, salt| noise(p, k, seed ^ salt);
    Texel {
        bed: 12 * n(13, 0x11) + 9 * n(11, 0x12) + 7 * n(10, 0x13) + 5 * n(9, 0x14) + 4 * n(8, 0x15) + 3 * n(7, 0x16) + 3 * shelter,
        stone: 1024 + 4 * n(10, 0x21) + 3 * n(12, 0x22),
        litter: 1024,
        water: 0,
        moved: 0,
        stands,
        shelter,
    }
}

/// The history of the `core` x `core` texels from texel `first` on (texel (0, 0) starts at the
/// region's origin; cell (i, j) is `patch([64 * i, 64 * j], 64, ..)`). `slope(p)`: rise per texel
/// (1/64 mm) toward east and north; `stands(p)`: what blocks at `p` and its shelter. Row by row.
pub fn patch(first: [i32; 2], core: usize, seed: u32, slope: impl Fn([i32; 2]) -> [i32; 2], stands: impl Fn([i32; 2]) -> (i32, i32)) -> Vec<Texel> {
    let side = (core + 2 * RIM) as i32;
    let at = |i: i32| [0, 1].map(|a| (first[a] + [i % side, i / side][a] - RIM as i32) * TEXEL_UNITS + TEXEL_UNITS / 2);
    let tilt: Vec<_> = (0..side * side).map(|i| slope(at(i))).collect();
    let mut a: Vec<Texel> = (0..side * side).map(|i| start(at(i), seed, stands(at(i)))).collect();
    for s in STRIDES {
        a = (0..side * side)
            .map(|i| {
                let (x, y) = (i % side, i / side);
                let t = a[i as usize];
                let mut r = t;
                for k in [0, 1, 2, 3, 5, 6, 7, 8] {
                    let o = [k % 3 - 1, k / 3 - 1];
                    let (u, v) = ((x + o[0] * s).clamp(0, side - 1), (y + o[1] * s).clamp(0, side - 1));
                    give(&mut r, &t, &a[(v * side + u) as usize], o, s, tilt[i as usize]);
                }
                let cover = (t.shelter + (t.litter >> 4) + (t.stone >> 5)).min(255);
                r.bed += (cover - 110) >> 3;
                r.stone = r.stone.clamp(0, 32767);
                r.litter = r.litter.clamp(0, 32767);
                r.water = (r.water + 64).clamp(0, 32767);
                r.moved = r.moved.min(32767);
                r
            })
            .collect();
    }
    let row = |y: usize| &a[(y + RIM) * side as usize + RIM..][..core];
    (0..core).flat_map(row).copied().collect()
}

/// Pebble cover over its mean for pebbles `s` (1 = mean); `h_stones` of soil_gen.slang.
pub fn stones(s: f32) -> f32 {
    0.83 * (s * s).min(3.5)
}

/// Litter cover for the survey's litter `mean` where the history holds `l` (1 = mean); `h_litter`
/// of soil_gen.slang.
pub fn litter(mean: f32, l: f32) -> f32 {
    (0.72 * mean * l.min(3.0)).min(1.0)
}

/// `gh_move`: what `a` gains from its neighbour `n`, added to `r`.
fn give(r: &mut Texel, a: &Texel, n: &Texel, o: [i32; 2], s: i32, slope: [i32; 2]) {
    let open = ((255 - a.stands.max(n.stands)) * if o[0] != 0 && o[1] != 0 { 181 } else { 256 }) >> 8;
    let dz = (n.bed - a.bed) / s + slope[0] * o[0] + slope[1] * o[1];
    let (g, sg) = if dz > 0 { (n, 1) } else { (a, -1) };
    let steep = dz.abs().min(255);
    let q = (((g.water * steep) >> 8) * open) >> 11;
    r.water += sg * q;
    let d = (n.bed - a.bed).clamp(-400, 400);
    let e = (((d.abs() * (6 + (g.water >> 5).min(40))) >> 4) * open) >> 13;
    r.bed += if d > 0 { e } else { -e };
    r.stone += sg * (((((g.stone * steep) >> 8) * (g.water - 220).clamp(0, 800)) >> 10) * open >> 10);
    let dl = dz - WIND[0] * o[0] - WIND[1] * o[1];
    let (gl, sl) = if dl > 0 { (n, 1) } else { (a, -1) };
    r.litter += sl * ((((((gl.litter * dl.abs().min(255)) >> 8) * open) >> 11) * (270 - gl.shelter)) >> 8);
    r.moved += q + 4 * e;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made-up tufts, one in three cells of 0.25 m, stem base 2 to 6 cm.
    fn tufts(p: [i32; 2]) -> (i32, i32) {
        let c = p.map(|v| v >> 9);
        let (mut stands, mut shelter) = (0f64, 0f64);
        for k in 0..9 {
            let c = [c[0] + k % 3 - 1, c[1] + k / 3 - 1];
            let h = hash(c, 9);
            if h % 8 == 0 {
                let d = |a: usize| f64::from(p[a] - (c[a] << 9) - (h >> (8 + 8 * a) & 255) as i32 * 2) / 2048.0;
                let (d, r) = (d(0).hypot(d(1)), 0.02 + 0.04 * f64::from(h >> 24) / 255.0);
                stands = stands.max((1.5 - d / r).clamp(0.0, 1.0));
                shelter = shelter.max((1.0 - (d - r) / (1.6 * r + 0.09)).clamp(0.0, 1.0));
            }
        }
        ((255.0 * stands).round() as i32, (255.0 * shelter).round() as i32)
    }
    /// A slope that turns and steepens over the metres, `k` / 64 mm a texel.
    fn hill(k: i32) -> impl Fn([i32; 2]) -> [i32; 2] {
        move |p| [k + (p[1] >> 7), k / 2 - (p[0] >> 7)]
    }

    #[test]
    fn neighbours_agree_and_a_second_run_gives_the_same() {
        // two cells computed alone against the pair in one patch, across the origin
        let (seed, hill) = (0x5eed, hill(150));
        let pair = patch([-64, -64], 2 * CORE, seed, &hill, tufts);
        for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let one = patch([-64 + 64 * i as i32, -64 + 64 * j as i32], CORE, seed, &hill, tufts);
            for y in 0..CORE {
                let r = (y + CORE * j) * 2 * CORE + CORE * i;
                assert_eq!(one[y * CORE..][..CORE], pair[r..r + CORE], "cell {i} {j} row {y}");
            }
        }
        assert_eq!(pair, patch([-64, -64], 2 * CORE, seed, &hill, tufts));
    }

    #[test]
    fn the_mean_colour_stays() {
        // measured-optics.md: foothill soil, decomposed grass litter; the survey's mean stone
        let (soil, straw, stone) = ([0.150f32, 0.110, 0.073], [0.166, 0.123, 0.080], [0.233, 0.188, 0.148]);
        let mix = |c: usize, st: f32, li: f32| (soil[c] * (1.0 - li) + straw[c] * li) * (1.0 - st) + stone[c] * st;
        for k in [0, 60, 400] {
            let f = patch([1000, -3000], 6 * CORE, 7, hill(k), tufts);
            let mean = |g: &dyn Fn(&Texel) -> f32| f.iter().map(g).sum::<f32>() / f.len() as f32;
            let (s, l) = (mean(&|t| t.stone as f32 / 1024.0), mean(&|t| t.litter as f32 / 1024.0));
            assert!((s - 1.0).abs() < 0.12 && (l - 1.0).abs() < 0.05, "slope {k}: stone {s}, litter {l}");
            for c in 0..3 {
                let now = mean(&|t| mix(c, 0.35 * stones(t.stone as f32 / 1024.0), litter(0.57, t.litter as f32 / 1024.0)));
                let flat = mix(c, 0.35, 0.72 * 0.57);
                assert!((now / flat - 1.0).abs() < 0.03, "slope {k} channel {c}: {now} against {flat}");
            }
        }
    }

    #[test]
    fn things_lie_where_a_cause_put_them() {
        let f = patch([0, 0], 4 * CORE, 3, hill(100), tufts);
        let mean = |keep: &dyn Fn(&Texel) -> bool, g: &dyn Fn(&Texel) -> i32| {
            let v: Vec<_> = f.iter().filter(|t| keep(t)).map(|t| f64::from(g(t))).collect();
            v.iter().sum::<f64>() / v.len() as f64
        };
        let (at_stems, open) = (mean(&|t| t.shelter > 128 && t.stands < 64, &|t| t.litter), mean(&|t| t.shelter == 0, &|t| t.litter));
        assert!(at_stems > 1.2 * open, "litter at stems {at_stems}, in the open {open}");
        let (wet, dry) = (mean(&|t| t.water > 1700, &|t| t.stone), mean(&|t| t.water < 900, &|t| t.stone));
        assert!(wet > 1.2 * dry, "pebbles in rills {wet}, on rises {dry}");
    }
}
