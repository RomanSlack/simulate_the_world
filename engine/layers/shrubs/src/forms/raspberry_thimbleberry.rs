//! Thimbleberry (Rubus parviflorus, RUPA) and wild red raspberry (Rubus idaeus subsp. strigosus,
//! RUID) as crown kinds, with their canes, leaves and patches. Sources and the status of every
//! number: docs/research/species/raspberry-thimbleberry.md.

#[path = "../kinds.rs"]
mod kinds;
use kinds::*;

pub const THIMBLEBERRY: ShrubKind = ShrubKind {
    name: "thimbleberry",
    height_m: [0.45, 0.85, 1.30],
    width: 1.4,
    foot: 0.25,
    lobes: 7,
    lobe_r: 0.42,
    lobe_flat: 0.45,
    stems: 12,
    stem_r: 0.0053,
    spread: 0.85,
    crook: 0.1,
    bark: [0.250, 0.190, 0.125],
    leaf: Leaf::Lobed,
    leaf_m: [0.125, 0.135],
    leaf_up: 0.0,
    lai: 1.45,
    refl: [0.069, 0.098, 0.035],
    trans: [0.088, 0.116, 0.000],
    days: [110.0, 140.0, 275.0, 290.0],
    autumn: [0.380, 0.270, 0.035],
    accent: [0.700, 0.700, 0.660],
    accent_share: 0.01,
    accent_days: [136.0, 176.0],
    clonal: true,
    share: [0.0, 0.0, 0.0, 0.0, 0.06, 0.0025],
    elev_m: [1450.0, 1700.0, 2600.0, 3000.0],
    north: 0.3,
};

pub const RED_RASPBERRY: ShrubKind = ShrubKind {
    name: "red raspberry",
    height_m: [0.45, 0.75, 1.10],
    width: 1.2,
    foot: 0.10,
    lobes: 8,
    lobe_r: 0.38,
    lobe_flat: 0.75,
    stems: 13,
    stem_r: 0.0047,
    spread: 0.7,
    crook: 0.25,
    bark: [0.170, 0.090, 0.075],
    leaf: Leaf::Pinnate,
    leaf_m: [0.10, 0.11],
    leaf_up: 0.15,
    lai: 1.97,
    refl: [0.063, 0.097, 0.031],
    trans: [0.097, 0.127, 0.004],
    days: [130.0, 155.0, 272.0, 290.0],
    autumn: [0.340, 0.150, 0.045],
    accent: [0.300, 0.020, 0.015],
    accent_share: 0.002,
    accent_days: [210.0, 253.0],
    clonal: true,
    share: [0.0; COMMS],
    elev_m: [1800.0, 2200.0, 3150.0, 3500.0],
    north: 0.35,
};

/// What a crown kind cannot say.
pub struct Form {
    pub kind: &'static ShrubKind,
    pub canes_per_m2: u32,
    /// Leaves of a cane: fewest, most.
    pub leaves: (u32, u32),
    /// Length and width (m) of one blade: the leaf, or one leaflet.
    pub blade_m: [f32; 2],
    /// Share of its length times width that a blade fills.
    pub blade_fill: f32,
    /// Leaf stalk (m), at the top and at the bottom of the cane.
    pub stalk_m: [f32; 2],
    /// Longest side shoot of a flowering cane (m): its leaves stand on them.
    pub shoot_m: f32,
    /// Largest lean of a blade from level (degrees).
    pub tilt_deg: f32,
    /// Reflectance of the underside.
    pub under: [f32; 3],
    /// Day of the year when 10, 50 and 90% of the clones flower, and carry fruit, at the height of the records.
    pub flower_days: [u32; 3],
    pub fruit_days: [u32; 3],
}

