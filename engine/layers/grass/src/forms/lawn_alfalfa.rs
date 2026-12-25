//! Mown Kentucky bluegrass lawn and irrigated alfalfa. Numbers, sources and what is only an
//! estimate: docs/research/species/lawn-alfalfa.md.
//!
//! **Not for the default world.** Both plants are introduced and ADR 0004 excludes them. This is
//! ready for a present-day mode, which needs its own accepted ADR.
//!
//! A lawn is a closed sward cut level: every blade that would pass the cutting plane ends in it.
//! An alfalfa field is a crop in four growths a year. Its cutting dates ([`field`]) set height,
//! leaf area, cover, bloom and colour of every day ([`growth`]).

use super::spec::*;

/// Kentucky bluegrass leaf (measured, 6 leaves) and clean cured grass (measured).
const BLUEGRASS: [f32; 3] = [0.095, 0.130, 0.053];
const DORMANT: [f32; 3] = [0.295, 0.201, 0.100];
/// Old grass litter (measured): what shows between the blades.
pub const THATCH: [f32; 3] = [0.153, 0.115, 0.078];
/// Estimates, no spectrum found: alfalfa leaf, stem, stubble, petals, hay fresh and dry.
pub const LEAF: [f32; 3] = [0.075, 0.108, 0.044];
pub const LEAF_T: f32 = 0.09;
pub const STEM: [f32; 3] = [0.105, 0.135, 0.060];
pub const STUBBLE: [f32; 3] = [0.24, 0.19, 0.10];
pub const PETAL: [f32; 3] = [0.20, 0.10, 0.36];
pub const HAY: [[f32; 3]; 2] = [[0.20, 0.19, 0.09], [0.26, 0.20, 0.10]];
/// Irrigated field soil: mean of the measured valley soils, dry and moist.
pub const SOIL: [f32; 3] = [0.160, 0.123, 0.086];

/// The lawn as the engine's own entry. The engine draws leaves of random length: a lawn also needs
/// [`blade`]'s cut at one height.
pub const POPR: Species = Species { code: "POPR", name: "Kentucky bluegrass, mown", green: BLUEGRASS, green_t: 0.126, cured: DORMANT, cured_share: -0.02, head: BLUEGRASS, leaf_m: 0.055, culm_m: 0.0, width_m: 0.0026, base_r_m: 0.045, lean: LEAN, droop: 0.0, crown_r_m: 0.055, leaves: 128, culms: 0, involute: false, head_type: 0 };
/// `pheno` at 1,400 m: green-up starts, (no heads, no seed), half brown, all brown.
pub const POPR_EXTRA: Extra = Extra { head_len_m: 0.0, head_width_m: 0.0, nod_rad: 0.0, awn_m: 0.0, spikelets: 0, pheno: [91., 366., 366., 327., 344.], leaf_range_m: [0.03, 0.135], culm_range_m: [0.0, 0.0], stands: &[] };

/// Side of the square one tuft of [`POPR`] fills, metres. Tufts stand edge to edge, so the sward is
/// closed: 20,000 blades per m^2, held to the measured leaf area.
pub const TUFT_M: f32 = 0.08;
pub const TUFTS_PER_M2: f32 = 1.0 / (TUFT_M * TUFT_M);
const LEAN: [f32; 2] = [0.10, 0.85];
/// Lowest point of a blade above the soil and its uncut length, metres (min, max).
const COLLAR: [f32; 2] = [0.002, 0.014];
const UNCUT: [f32; 2] = [0.030, 0.100];
const WIDTH: [f32; 2] = [0.0020, 0.0032];
/// Blade area as a share of length x width: a cut tip is square.
const CUT_FORM: f32 = 0.95;

fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}

fn mix(r: [f32; 2], t: f32) -> f32 {
    r[0] + (r[1] - r[0]) * t
}

fn blend(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t)
}

