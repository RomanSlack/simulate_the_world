//! Contract: what stands on the ground stands on the ground terrain draws.
//!
//! Every reader of `Terrain::height_at` picks a vertex level. Next to the camera terrain draws
//! levels 24 to 32, from the finest page there is, so a reader at level 22 stands on a 2 m mean
//! of the ground: decimetres off on rough lidar ground, metres off where a page set adds finer
//! pages (ADR 0092). [`READERS`] repeats how each layer reads; [`the_list_of_levels_is_complete`]
//! fails when a layer starts to read at an in-between level that nobody looked at.
//!
//! `float`: height of the foot above the drawn surface less two pixels at that distance (m).
//! The limits come from what hides it: how far a stem runs on below its foot, or how deep a
//! stone is buried.
//!
//!   cargo test -p stw-terrain --test ground_contract -- --nocapture     (prints the table)

use std::path::{Path, PathBuf};

use glam::DVec2;
use stw_planet_shape::{finest_to_normal, normal_from_geodetic, normal_to_key};
use stw_procgen_core::LayerSeed;
use stw_terrain::height::{GENERATOR_VERSION, LAYER_ID, STAND_LEVEL, WORLD_SEED};
use stw_terrain::morph::{cell_len, face_x, morph_factor};
use stw_terrain::{PageStore, Terrain};

/// Pixels per radian over the target: 1080 lines, 60 degrees, 4 px.
const K: f64 = 233.8;
/// Two pixels, in radians.
const TWO_PX: f64 = 2.0 / 935.3;
const DISTANCES_M: [f64; 3] = [8.0, 40.0, 150.0];

/// The height terrain draws at (i, j) seen from `d` metres: the triangles of the selected level
/// with the vertices morphed, as `cs_generate` and `vs_main` do. The selection's incidence
/// factor (`select::incidence_factor`) is that of a level view, which draws the largest cells.
fn drawn(t: &Terrain, face: u8, i: u64, j: u64, d: f64) -> f64 {
    let (x, y) = (face_x(i), face_x(j));
    let g = (1.0 - cos_slope(t, face, i, j, 22).powi(2)).max(0.0).sqrt().max(0.25);
    let v = (9..32u8).find(|&v| cell_len(x, y, v as u32) * g / d <= 1.0 / K).unwrap_or(32);
    let h = |a: u64, b: u64, v: u8| t.height_at_key(face, a, b, DVec2::ZERO, v).0;
    let step = 1u64 << (32 - v);
    let m = morph_factor(d, x, y, v as u32, K);
    let vertex = |a: u64, b: u64| {
        let p = 2 * step;
        let (a0, b0) = (a / p * p, b / p * p);
        let (a1, b1) = (a0 + if a > a0 { p } else { 0 }, b0 + if b > b0 { p } else { 0 });
        h(a, b, v) * (1.0 - m) + m * 0.5 * (h(a0, b0, v - 1) + h(a1, b1, v - 1))
    };
    let (a, b) = (i / step * step, j / step * step);
    let (u, w) = ((i - a) as f64 / step as f64, (j - b) as f64 / step as f64);
    let (h00, h11) = (vertex(a, b), vertex(a + step, b + step));
    if u > w {
        let h10 = vertex(a + step, b);
        h00 + u * (h10 - h00) + w * (h11 - h10)
    } else {
        let h01 = vertex(a, b + step);
        h00 + w * (h01 - h00) + u * (h11 - h01)
    }
}

fn cos_slope(t: &Terrain, face: u8, i: u64, j: u64, level: u8) -> f64 {
    t.height_at_key(face, i, j, DVec2::ZERO, level).1.dot(finest_to_normal(face, i, j))
}

/// How a layer gets the height of a foot.
#[derive(Clone, Copy)]
enum How {
    /// `height_at` at the foot.
    Point(u8),
    /// Bilinear between nodes 2^shift finest units apart (`centred`: at cell centres), each
    /// `height_at` at the level.
    Grid { shift: u32, centred: bool, level: u8 },
}

