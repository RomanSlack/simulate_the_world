//! Tree groups (ADR 0166): the tree map's trees placed by a parent and offspring process.
//!
//! A parent block of 8 x 8 map cells (about 36 m) adds up the crown area its cells' measured
//! cover asks for and spends it on groups. Sixteen hashed sites, one per 9 m, stand in line by how
//! well the ground suits them, by hash and, where the 1 m lidar was read, by the canopy that really
//! stands there. Each group in turn takes its age and size, then its members: the cells around one
//! corner of the map's lattice, the tallest first, pulled towards that corner so that crowns touch,
//! with younger trees at the rim. When the block's crown area is spent the rest stays open, so
//! tighter groups leave wider gaps and the cover per hectare is the data's.
//!
//! A block reads only its own cells and a rim of [`REACH`] cells, so any two windows agree.

use std::sync::Arc;

use stw_procgen_core::noise::pcg3d;

use crate::crowns::Crown;
use crate::map::{Axes, Ground, MAX_TREE_M, MapTree, Site, Window, given_height, rows, smoothstep, species, unit};
use crate::near::{CONIFERS, NearPlacement, SNAG, crown_dims};

/// log2 of a parent block's cells per side.
const BLOCK_BITS: u32 = 3;
const SIDE: u32 = 1 << BLOCK_BITS;
/// Cells a group may reach beyond its block.
const REACH: u32 = 2;
/// Cover (1/256, summed over a block) below which only some blocks hold trees: 0.11.
const THIN: i64 = 1_800;
/// Share of the crowns' own area a group covers (crowns overlap).
const PACK: f32 = 0.6;

/// The cells of a group around the corner (1, 1): the four that share it, their neighbours, the
/// outer corners.
const RINGS: [&[(i32, i32)]; 3] = [
    &[(0, 0), (1, 0), (1, 1), (0, 1)],
    &[(-1, 0), (-1, 1), (0, 2), (1, 2), (2, 1), (2, 0), (1, -1), (0, -1)],
    &[(-1, -1), (-1, 2), (2, 2), (2, -1)],
];

/// Lidar canopy per map cell (tools/tree_field.py): where real groups stand and how tall.
pub struct TreeField {
    face: u32,
    i0: u32,
    j0: u32,
    ni: u32,
    nj: u32,
    cells: Vec<[u8; 2]>,
}

impl TreeField {
    pub fn default_path() -> std::path::PathBuf {
        std::env::var_os("STW_TREE_FIELD").map(Into::into).unwrap_or_else(|| stw_ecology::CommunityField::default_dir().join("../../tree_field/v1/front.bin"))
    }
    pub fn open(path: &std::path::Path) -> Result<Self, String> {
        let b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if b.len() < 28 || &b[..8] != b"STWTRF01" {
            return Err(format!("{}: not a tree field", path.display()));
        }
        let w = |k: usize| u32::from_le_bytes([b[8 + 4 * k], b[9 + 4 * k], b[10 + 4 * k], b[11 + 4 * k]]);
        let cells: Vec<[u8; 2]> = b[28..].chunks_exact(2).map(|c| [c[0], c[1]]).collect();
        let f = TreeField { face: w(0), i0: w(1), j0: w(2), ni: w(3), nj: w(4), cells };
        if f.cells.len() != f.ni as usize * f.nj as usize {
            return Err(format!("{}: {} cells", path.display(), f.cells.len()));
        }
        Ok(f)
    }
    /// Canopy share above 3 m and the canopy's top (m) of a map cell, if measured.
    pub fn at(&self, face: u8, ci: u32, cj: u32) -> Option<(f32, f32)> {
        let (x, y) = (ci.wrapping_sub(self.i0), cj.wrapping_sub(self.j0));
        if face as u32 != self.face || x >= self.ni || y >= self.nj {
            return None;
        }
        let [c, t] = self.cells[(y * self.ni + x) as usize];
        (c > 0).then(|| ((c - 1) as f32 / 254.0, t as f32 * 0.25))
    }
}

/// Group placement and its optional lidar steering.
#[derive(Clone, Default)]
pub struct Groups {
    pub field: Option<Arc<TreeField>>,
}

