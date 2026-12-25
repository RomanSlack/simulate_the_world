//! Sedges and native meadow grasses: water, beaked, Nebraska and Geyer's sedge, tufted hairgrass,
//! slender wheatgrass. Numbers, sources and what is only an estimate:
//! docs/research/species/bluegrass-sedges.md. Kentucky bluegrass is introduced and has no entry.
//!
//! A wet sedge meadow is a closed sward of single shoots on rhizomes. A `Tuft` here is the patch
//! of shoots the engine draws as one clump: `shoots` shoots spread over `base_r_m`, no gap between
//! tufts. Clones form sharp-edged patches of one species, 3 to 20 m wide ([`patch`]).

use super::spec::*;

// No measured spectrum exists for these sedges. Stand-ins: measured-optics.md.
const WET_GREEN: [f32; 3] = [0.092, 0.122, 0.060];
const YELLOW_GREEN: [f32; 3] = [0.108, 0.138, 0.046];
const BLUE_GREEN: [f32; 3] = [0.095, 0.125, 0.080];
const FESCUE: [f32; 3] = [0.085, 0.107, 0.046];
/// Clean cured grass (measured, mean of 7).
const TAWNY: [f32; 3] = [0.295, 0.201, 0.100];

pub const CAAQ: Species = Species { code: "CAAQ", name: "water sedge", green: WET_GREEN, green_t: 0.06, cured: TAWNY, cured_share: -0.85, head: [0.096, 0.103, 0.052], leaf_m: 0.38, culm_m: 0.55, width_m: 0.0040, base_r_m: 0.10, lean: [0.08, 0.45], droop: 0.8, crown_r_m: 0.21, leaves: 112, culms: 2, involute: false, head_type: 1 };
pub const CAUT: Species = Species { code: "CAUT", name: "beaked sedge", green: YELLOW_GREEN, green_t: 0.06, cured: TAWNY, cured_share: -0.85, head: [0.136, 0.153, 0.054], leaf_m: 0.52, culm_m: 0.80, width_m: 0.0070, base_r_m: 0.13, lean: [0.08, 0.50], droop: 0.9, crown_r_m: 0.29, leaves: 96, culms: 2, involute: false, head_type: 1 };
pub const CANE2: Species = Species { code: "CANE2", name: "Nebraska sedge", green: BLUE_GREEN, green_t: 0.06, cured: TAWNY, cured_share: -0.85, head: [0.088, 0.101, 0.064], leaf_m: 0.40, culm_m: 0.50, width_m: 0.0060, base_r_m: 0.11, lean: [0.12, 0.55], droop: 0.8, crown_r_m: 0.24, leaves: 80, culms: 2, involute: false, head_type: 1 };
/// Replaces today's entry: shorter and fewer culms, the rest is inside the measured range.
pub const CAGE2: Species = Species { code: "CAGE2", name: "Geyer’s sedge", green: [0.088, 0.110, 0.040], green_t: 0.06, cured: [0.26, 0.19, 0.081], cured_share: -0.85, head: [0.107, 0.115, 0.044], leaf_m: 0.29, culm_m: 0.26, width_m: 0.0026, base_r_m: 0.061, lean: [0.22, 0.65], droop: 1.1, crown_r_m: 0.16, leaves: 48, culms: 5, involute: false, head_type: 1 };
pub const DECE: Species = Species { code: "DECE", name: "tufted hairgrass", green: FESCUE, green_t: 0.06, cured: TAWNY, cured_share: -0.60, head: [0.230, 0.180, 0.115], leaf_m: 0.24, culm_m: 0.70, width_m: 0.0022, base_r_m: 0.07, lean: [0.20, 0.85], droop: 0.7, crown_r_m: 0.17, leaves: 128, culms: 14, involute: false, head_type: 2 };
pub const ELTR7: Species = Species { code: "ELTR7", name: "slender wheatgrass", green: [0.095, 0.130, 0.053], green_t: 0.10, cured: TAWNY, cured_share: -0.30, head: [0.150, 0.165, 0.080], leaf_m: 0.23, culm_m: 0.60, width_m: 0.0050, base_r_m: 0.05, lean: [0.15, 0.60], droop: 0.8, crown_r_m: 0.13, leaves: 36, culms: 9, involute: false, head_type: 1 };

