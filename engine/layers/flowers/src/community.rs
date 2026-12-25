//! The community as the unit of a meadow (ADR 0195). The ground is divided into integer
//! addressed patches of about 2 to 15 m. Moisture, sun, elevation and the ecology community pick
//! what grows in each: one dominant herb with two or three companions, the grass between them.
//! Plants mix over about a metre at the borders.
//!
//! The far form is not a colour of its own: [`Bake`] rasterises a stand of the near meshes for
//! every community and shades what is visible of it as `plant_fs` does (hard rule 4).

use rayon::prelude::*;
use stw_procgen_core::pcg4d;

use crate::mesh::{Mesh, VARIANTS};
use crate::place::{WINDOW, WINDOW_SHIFT, noise8};
use crate::species::{ACCENT, CENTRE, Form, LEAF, NUM_HABITATS, PETAL, REF_ELEV_M, DAYS_PER_100M, SPECIES, STEM, bloom, index, smoothstep};

/// Off by default: `STW_COMMUNITIES=1` turns the communities on (ADR 0195: they win the high
/// meadow in blind review and lose the May foothill slope).
pub fn enabled() -> bool {
    std::env::var("STW_COMMUNITIES").is_ok_and(|v| v != "0")
}

pub const MEMBERS: usize = 4;
/// Table size of the shader; index 0 is ground without drawn herbs.
pub const MAX: usize = 16;
/// Patch lattice (finest-unit shift: 4.5 m cells); neighbours often agree, so patches run larger.
pub const PATCH_SHIFT: u32 = 11;
/// Patch cells per side of the window map.
pub const PATCHES: u32 = WINDOW << (WINDOW_SHIFT - PATCH_SHIFT);

pub struct Community {
    pub name: &'static str,
    /// Species and plants per m^2, the dominant first.
    pub members: &'static [(&'static str, f32)],
    /// Preferred wetness (0 dry to 1 wet) and its half width.
    pub wet: [f32; 2],
    pub elev: [f32; 4],
    /// Weight per habitat (steppe, oak, meadow, aspen, forest, alpine).
    pub habitat: [f32; NUM_HABITATS],
}