/// Integer draw in lo..=hi.
fn pick(h: u32, lo: i32, hi: i32) -> i32 {
    lo + ((h as u64 * (hi - lo + 1) as u64) >> 32) as i32
}

/// Piecewise line through `knots` in integers.
fn table(knots: &[(i32, i32)], x: i32) -> i32 {
    let mut a = knots[0];
    for &b in knots {
        if x < b.0 {
            return if x <= a.0 { a.1 } else { a.1 + (b.1 - a.1) * (x - a.0) / (b.0 - a.0) };
        }
        a = b;
    }
    a.1
}

/// Days the spring comes later at `elev_m` than at 1,400 m (Hopkins, 3.3 days per 100 m).
fn later(elev_m: i32) -> i32 {
    (elev_m - 1400) * 33 / 1000
}

// ---------------------------------------------------------------- lawn

/// Height of the sward of one lawn, millimetres. Cut to 51 to 90 mm every 5 to 9 days from March
/// to November, never by more than a third; 38 mm after the last mowing.
pub fn lawn_height_mm(lawn: [u32; 2], day: i32, elev_m: i32, seed: u32) -> i32 {
    let h = pcg4d([lawn[0], lawn[1], seed, 0x1a3e_0000]);
    let day_1400 = day - later(elev_m);
    if !(74..=322).contains(&day_1400) {
        return 38;
    }
    let (cut, every) = (pick(h[0], 51, 90), pick(h[1], 5, 9));
    let since = (day + pick(h[2], 0, every - 1)) % every;
    // Tenths of a millimetre a day: fast in May, slow in the heat and in the cold.
    let speed = table(&[(74, 5), (125, 40), (160, 40), (200, 22), (235, 22), (260, 30), (322, 3)], day_1400);
    (cut + since * speed / 10).min(cut * 3 / 2)
}

/// Share of blades that are brown. A lawn without water goes dormant in summer.
pub fn lawn_brown(day: i32, elev_m: i32, watered: bool) -> f32 {
    let d = day - later(elev_m);
    let winter = table(&[(91, 750), (110, 20), (309, 20), (344, 750)], d);
    let summer = if watered { 0 } else { table(&[(170, 0), (205, 850), (245, 850), (275, 0)], d) };
    winter.max(summer) as f32 / 1000.0
}

/// Side of the mower's pass (0 or 1) at `across_cm`: the blades lie one way and then the other.
pub fn mower_pass(across_cm: i64) -> u32 {
    across_cm.div_euclid(53).rem_euclid(2) as u32
}

/// One mown blade: root from the middle of the tuft's square (m), height of its base, azimuth, lean, length, width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blade {
    pub root: [f32; 2],
    pub base: f32,
    pub az: f32,
    pub lean: f32,
    pub len: f32,
    pub width: f32,
    /// Ends in the cutting plane: draw a square tip.
    pub cut: bool,
    pub brown: bool,
}

fn blade_len(height: f32, base: f32, lean: f32, uncut: f32) -> f32 {
    uncut.min((height - base).max(0.004) / lean.cos())
}

/// Blade `i` of the tuft at `addr` in a sward `height_mm` high with a brown share.
pub fn blade(addr: [u32; 3], seed: u32, i: u32, height_mm: i32, brown: f32) -> Blade {
    let a = pcg4d([addr[0], addr[1], addr[2] ^ (i << 8), seed ^ 0x1eaf_0001]);
    let b = pcg4d([a[0], a[1], a[2], a[3] ^ 0x9e37_79b9]);
    let c = pcg4d([b[0], b[1], b[2], b[3] ^ 0x9e37_79b9]);
    let tau = std::f32::consts::TAU;
    let root = [TUFT_M * (unit(a[0]) - 0.5), TUFT_M * (unit(a[1]) - 0.5)];
    let (base, lean, uncut) = (mix(COLLAR, unit(b[0])), mix(LEAN, unit(b[1])), mix(UNCUT, unit(b[2])));
    let len = blade_len(height_mm as f32 * 0.001, base, lean, uncut);
    Blade { root, base, az: tau * unit(a[2]), lean, len, width: mix(WIDTH, unit(b[3])), cut: len < uncut, brown: pick(c[0], 0, 999) < (brown * 1000.0) as i32 }
}

