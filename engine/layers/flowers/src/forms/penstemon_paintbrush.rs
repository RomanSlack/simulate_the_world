//! Penstemons and paintbrushes of the Wasatch, held to the table in
//! `docs/research/species/penstemon-paintbrush.md`. Every count and kind comes from integer
//! hashes of (plant address, seed, stem); floats only shape what exists.

use super::spec::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Penstemon cyananthus var. cyananthus.
    WasatchPenstemon,
    /// Penstemon humilis var. brevifolius, the mat of the high ledges.
    LedgePenstemon,
    /// Castilleja linariifolia.
    WyomingPaintbrush,
    /// Castilleja chromosa (USDA: C. angustifolia var. dubia).
    DesertPaintbrush,
    /// Castilleja rhexiifolia.
    RosyPaintbrush,
}
use Kind::*;
pub const KINDS: [Kind; 5] = [WasatchPenstemon, LedgePenstemon, WyomingPaintbrush, DesertPaintbrush, RosyPaintbrush];

const GREEN: [f32; 4] = [0.085, 0.118, 0.044, 0.75];
const GREY: [f32; 4] = [0.120, 0.145, 0.082, 0.55];
const STEM_G: [f32; 4] = [0.115, 0.165, 0.065, 0.20];
const STEM_RED: [f32; 4] = [0.130, 0.090, 0.055, 0.10];
/// The yellow-green corolla beak of a paintbrush.
const BEAK: [f32; 4] = [0.40, 0.42, 0.08, 0.3];

/// Replaces the engine's `PECY3` (that symbol is P. cyaneus; P. cyananthus is PECY2).
pub const PECY2: Species = Species {
    code: "PECY2", name: "Wasatch penstemon", form: Form::Penstemon,
    stem_m: 0.51, stems: 3, leaves: 12, leaf_m: [0.065, 0.028], head_m: 0.177, parts: 36,
    density: 1.8, drift_share: 0.24, elev: [1300., 1500., 2950., 3250.], habitat: [0.8, 0.9, 0.25, 0.4, 0.1, 0.15], bloom: [130., 145., 168., 186.],
    rgbt: [GREEN, [0.078, 0.085, 0.320, 0.45], [0.55, 0.50, 0.45, 0.3], STEM_G, [0.150, 0.090, 0.290, 0.45]],
};
pub const PEHUB: Species = Species {
    code: "PEHUB", name: "low penstemon", form: Form::Penstemon,
    stem_m: 0.17, stems: 11, leaves: 44, leaf_m: [0.022, 0.007], head_m: 0.060, parts: 28,
    density: 1.6, drift_share: 0.12, elev: [1700., 2300., 3250., 3450.], habitat: [0.1, 0.1, 0.05, 0.05, 0.1, 1.0], bloom: [122., 141., 160., 184.],
    rgbt: [GREEN, [0.075, 0.090, 0.310, 0.45], [0.55, 0.50, 0.45, 0.3], STEM_G, [0.130, 0.090, 0.280, 0.45]],
};
pub const CALI4: Species = Species {
    code: "CALI4", name: "Wyoming paintbrush", form: Form::Paintbrush,
    stem_m: 0.67, stems: 5, leaves: 16, leaf_m: [0.055, 0.0025], head_m: 0.100, parts: 20,
    density: 0.8, drift_share: 0.15, elev: [1550., 1850., 2800., 3100.], habitat: [0.9, 0.7, 0.25, 0.25, 0.05, 0.0], bloom: [146., 162., 191., 215.],
    rgbt: [GREY, [0.518, 0.074, 0.027, 0.45], BEAK, STEM_RED, [0.56, 0.11, 0.030, 0.45]],
};
pub const CACH7: Species = Species {
    code: "CACH7", name: "desert paintbrush", form: Form::Paintbrush,
    stem_m: 0.34, stems: 7, leaves: 14, leaf_m: [0.042, 0.003], head_m: 0.065, parts: 24,
    density: 1.2, drift_share: 0.12, elev: [1250., 1350., 2200., 2750.], habitat: [1.0, 0.4, 0.0, 0.0, 0.0, 0.0], bloom: [112., 124., 150., 166.],
    rgbt: [GREY, [0.524, 0.070, 0.025, 0.45], BEAK, STEM_RED, [0.56, 0.10, 0.028, 0.45]],
};
pub const CARH4: Species = Species {
    code: "CARH4", name: "rosy paintbrush", form: Form::Paintbrush,
    stem_m: 0.48, stems: 5, leaves: 14, leaf_m: [0.045, 0.011], head_m: 0.065, parts: 24,
    density: 2.6, drift_share: 0.28, elev: [1950., 2400., 3350., 3600.], habitat: [0.0, 0.0, 1.0, 0.35, 0.25, 0.8], bloom: [140., 155., 182., 201.],
    rgbt: [GREEN, [0.485, 0.097, 0.168, 0.45], BEAK, STEM_RED, [0.42, 0.035, 0.060, 0.45]],
};

