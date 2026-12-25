//! Contract: at each s        let inside = |p: DVec3| {
            let (f, i, j) = key(p);

        };
        plants.retain(|p| inside(p.base));ot one layer owns the large plant (`docs/research/plant-ownership.md` has
//! the rules as a table). These tests wire conifers, broadleaf trees, shrubs, lake willows, marsh
//! and loose blocks as `apps/stw/src/engine.rs` does and look at what stands there, in a made-up
//! landscape that needs no data and, where the data is present, at five real places.
//!
//! `STW_PLACEMENT_REPORT=1` prints the numbers of every place.

use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

use glam::{DVec2, DVec3};
use stw_ecology::field::W_WATER;
use stw_ecology::pages::PageSet;
use stw_ecology::{CommunityField, communities};
use stw_planet_shape::{ecef_to_geodetic, finest_to_normal, geodetic_from_normal, geodetic_to_ecef, normal_from_geodetic, normal_to_key};
use stw_shrubs::{ShrubCover, Site, near::NearPlacement as Shrubs};
use stw_terrain_micro::talus::{CLASSES, Talus, size_class, tile_level};
use stw_trees_broadleaf::place::{Tree, place};
use stw_trees_broadleaf::shore::{LakeLevelFn, willows};
use stw_trees_broadleaf::species::{GAMBEL_OAK, SPECIES, community_species};
use stw_trees_conifer_stand::map::{RockAt, RockFn};
use stw_trees_conifer_stand::near::{CONIFERS, NearPlacement as Conifers, SNAG};
use stw_trees_conifer_stand::pass::{forms_table, seeds, stand_forms};

/// Lidar cells (level 18, 38 m) per side of a place.
const SIDE: u32 = 9;
const SHRUBS_SLANG: &str = include_str!("../../../shrubs/shaders/shrubs.slang");
const ENGINE_RS: &str = include_str!("../../../../apps/stw/src/engine.rs");

type Height = Arc<dyn Fn(f64, f64) -> f64 + Send + Sync>;

struct World {
    conifers: Conifers,
    shrubs: Shrubs,
    broadleaf: CommunityField,
    /// The broadleaf trees' ground: NaN where no tree may root.
    ground: Height,
    lakes: Option<LakeLevelFn>,
    talus: Option<Talus>,
    marsh: Option<Arc<dyn Fn(DVec3) -> f32 + Send + Sync>>,
    places: Vec<(&'static str, f64, f64)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Kind {
    Conifer,
    Broadleaf,
    Willow,
    Shrub,
}

#[derive(Clone, Copy, Debug)]
struct Plant {
    kind: Kind,
    base: DVec3,
    /// Trunk and crown radius (m).
    trunk: f32,
    crown: f32,
}

/// The plants of one place, the window's first level-18 cell and its face.
struct Stand {
    plants: Vec<Plant>,
    face: u32,
    c0: [u32; 2],
    centre: DVec3,
    oaks: Vec<DVec3>,
}

fn key(p: DVec3) -> (u32, u32, u32) {
    let (la, lo, _) = ecef_to_geodetic(p);
    let (k, _) = normal_to_key(normal_from_geodetic(la, lo), 32);
    (k.face as u32, k.i, k.j)
}

fn broad(t: &Tree, kind: Kind) -> Plant {
    let s = &SPECIES[t.species as usize];
    Plant { kind, base: t.base, trunk: 0.5 * s.dbh_over_h * t.height_m, crown: 0.5 * s.crown_w_over_h * t.height_m }
}

impl World {
    fn stand(&self, lat: f64, lon: f64) -> Stand {
        let (la, lo) = (lat.to_radians(), lon.to_radians());
        let (k, _) = normal_to_key(normal_from_geodetic(la, lo), 18);
        let c0 = [k.i - SIDE / 2, k.j - SIDE / 2];
        let mid = |c: u32| ((c as u64) << 14) + (1 << 13);
        let (la, lo) = geodetic_from_normal(finest_to_normal(k.face, mid(k.i), mid(k.j)));
        let (lat, lon) = (la.to_degrees(), lo.to_degrees());
        let centre = geodetic_to_ecef(la, lo, (self.shrubs.height)(lat, lon));
        let reach = 38.0 * SIDE as f64 * 0.78;
        let mut plants = Vec::new();
        for (base, t) in self.conifers.trees_around(lat, lon, reach) {
            let sp = CONIFERS.get(t.species as usize).unwrap_or(&SNAG);
            plants.push(Plant { kind: Kind::Conifer, base, trunk: 0.5 * sp.dbh_over_h * t.height_m, crown: t.radius_m });
        }
        // `leave(GAMBEL_OAK)`: the app's filter, trees-broadleaf pass.rs
        let trees = place(&self.broadleaf, lat, lon, reach, &|a: f64, b: f64| (self.ground)(a, b));
        plants.extend(trees.iter().filter(|t| t.species != GAMBEL_OAK).map(|t| broad(t, Kind::Broadleaf)));
        if let Some(level) = &self.lakes {
            plants.extend(willows(lat, lon, reach, &*self.ground, level).iter().map(|t| broad(t, Kind::Willow)));
        }
        for (base, s, _) in self.shrubs.place(centre, reach) {
            plants.push(Plant { kind: Kind::Shrub, base, trunk: 0.06, crown: s.up_r[3] });
        }
        let inside = |p: DVec3| {
            let (f, i, j) = key(p);
            f == k.face as u32 && (c0[0]..c0[0] + SIDE).contains(&(i >> 14)) && (c0[1]..c0[1] + SIDE).contains(&(j >> 14))
        };
        plants.retain(|p| inside(p.base));
        let oaks = trees.iter().filter(|t| t.species == GAMBEL_OAK && inside(t.base)).map(|t| t.base).collect();
        Stand { plants, face: k.face as u32, c0, centre, oaks }
    }

    fn rock(&self, p: DVec3) -> Option<RockAt> {
        let (f, i, j) = key(p);
        self.conifers.rock.as_ref().and_then(|r| r(f, i, j))
    }

    /// What `shrubs` draws at a point (`near.rs`, `Site::of`).
    fn site(&self, p: DVec3) -> Option<Site> {
        let (face, i, j) = key(p);
        let h = ecef_to_geodetic(p).2 as f32;
        let wd = self.shrubs.field.state_word(face, i, j, 20);
        let (id0, id1) = (wd & 1023, (wd >> 10) & 1023);
        if id0 >= W_WATER {
            return None;
        }
        static FORMS: OnceLock<Vec<[f32; 4]>> = OnceLock::new();
        let forms = FORMS.get_or_init(stw_shrubs::forms_table);
        let f0 = forms[id0 as usize * stw_shrubs::FORM_STRIDE];
        let f1 = if id1 < W_WATER { forms[id1 as usize * stw_shrubs::FORM_STRIDE] } else { f0 };
        Site::of([f0, f1], ((wd >> 20) & 255) as f32 / 255.0, self.shrubs.cover.cell(face, i >> 14, j >> 14), h)
    }
}

/// Counts of one place.
#[derive(Default, Debug)]
struct Report {
    count: std::collections::BTreeMap<Kind, usize>,
    /// Pairs of trunks that stand inside each other.
    pairs: std::collections::BTreeMap<(Kind, Kind), usize>,
    /// Lidar cells measured with at least 30% woody cover, and those where all layers together
    /// draw less than a third of it: near, and by the far rules.
    woody: usize,
    bare_near: Vec<(u32, u32)>,
    bare_far: Vec<(u32, u32)>,
    /// Rest class 1 cells, and the shrubs `near.rs` plants there.
    rock1: usize,
    shrubs_on_rock1: usize,
    /// Shrubs and conifers in the conifers' groves.
    shrubs_in_groves: usize,
    /// Conifers whose trunk is on ground the shrubs own, off rock.
    conifers_on_shrubs: usize,
    /// Oaks trees-broadleaf leaves to the shrubs, and those where the shrubs draw nothing although
    /// the lidar saw woody plants or never looked.
    oaks_left: usize,
    oaks_lost: usize,
    in_block: std::collections::BTreeMap<Kind, usize>,
    blocks: usize,
    in_marsh: std::collections::BTreeMap<Kind, usize>,
}

/// Distance over the ground between two bases.
fn apart(a: DVec3, b: DVec3) -> f64 {
    let d = a - b;
    let up = a.normalize();
    (d - up * d.dot(up)).length()
}

fn grid(plants: &[Plant], cell: f64) -> HashMap<[i64; 3], Vec<usize>> {
    let mut g: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    for (k, p) in plants.iter().enumerate() {
        g.entry((p.base / cell).floor().to_array().map(|v| v as i64)).or_default().push(k);
    }
    g
}

/// Boolean cover of crowns with this summed area on a cell.
fn cover_of(area: f32, cell: f32) -> f32 {
    1.0 - (-area / cell).exp()
}

fn report(w: &World, st: &Stand) -> Report {
    let mut r = Report::default();
    let far_skips_rock1 = SHRUBS_SLANG.contains("skip = rm.stand_on_rock") && !SHRUBS_SLANG.contains("rock_scrub(");
    for p in &st.plants {
        *r.count.entry(p.kind).or_default() += 1;
    }
    let g = grid(&st.plants, 2.0);
    for (k, p) in st.plants.iter().enumerate() {
        let c = (p.base / 2.0).floor().to_array().map(|v| v as i64);
        for n in 0..27 {
            let q = [c[0] + n % 3 - 1, c[1] + (n / 3) % 3 - 1, c[2] + n / 9 - 1];
            for &m in g.get(&q).into_iter().flatten().filter(|&&m| m > k) {
                let o = &st.plants[m];
                if apart(p.base, o.base) < (p.trunk + o.trunk) as f64 {
                    *r.pairs.entry((p.kind.min(o.kind), p.kind.max(o.kind))).or_default() += 1;
                }
            }
        }
        if p.kind == Kind::Conifer && w.shrubs.cover.owns(p.base) && !w.rock(p.base).is_some_and(|r| r.on_rock) {
            r.conifers_on_shrubs += 1;
        }
        if let Some(m) = &w.marsh {
            if m(p.base) > 0.5 {
                *r.in_marsh.entry(p.kind).or_default() += 1;
            }
        }
    }
    r.oaks_left = st.oaks.len();
    for &o in &st.oaks {
        let (f, i, j) = key(o);
        let woody = w.shrubs.cover.cell(f, i >> 14, j >> 14).is_none_or(|c| c[0] + c[1] + c[2] > 0.1);
        r.oaks_lost += (woody && w.site(o).is_none()) as usize;
    }
    let on1: HashMap<(u32, u32), bool> = (0..SIDE * SIDE)
        .map(|k| {
            let c = (st.c0[0] + k % SIDE, st.c0[1] + k / SIDE);
            let mid = |c: u32| (c << 14) + (1 << 13);
            (c, w.conifers.rock.as_ref().and_then(|f| f(st.face, mid(c.0), mid(c.1))).is_some_and(|r| r.on_rock))
        })
        .collect();
    r.rock1 = on1.values().filter(|v| **v).count();
    let mut area: HashMap<(u32, u32), [f32; 2]> = HashMap::new();
    for p in &st.plants {
        let (_, i, j) = key(p.base);
        let c = (i >> 14, j >> 14);
        let a = std::f32::consts::PI * p.crown * p.crown;
        let e = area.entry(c).or_default();
        e[0] += a;
        let shrub = p.kind == Kind::Shrub;
        if !(shrub && on1[&c] && far_skips_rock1) {
            e[1] += a;
        }
        r.shrubs_on_rock1 += (shrub && on1[&c]) as usize;
        r.shrubs_in_groves += (shrub && w.shrubs.cover.cell(st.face, c.0, c.1).is_some() && !w.shrubs.cover.owns(p.base)) as usize;
    }
    let (dx, dy, _) = stw_planet_shape::cell_metrics(stw_planet_shape::CellKey::new(st.face as u8, 18, st.c0[0], st.c0[1]));
    for (c, _) in on1.iter() {
        let Some([low, mid, tall, _]) = w.shrubs.cover.cell(st.face, c.0, c.1) else { continue };
        let lidar = (low + mid + tall).min(1.0);
        if lidar < 0.3 {
            continue;
        }
        r.woody += 1;
        let a = area.get(c).copied().unwrap_or_default().map(|a| cover_of(a, (dx * dy) as f32));
        let cell = (c.0 - st.c0[0], c.1 - st.c0[1]);
        if a[0] < lidar / 3.0 {
            r.bare_near.push(cell);
        }
        if a[1] < lidar / 3.0 {
            r.bare_far.push(cell);
        }
    }
    if let Some(t) = &w.talus {
        blocks(t, st, &mut r);
    }
    r
}

/// Trunks inside loose blocks of 0.6 m and more.
fn blocks(t: &Talus, st: &Stand, r: &mut Report) {
    let g = grid(&st.plants, 4.0);
    for layer in (0..stw_terrain_micro::talus::LAYERS as u8).filter(|&l| size_class(l) >= 5 && size_class(l) < CLASSES as u8) {
        let sh = 32 - tile_level(layer);
        let tiles = |c: u32| ((c as u64) << 14 >> sh) as u32..=((((c + SIDE) as u64) << 14) - 1 >> sh) as u32;
        for tj in tiles(st.c0[1]) {
            for ti in tiles(st.c0[0]) {
                for b in t.tile((layer, st.face as u8, ti, tj)).iter() {
                    if (b.centre - st.centre).length() > 300.0 {
                        continue;
                    }
                    r.blocks += 1;
                    let c = (b.centre / 4.0).floor().to_array().map(|v| v as i64);
                    for n in 0..125 {
                        let q = [c[0] + n % 5 - 2, c[1] + (n / 5) % 5 - 2, c[2] + n / 25 - 2];
                        for &k in g.get(&q).into_iter().flatten() {
                            let p = &st.plants[k];
                            // the root collar, a hand above the ground, inside the block's ellipsoid
                            let d = b.axes.transpose() * (p.base + st.centre.normalize() * 0.1 - b.centre);
                            if (d / b.half).length_squared() < 0.8 {
                                *r.in_block.entry(p.kind).or_default() += 1;
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// A made-up landscape: every community beside every other, every lidar mix, rock beside soil.

fn community(name: &str) -> u32 {
    communities().iter().find(|c| !c.nonvegetated && c.name.contains(name)).unwrap_or_else(|| panic!("no community {name}")).id as u32
}

/// A level-18 cell near vv014's foot.
const MADE: (f64, f64) = (40.6668, -111.7864);

fn made_up() -> &'static World {
    static W: OnceLock<World> = OnceLock::new();
    W.get_or_init(|| {
        let (k, _) = normal_to_key(normal_from_geodetic(MADE.0.to_radians(), MADE.1.to_radians()), 18);
        let names = ["Mesic Montane Mixed Conifer", "Aspen-Mixed Conifer", "Gambel Oak", "Montane Riparian", "Spruce-Fir", "Bigtooth Maple"];
        let ids = names.map(community);
        let word = move |i18: u32, j18: u32| {
            let id = ids[((i18 / 2 + 3 * (j18 / 2)) % 6) as usize];
            stw_ecology::field::pack_state(id, id, 255)
        };
        let field = || CommunityField {
            state: [18u8, 19, 20, 21]
                .map(|level| {
                    let s = level as u32 - 18;
                    let (lo, hi) = (|c: u32| ((c - 2 * SIDE) << s) / 64, |c: u32| ((c + 2 * SIDE) << s) / 64);
                    let keys: Vec<_> = (lo(k.i)..=hi(k.i)).flat_map(|i| (lo(k.j)..=hi(k.j)).map(move |j| (k.face as u32, i, j))).collect();
                    let data = keys.iter().flat_map(|&(_, pi, pj)| (0..64 * 64).map(move |c| word((pi * 64 + c % 64) >> s, (pj * 64 + c / 64) >> s))).collect();
                    (level, PageSet { level, words: 1, keys, data })
                })
                .into(),
            cover: Default::default(),
            cover_table: Vec::new(),
        };
        let (ci0, cj0, n) = (k.i - 32, k.j - 32, 64);
        let mixes = [[0.30f32, 0.30, 0.05], [0.10, 0.20, 0.35], [0.45, 0.10, 0.0], [0.05, 0.10, 0.60], [0.02, 0.02, 0.0]];
        let texel = move |c: u32| {
            let (i, j) = (ci0 + c % n, cj0 + c / n);
            let m = mixes[((i + 2 * (j / 2)) % 5) as usize].map(|v| (v * 255.0).round() as u32);
            m[0] | m[1] << 8 | m[2] << 16 | (128 + 30) << 24
        };
        let cover = move || ShrubCover { face: k.face as u32, ci0, cj0, ni: n, nj: n, texels: (0..n * n).map(texel).collect() };
        // Draws every 90 m on a slope that climbs from 1,850 m.
        let height: Height = Arc::new(move |lat, lon| {
            let (x, y) = ((lon - MADE.1) * 84_400.0, (lat - MADE.0) * 111_050.0);
            1_950.0 + 0.45 * x + 9.0 * (y / 14.3).sin() + 1.5 * (x / 4.1 + y / 6.3).sin()
        });
        let h = height.clone();
        let rock: RockFn = Arc::new(move |_, i, j| {
            let (ci, cj) = (i >> 14, j >> 14);
            let c = cover().cell(k.face as u32, ci, cj)?;
            let on_rock = (ci / 3 + cj / 3) % 3 == 0;
            Some(RockAt { f: if on_rock { 0.4 } else { 0.0 }, on_rock, cover: on_rock.then_some(c[1] + c[2]), margin: Some(-2.0) })
        });
        let owner = cover();
        let (octaves, crown_seed) = seeds();
        World {
            conifers: Conifers {
                field: Arc::new(field()),
                forms: forms_table(&|n| community_species(n).is_some(), &[], 173.0, true),
                octaves,
                crown_seed,
                height_key: Arc::new(move |f, i, j| {
                    let (la, lo) = geodetic_from_normal(finest_to_normal(f, i, j));
                    h(la.to_degrees(), lo.to_degrees())
                }),
                albedo: Arc::new(|_| None),
                rock: Some(rock),
                taken: Some(Arc::new(move |p| owner.owns(p))),
            },
            shrubs: Shrubs::new(cover(), Arc::new(field()), height.clone()),
            broadleaf: field(),
            ground: height,
            lakes: None,
            talus: None,
            marsh: None,
            places: vec![("made up", MADE.0, MADE.1), ("made up, 340 m north", MADE.0 + 0.0031, MADE.1), ("made up, 340 m east", MADE.0, MADE.1 + 0.0040), ("made up, uphill", MADE.0 + 0.0031, MADE.1 + 0.0040)],
        }
    })
}

// ---------------------------------------------------------------------------------------------
// Real places, wired as in `Engine::new`.

/// `rock_at` of `apps/stw/src/engine.rs`.
fn rock_at(f: &stw_geology::RockField, face: u32, i: u32, j: u32) -> Option<RockAt> {
    let level = (12..=18usize).rev().find(|&l| f.word(l, face, i >> (32 - l), j >> (32 - l)).is_some())?;
    let sh = 32 - level;
    let c = stw_geology::decode(f.word(level, face, i >> sh, j >> sh)?);
    let margin = c.mask.and_then(|m| {
        let l = f.levels[level].as_ref()?;
        let slot = l.slots[(((j >> sh) / 64 - l.pj0) * l.npi + ((i >> sh) / 64 - l.pi0)) as usize];
        let base = f.mask_base[slot as usize];
        let (x, y) = ((i >> (sh - 4)) & 15, (j >> (sh - 4)) & 15);
        let k = y * 16 + x;
        let word = f.masks.get(base as usize + m as usize * stw_geology::MASK_WORDS + (k >> 3) as usize).filter(|_| base != u32::MAX)?;
        Some((((word >> ((k & 7) * 4)) & 15) as f32 - 7.5) * 2.0)
    });
    Some(RockAt { f: c.f, on_rock: c.stand_on_rock, cover: f.cover(level, face, i >> sh, j >> sh), margin })
}

fn june(index: &serde_json::Value) -> (Vec<stw_trees_conifer_stand::JuneCommunity>, f32) {
    let rows = index["metrics"]["community_june_hls"].as_array().cloned().unwrap_or_default();
    let f = |v: &serde_json::Value| v.as_f64().map(|x| x as f32);
    let list = rows
        .iter()
        .filter_map(|r| {
            Some(stw_trees_conifer_stand::JuneCommunity {
                id: r["id"].as_u64()? as u16,
                ndvi_p50: f(&r["ndvi_p10_p50_p90"][1])?,
                median_rgb: [f(&r["median_rgb"][0])?, f(&r["median_rgb"][1])?, f(&r["median_rgb"][2])?],
            })
        })
        .collect();
    (list, index["centre_doy"].as_f64().unwrap_or(274.0) as f32)
}

fn open() -> Result<World, String> {
    let terrain = Arc::new(stw_terrain::Terrain::open_default()?);
    let eco = CommunityField::default_dir();
    let load = |n: &str| CommunityField::load(&eco.join(n)).map_err(|e| format!("ecology {n}: {e}"));
    let forest = Arc::new(load("wasatch")?);
    let cover = || ShrubCover::open(&ShrubCover::default_dir());
    let rock = Arc::new(stw_geology::RockField::open(&stw_geology::RockField::default_dir())?);
    let (dir, _, _) = stw_terrain::albedo::AlbedoStore::dir_for_day(173).ok_or("no June albedo")?;
    let pages = stw_terrain::albedo::AlbedoStore::open(&dir)?;
    let (table, day) = june(&pages.index);
    let rivers = stw_water_rivers::Rivers::open(&stw_water_rivers::default_dir());
    let wet = rivers.ok().map(|mut r| {
        let plane = r.plane_axes();
        let g = |e: f64, n: f64| {
            let (lat, lon) = plane.geodetic(e, n);
            terrain.height_at(lat, lon, 20).0
        };
        r.naturalize(&g);
        let f = Arc::new(stw_wetland::field::WetField::build(&r, &g));
        (f, plane)
    });
    let owner = cover()?;
    let (octaves, crown_seed) = seeds();
    let (t1, t2, t3, t4) = (terrain.clone(), terrain.clone(), terrain.clone(), terrain);
    let (r1, r2) = (rock.clone(), rock);
    let mut places = vec![
        ("Olympus foot, clearing of vv014", 40.66680, -111.78637),
        ("Olympus foot, trees-on-rock border", 40.6560, -111.7900),
        ("Mill Creek draw", 40.6890, -111.7700),
        ("Lake Blanche", 40.606146, -111.692602),
        ("Mill Creek on the valley floor", 40.6935, -111.8588),
    ];
    // the closest dense marsh to the home view
    if let Some((f, plane)) = &wet {
        let home = plane.project(geodetic_to_ecef(40.7012f64.to_radians(), (-111.8588f64).to_radians(), 1_300.0));
        let t = stw_wetland::field::TILE_M;
        let best = f.slots.iter().enumerate().filter(|(_, s)| **s > 0 && f.peak[**s as usize - 1] > 0.8).map(|(k, _)| ((f.i0 as f64 + (k % f.cols) as f64 + 0.5) * t, (f.j0 as f64 + (k / f.cols) as f64 + 0.5) * t));
        if let Some((e, n)) = best.min_by(|a, b| (a.0 - home.0).hypot(a.1 - home.1).total_cmp(&(b.0 - home.0).hypot(b.1 - home.1))) {
            let (la, lo) = plane.geodetic(e, n);
            places.push(("marsh on the Jordan", la, lo));
        }
    }
    let marsh = wet.clone().map(|(f, plane)| {
        Arc::new(move |p: DVec3| {
            let (e, n) = plane.project(p);
            f.at(e, n).map_or(0.0, |w| w.marsh)
        }) as Arc<dyn Fn(DVec3) -> f32 + Send + Sync>
    });
    Ok(World {
        conifers: Conifers {
            field: forest.clone(),
            forms: forms_table(&|n| community_species(n).is_some(), &table, day, true),
            octaves,
            crown_seed,
            height_key: Arc::new(move |f, i, j| t1.height_at_key(f, i, j, DVec2::ZERO, 22).0),
            albedo: Arc::new(move |n| pages.at_normal(n, 32).and_then(|(rgb, land)| (land > 0.0).then_some(rgb))),
            rock: Some(Arc::new(move |f, i, j| rock_at(&r1, f, i, j))),
            taken: Some(Arc::new(move |p| owner.owns(p))),
        },
        shrubs: Shrubs::new(cover()?, forest, Arc::new(move |la, lo| t2.height_at(la, lo, 22).0)),
        broadleaf: load("valley")?,
        ground: Arc::new(move |la, lo| {
            let h = t3.height_at(la, lo, 22).0;
            let wet = wet.as_ref().is_some_and(|(f, plane)| {
                let (e, n) = plane.project(geodetic_to_ecef(la.to_radians(), lo.to_radians(), h));
                f.at(e, n).is_some_and(|w| w.sd < 1.5 || w.still < 0.5)
            });
            if wet { f64::NAN } else { h }
        }),
        lakes: stw_water_lakes::Region::open(&stw_water_lakes::default_dir().join("m06"))
            .or_else(|_| stw_water_lakes::Region::open(&stw_water_lakes::default_dir().join("m01")))
            .ok()
            .map(|r| Arc::new(move |la: f64, lo: f64| r.texel(la, lo).and_then(|(x, y)| r.body(r.body[y * r.cols + x])).map(|b| b.surface_h(la, lo, 6))) as LakeLevelFn),
        talus: Some(Talus::new(Arc::new(move |f, i, j, l| t4.height_at_key(f, i, j, DVec2::ZERO, l)), Arc::new(move |f, i, j| r2.share_at(f, i, j)))),
        marsh,
        places,
    })
}

/// The real places, or `None` with a line on stderr where the data is missing.
fn real() -> Option<&'static World> {
    static W: OnceLock<Option<World>> = OnceLock::new();
    W.get_or_init(|| open().map_err(|e| eprintln!("placement: real places SKIPPED, the made-up landscape still runs: {e}")).ok()).as_ref()
}

/// Every place's stand and report, computed once.
fn all() -> &'static [(&'static str, bool, Stand, Report)] {
    static R: OnceLock<Vec<(&'static str, bool, Stand, Report)>> = OnceLock::new();
    R.get_or_init(|| {
        let jobs: Vec<_> = [(made_up(), false)].into_iter().chain(real().map(|w| (w, true))).flat_map(|(w, r)| w.places.iter().map(move |p| (w, r, *p))).collect();
        std::thread::scope(|s| {
            let runs: Vec<_> = jobs
                .into_iter()
                .map(|(w, r, (name, lat, lon))| {
                    s.spawn(move || {
                        let t0 = std::time::Instant::now();
                        let st = w.stand(lat, lon);
                        let t1 = t0.elapsed().as_secs_f64();
                        let rep = report(w, &st);
                        if std::env::var_os("STW_PLACEMENT_REPORT").is_some() {
                            eprintln!("== {name} ({lat:.5}, {lon:.5}) {:.1} + {:.1} s\n{rep:?}", t1, t0.elapsed().as_secs_f64() - t1);
                        }
                        (name, r, st, rep)
                    })
                })
                .collect();
            runs.into_iter().map(|t| t.join().unwrap()).collect()
        })
    })
}

/// Places that break a rule, for the message.
fn faults(f: impl Fn(&World, &Stand, &Report) -> Option<String>) -> Vec<String> {
    all().iter().filter_map(|(name, is_real, st, r)| f(if *is_real { real().unwrap() } else { made_up() }, st, r).map(|t| format!("{name}: {t}"))).collect()
}

fn none(list: Vec<String>, rule: &str) {
    assert!(list.is_empty(), "{rule}\n{}", list.join("\n"));
}

fn n<K: Ord>(m: &std::collections::BTreeMap<K, usize>, k: K) -> usize {
    m.get(&k).copied().unwrap_or(0)
}

/// The landscape must hold what the rules are about, or the tests below prove nothing.
#[test]
fn the_places_hold_every_kind_of_plant() {
    let r = |name: &str| all().iter().find(|p| p.0 == name).map(|p| &p.3);
    let m = r("made up").unwrap();
    assert!(n(&m.count, Kind::Conifer) > 500 && n(&m.count, Kind::Broadleaf) > 100 && n(&m.count, Kind::Shrub) > 5_000 && m.rock1 > 9 && m.shrubs_in_groves > 0 && m.oaks_left > 20, "{m:?}");
    if real().is_some() {
        assert!(n(&r("Lake Blanche").unwrap().count, Kind::Willow) > 50);
        assert!(r("Mill Creek draw").unwrap().rock1 > 5 && r("Mill Creek draw").unwrap().blocks > 100);
    }
}

/// Trees (not bushes): at most one in 200 shares its trunk with another tree. Each layer places
/// blind to the others, so a few do.
#[test]
fn hardly_any_tree_stands_in_another() {
    none(
        faults(|_, _, r| {
            let trees: usize = [Kind::Conifer, Kind::Broadleaf, Kind::Willow].iter().map(|&k| n(&r.count, k)).sum();
            let pairs: usize = r.pairs.iter().filter(|(k, _)| k.1 != Kind::Shrub).map(|p| p.1).sum();
            (pairs * 200 > trees.max(200)).then(|| format!("{pairs} pairs in {trees} trees"))
        }),
        "trunks inside each other",
    );
}

#[test]
#[ignore = "bug: near.rs does not ask the tree map, so 1 to 3 % of the conifers have an oak stem in the trunk (noted to shrubs)"]
fn no_trunk_inside_another() {
    none(faults(|_, _, r| (!r.pairs.is_empty()).then(|| format!("{:?}", r.pairs))), "trunks inside each other");
}

#[test]
#[ignore = "bug: no plant layer asks for the loose blocks (talus.rs), noted to conifer-a and boulders"]
fn no_trunk_in_a_block() {
    none(faults(|_, _, r| (!r.in_block.is_empty()).then(|| format!("{:?} of {:?}, {} blocks", r.in_block, r.count, r.blocks))), "trunks inside blocks of 0.6 m and more");
}

/// Conifers leave the shrubs' ground, except on rock. The rule is asked at the cell's centre, up
/// to 3 m from the trunk, so a few stand just over the border.
#[test]
fn conifers_leave_the_shrubs_ground() {
    none(
        faults(|_, _, r| (r.conifers_on_shrubs * 10 > n(&r.count, Kind::Conifer).max(50)).then(|| format!("{} of {}", r.conifers_on_shrubs, n(&r.count, Kind::Conifer)))),
        "conifers in the thickets",
    );
}

/// Where the lidar saw at least 30 % woody cover, the layers together draw a third of it.
#[test]
fn no_real_hole_near() {
    none(faults(|w, _, r| (!std::ptr::eq(w, made_up()) && !r.bare_near.is_empty()).then(|| format!("{} of {} cells: {:?}", r.bare_near.len(), r.woody, r.bare_near))), "nobody plants here");
}

#[test]
#[ignore = "bug: tall trees outside needle and thicket communities: the shrubs step back for a grove that the tree map fills with stragglers only (noted to conifer-a)"]
fn no_hole_near_in_any_community() {
    none(faults(|_, _, r| (!r.bare_near.is_empty()).then(|| format!("{} of {} cells: {:?}", r.bare_near.len(), r.woody, r.bare_near))), "nobody plants here");
}

/// The far shader's rule is read from shrubs.slang, so this passes once rock_scrub.slang (or
/// another far form of the bushes on rest class 1) is in.
#[test]
#[ignore = "bug: shrubs.slang skips rest class 1, near.rs plants there: bushes vanish past 160 m (conifer-a's rock_scrub.slang, cause-domes' fix)"]
fn no_hole_far() {
    none(faults(|_, _, r| (r.bare_far.len() > r.bare_near.len()).then(|| format!("{} of {} cells: {:?}", r.bare_far.len(), r.woody, r.bare_far))), "planted near, bare from afar");
}

/// Every oak trees-broadleaf leaves out must be ground where the shrubs draw.
#[test]
fn oaks_left_to_the_shrubs_are_drawn() {
    none(faults(|_, _, r| (r.oaks_lost > 0).then(|| format!("{} of {} oaks", r.oaks_lost, r.oaks_left))), "oaks nobody draws");
}

/// The same plants, whichever window, centre or order they are asked in, and in the tree map as
/// near the camera. (Broadleaf trees: trees-broadleaf/tests/place.rs on swarm/audit-broadleaf.)
#[test]
fn placement_does_not_depend_on_where_it_starts() {
    let bits = |p: DVec3| p.to_array().map(f64::to_bits);
    for w in [Some(made_up()), real()].into_iter().flatten() {
        for &(name, lat, lon) in &w.places {
            let at = |lat: f64, lon: f64| geodetic_to_ecef(lat.to_radians(), lon.to_radians(), (w.shrubs.height)(lat, lon));
            let c = at(lat, lon);
            let (lat2, lon2) = (lat + 0.0006, lon - 0.0007); // 90 m away
            let c2 = at(lat2, lon2);
            // shrubs, the second centre first
            let b = w.shrubs.place(c2, 170.0);
            let a = w.shrubs.place(c, 60.0);
            let all: HashMap<_, _> = b.iter().map(|(p, s, u)| (bits(*p), (bytemuck::bytes_of(s).to_vec(), u.to_bits()))).collect();
            for (p, s, u) in &a {
                assert_eq!(all.get(&bits(*p)), Some(&(bytemuck::bytes_of(s).to_vec(), u.to_bits())), "{name}: a shrub changed with the centre");
            }
            let inner = b.iter().filter(|(p, _, _)| apart(c, *p) < 55.0).count();
            assert!(a.iter().filter(|(p, _, _)| apart(c, *p) < 55.0).count() == inner, "{name}: a shrub is missing from one centre");
            // conifers: as instances, and in a window of the map that starts elsewhere
            let near = w.conifers.trees_around(lat, lon, 60.0);
            let (k, _) = normal_to_key(normal_from_geodetic(lat.to_radians(), lon.to_radians()), 21);
            let map = w.conifers.trees(k.face, k.i - 37, k.j - 51, 96);
            let cells: HashMap<(u32, u32), _> = map.trees.iter().map(|t| ((map.i0 + t.ci, map.j0 + t.cj), (t.species, t.variant, t.height_m.to_bits(), t.jit, t.hash))).collect();
            for (p, t) in &near {
                let (_, i, j) = key(*p);
                assert_eq!(cells.get(&(i >> 11, j >> 11)), Some(&(t.species, t.variant, t.height_m.to_bits(), t.jit, t.hash)), "{name}: a conifer differs between instance and map");
            }
            // lake willows
            if let Some(level) = &w.lakes {
                let (a, b) = (willows(lat, lon, 60.0, &*w.ground, level), willows(lat2, lon2, 170.0, &*w.ground, level));
                assert!(a.iter().all(|t| b.contains(t)), "{name}: a willow changed with the centre");
            }
        }
    }
}

/// The app wires the layers as this file does.
#[test]
fn the_app_wires_these_rules() {
    assert!(ENGINE_RS.contains("leave(stw_trees_broadleaf::species::GAMBEL_OAK)"), "shrubs own the oak");
    assert!(ENGINE_RS.contains(".owns(p)"), "conifers ask the shrubs");
}

/// Oak ground for the count above, and how much of the lidar box is grove ground of a community
/// without needles: there the shrubs step back and the tree map plants only stragglers.
#[test]
fn census() {
    let Some(w) = real() else { return };
    let c = &w.shrubs.cover;
    let forms = &w.conifers.forms;
    let (mut zone, mut tall, mut holes) = (0, 0, 0);
    let (mut oak, mut fir) = (0, 0);
    for k in 0..c.ni * c.nj {
        let (i, j) = (c.ci0 + k % c.ni, c.cj0 + k / c.ni);
        let Some([a, b, t, _]) = c.cell(c.face, i, j) else { continue };
        let mid = |c: u32| (c << 14) + (1 << 13);
        let (la, lo) = geodetic_from_normal(finest_to_normal(c.face as u8, mid(i) as u64, mid(j) as u64));
        let h = (w.shrubs.height)(la.to_degrees(), lo.to_degrees());
        let id = w.shrubs.field.state_word(c.face, mid(i), mid(j), 20) & 1023;
        fir += (id < W_WATER && communities()[id as usize].name.contains("Spruce-Fir")) as usize;
        if id >= W_WATER || !(1_650.0..2_300.0).contains(&h) {
            continue;
        }
        let name = &communities()[id as usize].name;
        zone += 1;
        oak += name.contains("Gambel Oak") as usize;
        let rock = w.conifers.rock.as_ref().and_then(|r| r(c.face, mid(i), mid(j))).is_some_and(|r| r.on_rock);
        if t < 0.3 || rock {
            continue;
        }
        tall += 1;
        let needle = forms[id as usize * stw_trees_conifer_stand::pass::FORM_STRIDE + 7][3] > 0.5;
        holes += (!needle && !stw_shrubs::draws_canopy(name) && a + b < 0.3) as usize;
    }
    eprintln!("census: {fir} spruce-fir cells of {} at any height; {zone} foothill cells, {oak} oak, {tall} with over 30% tall trees off rock, {holes} of those neither needle nor thicket and under 30% brush", c.ni * c.nj);
}

/// Needle communities whose far canopy stand.slang multiplies by 1 - row 7 y = 0.
fn without_far_canopy(forms: &[[f32; 4]]) -> Vec<&'static str> {
    let row = |id: u16| forms[id as usize * stw_trees_conifer_stand::pass::FORM_STRIDE + 7];
    communities().iter().filter(|c| !c.nonvegetated && row(c.id)[3] > 0.5 && row(c.id)[1] > 0.0).map(|c| c.name.as_str()).collect()
}

#[test]
fn far_stand_draws_every_needle_community() {
    let near = |n: &str| community_species(n).is_some();
    // The tree map's copy carries the instance group in that column: uploaded as it is, spruce-fir
    // forest had no canopy past the map.
    assert!(!without_far_canopy(&forms_table(&near, &[], 173.0, true)).is_empty());
    let left = without_far_canopy(&stand_forms(&near, &[], 173.0, true));
    assert!(left.is_empty(), "no canopy past the tree map: {left:?}");
}

/// Only that column of the communities' own rows changes: the table also holds the reference
/// shares behind the forms.
#[test]
fn stand_forms_changes_nothing_else() {
    let near = |n: &str| community_species(n).is_some();
    let (map, far) = (forms_table(&near, &[], 173.0, true), stand_forms(&near, &[], 173.0, true));
    assert_eq!(map.len(), far.len());
    let own: std::collections::HashSet<usize> = communities().iter().map(|c| c.id as usize * stw_trees_conifer_stand::pass::FORM_STRIDE + 7).collect();
    for (k, (a, b)) in map.iter().zip(&far).enumerate() {
        let want = if own.contains(&k) { [a[0], 0.0, a[2], a[3]] } else { *a };
        assert_eq!(want.map(f32::to_bits), b.map(f32::to_bits), "row {k}");
    }
}
