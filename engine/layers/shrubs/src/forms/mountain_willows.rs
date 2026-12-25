//! Booth, Drummond and Geyer willow (*Salix boothii*, *S. drummondiana*, *S. geyeriana*): the tall
//! thickets on Wasatch creeks, wet meadows and lake shores above coyote willow. Numbers, sources
//! and which of them are only estimates: `docs/research/species/mountain-willows.md`.
//!
//! - [`BOOTH`], [`DRUMMOND`], [`GEYER`]: entries for the kinds of the shrub layer.
//! - [`stems`], [`shrub`]: a vase of many stems from one root crown, with leaves along ascending
//!   shoots. The leaves stand up, so from the side one sees their lower faces: silvery in Drummond.
//! - [`pick`]: which willow stands at a lattice address, by site and elevation.
//! - [`Site::cover`], [`plants_per_m2`]: how closed the thicket is.
//!
//! Pure functions of (integer address, seed). What exists, how many and which kind use integers only.
#![allow(dead_code)]

use crate::kinds::*;

pub const BOOTH: ShrubKind = ShrubKind {
    name: "Booth willow",
    height_m: [1.2, 2.5, 3.7],
    width: 1.3,
    foot: 0.10,
    lobes: 11,
    lobe_r: 0.36,
    lobe_flat: 0.85,
    stems: 11,
    stem_r: 0.004,
    spread: 0.25,
    crook: 0.12,
    bark: [0.200, 0.150, 0.080],
    leaf: Leaf::Oval,
    leaf_m: [0.055, 0.017],
    leaf_up: 0.5,
    lai: 3.0,
    refl: [0.095, 0.118, 0.050],
    trans: [0.062, 0.087, 0.0],
    days: [114.0, 141.0, 274.0, 294.0],
    autumn: [0.340, 0.240, 0.060],
    accent: [0.0; 3],
    accent_share: 0.0,
    accent_days: [0.0, 0.0],
    clonal: false,
    share: [0.0, 0.0, 0.0, 0.0, 0.35, 0.0],
    elev_m: [1620.0, 2040.0, 2800.0, 3050.0],
    north: 0.0,
};

/// `refl` is the mean of the crown seen from the side, both leaf faces ([`FACES`]).
pub const DRUMMOND: ShrubKind = ShrubKind {
    name: "Drummond willow",
    width: 1.4,
    foot: 0.05,
    lobe_flat: 0.75,
    bark: [0.185, 0.120, 0.085],
    leaf_m: [0.060, 0.016],
    refl: [0.137, 0.153, 0.097],
    share: [0.0, 0.0, 0.0, 0.0, 0.35, 0.0],
    elev_m: [1620.0, 2200.0, 2900.0, 3050.0],
    ..BOOTH
};