pub const PECY2_EXTRA: Extra = Extra {
    leafy: [85., 115., 215., 285.], height_range_m: [0.20, 0.70], leaf_range_m: [0.016, 0.160], crown_r_m: 0.14, open_per_stem: 20,
    stands: &[("Sagebrush", 0.30, 0.004), ("Gambel Oak", 0.35, 0.005), ("Aspen", 0.15, 0.002)],
};
pub const PEHUB_EXTRA: Extra = Extra {
    leafy: [90., 120., 225., 290.], height_range_m: [0.05, 0.25], leaf_range_m: [0.010, 0.040], crown_r_m: 0.13, open_per_stem: 10,
    stands: &[("Alpine", 0.19, 0.003)],
};
pub const CALI4_EXTRA: Extra = Extra {
    leafy: [105., 135., 245., 280.], height_range_m: [0.18, 1.00], leaf_range_m: [0.020, 0.100], crown_r_m: 0.16, open_per_stem: 12,
    stands: &[("Sagebrush", 0.11, 0.001)],
};
pub const CACH7_EXTRA: Extra = Extra {
    leafy: [80., 105., 180., 215.], height_range_m: [0.15, 0.45], leaf_range_m: [0.015, 0.070], crown_r_m: 0.13, open_per_stem: 14,
    stands: &[("Sagebrush", 0.14, 0.002)],
};
pub const CARH4_EXTRA: Extra = Extra {
    leafy: [125., 150., 225., 255.], height_range_m: [0.25, 0.60], leaf_range_m: [0.030, 0.070], crown_r_m: 0.15, open_per_stem: 14,
    stands: &[("Meadow", 0.73, 0.013), ("Alpine", 0.58, 0.010)],
};

pub fn species(kind: Kind) -> &'static Species {
    match kind {
        WasatchPenstemon => &PECY2,
        LedgePenstemon => &PEHUB,
        WyomingPaintbrush => &CALI4,
        DesertPaintbrush => &CACH7,
        RosyPaintbrush => &CARH4,
    }
}

pub fn kind(code: &str) -> Option<Kind> {
    // the table keeps the old code PECY3 for P. cyananthus
    let code = if code == "PECY3" { "PECY2" } else { code };
    KINDS.into_iter().find(|&k| species(k).code == code)
}

/// Inclusive ranges of the table: millimetres and counts.
struct Range {
    height: [u32; 2],
    stems: [u32; 2],
    /// Length of the flowering part.
    head: [u32; 2],
    /// Corolla length (penstemon) or bract length (paintbrush).
    organ: [u32; 2],
    /// Whorls, or bracts per 100 mm of head.
    rows: [u32; 2],
}

fn range(kind: Kind) -> Range {
    match kind {
        WasatchPenstemon => Range { height: [200, 700], stems: [1, 5], head: [60, 280], organ: [16, 25], rows: [4, 8] },
        LedgePenstemon => Range { height: [50, 250], stems: [6, 16], head: [20, 95], organ: [8, 13], rows: [3, 6] },
        WyomingPaintbrush => Range { height: [180, 1000], stems: [2, 8], head: [40, 152], organ: [18, 34], rows: [16, 24] },
        DesertPaintbrush => Range { height: [150, 450], stems: [4, 10], head: [25, 100], organ: [20, 27], rows: [30, 44] },
        RosyPaintbrush => Range { height: [250, 600], stems: [2, 8], head: [25, 100], organ: [18, 26], rows: [30, 44] },
    }
}

