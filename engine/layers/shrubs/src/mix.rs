//! Which kind each crown is (ADR 0251). The CPU turns the kinds' shares into tables of 64 slots,
//! one per community, elevation band, aspect and lidar height class; a crown takes the slot its
//! integer hash names, so `shrubs.surface` and `shrubs.near` read the same kind from the same
//! table. A row's factors keep the mean height, cover and colour of every height class, so a kind
//! divides what the cell holds and never adds to it (rule 4).

use glam::DVec3;
use rayon::prelude::*;
use stw_ecology::{CommunityField, field::W_WATER};
use stw_planet_shape::{ecef_to_geodetic, finest_to_normal, geodetic_from_normal, geodetic_to_ecef, normal_from_geodetic};

use crate::{H_CLASS, ShrubCover, ShrubForm, ZONE_M, form_of, kinds::*, near::HeightFn};

pub const KINDS: usize = 20;
/// Number of curl-leaf mahogany in `table::KINDS`.
pub const MAHOGANY: usize = 2;
pub const SLOTS: usize = 64;
/// Elevation bands: first height, step (m), count.
pub const BAND0_M: f32 = 1300.0;
pub const BAND_M: f32 = 125.0;
pub const BANDS: usize = 12;
const ASPECTS: usize = 3;
const CLASSES: usize = 4;
/// Row 0 is plain oak everywhere: outside the cover grid, and without `STW_SHRUB_KINDS=1`.
pub const ROWS: usize = 1 + COMMS * BANDS * ASPECTS;
/// Bounds (m) of the lidar height classes.
const CLASS_M: [[f32; 2]; CLASSES] = [[0.5, 2.0], [2.0, 3.0], [3.0, 6.0], [6.0, 10.0]];
/// Floats per row and class: colour (rgb), radius and height normalisers.
pub const NORM: usize = 5;
/// `u32` words after the grid's rows; twin of `KT_*` in shaders/kinds.slang.
pub const AT_NORM: usize = ROWS * CLASSES * SLOTS / 4;
pub const AT_SIZE: usize = AT_NORM + ROWS * CLASSES * NORM;
pub const AT_TINT: usize = AT_SIZE + KINDS * CLASSES * 2;
pub const TABLE_WORDS: usize = AT_TINT + BANDS * KINDS * 3;

/// Whether crowns take their kind from the mix. Off by default until pictures of this build are judged;
/// `STW_SHRUB_KINDS=1` turns it on, otherwise oak everywhere, as before.
pub fn on() -> bool {
    std::env::var("STW_SHRUB_KINDS").as_deref() == Ok("1")
}

pub fn comm_of(name: &str) -> Comm {
    match form_of(name) {
        ShrubForm::Thicket if name.contains("Maple") => Comm::Maple,
        ShrubForm::Thicket => Comm::Oak,
        ShrubForm::Mahogany => Comm::Mahogany,
        ShrubForm::Sage => Comm::Sage,
        ShrubForm::None if name.contains("Riparian") => Comm::Riparian,
        ShrubForm::None => Comm::Other,
    }
}

pub fn row_of(comm: Comm, h_m: f32, north: f32) -> u32 {
    let band = ((h_m - BAND0_M) / BAND_M).clamp(0.0, BANDS as f32 - 1.0) as usize;
    let aspect = if north > 0.15 { 2 } else if north < -0.15 { 0 } else { 1 };
    (1 + (comm as usize * BANDS + band) * ASPECTS + aspect) as u32
}

/// The kind whose leaves have the mean colour of a row's canopy: mahogany in its own woodland, else oak.
pub fn base_kind(row: u32) -> usize {
    let first = 1 + Comm::Mahogany as u32 * (BANDS * ASPECTS) as u32;
    if (first..first + (BANDS * ASPECTS) as u32).contains(&row) { MAHOGANY } else { 0 }
}

fn trapezoid(e: [f32; 4], h: f32) -> f32 {
    let up = if e[1] > e[0] { ((h - e[0]) / (e[1] - e[0])).clamp(0.0, 1.0) } else { (h >= e[0]) as u32 as f32 };
    let down = if e[3] > e[2] { ((e[3] - h) / (e[3] - e[2])).clamp(0.0, 1.0) } else { (h <= e[3]) as u32 as f32 };
    up.min(down)
}