pub const ALL: [&Species; 6] = [&CAAQ, &CAUT, &CANE2, &CAGE2, &DECE, &ELTR7];
pub const EXTRA: [&Extra; 6] = [&CAAQ_EXTRA, &CAUT_EXTRA, &CANE2_EXTRA, &CAGE2_EXTRA, &DECE_EXTRA, &ELTR7_EXTRA];
/// Leaves per shoot: the leaves of one shoot stand in three ranks on a sedge, two on a grass.
pub const LEAVES_PER_SHOOT: [u32; 6] = [4, 6, 4, 3, 3, 4];
/// Colour of the seed head alone. `Species::head` is the mean of the green culm and this, because
/// the engine paints both with one colour. Paint the head with this once the shader can.
pub const SPIKE: [[f32; 3]; 6] = [[0.100, 0.078, 0.042], [0.160, 0.165, 0.060], [0.075, 0.060, 0.036], [0.19, 0.14, 0.064], [0.25, 0.19, 0.125], [0.165, 0.170, 0.090]];

const MONTANE: &str = "Rocky Mountain Subalpine/Upper Montane Riparian Systems";
const MESIC: &str = "Rocky Mountain Subalpine-Montane Mesic Meadow";
// `stands`: density of a pure stand and its cover from straight above ([`cover`]).
pub const CAAQ_EXTRA: Extra = Extra { head_len_m: 0.12, head_width_m: 0.005, nod_rad: 0.1, awn_m: 0.0, spikelets: 6, pheno: [100., 135., 166., 298., 318.], leaf_range_m: [0.10, 0.60], culm_range_m: [0.20, 1.00], stands: &[(MONTANE, 32.0, 0.55)] };
pub const CAUT_EXTRA: Extra = Extra { head_len_m: 0.25, head_width_m: 0.010, nod_rad: 0.2, awn_m: 0.0, spikelets: 6, pheno: [100., 140., 175., 305., 325.], leaf_range_m: [0.20, 0.75], culm_range_m: [0.30, 1.20], stands: &[(MONTANE, 20.0, 0.65)] };
pub const CANE2_EXTRA: Extra = Extra { head_len_m: 0.12, head_width_m: 0.007, nod_rad: 0.1, awn_m: 0.0, spikelets: 4, pheno: [95., 150., 215., 298., 318.], leaf_range_m: [0.15, 0.65], culm_range_m: [0.20, 0.90], stands: &[(MONTANE, 25.0, 0.57)] };
pub const CAGE2_EXTRA: Extra = Extra { head_len_m: 0.022, head_width_m: 0.003, nod_rad: 0.0, awn_m: 0.0, spikelets: 1, pheno: [80., 120., 165., 366., 366.], leaf_range_m: [0.10, 0.50], culm_range_m: [0.10, 0.50], stands: &[(MESIC, 35.0, 0.29)] };
pub const DECE_EXTRA: Extra = Extra { head_len_m: 0.16, head_width_m: 0.10, nod_rad: 0.35, awn_m: 0.0, spikelets: 100, pheno: [100., 170., 215., 285., 305.], leaf_range_m: [0.08, 0.40], culm_range_m: [0.20, 1.20], stands: &[(MESIC, 25.0, 0.35)] };
pub const ELTR7_EXTRA: Extra = Extra { head_len_m: 0.11, head_width_m: 0.006, nod_rad: 0.0, awn_m: 0.0, spikelets: 14, pheno: [100., 165., 205., 235., 265.], leaf_range_m: [0.08, 0.35], culm_range_m: [0.30, 1.00], stands: &[(MESIC, 40.0, 0.28)] };

/// Leaves of earlier years, as the engine draws them (src/species.rs).
const WEATHERED: [f32; 3] = [0.195, 0.155, 0.112];
const WEATHERED_SHARE: f32 = 0.20;
/// Mean of the engine's blade taper 1 - t^3.
const TAPER: f32 = 0.75;

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// Integer draw in lo..=hi.
fn pick(h: u32, lo: u32, hi: u32) -> u32 {
    lo + ((h as u64 * (hi - lo + 1) as u64) >> 32) as u32
}

