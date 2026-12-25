//! How many plants stand where on the valley floor (ADR 0103): the CPU side of
//! `shaders/include/steppe.slang`. The densities become bytes here, so which cell holds a plant is
//! an integer comparison on the GPU. The formulas repeat `stands`, `pan_share`, `shrub_share` and
//! `tuft_share` of the shader, which uses them for the mean of plants too small to draw.

use stw_ecology::landcover::LandCover;
use stw_procgen_core::noise::pcg3d;

fn cell_noise(x: i64, y: i64, seed: u32) -> f32 {
    (pcg3d([x as u32, y as u32, seed])[0] >> 8) as f32 / 16_777_216.0
}

/// Value noise in [-1, 1] of wavelength 2^shift units.
fn field(i: u32, j: u32, shift: u32, seed: u32) -> f32 {
    let split = |v: u32| {
        let f = (v & ((1 << shift) - 1)) as f32 / (1u32 << shift) as f32;
        ((v >> shift) as i64, f * f * (3.0 - 2.0 * f))
    };
    let ((x, u), (y, v)) = (split(i), split(j));
    let row = |y: i64| cell_noise(x, y, seed) * (1.0 - u) + cell_noise(x + 1, y, seed) * u;
    (row(y) * (1.0 - v) + row(y + 1) * v) * 2.0 - 1.0
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Shrub cover, moisture, salt and steppe share at a lattice point, bilinear between cell centres.
fn cover_at(c: &LandCover, i: u32, j: u32) -> [f32; 4] {
    let at = |v: u32, o: u32, n: u32| {
        let x = v as f64 / 16384.0 - o as f64 - 0.5;
        let k = |d: f64| (x.floor() + d).clamp(0.0, n as f64 - 1.0) as usize;
        (k(0.0), k(1.0), (x - x.floor()) as f32)
    };
    let ((x0, x1, u), (y0, y1, v)) = (at(i, c.origin[0], c.size[0]), at(j, c.origin[1], c.size[1]));
    let px = |x: usize, y: usize, k: usize| c.rgba[(y * c.size[0] as usize + x) * 4 + k] as f32 / 255.0;
    let c: [f32; 4] = std::array::from_fn(|k| {
        (px(x0, y0, k) * (1.0 - u) + px(x1, y0, k) * u) * (1.0 - v) + (px(x0, y1, k) * (1.0 - u) + px(x1, y1, k) * u) * v
    });
    let part = c[3].max(1.0 / 255.0); // the map's shares are of the whole cell
    [c[0] / part, c[1] / part, c[2] / part, c[3]]
}

/// Shares of cells holding a sagebrush and a tussock at (i, j), in 1/256, over the whole cell: the
/// shader draws every plant it hits whole, whatever part of the cell is steppe. `tilt`: 1 - cos of the
/// ground's slope; plants thin out from 18 to 26 degrees, so none is cut where the steppe ends.
/// Third byte: how tall the sagebrush here is, since what came up together after a fire is one size
/// (18 to 70 m patches; a design, no map was found). Big plants stand further apart.
pub fn densities(cover: &LandCover, i: u32, j: u32, tilt: f32) -> [u8; 4] {
    let gentle = 1.0 - smoothstep(0.05, 0.10, tilt);
    let lc = cover_at(cover, i, j);
    let s = 0x51a7;
    let x = field(i, j, 16, s) + 0.65 * field(i, j, 15, s + 1) + 0.45 * field(i, j, 14, s + 2) + 0.32 * field(i, j, 13, s + 3);
    let stand = x * 1.25 / (0.30 + x.abs());
    let open = 1.0 - smoothstep(0.70, 1.00, lc[2] - 0.35 * stand);
    let size = (0.5 + 0.50 * field(i, j, 15, 0x51b0) + 0.35 * field(i, j, 14, 0x51b1) + 0.25 * field(i, j, 13, 0x51b2)).clamp(0.0, 1.0);
    let shrub = ((0.62 * lc[0] + 0.03) * (1.0 + 0.95 * stand)).clamp(0.0, 1.0) * open * lc[3] * gentle * (1.18 - 0.36 * size);
    let tuft = (0.62 + 0.35 * lc[1] - 0.25 * lc[2] - 0.12 * stand).clamp(0.0, 1.0) * (1.0 - 0.9 * (1.0 - open)) * lc[3] * gentle;
    [shrub, tuft, size, 0.0].map(|d| (d * 255.0 + 0.5) as u8)
}

/// One sagebrush of the standing steppe, as `march` of the shader places it.
#[derive(Clone, Copy, Debug)]
pub struct Bush {
    /// Lattice point of its foot, finest units.
    pub ij: [f64; 2],
    pub h: f32,
    pub r: f32,
    /// Per plant, [0, 1): its colour.
    pub tone: f32,
    /// At distance d the shader draws it where `u < smoothstep(sage_near, d)`, else `shrubs` does.
    pub u: f32,
    pub seed: u32,
}

/// The sagebrush within `radius` (m) of the lattice point `at`: the CPU side of `march`, both
/// lattices, bit for bit in what exists. `unit`: edge of a finest unit here (m). `density`:
/// [`densities`] at the node (I, J), multiples of 4096 units.
///
/// The sizes are those of `steppe_sage.z`, from cause-midband (25 Dec): mean height 0.69 m against
/// medians of 0.60 m on the benches and 0.80 m on the floor (Utah DWR range trend), 14% cover at
/// ecology's big sagebrush share of 0.50, where stands have 10 to 25% (LANDFIRE BpS 11250).
pub fn bushes(at: [f64; 2], unit: f64, radius: f64, density: impl Fn(u32, u32) -> [u8; 4]) -> Vec<Bush> {
    let half = |x: u32| (x & 65535) as f32 / 65536.0;
    let cam = at.map(|v| v.floor() as u32);
    let fr = at.map(|v| v.fract());
    let mut nodes = std::collections::HashMap::new();
    let mut out = Vec::new();
    for turned in [false, true] {
        let (shift, unit) = if turned { (12u32, unit * 0.2) } else { (10, unit) };
        let (c, f) = if turned {
            let (x, y) = (cam[0], cam[1]);
            let c = [x.wrapping_mul(4).wrapping_add(y.wrapping_mul(3)), y.wrapping_mul(4).wrapping_sub(x.wrapping_mul(3))];
            (c, [4.0 * fr[0] + 3.0 * fr[1], 4.0 * fr[1] - 3.0 * fr[0]])
        } else {
            (cam, fr)
        };
        let size = 1i64 << shift;
        let o = c.map(|v| (v as i64) & (size - 1));
        let cell_m = size as f64 * unit;
        let reach = (radius / cell_m).ceil() as i64 + 1;
        for y in -reach..=reach {
            for x in -reach..=reach {
                let id = [(c[0] >> shift).wrapping_add(x as u32), (c[1] >> shift).wrapping_add(y as u32)];
                let r = pcg3d([id[0], id[1], 0x5b1d + shift * 64]);
                let corner = [x * size - o[0], y * size - o[1]];
                let k = if turned { [(4 * corner[0] - 3 * corner[1]).div_euclid(25), (3 * corner[0] + 4 * corner[1]).div_euclid(25)] } else { corner };
                let n = [0, 1].map(|a| (cam[a] as i64 + k[a] + (r[a + 1] & 4095) as i64) as u32 >> 12);
                let node = *nodes.entry(n).or_insert_with(|| density(n[0] << 12, n[1] << 12));
                if (r[0] >> 24) as u8 >= node[0] {
                    continue;
                }
                let tall = (0.80 * half(r[0] >> 8) + 0.55 * node[2] as f32 / 255.0 - 0.175).clamp(0.0, 1.0);
                let h = 0.38 + (1.0 - 0.38) * tall; // SHRUB_H 1.0
                let rad = (h * (0.74 + 0.12 * half(r[1] >> 16))).min(0.47 * cell_m as f32);
                let room = 0.5 - rad as f64 / cell_m;
                let q = [half(r[1]), half(r[2] >> 16)].map(|v| 0.5 + (v as f64 * 2.0 - 1.0) * room);
                let off = [(x as f64 + q[0]) * size as f64 - o[0] as f64 - f[0], (y as f64 + q[1]) * size as f64 - o[1] as f64 - f[1]];
                if off[0].hypot(off[1]) * unit > radius {
                    continue;
                }
                let e = if turned { [(4.0 * off[0] - 3.0 * off[1]) / 25.0, (3.0 * off[0] + 4.0 * off[1]) / 25.0] } else { off };
                out.push(Bush { ij: [at[0] + e[0], at[1] + e[1]], h, r: rad, tone: half(r[2]), u: half(pcg3d(r)[1]), seed: r[0] ^ r[1].rotate_left(13) ^ r[2].rotate_left(7) });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mean(c: &LandCover) -> [f64; 2] {
        let mut m = [0.0; 2];
        for k in 0..10_000u32 {
            let d = densities(c, 16384 * 40 + (k % 100) * 9973, 16384 * 40 + (k / 100) * 9973, 0.0);
            m[0] += d[0] as f64 / 2.55e6;
            m[1] += d[1] as f64 / 2.55e6;
        }
        m
    }

    #[test]
    fn salt_opens_pans_and_brush_lines_channels() {
        let flat = |v: [u8; 4]| LandCover { face: 4, origin: [0, 0], size: [256, 256], rgba: v.repeat(256 * 256) };
        let (steppe, salt, brush) = (mean(&flat([115, 40, 13, 255])), mean(&flat([66, 13, 191, 255])), mean(&flat([215, 240, 0, 255])));
        assert!(salt[0] < 0.6 * steppe[0] && salt[1] < 0.7 * steppe[1], "{salt:?} {steppe:?}");
        assert!(brush[0] > 1.4 * steppe[0], "{brush:?} {steppe:?}");
        assert_eq!(densities(&flat([115, 40, 13, 255]), 16384 * 40, 16384 * 40, 0.12)[..2], [0, 0]);
        assert!((0.15..0.5).contains(&steppe[0]), "{steppe:?}");
    }

    /// The same plants from two camera positions, sized as the shader's.
    #[test]
    fn bushes_do_not_move_with_the_camera() {
        let dens = |_: u32, _: u32| [90u8, 0, 128, 0];
        let unit = 0.0023;
        let at = [3_000_000_123.25, 1_234_567_890.75];
        let a = bushes(at, unit, 40.0, dens);
        let b = bushes([at[0] + 3777.5, at[1] - 2911.25], unit, 40.0, dens);
        let mut same = 0;
        for p in a.iter().filter(|p| ((p.ij[0] - at[0]).hypot(p.ij[1] - at[1])) * unit < 25.0) {
            let q = b.iter().find(|q| q.seed == p.seed && q.u == p.u).expect("same plant");
            assert!((q.ij[0] - p.ij[0]).abs() < 0.01 && (q.ij[1] - p.ij[1]).abs() < 0.01 && q.h == p.h && q.r == p.r, "{p:?} {q:?}");
            assert!((0.38..=1.0).contains(&p.h));
            same += 1;
        }
        // two lattices of 5.5 and 3.6 m^2 cells, 90/256 of them taken
        let want = 90.0 / 256.0 * std::f64::consts::PI * 625.0 * (1.0 / (1024.0 * unit).powi(2) + 1.0 / (4096.0 * 0.2 * unit).powi(2));
        assert!((same as f64 / want - 1.0).abs() < 0.2, "{same} of {want}");
    }

    /// `bushes` repeats these lines of the shader: whoever changes one changes both.
    #[test]
    fn bushes_repeat_the_shader() {
        let src = include_str!("../shaders/include/steppe.slang");
        for line in [
            "static const float SHRUB_H = 1.0;",
            "uint3 r = pcg3d(uint3(asuint(id.x), asuint(id.y), (shrub ? 0x5b1du : 0x7u) + shift * 64u));",
            "bool grows = (r.x >> 24u) < (shrub ? node.x : node.y);",
            "float tall = half01(r.x >> 8u), wide = half01(r.y >> 16u), tone = half01(r.z);",
            "tall = saturate(0.80 * tall + 0.55 * float(node.z) / 255.0 - 0.175);",
            "F.steppe_sage.z > 0.0 ? lerp(0.38, SHRUB_H, tall)",
            "F.steppe_sage.z > 0.0 ? lerp(0.74, 0.86, wide)",
            "float2 cu = c + 0.5 + (float2(half01(r.y), half01(r.z >> 16u)) * 2.0 - 1.0) * room;",
            "grows = half01(pcg3d(r).y) < smooth01(F.steppe_sage.x, F.steppe_sage.y, length(foot));",
            "march(la, b, v, len, up, false, true, fm, 10u, 30u)",
            "march(lb, b, v, reach(h, len), up, true, true, fm, 12u, 36u)",
        ] {
            assert!(src.contains(line), "steppe.slang changed: {line}");
        }
    }

    /// A big sagebrush community (map share 0.50) stands 0.6 to 0.8 m tall and covers 10 to 25% of
    /// the ground, and the shader's mean for plants too small to draw covers as much from above.
    #[test]
    fn bushes_cover_what_a_stand_does() {
        let land = LandCover { face: 4, origin: [0, 0], size: [256, 256], rgba: [128, 76, 13, 255].repeat(256 * 256) };
        let (unit, reach) = (0.0023, 15.0);
        let (mut n, mut h, mut plan, mut spots) = (0.0, 0.0, 0.0, 0.0);
        for k in 0..400 {
            let at = [16384.0 * 40.0 + (k % 20) as f64 * 99_730.0, 16384.0 * 40.0 + (k / 20) as f64 * 99_730.0];
            for b in bushes(at, unit, reach, |i, j| densities(&land, i, j, 0.0)) {
                (n, h, plan) = (n + 1.0, h + b.h as f64, plan + std::f64::consts::PI * (b.r * b.r) as f64);
            }
            spots += std::f64::consts::PI * reach * reach;
        }
        let (tall, cover) = (h / n, 1.0 - (-plan / spots).exp());
        eprintln!("{:.3} per m2, {tall:.3} m tall, cover {cover:.3}", n / spots);
        assert!((0.60..0.80).contains(&tall) && (0.10..0.25).contains(&cover), "{tall} m, {cover}");
        // steppe.slang `fs` straight down, at the mean share of cells with a bush
        let share = n / spots / (1.0 / (1024.0 * unit).powi(2) + 1.0 / (4096.0 * 0.2 * unit).powi(2));
        let mean = 1.0 - (-share * 1.07 * 0.50).exp();
        assert!((mean / cover - 1.0).abs() < 0.12, "drawn {cover}, mean {mean}");
    }

    /// A cell half steppe, half forest grows half the plants of a whole one.
    #[test]
    fn mixed_cells_grow_the_steppe_of_their_part() {
        let flat = |v: [u8; 4]| LandCover { face: 4, origin: [0, 0], size: [256, 256], rgba: v.repeat(256 * 256) };
        let (all, half) = (mean(&flat([128, 40, 12, 255])), mean(&flat([64, 20, 6, 128])));
        assert!((0..2).all(|k| (all[k] * 128.0 / 255.0 - half[k]).abs() < 0.02), "{all:?} {half:?}");
    }
}
