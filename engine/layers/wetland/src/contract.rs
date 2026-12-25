//! ADR 0114, points 2, 3, 5 and 7, as tests, on a made-up valley: no data needed.

use crate::field::{TEXEL_M, TILE_M, Wet, WetField};
use crate::plants::{Plant, build};
use std::sync::OnceLock;
use stw_water_rivers::{Rivers, planform::Planform};

const SRC: &str = include_str!("../shaders/wetland.slang");

/// A plain that falls 0.4 m per km to the north, with dips and swells of a few decimetres.
fn ground(e: f64, n: f64) -> f64 {
    1290.0 - n * 0.0004 + 0.3 * (e / 210.0).sin() * (n / 170.0).cos()
}

/// The valley river of a bake of one straight reach, 5 km, regenerated, and its wet field. The
/// bake lies at n 19 to 24 km, where half of the plain holds basins.
fn valley() -> &'static (Planform, WetField) {
    static V: OnceLock<(Planform, WetField)> = OnceLock::new();
    V.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("stw-wetland-contract-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (cols, rows) = (30usize, 70usize);
        let json = format!(
            r#"{{"format":"{}","anchor_lat":40.0,"anchor_lon":-112.0,"cell_m":100.0,"pad_m":32.0,"grid":{{"e0":-1500.0,"n0":18000.0,"cols":{cols},"rows":{rows}}},"reaches":[],"mouths":[]}}"#,
            stw_water_rivers::FORMAT
        );
        let seg: Vec<f32> = (0..100)
            .flat_map(|i| {
                let n = 19_000.0 + 50.0 * i as f32;
                let h = |n: f32| 1288.5 - 0.0004 * n;
                [0.0, n, 0.0, n + 50.0, h(n), h(n + 50.0), 10.0, 1.0, 0.6, 0.2, 0.0, 0.0004, 50.0 * i as f32, f32::from_bits(5), 0.0, 0.0]
            })
            .collect();
        std::fs::write(dir.join("rivers.json"), json).unwrap();
        std::fs::write(dir.join("segments.f32"), bytemuck::cast_slice::<f32, u8>(&seg)).unwrap();
        std::fs::write(dir.join("cell_start.u32"), vec![0u8; 4 * (cols * rows + 1)]).unwrap();
        std::fs::write(dir.join("cell_items.u32"), []).unwrap();
        let mut r = Rivers::open(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        r.naturalize(&ground);
        assert!(r.natural.course.len() > 500 && r.natural.oxbows.len() > 3);
        let f = WetField::build(&r, &ground);
        (r.natural, f)
    })
}

/// Every place of a grid `step` metres apart inside the field.
fn places(f: &WetField, step: f64) -> impl Iterator<Item = (f64, f64, Wet)> + '_ {
    let (nx, ny) = ((f.cols as f64 * TILE_M / step) as usize, (f.rows as f64 * TILE_M / step) as usize);
    let (e0, n0) = (f64::from(f.i0) * TILE_M, f64::from(f.j0) * TILE_M);
    (0..nx * ny).filter_map(move |k| {
        let (e, n) = (e0 + (k % nx) as f64 * step + 0.37, n0 + (k / nx) as f64 * step + 0.21);
        f.at(e, n).map(|w| (e, n, w))
    })
}

/// "the banks are cut to the river's own level": the bank starts at the water, the bed lies under
/// it, still water has its own line, and nothing rises above the plain. No step at any waterline.
#[test]
fn bank_bed_and_water_share_one_waterline() {
    for bend in [-0.3f32, -0.1, -0.05, 0.0, 0.2] {
        for rise in [0.05f32, 0.4, 1.6, 4.0] {
            let at = |sd: f32, still: f32| Wet { sd, river_h: 100.0, bend, still, still_h: 100.0 + 0.5 * rise, ground: 100.0 + rise, marsh: 0.0, meadow: 0.0 };
            assert!((at(0.0, 99.0).bed() - 100.0).abs() < 1e-3, "the bank meets the river at its level");
            assert!((at(0.02, 99.0).bed() - at(-0.02, 99.0).bed()).abs() < 0.03 * rise + 0.03, "no step at the river's edge: {bend} {rise}");
            assert!((at(200.0, 0.0).bed() - (100.0 + 0.5 * rise)).abs() < 1e-3, "the basin meets its water at its level");
            let mut last = f32::MIN;
            for k in -80..400 {
                let sd = k as f32 * 0.25;
                let z = at(sd, 99.0).bed();
                assert!(z <= 100.0 + rise + 1e-4 && z >= last - 1e-4, "a bank that dips or rises above the plain: {sd} {z}");
                assert!((sd < 0.0) == (z < 100.0) || sd.abs() < 1e-6, "bank {sd} m from the water at {:.2} m", z - 100.0);
                last = z;
            }
            assert!((last - 100.0 - rise).abs() < 1e-3, "the bank ends in the plain: {last}");
        }
    }
}

