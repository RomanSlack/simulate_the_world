//! Runs a compute shader without a GPU: slangc turns it into C++, the system compiler builds it
//! together with a small driver that feeds it from files.

use std::path::{Path, PathBuf};
use std::process::Command;

pub fn run(cmd: &mut Command) {
    let o = cmd.output().unwrap_or_else(|e| panic!("{cmd:?}: {e}"));
    assert!(o.status.success(), "{cmd:?}\n{}", String::from_utf8_lossy(&o.stderr));
}

/// A file in the target folder; the next run writes over it.
pub fn tmp(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
}

/// The program `driver` (in tests/cpu) with entry point `entry` of `shader` (from the crate) in it.
pub fn build(shader: &str, entry: &str, driver: &str) -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
        let data = std::env::var_os("STW_DATA").map_or_else(|| "/data/stw".into(), PathBuf::from);
        data.join("tools/slang/2026.23.1/bin/slangc") // as build.rs
    });
    let (cpp, exe) = (tmp(entry).with_extension("cpp"), tmp(entry));
    let mut c = Command::new(slangc);
    c.arg(here.join(shader)).args(["-target", "cpp", "-entry", entry, "-stage", "compute", "-o"]).arg(&cpp);
    for inc in ["shaders", "../materials/shaders/include", "../procgen-core/shaders"] {
        c.arg("-I").arg(here.join(inc));
    }
    run(&mut c);
    run(Command::new("c++")
        .args(["-std=c++17", "-O2", "-w", "-pthread"])
        .arg(format!("-DKERNEL=\"{}\"", cpp.display()))
        .arg(here.join("tests/cpu").join(driver))
        .arg("-o")
        .arg(&exe));
    let _ = std::fs::remove_file(cpp);
    exe
}
