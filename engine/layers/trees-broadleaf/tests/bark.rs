//! The furrowed bark (shaders/bark.slang) against the plain version it replaced.
use std::process::Command;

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