/// Over the whole valley: no bank floats over the plain, the water does not stand over the plain beside
/// it, and the field's river level is the course's.
#[test]
fn banks_neither_float_nor_sink() {
    let (p, f) = valley();
    let (mut n, mut flooded) = (0usize, 0usize);
    for (_, _, w) in places(f, 5.0) {
        assert!(w.bed() <= w.ground + 1e-3);
        if (0.0..30.0).contains(&w.sd) {
            n += 1;
            flooded += usize::from(w.ground < w.river_h);
        }
    }
    assert!(n > 5000 && flooded * 100 < n, "{flooded} of {n} places on the banks lie under the river");
    for c in p.course.iter().skip(5).step_by(9) {
        let Some(w) = f.at(c.e, c.n) else { continue };
        assert!(w.sd < -4.0 && (f64::from(w.river_h) - c.h).abs() < 0.02, "{:.3} m off the course's level", f64::from(w.river_h) - c.h);
        assert!(w.bed() < w.river_h - 0.5, "the river is {:.2} m deep in its middle", w.river_h - w.bed());
    }
}

/// "Placement (CPU) and shading (GPU) read the same bytes": the shader's cut is the CPU's, number by
/// number, and neighbouring tiles agree on what lies on their border.
#[test]
fn shader_cuts_the_same_bank_and_tiles_join() {
    for line in [
        "smoothstep(-0.14, 0.03, w.bend)",
        "lerp(9.0 + 95.0 * clamp(-w.bend, 0.0, 0.3), 1.3, cut_side(w))",
        "x * (0.55 + 0.45 * x)",
        "1.0 - (1.0 - x) * (1.0 - x)",
        "w.river - min(-sd * (0.16 + 0.34 * cut), 1.9)",
        "lerp(w.still_h, ground, smoothstep(0.0, 5.0, w.still))",
        "w.still_h - min(-w.still * 0.09, 0.8)",
        "/ 4.0 + 1.0 + 66.0 *",
    ] {
        assert!(SRC.contains(line), "wetland.slang no longer says `{line}`; Wet::bed in field.rs has to follow");
    }
    // the bed of the CPU in the same numbers
    let w = Wet { sd: 2.0, river_h: 10.0, bend: -0.2, still: 90.0, still_h: 11.0, ground: 12.0, marsh: 0.0, meadow: 0.0 };
    let x = 2.0f32 / (9.0 + 95.0 * 0.2);
    assert!((w.bed() - (10.0 + 2.0 * x * (0.55 + 0.45 * x))).abs() < 1e-4);
    let f = &valley().1;
    let (mut worst, mut n) = (0.0f32, 0);
    for j in 0..f.rows {
        for i in 1..f.cols {
            let e = f64::from(f.i0 + i as i32) * TILE_M;
            for k in 0..64 {
                let y = f64::from(f.j0 + j as i32) * TILE_M + 4.0 * f64::from(k) + 1.0;
                let (Some(a), Some(b)) = (f.at(e - 1e-6, y), f.at(e + 1e-6, y)) else { continue };
                if a.sd.min(a.still) < 30.0 {
                    worst = worst.max((a.bed() - b.bed()).abs());
                    n += 1;
                }
            }
        }
    }
    assert!(n > 1000 && worst < 0.03, "a step of {worst:.3} m between tiles ({n} places)");
}

/// "Each loop has one level, close under the ground around it": the water of a cut-off loop is flat
/// and stands under the plain.
#[test]
#[ignore = "bug: still_h.min(ground - 0.25) bends the level of a loop where the plain dips, owner wetland"]
fn a_loop_has_one_level() {
    let (p, f) = valley();
    let (mut seen, mut tilted) = (0, Vec::new());
    for o in &p.oxbows {
        // the middle half of the loop, where no silt plug and no basin's level is mixed in
        let q = o.pts.len() / 4;
        let v: Vec<Wet> = o.pts[q..o.pts.len() - q].iter().filter_map(|c| f.at(c.0, c.1)).filter(|w| w.still < -2.0 && w.sd > 6.0).collect();
        if v.len() < 5 {
            continue;
        }
        seen += 1;
        let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |m, w| (m.0.min(w.still_h), m.1.max(w.still_h)));
        if hi - lo > 0.03 {
            tilted.push(((hi - lo) * 100.0).round());
        }
        assert!(v.iter().all(|w| w.still_h <= w.ground - 0.2 && w.still_h > w.ground - 2.5));
    }
    assert!(seen > 2, "{seen} loops to look at");
    assert!(tilted.is_empty(), "{} of {seen} loops climb by more than 3 cm: {tilted:?} cm", tilted.len());
}