pub const GEYER: ShrubKind = ShrubKind {
    name: "Geyer willow",
    height_m: [1.8, 3.0, 4.6],
    width: 1.2,
    foot: 0.15,
    lobe_flat: 1.0,
    crook: 0.05,
    bark: [0.120, 0.100, 0.090],
    leaf: Leaf::Narrow,
    leaf_m: [0.052, 0.010],
    refl: [0.104, 0.129, 0.071],
    share: [0.0, 0.0, 0.0, 0.0, 0.06, 0.0],
    elev_m: [1800.0, 1890.0, 2130.0, 2750.0],
    ..BOOTH
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Willow {
    Booth = 0,
    Drummond = 1,
    Geyer = 2,
}
use Willow::*;

/// Reflectance of the upper and the lower leaf face, linear Rec.709.
pub const FACES: [[[f32; 3]; 2]; 3] = [
    // Nearly the same colour on both sides, no wax.
    [[0.095, 0.118, 0.050], [0.105, 0.128, 0.065]],
    // Dark green and bald above, dense white silk below.
    [[0.084, 0.107, 0.044], [0.200, 0.220, 0.170]],
    // Silky on both sides.
    [[0.104, 0.129, 0.071], [0.130, 0.152, 0.100]],
];

/// How a species grows, beyond its `ShrubKind`.
struct Form {
    /// Stems from the ground.
    stems: [u32; 2],
    /// Lean of the outermost stems from the vertical (deg).
    lean: f32,
    /// Leaves on one shoot, and shoot length (m), shortest and longest.
    leaves: u32,
    shoot_m: [f32; 2],
}
const FORM: [Form; 3] = [
    Form { stems: [25, 55], lean: 44.0, leaves: 14, shoot_m: [0.12, 0.35] },
    // "Commonly producing elongate sprouts and twigs, to 1 m or longer": one shoot in 12.
    Form { stems: [25, 55], lean: 50.0, leaves: 14, shoot_m: [0.15, 0.45] },
    Form { stems: [40, 80], lean: 36.0, leaves: 16, shoot_m: [0.10, 0.30] },
];

pub const fn kind(w: Willow) -> &'static ShrubKind {
    match w {
        Booth => &BOOTH,
        Drummond => &DRUMMOND,
        Geyer => &GEYER,
    }
}

/// Share of the crown disc hidden from straight above, mean reflectance of what hides it from
/// above, and the same from the side (unlit). For the far field; the tests hold the form to them.
pub const COVER: [f32; 3] = [0.537, 0.581, 0.519];
pub const MEAN_TOP: [[f32; 3]; 3] = [[0.096, 0.118, 0.050], [0.085, 0.107, 0.044], [0.104, 0.129, 0.071]];
pub const MEAN_SIDE: [[f32; 3]; 3] = [[0.107, 0.124, 0.058], [0.137, 0.153, 0.097], [0.116, 0.135, 0.084]];

type V = [f32; 3];
const UP: V = [0.0, 0.0, 1.0];
/// Golden angle.
const GOLD: f32 = 2.399_963_2;
const TAU: f32 = std::f32::consts::TAU;

fn add(a: V, b: V, k: f32) -> V {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V) -> V {
    let l = dot(a, a).sqrt().max(1e-9);
    [a[0] / l, a[1] / l, a[2] / l]
}
/// Direction `ang` radians off `d`, at azimuth `az` around it.
fn off(d: V, az: f32, ang: f32) -> V {
    let u = norm(cross(if d[2].abs() < 0.9 { UP } else { [1.0, 0.0, 0.0] }, d));
    let v = cross(d, u);
    let k = ang.sin();
    let side = add([u[0] * az.cos() * k, u[1] * az.cos() * k, u[2] * az.cos() * k], v, az.sin() * k);
    norm(add(side, d, ang.cos()))
}

/// Integer hash of a seed and an address inside the plant.
fn hash(seed: [u32; 4], a: u32, b: u32, c: u32) -> u32 {
    let mut x = 0x9e37_79b9u32;
    for w in [seed[0], seed[1], seed[2], seed[3], a, b, c] {
        x = (x ^ w).wrapping_mul(0xcc9e_2d51);
        x ^= x >> 15;
        x = x.wrapping_mul(0x1b87_3593);
        x ^= x >> 13;
    }
    x
}
/// The hash as a number in [0, 1).
fn rnd(seed: [u32; 4], a: u32, b: u32, c: u32) -> f32 {
    (hash(seed, a, b, c) >> 8) as f32 / (1u32 << 24) as f32
}

/// A stem from the ground to its tip, points evenly spaced.
#[derive(Clone, Debug, PartialEq)]
pub struct Stem {
    pub pts: Vec<V>,
    pub radii: Vec<f32>,
}

/// A leaf: base, direction, normal of the UPPER face, length (m).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blade {
    pub pos: V,
    pub dir: V,
    pub nrm: V,
    pub len: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shrub {
    pub radius_m: f32,
    pub stems: Vec<Stem>,
    pub blades: Vec<Blade>,
}