impl How {
    fn height(self, t: &Terrain, face: u8, i: u64, j: u64) -> f64 {
        let h = |a: u64, b: u64, l: u8| t.height_at_key(face, a, b, DVec2::ZERO, l).0;
        match self {
            How::Point(l) => h(i, j, l),
            How::Grid { shift, centred, level } => {
                let s = 1u64 << shift;
                let o = if centred { s / 2 } else { 0 };
                let (a, b) = ((i - o) / s * s + o, (j - o) / s * s + o);
                let (u, w) = ((i - a) as f64 / s as f64, (j - b) as f64 / s as f64);
                (h(a, b, level) * (1.0 - u) + h(a + s, b, level) * u) * (1.0 - w) + (h(a, b + s, level) * (1.0 - u) + h(a + s, b + s, level) * u) * w
            }
        }
    }
}

struct Reader {
    name: &'static str,
    how: How,
    /// Steepest ground it stands on: cosine of the slope at level 22.
    min_cos: f64,
    /// Largest float (m) for 95 of 100 feet on measured ground, and what hides it.
    float_m: f64,
}

const READERS: [Reader; 7] = [
    // apps/stw surface.rs: the eye is 1.7 m up
    Reader { name: "camera", how: How::Point(32), min_cos: 0.0, float_m: 0.05 },
    // trees-broadleaf place.rs: `flare_roots` runs on 1.6 r + 0.16 m below the foot
    Reader { name: "broadleaf", how: How::Point(STAND_LEVEL), min_cos: 0.7, float_m: 0.05 },
    // trees-conifer shoots.rs: the stem starts 0.9 m below the foot
    Reader { name: "conifer", how: How::Point(STAND_LEVEL), min_cos: 0.6, float_m: 0.05 },
    // shrubs near.rs `NearPlacement::foot`, near.slang: stems start 0.12 m below the foot
    Reader { name: "shrub", how: How::Point(STAND_LEVEL), min_cos: 0.7, float_m: 0.05 },
    // grass lib.rs `build_anchor`, flowers place.rs `place`: a foot of thatch or 1.2 cm
    Reader { name: "grass, flower", how: How::Grid { shift: 8, centred: false, level: 26 }, min_cos: 0.79, float_m: 0.05 },
    // terrain-micro talus.rs `settle`: classes up to 0.6 m read level 25, blocks of 5 m level 22
    Reader { name: "stone", how: How::Point(25), min_cos: 0.63, float_m: 0.05 },
    Reader { name: "block of 5 m", how: How::Point(22), min_cos: 0.69, float_m: 0.20 },
];

struct Floats(Vec<f64>);
impl Floats {
    /// Worst float per point over the distances, sorted.
    fn of(t: &Terrain, r: &Reader, face: u8, pts: &[(u64, u64)]) -> Self {
        let mut v: Vec<f64> = pts
            .iter()
            .filter(|&&(i, j)| cos_slope(t, face, i, j, 22) >= r.min_cos)
            .map(|&(i, j)| {
                let foot = r.how.height(t, face, i, j);
                DISTANCES_M.iter().map(|&d| foot - drawn(t, face, i, j, d) - d * TWO_PX).fold(f64::MIN, f64::max)
            })
            .collect();
        v.sort_by(f64::total_cmp);
        Floats(v)
    }
    fn q(&self, p: f64) -> f64 {
        self.0[((self.0.len() - 1) as f64 * p) as usize]
    }
}

fn points(i: u64, j: u64, half: u64, n: usize) -> Vec<(u64, u64)> {
    let mut s = 0x9e37_79b9_7f4a_7c15u64;
    let mut r = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s % (2 * half)
    };
    (0..n).map(|_| (i - half + r(), j - half + r())).collect()
}

/// Real pages: `$STW_DATA/derived/terrain`, or the set in `STW_TERRAIN_PAGES`.
#[test]
fn feet_stand_on_the_real_ground() {
    let t = match Terrain::open_default() {
        Ok(t) => t,
        Err(e) => return eprintln!("SKIPPED feet_stand_on_the_real_ground: no terrain pages under $STW_DATA ({e})"),
    };
    let mut bad = Vec::new();
    for (site, lat, lon) in [("Olympus", 40.6576f64, -111.773f64), ("Twin Peaks", 40.594, -111.721), ("Lake Blanche", 40.606, -111.6926), ("foothills", 40.66, -111.80), ("valley", 40.60, -111.90)] {
        let (k, _) = normal_to_key(normal_from_geodetic(lat.to_radians(), lon.to_radians()), 32);
        let pts = points(k.i as u64, k.j as u64, 1 << 18, 300);
        for r in &READERS {
            let f = Floats::of(&t, r, k.face, &pts);
            if f.0.len() < 30 {
                continue;
            }
            println!("{site:13} {:14} n {:3}  float p50 {:+.3}  p95 {:+.3}  max {:+.3}  sunk p5 {:+.3} m", r.name, f.0.len(), f.q(0.5), f.q(0.95), f.q(1.0), f.q(0.05));
            if f.q(0.95) > r.float_m {
                bad.push(format!("{site}, {}: {:.2} m, limit {}", r.name, f.q(0.95), r.float_m));
            }
        }
    }
    assert!(bad.is_empty(), "feet above the drawn ground ({}):\n{}", t.store.root.display(), bad.join("\n"));
}

