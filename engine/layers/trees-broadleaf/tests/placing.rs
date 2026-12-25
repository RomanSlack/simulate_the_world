//! The promises about where trees stand: riparian groves (ADR 0094), aspen clones (ADR 0113) and
//! grounding (ADR 0046), on a made-up community field, so no data is needed. Aspens are off by
//! default; their tests run themselves again with `STW_ASPEN=1`.
mod common;

use std::collections::BTreeMap;

use common::{function, run};
use stw_ecology::{CommunityField, clones, communities, field::pack_state, pages::PageSet};
use stw_planet_shape::cube::{CellKey, cell_metrics, normal_to_key};
use stw_planet_shape::ellipsoid::normal_from_geodetic;
use stw_procgen_core::{LayerSeed, PlacementSpec, candidates, layer_id};
use stw_trees_broadleaf::place::*;
use stw_trees_broadleaf::species::*;

const LAT: f64 = 40.62;
const LON: f64 = -111.72;
const RIPARIAN: &str = "Inter-Mountain Basins Montane Riparian Systems";
const ASPEN: &str = "Aspen Forest";

/// About 1.2 km square around (LAT, LON) of one community.
fn field_of(community: &str) -> CommunityField {
    let id = communities().iter().find(|c| c.name.contains(community)).expect("community").id as u32;
    let (c, _) = normal_to_key(normal_from_geodetic(LAT.to_radians(), LON.to_radians()), 21);
    let (pi, pj) = (c.i / 64, c.j / 64);
    let keys: Vec<_> = (pi - 2..=pi + 2).flat_map(|i| (pj - 2..=pj + 2).map(move |j| (c.face as u32, i, j))).collect();
    let data = vec![pack_state(id, id, 255); keys.len() * 64 * 64];
    let state = [(21, PageSet { level: 21, words: 1, keys, data })].into();
    CommunityField { state, ..Default::default() }
}

/// Finest-lattice point of a tree: its candidate in the placement cell.
fn lattice(t: &Tree) -> (u32, u32) {
    let eco = layer_id("ecology").unwrap();
    let spec = PlacementSpec { layer: eco, level: TREE_LEVEL, log2_count: TREE_LOG2, stream: TREE_STREAM };
    let pls = LayerSeed::placement(WORLD_SEED, eco, PLACEMENT_VERSION);
    let c = candidates(&pls, &spec, t.key.cell).into_iter().find(|c| c.key == t.key).expect("a candidate");
    (c.i, c.j)
}

fn metres(la: f64, lo: f64) -> (f64, f64) {
    ((lo - LON) * 111_195.0 * LAT.to_radians().cos(), (la - LAT) * 111_195.0)
}

