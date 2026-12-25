//! The furrowed bark (shaders/bark.slang) against the plain version it replaced, and the triangles of stems.
use std::process::Command;
use stw_trees_broadleaf::crown::library;
use stw_trees_broadleaf::grow::Vertex;
use stw_trees_broadleaf::species::SPECIES;

/// Lines printed by tests/bark.cpp with the shader's text compiled into it.
fn twin(shader: &str) -> Vec<Vec<f64>> {
    let dir = std::env::temp_dir().join(format!("stw-bark-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("bark.inc"), shader.replace("[unroll] ", "")).unwrap();
    std::fs::write(dir.join("bark.cpp"), include_str!("bark.cpp")).unwrap();
    let built = Command::new("c++").args(["-O2", "-std=c++17", "-fsingle-precision-constant", "bark.cpp", "-o", "bark"]).current_dir(&dir).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let out = Command::new(dir.join("bark")).output().unwrap();
    String::from_utf8(out.stdout).unwrap().lines().map(|l| l.split(' ').skip(1).map(|w| w.parse().unwrap()).collect()).collect()
}

/// One search gives the same height as the plain one. A trunk keeps its brightness, contrast and grain at every
/// distance, for at most a quarter of the hashes near and 62% of them past 13 m.
#[test]
fn bark_looks_the_same_for_a_fraction_of_the_searches() {
    let lines = twin(include_str!("../shaders/bark.slang"));
    let s = &lines[0];
    eprintln!("search: height differs by {} on average, {} at most; hashes {:.1} to {:.1}", s[0], s[1], s[2], s[3]);
    assert!(s[1] == 0.0 && s[2] == 14.0 && s[3] < 11.5, "{s:?}");
    assert_eq!(lines.len(), 17);
    for l in &lines[1..] {
        let (radius, away) = (l[0], l[1]);
        eprintln!(
            "stem {radius:4} m, {away:4} m away: hashes {:5.1} to {:4.1}, distances {:5.1} to {:4.1}, noise {:4.1} to {:4.1}; mean {:.4} to {:.4}, spread {:.4} to {:.4}, step {:.4} to {:.4}; change of a pixel {:.3}, at most {:.2}",
            l[2], l[3], l[4], l[5], l[6], l[7], l[8], l[9], l[10], l[11], l[12], l[13], l[14], l[15]
        );
        let share = |k: usize| l[k + 1] / l[k];
        for (k, limit) in [(8, 0.01), (10, 0.02), (12, 0.05)] {
            assert!((share(k) - 1.0).abs() < limit, "column {k} at {away} m: {} to {}", l[k], l[k + 1]);
        }
        assert!(l[2] == 0.0 || share(2) < if away < 6.0 { 0.25 } else if away < 13.0 { 0.45 } else { 0.62 }, "{away} m: hashes {} to {}", l[2], l[3]);
    }
}

/// Wood triangles per level, and those of stems over 18 cm: six sides where the lumps are not seen.
#[test]
fn stems_have_sides_by_their_width_on_screen() {
    for c in library() {
        let a = &c.arch;
        // (all, thick) triangles and the widest stem's radius (m).
        let count = |vs: &[Vertex], side: usize| {
            let (mut at, mut thick, mut widest) = (0, 0, 0u32);
            while at < vs.len() {
                let ring = vs[at..].iter().take_while(|v| v.uv[1] == 0.0).count();
                let len = ring + vs[at + ring..].iter().take_while(|v| v.uv != [0.0, 0.0]).count();
                if vs[at].meta > 180 {
                    assert_eq!(ring - 1, side, "{} m{}", SPECIES[a.species as usize].name, a.variant);
                    thick += 2 * side * (len / ring - 1);
                }
                widest = widest.max(vs[at].meta);
                at += len;
            }
            (thick, widest as f32 * 0.001)
        };
        let n: Vec<_> = [22, 11, 6].into_iter().enumerate().map(|(l, side)| (a.bark[l].triangles(), count(&a.bark[l].vertices, side))).collect();
        let r = n[0].1.1;
        if r <= 0.18 {
            continue;
        }
        eprintln!(
            "{:22} v{} stem {:.2} m, {:4.1} px at 350 px, {:3.1} at 70; wood {:?}, stems {:?}, with 22, 11, 11 sides {:?}",
            SPECIES[a.species as usize].name, a.variant, 2.0 * r, 700.0 * r / a.height_m, 140.0 * r / a.height_m,
            n.iter().map(|x| x.0).collect::<Vec<_>>(), n.iter().map(|x| x.1.0).collect::<Vec<_>>(),
            [n[0].1.0, n[1].1.0, n[2].1.0 * 11 / 6]
        );
    }
}