/// Share of a kind's plants in a height class: a log-logistic through its height percentiles.
fn class_fit(k: &ShrubKind, i: usize) -> f32 {
    let s = ((k.height_m[2] / k.height_m[0]).ln() / 4.394).max(0.05); // ln 9 on each side
    let cdf = |h: f32| 1.0 / (1.0 + (-(h / k.height_m[1]).ln() / s).exp());
    let hi = if i == CLASSES - 1 { 1.0 } else { cdf(CLASS_M[i][1]) };
    let lo = if i == 0 { 0.0 } else { cdf(CLASS_M[i][0]) };
    (hi - lo).max(0.0)
}

/// Height (m) of a kind's plants in a class, and their crown radius over it.
fn size_in_class(k: &ShrubKind, i: usize) -> (f32, f32) {
    let (lo, hi) = (CLASS_M[i][0].max(k.height_m[0]), CLASS_M[i][1].min(k.height_m[2]));
    let h = (0.5 * (lo + hi)).clamp(CLASS_M[i][0], CLASS_M[i][1]);
    (h, 0.5 * k.width * h)
}

/// The slots of one row and height class: a kind per slot, shares by largest remainder.
pub fn slots(kinds: &[ShrubKind], row: usize, class: usize) -> [u8; SLOTS] {
    let mut out = [0u8; SLOTS];
    if row == 0 {
        return out;
    }
    let r = row - 1;
    let (aspect, band, comm) = (r % ASPECTS, r / ASPECTS % BANDS, r / ASPECTS / BANDS);
    let h = BAND0_M + (band as f32 + 0.5) * BAND_M;
    let w: Vec<f32> = kinds
        .iter()
        .map(|k| {
            let side = (aspect as f32 - 1.0) * k.north;
            let face = if side > 0.0 { 1.0 } else if aspect == 1 { 1.0 - 0.5 * k.north.abs() } else { 1.0 - k.north.abs() };
            let fit = class_fit(k, class);
            // a class a kind reaches with fewer than one plant in fifty is not its class
            k.share[comm] * trapezoid(k.elev_m, h) * face.max(0.0) * if fit < 0.02 { 0.0 } else { fit }
        })
        .collect();
    let sum: f32 = w.iter().sum();
    if sum <= 0.0 {
        return out;
    }
    let exact: Vec<f32> = w.iter().map(|x| x / sum * SLOTS as f32).collect();
    let mut n: Vec<usize> = exact.iter().map(|x| *x as usize).collect();
    let mut order: Vec<usize> = (0..kinds.len()).collect();
    order.sort_by(|&a, &b| exact[b].fract().total_cmp(&exact[a].fract()).then(a.cmp(&b)));
    let left = SLOTS - n.iter().sum::<usize>();
    order.iter().take(left).for_each(|&k| n[k] += 1);
    let mut at = 0;
    for (k, c) in n.iter().enumerate() {
        out[at..at + c].fill(k as u8);
        at += c;
    }
    out
}