/// The tuft of species `k` (index in [`ALL`]) at an address.
pub fn tuft(k: usize, addr: [u32; 3], seed: u32) -> Tuft {
    let (s, x) = (ALL[k], EXTRA[k]);
    let h = pcg4d([addr[0], addr[1], addr[2], seed ^ (0x5ed6_e000 + k as u32)]);
    let g = pcg4d([h[0], h[1], h[2], h[3] ^ 0x9e37_79b9]);
    let size = 0.75 + 0.5 * unit(h[2]);
    Tuft {
        leaves: pick(h[0], s.leaves * 3 / 4, s.leaves * 5 / 4),
        culms: pick(h[1], s.culms / 2, s.culms + s.culms.div_ceil(2)),
        leaf_m: (s.leaf_m * size).clamp(x.leaf_range_m[0], x.leaf_range_m[1]),
        culm_m: (s.culm_m * size * (0.9 + 0.2 * unit(g[0]))).clamp(x.culm_range_m[0], x.culm_range_m[1]),
        base_r_m: s.base_r_m * (0.8 + 0.4 * unit(g[1])),
        crown_r_m: s.crown_r_m * size,
    }
}

/// One leaf: root offset from the tuft centre (m), azimuth, length, width, lean at the root (rad).
/// Along the leaf the lean grows to `lean * (1 + droop)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaf {
    pub root: [f32; 2],
    pub az: f32,
    pub len: f32,
    pub width: f32,
    pub lean: f32,
}

/// Leaf `i` of a tuft. Leaves come in shoots: one root point, blades in three ranks (sedges) or
/// two (grasses), 120 or 180 degrees apart.
pub fn leaf(k: usize, addr: [u32; 3], seed: u32, i: u32) -> Leaf {
    let (s, t) = (ALL[k], tuft(k, addr, seed));
    let (shoot, rank) = (i / LEAVES_PER_SHOOT[k], i % LEAVES_PER_SHOOT[k]);
    let a = pcg4d([addr[0], addr[1], addr[2] ^ (shoot << 8), seed ^ 0x5b00_7000]);
    let b = pcg4d([addr[0], addr[1], addr[2] ^ (i << 8), seed ^ 0x1eaf_0000]);
    let ranks = if k < 4 { 3 } else { 2 };
    let tau = std::f32::consts::TAU;
    let (r, th) = (t.base_r_m * unit(a[0]).sqrt(), tau * unit(a[1]));
    Leaf {
        root: [r * th.cos(), r * th.sin()],
        az: tau * (unit(a[2]) + (rank % ranks) as f32 / ranks as f32) + 0.5 * (unit(b[0]) - 0.5),
        len: t.leaf_m * (0.38 + 0.84 * unit(b[1])),
        width: s.width_m * (0.6 + 0.7 * unit(b[2])),
        lean: s.lean[0] + (s.lean[1] - s.lean[0]) * unit(b[3]),
    }
}

/// One spike of a sedge culm: place along the culm (1 = tip), length and width (m), male or female.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spike {
    pub at: f32,
    pub len: f32,
    pub width: f32,
    pub male: bool,
}

/// Per sedge: spikes (min, max), male ones on top (max), female length (min, max, m), width (m).
const SPIKES: [(u32, u32, u32, [f32; 2], f32); 4] = [(3, 7, 2, [0.012, 0.060], 0.0045), (4, 7, 3, [0.020, 0.100], 0.010), (3, 6, 2, [0.010, 0.050], 0.007), (1, 1, 1, [0.010, 0.035], 0.003)];

/// Spikes of culm `c`, top down; the count comes first. Sedges only (`k` < 4).
pub fn spikes(k: usize, addr: [u32; 3], seed: u32, c: u32) -> (usize, [Spike; 7]) {
    let (lo, hi, male, len, width) = SPIKES[k];
    let h = pcg4d([addr[0], addr[1], addr[2] ^ (c << 8), seed ^ 0x0591_7e00]);
    let (n, males) = (pick(h[0], lo, hi), pick(h[1], 1, male));
    let mut out = [Spike::default(); 7];
    // The spikes share the top of the culm: EXTRA.head_len_m of a mean culm.
    let span = EXTRA[k].head_len_m / ALL[k].culm_m;
    for i in 0..n {
        let g = pcg4d([h[0], h[1], h[2], i]);
        let is_male = i < males;
        out[i as usize] = Spike {
            at: 1.0 - span * (i as f32 + 0.5 * unit(g[0])) / n as f32,
            len: len[0] + (len[1] - len[0]) * unit(g[1]),
            width: width * (0.8 + 0.4 * unit(g[2])) * if is_male && n > 1 { 0.45 } else { 1.0 },
            male: is_male,
        };
    }
    (n as usize, out)
}