/// Whole number in lo..=hi; the mean of two draws, so that the middle is commoner than the ends.
fn mid(h: [u32; 2], [lo, hi]: [u32; 2]) -> u32 {
    let n = hi - lo + 1;
    lo + (h[0] % n + h[1] % n + (h[0] >> 31)) / 2
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

fn hash(addr: [u32; 3], seed: u32, a: u32, b: u32) -> [u32; 4] {
    let h = pcg4d([addr[0], addr[1], addr[2], seed]);
    pcg4d([h[0], h[1] ^ a, h[2] ^ b, h[3]])
}

const PLANT: u32 = 0x5045_4e00;

/// One plant. `parts` is flowers in all whorls (penstemon) or bracts (paintbrush) of its tallest stem.
pub fn herb(kind: Kind, addr: [u32; 3], seed: u32) -> Herb {
    let r = range(kind);
    let h = hash(addr, seed, PLANT, 0);
    let g = hash(addr, seed, PLANT, 1);
    let height = mid([h[0], h[1]], r.height);
    let stems = mid([h[2], h[3]], r.stems);
    let s = species(kind);
    let leaves = if s.form == Form::Penstemon { stems * 2 * (1 + g[0] % 3 + g[1] % 3) } else { stems * (s.leaves - 4 + g[0] % 9) };
    let parts = if s.form == Form::Penstemon { flowers(kind, addr, seed, 0).len() } else { bracts(kind, addr, seed, 0).len() };
    let crown = [PECY2_EXTRA, PEHUB_EXTRA, CALI4_EXTRA, CACH7_EXTRA, CARH4_EXTRA][kind as usize].crown_r_m;
    Herb { stems, leaves, parts: parts as u32, height_m: height as f32 * 1e-3, crown_r_m: crown * (0.7 + 0.6 * unit(g[2])) }
}

/// Length (m) of the flowering part of a stem.
pub fn head_length(kind: Kind, addr: [u32; 3], seed: u32, stem: u32) -> f32 {
    let h = hash(addr, seed, 0x4845_4144, stem);
    mid([h[0], h[1]], range(kind).head) as f32 * 1e-3
}

/// A penstemon flower on its stem.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flower {
    pub whorl: u32,
    /// Distance below the stem tip (m).
    pub below_tip_m: f32,
    /// Azimuth from the stem's front (-pi..pi) and elevation above the horizontal, rad.
    pub az: f32,
    pub el: f32,
    pub stalk_m: f32,
    /// Corolla length and throat diameter (m).
    pub len_m: f32,
    pub throat_m: f32,
    /// Buds at the top show no open mouth.
    pub open: bool,
}

/// Flowers of one stem from the lowest whorl up. Two cymes face each other at a node, the next
/// pair is turned by 90 degrees. The thyrse is "cylindric to subsecund": half of the plants
/// flower all round, half turn their flowers toward the stem's front.
pub fn flowers(kind: Kind, addr: [u32; 3], seed: u32, stem: u32) -> Vec<Flower> {
    let r = range(kind);
    let l = head_length(kind, addr, seed, stem);
    let h = hash(addr, seed, 0x574f_524c, stem);
    // long thyrses have more whorls: the draw and the length share the say
    let span = r.rows[1] - r.rows[0];
    let long = ((l * 1e3) as u32 - r.head[0]) * (span + 1) / (r.head[1] - r.head[0] + 1);
    let whorls = r.rows[0] + (long + h[0] % (span + 1)).div_ceil(2).min(span);
    let p = hash(addr, seed, PLANT, 2);
    let one_sided = p[0] & 1 == 1;
    let buds = 1 + whorls / 5; // whorls still closed at the top
    let mut out = Vec::new();
    for w in 0..whorls {
        // the lower whorls stand further apart
        let below = l * (1.0 - w as f32 / whorls as f32).powf(1.25);
        for cyme in 0..2 {
            let c = hash(addr, seed, 0x4359_4d45 ^ stem, w * 2 + cyme);
            // cymes hold 3 to 7 (cyananthus); about half of them are in flower together
            let n = 2 + c[0] % 3;
            let axis = w as f32 * std::f32::consts::FRAC_PI_2 + cyme as f32 * std::f32::consts::PI;
            for k in 0..n {
                let f = hash(addr, seed, 0x464c_4f57 ^ stem, (w * 2 + cyme) * 8 + k);
                let fan = (k as f32 - (n - 1) as f32 * 0.5) * 0.60 + (unit(f[0]) - 0.5) * 0.35;
                let tau = std::f32::consts::TAU;
                let a = axis + fan;
                let mut az = a - tau * (a / tau).round();
                if one_sided {
                    az *= 0.55;
                }
                let open = w + buds < whorls;
                let full = mid([f[1], f[2]], [r.organ[0] * 10, r.organ[1] * 10]) as f32 * 1e-4;
                let len = if open { full } else { full * (0.35 + 0.30 * unit(f[3])) };
                out.push(Flower {
                    whorl: w, below_tip_m: below, az, el: 0.05 + 0.35 * unit(f[3]), stalk_m: full * 0.25, len_m: len,
                    throat_m: len * if kind == WasatchPenstemon { 0.40 } else { 0.30 }, open,
                });
            }
        }
    }
    out
}

