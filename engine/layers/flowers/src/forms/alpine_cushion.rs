//! Plants above treeline: moss campion cushions, alpine avens mats, blackroot sedge turf.
//! Numbers, sources and what is only an estimate: docs/research/species/alpine-cushion.md.
//!
//! What exists, how many and which kind come from integer hashing only (hard rule 3); floats
//! place and shape it. Ground positions are integer millimetres on the caller's planet-fixed grid.
//! std only: `rustc --edition 2024 -O --test alpine_cushion.rs`.

/// Same hash as stw-procgen-core `pcg4d`.
fn pcg4d(v: [u32; 4]) -> [u32; 4] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    let round = |v: &mut [u32; 4]| {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[3]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        v[3] = v[3].wrapping_add(v[1].wrapping_mul(v[2]));
    };
    round(&mut v);
    v = v.map(|x| x ^ (x >> 16));
    round(&mut v);
    v
}

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

/// Integer draw in lo..=hi.
fn pick(h: u32, lo: u32, hi: u32) -> u32 {
    lo + ((h as u64 * (hi - lo + 1) as u64) >> 32) as u32
}

const TAU: f32 = std::f32::consts::TAU;
const PI: f32 = std::f32::consts::PI;

// Linear Rec.709 reflectance. Estimates from the nearest measured rows (table, "Colour").
pub const CAMPION_LEAF: [f32; 3] = [0.085, 0.118, 0.042];
pub const CAMPION_PETAL: [f32; 3] = [0.560, 0.190, 0.400];
pub const AVENS_LEAF: [f32; 3] = [0.066, 0.090, 0.036];
pub const AVENS_RED: [f32; 3] = [0.120, 0.038, 0.026];
pub const AVENS_WITHERED: [f32; 3] = [0.120, 0.075, 0.045];
pub const AVENS_PETAL: [f32; 3] = [0.700, 0.500, 0.015];
/// Living turf: three quarters green blades, a quarter dead ones held in the tuft.
pub const TURF_GREEN: [f32; 3] = [0.115, 0.117, 0.055];
pub const TURF_TAN: [f32; 3] = [0.221, 0.159, 0.081];

// ---------------------------------------------------------------- moss campion

/// One cushion at most per cell, wholly inside it, so no cushion is cut or overlapped.
pub const CUSHION_CELL_MM: i64 = 500;
/// Smallest and largest cushion diameter, mm (table: 5 to 51 cm; the few above 40 cm are left out).
pub const CUSHION_MM: [u32; 2] = [50, 400];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cushion {
    /// Centre from the cell corner (mm), mean diameter (mm), dome height (mm).
    pub at_mm: [f32; 2],
    pub d_mm: u32,
    pub height_mm: f32,
    /// Flower sites on a hexagonal-like spiral 12 mm apart, and per mille of them open at peak.
    pub sites: u32,
    pub open_pm: u32,
    lobe: [f32; 3],
}

/// The cushion of a cell, if any. `chance_pm`: cells per thousand that hold one.
pub fn cushion(cell: [i32; 2], chance_pm: u32, seed: u32) -> Option<Cushion> {
    let h = pcg4d([cell[0] as u32, cell[1] as u32, seed, 0x51ac_0001]);
    if pick(h[0], 0, 999) >= chance_pm {
        return None;
    }
    let g = pcg4d([h[1], h[2], h[3], 0x51ac_0002]);
    // small ones are many: the squared draw, in integers
    let q = (h[1] >> 16) as u64;
    let d_mm = CUSHION_MM[0] + (((CUSHION_MM[1] - CUSHION_MM[0]) as u64 * q * q) >> 32) as u32;
    let play = CUSHION_CELL_MM as f32 - 1.2 * d_mm as f32;
    let f = (g[3] >> 16) as u64;
    Some(Cushion {
        at_mm: [0, 1].map(|k| 0.5 * CUSHION_CELL_MM as f32 + (unit(g[k]) - 0.5) * play),
        d_mm,
        // young ones are flat pads, old ones domes; never above the measured 7.6 cm
        height_mm: (24.0 + 0.105 * d_mm as f32) * (0.86 + 0.29 * unit(g[2])),
        sites: (d_mm * d_mm / 144).max(1),
        open_pm: 50 + ((750 * f * f) >> 32) as u32,
        lobe: [unit(h[2]) * TAU, unit(h[3]) * TAU, unit(g[3] << 16) * TAU],
    })
}