/// Crown radius (m) of a plant `h_mm` tall; the ratio varies by 15% either way.
pub fn radius_m(w: Willow, seed: [u32; 4], h_mm: u32) -> f32 {
    0.0005 * h_mm as f32 * kind(w).width * (0.85 + 0.3 * rnd(seed, 2, 0, 0))
}

/// Stems of a willow `h_mm` tall: from a root crown they fan out, the outer ones leaning and shorter,
/// and turn up toward their tips.
pub fn stems(w: Willow, seed: [u32; 4], h_mm: u32) -> Vec<Stem> {
    let (k, f) = (kind(w), &FORM[w as usize]);
    let (h, r) = (0.001 * h_mm as f32, radius_m(w, seed, h_mm));
    let n = f.stems[0] + hash(seed, 1, 0, 0) % (f.stems[1] - f.stems[0] + 1);
    let az0 = TAU * rnd(seed, 3, 0, 0);
    (0..n)
        .map(|i| {
            // Sunflower spiral over the crown disc; stem 0 is the tallest, in the middle.
            let q = if i == 0 { 0.0 } else { ((i as f32 + 0.5) / n as f32).sqrt() };
            let az = az0 + i as f32 * GOLD + 0.8 * (rnd(seed, 4, i, 0) - 0.5);
            let out = [az.cos(), az.sin(), 0.0];
            let base = k.spread * q * r;
            let reach = 0.92 * q * r;
            // The shoots add the last tenth. A rounded top that stays at half height at the rim.
            let dome = (1.0 - 0.75 * q * q).sqrt();
            let top = 0.90 * h * dome * if i == 0 { 1.0 } else { 0.82 + 0.18 * rnd(seed, 6, i, 0) };
            // Leans outward no farther than the species does, then rises.
            let lean = ((reach - base) / top).min((f.lean * q).to_radians().tan());
            let len = top * (1.0 + lean * lean).sqrt();
            let rb = k.stem_r * len * (0.7 + 0.6 * rnd(seed, 9, i, 0));
            let bend = k.crook * 0.12 * len;
            let turn = TAU * rnd(seed, 7, i, 0);
            let mut s = Stem { pts: Vec::with_capacity(9), radii: Vec::with_capacity(9) };
            for j in 0..=8 {
                let t = j as f32 / 8.0;
                let x = base + top * lean * (1.35 * t - 0.35 * t * t);
                let c = bend * (std::f32::consts::PI * t).sin();
                s.pts.push([out[0] * x + turn.cos() * c, out[1] * x + turn.sin() * c, top * t]);
                s.radii.push(rb * (1.0 - 0.85 * t));
            }
            s
        })
        .collect()
}

/// Number of leafy shoots of a plant, from integers: leaf area index x crown disc / leaf area.
fn shoots(w: Willow, h_mm: u32) -> u32 {
    let k = kind(w);
    // Everything in mm; leaf area half of length x width, as the tree layer counts its blades.
    let (len, wid) = ((k.leaf_m[0] * 1000.0) as u64, (k.leaf_m[1] * 1000.0) as u64);
    let d = h_mm as u64 * (k.width * 100.0) as u64 / 100;
    let leaves = (k.lai * 10.0) as u64 * d * d * 785 / 10_000 / (len * wid / 2);
    (leaves / FORM[w as usize].leaves as u64) as u32
}

