//! The field is stored in 256 m tiles; the border texels two neighbours share must agree, or
//! ponds and reed belts end in a straight line there.

use stw_water_rivers::Rivers;
use stw_water_rivers::planform::{CoursePoint, Oxbow, Planform};
use stw_wetland::field::{N, WetField};

/// A river product without baked channels: the field only reads `natural`.
fn empty_rivers(name: &str) -> Rivers {
    // Cargo's own folder for test files; every run writes the same bytes, so it is left there.
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("wetland-borders-{name}"));
    std::fs::create_dir_all(&dir).unwrap();
    let json = format!(
        r#"{{"format":"{}","anchor_lat":40.6,"anchor_lon":-111.9,"cell_m":32,"pad_m":32,"grid":{{"cols":1,"rows":1,"e0":0,"n0":0}},"reaches":[],"mouths":[]}}"#,
        stw_water_rivers::FORMAT
    );
    std::fs::write(dir.join("rivers.json"), json).unwrap();
    std::fs::write(dir.join("segments.f32"), []).unwrap();
    std::fs::write(dir.join("cell_start.u32"), [0u8; 8]).unwrap();
    std::fs::write(dir.join("cell_items.u32"), []).unwrap();
    Rivers::open(&dir).unwrap()
}

/// Largest step of marsh and meadow density between two tiles that store the same texel, where
/// there is still water within 40 m, and how many texels differ by more than 0.1.
fn seams(f: &WetField) -> (f32, usize, usize) {
    let slot = |i: usize, j: usize| if i < f.cols && j < f.rows { f.slots[j * f.cols + i] as usize } else { 0 };
    let (mut worst, mut bad, mut seen) = (0.0f32, 0, 0);
    for (j, i) in (0..f.rows).flat_map(|j| (0..f.cols).map(move |i| (j, i))) {
        for (di, dj) in [(1, 0), (0, 1)] {
            let (s, t) = (slot(i, j), slot(i + di, j + dj));
            if s == 0 || t == 0 {
                continue;
            }
            for k in 0..N {
                for o in 0..2 {
                    let at = |s: usize, along: usize| (s - 1) * N * N + if di == 1 { k * N + along } else { along * N + k };
                    let (p, q) = (at(s, N - 2 + o), at(t, o));
                    if f.a[p][3].min(f.a[q][3]).to_f32() > 40.0 {
                        continue;
                    }
                    let d = [2, 3].map(|c| (f.b[p][c].to_f32() - f.b[q][c].to_f32()).abs());
                    let d = d[0].max(d[1]);
                    worst = worst.max(d);
                    bad += usize::from(d > 0.1);
                    seen += 1;
                }
            }
        }
    }
    (worst, bad, seen)
}

fn field(name: &str, oxbows: Vec<Oxbow>, n0: f64) -> WetField {
    let mut r = empty_rivers(name);
    let course = (0..1000).map(|i| CoursePoint { e: 40.0, n: n0 + 6.0 * f64::from(i), h: 1280.0, half_width: 11.0, bend: 0.0, chain: 6.0 * f64::from(i) }).collect();
    r.natural = Planform { course, oxbows, marsh: None };
    WetField::build(&r, &|_, _| 1281.0)
}

#[test]
fn ponds_do_not_end_at_a_tile_border_where_the_corridor_widens() {
    let (worst, bad, seen) = seams(&field("corridor", vec![], 17_000.0));
    eprintln!("corridor: worst step {worst}, {bad} of {seen} shared texels");
    assert!(seen > 1000 && worst < 0.02, "{bad} of {seen} shared texels differ, by up to {worst}");
}

#[test]
fn a_long_loop_does_not_end_at_a_tile_border() {
    // A neck cut-off 900 m long, as neck_cutoffs leaves them.
    let pts = (0..150).map(|i| (300.0, 2000.0 + 6.0 * f64::from(i), 9.9)).collect();
    let (worst, bad, seen) = seams(&field("loop", vec![Oxbow { pts, h: 1280.6, fill: 0.2 }], 0.0));
    eprintln!("loop: worst step {worst}, {bad} of {seen} shared texels");
    assert!(seen > 1000 && worst < 0.02, "{bad} of {seen} shared texels differ, by up to {worst}");
}
