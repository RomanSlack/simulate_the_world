//! A crop of another place joins the field where the field has no data, and never replaces any.
use stw_ecology::PageSet;
use stw_ecology::field::{CommunityField, NODATA_WORD, pack_state};

fn page(level: u8, keys: &[(u32, u32, u32)], word: impl Fn(usize) -> u32) -> PageSet {
    let data = keys.iter().flat_map(|_| (0..4096).map(&word)).collect();
    PageSet { level, words: 1, keys: keys.to_vec(), data }
}

#[test]
fn a_far_region_joins_the_field() {
    let root = std::env::temp_dir().join(format!("stw-ecology-regions-{}", std::process::id()));
    let (home, regions) = (root.join("home"), root.join("regions"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(regions.join("far")).unwrap();
    let (near, far) = (pack_state(7, 7, 255), pack_state(25, 25, 255));
    page(20, &[(4, 10, 10)], |_| near).write(&home.join("S20.pages")).unwrap();
    page(20, &[(4, 10, 10), (4, 900, 900)], |_| far).write(&regions.join("far/S20.pages")).unwrap();
    // one coarse page spans both places, home has data in its first half only
    page(12, &[(4, 0, 0)], |c| if c < 2048 { near } else { NODATA_WORD }).write(&home.join("S12.pages")).unwrap();
    page(12, &[(4, 0, 0)], |_| far).write(&regions.join("far/S12.pages")).unwrap();

    let at = |f: &CommunityField, p: u32| f.stored_state(20, 4, p * 64 + 5, p * 64 + 9);
    let coarse = |f: &CommunityField| f.state[&12].data.clone();
    let alone = CommunityField::load_with_regions(&home, &root.join("none")).unwrap();
    assert_eq!((at(&alone, 10), at(&alone, 900)), (near, NODATA_WORD));
    let both = CommunityField::load_with_regions(&home, &regions).unwrap();
    assert_eq!((at(&both, 10), at(&both, 900)), (near, far));
    assert!(coarse(&both).iter().enumerate().all(|(c, &w)| w == if c < 2048 { near } else { far }));
}