/// Far lawn: leaf area index and the share of the ground hidden from straight above.
pub fn lawn_far(height_mm: i32) -> (f32, f32) {
    const N: u32 = 12;
    let at = |r, i: u32| mix(r, (i as f32 + 0.5) / N as f32);
    let (mut len, mut flat) = (0.0, 0.0);
    for i in 0..N * N * N {
        let lean = at(LEAN, i / N % N);
        let l = blade_len(height_mm as f32 * 0.001, at(COLLAR, i % N), lean, at(UNCUT, i / N / N)) / (N * N * N) as f32;
        len += l;
        flat += l * lean.sin();
    }
    let k = TUFTS_PER_M2 * POPR.leaves as f32 * POPR.width_m * CUT_FORM;
    (k * len, 1.0 - (-k * flat).exp())
}

/// Mean colour of a lawn from straight above, before light: blades, and thatch in the gaps.
pub fn lawn_reflectance(height_mm: i32, brown: f32) -> [f32; 3] {
    blend(THATCH, blend(BLUEGRASS, DORMANT, brown), lawn_far(height_mm).1)
}

// ---------------------------------------------------------------- alfalfa

/// Day green-up starts at 1,400 m: 75 days (FAO 56, Idaho) before the median first cutting.
const GREEN_UP: i32 = 92;
/// First hard frost ends the year at 1,400 m (estimate).
const FROST: i32 = 295;
pub const STUBBLE_MM: i32 = 76;
/// Days the cut crop lies in windrows (estimate).
pub const HAY_DAYS: i32 = 4;
const PLANTS_PER_M2: u32 = 54;
const STEMS: u32 = 11;
/// Full height of the four growths and of what comes after the last cutting, mm.
const PEAK_MM: [i32; 5] = [800, 800, 720, 550, 300];

/// Cutting days of one field (day of year). The fourth is 0 where autumn comes first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    pub cuts: [i32; 4],
    /// Height against the mean field, percent.
    pub vigour: i32,
}

/// The year of the field at an address.
pub fn field(addr: [u32; 2], elev_m: i32, seed: u32) -> Field {
    let h = pcg4d([addr[0], addr[1], seed, 0xa1fa_1fa0]);
    let g = pcg4d([h[0], h[1], h[2], h[3] ^ 0x9e37_79b9]);
    let first = pick(h[0], 147, 187) + later(elev_m);
    let second = first + pick(h[1], 30, 42);
    let third = second + pick(h[2], 32, 44);
    let fourth = third + pick(h[3], 26, 38);
    Field { cuts: [first, second, third, if fourth > 283 { 0 } else { fourth }], vigour: pick(g[0], 88, 112) }
}

/// A field on one day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Growth {
    /// Cuttings done, and days since the last one (or since green-up; negative: winter).
    pub cuttings: usize,
    pub age: i32,
    /// Height of the live shoots and of the stubble between them, mm.
    pub shoot_mm: i32,
    pub stubble_mm: i32,
    /// Share of stems in flower and share of leaves browned by frost, per mille.
    pub bloom: i32,
    pub browned: i32,
}

/// Shoot height, per mille of the full height, against age, per mille of a full growth.
const FIRST: [(i32, i32); 9] = [(0, 30), (200, 80), (400, 200), (540, 340), (680, 510), (820, 750), (960, 950), (1000, 1000), (1250, 1080)];
const AGAIN: [(i32, i32); 7] = [(0, 20), (170, 130), (350, 330), (550, 620), (750, 850), (1000, 1000), (1250, 1080)];

