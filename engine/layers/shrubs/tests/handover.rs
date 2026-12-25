//! Shrub cover this layer shows per community, against what the grass layer assumes for the
//! same ground, and whether the community fields the plant layers load agree
//! (docs/research/handover-audit.md). Prints with `--nocapture`; skipped without data.
use std::collections::BTreeMap;
use stw_ecology::{CommunityField, field::unpack_state};
use stw_shrubs::{FORM_STRIDE, ShrubCover, canopy_share, forms_table};

#[test]
fn shrub_cover_and_community_fields() {
    let root = CommunityField::default_dir();
    let (Ok(cover), Ok(stand)) = (ShrubCover::open(&ShrubCover::default_dir()), CommunityField::load(&root.join("wasatch"))) else {
        eprintln!("no shrub cover or community field: skipped");
        return;
    };
    let forms = forms_table();
    let names = stw_ecology::table::communities();
    let mut sum: BTreeMap<u32, (u32, f64, f64)> = BTreeMap::new();
    for cj in 0..cover.nj {
        for ci in 0..cover.ni {
            let (i, j) = (cover.ci0 + ci, cover.cj0 + cj);
            let Some(c) = cover.cell(cover.face, i, j) else { continue };
            let w = stand.state_word(cover.face, i << 14 | 0x2000, j << 14 | 0x2000, 18);
            let (id, _, _) = unpack_state(w);
            let row = id as usize * FORM_STRIDE;
            let Some(f) = forms.get(row).filter(|f| f[2] > 0.5) else { continue };
            let s = canopy_share(c[0], c[1], c[2], f[0]) as f64;
            let e = sum.entry(id).or_default();
            *e = (e.0 + 1, e.1 + s, e.2 + (s > 0.03) as u32 as f64);
        }
    }
    println!("community | cells | mean lidar cover | share of cells over 0.03 | table cover");
    for (id, (n, s, over)) in &sum {
        println!("{id:2} {:56} | {n:6} | {:.3} | {:.2} | {:.2}", names[*id as usize].name, s / *n as f64, over / *n as f64, forms[*id as usize * FORM_STRIDE][1]);
    }
    for other in ["", "valley"] {
        let Ok(f) = CommunityField::load(&root.join(other)) else { continue };
        for level in [14u8, 18, 19, 20, 21] {
            let (mut n, mut same) = (0u32, 0u32);
            for cj in (0..cover.nj).step_by(7) {
                for ci in (0..cover.ni).step_by(7) {
                    let (i, j) = ((cover.ci0 + ci) << 14 | 0x2000, (cover.cj0 + cj) << 14 | 0x2000);
                    let sh = 32 - level as u32;
                    let (a, b) = (f.stored_state(level, cover.face, i >> sh, j >> sh), stand.stored_state(level, cover.face, i >> sh, j >> sh));
                    let has = |w| stw_ecology::CommunityState::from_word(w).has_data();
                    if has(a) && has(b) {
                        n += 1;
                        same += (unpack_state(a).0 == unpack_state(b).0) as u32;
                    }
                }
            }
            if n > 0 {
                println!("field {:?} against wasatch, level {level}: {n} cells, same leading community {:.3}", other, same as f64 / n as f64);
            }
        }
    }
}