/// A whole plant, `h_mm` tall.
pub fn shrub(w: Willow, seed: [u32; 4], h_mm: u32) -> Shrub {
    let (k, f) = (kind(w), &FORM[w as usize]);
    let (h, r) = (0.001 * h_mm as f32, radius_m(w, seed, h_mm));
    let st = stems(w, seed, h_mm);
    let n = st.len() as u32;
    let mut blades = Vec::new();
    for id in 0..shoots(w, h_mm) {
        let s = &st[(id % n) as usize];
        // Along the stem above the bare foot, denser toward the light.
        let t = k.foot + (0.98 - k.foot) * rnd(seed, 10, id, 0).powf(0.7);
        let j = ((t * 8.0) as usize).min(7);
        let d = add(s.pts[j + 1], s.pts[j], -1.0);
        let p = add(s.pts[j], d, t * 8.0 - j as f32);
        // A branch carries the shoot away from the stem, less near the top, and it turns up.
        let az = id as f32 * GOLD + 0.9 * rnd(seed, 11, id, 0);
        let bdir = norm(add(off(norm(d), az, 0.5 + 0.4 * rnd(seed, 12, id, 0)), UP, 0.35));
        let away = r * (0.06 + 0.26 * (1.0 - t)) * rnd(seed, 13, id, 0);
        let long = w == Drummond && hash(seed, 14, id, 0) % 12 == 0;
        let len = if long { 0.6 + 0.5 * rnd(seed, 15, id, 0) } else { f.shoot_m[0] + (f.shoot_m[1] - f.shoot_m[0]) * rnd(seed, 15, id, 0) } * h / k.height_m[1];
        let sdir = norm(add(bdir, UP, 0.5));
        let mut foot = add(p, bdir, away);
        // No shoot stands out of the crown by more than a tenth.
        let over = foot[2] + len * sdir[2] - 1.02 * h;
        if over > 0.0 {
            foot[2] -= over;
        }
        let turn = TAU * rnd(seed, 16, id, 0);
        for g in 0..f.leaves {
            let x = (g as f32 + rnd(seed, 17, id, g)) / f.leaves as f32;
            // Alternate leaves 30 to 65 degrees off the shoot; the upper face looks at the shoot.
            let dir = off(sdir, turn + g as f32 * GOLD, (30.0 + 35.0 * rnd(seed, 18, id, g)).to_radians());
            let face = norm(add(sdir, dir, -dot(sdir, dir)));
            let twist = 1.6 * (rnd(seed, 19, id, g) - 0.5);
            let nrm = norm(add(face, cross(dir, face), twist));
            blades.push(Blade { pos: add(foot, sdir, len * x), dir, nrm, len: k.leaf_m[0] * (0.7 + 0.6 * rnd(seed, 20, id, g)) });
        }
    }
    Shrub { radius_m: r, stems: st, blades }
}

/// Where a mountain willow stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    /// Cobble banks of swift, steep creeks, and shores of rock basins.
    Creek = 0,
    /// Moist terraces with tall forbs under the willows.
    Terrace = 1,
    /// Water at the surface, sedge under the willows.
    Sedge = 2,
    /// Broad drier bottoms of fine soil, grass between the clumps.
    Meadow = 3,
}

impl Site {
    /// Canopy cover of the willows.
    pub const fn cover(self) -> f32 {
        [0.70, 0.85, 0.65, 0.45][self as usize]
    }
    /// Plant height over the height of the kind: stunted where the roots stand in water.
    pub const fn height(self) -> f32 {
        [1.0, 1.05, 0.55, 0.9][self as usize]
    }
}

/// Per mille of the plants: Booth, Drummond, (rest) Geyer.
const MIX: [[u32; 2]; 4] = [[250, 730], [560, 420], [600, 340], [450, 250]];
/// Geyer willow stands: full below, none above (m).
const GEYER_M: [u32; 2] = [2130, 2750];
/// Below this (m) half of the Drummond willows give way to Booth willow.
const DRUMMOND_M: u32 = 2200;