pub const FORMS: [Form; 2] = [
    Form {
        kind: &THIMBLEBERRY,
        canes_per_m2: 11,
        leaves: (9, 15),
        blade_m: [0.125, 0.135],
        blade_fill: 0.65,
        stalk_m: [0.06, 0.18],
        shoot_m: 0.0,
        tilt_deg: 25.0,
        under: [0.120, 0.155, 0.085],
        flower_days: [151, 173, 191],
        fruit_days: [185, 208, 239],
    },
    Form {
        kind: &RED_RASPBERRY,
        canes_per_m2: 20,
        leaves: (11, 17),
        blade_m: [0.064, 0.041],
        blade_fill: 0.67,
        stalk_m: [0.03, 0.06],
        shoot_m: 0.20,
        tilt_deg: 45.0,
        under: [0.280, 0.310, 0.220],
        flower_days: [162, 191, 210],
        fruit_days: [210, 235, 253],
    },
];
pub const THIMBLE: usize = 0;
pub const RASP: usize = 1;

/// Mean crown area (m2) of the crowns [`crown`] gives, and the share of that ground its leaves hide
/// from above in summer.
pub const CROWN_AREA_M2: [f32; 2] = [1.294, 0.727];
pub const CROWN_COVER: [f32; 2] = [0.614, 0.514];

/// Width (m) of a cell of [`patch`]: its area is that of an FIA subplot, 168 m2.
pub const CELL_M: f32 = 12.97;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    /// Measured (FIA).
    DouglasFir = 0,
    SubalpineFir = 1,
    Aspen = 2,
    /// Estimates: no plots there.
    CreekBank = 3,
    TalusEdge = 4,
}
/// Cells with a clone, of 65,536, by species and `Site`.
pub const CLONES_Q16: [[u32; 5]; 2] = [[1966, 455, 0, 26214, 0], [0, 0, 0, 1311, 9830]];
/// Radius (m) of a clone, smallest and largest.
pub const CLONE_R_M: [[f32; 2]; 2] = [[1.8, 3.60], [1.0, 2.6]];

/// pcg4d (Jarzynski and Olano 2020), as in procgen-core.
fn pcg4d(v: [u32; 4]) -> [u32; 4] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    for k in 0..2 {
        v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[3]));
        v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
        v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
        v[3] = v[3].wrapping_add(v[1].wrapping_mul(v[2]));
        if k == 0 {
            v = v.map(|x| x ^ (x >> 16));
        }
    }
    v
}
fn f(x: u32) -> f32 {
    (x >> 8) as f32 / 16_777_216.0
}
fn salt(sp: usize, what: u32) -> u32 {
    0x5275_6200 ^ ((sp as u32) << 4) ^ what
}

/// The clone of a cell, if it has one: centre (m from the cell's corner) and radius (m).
pub fn patch(sp: usize, site: Site, cell: [u32; 3], seed: u32) -> Option<([f32; 2], f32)> {
    let h = pcg4d([cell[0], cell[1], cell[2], seed ^ salt(sp, 1)]);
    if h[0] >> 16 >= CLONES_Q16[sp][site as usize] {
        return None;
    }
    let [lo, hi] = CLONE_R_M[sp];
    let r = lo + (hi - lo) * f(h[1]);
    Some(([r + (CELL_M - 2.0 * r) * f(h[2]), r + (CELL_M - 2.0 * r) * f(h[3])], r))
}

/// Height and radius (m) of the crown at an address.
pub fn crown(sp: usize, addr: [u32; 3], seed: u32) -> (f32, f32) {
    let h = pcg4d([addr[0], addr[1], addr[2], seed ^ salt(sp, 2)]);
    let [lo, mid, hi] = FORMS[sp].kind.height_m;
    // 10%, mean and 90% of the table on a line through the shares 0.1, 0.5 and 0.9
    let u = 0.02 + 0.96 * f(h[0]);
    let height = mid + (if u < 0.5 { mid - lo } else { hi - mid }) * (u - 0.5) / 0.4;
    (height, 0.5 * height * FORMS[sp].kind.width * (0.75 + 0.5 * f(h[1])))
}