// ------------------------------------------------------------------ made-up ground

/// Finest units per level-21 page: the made-up ground is one of them, near Twin Peaks.
const PATCH: u64 = 1 << 17;
const CELL24_M: f64 = 0.52;

fn patch() -> (u8, u64, u64) {
    let (k, _) = normal_to_key(normal_from_geodetic(40.594f64.to_radians(), -111.721f64.to_radians()), 32);
    (k.face, k.i as u64 / PATCH * PATCH, k.j as u64 / PATCH * PATCH)
}

fn meadow(x: f64, y: f64) -> f64 {
    3000.0 + 0.05 * x + 0.15 * (x / 1.5).sin() * (y / 1.9).cos()
}
fn slope(x: f64, y: f64) -> f64 {
    3000.0 + 0.7 * x + 0.3 * (x / 1.1 + 0.6 * (y / 3.0).sin()).sin()
}
/// Ledges 8 m apart in height behind walls of 6:1, as ADR 0092 builds them.
fn cliff(x: f64, y: f64) -> f64 {
    let q = (x + 1.5 * (y / 9.0).sin()) / 5.6;
    3000.0 + 8.0 * (q.floor() + (q.fract() * 5.6 / 1.33).min(1.0))
}

/// Pages of `f` at levels 21 to `finest`; each level is the mean of the finer one. Level 24
/// ends at 3/4 of the patch in i, level 23 at 3/4 in j, as coverage ends in real sets.
fn made_up(name: &str, f: fn(f64, f64) -> f64, finest: u8) -> Terrain {
    let (face, i0, j0) = patch();
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("ground-{name}-{finest}"));
    std::fs::create_dir_all(&dir).unwrap();
    let cell = |a: i64, b: i64| f(a as f64 * CELL24_M, b as f64 * CELL24_M);
    let mut files = Vec::new();
    for level in [6u8, 21, 22, 23, 24].into_iter().filter(|&l| l <= finest) {
        let node = 1u64 << (38 - level as u32).min(32);
        let n = (PATCH / node).max(1);
        let keep = |a: u64, b: u64| match level {
            24 => a < n * 3 / 4 && b < n * 3 / 4,
            23 => b < n * 3 / 4,
            _ => true,
        };
        let nodes: Vec<(u64, u64)> = (0..n * n).map(|k| (k % n, k / n)).filter(|&(a, b)| keep(a, b)).collect();
        let (mut dirs, mut data) = (Vec::new(), Vec::new());
        for &(a, b) in &nodes {
            let m = 1i64 << 24u8.saturating_sub(level).min(3);
            let h: Vec<f64> = (0..68 * 68i64)
                .map(|k| {
                    if level == 6 {
                        return 3000.0;
                    }
                    let (x, y) = ((a as i64 * 64 + k % 68 - 2) * m, (b as i64 * 64 + k / 68 - 2) * m);
                    (0..m * m).map(|q| cell(x + q % m, y + q / m)).sum::<f64>() / (m * m) as f64
                })
                .collect();
            let (lo, hi) = h.iter().fold((f64::MAX, f64::MIN), |(l, u), &v| (l.min(v), u.max(v)));
            let scale = ((hi - lo) / 65_535.0).max(1e-6);
            let (pi, pj) = ((i0 / node + a) as u32, (j0 / node + b) as u32);
            for w in [face as u32, pi, pj, (lo as f32).to_bits(), (scale as f32).to_bits(), (lo as f32).to_bits(), (hi as f32).to_bits()] {
                dirs.extend(w.to_le_bytes());
            }
            for v in h {
                data.extend((((v - lo as f32 as f64) / scale).round().clamp(0.0, 65_535.0) as u16).to_le_bytes());
            }
        }
        let mut out = b"STWTPG01".to_vec();
        for w in [level as u32, nodes.len() as u32, 68] {
            out.extend(w.to_le_bytes());
        }
        out.extend(dirs);
        out.extend(data);
        std::fs::write(dir.join(format!("L{level:02}.pages")), out).unwrap();
        files.push(format!("{{\"file\":\"L{level:02}.pages\"}}"));
    }
    std::fs::write(dir.join("index.json"), format!("{{\"levels\":[{}]}}", files.join(","))).unwrap();
    Terrain { store: PageStore::open(&dir).unwrap(), ls: LayerSeed::new(WORLD_SEED, LAYER_ID, GENERATOR_VERSION, 3), albedo: None }
}

