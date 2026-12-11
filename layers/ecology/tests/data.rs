//! ecology-0005 on the built field (tools/build_field.py): the reader reproduces the builder's
//! cells, and every coarser level is the area-weighted mean of its children (pyramid test).
//! Skipped with a notice when no build exists on this machine.

mod common;
use common::{field_crop, real_field_dir};
use stw_ecology::pyramid::{check_cover_level, inside, leaf_masses, state_matches};
use stw_ecology::{COARSEST_LEVEL, CommunityField, LEAF_LEVEL};
use stw_procgen_core::pcg4d;

#[test]
fn reader_reproduces_builder_samples() {
    let Some(dir) = real_field_dir() else { return };
    let f = CommunityField::load(&dir).unwrap();
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("samples.json")).unwrap()).unwrap();
    let face = v["face"].as_u64().unwrap() as u32;
    let mut n = 0;
    for s in v["samples"].as_array().unwrap() {
        let level = s["level"].as_u64().unwrap() as u8;
        let (i, j) = (
            s["i"].as_u64().unwrap() as u32,
            s["j"].as_u64().unwrap() as u32,
        );
        let sh = 32 - level as u32;
        // any finest-unit point inside the cell
        let (pi, pj) = (
            (i << sh) | (pcg4d([i, j, 1, 2])[0] & ((1u64 << sh) - 1) as u32),
            j << sh,
        );
        assert_eq!(
            f.state_word(face, pi, pj, level),
            s["state"].as_u64().unwrap() as u32,
            "state at level {level} ({i}, {j})"
        );
        let cover: Vec<u16> = s["cover"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_u64().unwrap() as u16)
            .collect();
        assert_eq!(
            f.cover_words(face, pi, pj, level).unwrap().to_vec(),
            cover,
            "cover at level {level} ({i}, {j})"
        );
        n += 1;
    }
    println!("{n} builder samples reproduced from {}", dir.display());
    assert!(n > 1000);
}

#[test]
fn pyramid_levels_are_area_weighted_means_of_their_children() {
    let Some(dir) = real_field_dir() else { return };
    let f = CommunityField::load(&dir).unwrap();
    let crop = field_crop(&dir);
    println!("{} (crop {crop:?})", dir.display());
    let mut total = 0u64;
    for level in COARSEST_LEVEL..LEAF_LEVEL {
        let r = check_cover_level(&f, level, crop);
        println!(
            "cover level {level}: {} cells, max |stored - area-weighted mean| = {:.6} Q16, round-half-up mismatches {}, validity mismatches {}",
            r.cells, r.max_abs_err, r.rule_mismatches, r.validity_mismatches
        );
        assert!(r.max_abs_err <= 0.5 + 1e-6, "level {level}");
        assert_eq!(r.validity_mismatches, 0, "level {level}");
        assert_eq!(r.rule_mismatches, 0, "level {level}");
        total += r.cells;
    }
    assert!(total > 0);
}

#[test]
fn coarse_states_are_the_largest_leaf_area_fractions() {
    let Some(dir) = real_field_dir() else { return };
    let f = CommunityField::load(&dir).unwrap();
    let crop = field_crop(&dir);
    for level in COARSEST_LEVEL..LEAF_LEVEL {
        let set = &f.state[&level];
        let face = set.keys[0].0;
        // sample cells of the stored extent (of the crop, if cropped)
        let s = (LEAF_LEVEL - level) as u32;
        let [i0, j0, i1, j1] = crop.map_or_else(
            || {
                let k = &set.keys;
                [
                    k.iter().map(|k| k.1).min().unwrap() * 64,
                    k.iter().map(|k| k.2).min().unwrap() * 64,
                    (k.iter().map(|k| k.1).max().unwrap() + 1) * 64,
                    (k.iter().map(|k| k.2).max().unwrap() + 1) * 64,
                ]
            },
            |[a, b, c, d]| [a.div_ceil(1 << s), b.div_ceil(1 << s), c >> s, d >> s],
        );
        let n = if level >= 18 { 400 } else { 100 };
        let (mut checked, mut bad) = (0, 0);
        for k in 0..n {
            let r = pcg4d([k, level as u32, 77, 5]);
            let (i, j) = (i0 + r[1] % (i1 - i0), j0 + r[2] % (j1 - j0));
            debug_assert!(inside(crop, level, i, j));
            let stored = f.stored_state(level, face, i, j);
            let m = leaf_masses(&f, level, face, i, j);
            if m.is_empty() {
                continue;
            }
            checked += 1;
            bad += !state_matches(stored, &m) as u32;
        }
        println!(
            "state level {level}: {checked} sampled cells, {bad} not the top-2 leaf area fractions"
        );
        assert!(checked > 0, "level {level}");
        assert_eq!(bad, 0, "level {level}");
    }
}
