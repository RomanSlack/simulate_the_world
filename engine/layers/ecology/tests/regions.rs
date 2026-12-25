//! A crop of another place joins the field where the field has no pages, and never replaces one.
use stw_ecology::PageSet;
use stw_ecology::field::{CommunityField, NODATA_WORD, pack_state};

fn page(level: u8, keys: &[(u32, u32, u32)], id: u32) -> PageSet {
    PageSet { level, words: 1, keys: keys.to_vec(), data: vec![pack_state(id, id, 255); keys.len() * 4096] }
}

#[test]
fn a_far_region_joins_the_field() {
    let root = std::env::temp_dir().join(format!("stw-ecology-regions-{}", std::process::id()));
    let (home, regions) = (root.join("home"), root.join("regions"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(regions.join("far")).unwrap();
    page(20, &[(4, 10, 10)], 7).write(&home.join("S20.pages")).unwrap();
    page(20, &[(4, 10, 10), (4, 900, 900)], 25).write(&regions.join("far/S20.pages")).unwrap();

    let at = |f: &CommunityField, p: u32| f.stored_state(20, 4, p * 64 + 5, p * 64 + 9);
    let alone = CommunityField::load_with_regions(&home, &root.join("none")).unwrap();
    assert_eq!((at(&alone, 10), at(&alone, 900)), (pack_state(7, 7, 255), NODATA_WORD));
    let both = CommunityField::load_with_regions(&home, &regions).unwrap();
    assert_eq!((at(&both, 10), at(&both, 900)), (pack_state(7, 7, 255), pack_state(25, 25, 255)));
}