/// Points inside the patch, away from its rim, and points within 40 units of every page edge.
fn patch_points() -> Vec<(u64, u64)> {
    let (_, i0, j0) = patch();
    let mut v = points(i0 + PATCH / 2, j0 + PATCH / 2, PATCH * 3 / 8, 300);
    let edges = points(1 << 20, 1 << 20, 40, 100);
    v.extend(edges.iter().enumerate().map(|(k, &(a, _))| {
        let page = PATCH / 8;
        let edge = i0 + (1 + k as u64 % 7) * page + a - (1 << 20);
        let along = j0 + PATCH / 8 + (k as u64 * 977) % (PATCH * 3 / 4);
        if k % 2 == 0 { (edge, along) } else { (i0 + along - j0, j0 + edge - i0) }
    }));
    v
}

/// Every reader, on ground whose detail is known, near page edges and where the pages end.
#[test]
fn feet_stand_on_made_up_ground() {
    let face = patch().0;
    let pts = patch_points();
    let mut bad = Vec::new();
    for (name, f) in [("meadow", meadow as fn(f64, f64) -> f64), ("slope", slope)] {
        for finest in [23, 24] {
            let t = made_up(name, f, finest);
            for r in &READERS {
                let f = Floats::of(&t, r, face, &pts);
                println!("{name:7} L{finest} {:14} n {:3}  float p50 {:+.3}  p95 {:+.3}  max {:+.3} m", r.name, f.0.len(), f.q(0.5), f.q(0.95), f.q(1.0));
                if f.q(0.95) > r.float_m {
                    bad.push(format!("{name} L{finest}, {}: {:.2} m, limit {}", r.name, f.q(0.95), r.float_m));
                }
            }
        }
    }
    assert!(bad.is_empty(), "feet above the drawn ground:\n{}", bad.join("\n"));
}

/// Rebuilt cliffs (level 24 pages, ADR 0092): on their ledges `STAND_LEVEL` stays on the drawn
/// ground, and level 22, which trees and shrubs read until 2026-12-25, does not.
#[test]
fn feet_stay_on_the_ledges_of_rebuilt_cliffs() {
    let face = patch().0;
    let t = made_up("cliff", cliff, 24);
    let (_, i0, j0) = patch();
    let pts: Vec<_> = points(i0 + PATCH * 3 / 8, j0 + PATCH * 3 / 8, PATCH / 4, 600).into_iter().filter(|&(i, j)| cos_slope(&t, face, i, j, STAND_LEVEL) > 0.8).collect();
    assert!(pts.len() > 100, "{} ledge points", pts.len());
    let off = |level: u8| {
        let mut e: Vec<f64> = pts.iter().map(|&(i, j)| (How::Point(level).height(&t, face, i, j) - drawn(&t, face, i, j, 40.0)).abs()).collect();
        e.sort_by(f64::total_cmp);
        e[e.len() * 9 / 10]
    };
    let (new, old) = (off(STAND_LEVEL), off(22));
    println!("ledges: off the drawn ground at 40 m, p90: level {STAND_LEVEL} {new:.2} m, level 22 {old:.2} m");
    assert!(new < 0.10, "STAND_LEVEL is {new} m off");
    assert!(old > 0.5, "level 22 is only {old} m off: this test no longer shows why STAND_LEVEL exists");
}