/// The switch is read once per process. True inside a run that has it on; else runs `test` again
/// with it on and passes its failure on.
fn groves_on(test: &str) -> bool {
    if clones::groves_on() {
        return true;
    }
    let o = std::process::Command::new(std::env::current_exe().unwrap()).env("STW_ASPEN", "1").args([test, "--exact", "--include-ignored", "--nocapture"]).output().unwrap();
    assert!(o.status.success(), "with STW_ASPEN=1:\n{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(String::from_utf8_lossy(&o.stdout).contains("1 passed"), "{test} did not run");
    false
}

/// ADR 0046: the terrain moves a base up and down only. Same trees, same seeds, on any ground.
#[test]
fn bases_lie_on_the_ground_and_only_move_vertically() {
    let field = field_of(RIPARIAN);
    let slope = |la: f64, lo: f64| 1_500.0 + 0.6 * metres(la, lo).0 - 0.3 * metres(la, lo).1;
    let (a, b) = (place(&field, LAT, LON, 300.0, &|_: f64, _: f64| 0.0), place(&field, LAT, LON, 300.0, &slope));
    assert!(a.len() > 1000 && a.len() == b.len(), "{} {}", a.len(), b.len());
    for (s, t) in a.iter().zip(&b) {
        assert_eq!((s.key, s.species, s.height_m, s.look), (t.key, t.species, t.height_m, t.look));
        let (la, lo, h) = stw_planet_shape::ecef_to_geodetic(t.base);
        assert!((h - slope(la.to_degrees(), lo.to_degrees())).abs() < 1e-3, "base {h} off the ground");
        let up = normal_from_geodetic(la, lo);
        let d = t.base - s.base;
        assert!((d - up * d.dot(up)).length() < 1e-3, "moved sideways by {d}");
    }
}

/// Water is ground without a height: nothing stands there, and the other trees stay as they are.
#[test]
fn no_tree_stands_in_water() {
    let field = field_of(RIPARIAN);
    let river = |la: f64, lo: f64| metres(la, lo).0.abs() < 12.0;
    let dry = place(&field, LAT, LON, 300.0, &|_: f64, _: f64| 0.0);
    let wet = place(&field, LAT, LON, 300.0, &|la: f64, lo: f64| if river(la, lo) { f64::NAN } else { 0.0 });
    let stands: Vec<Tree> = dry
        .iter()
        .filter(|t| {
            let (la, lo, _) = stw_planet_shape::ecef_to_geodetic(t.base);
            !river(la.to_degrees(), lo.to_degrees())
        })
        .copied()
        .collect();
    assert!(stands.len() < dry.len() - 50);
    assert_eq!(wet, stands);
}

/// ADR 0094 decision 4: discs of 30 to 75 m on the level 16 lattice, cover 0.62 inside and 0.035
/// between, saplings and coyote willow under them. Counts against the Poisson cover inversion.
#[test]
fn riparian_trees_stand_in_groves() {
    assert_eq!((GROVE_LEVEL, GROVE_R_M, GROVE_COVER, OPEN_COVER), (16, (30.0, 75.0), 0.62, 0.035));
    let trees = place(&field_of(RIPARIAN), LAT, LON, 550.0, &|_: f64, _: f64| 0.0);
    let pls = LayerSeed::placement(WORLD_SEED, layer_id("ecology").unwrap(), PLACEMENT_VERSION);
    let (c, _) = normal_to_key(normal_from_geodetic(LAT.to_radians(), LON.to_radians()), 22);
    let (dx, dy, _) = cell_metrics(CellKey::new(c.face, 22, c.i, c.j));
    let unit = dx / 1024.0;
    let grove = |i, j| in_grove(&pls, c.face, i, j, unit);
    // Ground inside and between, from the trees' own cells: one point per 4 x 4 cells.
    let r = (550.0 / dx) as i64;
    let mut ground = [0.0f64; 2];
    for y in (-r..=r).step_by(4) {
        for x in (-r..=r).step_by(4) {
            if (x as f64 * dx).hypot(y as f64 * dy) < 550.0 {
                ground[grove(((c.i as i64 + x) << 10) as u32, ((c.j as i64 + y) << 10) as u32) as usize] += 16.0 * dx * dy;
            }
        }
    }
    let mut n = [0.0f64; 2];
    for t in &trees {
        let (i, j) = lattice(t);
        n[grove(i, j) as usize] += 1.0;
    }
    let mix = community_species(RIPARIAN).unwrap();
    let crown: f64 = mix.iter().map(|&(s, w)| SPECIES[s as usize].mean_crown_area() as f64 * w as f64).sum::<f64>() / 1000.0;
    for (k, cover, under) in [(1, GROVE_COVER, 0.032), (0, OPEN_COVER, 0.006)] {
        let want = (-(1.0 - cover).ln() / crown + 4.0 * under / (dx * dy)) * ground[k];
        assert!((n[k] - want).abs() < 4.0 * want.sqrt() + 0.02 * want, "grove {k}: {} trees on {:.0} m^2, expected {want:.0}", n[k], ground[k]);
    }
    let young = |s: u8| trees.iter().filter(|t| t.species == s && t.height_m < 0.6 * SPECIES[s as usize].height_m.0).count();
    assert!(trees.iter().any(|t| t.species == COYOTE_WILLOW) && young(BOX_ELDER) > 0 && young(FREMONT_COTTONWOOD) > 0);
}

fn grove_trees() -> Vec<Tree> {
    place(&field_of(ASPEN), LAT, LON, 500.0, &|_: f64, _: f64| 2_500.0)
}

/// ADR 0113: a stem stands in the grove of its clone, carries that clone's 16 trait bits (so its
/// leaf dates and colour), and has the clone's height. Neighbouring clones differ.
#[test]
fn aspen_stems_share_their_clone() {
    if !groves_on("aspen_stems_share_their_clone") {
        return;
    }
    let trees = grove_trees();
    let mut heights: BTreeMap<u32, Vec<f32>> = BTreeMap::new();
    for t in trees.iter() {
        let (i, j) = lattice(t);
        let k = clones::clone_at(t.key.cell.face as u32, i, j);
        assert!(k.grove, "a stem in a glade");
        assert_eq!(t.look[3] & 0xffff, k.traits & 0xffff);
        if t.species == QUAKING_ASPEN {
            let h = ASPEN_H_M.0 + (ASPEN_H_M.1 - ASPEN_H_M.0) * (k.traits >> 16 & 255) as f32 / 255.0;
            // The canopy, the suppressed stems and the suckers.
            let q = t.height_m / h;
            assert!((0.86..=1.08).contains(&q) || (0.45..=0.75).contains(&q) || (1.0..=4.0).contains(&t.height_m), "{} m in a clone of {h} m", t.height_m);
            heights.entry(k.traits).or_default().push(q);
        } else {
            assert_eq!(t.species, CHOKECHERRY);
        }
    }
    let big: Vec<_> = heights.values().filter(|h| h.len() > 100).collect();
    assert!(big.len() > 20, "{} clones of {} stems", heights.len(), trees.len());
    for h in big {
        let even = h.iter().filter(|q| (0.86..=1.08).contains(*q)).count() as f32 / h.len() as f32;
        assert!(even > 0.8, "only {even:.2} of a clone's stems are of its age");
    }
    // Neighbours, 25 m apart: the trait word changes exactly where the clone does.
    let (i0, j0) = lattice(&trees[trees.len() / 2]);
    let step = 25 * 460;
    let (mut pairs, mut same, mut days) = (0, 0, 0.0);
    for y in 0..60u32 {
        for x in 0..60u32 {
            let at = |x: u32| clones::clone_at(trees[0].key.cell.face as u32, i0 + x * step, j0 + y * step).traits;
            let (a, b) = (at(x), at(x + 1));
            if a != b {
                pairs += 1;
                same += (a & 0xffff == b & 0xffff) as u32;
                days += ((a & 255) as f64 - (b & 255) as f64).abs() * 18.0 / 255.0;
            }
        }
    }
    eprintln!("{pairs} neighbours, leaf-out {:.1} days apart on average", days / pairs as f64);
    assert!(pairs > 500 && same == 0 && days / pairs as f64 > 4.0);
}

/// Every stem the frame may draw was placed: the share kept falls with the distance from the
/// centre of the placement, less how far the camera can be from it.
#[test]
fn thinned_stems_were_placed() {
    use stw_trees_broadleaf::pass::ANCHOR_LEVEL;
    // The mountains and valley of the area.
    for (la, lo) in [(40.2, -112.3), (40.2, -111.2), (40.62, -111.72), (41.1, -112.3), (41.1, -111.2)] {
        let (c, _) = normal_to_key(normal_from_geodetic(f64::to_radians(la), f64::to_radians(lo)), ANCHOR_LEVEL);
        let (dx, dy, _) = cell_metrics(c);
        assert!(0.5 * dx.hypot(dy) < ANCHOR_REACH_M, "camera {:.0} m from the centre at {la} {lo}", 0.5 * dx.hypot(dy));
    }
    let mut last = 1.0;
    for d in 0..3000 {
        let k = clone_keep(d as f64);
        assert!(k <= last && (d as f64 > CLONE_THIN_M || k == 1.0));
        assert!((k as f64 * d as f64 - CLONE_THIN_M).abs() < 0.01 || k == 1.0);
        last = k;
    }
}

const ASPEN_SHADER: &str = include_str!("../shaders/aspen.slang");
const SEASON_SHADER: &str = include_str!("../../ecology/shaders/season.slang");

/// The shaders' seasons on the CPU.
fn season(name: &str, main: &str) -> Vec<f64> {
    let leaf = ASPEN_SHADER.split_once("static const uint SP_ASPEN").unwrap().1.split_once("uint asp_hash").unwrap().0;
    run(name, &format!("{SEASON_SHADER}\nstatic const uint SP_ASPEN{leaf}"), main, &[])
}

/// ADR 0113 decision 2. Stems of a clone (same low 16 bits of the seed) have one colour and turn
/// within a week of the clone's day; clones spread over 18 days in spring and 24 in autumn; leaves
/// come and go one by one, all are on the tree in July and none in January. Maples turn red.
#[test]
fn a_clone_has_one_season_and_neighbours_another() {
    // Day half of the leaves are open, turned and gone, for stem and clone; and colours.
    let v = season(
        "clone-season",
        "auto half = [](uint seed, uint sp, int what) { for (float d = what ? 220 : 100; d < 366; d += .25f) { int on = 0, turned = 0; for (int i = 0; i < 101; i++) { LeafSeason s = season_leaf(sp, seed, (i + .5f) / 101, d); on += s.on; turned += s.turned > .5f; }
           if (what == 0 ? on > 50 : what == 1 ? turned > 50 : on < 50) return d; } return 999.f; };
         for (uint sp = 6; sp < 10; sp++) for (uint t : {0u, 60u, 128u, 200u, 255u}) for (uint up = 0; up < 65536u; up += 1311u) { uint seed = up << 16 | 37u << 8 | t; LeafSeason s = season_leaf(sp, seed, .5f, 270);
           printf(\"%u %u %g %g %g %g %g %g %g\\n\", sp, t, half(seed, sp, 0), half(seed, sp, 1), half(seed, sp, 2), s.refl.x, s.refl.y, s.refl.z, s.trans.x); }",
    );
    for sp in 6..10 {
        let of = |t: u32| v.chunks(9).filter(move |r| r[0] == sp as f64 && r[1] == t as f64);
        let mut mean = [[0.0; 3]; 2];
        for (t, m) in [(0, 0), (255, 1)] {
            for k in 0..3 {
                let days: Vec<f64> = of(t).map(|r| r[2 + k]).collect();
                let (lo, hi) = (days.iter().copied().fold(f64::MAX, f64::min), days.iter().copied().fold(0.0, f64::max));
                assert!(hi < 366.0 && hi - lo <= 14.0, "species {sp}: stems of one clone {lo} to {hi}");
                mean[m][k] = days.iter().sum::<f64>() / days.len() as f64;
            }
        }
        let first = of(0).next().unwrap();
        assert!([0, 60, 128, 200, 255].into_iter().all(|t| of(t).all(|r| r[5..] == first[5..])), "species {sp}: colour differs inside a hue");
        let gap = [0, 1, 2].map(|k| mean[1][k] - mean[0][k]);
        eprintln!("species {sp}: clones up to {gap:.1?} days apart (open, turned, bare)");
        assert!((gap[0] - 18.0).abs() < 1.0 && (gap[1] - 24.0).abs() < 1.0 && (gap[2] - 24.0).abs() < 1.0, "species {sp}: {gap:?}");
    }
    // All traits, day by day: shares are shares, change slowly, and the energy holds.
    let w = season(
        "season-year",
        "for (uint kind = 0; kind < 3; kind++) { float jump = 0, energy = 0, winter = 0, july = 1, green = 0, red = 0; int bad = 0;
         for (uint t = 0; t < 65536u; t += 17u) { Season p = leaf_season(t, 1, kind); for (int d = 1; d <= 366; d++) { Season s = leaf_season(t, d, kind);
           for (float x : {s.keep, s.fresh, s.turned}) bad += !(x >= 0 && x <= 1);
           jump = max(jump, max(fabsf(s.keep - p.keep), fabsf(s.turned - p.turned))); p = s;
           if (d < 120 || d > 340) winter = max(winter, s.keep); if (d > 170 && d < 240) { july = min(july, s.keep); green = max(green, s.turned); }
           for (float e : {s.refl.x + s.trans.x, s.refl.y + s.trans.y, s.refl.z + s.trans.z}) energy = max(energy, e); red = red + s.refl.x / s.refl.y; } }
         printf(\"%d %g %g %g %g %g %g\\n\", bad, jump, energy, winter, july, green, red / (3856 * 366)); }",
    );
    for (kind, r) in w.chunks(7).enumerate() {
        assert!(r[0] == 0.0 && r[1] < 0.12 && r[2] <= 0.95 && r[3] == 0.0 && r[4] == 1.0 && r[5] == 0.0, "kind {kind}: {r:?}");
    }
    assert!(w[7 + 6] > 1.5 * w[6], "maple {} against aspen {}: red over green", w[13], w[6]);
}

/// The pass drops every leaf of every broadleaf on `LEAF_FALL_DOY`. A clone must be bare by its
/// own season then, or its last leaves vanish in one night.
#[test]
#[ignore = "bug: on day 305 the latest aspen clones still hold most of their leaves (note to aspen, autumn)"]
fn clones_are_bare_before_the_leaf_draws_stop() {
    use stw_trees_broadleaf::pass::{LEAF_FALL_DOY, LEAF_OUT_DOY};
    let v = season(
        "season-window",
        &format!("for (uint kind = 0; kind < 3; kind++) {{ float a = 0, b = 0; for (uint t = 0; t < 256u; t++) {{ a = max(a, leaf_season(t, {}.f, kind).keep); b = max(b, leaf_season(t, {}.f, kind).keep); }} printf(\"%g %g\\n\", a, b); }}", LEAF_FALL_DOY - 1, LEAF_OUT_DOY),
    );
    assert!(v.iter().all(|&k| k < 0.03), "share of leaves the latest clone holds at the window's ends (aspen, maple, birch): {v:?}");
}

/// Nothing roots on bare cliff: the aspen lane's limit is 40 degrees.
#[test]
#[ignore = "bug: place() does not look at the slope; swarm/aspen a7aa6195 has the 40 degree limit"]
fn no_grove_stands_on_a_cliff() {
    if !groves_on("no_grove_stands_on_a_cliff") {
        return;
    }
    let steep = |deg: f64| place(&field_of(ASPEN), LAT, LON, 200.0, &move |la: f64, lo: f64| 2_500.0 + deg.to_radians().tan() * metres(la, lo).0).len();
    assert!(steep(30.0) > 500);
    assert_eq!(steep(55.0), 0, "trees on a 55 degree face");
}

/// The twin of the shader's dead stems is in pass.rs; the share is the inventory's 21%.
#[test]
fn a_fifth_of_the_aspens_stand_dead() {
    let code = format!("{}{}", function(ASPEN_SHADER, "asp_hash"), function(ASPEN_SHADER, "dead_stem"));
    let v = run("dead-share", &code, "uint n = 0, small = 0; for (uint k = 0; k < 400000u; k++) { uint s = k * 2654435761u; n += dead_stem(s, 1.f); small += dead_stem(s, .4f); } printf(\"%g %u\\n\", n / 400000., small);", &[]);
    assert!((v[0] - 0.21).abs() < 0.01 && v[1] == 0.0, "{v:?}");
}