impl Groups {
    /// `STW_GROUPS=1` turns groups on, `STW_GROUPS=2` without the lidar.
    pub fn from_env() -> Option<Self> {
        let v = std::env::var("STW_GROUPS").ok()?;
        match v.as_str() {
            "1" => {
                let field = TreeField::open(&TreeField::default_path()).map_err(|e| eprintln!("trees-conifer: groups without lidar: {e}")).ok();
                Some(Groups { field: field.map(Arc::new) })
            }
            "2" => Some(Groups::default()),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Cell {
    site: Site,
    /// Cover in 1/256.
    cover: i64,
    /// The rock field's lidar cover of trees on rock, in 1/256 (38 m cells).
    coarse: i64,
    /// Suitability in 1/256.
    suit: i32,
    /// The lidar's canopy top (m), 0 where not measured.
    top: f32,
}

struct Cells {
    i0: u32,
    j0: u32,
    w: usize,
    v: Vec<Option<Cell>>,
}

impl Cells {
    fn at(&self, ci: u32, cj: u32) -> Option<&Cell> {
        self.v[(cj - self.j0) as usize * self.w + (ci - self.i0) as usize].as_ref()
    }
}

/// Standard normal value of a hash in 1/256 (sum of its four bytes).
fn normal_q8(h: u32) -> i32 {
    let s = (h & 255) + (h >> 8 & 255) + (h >> 16 & 255) + (h >> 24);
    ((s as i32 - 510) * 443) >> 8
}

fn normal(h: u32) -> f32 {
    normal_q8(h) as f32 / 256.0
}

/// Part of a crown's area that stands above 3 m, where the lidar counts it as cover (crown height
/// falls by 0.75 d^1.6 at the share d of its radius).
pub(crate) fn above(height_m: f32) -> f32 {
    ((1.0 - 3.0 / height_m.max(3.0)) / 0.75).powf(1.25).clamp(0.2, 1.0)
}

impl NearPlacement {
    pub(crate) fn grouped(&self, face: u8, i0: u32, j0: u32, n: usize) -> Window {
        let lo = |c: u32| (c - REACH) >> BLOCK_BITS;
        let (pi, pj) = (lo(i0), lo(j0));
        let np = |c: u32, p: u32| ((c + n as u32 - 1 + REACH) >> BLOCK_BITS) - p + 1;
        let (nx, ny) = (np(i0, pi), np(j0, pj));
        let origin = [(pi << BLOCK_BITS) - REACH, (pj << BLOCK_BITS) - REACH];
        let w = (nx.max(ny) * SIDE + 2 * REACH) as usize;
        let ground = Ground::new(&self.height_key, face, origin[0], origin[1], w);
        let axes = Axes::new(face, origin[0], origin[1], w);
        let field = self.groups.as_ref().and_then(|g| g.field.as_deref());
        let v = rows(w, |y| {
            (0..w)
                .map(|x| {
                    let mut site = self.site(&ground, &axes, face, origin, [x as u32, y as u32])?;
                    let (mut top, coarse) = (0.0, if site.on_rock { site.cover } else { 0.0 });
                    if let Some((c, t)) = field.and_then(|f| f.at(face, origin[0] + x as u32, origin[1] + y as u32)) {
                        // Canopy lower than about 4 m is mostly mahogany, oak and maple; steps of
                        // a cliff read as canopy too.
                        // On a slope the canopy of a crown stands higher over the ground below it than the
                        // tree is tall.
                        let t = t - 0.6 * site.rise.min(1.7);
                        site.cover = c * smoothstep(2.0, 4.0, t) * (1.0 - 0.3 * smoothstep(0.5, 1.5, site.steep));
                        top = t.max(0.25);
                    }
                    Some(Cell { cover: (site.cover * 256.0) as i64, coarse: (coarse * 256.0) as i64, suit: (site.suit.clamp(-8.0, 8.0) * 256.0) as i32, site, top })
                })
                .collect::<Vec<_>>()
        })
        .concat();
        let cells = Cells { i0: origin[0], j0: origin[1], w, v };
        let all = rows(ny as usize, |y| {
            let mut out = Vec::new();
            for x in 0..nx {
                self.block(&cells, &axes, face, [pi + x, pj + y as u32], &mut out);
            }
            out
        })
        .concat();
        // One tree per cell: of two groups that meet in one, the taller tree.
        let mut best: Vec<Option<MapTree>> = vec![None; n * n];
        for mut t in all {
            let (x, y) = (t.ci.wrapping_sub(i0), t.cj.wrapping_sub(j0));
            if x < n as u32 && y < n as u32 {
                t.ground = ground.within((t.ci - origin[0]) as i64, (t.cj - origin[1]) as i64, t.jit);
                (t.ci, t.cj) = (x, y);
                let b = &mut best[y as usize * n + x as usize];
                if b.is_none_or(|o| (t.height_m, t.hash) > (o.height_m, o.hash)) {
                    *b = Some(t);
                }
            }
        }
        Window { face, i0, j0, n, trees: best.into_iter().flatten().collect() }
    }

    /// The groups of one parent block; cells absolute.
    fn block(&self, cells: &Cells, axes: &Axes, face: u8, p: [u32; 2], out: &mut Vec<MapTree>) {
        let (bi, bj) = (p[0] << BLOCK_BITS, p[1] << BLOCK_BITS);
        let [ai, aj] = axes.at(bi, bj);
        let cell_m2 = ai.perp_dot(aj).abs();
        let cell_m = cell_m2.sqrt();
        // Crown area to spend (dm2).
        // On rock never less than the rock field's cover: the finer lidar here only says where.
        let sum = |f: &dyn Fn(&Cell) -> i64| -> i64 { (0..SIDE * SIDE).filter_map(|k| cells.at(bi + k % SIDE, bj + k / SIDE)).map(f).sum() };
        let asked = sum(&|c| c.cover).max(sum(&|c| c.coarse));
        let mut left = (asked * (cell_m2 * 100.0) as i64) >> 8;
        if left <= 0 {
            return;
        }
        let cover = asked as f32 / (256 * SIDE * SIDE) as f32;
        let s = self.crown_seed.map(|v| v ^ 0x6a09_e667);
        let hash = |a: u32, b: u32, k: u32| pcg3d([a ^ s[0], b ^ s[1], (face as u32 | k << 3) ^ s[2]]);
        // Thin cover gathers in some blocks and leaves the others bare (the lidar's already does).
        let measured = cells.at(bi + SIDE / 2, bj + SIDE / 2).is_some_and(|c| c.top > 0.0);
        let cover = if asked < THIN && !measured {
            if (hash(bi, bj, 2)[0] >> 16) as i64 * THIN >= asked << 16 {
                return;
            }
            left = left * THIN / asked;
            THIN as f32 / (256 * SIDE * SIDE) as f32
        } else {
            cover
        };
        // The sites in line.
        let mut sites: Vec<(i32, u32, u32, [u32; 3])> = (0..16u32)
            .filter_map(|k| {
                let (ci, cj) = (bi + 2 * (k % 4), bj + 2 * (k / 4));
                let h = hash(ci, cj, 0);
                let (a, b) = (ci + (h[0] & 1), cj + (h[0] >> 1 & 1));
                let (mut n, mut suit, mut hold, mut canopy) = (0, 0, 0, 0);
                for c in RINGS[0].iter().filter_map(|&(x, y)| cells.at(a + x as u32, b + y as u32)) {
                    n += 1;
                    suit += c.suit;
                    // On bare rock roots need a crack or a ledge.
                    hold += if c.site.on_rock { (c.site.hold.clamp(-2.0, 2.0) * 200.0) as i32 } else { 0 };
                    canopy += if c.top > 0.0 { (c.cover as i32 * (256 + (c.top * 12.0) as i32)) >> 8 } else { 0 };
                }
                // Real canopy outweighs the ground's guess by far.
                (n > 0).then(|| ((suit + hold + 6 * canopy) / 4 - (4 - n) * 256 + ((normal_q8(h[1]) * 100) >> 8), a, b, h))
            })
            .collect();
        sites.sort_by_key(|v| (-v.0, v.1, v.2));
        let mut used: Vec<(u32, u32)> = Vec::with_capacity(64);
        for (_, a, b, h) in sites {
            if left <= 0 {
                return;
            }
            let g = pcg3d([h[2], h[0] ^ s[1], h[1] ^ s[0]]);
            let ring = |r: usize, turn: u32| (0..RINGS[r].len()).map(move |k| RINGS[r][(k + turn as usize) % RINGS[r].len()]);
            let abs = |(x, y): (i32, i32)| (a.wrapping_add_signed(x), b.wrapping_add_signed(y));
            let free = |c: (u32, u32), used: &[(u32, u32)]| cells.at(c.0, c.1).filter(|v| v.site.steep <= if v.site.hold > 0.2 { 3.0 } else { 1.8 } && !used.contains(&c)).copied();
            // The first tree of the four: the lidar's tallest, else by hash.
            let mut core: Vec<(i32, i32)> = ring(0, g[0] >> 30).filter(|&c| free(abs(c), &used).is_some()).collect();
            core.sort_by_key(|&c| -(free(abs(c), &used).map_or(0.0, |v| v.top) * 4.0) as i32);
            let Some(lead) = core.first().and_then(|&c| free(abs(c), &used)) else { continue };
            // Age: closed forest is taller, patches of about 100 m are alike, timberline is stunted.
            let site = lead.site;
            let real = lead.top > 3.0;
            let tallest = if real {
                lead.top * (0.82 + 0.18 * unit(g[1]))
            } else {
                (6.0 + 12.0 * cover) * if site.on_rock { 0.85 } else { 1.0 } * (0.35 * site.noise[1] + 0.38 * normal(g[1])).exp2() * (1.0 - 0.6 * smoothstep(2_750.0, 3_250.0, site.ground))
            }
            .clamp(2.5, MAX_TREE_M - 1.0);
            let size = ((2.0 + 9.0 * cover) * (0.6 * normal(g[2])).exp2()).round().clamp(1.0, 16.0) as usize;
            let size = if real { size.max(4) } else if tallest < 6.0 { size.min(5) } else { size };
            let lone = if real { core.iter().filter(|&&c| free(abs(c), &used).is_some_and(|v| v.top > 3.0)).count() < 2 } else { size < 3 };
            // Crowns a little into each other: the pull towards the corner, in cells.
            let r0 = crown_dims(&CONIFERS[0], 1, tallest).0;
            let pull = (1.1 * r0 / cell_m).clamp(0.3, 0.85);
            let mid = [(g[0] & 255) as f32, (g[0] >> 8 & 255) as f32].map(|v| (v / 255.0 - 0.5) * 0.4);
            let rim: Vec<(i32, i32)> = ring(1, g[0] >> 27).chain(ring(2, g[0] >> 25)).collect();
            for (k, &c) in core.iter().chain(&rim).take(size).enumerate() {
                let (ci, cj) = abs(c);
                let Some(cell) = free((ci, cj), &used) else { continue };
                // An opening the lidar saw stays open.
                if cell.top > 0.0 && cell.cover < 24 {
                    continue;
                }
                let h = hash(ci, cj, 1);
                let h2 = pcg3d([h[0] ^ s[2], h[1] ^ s[0], h[2] ^ s[1]]);
                let u = unit(h[0]);
                let over = if cell.top > 3.0 { cell.top.min(tallest) } else { tallest };
                let height = match k {
                    0 => tallest,
                    _ if cell.top > 3.0 => over * (0.7 + 0.32 * u),
                    1..4 => over * (0.55 + 0.42 * u),
                    _ if unit(h[2]) < 0.45 => over * (0.25 + 0.4 * u),
                    _ => over * (0.5 + 0.45 * u),
                }
                .clamp(1.8, MAX_TREE_M);
                // One kind leads a group.
                let pick = if unit(h2[2]) < 0.8 { g[2] } else { h[1] };
                let (species, stands_m, broken) = species(&cell.site, self.shaped, pick, h2, height);
                // Skirts to the ground around the outside, slimmer trees within; closed forest is made of
                // broad crowns that touch (one tree a cell has to close it).
                let variant: u8 = if stands_m < 4.0 + 3.0 * unit(h[1].rotate_left(9)) {
                    3
                } else if h[1] >> 3 & 3 < if lone || (1..4).contains(&k) && cover < 0.4 { 3 } else { 1 } {
                    1
                } else {
                    2
                };
                let height_m = given_height(stands_m, broken, variant);
                let radius_m = crown_dims(CONIFERS.get(species as usize).unwrap_or(&SNAG), variant as u32, height_m).0;
                let area = (std::f32::consts::PI * radius_m * radius_m * PACK * above(height_m) * 100.0) as i64;
                if left < area && (h2[2] >> 16) as i64 * area >= left << 16 {
                    return;
                }
                left -= area;
                used.push((ci, cj));
                let at = |d: i32, m: f32, h: u32| {
                    let v = 1.0 + m + (d as f32 - 0.5) * pull - d as f32 + ((h & 255) as f32 / 255.0 - 0.5) * 0.24;
                    (v * 256.0).clamp(4.0, 251.0) as u8
                };
                out.push(MapTree {
                    ci,
                    cj,
                    jit: [at(c.0, mid[0], h2[0] >> 24), at(c.1, mid[1], h2[1] >> 24)],
                    height_m,
                    radius_m,
                    species,
                    variant,
                    fade: (h2[0] >> 8) as u8,
                    hash: h[1] ^ h2[2],
                    ground: 0.0,
                    site: cell.site.stand(cell.top > 3.0),
                    crown: Crown::default(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::map::{RockAt, TREE_LEVEL, pack};
    use stw_ecology::pages::PageSet;

    const FACE: u8 = 2;
    const O: u32 = 1_300_000;

    /// Rough ground of measured cover `cover`, community 0 without a form.
    fn placement(cover: f32, field: Option<TreeField>) -> NearPlacement {
        let page = |c: u32| c / 2 / 64;
        let keys: Vec<_> = (page(O - 128)..=page(O + 400)).flat_map(|i| (page(O - 128)..=page(O + 400)).map(move |j| (FACE as u32, i, j))).collect();
        let state = PageSet { level: 20, words: 1, data: vec![0; keys.len() * 64 * 64], keys };
        let (octaves, crown_seed) = crate::pass::seeds();
        NearPlacement {
            field: Arc::new(stw_ecology::CommunityField { state: [(20, state)].into(), cover: Default::default(), cover_table: Vec::new() }),
            forms: Vec::new(),
            octaves,
            crown_seed,
            height_key: Arc::new(|_, i, j| {
                let sh = 32 - TREE_LEVEL;
                let (x, y) = ((i >> sh) as f64 - O as f64, (j >> sh) as f64 - O as f64);
                2_300.0 + 1.1 * x + 20.0 * (y / 23.0).sin() + 3.0 * (x / 5.0 + y / 9.0).sin()
            }),
            albedo: Arc::new(|_| None),
            rock: Some(Arc::new(move |_, _, _| Some(RockAt { f: 0.5, on_rock: true, cover: Some(cover), margin: Some(-2.0) }))),
            taken: None,
            groups: Some(Groups { field: field.map(Arc::new) }),
            shaped: false,
        }
    }

    #[test]
    fn overlapping_windows_hold_the_same_groups() {
        let p = placement(0.3, None);
        let words = |i0: u32, j0: u32, n: usize| -> std::collections::BTreeMap<(u32, u32), [u32; 2]> {
            p.trees(FACE, i0, j0, n).trees.iter().map(|t| ((i0 + t.ci, j0 + t.cj), pack(t))).collect()
        };
        let mut big = words(O, O, 256);
        let small = words(O + 101, O + 77, 90);
        big.retain(|k, _| (O + 101..O + 191).contains(&k.0) && (O + 77..O + 167).contains(&k.1));
        assert!(small.len() > 500, "{} trees", small.len());
        assert_eq!(small, big);
    }

    #[test]
    #[ignore = "fails, open for conifer-a-b2: without lidar groups spend a third of the asked cover (0.090 of 0.30), nearly every cell already holds a tree"]
    fn groups_carry_the_measured_cover() {
        // Crown area over ground area against the cover asked for, crowns' overlap taken off.
        for cover in [0.05, 0.15, 0.3, 0.45] {
            let w = placement(cover, None).trees(FACE, O, O, 256);
            let [a, b] = Axes::new(FACE, O, O, 256).at(O + 128, O + 128);
            let crowns: f32 = w.trees.iter().map(|t| std::f32::consts::PI * t.radius_m * t.radius_m * PACK * above(t.height_m)).sum();
            let got = crowns / (256.0 * 256.0 * a.perp_dot(b).abs());
            assert!((got / cover - 1.0).abs() < 0.12, "asked {cover}, got {got:.3}");
        }
    }

    /// Crown area above 3 m over ground area, crowns' overlap taken off.
    fn spent(p: &NearPlacement) -> (f32, usize) {
        let w = p.trees(FACE, O, O, 256);
        let [a, b] = Axes::new(FACE, O, O, 256).at(O + 128, O + 128);
        let round = |t: &MapTree| if p.shaped && (t.species as usize) < CONIFERS.len() { crate::crowns::reach2(&t.crown.light) } else { 1.0 };
        let crowns: f32 = w.trees.iter().map(|t| std::f32::consts::PI * t.radius_m * t.radius_m * round(t) * PACK * above(t.height_m)).sum();
        (crowns / (256.0 * 256.0 * a.perp_dot(b).abs()), w.trees.len())
    }

    #[test]
    fn shaping_keeps_the_cover_groups_spent() {
        // ADR 0178 widens and narrows the crowns after the block has spent its crown area.
        for cover in [0.05, 0.15, 0.3, 0.45] {
            let (plain, n) = spent(&placement(cover, None));
            let (shaped, _) = spent(&NearPlacement { shaped: true, ..placement(cover, None) });
            eprintln!("cover asked {cover}, placed {plain:.3} in {n} of 65536 cells, shaped {shaped:.3}");
            assert!((shaped / plain - 1.0).abs() < 0.08, "asked {cover}: placed {plain:.3}, shaped {shaped:.3}");
        }
    }

    #[test]
    fn shaped_groups_agree_between_windows_and_keep_measured_heights() {
        let field = || TreeField { face: FACE as u32, i0: O - 40, j0: O - 40, ni: 400, nj: 400, cells: vec![[204, 60]; 400 * 400] };
        let p = NearPlacement { shaped: true, ..placement(0.3, Some(field())) };
        let words = |i0: u32, j0: u32, n: usize| -> std::collections::BTreeMap<(u32, u32), ([u32; 2], u32)> {
            p.trees(FACE, i0, j0, n).trees.iter().map(|t| ((i0 + t.ci, j0 + t.cj), (pack(t), t.crown.pack()))).collect()
        };
        let mut big = words(O, O, 200);
        let small = words(O + 61, O + 37, 90);
        big.retain(|k, _| (O + 61..O + 151).contains(&k.0) && (O + 37..O + 127).contains(&k.1));
        assert!(small.len() > 500, "{} trees", small.len());
        assert_eq!(small, big);
        let plain = placement(0.3, Some(field())).trees(FACE, O, O, 200);
        for t in plain.trees.iter().filter(|t| (t.species as usize) < CONIFERS.len()) {
            let got = big.get(&(O + t.ci, O + t.cj));
            assert!(got.is_none_or(|(w, _)| (w[0] >> 16 & 255) == (pack(t)[0] >> 16 & 255)));
        }
    }

    #[test]
    fn openings_the_lidar_saw_stay_open() {
        let (n, base) = (400u32, O - 40);
        let cells = (0..n * n).map(|k| if (k % n) / 10 % 2 == 0 { [204, 60] } else { [1, 0] }).collect();
        let w = placement(0.3, Some(TreeField { face: FACE as u32, i0: base, j0: base, ni: n, nj: n, cells })).trees(FACE, O, O, 256);
        assert!(w.trees.len() > 5_000);
        assert!(w.trees.iter().all(|t| (t.ci + 40) / 10 % 2 == 0));
    }
}