pub fn growth(f: &Field, day: i32, elev_m: i32) -> Growth {
    let cuttings = f.cuts.iter().filter(|&&c| c > 0 && c <= day).count();
    let last = if cuttings == 0 { GREEN_UP + later(elev_m) } else { f.cuts[cuttings - 1] };
    let frost = FROST - later(elev_m) / 2;
    let age = day - last;
    let stubble_mm = if cuttings == 0 { 40 } else { STUBBLE_MM };
    if age < 0 {
        return Growth { cuttings, age, shoot_mm: 0, stubble_mm, bloom: 0, browned: 1000 };
    }
    let done = |full: i32| (day.min(frost) - last).max(0) * 1000 / full;
    // A field cut three times grows on after its last cutting; nothing cuts it again.
    let peak = if f.cuts[3] == 0 && cuttings == 3 { PEAK_MM[4] } else { PEAK_MM[cuttings] };
    let part = if cuttings == 0 { table(&FIRST, done(75)) } else { table(&AGAIN, done(36)) };
    let bloom = if cuttings < 3 { ((done(if cuttings == 0 { 75 } else { 36 }) - 1000) * 2).clamp(0, 500) } else { 0 };
    Growth { cuttings, age, shoot_mm: peak * f.vigour / 100 * part / 1000, stubble_mm, bloom, browned: table(&[(0, 0), (20, 1000)], day - frost) }
}

/// Leaf area index of shoots of a height: the line through the irrigated Ningxia plots.
pub fn alfalfa_lai(shoot_mm: i32) -> f32 {
    0.0070 * (shoot_mm - 30).max(0) as f32
}

/// Share of the ground the leaves hide from straight above, fitted to painted leaves
/// (test `alfalfa_leaves_give_the_far_field`).
pub fn alfalfa_cover(shoot_mm: i32) -> f32 {
    let l = alfalfa_lai(shoot_mm);
    let mut a = DEPTH[0];
    for b in DEPTH {
        if l < b.0 {
            return 1.0 - (-(a.1 + (b.1 - a.1) * (l - a.0) / (b.0 - a.0))).exp();
        }
        a = b;
    }
    1.0 - (-a.1).exp()
}
/// Leaf area index against -ln(gap) of the painted leaves.
const DEPTH: [(f32, f32); 7] = [(0.0, 0.0), (0.35, 0.223), (0.84, 0.462), (1.89, 0.914), (3.57, 1.682), (5.11, 2.408), (6.5, 3.06)];

/// One stem: root (m, in its square metre), azimuth and lean, height, leaves, in flower.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stem {
    pub root: [f32; 2],
    pub az: f32,
    pub lean: f32,
    pub height_mm: i32,
    pub leaves: u32,
    pub bloom: bool,
}

pub const STEMS_PER_M2: u32 = PLANTS_PER_M2 * STEMS;

/// Stem `i` (below [`STEMS_PER_M2`]) of a square metre: 54 crowns with 11 stems each.
pub fn stem(m2: [u32; 2], seed: u32, i: u32, g: &Growth) -> Stem {
    let p = pcg4d([m2[0], m2[1], i / STEMS, seed ^ 0xc403_0000]);
    let a = pcg4d([p[0], p[1], p[2], i % STEMS]);
    let b = pcg4d([a[0], a[1], a[2], a[3] ^ 0x9e37_79b9]);
    let tau = std::f32::consts::TAU;
    // Stems of a crown lean outwards, away from its middle.
    let (r, th) = (0.045 * unit(a[0]).sqrt(), tau * unit(a[1]));
    let height_mm = g.shoot_mm * pick(a[2], 80, 120) / 100;
    // One leaf every 41 mm above 30 mm: 0.0070 per mm of leaf area on 594 stems of 3 x 161 mm^2.
    let leaves = ((height_mm - 30).max(0) * 244 + pick(a[3], 0, 9999)) / 10_000;
    Stem { root: [unit(p[0]) + r * th.cos(), unit(p[1]) + r * th.sin()], az: th + unit(b[0]) - 0.5, lean: 0.05 + 6.0 * r * unit(b[1]) + 0.1 * unit(b[2]), height_mm, leaves: leaves as u32, bloom: pick(b[3], 0, 999) < g.bloom }
}