/// Mean clone patch, centimetres (maps of the Uinta meadows: 3 to 20 m).
const PATCH_CM: i64 = 800;

/// Species (index in [`ALL`]) of the clone at a point, or none in water too deep. Position in
/// centimetres, water above ground in millimetres (negative: water table below ground), elevation
/// in metres: integers only, so every machine picks the same plant. Patches are the cells of
/// scattered clone centres, so their edges are sharp and irregular.
pub fn patch(x_cm: i64, y_cm: i64, water_mm: i32, elev_m: i32, seed: u32) -> Option<usize> {
    if water_mm > 450 {
        return None;
    }
    let (ci, cj) = (x_cm.div_euclid(PATCH_CM), y_cm.div_euclid(PATCH_CM));
    let (mut best, mut key) = (i64::MAX, 0u32);
    for j in cj - 1..=cj + 1 {
        for i in ci - 1..=ci + 1 {
            let h = pcg4d([i as u32, j as u32, seed, 0xc10e_5eed]);
            let px = i * PATCH_CM + ((h[0] as i64 * PATCH_CM) >> 32);
            let py = j * PATCH_CM + ((h[1] as i64 * PATCH_CM) >> 32);
            let d = (px - x_cm).pow(2) + (py - y_cm).pow(2);
            if d < best {
                (best, key) = (d, h[2]);
            }
        }
    }
    // Percent of patches per species [CAAQ, CAUT, CANE2, CAGE2, DECE, ELTR7], wet to dry.
    let mut share: [u32; 6] = match water_mm {
        200.. => [0, 100, 0, 0, 0, 0],
        10..200 => [45, 55, 0, 0, 0, 0],
        -50..10 => [60, 15, 25, 0, 0, 0],
        -400..-50 => [15, 0, 25, 0, 45, 15],
        _ => [0, 0, 0, 10, 35, 55],
    };
    if elev_m > 2700 {
        share[0] += std::mem::take(&mut share[2]); // Nebraska sedge ends below the subalpine
    }
    if elev_m < 1830 {
        share[2] += std::mem::take(&mut share[1]); // beaked sedge starts at 1,830 m in Utah
    }
    let mut draw = pick(key, 0, 99);
    for (k, &s) in share.iter().enumerate() {
        if draw < s {
            return Some(k);
        }
        draw -= s;
    }
    None
}

/// Shoulders of a piecewise line through `knots` (day, value).
fn line(knots: &[(f32, f32)], day: f32) -> f32 {
    let mut a = knots[0];
    for &b in knots {
        if day < b.0 {
            return a.1 + (b.1 - a.1) * ((day - a.0) / (b.0 - a.0).max(1e-6)).clamp(0.0, 1.0);
        }
        a = b;
    }
    a.1
}

/// Elevation of the measured water sedge year, and Hopkins' law (as in stw-flowers).
const SITE_M: f32 = 3260.0;
const DAYS_PER_100M: f32 = 3.3;

/// Height of a sedge sward as a share of its peak: standing crop of the pure water sedge sites
/// SE-2 and SE-3 (15 July, 5 August, 2 September, 3 October), moved to `elev_m`.
pub fn height_share(day: f32, elev_m: f32) -> f32 {
    let km = (SITE_M - elev_m) / 100.0;
    let grown = line(&[(161.0, 0.10), (196.0, 0.565), (217.0, 0.80), (245.0, 1.0)], day + DAYS_PER_100M * km);
    grown * line(&[(245.0, 1.0), (276.0, 0.895), (300.0, 0.60)], day - 0.5 * DAYS_PER_100M * km)
}