/// Both queries, the normal and the page edges of one level belong to one smooth surface.
#[test]
fn one_surface_for_heights_normals_and_page_edges() {
    let (face, i0, j0) = patch();
    let t = made_up("slope", slope, 23);
    let up = |i: u64, j: u64| finest_to_normal(face, i, j);
    for (i, j) in patch_points() {
        let (h, n) = t.height_at_key(face, i, j, DVec2::ZERO, STAND_LEVEL);
        let (lat, lon) = stw_planet_shape::geodetic_from_normal(up(i, j));
        let (h2, n2) = t.height_at(lat.to_degrees(), lon.to_degrees(), STAND_LEVEL);
        assert!((h - h2).abs() < 1e-3 && n.dot(n2) > 0.999_999, "height_at {h2} and height_at_key {h} differ");
        // the normal against the surface it belongs to, over 2 x 5 mm; two pages meet with a
        // rounding step of a fraction of a millimetre, which is no slope
        let page = |i: u64, j: u64| t.page_for(face, i, j, STAND_LEVEL);
        if page(i - 2, j - 2) != page(i + 2, j + 2) {
            continue;
        }
        // Below the page level the noise is scaled by the local slope, and the analytic normal
        // (CPU and shader) leaves that factor's own change out: up to 3 degrees on steep ground.
        for level in [23, STAND_LEVEL] {
            let limit = if t.page_for(face, i, j, level).level == level { 0.2f64 } else { 4.0 };
            let n = t.height_at_key(face, i, j, DVec2::ZERO, level).1;
            let p = |i: u64, j: u64| stw_planet_shape::WGS84.point_from_normal(up(i, j), t.height_at_key(face, i, j, DVec2::ZERO, level).0);
            let m = (p(i + 2, j) - p(i - 2, j)).cross(p(i, j + 2) - p(i, j - 2)).normalize();
            let off = n.dot(m).abs().min(1.0).acos().to_degrees();
            assert!(off < limit, "level {level}: normal off by {off:.1} deg");
        }
    }
    // a step of one unit (2 mm) over the edge between two level-23 pages
    for k in 1..PATCH / 32_768 {
        let e = i0 + k * 32_768;
        for m in 0..40 {
            let j = j0 + PATCH / 8 + m * 1931;
            let h = |i: u64| t.height_at_key(face, i, j, DVec2::ZERO, STAND_LEVEL).0;
            assert!((h(e) - h(e - 1)).abs() < 0.01, "step of {:.3} m at a page edge", h(e) - h(e - 1));
        }
    }
}

// ------------------------------------------------------------------ the list of levels

/// Readers at a fixed level from 21 to 25, or at a level of their own, and why that is right.
/// Those levels look like the ground but are not the ground that is drawn next to the camera.
/// Something that stands on the ground reads `STAND_LEVEL` (or 26 and finer) and needs no entry.
/// The number is how many such calls the file may hold.
const LISTED: [(&str, &str, usize, &str); 14] = [
    ("apps/stw/src/alpine.rs", "LEVEL", 3, "landform fields; the islands' trees stand at STAND_LEVEL"),
    ("apps/stw/src/blocks.rs", "level.max(23)", 1, "opt-in study (STW_BLOCKS), blocks of 2 to 9 m"),
    ("apps/stw/src/blocks.rs", "23", 3, "opt-in study: lake bank search before micro-relief"),
    ("apps/stw/src/engine.rs", "22", 2, "where a conifer may grow, river falls profile"),
    ("apps/stw/src/engine.rs", "21", 2, "wind shelter and exposure"),
    ("apps/stw/src/engine.rs", "level", 2, "talus per size class; shrubs, which stand at STAND_LEVEL"),
    ("apps/stw/src/engine.rs", "v", 1, "materials' plant grid picks 22 and 20 for its two spacings"),
    ("apps/stw/src/runoff.rs", "24", 3, "runoff works on its own grid"),
    ("apps/stw/src/snowfall.rs", "level + 2", 1, "bedrock under blowing snow, per band"),
    ("layers/grass/src/lib.rs", "24", 2, "far field beyond 100 m, normals"),
    ("layers/grass/src/lib.rs", "NORM_LEVEL", 2, "smooth normals"),
    ("layers/water-lakes/src/mirror.rs", "level", 1, "what the lake mirrors"),
    ("layers/water-lakes/src/mirror.rs", "23", 1, "is there water here"),
    ("layers/wind/src/lib.rs", "b.to_degrees()", 1, "a closure of the caller's"),
];

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(all) = std::fs::read_dir(dir) else { return };
    for e in all.flatten().map(|e| e.path()) {
        let name = e.file_name().unwrap().to_string_lossy().into_owned();
        if e.is_dir() && !matches!(name.as_str(), "target" | "tests" | "examples" | "bin" | "tools" | "terrain" | "node_modules") {
            sources(&e, out);
        } else if name.ends_with(".rs") {
            out.push(e);
        }
    }
}

