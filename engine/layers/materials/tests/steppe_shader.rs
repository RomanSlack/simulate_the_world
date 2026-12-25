//! The steppe shader itself on the CPU: slangc turns it into C++ (tests/steppe_cpu), no GPU needed.

use std::path::{Path, PathBuf};
use std::process::Command;

#[test]
fn steppe_is_planet_fixed_and_even() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
        let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
        data.join("tools/slang/2026.23.1/bin/slangc") // as in build.rs
    });
    let run = |c: &mut Command| {
        let o = c.output().unwrap_or_else(|e| panic!("{c:?}: {e}"));
        let text = String::from_utf8_lossy(&[o.stdout, o.stderr].concat()).into_owned();
        assert!(o.status.success(), "{c:?}\n{text}");
        text
    };
    run(Command::new(slangc).arg(dir.join("tests/steppe_cpu/probe.slang")).args(["-target", "cpp", "-entry", "steppe_probe", "-stage", "compute", "-I"]).arg(dir.join("shaders")).arg("-I").arg(dir.join("../procgen-core/shaders")).arg("-o").arg(out.join("probe.cpp")));
    run(Command::new("c++").args(["-std=c++17", "-O1", "-w", "-I"]).arg(&out).arg(dir.join("tests/steppe_cpu/main.cpp")).arg("-o").arg(out.join("steppe_cpu")));
    println!("{}", run(&mut Command::new(out.join("steppe_cpu"))));
}