/// Share of species `k`'s green leaves that have cured by `day` at `elev_m`. Autumn comes later
/// lower down; Geyer's sedge stays mostly green all winter.
pub fn cured_share(k: usize, day: f32, elev_m: f32) -> f32 {
    let late = 0.5 * DAYS_PER_100M * (SITE_M - elev_m) / 100.0;
    let (from, half, all, most) = [(248., 268., 288., 0.95), (255., 275., 295., 0.95), (250., 270., 290., 0.95), (250., 280., 310., 0.25), (258., 272., 290., 0.95), (222., 242., 262., 0.97)][k];
    line(&[(from, 0.0), (half, 0.5 * most), (all, most)], day - late)
}

/// Standing water in a pond-edge sedge stand by day of year, metres (site AQ, 3,085 m: at least
/// 0.30 in spring, 0.10 in autumn). The surface shows between the stems: share 1 - `cover`.
pub fn water_m(day: f32) -> f32 {
    line(&[(165.0, 0.30), (250.0, 0.10)], day)
}

/// Leaf area (one side) per ground area at `per_m2` tufts.
pub fn leaf_area_index(k: usize, per_m2: f32) -> f32 {
    let s = ALL[k];
    per_m2 * s.leaves as f32 * 0.80 * s.leaf_m * 0.95 * s.width_m * TAPER
}

/// Mean colour of a tuft on 25 June, by the area of leaves and culms (like the
/// engine's `clump_reflectance`, but with the mean leaf, 0.80 x 0.95 of the entry).
pub fn mean_reflectance(k: usize) -> [f32; 3] {
    let s = ALL[k];
    let (nl, nc) = (s.leaves as f32 * 0.80 * s.leaf_m * 0.95 * s.width_m, s.culms as f32 * s.culm_m * s.width_m * 0.45 * 1.4);
    std::array::from_fn(|c| ((s.green[c] * (1.0 - WEATHERED_SHARE) + WEATHERED[c] * WEATHERED_SHARE) * nl + s.head[c] * nc) / (nl + nc))
}

/// Share of the ground a stand hides seen from straight above, tufts at random on the ground. The
/// leaves of a tuft crowd in its core: the base plus 0.27 of the leaves' reach, fitted to painted
/// leaves (test `far_cover_and_colour_match_the_leaves`).
pub fn cover(k: usize, per_m2: f32) -> f32 {
    let s = ALL[k];
    let mean = 0.5 * (s.lean[0] + s.lean[1]) * (1.0 + 0.4 * s.droop); // area-weighted along the taper
    let flat = leaf_area_index(k, 1.0) * mean.sin();
    let core = std::f32::consts::PI * (s.base_r_m + 0.27 * 0.80 * s.leaf_m * mean.sin()).powi(2);
    1.0 - (-per_m2 * core * (1.0 - (-flat / core).exp())).exp()
}

#[cfg(test)]
#[allow(clippy::needless_range_loop, clippy::assertions_on_constants)]
mod tests {
    use super::*;

    const N: u32 = 4000;

    fn within(v: f32, r: [f32; 2]) -> bool {
        v >= r[0] - 1e-6 && v <= r[1] + 1e-6
    }

    /// Blade width range (m) and mean culm height range (m) of the table.
    const WIDTH: [[f32; 2]; 6] = [[0.002, 0.007], [0.004, 0.012], [0.003, 0.012], [0.001, 0.0035], [0.001, 0.004], [0.003, 0.008]];
    const CULM: [[f32; 2]; 6] = [[0.35, 0.68], [0.50, 1.00], [0.20, 0.90], [0.10, 0.35], [0.30, 1.00], [0.30, 0.75]];

    #[test]
    fn plants_stay_inside_the_table() {
        for k in 0..6 {
            let (mut culm, mut leaves) = (0.0, 0u32);
            for i in 0..N {
                let t = tuft(k, [i, 7, 3], 42);
                assert_eq!(t, tuft(k, [i, 7, 3], 42));
                assert!(within(t.leaf_m, EXTRA[k].leaf_range_m) && within(t.culm_m, EXTRA[k].culm_range_m), "{k} {t:?}");
                let l = leaf(k, [i, 7, 3], 42, i % t.leaves);
                assert!(within(l.width, WIDTH[k]), "{k} width {}", l.width);
                culm += t.culm_m / N as f32;
                leaves += t.leaves;
            }
            assert!(within(culm, CULM[k]), "{k} mean culm {culm}");
            let mean = leaves as f32 / N as f32;
            assert!((mean / ALL[k].leaves as f32 - 1.0).abs() < 0.03, "{k} leaves {mean}");
        }
    }