/// A coloured bract with the calyx and corolla it carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bract {
    pub below_tip_m: f32,
    pub az: f32,
    pub el: f32,
    pub len_m: f32,
    pub half_width_m: f32,
    /// Side lobes (0, 2 or 4), where they part from the blade (share of its length) and their
    /// angle from the middle lobe (rad).
    pub side_lobes: u32,
    pub lobe_from: f32,
    pub lobe_angle: f32,
    /// Green below this share of the length.
    pub green_to: f32,
    /// Coloured calyx (m), and the yellow-green beak standing out beyond it (m, 0: hidden).
    pub calyx_m: f32,
    pub beak_m: f32,
}

/// Bracts of one stem in a spiral from the lowest up: ragged, loose at the foot, packed at the tip.
pub fn bracts(kind: Kind, addr: [u32; 3], seed: u32, stem: u32) -> Vec<Bract> {
    let r = range(kind);
    let l = head_length(kind, addr, seed, stem);
    let h = hash(addr, seed, 0x4252_4143, stem);
    let n = ((l * 1e3).round() as u32 * mid([h[0], h[1]], r.rows)).div_ceil(100).max(8);
    (0..n)
        .map(|i| {
            let f = hash(addr, seed, 0x4c4f_4245 ^ stem, i);
            let g = hash(addr, seed, 0x4341_4c59 ^ stem, i);
            let q = (i as f32 + 0.5) / n as f32;
            let len = mid([f[0], f[1]], r.organ) as f32 * 1e-3;
            // side lobes: (none, one pair, two pairs) out of 16
            let (none, two) = match kind {
                WyomingPaintbrush => (2, 13),
                DesertPaintbrush => (1, 9),
                _ => (6, 14),
            };
            let d = f[2] % 16;
            let side_lobes = if d < none { 0 } else if d < two { 2 } else { 4 };
            let (half, from, angle, green) = match kind {
                WyomingPaintbrush => (0.0018, 0.40, 0.50, 0.35),
                DesertPaintbrush => (0.0022, 0.40, 0.55, 0.40),
                _ => (0.0045, 0.65, 0.35, 0.15),
            };
            let el = match kind {
                WyomingPaintbrush => 0.65,
                DesertPaintbrush => 0.40,
                _ => 0.75,
            } + 0.6 * q * q + (unit(g[0]) - 0.5) * 0.35;
            // old flowers at the foot stand out, young ones at the tip hide
            let show = (1.0 - q).min(0.8) / 0.8;
            let (calyx, beak) = match kind {
                WyomingPaintbrush => ([18, 30], 0.012),
                DesertPaintbrush => ([17, 27], 0.005),
                _ => ([15, 25], 0.004),
            };
            Bract {
                below_tip_m: l * (1.0 - q).powf(1.2), az: i as f32 * 2.399_963 + (unit(f[3]) - 0.5) * 0.5, el, len_m: len * (1.0 - 0.25 * q * q),
                half_width_m: half * (0.8 + 0.4 * unit(g[1])), side_lobes, lobe_from: from, lobe_angle: angle, green_to: green,
                calyx_m: mid([g[2], g[3]], calyx) as f32 * 1e-3, beak_m: beak * show * (0.6 + 0.8 * unit(g[1])),
            }
        })
        .collect()
}

/// Flower colours a kind comes in: (plants out of 64, linear Rec.709 reflectance).
#[allow(clippy::approx_constant)] // 0.318 is a reflectance
pub fn morphs(kind: Kind) -> &'static [(u32, [f32; 3])] {
    match kind {
        WasatchPenstemon => &[(48, [0.066, 0.082, 0.330]), (16, [0.114, 0.094, 0.290])],
        LedgePenstemon => &[(48, [0.066, 0.092, 0.318]), (16, [0.102, 0.084, 0.286])],
        // red, orange-red, pale yellow
        WyomingPaintbrush => &[(44, [0.50, 0.045, 0.022]), (18, [0.56, 0.110, 0.030]), (2, [0.55, 0.38, 0.10])],
        DesertPaintbrush => &[(40, [0.50, 0.042, 0.022]), (22, [0.56, 0.100, 0.028]), (2, [0.60, 0.30, 0.05])],
        // pink to magenta, crimson, pale pink
        RosyPaintbrush => &[(36, [0.50, 0.095, 0.190]), (20, [0.42, 0.035, 0.060]), (8, [0.58, 0.26, 0.34])],
    }
}

