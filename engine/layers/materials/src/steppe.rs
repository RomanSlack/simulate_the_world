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

    /// A cell half steppe, half forest grows half the plants of a whole one.
    #[test]
    fn mixed_cells_grow_the_steppe_of_their_part() {
        let flat = |v: [u8; 4]| LandCover { face: 4, origin: [0, 0], size: [256, 256], rgba: v.repeat(256 * 256) };
        let (all, half) = (mean(&flat([128, 40, 12, 255])), mean(&flat([64, 20, 6, 128])));
        assert!((0..2).all(|k| (all[k] * 128.0 / 255.0 - half[k]).abs() < 0.02), "{all:?} {half:?}");
    }

    /// The shader works out the mean of plants too small to draw from its own copy of these formulas:
    /// brought to one spelling, both copies are the same text.
    #[test]
    fn the_shader_has_the_same_formulas() {
        let plain = |s: &str, names: &[(&str, &str)]| {
            let s = s.split_whitespace().collect::<String>();
            names.iter().fold(s, |s, (a, b)| s.replace(a, b))
        };
        let gpu = plain(
            include_str!("../shaders/include/steppe.slang"),
            &[("lc.x", "lc[0]"), ("lc.y", "lc[1]"), ("lc.z", "lc[2]"), ("octave(du,", "field("), (",along)", ")"), ("seed", "s"), ("u,", ","), ("u)", ")")],
        );
        let cpu = plain(include_str!("steppe.rs").split("#[cfg(test)]").next().unwrap(), &[("x.abs()", "abs(x)"), ("field(i,j,", "field(")]);
        for f in [
            "field(16,s)+0.65*field(15,s+1)+0.45*field(14,s+2)+0.32*field(13,s+3)", // stands
            "x*1.25/(0.30+abs(x))",
            "smoothstep(0.70,1.00,lc[2]-0.35*stand)", // pan_share
            "(0.62*lc[0]+0.03)*(1.0+0.95*stand)",     // shrub_share
            "0.62+0.35*lc[1]-0.25*lc[2]-0.12*stand",  // tuft_share
        ] {
            assert!(gpu.contains(f), "steppe.slang no longer says {f}");
            assert!(cpu.contains(f), "steppe.rs no longer says {f}");
        }
        assert!(gpu.contains("stands(du,0x51a7,along)") || gpu.contains("stands(du,0x51a7)"));
        assert!(cpu.contains("lets=0x51a7;"));
    }
}