/// Share of the leaves out (0 to 1) and of those turned, on a day at a height.
pub fn leaves_on(k: &ShrubKind, day: f32, h_m: f32) -> (f32, f32) {
    let step = |a: f32, b: f32| {
        let t = ((day - a) / (b - a).max(1.0)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    // spring comes 3.8 days later per 100 m (Utah serviceberry records, docs/research/species), autumn 1 day earlier
    let (late, early) = ((h_m - 1700.0) * 0.038, (h_m - 1700.0) * 0.01);
    let [flush, full, turn, fall] = k.days;
    if flush < 0.0 {
        return (1.0, 0.0);
    }
    (step(flush + late, full + late) * (1.0 - step(fall - early - 10.0, fall - early + 10.0)), step(turn - early - 12.0, turn - early + 12.0))
}

/// Share of the crown in flower or fruit colour on a day.
pub fn accent_on(k: &ShrubKind, day: f32, h_m: f32) -> f32 {
    // spring flowers move up the slope with the leaves; summer plumes and fruit keep their days
    let d = day - (h_m - 1700.0) * if k.accent_days[0] < 190.0 { 0.038 } else { 0.0 };
    // a last day past 365 runs into the next year
    let shown = |d: f32| {
        let edge = |a: f32| ((d - a) / 6.0 + 0.5).clamp(0.0, 1.0);
        edge(k.accent_days[0]) * (1.0 - edge(k.accent_days[1]))
    };
    k.accent_share * shown(d).max(shown(d + 365.0))
}

/// What a canopy of this leaf returns, up to a common factor: single scattering, with the share of
/// the transmitted light `shrubs.surface` counts.
fn leaf_sum(refl: [f32; 3], trans: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|c| refl[c] + 0.35 * trans[c])
}
pub fn summer_tint(k: &ShrubKind) -> [f32; 3] {
    leaf_sum(k.refl, k.trans)
}

/// The colour of a kind's canopy on a day, in the units of `summer_tint`. Oak and maple keep their
/// summer here: the autumn pass (ADR 0130) turns them.
pub fn tint_on(kinds: &[ShrubKind], i: usize, day: f32, h_m: f32) -> [f32; 3] {
    let k = &kinds[i];
    let summer = summer_tint(k);
    if i < 2 {
        return summer;
    }
    let (on, turned) = leaves_on(k, day, h_m);
    let fall = leaf_sum(k.autumn, k.autumn.map(|x| 0.6 * x));
    let acc = accent_on(k, day, h_m);
    std::array::from_fn(|c| {
        let leaf = summer[c] + (fall[c] - summer[c]) * turned;
        let crown = k.bark[c] * 0.6 + (leaf - k.bark[c] * 0.6) * on;
        crown + (k.accent[c] - crown) * acc
    })
}

/// Per row and height class: factors that bring the mix back to the base kind's mean colour, unit
/// cover and unit mean height.
pub fn norms(kinds: &[ShrubKind], slots: &[u8; SLOTS], class: usize) -> [f32; NORM] {
    let (mut h, mut r2, mut rgb) = (0.0, 0.0, [0.0f32; 3]);
    for &s in slots {
        let k = &kinds[s as usize];
        let (hk, rk) = size_in_class(k, class);
        h += hk / H_CLASS[class];
        r2 += rk * rk;
        summer_tint(k).iter().zip(&mut rgb).for_each(|(t, a)| *a += t * rk * rk);
    }
    let n = SLOTS as f32;
    [r2 / rgb[0], r2 / rgb[1], r2 / rgb[2], (n / r2).sqrt(), n / h]
}

/// The kind and size factors of one crown; twin of `kind_pick` in shaders/kinds.slang.
#[derive(Clone, Copy, Debug)]
pub struct Pick {
    pub kind: usize,
    pub h: f32,
    pub r: f32,
    /// Multiplies a kind's leaf colour: brings the row's mean to 1.
    pub inv: [f32; 3],
}

/// All rows, ready for the shader (`words`) and for [`Mix::pick`].
pub struct Mix {
    pub kinds: Vec<ShrubKind>,
    pub words: Vec<u32>,
}

impl Mix {
    pub fn new(kinds: &[ShrubKind]) -> Mix {
        assert!(kinds.len() <= KINDS);
        let mut words = vec![0u32; TABLE_WORDS];
        for row in 0..ROWS {
            for class in 0..CLASSES {
                let (s, rc) = (slots(kinds, row, class), row * CLASSES + class);
                for (i, &k) in s.iter().enumerate() {
                    words[rc * SLOTS / 4 + i / 4] |= (k as u32) << (8 * (i % 4));
                }
                for (i, x) in norms(kinds, &s, class).iter().enumerate() {
                    words[AT_NORM + rc * NORM + i] = x.to_bits();
                }
            }
        }
        for (i, k) in kinds.iter().enumerate() {
            for class in 0..CLASSES {
                let (h, r) = size_in_class(k, class);
                words[AT_SIZE + (i * CLASSES + class) * 2] = (h / H_CLASS[class]).to_bits();
                words[AT_SIZE + (i * CLASSES + class) * 2 + 1] = r.to_bits();
            }
        }
        let mut m = Mix { kinds: kinds.to_vec(), words };
        let t = m.tints(172.0);
        m.words[AT_TINT..].copy_from_slice(&t);
        m
    }

    /// Canopy colours of the bands and kinds on a day (the words from `AT_TINT` on).
    pub fn tints(&self, day: f32) -> Vec<u32> {
        let mut out = vec![0u32; BANDS * KINDS * 3];
        for b in 0..BANDS {
            for i in 0..self.kinds.len() {
                let t = tint_on(&self.kinds, i, day, BAND0_M + (b as f32 + 0.5) * BAND_M);
                (0..3).for_each(|c| out[(b * KINDS + i) * 3 + c] = t[c].to_bits());
            }
        }
        out
    }

    pub fn pick(&self, row: u32, class: usize, hash: u32) -> Pick {
        let f = |i: usize| f32::from_bits(self.words[i]);
        let rc = row as usize * CLASSES + class;
        let slot = (hash & 63) as usize;
        let kind = (self.words[rc * SLOTS / 4 + slot / 4] >> (8 * (slot % 4)) & 255) as usize;
        let n = AT_NORM + rc * NORM;
        let s = AT_SIZE + (kind * CLASSES + class) * 2;
        Pick { kind, h: f(s) * f(n + 4), r: f(s + 1) * f(n + 3), inv: [f(n), f(n + 1), f(n + 2)] }
    }
}

/// The mix row of every cell of the cover grid, from the community that holds most of the cell and
/// the terrain at the cell centres. `height`: metres at (lat, lon) in degrees.
pub fn cell_rows(cover: &ShrubCover, field: &CommunityField, height: &HeightFn) -> Vec<u32> {
    if !on() {
        return vec![0; cover.texels.len()];
    }
    let comms = stw_ecology::table::communities();
    let mut table = vec![Comm::Other; comms.iter().map(|c| c.id as usize + 1).max().unwrap_or(0)];
    comms.iter().for_each(|c| table[c.id as usize] = comm_of(&c.name));
    let (ni, nj) = (cover.ni as i64 + 2, cover.nj as i64 + 2);
    let centre = |i: i64, j: i64| {
        let at = |c0: u32, k: i64| ((c0 as i64 + k - 1) as u64 * 2 + 1) << 13;
        let (lat, lon) = geodetic_from_normal(finest_to_normal(cover.face as u8, at(cover.ci0, i), at(cover.cj0, j)));
        geodetic_to_ecef(lat, lon, height(lat.to_degrees(), lon.to_degrees()))
    };
    let pos: Vec<DVec3> = (0..ni * nj).into_par_iter().map(|k| centre(k % ni, k / ni)).collect();
    (0..cover.texels.len() as i64)
        .into_par_iter()
        .map(|k| {
            let (i, j) = (k % cover.ni as i64 + 1, k / cover.ni as i64 + 1);
            let p = |i: i64, j: i64| pos[(j * ni + i) as usize];
            let (lat, lon, h) = ecef_to_geodetic(p(i, j));
            let up = normal_from_geodetic(lat, lon);
            let n = (p(i + 1, j) - p(i - 1, j)).cross(p(i, j + 1) - p(i, j - 1)).normalize();
            let n = if n.dot(up) < 0.0 { -n } else { n };
            let north = n.dot((DVec3::Z - up * up.z).normalize()) as f32;
            let (ci, cj) = (cover.ci0 + i as u32 - 1, cover.cj0 + j as u32 - 1);
            let wd = field.state_word(cover.face, (ci << 14) + (1 << 13), (cj << 14) + (1 << 13), 18);
            let id = if (wd >> 20) & 255 >= 128 { wd & 1023 } else { (wd >> 10) & 1023 };
            let comm = if id < W_WATER { table.get(id as usize).copied().unwrap_or(Comm::Other) } else { Comm::Other };
            // the foothill zone's canopy is oak brush in every community (ADR 0095)
            let comm = if comm == Comm::Other && (h as f32) < 0.5 * (ZONE_M[0] + ZONE_M[1]) { Comm::Oak } else { comm };
            row_of(comm, h as f32, north)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table;

    #[test]
    fn the_shader_reads_the_same_layout() {
        let src = include_str!("../shaders/kinds.slang");
        assert!(src.contains(&format!("KT_KINDS = {KINDS}u")) && src.contains(&format!("KT_BANDS = {BANDS}u")) && src.contains(&format!("KT_ROWS = {ROWS}u")));
        assert_eq!((AT_NORM, AT_SIZE, AT_TINT), (ROWS * 64, ROWS * 64 + ROWS * 20, ROWS * 84 + KINDS * 8));
    }

    /// Rule 4: whatever the mix, a height class keeps its cover, mean height and mean colour.
    #[test]
    fn a_mix_keeps_the_cell() {
        let m = Mix::new(table::KINDS);
        for row in 0..ROWS as u32 {
            let base = summer_tint(&m.kinds[base_kind(row)]);
            for class in 0..CLASSES {
                let (mut h, mut r2, mut rgb) = (0.0f32, 0.0f32, [0.0f32; 3]);
                for s in 0..64u32 {
                    let p = m.pick(row, class, s | 0xabcd_ef00 & !63);
                    h += p.h / 64.0;
                    r2 += p.r * p.r / 64.0;
                    let t = summer_tint(&m.kinds[p.kind]);
                    (0..3).for_each(|c| rgb[c] += p.r * p.r * t[c] * p.inv[c] * base[c] / 64.0);
                }
                assert!((h - 1.0).abs() < 1e-3 && (r2 - 1.0).abs() < 1e-3, "row {row} class {class}: height {h} cover {r2}");
                (0..3).for_each(|c| assert!((rgb[c] / base[c] - 1.0).abs() < 1e-3, "row {row} class {class}: {rgb:?} for {base:?}"));
            }
        }
    }

    #[test]
    fn plain_rows_are_oak_as_before() {
        let m = Mix::new(table::KINDS);
        for class in 0..CLASSES {
            let p = m.pick(0, class, 1234567);
            assert_eq!(p.kind, 0);
            assert!((p.h - 1.0).abs() < 1e-5 && (p.r - 1.0).abs() < 1e-5);
        }
    }

    /// What stands where, printed for the log (`--nocapture`), and the rules a reader would check.
    #[test]
    fn the_right_plants_stand_in_the_right_place() {
        let of = |comm, h: f32, north: f32, class| {
            let mut n = vec![0u32; table::KINDS.len()];
            slots(table::KINDS, row_of(comm, h, north) as usize, class).iter().for_each(|&k| n[k as usize] += 1);
            n
        };
        for (name, comm, h, north) in [("oak 1700 S", Comm::Oak, 1700.0, -0.4), ("oak 2000 N", Comm::Oak, 2000.0, 0.4), ("maple 1900 N", Comm::Maple, 1900.0, 0.4), ("mahogany 2100 S", Comm::Mahogany, 2100.0, -0.4), ("sage 1800", Comm::Sage, 1800.0, 0.0), ("riparian 1500", Comm::Riparian, 1500.0, 0.0), ("other 2500 N", Comm::Other, 2500.0, 0.4)] {
            for class in 0..CLASSES {
                let n = of(comm, h, north, class);
                let mut v: Vec<_> = n.iter().zip(table::KINDS).filter(|x| *x.0 > 0).map(|x| (*x.0, x.1.name)).collect();
                v.sort_by(|a, b| b.0.cmp(&a.0));
                println!("{name:16} class {class}: {}", v.iter().map(|(n, k)| format!("{k} {n}")).collect::<Vec<_>>().join(", "));
            }
        }
        assert_eq!(table::KINDS[MAHOGANY].name, "curl-leaf mountain mahogany");
        assert!(of(Comm::Oak, 1700.0, -0.4, 2)[0] > 40, "tall oak brush is mostly oak");
        assert!(of(Comm::Maple, 1900.0, 0.4, 3)[1] > 40, "tall ravine woodland is mostly maple");
        assert!(of(Comm::Mahogany, 2100.0, -0.4, 2)[MAHOGANY] > 40);
        let ninebark = table::KINDS.iter().position(|k| k.name == "mallow ninebark").unwrap();
        assert!(of(Comm::Other, 2200.0, 0.4, 0)[ninebark] > 4 * of(Comm::Other, 2200.0, -0.4, 0)[ninebark]);
    }

    /// A slot table is a function of its row alone, and every row holds 64 plants.
    #[test]
    fn picks_repeat() {
        let (a, b) = (Mix::new(table::KINDS), Mix::new(table::KINDS));
        assert!(a.words == b.words && a.words.len() == TABLE_WORDS);
        assert!(a.kinds.iter().all(|k| k.height_m[0] < k.height_m[1] && k.height_m[1] < k.height_m[2] && k.elev_m.is_sorted()));
    }
}