/// Colour of one plant's petals or bracts.
pub fn flower_rgb(kind: Kind, addr: [u32; 3], seed: u32) -> [f32; 3] {
    let mut d = hash(addr, seed, PLANT, 3)[0] % 64;
    for &(n, c) in morphs(kind) {
        if d < n {
            return c;
        }
        d -= n;
    }
    unreachable!()
}

/// Paintbrushes root beside a host (sagebrush, bunchgrass, sedge). `gap_mm`: distance to the
/// edge of the nearest host crown. All stay within 150 mm, a third in the open ground to 600 mm.
pub fn has_host(kind: Kind, addr: [u32; 3], seed: u32, gap_mm: u32) -> bool {
    let keep = match gap_mm {
        0..=150 => 64,
        151..=600 => 21,
        _ => 0,
    };
    species(kind).form != Form::Paintbrush || hash(addr, seed, PLANT, 4)[0] % 64 < keep
}

const LEAF_SHAPE: f32 = 0.65; // area over length times width
const LEAF_SEEN: f32 = 0.62; // mean projection of leaves leaning at about 45 degrees, some hidden

/// Leaf and flower area of a plant seen from straight above (m^2).
fn plan(kind: Kind, addr: [u32; 3], seed: u32) -> [f32; 2] {
    let s = species(kind);
    let p = herb(kind, addr, seed);
    let leaf = p.leaves as f32 * s.leaf_m[0] * s.leaf_m[1] * LEAF_SHAPE * LEAF_SEEN;
    let mut flower = 0.0;
    for stem in 0..p.stems {
        // a head seen from above is a disc of its own reach, partly open
        let reach = if s.form == Form::Penstemon {
            flowers(kind, addr, seed, stem).iter().map(|f| (f.stalk_m + f.len_m) * f.el.cos()).fold(0.0, f32::max)
        } else {
            bracts(kind, addr, seed, stem).iter().map(|b| b.len_m * b.el.cos()).fold(0.0, f32::max)
        };
        flower += std::f32::consts::PI * reach * reach * 0.45;
    }
    [leaf, flower]
}

fn mean_plan(kind: Kind) -> [f32; 2] {
    const N: u32 = 2048;
    let mut a = [0f64; 2];
    for i in 0..N {
        let p = plan(kind, [i, 0x6d65, 0x616e], 7);
        a = [a[0] + p[0] as f64, a[1] + p[1] as f64];
    }
    a.map(|x| (x / N as f64) as f32)
}

/// Mean colour of the petals or bracts as they show: penstemons half lobe, half tube;
/// paintbrushes with the green foot of the bract.
pub fn mean_flower(kind: Kind) -> [f32; 3] {
    let s = species(kind);
    if s.form == Form::Penstemon {
        return std::array::from_fn(|c| 0.5 * (s.rgbt[1][c] + s.rgbt[4][c]));
    }
    let g = bracts(kind, [0; 3], 0, 0)[0].green_to;
    std::array::from_fn(|c| g * s.rgbt[0][c] + (1.0 - g) * s.rgbt[1][c])
}

/// Mean reflectance of a flowering plant seen from above: leaves and flowers by their area.
pub fn mean_reflectance(kind: Kind) -> [f32; 3] {
    let [l, f] = mean_plan(kind);
    let (leaf, fl) = (species(kind).rgbt[0], mean_flower(kind));
    std::array::from_fn(|c| (l * leaf[c] + f * fl[c]) / (l + f))
}