/// One leaflet, a flat ellipse-like blade: centre (m, z above ground), azimuth, tilt from level,
/// length, width.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Leaflet {
    pub at: [f32; 3],
    pub az: f32,
    pub tilt: f32,
    pub len: f32,
    pub width: f32,
}

/// Leaflet area as a share of length x width (Ningxia, from the listed areas).
pub const LEAFLET_FORM: f32 = 0.69;

/// The three leaflets of leaf `j` of a stem. `key`: any integers that name the stem.
pub fn leaf(key: [u32; 3], s: &Stem, j: u32) -> [Leaflet; 3] {
    let a = pcg4d([key[0], key[1], key[2], j ^ 0x3fea_0000]);
    let b = pcg4d([a[0], a[1], a[2], a[3] ^ 0x9e37_79b9]);
    let h = s.height_mm as f32 * 0.001;
    // Leaves alternate up the stem from 0.15 of its height; the tip carries the youngest.
    let up = h * (0.15 + 0.85 * (j as f32 + unit(a[0])) / s.leaves.max(1) as f32);
    let az = s.az + 2.4 * j as f32 + 0.6 * (unit(a[1]) - 0.5);
    let petiole = 0.005 + 0.015 * unit(a[2]);
    let len = 0.010 + 0.0105 * (unit(b[0]) + unit(b[1]));
    let width = len * (0.42 + 0.224 * unit(b[2]));
    let out = up * s.lean.tan();
    let node = [s.root[0] + out * s.az.cos() + petiole * az.cos(), s.root[1] + out * s.az.sin() + petiole * az.sin()];
    std::array::from_fn(|k| {
        let la = az + [0.0, 1.35, -1.35][k];
        let tilt = 0.2 + 0.9 * unit(b[3].rotate_left(k as u32 * 11));
        let d = 0.5 * len * tilt.cos();
        Leaflet { at: [node[0] + d * la.cos(), node[1] + d * la.sin(), up + 0.5 * len * tilt.sin()], az: la, tilt, len, width }
    })
}

/// A raceme: length and flowers. Flowers are 8 to 10 mm long.
pub fn raceme(key: [u32; 4]) -> (f32, u32) {
    let a = pcg4d(key);
    (0.010 + 0.030 * unit(a[0]), pick(a[1], 8, 25) as u32)
}

/// Windrow of drying hay at `across_cm`: 1.4 m wide, one every 4.3 m of the mower's swath.
pub fn windrow(across_cm: i64) -> bool {
    across_cm.rem_euclid(430) < 140
}

