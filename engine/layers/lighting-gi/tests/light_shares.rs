//! Runs `shaders/include/light_shares.slang` on the CPU: slangc turns the shader's own text into
//! C++ and tests/cpu/light_shares.cpp walks it from the camera outward. Every shadow and every
//! direction of ambient light must count once: not twice, not half.
use std::path::PathBuf;
use std::process::Command;

fn lines(kind: &str) -> Option<Vec<Vec<f32>>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("STW_DATA").unwrap_or_else(|| "/data/stw".into())).join("tools/slang/2026.23.1/bin/slangc")
    });
    if !slangc.is_file() || Command::new("c++").arg("--version").output().is_err() {
        eprintln!("skipped: no slangc or c++");
        return None;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(kind);
    std::fs::create_dir_all(&dir).unwrap();
    let (cpp, all, bin) = (dir.join("gen.cpp"), dir.join("all.cpp"), dir.join("light_shares"));
    let run = |c: &mut Command| {
        let o = c.output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8(o.stdout).unwrap()
    };
    run(Command::new(slangc).arg(root.join("tests/cpu/light_shares.slang")).args(["-target", "cpp", "-o"]).arg(&cpp));
    let text = std::fs::read_to_string(&cpp).unwrap() + &std::fs::read_to_string(root.join("tests/cpu/light_shares.cpp")).unwrap();
    std::fs::write(&all, text).unwrap();
    run(Command::new("c++").args(["-O1", "-w"]).arg(&all).arg("-o").arg(&bin));
    let out = run(&mut Command::new(&bin));
    Some(out.lines().filter_map(|l| l.strip_prefix(kind)).map(|l| l.split_whitespace().map(|t| t.parse().unwrap()).collect()).collect())
}

#[test]
fn a_shadow_counts_once_at_every_distance() {
    let Some(rows) = lines("sun") else { return };
    assert!(rows.len() > 30_000);
    let (mut old, mut leak) = (0.0f32, 0.0f32);
    for r in &rows {
        let [along, h, d, _, broad, traced, back, product, conifer] = r[..] else { panic!("{r:?}") };
        let at = format!("map along {along}, plant lets {h} through, {d} m");
        for (name, v) in [("broadleaf", broad), ("traced", traced), ("from the faded map", back)] {
            assert!((v - h).abs() < 2e-3, "{name}: {v}, {at}");
        }
        old = old.max((product - h).abs());
        // Never darker than the one plant; where the map ends before the trace is whole, a little brighter.
        assert!(conifer > h - 1e-4, "conifer twice: {conifer}, {at}");
        leak = leak.max(conifer - h);
    }
    eprintln!("largest error: product of faded terms {old:.3}, this rule 0 for broadleaves, {leak:.3} for conifers");
    assert!(old > 0.24, "the product was the fault this repairs: {old}");
    assert!(leak < 0.12, "conifers lose {leak} of their shadow at a hand-over");
}

#[test]
fn every_direction_of_ambient_light_counts_once() {
    let Some(rows) = lines("around") else { return };
    assert!(rows.len() > 900);
    let mut both = 0.0f32;
    for r in &rows {
        let [v0, v, on, sum, added] = r[..] else { panic!("{r:?}") };
        assert!((sum - 1.0).abs() < 1e-3, "{sum} at v0 {v0}, v {v}, probes {on}");
        both = both.max(added);
    }
    eprintln!("lit plain and probes added instead: up to {both:.2} of the light there is");
    assert!(both > 1.4);
}