impl Cushion {
    /// Outline radius (mm) at an azimuth. The lobes keep the area of the round cushion exactly.
    pub fn radius(&self, az: f32) -> f32 {
        let l = self.lobe;
        let s = 0.16 * (2.0 * az + l[0]).cos() + 0.12 * (3.0 * az + l[1]).cos() + 0.08 * (5.0 * az + l[2]).cos();
        0.5 * self.d_mm as f32 * (1.0 + s).sqrt()
    }

    /// Surface height (mm) at an offset from the centre; 0 outside. Steep rim, flat crown.
    pub fn height(&self, x: f32, y: f32) -> f32 {
        let t = x.hypot(y) / self.radius(y.atan2(x));
        if t >= 1.0 { 0.0 } else { self.height_mm * (1.0 - t * t).powf(0.6) }
    }

    /// Flower `i`: offset from the centre (mm) and width (mm); `None` if not open.
    /// `bloom_pm`: the season's share, [`bloom_pm`].
    pub fn flower(&self, i: u32, bloom_pm: u32) -> Option<([f32; 2], f32)> {
        let h = pcg4d([i, self.d_mm, self.lobe[0].to_bits(), 0x51ac_0003]);
        if pick(h[0], 0, 999_999) >= self.open_pm * bloom_pm {
            return None;
        }
        let az = i as f32 * 2.399_963;
        let r = self.radius(az) * ((i as f32 + 0.5) / self.sites as f32).sqrt();
        Some(([r * az.cos(), r * az.sin()], CAMPION_FLOWER_MM[0] + (CAMPION_FLOWER_MM[1] - CAMPION_FLOWER_MM[0]) * unit(h[1]).sqrt()))
    }
}

/// Flower width, mm, and the share of its disc that the five notched petals fill (estimate).
pub const CAMPION_FLOWER_MM: [f32; 2] = [6.0, 12.0];
pub const CAMPION_PETAL_FILL: f32 = 0.70;
/// Leafy shoots end this far apart on the cushion (mm, estimate): the grain of its surface.
pub const CAMPION_SHOOT_MM: f32 = 6.0;

/// Share of the ground under cushions, and share of a cushion under petals.
pub fn cushion_cover(chance_pm: u32) -> f32 {
    let (lo, span) = (CUSHION_MM[0] as f32, (CUSHION_MM[1] - CUSHION_MM[0]) as f32);
    let d2 = lo * lo + 2.0 * lo * span / 3.0 + span * span / 5.0;
    chance_pm as f32 / 1000.0 * 0.25 * PI * d2 / (CUSHION_CELL_MM as f32).powi(2)
}
pub fn petal_cover(bloom_pm: u32) -> f32 {
    let (a, b) = (CAMPION_FLOWER_MM[0], CAMPION_FLOWER_MM[1] - CAMPION_FLOWER_MM[0]);
    // 0.965: petals of neighbours overlap (painted). Mean of (a + b sqrt u)^2, sites 144 / (pi/4) mm^2 of cushion each, mean open share 0.3
    0.30 * bloom_pm as f32 / 1000.0 * CAMPION_PETAL_FILL * 0.965 * (a * a + 4.0 * a * b / 3.0 + b * b / 2.0) / 144.0
}

// ---------------------------------------------------------------- alpine avens

/// Shoots stand in cells of this size; a mat is many shoots.
pub const AVENS_CELL_MM: i64 = 200;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rosette {
    pub at_mm: [f32; 2],
    pub leaves: u32,
    /// Pairs of leaflets per leaf, flowering stems, flowers per stem.
    pub pairs: u32,
    pub stems: u32,
    pub flowers: u32,
    pub leaf_mm: f32,
    pub stem_mm: f32,
    key: u32,
}

/// Leaf length (mm) by elevation: 4 to 8 inches below treeline, 1 to 2 inches on tundra. The two
/// ends are measured, the line between them (3,000 to 3,300 m, the engine's treeline) is not.
pub fn avens_leaf_mm(elev_m: i32) -> f32 {
    150.0 + (38.0 - 150.0) * ((elev_m - 3_000) as f32 / 300.0).clamp(0.0, 1.0)
}

/// Rosettes in a cell for a mean of `per_cell_c` hundredths (the fraction is a hashed draw).
pub fn rosettes(cell: [i32; 2], per_cell_c: u32, seed: u32) -> u32 {
    let h = pcg4d([cell[0] as u32, cell[1] as u32, seed, 0x6e05_0001]);
    let k = (per_cell_c / 400).max((per_cell_c >= 100) as u32);
    let spread = pick(h[0], 0, 2 * k) + per_cell_c / 100 - k;
    spread + (pick(h[1], 0, 99) < per_cell_c % 100) as u32
}

