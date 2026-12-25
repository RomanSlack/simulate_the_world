//! Compiles the local-weather shaders to SPIR-V in `$OUT_DIR` (ADR 0001).
//! Same toolchain lookup as `layers/clouds/build.rs`.
use std::path::PathBuf;
use std::process::Command;

const SLANG_VERSION: &str = "2026.23.1"; // pinned in ADR 0001

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    for p in ["shaders", "../atmosphere/shaders", "../clouds/shaders"] {
        println!("cargo:rerun-if-changed={p}");
    }
    println!("cargo:rerun-if-env-changed=SLANGC");
    println!("cargo:rerun-if-env-changed=STW_DATA");
    let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
        let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
        data.join("tools/slang").join(SLANG_VERSION).join("bin/slangc")
    });
    assert!(slangc.is_file(), "stw-weather: slangc not found at {}", slangc.display());
    for m in ["air_map", "air"] {
        let r = Command::new(&slangc)
            .arg(root.join(format!("shaders/{m}.slang")))
            .args(["-target", "spirv", "-O2", "-matrix-layout-column-major", "-fvk-use-entrypoint-name"])
            .arg("-I").arg(root.join("../atmosphere/shaders"))
            .arg("-I").arg(root.join("../clouds/shaders"))
            .arg("-o").arg(out.join(format!("{m}.spv")))
            .output()
            .unwrap_or_else(|e| panic!("failed to run {}: {e}", slangc.display()));
        assert!(r.status.success(), "slangc failed on {m}.slang:\n{}{}", String::from_utf8_lossy(&r.stdout), String::from_utf8_lossy(&r.stderr));
    }
}
