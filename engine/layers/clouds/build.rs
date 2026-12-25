//! Compiles the cloud passes' Slang shaders (clouds-0006) to SPIR-V in `$OUT_DIR`, loaded
//! through naga (ADR 0001: Slang -> SPIR-V -> naga). The march and reconstruct passes include
//! the atmosphere's published shader functions (`layers/atmosphere/shaders/atmosphere_frame.slang`).
//! The parity kernel `test_density.slang` keeps its committed SPIR-V (`gen-shaders.sh`).
//!
//! slangc is found via `$SLANGC`, else `$STW_DATA/tools/slang/<pinned>/bin/slangc`
//! (`$STW_DATA` defaults to `/data/stw`).

use std::path::PathBuf;
use std::process::Command;

const SLANG_VERSION: &str = "2026.23.1"; // pinned in ADR 0001
const MODULES: &[&str] = &["bake", "march", "reconstruct", "composite", "field_probe", "clip_probe", "bench", "shadow", "shadow_old", "march_old"];

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let dir = root.join("shaders");
    let atmo = root.join("../atmosphere/shaders");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=shaders");
    println!("cargo:rerun-if-changed=../atmosphere/shaders");
    println!("cargo:rerun-if-env-changed=SLANGC");
    println!("cargo:rerun-if-env-changed=STW_DATA");
    let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
        let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
        data.join("tools/slang").join(SLANG_VERSION).join("bin/slangc")
    });
    if !slangc.is_file() {
        panic!("\n\nstw-clouds: slangc not found at {}. Install Slang {SLANG_VERSION} (ADR 0001) or set SLANGC.\n\n", slangc.display());
    }
    for m in MODULES {
        let result = Command::new(&slangc)
            .arg(dir.join(format!("{m}.slang")))
            .args(["-target", "spirv", "-O2", "-matrix-layout-column-major", "-fvk-use-entrypoint-name", "-I"])
            .arg(&dir)
            .arg("-I")
            .arg(&atmo)
            .arg("-o")
            .arg(out.join(format!("{m}.spv")))
            .output()
            .unwrap_or_else(|e| panic!("failed to run {}: {e}", slangc.display()));
        if !result.status.success() {
            panic!("slangc failed on {m}.slang:\n{}{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
        }
    }
}