pub fn rosette(cell: [i32; 2], i: u32, elev_m: i32, seed: u32) -> Rosette {
    let h = pcg4d([cell[0] as u32, cell[1] as u32, seed ^ (i << 16), 0x6e05_0002]);
    let g = pcg4d([h[0], h[1], h[2], h[3] ^ 0x6e05_0003]);
    let size = 0.70 + 0.60 * unit(h[2]);
    let leaf_mm = (avens_leaf_mm(elev_m) * size).clamp(25.0, 200.0);
    Rosette {
        at_mm: [unit(h[0]) * AVENS_CELL_MM as f32, unit(h[1]) * AVENS_CELL_MM as f32],
        leaves: pick(g[0], 7, 13),
        pairs: pick(g[1], 8, 13),
        // one rosette in three flowers (estimate), 1 to 4 flowers on its stem
        stems: (pick(g[2], 0, 2) == 0) as u32,
        flowers: pick(g[3], 1, 4),
        leaf_mm,
        stem_mm: (leaf_mm * 1.35 + 12.0).clamp(25.0, 178.0) * (0.85 + 0.15 * unit(h[3])),
        key: h[3],
    }
}

/// One avens leaf seen from above: azimuth, length and width of its outline on the ground (mm).
pub struct Leaf {
    pub az: f32,
    pub len: f32,
    pub width: f32,
}

/// Leaf width over length (estimate from the fernlike outline), and lean from vertical (rad).
pub const AVENS_WIDTH: f32 = 0.20;
const AVENS_LEAN: [f32; 2] = [0.70, 1.30];
/// Share of the outline (an ellipse) that leaflets fill (estimate; they touch).
pub const AVENS_FILL: f32 = 0.85;
pub const AVENS_FLOWER_MM: f32 = 20.0;

impl Rosette {
    pub fn leaf(&self, i: u32) -> Leaf {
        let h = pcg4d([i, self.key, self.leaves, 0x6e05_0004]);
        let len = self.leaf_mm * (0.75 + 0.25 * unit(h[1]));
        let lean = AVENS_LEAN[0] + (AVENS_LEAN[1] - AVENS_LEAN[0]) * unit(h[2]);
        Leaf { az: i as f32 * 2.399_963 + unit(self.key) * TAU + 0.5 * (unit(h[0]) - 0.5), len: len * lean.sin(), width: len * AVENS_WIDTH }
    }
}

/// Share of the ground under avens leaves. Leaves crowd at the heart of a rosette, so each hides
/// less new ground: factor 0.87 on the leaf area, fitted to painted leaves (test).
pub fn avens_cover(per_cell_c: u32, elev_m: i32) -> f32 {
    let n = per_cell_c as f32 / 100.0 / (AVENS_CELL_MM as f32).powi(2);
    let l = avens_leaf_mm(elev_m);
    // means: size^2 1.03, leaf length^2 0.7708, sin(lean) 0.8291, leaves 10
    let leaf = 0.25 * PI * AVENS_WIDTH * l * l * 1.03 * 0.7708 * 0.8291 * AVENS_FILL;
    1.0 - (-n * 10.0 * leaf * AVENS_CROWD).exp()
}
pub const AVENS_CROWD: f32 = 0.87;

// ---------------------------------------------------------------- sedge turf

/// Blackroot sedge as a grass layer entry: one drawn blade stands for four of the real 0.5 mm
/// ones, which no pixel resolves beyond half a metre. Metres.
pub const TURF_LEAF_M: f32 = 0.105;
pub const TURF_CULM_M: f32 = 0.115;
pub const TURF_BLADE_M: f32 = 0.0005;
pub const TURF_BUNDLE: u32 = 4;
pub const TURF_BASE_R_M: f32 = 0.028;
pub const TURF_LEAVES: u32 = 40;
pub const TURF_CULMS: u32 = 5;
pub const TURF_LEAN: [f32; 2] = [0.15, 0.80];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuft {
    pub leaves: u32,
    pub culms: u32,
    pub leaf_m: f32,
    pub culm_m: f32,
    pub base_r_m: f32,
}

pub fn tuft(cell: [i32; 2], i: u32, seed: u32) -> Tuft {
    let h = pcg4d([cell[0] as u32, cell[1] as u32, seed ^ (i << 16), 0xca3e_0001]);
    let g = pcg4d([h[0], h[1], h[2], h[3] ^ 0xca3e_0002]);
    let size = 0.65 + 0.70 * unit(h[2]);
    Tuft {
        leaves: pick(h[0], 30, 50),
        culms: pick(h[1], 2, 8),
        leaf_m: TURF_LEAF_M * size,
        culm_m: TURF_CULM_M * size * (0.9 + 0.2 * unit(g[0])),
        base_r_m: TURF_BASE_R_M * (0.7 + 0.6 * unit(g[1])),
    }
}