/// Canes in a crown: integer square decimetres of ground times the density, plus hashed noise.
pub fn cane_count(sp: usize, addr: [u32; 3], seed: u32, crown_area_dm2: u32) -> u32 {
    let h = pcg4d([addr[0], addr[1], addr[2], seed ^ salt(sp, 3)]);
    // 0.75 to 1.25 of the mean, in 1/1024, and rounding by hash so that the mean stays
    (crown_area_dm2 * FORMS[sp].canes_per_m2 * (768 + h[0] % 513) + h[1] % 102_400) / 102_400
}

/// One cane. Crown frame, metres, z up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cane {
    pub root: [f32; 2],
    pub tip: [f32; 3],
    pub base_radius_m: f32,
    /// First-year canes have no side shoots, flowers or fruit; raspberry leaves have 5 leaflets
    /// on them and 3 on the others.
    pub first_year: bool,
    pub leaves: u32,
    hash: u32,
}

/// Cane `k` of the crown at an address.
pub fn cane(sp: usize, addr: [u32; 3], seed: u32, k: u32) -> Cane {
    let form = &FORMS[sp];
    let (h, r) = crown(sp, addr, seed);
    let a = pcg4d([addr[0] ^ (k << 16), addr[1], addr[2] ^ k, seed ^ salt(sp, 4)]);
    let b = pcg4d([a[0], a[1], k, seed]);
    let first_year = b[3] & 1 == 0;
    let az = f(a[0]) * std::f32::consts::TAU;
    let (s, c) = az.sin_cos();
    let q = f(a[1]).sqrt();
    let root = [r * form.kind.spread * q * c, r * form.kind.spread * q * s];
    // flowering raspberry canes lean out over the edge; the rest stand
    let top = h * (1.0 - 0.3 * q * q) * (0.85 + 0.15 * f(a[2]));
    let out = if first_year { 0.9 * form.kind.spread * q + 0.1 * q } else { q };
    let (lo, hi) = form.leaves;
    Cane {
        root,
        tip: [r * out * c, r * out * s, top],
        base_radius_m: form.kind.stem_r * 0.5 * (h + form.kind.height_m[1]) * (0.85 + 0.3 * f(b[0])),
        first_year,
        leaves: lo + b[1] % (hi - lo + 1),
        hash: b[2],
    }
}

/// One leaf: where its blade (or the end leaflet) begins, the way it points, its lean.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LeafAt {
    pub at: [f32; 3],
    pub azimuth: f32,
    pub tilt: f32,
    pub stalk_m: f32,
    /// Length and width (m) of a blade or leaflet.
    pub blade_m: [f32; 2],
    pub leaflets: u32,
    /// Low byte: see [`turned_q8`].
    pub hash: u32,
}

/// Leaf `i` of a cane, from the bottom.
pub fn leaf(sp: usize, c: &Cane, i: u32) -> LeafAt {
    let form = &FORMS[sp];
    let h = pcg4d([c.hash, i, sp as u32, 0x4c65_6166]);
    let foot = form.kind.foot;
    let t = (i as f32 + 0.5) / c.leaves as f32;
    let up = foot + (1.0 - foot) * t;
    // alternate leaves, five to two turns
    let azimuth = f(c.hash) * std::f32::consts::TAU + i as f32 * 0.8 * std::f32::consts::PI + 0.5 * (f(h[0]) - 0.5);
    let stalk_m = form.stalk_m[1] + (form.stalk_m[0] - form.stalk_m[1]) * t;
    // the top leaves are small; 0.7 to 1.3 of the mean over the cane
    let size = 1.15 - 0.3 * t + 0.3 * (f(h[1]) - 0.5);
    let blade_m = form.blade_m.map(|x| x * size);
    let reach = stalk_m + if c.first_year { 0.0 } else { form.shoot_m * f(h[3]) };
    LeafAt {
        at: [
            c.root[0] + (c.tip[0] - c.root[0]) * up + reach * azimuth.cos(),
            c.root[1] + (c.tip[1] - c.root[1]) * up + reach * azimuth.sin(),
            c.tip[2] * up,
        ],
        azimuth,
        tilt: form.tilt_deg.to_radians() * f(h[2]),
        stalk_m,
        blade_m,
        leaflets: if sp == THIMBLE { 1 } else if c.first_year { 5 } else { 3 },
        hash: h[3],
    }
}

