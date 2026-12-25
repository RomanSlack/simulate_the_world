//! ecology-0005: community table, integer interpolation and page format (no data needed).

mod common;
use common::*;
use stw_ecology::field::{NODATA_WORD, W_WATER, cell_centre, leaf_coord};
use stw_ecology::{NO_DATA, PageSet, WATER, communities, interp_state, pack_state, unpack_state};
use stw_procgen_core::noise::LatticePoint;

#[test]
fn community_table_matches_the_data_tables() {
    let c = communities();
    assert_eq!(c.len(), 57, "communities.csv has 57 BpS models");
    for (k, x) in c.iter().enumerate() {
        assert_eq!(x.id as usize, k);
        let sum: u32 = x.cover_q16.iter().map(|&v| v as u32).sum();
        assert!(sum <= 65536, "{}: cover sum {sum}", x.model_code);
        if x.nonvegetated {
            assert_eq!(sum, 0);
        }
    }
    assert!(
        (c.len() as u32) < W_WATER,
        "ids must fit the 10-bit state word"
    );
    assert_eq!(c[0].model_code, "11260_6_12_17_18_28");
    assert!(c.iter().any(|x| x.raster_values.len() > 1));
}

#[test]
fn leaf_coordinates_bracket_the_point() {
    // a point at a leaf centre lies on leaf k with fraction 0
    for k in [0u32, 1, 77, (1 << 21) - 1] {
        let c = k * 2048 + 1024;
        assert_eq!(leaf_coord(c), (k as i64, 0));
        assert_eq!(cell_centre(c, 21), c);
    }
    // just before a centre: previous leaf, fraction 255
    assert_eq!(leaf_coord(5 * 2048 + 1023), (4, 255));
    assert_eq!(leaf_coord(0), (-1, 128));
    assert_eq!(cell_centre(12345, 32), 12345);
    assert_eq!(cell_centre(0, 22), 512);
}

#[test]
fn interp_reproduces_a_single_leaf_and_breaks_ties_by_id() {
    for w0 in 128..255 {
        let s = pack_state(3, 9, w0);
        assert_eq!(interp_state(&[s, 0, 0, 0], &[65536, 0, 0, 0]), s);
    }
    // pure cells are canonical (id1 == id0); a zero-weight second id is dropped
    assert_eq!(
        interp_state(&[pack_state(3, 3, 255), 0, 0, 0], &[65536, 0, 0, 0]),
        pack_state(3, 3, 255)
    );
    assert_eq!(
        interp_state(&[pack_state(3, 9, 255), 0, 0, 0], &[65536, 0, 0, 0]),
        pack_state(3, 3, 255)
    );
    // equal masses of ids 4 and 2: lower id first
    let a = pack_state(4, 4, 255);
    let b = pack_state(2, 2, 255);
    assert_eq!(
        unpack_state(interp_state(&[a, b, 0, 0], &[100, 100, 0, 0])),
        (2, 4, 128)
    );
    // no data corners carry no mass
    assert_eq!(interp_state(&[NODATA_WORD; 4], &[16384; 4]), NODATA_WORD);
    assert_eq!(
        interp_state(
            &[a, NODATA_WORD, NODATA_WORD, NODATA_WORD],
            &[1, 30000, 30000, 5536]
        ),
        pack_state(4, 4, 255)
    );
}

#[test]
fn interp_masses_cannot_overflow() {
    // worst case: all weight on one corner, two communities
    let s = pack_state(1021, 1020, 128);
    let r = interp_state(&[s; 4], &[16384; 4]);
    assert_eq!(unpack_state(r), (1021, 1020, 128));
}

#[test]
fn levels_up_to_21_read_pages_and_finer_levels_blend_neighbours() {
    let f = synthetic_field();
    let leaves = &f.state[&21];
    let mut finer_ids_outside = 0;
    for n in 0..20_000u32 {
        let i = (PI0 * 64 + 8 + h(n, 0, 50) % (NP * 64 - 16)) << 11 | (h(n, 1, 50) & 2047);
        let j = (PJ0 * 64 + 8 + h(n, 2, 50) % (NP * 64 - 16)) << 11 | (h(n, 3, 50) & 2047);
        let p = LatticePoint {
            face: 4,
            i,
            j,
            sub: [0.0; 2],
        };
        let leaf = leaves.cell(4, i >> 11, j >> 11).unwrap()[0];
        assert_eq!(f.state_word(4, i, j, 21), leaf);
        for level in 18u8..=20 {
            let s = 32 - level as u32;
            assert_eq!(
                f.state_word(4, i, j, level),
                f.state[&level].cell(4, i >> s, j >> s).unwrap()[0]
            );
        }
        // finer levels: ids come from the 3 x 3 leaves around
        for level in 22u8..=26 {
            let st = f.community_at(p, level);
            let mut near = vec![];
            for dj in -1i64..=1 {
                for di in -1i64..=1 {
                    let w = f.stored_state(
                        21,
                        4,
                        ((i >> 11) as i64 + di) as u32,
                        ((j >> 11) as i64 + dj) as u32,
                    );
                    let (a, b, _) = unpack_state(w);
                    near.extend([a, b]);
                }
            }
            let map = |x: u16| if x == WATER { W_WATER } else { x as u32 };
            if st.ids[0] != NO_DATA
                && !(near.contains(&map(st.ids[0])) && near.contains(&map(st.ids[1])))
            {
                finer_ids_outside += 1;
            }
            assert!(st.ids[0] == NO_DATA || st.w0_q8 >= 128);
        }
    }
    assert_eq!(finer_ids_outside, 0);
}