// ---------------------------------------------------------------- which plant where

/// Plants of a piece of ground: cells per thousand with a cushion, hundredths of an avens rosette
/// per [`AVENS_CELL_MM`] cell, sedge tufts per m^2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stand {
    pub kind: Kind,
    pub cushion_pm: u32,
    pub avens_c: u32,
    pub tufts: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Windswept, stony, little snow: cushions, sparse sedge.
    Fellfield,
    /// Dry, little snow: closed sedge turf.
    Turf,
    /// Moderate snow, deeper soil: avens.
    Avens,
}

/// Colony size, mm (estimate; avens "huge colonies", patches of metres).
const PATCH_MM: i64 = 3_000;

/// The stand at a point. All inputs are integers: position (mm), the alpine field's rock and snow
/// scores and the July plant cover in per mille, elevation in metres. Colonies are the cells of
/// scattered centres, so their borders are irregular; the thresholds are estimates.
pub fn stand(x_mm: i64, y_mm: i64, rock_pm: i32, snow_pm: i32, green_pm: i32, elev_m: i32, seed: u32) -> Stand {
    let (ci, cj) = (x_mm.div_euclid(PATCH_MM), y_mm.div_euclid(PATCH_MM));
    let (mut best, mut key) = (i64::MAX, 0u32);
    for j in cj - 1..=cj + 1 {
        for i in ci - 1..=ci + 1 {
            let h = pcg4d([i as u32, j as u32, seed, 0xa1b1_0001]);
            let p = [i * PATCH_MM + (h[0] as i64 * PATCH_MM >> 32), j * PATCH_MM + (h[1] as i64 * PATCH_MM >> 32)];
            let d = (p[0] - x_mm).pow(2) + (p[1] - y_mm).pow(2);
            if d < best {
                (best, key) = (d, h[2]);
            }
        }
    }
    // each colony shifts the borders by its own draw, so kinds interfinger
    let shift = pick(key, 0, 200) as i32 - 100;
    if rock_pm + shift > 420 && snow_pm + shift / 2 < 300 && green_pm < 700 {
        Stand { kind: Kind::Fellfield, cushion_pm: 500, avens_c: avens_c(1, elev_m), tufts: 45 }
    } else if snow_pm + shift > 250 || green_pm + shift > 750 {
        Stand { kind: Kind::Avens, cushion_pm: 60, avens_c: avens_c(2, elev_m), tufts: 60 }
    } else {
        Stand { kind: Kind::Turf, cushion_pm: 100, avens_c: avens_c(0, elev_m), tufts: 230 }
    }
}

/// Avens cover (per cent) of the three stands: turf, fellfield, avens mat.
pub const AVENS_PCT: [u32; 3] = [10, 12, 42];

/// Rosettes per cell, in hundredths, that give [`AVENS_PCT`]: small tundra plants stand denser.
/// Tabled every 50 m from 3,000 to 3,300 m, so the count is the same on every machine.
pub fn avens_c(k: usize, elev_m: i32) -> u32 {
    const TEN: [u32; 7] = [25, 32, 43, 62, 97, 172, 382]; // 10 % cover
    let e = (elev_m - 2_975).div_euclid(50).clamp(0, 6) as usize;
    TEN[e] * [1000, 1213, 5170][k] / 1000 // ln(1 - cover) over ln(0.9)
}

// ---------------------------------------------------------------- the year

/// Hopkins' law, as in stw-flowers; the dates below hold at 3,300 m and are estimates inside the
/// months the sources give.
const DAYS_PER_100M: f32 = 3.3;
const SITE_M: f32 = 3_300.0;

fn ramp(a: f32, b: f32, x: f32) -> f32 {
    ((x - a) / (b - a)).clamp(0.0, 1.0)
}

/// First flower, peak from, peak to, last flower at 3,300 m: campion, avens.
pub const BLOOM: [[f32; 4]; 2] = [[161., 173., 196., 227.], [165., 180., 206., 240.]];

/// Share of flowers open, per mille: campion (0), avens (1). Spring comes earlier lower down.
pub fn bloom_pm(k: usize, day: f32, elev_m: f32) -> u32 {
    let (b, d) = (BLOOM[k], day + (SITE_M - elev_m) / 100.0 * DAYS_PER_100M);
    (1000.0 * ramp(b[0], b[1], d) * (1.0 - ramp(b[2], b[3], d))).round() as u32
}