    #[test]
    fn swards_have_the_measured_shoots_and_leaf_area() {
        let shoots = |k: usize| EXTRA[k].stands[0].1 * ALL[k].leaves as f32 / LEAVES_PER_SHOOT[k] as f32;
        // Water sedge, Uinta sites SE-2 and SE-3 in summer: 770 to 1,000 stems per m^2.
        assert!((770.0..=1000.0).contains(&shoots(0)), "{}", shoots(0));
        // Standing crop 86 to 360 g/m^2 times 12.48 mm^2/mg.
        let lai = leaf_area_index(0, EXTRA[0].stands[0].1);
        assert!((1.07..=4.49).contains(&lai), "{lai}");
        for k in 0..6 {
            println!("{} shoots {:.0} leaf area {:.2} cover {:.2} colour {:?}", ALL[k].code, shoots(k), leaf_area_index(k, EXTRA[k].stands[0].1), cover(k, EXTRA[k].stands[0].1), mean_reflectance(k));
        }
    }

    #[test]
    fn far_cover_and_colour_match_the_leaves() {
        // Paint every leaf of a 5 m square, seen from above, on a 2 mm grid.
        const SIDE: f32 = 5.0;
        const G: usize = 2500;
        const CELL: f32 = SIDE / G as f32;
        let mut bad = 0;
        for k in 0..6 {
            let per_m2 = EXTRA[k].stands[0].1;
            let mut grid = vec![false; G * G];
            let (mut rgb, mut area) = ([0.0f64; 3], 0.0f64);
            for i in 0..(per_m2 * SIDE * SIDE).round() as u32 {
                let addr = [i, 1, k as u32];
                let p = pcg4d([i, k as u32, 5, 6]);
                let c = [unit(p[0]) * SIDE, unit(p[1]) * SIDE];
                let t = tuft(k, addr, 9);
                for j in 0..t.leaves {
                    let l = leaf(k, addr, 9, j);
                    let old = pick(pcg4d([i, j, k as u32, 77])[0], 0, 999) < (WEATHERED_SHARE * 1000.0) as u32;
                    let a = (l.len * l.width) as f64;
                    area += a;
                    let col = if old { WEATHERED } else { ALL[k].green };
                    (0..3).for_each(|c| rgb[c] += a * col[c] as f64);
                    // Mark the cells whose centre lies inside the leaf's outline.
                    let steps = (l.len / 0.004).ceil() as u32;
                    let (dx, dy) = (l.az.cos(), l.az.sin());
                    let root = [c[0] + l.root[0], c[1] + l.root[1]];
                    let mut out = 0.0;
                    for q in 0..steps {
                        let u = (q as f32 + 0.5) / steps as f32;
                        let run = l.len / steps as f32 * (l.lean * (1.0 + ALL[k].droop * u)).sin();
                        let half = 0.5 * l.width * (1.0 - u * u * u).max(0.08);
                        let mid = [root[0] + (out + 0.5 * run) * dx, root[1] + (out + 0.5 * run) * dy];
                        let r = ((0.5 * run + half) / CELL).ceil() as i32 + 1;
                        let (gx, gy) = ((mid[0] / CELL).floor() as i32, (mid[1] / CELL).floor() as i32);
                        for y in gy - r..=gy + r {
                            for x in gx - r..=gx + r {
                                let d = [(x as f32 + 0.5) * CELL - mid[0], (y as f32 + 0.5) * CELL - mid[1]];
                                if (d[0] * dx + d[1] * dy).abs() <= 0.5 * run && (d[1] * dx - d[0] * dy).abs() <= half {
                                    grid[y.rem_euclid(G as i32) as usize * G + x.rem_euclid(G as i32) as usize] = true;
                                }
                            }
                        }
                        out += run;
                    }
                }
                let a = (t.culms as f32 * t.culm_m * ALL[k].width_m * 0.45 * 1.4) as f64;
                area += a;
                (0..3).for_each(|c| rgb[c] += a * ALL[k].head[c] as f64);
            }
            let near = grid.iter().filter(|&&g| g).count() as f32 / (G * G) as f32;
            let far = cover(k, per_m2);
            println!("{} cover near {near:.3} far {far:.3}", ALL[k].code);
            bad += ((near / far - 1.0).abs() > 0.03 || (EXTRA[k].stands[0].2 - far).abs() > 0.015) as u32;
            for c in 0..3 {
                let (n, f) = ((rgb[c] / area) as f32, mean_reflectance(k)[c]);
                assert!((n / f - 1.0).abs() < 0.03, "{} colour {c}: near {n} far {f}", ALL[k].code);
            }
        }
        assert_eq!(bad, 0, "cover: near and far differ by more than 3 %, or the stand's cover is not the far one");
    }