/// The willow at a lattice address, `None` below or above the belt.
pub fn pick(cell: [i32; 3], seed: u32, site: Site, elev_m: u32) -> Option<Willow> {
    let s = [cell[0] as u32, cell[1] as u32, cell[2] as u32, seed];
    let [lo, full, high, end] = BOOTH.elev_m.map(|e| e as u32);
    let here = if elev_m < full { elev_m.saturating_sub(lo) * 1000 / (full - lo) } else { end.saturating_sub(elev_m) * 1000 / (end - high) };
    if hash(s, 40, 0, 0) % 1000 >= here {
        return None;
    }
    let [b, d] = MIX[site as usize];
    let x = hash(s, 41, 0, 0) % 1000;
    let fade = (GEYER_M[1].saturating_sub(elev_m) * 1000 / (GEYER_M[1] - GEYER_M[0])).min(1000);
    Some(if x < b {
        Booth
    } else if x < b + d {
        if elev_m < DRUMMOND_M && hash(s, 44, 0, 0) % 2 == 0 { Booth } else { Drummond }
    } else if hash(s, 42, 0, 0) % 1000 < fade {
        Geyer
    } else if site == Site::Creek {
        Drummond
    } else {
        Booth
    })
}

/// Height (mm) of the plant at an address: 80% of plants between the 10th and 90th percentile.
pub fn height_mm(w: Willow, seed: [u32; 4], site: Site) -> u32 {
    let [a, m, b] = kind(w).height_m;
    let u = rnd(seed, 43, 0, 0);
    // Straight lines through the percentiles and the mean, tails to 0.8 a and 1.12 b.
    let q = [(0.0, 0.8 * a), (0.1, a), (0.5, m), (0.9, b), (1.0, 1.12 * b)];
    let i = (1..4).find(|&i| u < q[i].0).unwrap_or(4);
    let h = q[i - 1].1 + (q[i].1 - q[i - 1].1) * (u - q[i - 1].0) / (q[i].0 - q[i - 1].0);
    (1000.0 * h * site.height()) as u32
}