/// Still water is level: two neighbouring points of one pool have the same surface.
#[test]
#[ignore = "bug: a basin takes ground - 0.33 per texel, so its water climbs with the plain, owner wetland"]
fn pools_are_level() {
    let f = &valley().1;
    let (mut n, mut tilted) = (0usize, 0usize);
    for (e, y, w) in places(f, 12.0) {
        let Some(b) = f.at(e + 24.0, y) else { continue };
        let wet = |w: &Wet| w.still < -1.0 && w.sd > 1.0;
        if wet(&w) && wet(&b) && (0..6).all(|k| f.at(e + 4.0 * f64::from(k), y).is_some_and(|m| m.still < 0.0)) {
            n += 1;
            tilted += usize::from((w.still_h - b.still_h).abs() > 0.03);
        }
    }
    assert!(n > 200 && tilted * 50 < n, "{tilted} of {n} pool surfaces rise more than 3 cm in 24 m");
}

fn stand(f: &WetField) -> (f64, f64) {
    let (e, n, _) = places(f, 16.0).max_by(|a, b| a.2.marsh.total_cmp(&b.2.marsh)).unwrap();
    (e, n)
}

/// "Wetland plants stand only where the ground is wet by the shared field": in marsh or meadow, by
/// water, not deeper than they root, and with their feet on the bed or the water.
#[test]
fn plants_stand_only_on_wet_ground() {
    let f = &valley().1;
    let (e, n) = stand(f);
    let h0 = f64::from(f.at(e, n).unwrap().ground);
    let p = build(f, e, n, h0, h0 + 1.7);
    let o = [(e / TILE_M).floor() * TILE_M, (n / TILE_M).floor() * TILE_M];
    let all: Vec<&Plant> = [&p.near, &p.mid, &p.far].into_iter().flatten().collect();
    assert!(all.len() > 1000, "{}", all.len());
    let (mut deep, mut drowned) = (0, 0);
    for q in &all {
        let w = f.at(o[0] + f64::from(q.pos[0]), o[1] + f64::from(q.pos[1])).unwrap();
        let sedge = q.id[1] & 15 == 2;
        assert!(if sedge { w.meadow } else { w.marsh } > 0.0, "{w:?}");
        assert!(w.still < 17.0 || w.sd < 27.0, "a plant {:.0} m from any water", w.still.min(w.sd));
        let water = if w.sd < 0.0 { w.river_h } else if w.still < 0.0 { w.still_h } else { f32::MIN };
        let foot = h0 + f64::from(q.pos[2]);
        assert!((foot - f64::from(w.bed().max(water))).abs() < 0.05, "foot {foot:.2} on {w:?}");
        drowned += usize::from(sedge && water - w.bed() > 0.2);
        deep += usize::from(water - w.bed() > 0.8);
    }
    assert!(deep * 100 < all.len() && drowned * 100 < all.len(), "of {} plants {deep} stand in more than 0.8 m of water, {drowned} sedges in more than 0.2 m", all.len());
}

/// "Grass is masked where the wet field's own cover passes 0.45": no two layers hold the same ground
/// in full. Reeds and sedge share a place, and wherever a closed stand of either grows the cover
/// that keeps grass out is over that line. The number is read from the grass layer.
#[test]
fn no_ground_is_claimed_twice() {
    let grass = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../grass/src/lib.rs")).unwrap();
    let mark = "r.marsh_cover(p) > ";
    let line: f32 = grass.split(mark).nth(1).and_then(|s| s.split_whitespace().next()?.parse().ok()).expect("grass asks marsh_cover");
    assert!((line - 0.45).abs() < 1e-6, "the ADR says 0.45, grass says {line}");
    let mut wet = 0;
    for (e, n, w) in places(&valley().1, 7.0) {
        assert!(w.marsh >= 0.0 && w.meadow >= 0.0 && w.marsh + w.meadow <= 1.01, "reeds and sedge hold {:.2} of the ground at {e:.0} {n:.0}", w.marsh + w.meadow);
        assert!((0.0..=1.0).contains(&w.cover()));
        if w.marsh.max(w.meadow) > line {
            wet += 1;
            assert!(w.cover() > line);
        }
        // a dry place far from water belongs to the grass and the steppe
        assert!(w.still < 25.0 || w.sd < 120.0 || w.cover() < 0.05, "{w:?}");
    }
    assert!(wet > 500, "{wet}");
}

/// "that margin is 0.06 m there", "Where [...] the grade is under 0.2 to 0.5 %": the river's height test.
#[test]
fn slow_reaches_have_an_exact_waterline() {
    let rivers = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../water-rivers/shaders/rivers.slang")).unwrap();
    assert!(rivers.contains("1.0 - smoothstep(0.002, 0.005, s.grade)") && rivers.contains("lerp(0.3, 0.03, exact)"));
    assert!((TEXEL_M - 4.0).abs() < 1e-9, "the ADR's field is 4 m");
}

/// Point 6: "-0.6 to 3.6 m, faded out 20 to 28 km from the camera. Terrain depth is kept."
#[test]
fn the_lake_margin_is_where_the_adr_says() {
    assert!(SRC.contains("if (h < -0.6 || h > 3.6)") && SRC.contains("smoothstep(20000.0, 28000.0,"));
    assert!(SRC.contains("o.depth = o.depth_copy = d;\n        if (!shore(q, foot, o))"));
}