    #[test]
    fn heads_carry_the_measured_spikes_and_colour() {
        let len = [[0.012, 0.060], [0.020, 0.100], [0.010, 0.050], [0.010, 0.035]];
        let count = [[3, 10], [4, 8], [3, 6], [1, 1]];
        for k in 0..4 {
            let (mut spike_a, mut culm_a) = (0.0f32, 0.0f32);
            for i in 0..N {
                let (n, s) = spikes(k, [i, 2, 3], 1, 0);
                assert!((count[k][0]..=count[k][1]).contains(&n));
                for s in &s[..n] {
                    assert!(within(s.len, len[k]) && s.at > 0.5 && s.at <= 1.0, "{k} {s:?}");
                    spike_a += s.len * s.width;
                }
                assert!(s[0].male);
                culm_a += tuft(k, [i, 2, 3], 1).culm_m * (ALL[k].width_m * 0.45).clamp(0.0011, 0.0028);
            }
            // `head` is the area mean of green culm and spikes.
            let w = spike_a / (spike_a + culm_a);
            for c in 0..3 {
                let mean = SPIKE[k][c] * w + ALL[k].green[c] * (1.0 - w);
                println!("{} head {c}: {mean:.3} (spikes {w:.2})", ALL[k].code);
                assert!((mean / ALL[k].head[c] - 1.0).abs() < 0.03, "{} {c}: {mean} {}", ALL[k].code, ALL[k].head[c]);
            }
        }
    }

    #[test]
    fn clones_are_patches_and_follow_the_water() {
        let count = |water: i32, elev: i32| {
            let mut n = [0u32; 6];
            for i in 0..10_000i64 {
                if let Some(k) = patch(i * 1013, (i * 7919) % 1_000_003, water, elev, 5) {
                    n[k] += 1;
                }
            }
            n
        };
        assert_eq!(count(300, 2700)[1], 10_000);
        assert_eq!(count(500, 2700), [0; 6]);
        let shore = count(100, 2700);
        assert!(shore[0] > 3500 && shore[1] > 4500, "{shore:?}");
        assert_eq!(count(0, 3000)[2], 0);
        assert_eq!(count(100, 1500)[1], 0);
        assert!(count(-200, 2400)[4] > 3500);
        // Patch width along a line: 3 to 20 m on the maps.
        let (mut runs, mut last) = (1, patch(0, 0, -200, 2400, 5));
        for x in 1..400_000i64 {
            let k = patch(x, 1234, -200, 2400, 5);
            runs += (k != last) as i32;
            last = k;
        }
        let mean_m = 4000.0 / runs as f32;
        println!("mean patch {mean_m} m");
        assert!((3.0..20.0).contains(&mean_m), "{mean_m}");
    }

    #[test]
    fn the_year_follows_the_uinta_plots() {
        for (day, want) in [(196.0, 0.565), (217.0, 0.80), (245.0, 1.0), (276.0, 0.895)] {
            assert!((height_share(day, 3260.0) - want).abs() < 0.01, "{day}");
        }
        assert!(height_share(176.0, 2700.0) > height_share(176.0, 3260.0));
        assert!(cured_share(0, 244.0, 3260.0) == 0.0 && cured_share(0, 290.0, 3260.0) > 0.9);
        assert!(cured_share(0, 268.0, 2700.0) < cured_share(0, 268.0, 3260.0));
        assert!(cured_share(3, 365.0, 2500.0) <= 0.25);
        assert!((water_m(150.0) - 0.30).abs() < 1e-6 && (water_m(260.0) - 0.10).abs() < 1e-6);
    }
}