const fn c(name: &'static str, members: &'static [(&'static str, f32)], wet: [f32; 2], elev: [f32; 4], habitat: [f32; NUM_HABITATS]) -> Community {
    Community { name, members, wet, elev, habitat }
}

/// Densities are estimates from the photos in `/data/stw/refs/flowers` and `alpine/ab081`,
/// not plot data.
pub const COMMUNITIES: &[Community] = &[
    c("balsamroot", &[("BASA3", 2.7), ("LUAR3", 0.6), ("PECY3", 0.12), ("CANU3", 0.2)], [0.34, 0.30], [1300., 1400., 2450., 2700.], [0.8, 1.0, 0.15, 0.1, 0.0, 0.0]),
    c("bunchgrass with herbs", &[("SPMU2", 0.25), ("LUAR3", 0.2), ("CANU3", 0.4), ("PECY3", 0.25)], [0.20, 0.30], [1200., 1250., 2300., 2600.], [1.3, 0.6, 0.1, 0.0, 0.0, 0.0]),
    c("lupine", &[("LUAR3", 4.6), ("GEVI2", 0.9), ("HEMU3", 0.7), ("CAMI12", 0.45)], [0.42, 0.22], [1450., 1700., 3100., 3350.], [0.25, 0.45, 1.0, 0.4, 0.1, 0.3]),
    c("mule's ears", &[("WYAM", 3.2), ("GEVI2", 0.7), ("LUAR3", 0.5), ("CAMI12", 0.25)], [0.36, 0.20], [1500., 1750., 2800., 3000.], [0.1, 0.45, 0.7, 0.2, 0.0, 0.0]),
    c("sticky geranium", &[("GEVI2", 5.5), ("LUAR3", 0.7), ("AQCO", 0.35), ("HEMU3", 0.6)], [0.52, 0.20], [1600., 1900., 3000., 3250.], [0.0, 0.25, 0.9, 0.7, 0.2, 0.0]),
    c("showy goldeneye", &[("HEMU3", 5.5), ("LUAR3", 0.7), ("CAMI12", 0.5), ("AGUR", 0.4)], [0.36, 0.20], [1500., 1900., 3000., 3250.], [0.05, 0.2, 1.0, 0.2, 0.0, 0.0]),
    c("giant hyssop", &[("AGUR", 4.8), ("HEMU3", 1.0), ("LUAR3", 0.5), ("CAMI12", 0.35)], [0.48, 0.20], [1600., 1900., 3000., 3250.], [0.0, 0.2, 1.0, 0.6, 0.0, 0.0]),
    c("arrowleaf groundsel", &[("SETR", 5.0), ("MECI3", 0.9), ("GEVI2", 0.6), ("HEMA80", 0.12)], [0.68, 0.20], [1900., 2200., 3300., 3500.], [0.0, 0.0, 1.0, 0.3, 0.3, 0.0]),
    c("tall bluebell", &[("MECI3", 4.5), ("SETR", 0.9), ("AQCO", 0.4), ("HEMA80", 0.15)], [0.76, 0.20], [1850., 2150., 3250., 3450.], [0.0, 0.0, 0.8, 0.5, 0.6, 0.1]),
    c("cow parsnip", &[("HEMA80", 1.9), ("MECI3", 0.9), ("SETR", 1.0), ("GEVI2", 0.6)], [0.76, 0.18], [1500., 1800., 2950., 3200.], [0.0, 0.05, 0.5, 0.5, 0.4, 0.0]),
    c("false hellebore", &[("VECA2", 4.6), ("SETR", 0.9), ("GEVI2", 0.7), ("MECI3", 0.4)], [0.84, 0.18], [1900., 2150., 3200., 3400.], [0.0, 0.0, 1.0, 0.25, 0.2, 0.0]),
    c("meadow-rue", &[("THFE", 6.5), ("GEVI2", 1.0), ("AQCO", 0.5), ("MECI3", 0.4)], [0.55, 0.35], [1500., 1800., 2900., 3150.], [0.0, 0.1, 0.0, 1.2, 0.3, 0.0]),
    c("grass with herbs", &[("GEVI2", 0.7), ("CAMI12", 0.5), ("LUAR3", 0.5), ("HEMU3", 0.5)], [0.50, 0.60], [1500., 1800., 3300., 3500.], [0.0, 0.2, 0.45, 0.2, 0.3, 0.6]),
];

/// First full and last green day of the leaves at [`REF_ELEV_M`], for every species: the leaves
/// come about five weeks before the flowers and outlast them. Balsamroot is dry by July.
pub fn leafy(species: usize, doy: f32, elev_m: f32) -> f32 {
    let s = &SPECIES[species];
    let d = doy - (elev_m - REF_ELEV_M) / 100.0 * DAYS_PER_100M;
    let last = if s.code == "BASA3" { 14.0 } else { 34.0 };
    smoothstep(s.bloom[0] - 45.0, s.bloom[1] - 8.0, d) * (1.0 - smoothstep(s.bloom[3] + last, s.bloom[3] + last + 24.0, d))
}

/// Suitability of a community where the habitat shares are `share`, without its wetness.
pub fn suitability(c: &Community, elev_m: f32, share: &[f32; NUM_HABITATS]) -> f32 {
    let e = smoothstep(c.elev[0], c.elev[1], elev_m) * (1.0 - smoothstep(c.elev[2], c.elev[3], elev_m));
    e * c.habitat.iter().zip(share).map(|(a, b)| a * b).sum::<f32>()
}

/// What the patches choose from, one per 35 m texel of the window.
#[derive(Clone, Copy, Default)]
pub struct Site {
    pub suit: [u8; MAX],
    pub wet: f32,
}

/// Wetness from the lay of the land: hollows collect, sunny and steep slopes dry out.
/// `h`: heights at the centre, east, west, north, south, `step_m` apart.
pub fn wetness(h: [f32; 5], step_m: f32) -> f32 {
    let mean = (h[1] + h[2] + h[3] + h[4]) * 0.25;
    let south = (h[3] - h[4]) / (2.0 * step_m); // falls to the south: sunny
    let steep = (((h[1] - h[2]) / (2.0 * step_m)).powi(2) + south * south).sqrt();
    let high = ((h[0] - 1500.0) / 1200.0).clamp(0.0, 1.0);
    (0.36 + 0.20 * high + ((mean - h[0]) / 5.0).clamp(-0.30, 0.30) - 0.55 * south - 0.22 * steep).clamp(0.0, 1.0)
}

/// Community of a patch cell (index into [`COMMUNITIES`] + 1, 0 for none): integer hashes choose.
pub fn choose(ci: u32, cj: u32, site: impl Fn(u32, u32) -> Site) -> u8 {
    let h = pcg4d([ci, cj, 0x7061, 0x7463]);
    // the site a little way off, so 35 m texels leave no square edges
    let at = |c: u32, r: u32| (c << PATCH_SHIFT).wrapping_add(r & ((1 << WINDOW_SHIFT) - 1)).wrapping_sub(1 << (WINDOW_SHIFT - 1));
    let s = site(at(ci, h[0]), at(cj, h[1]));
    let (ui, uj) = (ci << PATCH_SHIFT, cj << PATCH_SHIFT);
    let wet = s.wet + 0.42 * (noise8(ui, uj, 14, 0x7765) / 255.0 - 0.5) + 0.38 * (noise8(ui, uj, 12, 0x7766) / 255.0 - 0.5);
    // integers from here on: the same herb on every machine (hard rule 3)
    let wet = (wet * 256.0).round() as i64;
    let w: [u32; MAX] = std::array::from_fn(|k| {
        let Some(c) = COMMUNITIES.get(k) else { return 0 };
        let (at, reach) = ((c.wet[0] * 256.0).round() as i64, (c.wet[1] * 512.0).round() as i64);
        let near = 4096 - ((wet - at).pow(2) * 4096 / (reach * reach)).min(4096);
        s.suit[k] as u32 * (near * near >> 12) as u32
    });
    let sum: u32 = w.iter().sum();
    if sum < 4096 {
        return 0;
    }
    // three patches in four follow the draw of the 18 m block around them: larger stands
    let (bi, bj) = ((ui.wrapping_add(h[2] & 8191)) >> 13, (uj.wrapping_add(h[2] >> 16 & 8191)) >> 13);
    let draw = if h[3] & 0xff < 190 { pcg4d([bi, bj, 0x626c, 0x6f63])[0] } else { h[3] };
    // a share of the sum, so that neighbours with the same draw and nearly the same site agree
    let mut left = (draw as u64 * sum as u64 >> 32) as u32;
    for (k, &w) in w.iter().enumerate() {
        if left < w {
            return k as u8 + 1;
        }
        left -= w;
    }
    0
}

/// Seed of a patch cell, finest units inside it, and a random byte. Shader twin: `patch_seed`.
fn seed(ci: u32, cj: u32) -> ([f32; 2], u32) {
    let h = pcg4d([ci, cj, 0x7365, 0x6564]);
    let m = (1 << PATCH_SHIFT) - 1;
    ([(h[0] & m) as f32, (h[1] & m) as f32], h[2])
}

/// Patch cell that owns a finest-unit address, and the patch's random word. Borders wander by
/// about half a metre with a noise field. Shader twin: `patch_mix`.
pub fn owner(i: u32, j: u32) -> ((u32, u32), u32) {
    let wx = (noise8(i, j, 9, 0x7731) - 127.5) * WARP;
    let wy = (noise8(i, j, 9, 0x7732) - 127.5) * WARP;
    let (ci, cj) = (i >> PATCH_SHIFT, j >> PATCH_SHIFT);
    let m = (1u32 << PATCH_SHIFT) - 1;
    let (x, y) = ((i & m) as f32 + wx, (j & m) as f32 + wy);
    let mut best = (f32::MAX, (0, 0), 0);
    for b in -1i32..=1 {
        for a in -1i32..=1 {
            let c = (ci.wrapping_add_signed(a), cj.wrapping_add_signed(b));
            let (s, r) = seed(c.0, c.1);
            let (dx, dy) = (s[0] + (a * (1 << PATCH_SHIFT)) as f32 - x, s[1] + (b * (1 << PATCH_SHIFT)) as f32 - y);
            let d = dx * dx + dy * dy;
            if d < best.0 {
                best = (d, c, r);
            }
        }
    }
    (best.1, best.2)
}
/// Border warp, finest units per noise unit (about 0.7 m at the extremes).
pub const WARP: f32 = 2.4;

// ------------------------------------------------------------------ the far form

/// View elevations (deg) and azimuths of the sun from the view (0: looking away from the sun,
/// the sun behind the eye) the far table holds.
pub const ELEVATIONS: [f32; 4] = [3.0, 10.0, 28.0, 80.0];
pub const PHASES: usize = 3;
/// Mesh level the far form is made from, and the share of its leaf points kept (1 in n).
pub const FAR_LOD: usize = 1;
pub const FAR_STRIDE: usize = 16;
/// Rows of the table per community, elevation and phase.
pub const ROWS: usize = 4 + 2 * MEMBERS;

/// A visible point of a baked stand.
#[derive(Clone, Copy)]
struct Hit {
    n: [f32; 3],
    /// Leaf area above it over the stand's own sun path of 1.
    above: f32,
    open: f32,
    albedo: [f32; 3],
    trans: [f32; 3],
    /// 0 leaf or stem, 1 + member for its flowers.
    kind: u8,
}

/// What one stand shows from one elevation: its flowers when every plant blooms, the leaves and
/// stems beside them, and the leaves when nothing blooms. Of the leaf points one in `stride`.
struct Seen {
    flowers: Vec<Hit>,
    beside: Vec<Hit>,
    leaves: Vec<Hit>,
    stride: f32,
    /// Points in all, gaps included.
    n: f32,
}

/// Visible points of every community's stand, per elevation.
pub struct Bake {
    stands: Vec<[Seen; ELEVATIONS.len()]>,
    /// Leaf area index and height (m) of each community.
    pub stand: Vec<[f32; 4]>,
}

/// The far table for every height of the sun: tables at [`SUNS`], blended.
pub struct Far(Vec<Vec<[f32; 4]>>);
/// Sines of the sun's elevation with a table of their own.
const SUNS: [f32; 7] = [0.02, 0.12, 0.25, 0.42, 0.62, 0.82, 1.0];

impl Far {
    pub fn at(&self, mu: f32) -> Vec<[f32; 4]> {
        let k = SUNS.iter().rposition(|&s| s <= mu).unwrap_or(0).min(SUNS.len() - 2);
        let t = ((mu - SUNS[k]) / (SUNS[k + 1] - SUNS[k])).clamp(0.0, 1.0);
        self.0[k].iter().zip(&self.0[k + 1]).map(|(a, b)| std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t)).collect()
    }
}

/// The bunchgrass the herbs stand in; shader twins GRASS_LAI, GRASS_TOP.
const GRASS_LAI: f32 = 0.4;
const GRASS_TOP: f32 = 0.45;

pub fn leaf_area_above(stand: &[f32; 4], z: f32) -> f32 {
    stand[0] * (1.0 - (z / stand[1]).clamp(0.0, 1.0)) + GRASS_LAI * (1.0 - (z / GRASS_TOP).clamp(0.0, 1.0))
}

/// Mean over the pigment pattern of `flowers.slang` for an organ with random bytes `r0`, `hp`.
fn mean_pigment(k: usize, slot: u32, r0: f32, hp: f32) -> ([f32; 3], [f32; 3]) {
    let s = &SPECIES[k];
    let [r, g, b, t] = s.rgbt[slot as usize];
    let mut c = [r, g, b];
    if slot == LEAF {
        let tint = [0.78 + 0.46 * hp, 0.88 + 0.24 * hp, 1.04 - 0.18 * hp];
        for (x, y) in c.iter_mut().zip(tint) {
            *x *= 1.02 * 1.09 * y * (0.78 + 0.44 * r0);
        }
        return (c, [t * c[0] * 1.25, t * c[1] * 1.25, t * c[2] * 0.12]);
    }
    if slot == STEM {
        c[1] *= 0.93;
        c[2] *= 0.93;
    } else {
        c = c.map(|x| x.powf(0.86 + 0.30 * hp) * (0.86 + 0.28 * r0));
        match (s.form, slot) {
            (Form::Composite, PETAL) => c = [c[0] * 0.93, c[1] * 0.86, c[2] * 0.83],
            (Form::Composite, CENTRE) => c = c.map(|x| x * 0.75),
            (Form::Lupine, ACCENT) => {
                for (x, p) in c.iter_mut().zip(s.rgbt[PETAL as usize]) {
                    *x += (p - *x) * 0.45;
                }
            }
            _ => {}
        }
    }
    let top = c[0].max(c[1]).max(c[2]).max(1e-3);
    (c, c.map(|x| t * x * (x / top + (1.0 - x / top) * 0.35)))
}

struct Item<'a> {
    mesh: &'a Mesh,
    x: f32,
    y: f32,
    scale: f32,
    yaw: f32,
    species: usize,
    member: usize,
    hp: f32,
}