/// Plants per m^2 that, placed at random, give the cover of the site with crowns of mean area `a`.
pub fn plants_per_m2(site: Site, crown_m2: f32) -> f32 {
    -(1.0 - site.cover()).ln() / crown_m2
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Willow; 3] = [Booth, Drummond, Geyer];
    fn seed(i: u32) -> [u32; 4] {
        [i, 77, i ^ 0x5a5a, 7]
    }
    fn tip(s: &Stem) -> V {
        *s.pts.last().unwrap()
    }

    #[test]
    fn entries_lie_in_the_table() {
        for (k, h, len, wid, up) in [
            (&BOOTH, [0.2, 6.0], [0.015, 0.085], [0.006, 0.025], [1620.0, 3050.0]),
            (&DRUMMOND, [1.0, 6.0], [0.03, 0.09], [0.003, 0.030], [1620.0, 3050.0]),
            (&GEYER, [1.4, 7.0], [0.03, 0.08], [0.004, 0.015], [1800.0, 3010.0]),
        ] {
            let mid = |r: [f32; 2], v: f32| v > r[0] + 0.25 * (r[1] - r[0]) && v < r[1] - 0.25 * (r[1] - r[0]);
            assert!(k.height_m[0] >= h[0] && k.height_m[2] <= h[1], "{}", k.name);
            assert!(mid(len, k.leaf_m[0]) && mid(wid, k.leaf_m[1]), "{} leaf", k.name);
            assert!(k.elev_m[0] >= up[0] && k.elev_m[3] <= up[1]);
            // Utah key: less than 8 times as long as wide, or it would be coyote willow.
            assert!((2.0..8.0).contains(&(k.leaf_m[0] / k.leaf_m[1])));
            assert!(k.days.windows(2).all(|d| d[0] < d[1]));
        }
        // Stands of the terrace type average over 2.5 m; sedge stands about 1 m to 2 m.
        let mean = |w: Willow, s: Site| (0..20_000).map(|i| height_mm(w, seed(i), s) as f32).sum::<f32>() / 2e7;
        for w in [Booth, Drummond] {
            assert!((2.5..2.9).contains(&mean(w, Site::Terrace)), "{}", mean(w, Site::Terrace));
            assert!((1.0..1.6).contains(&mean(w, Site::Sedge)), "{}", mean(w, Site::Sedge));
        }
        let tall = (0..20_000).filter(|&i| height_mm(Booth, seed(i), Site::Creek) > 4_200).count();
        assert_eq!(tall, 0, "Booth willow to 4 m in Utah");
    }

    #[test]
    fn stems_fan_out_from_one_root_crown() {
        for w in ALL {
            let (k, f) = (kind(w), &FORM[w as usize]);
            let (mut wide, mut n, mut thick) = (0.0, 0, 0.0f32);
            for i in 0..1500 {
                let h_mm = 1200 + i * 2;
                let h = 0.001 * h_mm as f32;
                let r = radius_m(w, seed(i), h_mm);
                let s = stems(w, seed(i), h_mm);
                assert!((f.stems[0]..=f.stems[1]).contains(&(s.len() as u32)));
                n += s.len();
                wide += 2.0 * r / h / 1500.0;
                assert!((tip(&s[0])[2] - 0.9 * h).abs() < 1e-3);
                for a in &s {
                    let (b, t) = (a.pts[0], tip(a));
                    assert!(b[0].hypot(b[1]) < 0.26 * r, "tight base");
                    assert!(t[2] <= 0.9 * h + 1e-3 && t[2] > 0.33 * h, "{}", t[2] / h);
                    assert!(t[0].hypot(t[1]) < 1.02 * r);
                    let lean = ((t[0] - b[0]).hypot(t[1] - b[1]) / t[2]).atan().to_degrees();
                    assert!(lean < f.lean + 1.0, "{lean}");
                    thick = thick.max(2.0 * a.radii[0] / h.max(1.0));
                }
            }
            assert!((wide / k.width - 1.0).abs() < 0.02, "{wide}");
            let mean = n as f32 / 1500.0;
            assert!((mean / (0.5 * (f.stems[0] + f.stems[1]) as f32) - 1.0).abs() < 0.03, "{mean}");
            // Under 2 inches thick on a plant of 3 m.
            assert!(thick * 3.0 < 0.0508, "{thick}");
        }
    }

    #[test]
    fn leaves_have_the_measured_size_and_area() {
        for w in ALL {
            let k = kind(w);
            for i in 0..30 {
                let h_mm = (1000.0 * k.height_m[1]) as u32;
                let s = shrub(w, seed(i), h_mm);
                let area: f32 = s.blades.iter().map(|b| 0.5 * b.len * b.len * k.leaf_m[1] / k.leaf_m[0]).sum();
                let disc = std::f32::consts::PI * (0.5 * k.width * k.height_m[1]).powi(2);
                assert!((area / disc / k.lai - 1.0).abs() < 0.06, "{}: {}", k.name, area / disc);
                let mean = s.blades.iter().map(|b| b.len).sum::<f32>() / s.blades.len() as f32;
                assert!((mean / k.leaf_m[0] - 1.0).abs() < 0.02);
                let out = s.blades.iter().filter(|b| b.pos[0].hypot(b.pos[1]) > 1.15 * s.radius_m).count();
                assert!(out * 20 < s.blades.len(), "{} of {} outside", out, s.blades.len());
                assert!(s.blades.iter().all(|b| b.pos[2] < 1.03 * 0.001 * h_mm as f32 && b.pos[2] > 0.0 && dot(b.dir, b.nrm).abs() < 1e-3));
            }
        }
    }

    /// What hides the crown seen along one axis: covered share of the outline disc or box, and the
    /// mean colour. `up`: from above, otherwise level, from the south.
    fn look(w: Willow, s: &Shrub, up: bool) -> (f32, V, f32) {
        const CELL: f32 = 0.012;
        let k = kind(w);
        // Turn the view axis onto z.
        let v = |p: V| if up { p } else { [p[0], p[2], -p[1]] };
        let n = (2.6 * s.radius_m.max(1.8) / CELL) as i32;
        let (cx, cy) = (0.5 * n as f32, if up { 0.5 * n as f32 } else { 4.0 });
        let mut z = vec![(f32::MIN, 0u8); (n * n) as usize];
        let mut strip = |a: V, d: V, nr: V, len: f32, half: f32, leaf: bool| {
            if nr[2].abs() < 0.02 {
                return;
            }
            let tag = if !leaf { 3 } else if nr[2] > 0.0 { 1 } else { 2 };
            let side = cross(nr, d);
            let e = add(a, d, len);
            let c = |v: f32, o: f32| (v / CELL + o).floor() as i32;
            for i in c(a[0].min(e[0]) - half, cx).max(0)..=c(a[0].max(e[0]) + half, cx).min(n - 1) {
                for j in c(a[1].min(e[1]) - half, cy).max(0)..=c(a[1].max(e[1]) + half, cy).min(n - 1) {
                    let (x, y) = ((i as f32 + 0.5 - cx) * CELL - a[0], (j as f32 + 0.5 - cy) * CELL - a[1]);
                    let p = [x, y, -(nr[0] * x + nr[1] * y) / nr[2]];
                    let u = dot(p, d) / len;
                    let edge = if leaf { half * (u / 0.45).min((1.0 - u) / 0.55) } else { half };
                    if (0.0..1.0).contains(&u) && dot(p, side).abs() < edge {
                        let q = &mut z[(i * n + j) as usize];
                        if a[2] + p[2] > q.0 {
                            *q = (a[2] + p[2], tag);
                        }
                    }
                }
            }
        };
        for b in &s.blades {
            strip(v(b.pos), v(b.dir), v(b.nrm), b.len, 0.5 * b.len * k.leaf_m[1] / k.leaf_m[0], true);
        }
        for t in &s.stems {
            for j in 0..8 {
                let d = add(v(t.pts[j + 1]), v(t.pts[j]), -1.0);
                let l = dot(d, d).sqrt();
                let d = norm(d);
                strip(v(t.pts[j]), d, norm(add([0.0, 0.0, 1.0], d, -d[2])), l, t.radii[j], false);
            }
        }
        let mut c = [0u32; 4];
        for i in 0..n {
            for j in 0..n {
                let (x, y) = ((i as f32 + 0.5 - cx) * CELL, (j as f32 + 0.5 - cy) * CELL);
                if !up || x.hypot(y) < s.radius_m {
                    c[z[(i * n + j) as usize].1 as usize] += 1;
                }
            }
        }
        let hit = (c[1] + c[2] + c[3]) as f32;
        let f = FACES[w as usize];
        let col = [0, 1, 2].map(|q| (c[1] as f32 * f[0][q] + c[2] as f32 * f[1][q] + c[3] as f32 * k.bark[q]) / hit);
        (hit / (hit + c[0] as f32), col, c[2] as f32 / (c[1] + c[2]) as f32)
    }

    #[test]
    fn far_means_equal_the_near_form() {
        let mut bad = false;
        for w in ALL {
            let k = kind(w);
            let (mut cover, mut top, mut side, mut under) = (0.0, [0.0; 3], [0.0; 3], [0.0; 2]);
            let n = 24;
            for i in 0..n {
                let s = shrub(w, seed(i), (1000.0 * k.height_m[1]) as u32);
                let (a, b) = (look(w, &s, true), look(w, &s, false));
                cover += a.0 / n as f32;
                top = add(top, a.1, 1.0 / n as f32);
                side = add(side, b.1, 1.0 / n as f32);
                under = [under[0] + a.2 / n as f32, under[1] + b.2 / n as f32];
            }
            println!("{}: cover {cover:.3}, top {top:.3?}, side {side:.3?}, lower faces {under:.2?}", k.name);
            // Upright leaves turn their lower faces to a walker, not to a bird.
            bad |= under[1] < under[0] + 0.15;
            bad |= (cover / COVER[w as usize] - 1.0).abs() > 0.03;
            for q in 0..3 {
                bad |= (top[q] / MEAN_TOP[w as usize][q] - 1.0).abs() > 0.03;
                bad |= (side[q] / MEAN_SIDE[w as usize][q] - 1.0).abs() > 0.03;
            }
            if w == Drummond {
                bad |= (0..3).any(|q| (k.refl[q] / side[q] - 1.0).abs() > 0.03);
            }
        }
        assert!(!bad, "the far means moved away from the form");
    }

    #[test]
    fn the_right_willow_stands_at_the_right_place() {
        let share = |site, elev| {
            let mut n = [0.0f32; 4];
            for i in 0..40_000 {
                n[pick([i, i / 200, 3], 9, site, elev).map_or(3, |w| w as usize)] += 1.0 / 40_000.0;
            }
            n
        };
        let (creek, meadow, high) = (share(Site::Creek, 2500), share(Site::Meadow, 2000), share(Site::Meadow, 2760));
        assert!(creek[1] > 0.70 && creek[2] < 0.01, "Drummond on swift rocky creeks {creek:?}");
        assert!(meadow[2] > 0.25, "Geyer in low meadows {meadow:?}");
        assert!(high[2] == 0.0, "no Geyer above {high:?}");
        let low = share(Site::Terrace, 2100);
        assert!(low[1] < 0.6 * share(Site::Terrace, 2500)[1], "Drummond is the upper of the two {low:?}");
        for site in [Site::Creek, Site::Terrace, Site::Sedge, Site::Meadow] {
            assert_eq!(share(site, 1500)[3], share(site, 3100)[3]);
            assert!(share(site, 1500)[3] > 0.999 && share(site, 2400)[3] == 0.0);
        }
    }

    /// Crowns thrown at random at the given density close the canopy as measured.
    #[test]
    fn thickets_are_as_closed_as_measured() {
        // Terraces 85%, creek banks 0.62 to 0.85 by lidar; the other two are estimates.
        assert!((Site::Terrace.cover() - 0.85).abs() < 0.03 && (0.62..0.85).contains(&Site::Creek.cover()));
        for site in [Site::Creek, Site::Terrace, Site::Sedge, Site::Meadow] {
            let size = |s: [u32; 4]| radius_m(Booth, s, height_mm(Booth, s, site));
            let a = (0..20_000).map(|i| std::f32::consts::PI * size(seed(i)).powi(2)).sum::<f32>() / 20_000.0;
            let (side, per) = (120.0f32, plants_per_m2(site, a));
            let n = (per * side * side) as u32;
            let p: Vec<(f32, f32, f32)> = (0..n).map(|i| (side * rnd(seed(i), 50, 0, 0), side * rnd(seed(i), 51, 0, 0), size(seed(i)))).collect();
            let (mut hit, mut all) = (0, 0);
            for i in 0..100 {
                for j in 0..100 {
                    let (x, y) = (5.0 + 1.1 * i as f32, 5.0 + 1.1 * j as f32);
                    all += 1;
                    hit += p.iter().any(|c| (c.0 - x).hypot(c.1 - y) < c.2) as u32;
                }
            }
            let c = hit as f32 / all as f32;
            println!("{site:?}: {per:.3} plants per m^2 of {a:.1} m^2, cover {c:.3}");
            assert!((c - site.cover()).abs() < 0.03, "{c}");
        }
    }

    #[test]
    fn the_same_address_grows_the_same_plant() {
        for w in ALL {
            assert_eq!(shrub(w, seed(3), 2500), shrub(w, seed(3), 2500));
            assert_ne!(stems(w, seed(3), 2500), stems(w, seed(4), 2500));
        }
        assert_eq!(pick([1, 2, 3], 4, Site::Creek, 2500), pick([1, 2, 3], 4, Site::Creek, 2500));
    }
}