/// Autumn comes later lower down, at half the spring rate.
fn autumn(day: f32, elev_m: f32) -> f32 {
    day - 0.5 * (SITE_M - elev_m) / 100.0 * DAYS_PER_100M
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t)
}

/// Avens leaves: green, maroon from late August, withered by mid October.
pub fn avens_colour(day: f32, elev_m: f32) -> [f32; 3] {
    let (a, green) = (autumn(day, elev_m), ramp(150., 172., day + (SITE_M - elev_m) / 100.0 * DAYS_PER_100M));
    let summer = mix(AVENS_WITHERED, AVENS_LEAF, green);
    mix(mix(summer, AVENS_RED, ramp(228., 252., a)), AVENS_WITHERED, ramp(262., 290., a))
}

/// Sedge turf: tan when the snow leaves it, green by July, tan again in September.
pub fn turf_colour(day: f32, elev_m: f32) -> [f32; 3] {
    let green = ramp(152., 178., day + (SITE_M - elev_m) / 100.0 * DAYS_PER_100M);
    mix(TURF_TAN, TURF_GREEN, green * (1.0 - ramp(232., 268., autumn(day, elev_m))))
}

/// Campion: evergreen; petals at the season's share.
pub fn campion_colour(day: f32, elev_m: f32) -> [f32; 3] {
    mix(CAMPION_LEAF, CAMPION_PETAL, petal_cover(bloom_pm(0, day, elev_m)))
}

// ---------------------------------------------------------------- far mean (hard rule 4)

/// Share of an avens flower's disc under petals, and of its buds open at once (estimates).
pub const AVENS_PETAL_FILL: f32 = 0.80;
pub const AVENS_OPEN: f32 = 0.50;

/// Petals of avens per ground area at the season's share.
pub fn avens_petals(per_cell_c: u32, bloom_pm: u32) -> f32 {
    let n = per_cell_c as f32 / 100.0 / (AVENS_CELL_MM as f32).powi(2);
    n / 3.0 * 2.5 * AVENS_OPEN * bloom_pm as f32 / 1000.0 * AVENS_PETAL_FILL * 0.25 * PI * AVENS_FLOWER_MM.powi(2)
}

/// Blade `i` of a tuft from above: root offset (m), azimuth, reach on the ground and width (m).
pub fn blade(t: &Tuft, key: u32, i: u32) -> ([f32; 2], f32, f32, f32) {
    let h = pcg4d([i, key, t.leaves, 0xca3e_0003]);
    let g = pcg4d([h[0], h[1], h[2], h[3] ^ 0xca3e_0004]);
    let (r, th) = (t.base_r_m * unit(h[0]).sqrt(), TAU * unit(h[1]));
    let lean = TURF_LEAN[0] + (TURF_LEAN[1] - TURF_LEAN[0]) * unit(h[3]);
    ([r * th.cos(), r * th.sin()], TAU * unit(h[2]), t.leaf_m * (0.5 + 0.5 * unit(g[0])) * lean.sin(), TURF_BLADE_M * TURF_BUNDLE as f32)
}

/// Share of the ground under sedge: the dense cores of the tufts (old leaf bases stay) and the
/// blades that reach past them. `TURF_OUT` is fitted to painted blades (test).
pub fn turf_cover(tufts: u32) -> f32 {
    let core = PI * TURF_BASE_R_M.powi(2) * 1.03;
    let blades = TURF_LEAVES as f32 * TURF_LEAF_M * 0.75 * 0.4513 * TURF_BLADE_M * TURF_BUNDLE as f32 * 0.75;
    1.0 - (-(tufts as f32) * (core + TURF_OUT * blades)).exp()
}
pub const TURF_OUT: f32 = 0.36;

