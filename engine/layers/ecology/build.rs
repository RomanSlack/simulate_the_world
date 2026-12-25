//! Compiles the parity kernel `shaders/test_field.slang` (which includes the published module
//! `shaders/ecology.slang`) to SPIR-V in `$OUT_DIR` (ADR 0001: Slang -> SPIR-V -> naga).
//! slangc is found like terrain's build script: `$SLANGC`, else
//! `$STW_DATA/tools/slang/<pinned>/bin/slangc`.

use std::path::PathBuf;
use std::process::Command;

const SLANG_VERSION: &str = "2026.23.1"; // pinned in ADR 0001

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=shaders");
    println!("cargo:rerun-if-changed=../procgen-core/shaders/procgen.slang");
    println!("cargo:rerun-if-env-changed=SLANGC");
    println!("cargo:rerun-if-env-changed=STW_DATA");
    let slangc = std::env::var_os("SLANGC")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            let data = std::env::var_os("STW_DATA")
                .map(PathBuf::from)
                .unwrap_or_else(|| "/data/stw".into());
            data.join("tools/slang")
                .join(SLANG_VERSION)
                .join("bin/slangc")
        });
    assert!(
        slangc.is_file(),
        "stw-ecology: slangc not found at {} (see terrain build.rs)",
        slangc.display()
    );
    let result = Command::new(&slangc)
        .arg(root.join("shaders/test_field.slang"))
        .args([
            "-entry",
            "field_main",
            "-stage",
            "compute",
            "-target",
            "spirv",
            "-O2",
            "-fvk-use-entrypoint-name",
        ])
        .arg("-I")
        .arg(root.join("shaders"))
        .arg("-o")
        .arg(out.join("test_field.spv"))
        .output()
        .unwrap_or_else(|e| panic!("failed to run {}: {e}", slangc.display()));
    assert!(
        result.status.success(),
        "slangc failed on test_field.slang:\n{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    // season.surface (proposed ADR 0130)
    let result = Command::new(&slangc)
        .arg(root.join("shaders/season_surface.slang"))
        .args(["-target", "spirv", "-O2", "-matrix-layout-column-major", "-fvk-use-entrypoint-name"])
        .arg("-I")
        .arg(root.join("shaders"))
        .arg("-I")
        .arg(root.join("../procgen-core/shaders"))
        .arg("-o")
        .arg(out.join("season_surface.spv"))
        .output()
        .unwrap_or_else(|e| panic!("failed to run {}: {e}", slangc.display()));
    assert!(
        result.status.success(),
        "slangc failed on season_surface.slang:\n{}{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
}