/// The last argument of every `height_at` and `height_at_key` call outside test modules.
fn levels(src: &str) -> Vec<String> {
    let src = src.split("#[cfg(test)]\nmod").next().unwrap();
    let mut out = Vec::new();
    for name in ["height_at(", "height_at_key("] {
        for (at, _) in src.match_indices(name) {
            let line = src[..at].rsplit('\n').next().unwrap();
            if line.contains("//") || line.ends_with("fn ") {
                continue;
            }
            let (mut depth, mut last) = (0, String::new());
            for c in src[at + name.len()..].chars() {
                match c {
                    ')' if depth == 0 => break,
                    ',' if depth == 0 => {
                        last.clear();
                        continue;
                    }
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                last.push(c);
            }
            out.push(last.trim().to_string());
        }
    }
    out
}

#[test]
fn the_list_of_levels_is_complete() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let mut files = Vec::new();
    for d in ["apps", "layers"] {
        sources(&root.join(d), &mut files);
    }
    let mut seen = 0;
    let mut found = std::collections::BTreeMap::new();
    for f in files {
        let name = f.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/");
        for l in levels(&std::fs::read_to_string(&f).unwrap()) {
            seen += 1;
            let fine = l.ends_with("STAND_LEVEL") || l.ends_with("SURFACE_LEVEL") || l.parse::<u8>().is_ok_and(|v| !(21..=25).contains(&v));
            if !fine {
                *found.entry((name.clone(), l)).or_insert(0usize) += 1;
            }
        }
    }
    assert!(seen > 20, "found only {seen} calls: the scan is broken");
    let allowed = |name: &str, l: &str| LISTED.iter().find(|x| x.0 == name && x.1 == l).map_or(0, |x| x.2);
    let new: Vec<_> = found.iter().filter(|((f, l), n)| **n > allowed(f, l)).map(|((f, l), n)| format!("{f}: level {l}, {n} calls, {} listed", allowed(f, l))).collect();
    assert!(new.is_empty(), "new readers of terrain heights. If something stands there use stw_terrain::height::STAND_LEVEL, else add it to LISTED with the reason:\n{}", new.join("\n"));
}

/// What the layers read before 2026-12-25, on the pages in use: the reason for `STAND_LEVEL`.
#[test]
#[ignore = "prints a comparison, checks nothing"]
fn the_old_levels() {
    let t = Terrain::open_default().expect("terrain pages");
    let old = |name, how, min_cos| Reader { name, how, min_cos, float_m: 0.0 };
    let readers = [
        old("broadleaf old", How::Point(22), 0.7),
        old("conifer old", How::Grid { shift: 11, centred: true, level: 22 }, 0.6),
        old("shrub old", How::Grid { shift: 10, centred: false, level: 22 }, 0.7),
        old("tree new", How::Point(STAND_LEVEL), 0.6),
        old("block 2.5 m", How::Point(23), 0.69),
    ];
    for (site, lat, lon) in [("Olympus", 40.6576f64, -111.773f64), ("Twin Peaks", 40.594, -111.721), ("foothills", 40.66, -111.80)] {
        let (k, _) = normal_to_key(normal_from_geodetic(lat.to_radians(), lon.to_radians()), 32);
        let pts = points(k.i as u64, k.j as u64, 1 << 18, 600);
        let fine = pts.iter().filter(|&&(i, j)| t.page_for(k.face, i, j, 32).level == 24).count();
        println!("{site}: {fine} of {} points on level 24 pages", pts.len());
        for r in &readers {
            let f = Floats::of(&t, r, k.face, &pts);
            println!("{site:11} {:14} n {:3}  float p50 {:+.2}  p95 {:+.2}  max {:+.2}  sunk p5 {:+.2}  min {:+.2} m", r.name, f.0.len(), f.q(0.5), f.q(0.95), f.q(1.0), f.q(0.05), f.q(0.0));
        }
    }
}