/// One blade seen from above: middle and direction (from the middle of the crown), length, width.
#[derive(Clone, Copy, Debug)]
pub struct Blade {
    pub mid: [f32; 2],
    pub dir: [f32; 2],
    pub len: f32,
    pub wid: f32,
}

/// Blade `j` of a leaf: 0 is the thimbleberry blade or the end leaflet, then the side pairs.
pub fn leaflet(l: &LeafAt, j: u32) -> Blade {
    let [len, wid] = l.blade_m;
    let side = if j == 0 { 0.0 } else if j & 1 == 1 { 1.0 } else { -1.0 };
    // stalk of the end leaflet 0.3 of its length, second pair 0.25 lower; pairs stand out at 55 degrees
    let from = -0.3 * len - 0.25 * len * (j.saturating_sub(1) / 2) as f32;
    let (from, turn) = if j == 0 { (0.0, 0.0) } else { (from, side * 55f32.to_radians()) };
    let (s0, c0) = l.azimuth.sin_cos();
    let (s, c) = (l.azimuth + turn).sin_cos();
    let half = 0.5 * len;
    Blade { mid: [l.at[0] + from * c0 + half * c, l.at[1] + from * s0 + half * s], dir: [c, s], len, wid }
}

/// Leaves that have turned, of 256, by day of year at 1,700 m. A leaf is turned when the low byte
/// of its hash lies under this, so the far mean is the same number.
pub fn turned_q8(sp: usize, day: u32) -> u32 {
    let a = FORMS[sp].kind.days[2] as u32 - 30;
    (day.clamp(a, a + 60) - a) * 256 / 60
}

/// Middle day of the flowers or the fruit of a clone: 10, 50 and 90% of the clones by the table.
pub fn clone_day(days: [u32; 3], clone_hash: u32) -> u32 {
    let u = 20 + (((clone_hash >> 16) * 984) >> 16); // of 1024
    let [a, b, c] = days;
    if u < 512 { b - (b - a) * (512 - u) / 410 } else { b + (c - b) * (u - 512) / 410 }
}