/// Orthographic view of an endless stand (a tile of `side` m repeated) from `el` above the
/// horizon: what each of `n` x `m` samples sees, with the flowers and without them. Points lie
/// on the tile's own period.
fn look(items: &[Item], stand: &[f32; 4], side: f32, el: f32, n: usize) -> ([Vec<Hit>; 2], f32) {
    let (se, ce) = el.sin_cos();
    let period = side * se;
    let m = ((n as f32 * se * 4.0).ceil() as usize).clamp(24, n);
    let mut z = vec![[f32::MIN; 2]; n * m];
    let mut hit: Vec<[Option<Hit>; 2]> = vec![[None; 2]; n * m];
    for it in items {
        let (sy, cy) = it.yaw.sin_cos();
        let rot = |v: [f32; 3]| [cy * v[0] - sy * v[1], sy * v[0] + cy * v[1], v[2]];
        for t in it.mesh.idx.chunks_exact(3) {
            let v = [t[0], t[1], t[2]].map(|q| &it.mesh.vtx[q as usize]);
            let slot = v[0].mat & 255;
            let petal = slot == PETAL || slot == CENTRE || slot == ACCENT;
            let p = v.map(|q| rot(q.pos.map(|a| a * it.scale)));
            // screen x and y in samples, depth toward the eye (which looks along +y, down)
            let q = p.map(|p| ((p[0] + it.x) / side * n as f32, ((p[1] + it.y) * se + p[2] * ce) / period * m as f32, p[2] * se - (p[1] + it.y) * ce, p[2]));
            let area = (q[1].0 - q[0].0) * (q[2].1 - q[0].1) - (q[2].0 - q[0].0) * (q[1].1 - q[0].1);
            if area.abs() < 1e-9 {
                continue;
            }
            let lo = |f: fn(&(f32, f32, f32, f32)) -> f32| q.iter().map(f).fold(f32::MAX, f32::min);
            let hi = |f: fn(&(f32, f32, f32, f32)) -> f32| q.iter().map(f).fold(f32::MIN, f32::max);
            for y in (lo(|a| a.1) - 0.5).ceil() as i32..=(hi(|a| a.1) - 0.5).floor() as i32 {
                for x in (lo(|a| a.0) - 0.5).ceil() as i32..=(hi(|a| a.0) - 0.5).floor() as i32 {
                    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = ((q[1].0 - fx) * (q[2].1 - fy) - (q[2].0 - fx) * (q[1].1 - fy)) / area;
                    let w1 = ((q[2].0 - fx) * (q[0].1 - fy) - (q[0].0 - fx) * (q[2].1 - fy)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    let k = y.div_euclid(m as i32);
                    let d = w0 * q[0].2 + w1 * q[1].2 + w2 * q[2].2 + k as f32 * side * ce;
                    let at = y.rem_euclid(m as i32) as usize * n + x.rem_euclid(n as i32) as usize;
                    if d > z[at][0] || !petal && d > z[at][1] {
                        let nn = |c: usize| (w0 * v[0].nrm[c] as f32 + w1 * v[1].nrm[c] as f32 + w2 * v[2].nrm[c] as f32) / 127.0;
                        let nv = rot([nn(0), nn(1), nn(2)]);
                        let l = (nv[0] * nv[0] + nv[1] * nv[1] + nv[2] * nv[2]).sqrt().max(1e-4);
                        let mut nv = nv.map(|a| a / l);
                        if nv[2] * se - nv[1] * ce < 0.0 {
                            nv = nv.map(|a| -a);
                        }
                        let r0 = ((v[0].mat >> 8) & 255) as f32 / 255.0;
                        let (albedo, trans) = mean_pigment(it.species, slot, r0, it.hp);
                        let h = w0 * q[0].3 + w1 * q[1].3 + w2 * q[2].3;
                        let seen = Hit { n: nv, above: leaf_area_above(stand, h), open: nn(3), albedo, trans, kind: if petal { 1 + it.member as u8 } else { 0 } };
                        for (which, there) in [true, !petal].into_iter().enumerate() {
                            if there && d > z[at][which] {
                                z[at][which] = d;
                                hit[at][which] = Some(seen);
                            }
                        }
                    }
                }
            }
        }
    }
    ([0, 1].map(|k| hit.iter().filter_map(|h| h[k]).collect()), (n * m) as f32)
}

/// One-sided leaf area of a mesh (m^2).
fn leaf_area(m: &Mesh) -> f32 {
    m.idx
        .chunks_exact(3)
        .filter(|t| m.vtx[t[0] as usize].mat & 255 == LEAF)
        .map(|t| {
            let p = [t[0], t[1], t[2]].map(|i| glam::Vec3::from(m.vtx[i as usize].pos));
            (p[1] - p[0]).cross(p[2] - p[0]).length() * 0.5
        })
        .sum()
}

/// Mean square and mean of the plant scale (`place.rs`: 0.70 to 1.25 by plant, 0.85 to 1.15 by patch).
pub fn plant_scale(plant: f32, patch: f32) -> f32 {
    (0.70 + 0.55 * plant) * (0.85 + 0.30 * patch)
}

impl Bake {
    /// `meshes`: every species' variants at one level.
    pub fn new(meshes: &[Vec<&Mesh>], stride: usize) -> Self {
        let stand: Vec<[f32; 4]> = COMMUNITIES
            .iter()
            .map(|c| {
                let s2 = 0.975 * 0.975 + 0.55 * 0.55 / 12.0;
                let lai: f32 = c.members.iter().map(|&(code, d)| d * s2 * meshes[index(code)].iter().map(|m| leaf_area(m)).sum::<f32>() / VARIANTS as f32).sum();
                // the height below which nearly all leaves lie
                let top = |s: &crate::species::Species| s.stem_m * if s.leaves <= 16 { 0.75 } else { 1.0 };
                let h = c.members.iter().map(|&(code, d)| d * top(&SPECIES[index(code)])).sum::<f32>() / c.members.iter().map(|m| m.1).sum::<f32>();
                [lai, h, 0.0, 0.0]
            })
            .collect();
        let stands = COMMUNITIES
            .par_iter()
            .enumerate()
            .map(|(ci, c)| {
                let side = 3.0;
                let mut items = Vec::new();
                for (mi, &(code, d)) in c.members.iter().enumerate() {
                    let k = index(code);
                    for q in 0..((d * side * side).round() as u32).max(1) {
                        let h = pcg4d([ci as u32, mi as u32, q, 0x6261]);
                        let g = pcg4d([h[3], h[2], q, 0x6b65]);
                        let r = |v: u32| (v >> 8) as f32 / 16_777_216.0;
                        items.push(Item { mesh: meshes[k][h[2] as usize % VARIANTS], x: r(h[0]) * side, y: r(h[1]) * side, scale: plant_scale(r(g[0]), r(g[1])), yaw: r(g[2]) * std::f32::consts::TAU, species: k, member: mi, hp: r(g[3]) });
                    }
                }
                std::array::from_fn(|e| {
                    let ([all, bare], n) = look(&items, &stand[ci], side, ELEVATIONS[e].to_radians(), 160);
                    let (flowers, beside): (Vec<Hit>, Vec<Hit>) = all.into_iter().partition(|h| h.kind > 0);
                    let thin = |v: Vec<Hit>| v.into_iter().step_by(stride).collect();
                    Seen { flowers, beside: thin(beside), leaves: thin(bare), stride: stride as f32, n }
                })
            })
            .collect();
        Self { stands, stand }
    }

    pub fn far(&self) -> Far {
        Far(SUNS.iter().map(|&mu| self.table(mu)).collect())
    }

    /// The far table under a sun `mu` = sine of its elevation: per community, elevation and phase
    /// [`ROWS`] rows in pairs, lit by the sun (rgb times share, w the share) and by the sky:
    /// leaves when nothing blooms, leaves when everything does, then each member's flowers.
    fn table(&self, mu: f32) -> Vec<[f32; 4]> {
        let sun_h = (1.0 - mu * mu).max(0.0).sqrt();
        let jobs: Vec<(usize, usize)> = (0..self.stands.len()).flat_map(|c| (0..ELEVATIONS.len()).map(move |e| (c, e))).collect();
        let rows: Vec<Vec<[f32; 4]>> = jobs
            .par_iter()
            .map(|&(c, e)| {
                let st = &self.stands[c][e];
                let mut out = vec![[0f32; 4]; ROWS * PHASES];
                for p in 0..PHASES {
                    let az = p as f32 / (PHASES - 1) as f32 * std::f32::consts::PI;
                    // the eye looks along +y: the sun behind it lies at -y
                    let sun = [sun_h * az.sin(), -sun_h * az.cos(), mu];
                    let o = &mut out[p * ROWS..(p + 1) * ROWS];
                    let mut add = |row: usize, h: &Hit, w: f32| {
                        let (d, s) = shade(h, sun);
                        for k in 0..3 {
                            o[row][k] += d[k] * w;
                            o[row + 1][k] += s[k] * w;
                        }
                        o[row][3] += w;
                    };
                    st.leaves.iter().for_each(|h| add(0, h, st.stride / st.n));
                    st.beside.iter().for_each(|h| add(2, h, st.stride / st.n));
                    st.flowers.iter().for_each(|h| add(2 + 2 * h.kind as usize, h, 1.0 / st.n));
                }
                out
            })
            .collect();
        rows.concat()
    }

    /// Sun and sky colour, leaf share and flower share of the stand itself with every plant in
    /// flower: what the far form must show (tests).
    #[cfg(test)]
    fn seen(&self, c: usize, e: usize, sun: [f32; 3]) -> ([f32; 3], [f32; 3], f32, f32) {
        let st = &self.stands[c][e];
        let (mut d, mut s, mut share) = ([0f32; 3], [0f32; 3], [0f32; 2]);
        for (list, w, k) in [(&st.beside, st.stride / st.n, 0), (&st.flowers, 1.0 / st.n, 1)] {
            for h in list {
                let (a, b) = shade(h, sun);
                for q in 0..3 {
                    d[q] += a[q] * w;
                    s[q] += b[q] * w;
                }
                share[k] += w;
            }
        }
        (d, s, share[0], share[1])
    }
}

/// `plant_fs` without the gloss: response to the sun and to the sky, colour included.
fn shade(h: &Hit, sun: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    let ndl = h.n[0] * sun[0] + h.n[1] * sun[1] + h.n[2] * sun[2];
    let p = (0.35 + 0.65 * smoothstep(0.25, 0.85, h.open)) * (-EXTINCT_SUN * h.above / sun[2].max(0.25)).exp();
    let open = h.open * (-EXTINCT_SKY * h.above).exp();
    let nu = h.n[2];
    (
        std::array::from_fn(|k| (ndl.max(0.0) * h.albedo[k] + (-ndl).max(0.0) * h.trans[k] + 0.12 * h.trans[k]) * p),
        std::array::from_fn(|k| open * (h.albedo[k] * (0.6 + 0.4 * nu) + h.trans[k] * (0.45 - 0.35 * nu))),
    )
}
/// Extinction of sun and sky per unit of leaf area above, for leaves at mixed angles
/// (projection 0.5; the sky comes from all sides). Shader twins.
pub const EXTINCT_SUN: f32 = 0.5;
pub const EXTINCT_SKY: f32 = 0.65;

/// Share of a species' plants in flower among those standing: most plants of a stand flower in a
/// good year, young ones do not (estimate from the photos).
pub fn flowering(species: usize, doy: f32, elev_m: f32) -> f32 {
    let share = if SPECIES[species].code == "VECA2" { 0.30 } else { 0.75 };
    share * bloom(&SPECIES[species], doy, elev_m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::build_form;

    /// What `meadow_fs` shows of a community in full flower at a table elevation and phase:
    /// sun and sky colour, flower share.
    fn far(table: &[[f32; 4]], c: usize, e: usize, p: usize) -> ([f32; 3], [f32; 3], f32) {
        let r = &table[((c * ELEVATIONS.len() + e) * PHASES + p) * ROWS..][..ROWS];
        let mix = |row: usize| std::array::from_fn(|k| r[2 + row][k] + (0..MEMBERS).map(|m| r[4 + 2 * m + row][k]).sum::<f32>());
        (mix(0), mix(1), (0..MEMBERS).map(|m| r[4 + 2 * m][3]).sum())
    }

    fn meshes(lod: usize) -> Vec<Vec<Mesh>> {
        (0..SPECIES.len()).into_par_iter().map(|k| (0..VARIANTS).map(|v| build_form(k, v, lod, true)).collect()).collect()
    }
    fn refs(m: &[Vec<Mesh>]) -> Vec<Vec<&Mesh>> {
        m.iter().map(|v| v.iter().collect()).collect()
    }

    /// Signed colour step per channel of `d + sky s` over that of the near stand.
    fn step(a: ([f32; 3], [f32; 3]), b: ([f32; 3], [f32; 3])) -> [f32; 3] {
        // a clear day: the sky gives about a quarter of the sun's light
        std::array::from_fn(|k| (a.0[k] + 0.25 * a.1[k]) / (b.0[k] + 0.25 * b.1[k]) - 1.0)
    }

    /// The far form (thinned points, the shader's sum) against the stand of the near meshes:
    /// flower share within 0.05 of the ground, colour within 5 %. The coarsest meshes, which
    /// stand where the far form takes over, are printed beside it.
    #[test]
    fn near_and_far_agree() {
        let (fine, rough) = (meshes(1), meshes(crate::mesh::LODS - 1));
        let thin = meshes(FAR_LOD);
        let t0 = std::time::Instant::now();
        let bake = Bake::new(&refs(&thin), FAR_STRIDE);
        let t1 = std::time::Instant::now();
        let far_form = bake.far();
        println!("bake {:?}, tables {:?}", t1 - t0, t1.elapsed());
        let (near, coarse) = (Bake::new(&refs(&fine), 1), Bake::new(&refs(&rough), 1));
        let mut bad = Vec::new();
        for sun_el in [25f32, 65.] {
            let (mu, h) = sun_el.to_radians().sin_cos();
            let table = far_form.at(mu);
            for (c, com) in COMMUNITIES.iter().enumerate() {
                for e in 1..3 {
                    for p in [0, PHASES - 1] {
                        let az = p as f32 / (PHASES - 1) as f32 * std::f32::consts::PI;
                        let sun = [h * az.sin(), -h * az.cos(), mu];
                        let (d, s, g, f) = near.seen(c, e, sun);
                        let (cd, cs, cg, cf) = coarse.seen(c, e, sun);
                        let (fd, fs, ff) = far(&table, c, e, p);
                        let (a, b) = (step((fd, fs), (d, s)), step((cd, cs), (d, s)));
                        println!("AGREE {:22} sun {sun_el} view {:>2} phase {p}: flowers {f:.3} coarse {cf:.3} far {ff:.3} | leaves {g:.2} coarse {cg:.2} | far {:+.3} {:+.3} {:+.3} | coarse {:+.3} {:+.3} {:+.3}", com.name, ELEVATIONS[e], a[0], a[1], a[2], b[0], b[1], b[2]);
                        if (f - ff).abs() > 0.05 || a.iter().any(|x| x.abs() > 0.05) {
                            bad.push(format!("{} sun {sun_el} view {} phase {p}: {a:.3?}", com.name, ELEVATIONS[e]));
                        }
                    }
                }
            }
        }
        assert!(bad.is_empty(), "{} steps: {bad:#?}", bad.len());
    }

    #[test]
    fn neighbours_differ_and_patches_have_the_size_of_stands() {
        let mut site = Site { wet: 0.55, ..Default::default() };
        let mut share = [0.0; NUM_HABITATS];
        share[2] = 1.0;
        for (c, o) in COMMUNITIES.iter().zip(&mut site.suit) {
            *o = (suitability(c, 2750.0, &share).min(1.0) * 255.0) as u8;
        }
        const N: u32 = 200;
        let map: Vec<u8> = (0..N * N).map(|k| choose(900_000 + k % N, 700_000 + k / N, |_, _| site)).collect();
        assert_eq!(map, (0..N * N).map(|k| choose(900_000 + k % N, 700_000 + k / N, |_, _| site)).collect::<Vec<_>>());
        let mut count = [0; MAX + 1];
        map.iter().for_each(|&c| count[c as usize] += 1);
        let kinds = count.iter().skip(1).filter(|&&c| c > (N * N / 50) as i32).count();
        let same = (0..N * N).filter(|k| k % N + 1 < N && map[*k as usize] == map[*k as usize + 1]).count() as f32 / (N * N) as f32;
        println!("{kinds} communities, {same:.2} of neighbours alike, {count:?}");
        assert!(kinds >= 6, "{count:?}");
        assert!((0.25..0.8).contains(&same), "{same}");
    }

    /// The shader's constants are these.
    #[test]
    fn shader_twins() {
        let s = include_str!("../shaders/flowers.slang");
        for (name, v) in [("COMMUNITIES", COMMUNITIES.len()), ("MEMBERS", MEMBERS), ("ELEVATIONS", ELEVATIONS.len()), ("PHASES", PHASES), ("ROWS", ROWS), ("PATCH_SHIFT", PATCH_SHIFT as usize)] {
            assert!(s.contains(&format!("static const uint {name} = {v}u;")), "{name}");
        }
        assert!(COMMUNITIES.iter().all(|c| c.members.len() == MEMBERS && c.members.iter().all(|m| index(m.0) < SPECIES.len())));
    }
}
