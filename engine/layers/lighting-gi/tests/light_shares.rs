//! Runs `shaders/include/light_shares.slang` on the CPU: slangc turns the shader's own text into
//! C++ and tests/cpu/light_shares.cpp walks it from the camera outward. Every shadow and every
//! direction of ambient light must count once: not twice, not half.
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

/// What the driver prints, built and run once for all tests.
fn output() -> Option<String> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("STW_DATA").unwrap_or_else(|| "/data/stw".into())).join("tools/slang/2026.23.1/bin/slangc")
    });
    if !slangc.is_file() || Command::new("c++").arg("--version").output().is_err() {
        eprintln!("skipped: no slangc or c++");
        return None;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("light_shares");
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
    Some(run(&mut Command::new(&bin)))
}

fn lines(kind: &str) -> Option<Vec<Vec<f32>>> {
    static OUT: OnceLock<Option<String>> = OnceLock::new();
    let out = OUT.get_or_init(output).as_ref()?;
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
    eprintln!("ADR 0300 and 0171 as they merge: up to {both:.2} of the light there is");
    assert!(both > 1.4);
}

/// A leaf drops its own crown path exactly as the sun map takes over: the same place, the same share.
#[test]
fn leaves_and_resolve_agree_where_the_sun_map_is() {
    let map = include_str!("../../trees-broadleaf/src/pass.rs");
    for line in [
        "let right = sun.cross(if sun.z.abs() < 0.95 { DVec3::Z } else { DVec3::Y }).normalize();",
        "(v / half).extend(",
        "sun_matrix(camera, DVec3::ZERO, sun, 256.0)",
        "DMat4::from_cols(axis(right), axis(sun.cross(right)),",
    ] {
        assert!(map.contains(line), "sun_matrix changed, and sun_map_place did not: {line}");
    }
    let Some(rows) = lines("place") else { return };
    assert_eq!(rows.len(), 400);
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (mut inside, mut corner) = (0, 0);
    for r in &rows {
        let (s, p) = ([r[0], r[1], r[2]], [r[3], r[4], r[5]]);
        let c = cross(s, if s[2].abs() < 0.95 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] });
        let right = c.map(|v| v / dot(c, c).sqrt());
        let (x, y) = (dot(p, right) / 256.0, dot(p, cross(s, right)) / 256.0);
        assert!((x - r[6]).abs() < 1e-4 && (y - r[7]).abs() < 1e-4, "{r:?}: {x} {y}");
        inside += (r[8] == 1.0) as u32;
        corner += (r[8] == 1.0 && x.hypot(y) * 256.0 > 250.0) as u32;
    }
    // In the corners the map holds the crown whole, and the old round fade at 205 to 250 m gave it twice.
    assert!(inside > 50 && corner > 5, "{inside} {corner}");
}