/// Mean reflectance of the leaves on a day, for the far view: green and turned by [`turned_q8`].
pub fn mean_reflectance(sp: usize, day: u32) -> [f32; 3] {
    let k = FORMS[sp].kind;
    let t = turned_q8(sp, day) as f32 / 256.0;
    std::array::from_fn(|i| k.refl[i] * (1.0 - t) + k.autumn[i] * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;
    const N: u32 = 4000;

    /// The table file typed a second time: the tests hold the constants above to these numbers.
    struct Row {
        height: [f32; 3],
        /// Tallest plant and longest blade a source gives inland (m).
        height_max: f32,
        blade: [f32; 2],
        blade_width: [f32; 2],
        whole_leaf: [f32; 2],
        cane_mm: f32,
        canes: f32,
        leaves: f32,
        lai: f32,
        /// First leaf, full leaf, half turned, half fallen.
        days: [f32; 4],
        flower: [u32; 3],
        fruit: [u32; 3],
        refl: [f32; 3],
        autumn: [f32; 3],
        elev: [f32; 3],
    }
    const TABLE: [Row; 2] = [
        Row {
            height: [0.45, 0.85, 1.30],
            height_max: 1.8,
            blade: [0.125, 0.135],
            blade_width: [0.075, 0.20],
            whole_leaf: [0.125, 0.135],
            cane_mm: 9.0,
            canes: 11.0,
            leaves: 12.0,
            lai: 1.45,
            days: [110.0, 140.0, 275.0, 290.0],
            flower: [151, 173, 191],
            fruit: [185, 208, 239],
            refl: [0.069, 0.098, 0.035],
            autumn: [0.38, 0.27, 0.035],
            elev: [2134.0, 2313.0, 2597.0],
        },
        Row {
            height: [0.45, 0.75, 1.10],
            height_max: 1.22,
            blade: [0.064, 0.041],
            blade_width: [0.025, 0.057],
            whole_leaf: [0.10, 0.11],
            cane_mm: 7.0,
            canes: 20.0,
            leaves: 14.0,
            lai: 1.97,
            days: [130.0, 155.0, 272.0, 290.0],
            flower: [162, 191, 210],
            fruit: [210, 235, 253],
            refl: [0.063, 0.097, 0.031],
            autumn: [0.34, 0.15, 0.045],
            elev: [2390.0, 2944.0, 3149.0],
        },
    ];

    fn near(what: &str, got: f32, want: f32, tol: f32) {
        assert!((got / want - 1.0).abs() < tol, "{what}: {got}, table {want}");
    }
    fn quantiles(mut v: Vec<f32>) -> [f32; 3] {
        v.sort_by(f32::total_cmp);
        [0.1, 0.5, 0.9].map(|p| v[(p * v.len() as f32) as usize])
    }

    #[test]
    fn heights_and_crowns() {
        for sp in 0..2 {
            let t = &TABLE[sp];
            let c: Vec<_> = (0..N).map(|i| crown(sp, [i, 7, 9], 1)).collect();
            assert_eq!(c[5], crown(sp, [5, 7, 9], 1));
            let q = quantiles(c.iter().map(|x| x.0).collect());
            for (got, want) in q.iter().zip(t.height) {
                near("height", *got, want, 0.05);
            }
            near("mean height", c.iter().map(|x| x.0).sum::<f32>() / N as f32, t.height[1], 0.03);
            assert!(c.iter().all(|x| x.0 > 0.35 && x.0 <= t.height_max));
            near("crown area", c.iter().map(|x| x.1 * x.1 * PI).sum::<f32>() / N as f32, CROWN_AREA_M2[sp], 0.03);
        }
    }

    /// Canes, leaves and leaf area of the plants drawn, against the table.
    #[test]
    fn canes_and_leaves() {
        for sp in 0..2 {
            let (t, form) = (&TABLE[sp], &FORMS[sp]);
            let (mut canes, mut ground, mut mm, mut leaves, mut blades, mut len, mut wid, mut area) = (0, 0.0, 0.0, 0, 0, 0.0, 0.0, 0.0);
            for i in 0..1500 {
                let ad = [i, 3, 4];
                let (h, r) = crown(sp, ad, 2);
                let dm2 = (r * r * PI * 100.0) as u32;
                ground += dm2 as f32 / 100.0;
                for k in 0..cane_count(sp, ad, 2, dm2) {
                    let c = cane(sp, ad, 2, k);
                    assert_eq!(c, cane(sp, ad, 2, k));
                    canes += 1;
                    mm += if k == 0 { 2000.0 * c.base_radius_m } else { 0.0 };
                    // "at most 15 mm" (Wikipedia)
                    assert!(2000.0 * c.base_radius_m <= 15.0);
                    assert!(c.tip[2] <= h && c.tip[2] > 0.55 * h && c.tip[0].hypot(c.tip[1]) <= 1.001 * r);
                    leaves += c.leaves;
                    for j in 0..c.leaves {
                        let l = leaf(sp, &c, j);
                        assert_eq!(l.leaflets, [1, if c.first_year { 5 } else { 3 }][sp]);
                        assert!(l.blade_m[1] >= t.blade_width[0] && l.blade_m[1] <= t.blade_width[1], "blade {}", l.blade_m[1]);
                        if sp == THIMBLE {
                            assert!((0.06..=0.18).contains(&l.stalk_m) && l.tilt.to_degrees() <= 25.0);
                        }
                        blades += 1;
                        len += l.blade_m[0];
                        wid += l.blade_m[1];
                        area += (0..l.leaflets).map(|m| leaflet(&l, m)).map(|b| b.len * b.wid).sum::<f32>() * form.blade_fill;
                    }
                }
            }
            near("canes per m2", canes as f32 / ground, t.canes, 0.03);
            near("cane mm", mm / 1500.0, t.cane_mm, 0.05);
            near("leaves per cane", leaves as f32 / canes as f32, t.leaves, 0.03);
            near("blade length", len / blades as f32, t.blade[0], 0.03);
            near("blade width", wid / blades as f32, t.blade[1], 0.03);
            near("leaf area index", area / ground, t.lai, 0.04);
            // the constants the shared crown pass reads say the same
            let k = form.kind;
            near("lai", k.lai, t.lai, 0.01);
            near("whole leaf length", k.leaf_m[0], t.whole_leaf[0], 0.01);
            near("whole leaf width", k.leaf_m[1], t.whole_leaf[1], 0.01);
            near("stems", k.stems as f32, t.canes * PI * (0.5 * k.width * t.height[1]).powi(2), 0.05);
            near("stem_r", 2000.0 * k.stem_r * t.height[1], t.cane_mm, 0.03);
        }
    }

    /// The leaflets of a mean raspberry leaf span the whole leaf of the table.
    #[test]
    fn whole_raspberry_leaf() {
        let l = LeafAt { at: [0.0; 3], azimuth: 0.0, tilt: 0.0, stalk_m: 0.05, blade_m: TABLE[RASP].blade, leaflets: 5, hash: 0 };
        let (mut x, mut y) = ([9.0f32, -9.0f32], 0.0f32);
        for j in 0..5 {
            let b = leaflet(&l, j);
            for a in 0..64 {
                let (s, c) = (a as f32 * PI / 32.0).sin_cos();
                let (u, v) = (0.5 * b.len * c, 0.5 * b.wid * s);
                let (px, py) = (b.mid[0] + u * b.dir[0] - v * b.dir[1], b.mid[1] + u * b.dir[1] + v * b.dir[0]);
                x = [x[0].min(px), x[1].max(px)];
                y = y.max(py.abs());
            }
        }
        near("leaf length", x[1] - x[0], TABLE[RASP].whole_leaf[0], 0.12);
        near("leaf width", 2.0 * y, TABLE[RASP].whole_leaf[1], 0.12);
    }

    #[test]
    fn dates() {
        for sp in 0..2 {
            let (t, k) = (&TABLE[sp], FORMS[sp].kind);
            assert_eq!(k.days, t.days);
            for (days, want) in [(FORMS[sp].flower_days, t.flower), (FORMS[sp].fruit_days, t.fruit)] {
                let q = quantiles((0..N).map(|i| clone_day(days, pcg4d([i, 1, 2, 3])[0]) as f32).collect());
                for j in 0..3 {
                    assert!((q[j] - want[j] as f32).abs() <= 2.0, "{q:?} vs {want:?}");
                }
            }
            // half the leaves drawn have turned on the day of the table, none a month before
            let share = |day| (0..N).filter(|&i| pcg4d([i, 5, 6, 7])[1] & 255 < turned_q8(sp, day)).count() as f32 / N as f32;
            assert!((share(t.days[2] as u32) - 0.5).abs() < 0.03);
            assert_eq!((share(t.days[2] as u32 - 30), share(t.days[2] as u32 + 30)), (0.0, 1.0));
        }
        // petals: the records less 15 days for 1,700 m; raspberry fruit: the records of Utah
        assert_eq!(THIMBLEBERRY.accent_days.map(|d| d + 15.0), [151.0, 191.0]);
        assert_eq!(RED_RASPBERRY.accent_days, [210.0, 253.0]);
    }

    /// Ground hidden by the leaves of whole plants, and their mean colour, against the far constants.
    #[test]
    fn far_equals_near() {
        for sp in 0..2 {
            let (mut hit, mut all) = (0u32, 0u32);
            for i in 0..1000 {
                let ad = [i, 8, 1];
                let (_, r) = crown(sp, ad, 5);
                let shrink = (FORMS[sp].blade_fill * 4.0 / PI).sqrt();
                let mut blades = vec![];
                for k in 0..cane_count(sp, ad, 5, (r * r * PI * 100.0) as u32) {
                    let c = cane(sp, ad, 5, k);
                    for j in 0..c.leaves {
                        let l = leaf(sp, &c, j);
                        blades.extend((0..l.leaflets).map(|m| (leaflet(&l, m), l.tilt.cos())));
                    }
                }
                for p in 0..100 {
                    let h = pcg4d([i, p, 77, 5]);
                    let (s, c) = (f(h[0]) * 2.0 * PI).sin_cos();
                    let q = r * f(h[1]).sqrt();
                    all += 1;
                    hit += blades.iter().any(|(b, lean)| {
                        let (x, y) = (q * c - b.mid[0], q * s - b.mid[1]);
                        let u = (x * b.dir[0] + y * b.dir[1]) / (0.5 * b.len * shrink * lean);
                        let v = (y * b.dir[0] - x * b.dir[1]) / (0.5 * b.wid * shrink);
                        u * u + v * v < 1.0
                    }) as u32;
                }
            }
            near("crown cover", hit as f32 / all as f32, CROWN_COVER[sp], 0.03);
            let t = &TABLE[sp];
            assert_eq!((mean_reflectance(sp, 200), mean_reflectance(sp, 340)), (t.refl, t.autumn));
            for day in [255, 275, 290] {
                let m = mean_reflectance(sp, day);
                for (ch, &want) in m.iter().enumerate() {
                    let k = FORMS[sp].kind;
                    let near_sum: f32 = (0..20_000).map(|i| if pcg4d([i, 5, 6, 7])[1] & 255 < turned_q8(sp, day) { k.autumn[ch] } else { k.refl[ch] }).sum();
                    near("colour", near_sum / 20_000.0, want, 0.03);
                }
            }
        }
    }

    /// The FIA plots: thimbleberry covers 0.26% of the ground under Douglas fir, 0.06% under
    /// subalpine fir, nothing under aspen.
    #[test]
    fn patches_give_the_plots() {
        let cover = |site| {
            let n = 400_000;
            let s: f64 = (0..n).filter_map(|i| patch(THIMBLE, site, [i, 2, 3], 9)).map(|(c, r)| {
                assert!(c.iter().all(|&x| x >= r && x <= CELL_M - r + 1e-3));
                (r * r * PI * CROWN_COVER[THIMBLE]) as f64
            }).sum();
            100.0 * (s / n as f64) as f32 / (CELL_M * CELL_M)
        };
        near("one cell", CELL_M * CELL_M, PI * 7.3 * 7.3, 0.01);
        near("Douglas fir", cover(Site::DouglasFir), 0.26, 0.04);
        near("subalpine fir", cover(Site::SubalpineFir), 0.06, 0.08);
        assert_eq!(cover(Site::Aspen), 0.0);
        assert!((0..9999).all(|i| patch(RASP, Site::DouglasFir, [i, 2, 3], 9).is_none()));
        // upland share of all shrubs, under one slot of 64
        for sp in 0..2 {
            let (k, e) = (FORMS[sp].kind, TABLE[sp].elev);
            assert!(k.share[Comm::Other as usize] < 1.0 / 64.0 && k.north > 0.0);
            // full at the middle record, present at the outer ones, not 700 m beyond them
            assert!(k.elev_m[1] <= e[0] && k.elev_m[2] >= e[2] && k.elev_m[1] > e[0] - 500.0 && k.elev_m[3] < e[2] + 500.0);
        }
    }
}