/// Mean colour of a field from straight above, before light.
pub fn alfalfa_reflectance(g: &Growth) -> [f32; 3] {
    let cover = alfalfa_cover(g.shoot_mm);
    // Stubble stands on a tenth of the ground, dead leaves and litter lie on a third (estimate).
    let ground = blend(blend(SOIL, THATCH, 0.33), STUBBLE, if g.cuttings > 0 { 0.10 } else { 0.05 });
    let live = blend(blend(LEAF, STEM, 0.08), HAY[1], g.browned as f32 / 1000.0);
    let flowers = 0.06 * g.bloom as f32 / 1000.0;
    let c = blend(ground, blend(live, PETAL, flowers), cover);
    if g.cuttings > 0 && g.age < HAY_DAYS {
        let hay = blend(HAY[0], HAY[1], g.age as f32 / HAY_DAYS as f32);
        return blend(c, hay, 140.0 / 430.0);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn within(v: f32, r: [f32; 2]) -> bool {
        v >= r[0] - 1e-6 && v <= r[1] + 1e-6
    }

    /// Cells of a square, `side` metres, that wraps round.
    struct Paint {
        side: f32,
        n: i32,
        hit: Vec<bool>,
    }

    impl Paint {
        fn new(side: f32, n: i32) -> Self {
            Paint { side, n, hit: vec![false; (n * n) as usize] }
        }
        /// Rectangle or ellipse, half sizes `a` along `az` and `b` across.
        fn add(&mut self, at: [f32; 2], az: f32, a: f32, b: f32, round: bool) {
            let n = self.n as f32 / self.side;
            let r = (a.hypot(b) * n).ceil() as i32 + 1;
            let (gx, gy) = ((at[0] * n).floor() as i32, (at[1] * n).floor() as i32);
            for y in gy - r..=gy + r {
                for x in gx - r..=gx + r {
                    let d = [(x as f32 + 0.5) / n - at[0], (y as f32 + 0.5) / n - at[1]];
                    let (u, v) = ((d[0] * az.cos() + d[1] * az.sin()) / a, (d[1] * az.cos() - d[0] * az.sin()) / b);
                    if if round { u * u + v * v <= 1.0 } else { u.abs() <= 1.0 && v.abs() <= 1.0 } {
                        self.hit[(y.rem_euclid(self.n) * self.n + x.rem_euclid(self.n)) as usize] = true;
                    }
                }
            }
        }
        fn cover(&self) -> f32 {
            self.hit.iter().filter(|&&h| h).count() as f32 / self.hit.len() as f32
        }
    }

    #[test]
    fn lawn_is_cut_as_utah_cuts_it() {
        for i in 0..3000u32 {
            for day in [100, 140, 176, 201, 280] {
                let h = lawn_height_mm([i, 3], day, 1400, 1);
                assert_eq!(h, lawn_height_mm([i, 3], day, 1400, 1));
                assert!((51..=135).contains(&h), "{h}");
            }
            assert_eq!(lawn_height_mm([i, 3], 340, 1400, 1), 38);
        }
        assert!(lawn_brown(176, 1400, true) < 0.05 && lawn_brown(220, 1400, false) > 0.8 && lawn_brown(10, 1400, true) > 0.7);
    }

    #[test]
    fn lawn_has_the_measured_leaf_area() {
        // 2.3 at 2 inches (Madison 1971); 50 to 91 % more at 7.62 than at 3.81 cm (Lee 2011).
        let two = lawn_far(51).0;
        let ratio = lawn_far(76).0 / lawn_far(38).0;
        println!("lawn leaf area 38/51/70/76 mm: {:.2} {two:.2} {:.2} {:.2}, ratio {ratio:.2}", lawn_far(38).0, lawn_far(70).0, lawn_far(76).0);
        assert!((two / 2.3 - 1.0).abs() < 0.05, "{two}");
        assert!((1.50..=1.91).contains(&ratio), "{ratio}");
        assert!((2.75..=3.15).contains(&lawn_far(70).0), "{}", lawn_far(70).0);
    }

    #[test]
    fn lawn_blades_end_in_the_cutting_plane_and_give_the_far_lawn() {
        for mm in [38, 70, 100] {
            let (mut p, mut area, mut cut, mut n, mut brown) = (Paint::new(0.8, 1600), 0.0f64, 0, 0, 0);
            for t in 0..100u32 {
                let q = [((t % 10) as f32 + 0.5) * TUFT_M, ((t / 10) as f32 + 0.5) * TUFT_M];
                for i in 0..POPR.leaves {
                    let b = blade([t, 2, 3], 9, i, mm, 0.25);
                    assert!(b.base + b.len * b.lean.cos() <= mm as f32 * 0.001 + 1e-5, "tip above the cut {b:?}");
                    assert!(within(b.width, [0.0020, 0.0049]));
                    let run = 0.5 * b.len * b.lean.sin();
                    p.add([q[0] + b.root[0] + run * b.az.cos(), q[1] + b.root[1] + run * b.az.sin()], b.az, run, 0.5 * b.width * CUT_FORM, false);
                    area += (b.len * b.width * CUT_FORM) as f64 / 0.64;
                    (cut, n, brown) = (cut + b.cut as u32, n + 1, brown + b.brown as u32);
                }
            }
            let (lai, cover) = lawn_far(mm);
            println!("lawn {mm} mm: leaf area near {area:.2} far {lai:.2}, cover near {:.3} far {cover:.3}, cut tips {:.2}", p.cover(), cut as f32 / n as f32);
            assert!((area as f32 / lai - 1.0).abs() < 0.03 && (p.cover() / cover - 1.0).abs() < 0.03);
            assert!((brown as f32 / n as f32 - 0.25).abs() < 0.01);
        }
    }

    #[test]
    fn fields_are_cut_when_utah_cuts() {
        // (cutting, day of year, percent done): NASS Utah, one year or the 5-year mean.
        let done = |k: usize, day: i32| (0..5000u32).filter(|&i| { let c = field([i, 1], 1400, 3).cuts[k]; c > 0 && c <= day }).count() as f32 / 50.0;
        for (k, day, want) in [(0, 154, 6.), (0, 161, 39.), (0, 168, 54.), (0, 182, 88.), (1, 201, 51.), (1, 215, 81.), (1, 238, 95.), (2, 238, 43.), (2, 257, 85.), (2, 269, 95.)] {
            println!("cutting {} day {day}: {:.0} % (Utah {want})", k + 1, done(k, day));
            assert!((done(k, day) - want).abs() < 15.0, "cutting {} day {day}: {}", k + 1, done(k, day));
        }
        // Fourth: 5 to 34 % in mid September, 32 to 56 % on 26 September.
        assert!((5.0..=34.0).contains(&done(3, 259)) && (32.0..=56.0).contains(&done(3, 269)), "{} {}", done(3, 259), done(3, 269));
    }

    #[test]
    fn heights_follow_the_plots() {
        let f = Field { cuts: [167, 203, 241, 273], vigour: 100 };
        // Height when cut against Fargo, Arizona and Ningxia.
        for (k, r) in [(0, [700, 840]), (1, [700, 870]), (2, [530, 860]), (3, [500, 630])] {
            let h = growth(&f, f.cuts[k] - 1, 1400).shoot_mm;
            println!("growth {} cut at {h} mm", k + 1);
            assert!(h >= r[0] && h <= r[1], "{k} {h}");
        }
        // Regrowth in days since the cutting: third growth 2017 and second growth 2018, cm.
        for (age, r) in [(6, [80, 120]), (13, [230, 320]), (20, [440, 560]), (26, [600, 780])] {
            let h = growth(&f, 167 + age, 1400).shoot_mm;
            assert!(h >= r[0] && h <= r[1], "age {age}: {h}");
        }
        for i in 0..3000u32 {
            let f = field([i, 9], 1400, 1);
            for day in 1..=365 {
                let g = growth(&f, day, 1400);
                assert!((0..=1000).contains(&g.shoot_mm), "{g:?}");
                assert!(g.cuttings == 0 || g.age > 3 || g.shoot_mm < 100, "{g:?}");
            }
        }
        for (mm, lai) in [(110, 0.62), (300, 1.98), (540, 4.34), (760, 5.7), (870, 5.98)] {
            assert!((alfalfa_lai(mm) - lai).abs() < 0.8, "{mm}");
        }
    }

    #[test]
    fn alfalfa_leaves_give_the_far_field() {
        let mut bad = 0;
        for mm in [80, 200, 300, 420, 650, 760] {
            let g = Growth { cuttings: 1, age: 9, shoot_mm: mm, stubble_mm: 76, bloom: 0, browned: 0 };
            let (mut cover, mut area, mut leaves) = (0.0, 0.0f64, 0);
            const M: u32 = 6;
            for m in 0..M {
                let mut p = Paint::new(1.0, 700);
                for i in 0..STEMS_PER_M2 {
                    let s = stem([m, 4], 11, i, &g);
                    leaves += s.leaves;
                    for j in 0..s.leaves {
                        for l in leaf([m, 4, i], &s, j) {
                            assert!(within(l.len, [0.005, 0.031]) && within(l.width, [0.002, 0.0201]), "{l:?}");
                            area += (l.len * l.width * LEAFLET_FORM) as f64 / M as f64;
                            let squeeze = (LEAFLET_FORM / std::f32::consts::FRAC_PI_4).sqrt();
                            p.add([l.at[0], l.at[1]], l.az, 0.5 * l.len * l.tilt.cos() * squeeze, 0.5 * l.width * squeeze, true);
                        }
                    }
                }
                cover += p.cover() / M as f32;
            }
            let (lai, far) = (alfalfa_lai(mm), alfalfa_cover(mm));
            println!("alfalfa {mm} mm: leaves per stem {:.1}, leaf area near {area:.2} far {lai:.2}, cover near {cover:.3} far {far:.3}", leaves as f32 / (M * STEMS_PER_M2) as f32);
            bad += ((area as f32 / lai - 1.0).abs() > 0.04 || (cover / far - 1.0).abs() > 0.03) as u32;
        }
        assert_eq!(bad, 0, "leaf area or cover: near and far differ");
        let davis = |lai: f32| alfalfa_cover((lai / 0.0070) as i32 + 30);
        println!("cover at leaf area 0.3 / 1.9 / 3.7: {:.2} {:.2} {:.2} (Davis 0.12, 0.50, near 1)", davis(0.3), davis(1.9), davis(3.7));
        assert!((davis(0.3) - 0.12).abs() < 0.12 && (davis(1.9) - 0.50).abs() < 0.12 && davis(3.7) > 0.75);
    }

    #[test]
    fn the_same_address_gives_the_same_plant_and_flowers_fit() {
        let f = field([7, 8], 1500, 2);
        assert_eq!(f, field([7, 8], 1500, 2));
        let g = growth(&f, 176, 1500);
        assert_eq!(stem([1, 2], 3, 40, &g), stem([1, 2], 3, 40, &g));
        for i in 0..2000 {
            let (len, n) = raceme([i, 1, 2, 3]);
            assert!(within(len, [0.010, 0.040]) && (8..=25).contains(&n));
        }
        let wide = (0..43_000).filter(|&x| windrow(x)).count() as f32 / 43_000.0;
        assert!((wide - 140.0 / 430.0).abs() < 0.001);
    }

    #[test]
    fn print_the_year() {
        // Mean of 2,000 fields at 1,400 m, and the lawn.
        for day in [115, 140, 161, 176, 201, 227, 258, 288, 330] {
            let (mut h, mut c, mut rgb, mut cut) = (0.0, 0.0, [0.0f32; 3], 0);
            for i in 0..2000u32 {
                let g = growth(&field([i, 1], 1400, 3), day, 1400);
                h += g.shoot_mm.max(g.stubble_mm) as f32 / 2000.0;
                c += alfalfa_cover(g.shoot_mm) / 2000.0;
                let r = alfalfa_reflectance(&g);
                (0..3).for_each(|k| rgb[k] += r[k] / 2000.0);
                cut += (g.cuttings > 0 && g.age < 10) as u32;
            }
            println!("day {day}: alfalfa {:.0} cm, cover {c:.2}, {:.3}/{:.3}/{:.3}, cut in the last 10 days {:.0} % | lawn {:.3?}", h / 10.0, rgb[0], rgb[1], rgb[2], cut as f32 / 20.0, lawn_reflectance(70, lawn_brown(day, 1400, true)));
        }
        let f = Field { cuts: [167, 203, 241, 273], vigour: 100 };
        for age in [1, 5, 10, 15, 20, 25, 35] {
            let g = growth(&f, 167 + age, 1400);
            println!("{age} days after the cutting: {} mm, leaf area {:.1}, cover {:.2}, {:.3?}", g.shoot_mm.max(g.stubble_mm), alfalfa_lai(g.shoot_mm), alfalfa_cover(g.shoot_mm), alfalfa_reflectance(&g));
        }
    }
}