/// Ground hidden from above by randomly placed plants.
pub fn cover(kind: Kind, plants_per_m2: f32) -> f32 {
    let [l, f] = mean_plan(kind);
    1.0 - (-plants_per_m2 * (l + f)).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: u32 = 1500;
    fn each(k: Kind) -> impl Iterator<Item = [u32; 3]> {
        (0..N).map(move |i| [i.wrapping_mul(2_654_435_761), i, k as u32])
    }
    fn mean(v: impl Iterator<Item = f32>) -> f32 {
        let (s, n) = v.fold((0f64, 0u32), |a, x| (a.0 + x as f64, a.1 + 1));
        (s / n as f64) as f32
    }
    fn near(a: f32, b: f32, tol: f32, what: &str) {
        assert!((a / b - 1.0).abs() < tol, "{what}: {a} against {b}");
    }

    /// (height m, mean height, stems, head length m) of the source table.
    fn table(k: Kind) -> ([f32; 2], f32, [u32; 2], [f32; 2]) {
        match k {
            WasatchPenstemon => ([0.20, 0.70], 0.45, [1, 5], [0.04, 0.30]),
            LedgePenstemon => ([0.05, 0.25], 0.15, [6, 16], [0.02, 0.10]),
            WyomingPaintbrush => ([0.18, 1.00], 0.59, [2, 8], [0.04, 0.20]),
            DesertPaintbrush => ([0.15, 0.45], 0.30, [4, 10], [0.025, 0.15]),
            RosyPaintbrush => ([0.25, 0.60], 0.425, [2, 8], [0.025, 0.15]),
        }
    }

    #[test]
    fn plants_stay_inside_the_table() {
        for k in KINDS {
            let (h, hm, st, hd) = table(k);
            let s = species(k);
            let all: Vec<_> = each(k).map(|a| herb(k, a, 1)).collect();
            for p in &all {
                assert!(p.height_m >= h[0] - 1e-4 && p.height_m <= h[1] + 1e-4, "{k:?} height {}", p.height_m);
                assert!(p.stems >= st[0] && p.stems <= st[1], "{k:?} stems {}", p.stems);
            }
            let m = mean(all.iter().map(|p| p.height_m));
            near(m, hm, 0.03, "mean height");
            // the engine draws stem_m x (0.72 to 1.12) x (0.50 to 1.42)
            near(s.stem_m * 0.92 * 0.96, hm, 0.03, "entry stem_m");
            near(mean(all.iter().map(|p| p.stems as f32)), s.stems as f32, 0.08, "stems");
            let heads: Vec<_> = each(k).map(|a| head_length(k, a, 1, 0)).collect();
            assert!(heads.iter().all(|&l| l >= hd[0] && l <= hd[1]), "{k:?} head length");
            near(mean(heads.iter().copied()), s.head_m * 0.96, 0.05, "entry head_m");
            near(mean(all.iter().map(|p| p.parts as f32)), s.parts as f32, 0.12, "entry parts");
        }
    }

    #[test]
    fn penstemon_flowers_fit_the_flora() {
        for (k, len, whorls) in [(WasatchPenstemon, [16.0, 25.0], [4, 12]), (LedgePenstemon, [8.0, 13.0], [3, 9])] {
            let (mut turned, mut plants) = (0, 0);
            for a in each(k) {
                let f = flowers(k, a, 1, 0);
                let n = f.last().unwrap().whorl + 1;
                assert!(n >= whorls[0] && n <= whorls[1], "{k:?} {n} whorls");
                for x in f.iter().filter(|x| x.open) {
                    let mm = x.len_m * 1e3;
                    assert!(mm > len[0] - 0.01 && mm < len[1] + 0.01, "{k:?} corolla {mm} mm");
                }
                if k == WasatchPenstemon {
                    let t: Vec<_> = f.iter().filter(|x| x.open).map(|x| x.throat_m * 1e3).collect();
                    assert!(t.iter().all(|&t| (6.0..=11.0).contains(&t)), "throat");
                }
                assert!(f.iter().any(|x| x.open) && f.iter().any(|x| !x.open), "{k:?} needs flowers and buds");
                // whorls stand apart, wider at the foot, and go down from the tip
                let at: Vec<f32> = (0..n).map(|w| f.iter().find(|x| x.whorl == w).unwrap().below_tip_m).collect();
                assert!(at.windows(2).all(|w| w[0] > w[1]));
                assert!(at[0] - at[1] > at[n as usize - 2] - at[n as usize - 1]);
                for w in 0..n {
                    let c = f.iter().filter(|x| x.whorl == w).count();
                    assert!((4..=14).contains(&c), "{c} flowers in a whorl");
                }
                plants += 1;
                turned += f.iter().all(|x| x.az.abs() < 0.56 * std::f32::consts::PI) as u32;
            }
            near(turned as f32 / plants as f32, 0.5, 0.06, "share of one-sided plants");
        }
    }

    #[test]
    fn paintbrush_heads_fit_the_flora() {
        // head width (cm) and bract length (mm)
        for (k, width, len) in [(WyomingPaintbrush, [2.0, 7.5], [13.0, 45.0]), (DesertPaintbrush, [1.5, 5.5], [15.0, 30.0]), (RosyPaintbrush, [1.5, 4.5], [13.0, 35.0])] {
            let mut lobes = [0u32; 3];
            for a in each(k) {
                let b = bracts(k, a, 1, 0);
                let w = 200.0 * b.iter().map(|b| b.len_m * b.el.cos()).fold(0.0, f32::max);
                assert!(w >= width[0] && w <= width[1], "{k:?} head {w} cm wide");
                for x in &b {
                    assert!((len[0]..=len[1]).contains(&(x.len_m * 1e3)), "{k:?} bract {}", x.len_m);
                    assert!((14.99..=30.01).contains(&(x.calyx_m * 1e3)), "{k:?} calyx {}", x.calyx_m);
                    lobes[(x.side_lobes / 2) as usize] += 1;
                }
                // ragged: no two neighbours alike in length and lift
                assert!(b.windows(2).all(|p| p[0] != p[1]));
            }
            assert!(lobes[1] > lobes[0] && lobes[1] >= lobes[2] / 2, "{k:?} mostly three lobes: {lobes:?}");
        }
        // Wyoming's yellow-green beaks stand out most
        let beak = |k| mean(each(k).flat_map(|a| bracts(k, a, 1, 0)).map(|b| b.beak_m));
        assert!(beak(WyomingPaintbrush) > 2.0 * beak(DesertPaintbrush));
    }

    #[test]
    fn same_address_same_plant() {
        for k in KINDS {
            let mut other = 0;
            for a in each(k) {
                assert_eq!(herb(k, a, 1), herb(k, a, 1));
                other += (herb(k, a, 1) != herb(k, a, 2)) as u32;
            }
            assert!(other > N * 9 / 10);
        }
        assert_eq!(flowers(WasatchPenstemon, [1, 2, 3], 4, 0), flowers(WasatchPenstemon, [1, 2, 3], 4, 0));
        assert_eq!(bracts(RosyPaintbrush, [1, 2, 3], 4, 0), bracts(RosyPaintbrush, [1, 2, 3], 4, 0));
    }

    #[test]
    fn far_mean_is_the_near_mean() {
        for k in KINDS {
            let (mut leaf, mut fl, mut rgb) = (0f64, 0f64, [0f64; 3]);
            let g = bracts(k, [0; 3], 0, 0)[0].green_to as f64;
            let s = species(k);
            for i in 0..3_000u32 {
                let a = [i, i ^ 0x55aa, 9];
                let [l, f] = plan(k, a, 3);
                let c = flower_rgb(k, a, 3);
                leaf += l as f64;
                fl += f as f64;
                for j in 0..3 {
                    let shown = if s.form == Form::Penstemon { 0.5 * (c[j] + s.rgbt[4][j]) as f64 } else { g * s.rgbt[0][j] as f64 + (1.0 - g) * c[j] as f64 };
                    rgb[j] += l as f64 * s.rgbt[0][j] as f64 + f as f64 * shown;
                }
            }
            let n = 3_000.0;
            let far = mean_reflectance(k);
            for j in 0..3 {
                near((rgb[j] / (leaf + fl)) as f32, far[j], 0.03, "mean colour");
            }
            let c = 1.0 - (-0.5 * (leaf + fl) / n).exp();
            near(c as f32, cover(k, 0.5), 0.03, "cover at 0.5 plants per m2");
            println!("{k:?}: plan leaf {:.1} cm2, flower {:.1} cm2, colour {far:.3?}, flower {:.3?}", leaf / n * 1e4, fl / n * 1e4, mean_flower(k));
        }
    }

    #[test]
    fn paintbrush_needs_a_host() {
        for k in KINDS {
            let brush = species(k).form == Form::Paintbrush;
            let share = |gap| each(k).filter(|&a| has_host(k, a, 1, gap)).count() as f32 / N as f32;
            assert_eq!(share(100), 1.0);
            assert_eq!(share(2000), if brush { 0.0 } else { 1.0 });
            if brush {
                near(share(400), 21.0 / 64.0, 0.10, "open ground");
            }
        }
    }
}