/// Cover (0 to 1) and mean colour of a stand's plants, petals included, seen from above.
pub fn far(s: &Stand, day: f32, elev_m: f32) -> (f32, [f32; 3]) {
    let (c, a, t) = (cushion_cover(s.cushion_pm), avens_cover(s.avens_c, elev_m as i32), turf_cover(s.tufts));
    // avens flowers stand above the leaves, cushions keep the ground they hold
    let p = avens_petals(s.avens_c, bloom_pm(1, day, elev_m));
    let share = [c, (1.0 - c) * p, (1.0 - c) * (1.0 - p) * a, (1.0 - c) * (1.0 - p) * (1.0 - a) * t];
    let col = [campion_colour(day, elev_m), AVENS_PETAL, avens_colour(day, elev_m), turf_colour(day, elev_m)];
    let cover: f32 = share.iter().sum();
    (cover, std::array::from_fn(|k| (0..4).map(|i| share[i] * col[i][k]).sum::<f32>() / cover))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square of ground seen from above, `n` pixels of `mm` wide, wrapped at its edges.
    #[derive(Clone)]
    struct Paint {
        n: i32,
        mm: f32,
        px: Vec<u8>,
    }
    impl Paint {
        fn new(n: i32, mm: f32) -> Self {
            Paint { n, mm, px: vec![0; (n * n) as usize] }
        }
        fn dot(&mut self, x: i32, y: i32, v: u8) {
            let n = self.n;
            self.px[(y.rem_euclid(n) * n + x.rem_euclid(n)) as usize] = v;
        }
        fn side(&self) -> f32 {
            self.n as f32 * self.mm
        }
        /// Every pixel within `r` (half extents, mm) of (x, y) that `f(dx, dy)` accepts.
        fn blob(&mut self, x: f32, y: f32, r: [f32; 2], v: u8, f: impl Fn(f32, f32) -> bool) {
            let mm = self.mm;
            for j in ((y - r[1]) / mm).floor() as i32..=((y + r[1]) / mm).ceil() as i32 {
                for i in ((x - r[0]) / mm).floor() as i32..=((x + r[0]) / mm).ceil() as i32 {
                    if f((i as f32 + 0.5) * mm - x, (j as f32 + 0.5) * mm - y) {
                        self.dot(i, j, v);
                    }
                }
            }
        }
        fn share(&self, v: u8) -> f32 {
            self.px.iter().filter(|&&p| p == v).count() as f32 / self.px.len() as f32
        }
    }

    fn paint_turf(p: &mut Paint, tufts: u32, seed: u32) {
        let area = (p.side() / 1000.0).powi(2);
        for i in 0..(tufts as f32 * area).round() as u32 {
            let t = tuft([i as i32, 0], 0, seed);
            let h = pcg4d([i, seed, 7, 7]);
            let (x, y) = (unit(h[0]) * p.side(), unit(h[1]) * p.side());
            let r = t.base_r_m * 1000.0;
            p.blob(x, y, [r; 2], 3, |a, b| a * a + b * b < r * r);
            for k in 0..t.leaves {
                let (o, az, len, w) = blade(&t, h[2], k);
                let (o, len, w) = (o.map(|v| v * 1000.0), len * 1000.0, w * 1000.0);
                let (s, c) = az.sin_cos();
                let (cx, cy) = (x + o[0] + 0.5 * len * c, y + o[1] + 0.5 * len * s);
                p.blob(cx, cy, [0.5 * len * c.abs() + w, 0.5 * len * s.abs() + w], 3, |a, b| {
                    let (u, v) = ((a * c + b * s) / len + 0.5, (b * c - a * s).abs());
                    (0.0..1.0).contains(&u) && v < 0.5 * w * (1.0 - u.powi(3))
                });
            }
        }
    }

    /// Rosettes with their leaves (2) and open flowers (4).
    fn paint_avens(p: &mut Paint, c: u32, elev: i32, bloom: u32, seed: u32) {
        let cells = (p.side() / AVENS_CELL_MM as f32) as i32;
        for pass in 0..2 {
            for cell in (0..cells * cells).map(|k| [k % cells, k / cells]) {
                for i in 0..rosettes(cell, c, seed) {
                    let r = rosette(cell, i, elev, seed);
                    let at = [0, 1].map(|k| (cell[k] * AVENS_CELL_MM as i32) as f32 + r.at_mm[k]);
                    if pass == 0 {
                        for k in 0..r.leaves {
                            let l = r.leaf(k);
                            let (s, c) = l.az.sin_cos();
                            let (a, b) = (0.5 * l.len, 0.5 * l.width * AVENS_FILL);
                            p.blob(at[0] + a * c, at[1] + a * s, [a * c.abs() + b, a * s.abs() + b], 2, |x, y| ((x * c + y * s) / a).powi(2) + ((y * c - x * s) / b).powi(2) < 1.0);
                        }
                    } else {
                        for k in 0..r.stems * r.flowers {
                            let h = pcg4d([k, i, seed, (cell[0] * 1000 + cell[1]) as u32]);
                            if unit(h[0]) < AVENS_OPEN * bloom as f32 / 1000.0 {
                                let (x, y) = (at[0] + 30.0 * (unit(h[1]) - 0.5) * 4.0, at[1] + 30.0 * (unit(h[2]) - 0.5) * 4.0);
                                let q = 0.5 * AVENS_FLOWER_MM * AVENS_PETAL_FILL.sqrt();
                                p.blob(x, y, [q; 2], 4, |a, b| a * a + b * b < q * q);
                            }
                        }
                    }
                }
            }
        }
    }

    /// Cushions (1) with their open flowers (5).
    fn paint_cushions(p: &mut Paint, pm: u32, bloom: u32, seed: u32) {
        let cells = (p.side() / CUSHION_CELL_MM as f32) as i32;
        for cell in (0..cells * cells).map(|k| [k % cells, k / cells]) {
            let Some(c) = cushion(cell, pm, seed) else { continue };
            let at = [0, 1].map(|k| (cell[k] * CUSHION_CELL_MM as i32) as f32 + c.at_mm[k]);
            p.blob(at[0], at[1], [0.6 * c.d_mm as f32; 2], 1, |x, y| c.height(x, y) > 0.0);
            for i in 0..c.sites {
                if let Some((o, w)) = c.flower(i, bloom) {
                    let q = 0.5 * w * CAMPION_PETAL_FILL.sqrt();
                    p.blob(at[0] + o[0], at[1] + o[1], [q; 2], 5, |a, b| a * a + b * b < q * q);
                }
            }
        }
    }

    fn near(a: f32, b: f32, tol: f32, what: &str) {
        println!("{what}: near {a:.4} far {b:.4}");
        assert!((a / b - 1.0).abs() < tol, "{what}: near {a} far {b}");
    }

    #[test]
    fn cushions_keep_the_measured_sizes() {
        let (mut n, mut small, mut last) = (0, 0, 0);
        for i in 0..20_000 {
            let Some(c) = cushion([i, 3 - i], 500, 9) else { continue };
            assert_eq!(cushion([i, 3 - i], 500, 9), Some(c));
            n += 1;
            assert!((50..=510).contains(&c.d_mm) && (25.0..=76.2).contains(&c.height_mm), "{c:?}");
            small += (c.d_mm <= 250) as i32;
            last = last.max(c.d_mm);
            for k in 0..24 {
                let az = k as f32 * TAU / 24.0;
                for (a, m) in [(az.cos(), c.at_mm[0]), (az.sin(), c.at_mm[1])] {
                    let edge = m + a * c.radius(az);
                    assert!((0.0..=CUSHION_CELL_MM as f32).contains(&edge), "leaves its cell: {c:?}");
                }
            }
        }
        assert!((n as f32 / 20_000.0 - 0.5).abs() < 0.015, "{n}");
        // most are in the 5 to 25 cm of the Colorado source, some in the 15 to 51 cm of the other
        assert!((0.70..0.85).contains(&(small as f32 / n as f32)) && last > 380, "{small} of {n}, {last}");
    }

    #[test]
    fn avens_and_sedge_keep_the_measured_sizes() {
        let (mut flowers, mut stems, mut tundra) = (0, 0, 0.0);
        for i in 0..4_000 {
            let (a, b) = (rosette([i, 1], 0, 3_350, 5), rosette([i, 1], 0, 2_900, 5));
            assert_eq!(a, rosette([i, 1], 0, 3_350, 5));
            for r in [a, b] {
                assert!((25.0..=178.0).contains(&r.stem_mm) && r.pairs * 2 <= 26 && (1..=4).contains(&r.flowers), "{r:?}");
                stems += r.stems;
                flowers += r.stems * r.flowers;
            }
            assert!((25.0..=51.0).contains(&a.leaf_mm) && (100.0..=203.0).contains(&b.leaf_mm), "{} {}", a.leaf_mm, b.leaf_mm);
            tundra += a.leaf_mm / 4_000.0;
            let t = tuft([i, 1], 0, 5);
            assert!((0.05..=0.18).contains(&t.leaf_m) && (0.05..=0.22).contains(&t.culm_m), "{t:?}");
        }
        assert!((tundra - 38.0).abs() < 1.0, "{tundra}");
        assert!((flowers as f32 / stems as f32 - 2.5).abs() < 0.1 && (stems as f32 / 8_000.0 - 1.0 / 3.0).abs() < 0.02);
    }

    #[test]
    fn painted_cover_is_the_far_cover() {
        let mut p = Paint::new(8_000, 3.0);
        paint_cushions(&mut p, 1_000, 1_000, 3);
        let (leaf, petal) = (p.share(1), p.share(5));
        near(leaf + petal, cushion_cover(1_000), 0.03, "cushions");
        near(petal / (leaf + petal), petal_cover(1_000), 0.03, "petals on cushions");
        for (k, elev) in [(0, 3_000), (2, 3_000), (2, 3_150), (0, 3_300), (1, 3_300), (2, 3_300)] {
            let mut p = if elev > 3_200 { Paint::new(5_000, 1.0) } else { Paint::new(5_000, 4.0) };
            paint_avens(&mut p, avens_c(k, elev), elev, 0, 4);
            near(p.share(2), avens_cover(avens_c(k, elev), elev), 0.03, &format!("avens {k} at {elev}"));
            near(p.share(2), AVENS_PCT[k] as f32 / 100.0, 0.05, "avens as tabled");
        }
        for n in [45, 230] {
            let mut p = Paint::new(3_000, 1.0);
            paint_turf(&mut p, n, 6);
            near(p.share(3), turf_cover(n), 0.03, &format!("sedge {n}"));
        }
    }

    #[test]
    fn painted_stands_have_the_far_colour_and_the_measured_cover() {
        for (rock, snow, green, kind, cover) in [(600, 100, 300, Kind::Fellfield, 0.20..0.50), (100, 100, 500, Kind::Turf, 0.55..0.99), (100, 600, 600, Kind::Avens, 0.45..0.99)] {
            let mut turf = Paint::new(4_000, 3.0);
            paint_turf(&mut turf, stand(0, 0, rock, snow, green, 3_000, 1).tufts, 6);
            for (day, elev) in [(188.0, 3_300), (256.0, 3_000)] {
                let s = stand(0, 0, rock, snow, green, elev, 1);
                assert_eq!(s.kind, kind);
                let mut p = turf.clone();
                paint_avens(&mut p, s.avens_c, elev, bloom_pm(1, day, elev as f32), 4);
                paint_cushions(&mut p, s.cushion_pm, bloom_pm(0, day, elev as f32), 3);
                let share = [1, 2, 3, 4, 5].map(|v| p.share(v));
                let col = [CAMPION_LEAF, avens_colour(day, elev as f32), turf_colour(day, elev as f32), AVENS_PETAL, CAMPION_PETAL];
                let sum: f32 = share.iter().sum();
                let (c, m) = far(&s, day, elev as f32);
                near(sum, c, 0.03, &format!("{kind:?} day {day}"));
                assert!(cover.contains(&c), "{c}");
                for k in 0..3 {
                    near((0..5).map(|i| share[i] * col[i][k]).sum::<f32>() / sum, m[k], 0.03, "colour");
                }
            }
        }
    }

    #[test]
    fn the_year_follows_the_sources() {
        // June to August in flower, nothing in May or October, at every height of the zone
        for elev in [2_800.0, 3_000.0, 3_300.0, 3_500.0] {
            for k in 0..2 {
                assert_eq!((bloom_pm(k, 130.0, elev), bloom_pm(k, 275.0, elev)), (0, 0));
                assert!((152..244).any(|d| bloom_pm(k, d as f32, elev) > 950));
            }
        }
        let july = avens_colour(200.0, 3_300.0);
        let sept = avens_colour(256.0, 3_300.0);
        assert!(july[1] > 1.2 * july[0] && sept[0] > 2.5 * sept[1], "{july:?} {sept:?}");
        let (a, b) = (turf_colour(200.0, 3_300.0), turf_colour(270.0, 3_300.0));
        assert!(b[0] > 1.8 * a[0] && b[0] / b[1] > 1.3);
        // evergreen
        let c = campion_colour(290.0, 3_300.0);
        assert!((0..3).all(|k| (c[k] - CAMPION_LEAF[k]).abs() < 1e-6));
        // no jump from day to day
        for d in 100..300 {
            for f in [avens_colour, turf_colour, campion_colour] {
                let (x, y) = (f(d as f32, 3_100.0), f(d as f32 + 1.0, 3_100.0));
                assert!((0..3).all(|k| (x[k] - y[k]).abs() < 0.012), "{d}");
            }
        }
    }

    #[test]
    fn colonies_interfinger_and_repeat() {
        let mut n = [0; 3];
        for k in 0..10_000i64 {
            let s = stand(k * 971, k * 613, 380, 240, 600, 3_200, 2);
            assert_eq!(s, stand(k * 971, k * 613, 380, 240, 600, 3_200, 2));
            n[s.kind as usize] += 1;
        }
        assert!(n.iter().all(|&v| v > 500), "{n:?}");
    }
}