#[test]
fn a_level_22_cell_agrees_with_its_parent_leaf_when_neighbours_agree() {
    let f = synthetic_field();
    let mut checked = 0;
    for j in PJ0 * 64 + 1..PJ0 * 64 + NP * 64 - 1 {
        for i in PI0 * 64 + 1..PI0 * 64 + NP * 64 - 1 {
            let w = f.stored_state(21, 4, i, j);
            let same = (-1i64..=1).all(|dj| {
                (-1i64..=1).all(|di| {
                    f.stored_state(21, 4, (i as i64 + di) as u32, (j as i64 + dj) as u32) == w
                })
            });
            if !same || w == NODATA_WORD {
                continue;
            }
            for q in 0..4u32 {
                let (ci, cj) = ((2 * i + (q & 1)) << 10, (2 * j + (q >> 1)) << 10);
                assert_eq!(f.state_word(4, ci, cj, 22), w);
            }
            checked += 1;
        }
    }
    assert!(checked > 100, "{checked}");
}

#[test]
fn page_files_round_trip() {
    let f = synthetic_field();
    let dir = std::env::temp_dir().join(format!("stw-ecology-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (l, s) in &f.state {
        s.write(&dir.join(format!("S{l:02}.pages"))).unwrap();
    }
    for (l, s) in &f.cover {
        s.write(&dir.join(format!("C{l:02}.pages"))).unwrap();
    }
    let g = stw_ecology::CommunityField::load(&dir).unwrap();
    for l in 18u8..=21 {
        assert_eq!(g.state[&l].keys, f.state[&l].keys);
        assert_eq!(g.state[&l].data, f.state[&l].data);
    }
    let _ = PageSet::read(&dir.join("S21.pages")).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn area_weights_match_wgs84_cell_areas_between_siblings() {
    use stw_ecology::pyramid::cell_area_weight;
    use stw_planet_shape::cube::{CellKey, cell_metrics};
    // parents around the Dive AOI on face 4 (level-21 leaf i ~ 52,000..67,000, j ~ 532,000..547,000)
    let mut worst = 0f64;
    for level in 13u8..=21 {
        let s = 21 - level as u32;
        for n in 0..200u32 {
            let i = (52_224 + h(n, level as u32, 9) % 15_000) >> s;
            let j = (531_968 + h(n, level as u32, 10) % 15_000) >> s;
            let (pi, pj) = (i & !1, j & !1);
            let kids = [(pi, pj), (pi + 1, pj), (pi, pj + 1), (pi + 1, pj + 1)];
            let a: Vec<f64> = kids
                .iter()
                .map(|&(x, y)| cell_area_weight(level, x, y))
                .collect();
            let b: Vec<f64> = kids
                .iter()
                .map(|&(x, y)| {
                    let (ds, dt, ang) = cell_metrics(CellKey::new(4, level, x, y));
                    ds * dt * ang.sin()
                })
                .collect();
            let (sa, sb) = (a.iter().sum::<f64>(), b.iter().sum::<f64>());
            for k in 0..4 {
                worst = worst.max((a[k] / sa - b[k] / sb).abs());
            }
        }
    }
    println!(
        "max |sibling weight (unit sphere) - sibling weight (WGS84, planet-shape)| over levels 13..21: {worst:.2e}"
    );
    // 1e-5 of a weight moves a Q16 cover mean by at most 0.66 units of 65,536
    assert!(worst < 1e-5, "{worst}");
}

/// Files still being copied, or cut short, must not load as a field: the trees read level 21
/// and a missing level counts as "no data", so the picture had no trees and nothing said why.
#[test]
fn an_incomplete_page_folder_does_not_load() {
    let dir = std::env::temp_dir().join(format!("stw-ecology-files-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = |l: u8| dir.join(format!("S{l:02}.pages"));
    for l in 12..=21 {
        PageSet { level: l, words: 1, keys: vec![(4, 0, 0)], data: vec![7; 4096] }.write(&file(l)).unwrap();
    }
    let load = || stw_ecology::CommunityField::load(&dir).map(|_| ()).map_err(|e| e.to_string());
    assert_eq!(load(), Ok(()));
    let whole = std::fs::read(file(21)).unwrap();
    for bad in [&whole[..whole.len() - 1], &whole[..10], &[&whole[..], &[0; 4]].concat()] {
        std::fs::write(file(21), bad).unwrap();
        assert!(load().unwrap_err().contains("S21.pages"), "{:?}", load());
    }
    std::fs::write(file(21), &whole).unwrap();
    std::fs::rename(file(21), dir.join("later")).unwrap();
    assert_eq!(load(), Ok(()));
    let e = stw_ecology::CommunityField::load_to(&dir, 21).unwrap_err().to_string();
    assert!(e.contains("S21.pages"), "{e}");
    assert!(stw_ecology::CommunityField::load_to(&dir, 20).is_ok());
    std::fs::rename(dir.join("later"), file(21)).unwrap();
    std::fs::rename(file(15), dir.join("later")).unwrap();
    assert!(load().unwrap_err().contains("S15.pages"), "{:?}", load());
    std::fs::rename(dir.join("later"), file(15)).unwrap();
    std::fs::write(dir.join("index.json"), r#"{"files":[{"file":"S12.pages"},{"file":"C12.pages"}]}"#).unwrap();
    assert!(load().unwrap_err().contains("C12.pages"), "{:?}", load());
    std::fs::remove_dir_all(&dir).unwrap();
}
