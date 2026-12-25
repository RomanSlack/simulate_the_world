//! Compiles `shaders/app.slang` (the app's glue passes: surface resolve placeholder,
//! present and overlay) to SPIR-V in `$OUT_DIR`, loaded through naga (ADR 0001).
//! Same toolchain lookup as `layers/render-core/build.rs`: `$SLANGC`, else
//! `$STW_DATA/tools/slang/<pinned>/bin/slangc` (`$STW_DATA` defaults to `/data/stw`).

use std::path::PathBuf;
use std::process::Command;

const SLANG_VERSION: &str = "2026.23.1"; // pinned in ADR 0001

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("shaders");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=shaders");
    println!("cargo:rerun-if-changed=../../layers/ground-litter/shaders/stand_density.slang");
    println!("cargo:rerun-if-changed=../../layers/ground-litter/shaders/duff.slang");
    println!("cargo:rerun-if-changed=../../layers/ground-litter/shaders/fallen_leaves.slang");
    println!("cargo:rerun-if-changed=../../layers/ecology/shaders/autumn.slang");
    println!("cargo:rerun-if-changed=../../layers/ground-litter/shaders/litter_app.slang");
    println!("cargo:rerun-if-changed=../../layers/ground-litter/shaders/litter_floor.slang");
    println!("cargo:rerun-if-changed=../../layers/ground-litter/shaders/litter_field.slang");
    println!("cargo:rerun-if-changed=../../layers/water-lakes/shaders/rain_impacts.slang");
    println!("cargo:rerun-if-changed=../../layers/geology/shaders/rock_unmix.slang");
    println!("cargo:rerun-if-changed=../../layers/lighting-gi/shaders/one_light.slang");
    println!("cargo:rerun-if-changed=../../layers/ecology/shaders/alpine.slang");
    println!("cargo:rerun-if-changed=../../layers/trees-broadleaf/shaders/far_shadow_read.slang");
    println!("cargo:rerun-if-changed=../../layers/trees-broadleaf/shaders/plant_sun.slang");
    println!("cargo:rerun-if-env-changed=SLANGC");
    println!("cargo:rerun-if-env-changed=STW_DATA");
    let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
        let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
        data.join("tools/slang").join(SLANG_VERSION).join("bin/slangc")
    });
    if !slangc.is_file() {
        panic!("\n\nstw-app: slangc not found at {}. Install Slang {SLANG_VERSION} (ADR 0001) or set SLANGC.\n\n", slangc.display());
    }
    let src = dir.join("app.slang");
    let result = Command::new(&slangc)
        .arg(&src)
        .args(["-target", "spirv", "-O2", "-matrix-layout-column-major", "-fvk-use-entrypoint-name", "-I"])
        .arg(&dir)
        .arg("-I")
        .arg(dir.join("../../../layers/geology/shaders"))
        .arg("-I")
        .arg(dir.join("../../../layers/ecology/shaders"))
        .arg("-I")
        .arg(dir.join("../../../layers/water-lakes/shaders"))
        .arg("-o")
        .arg(out.join("app.spv"))
        .output()
        .unwrap_or_else(|e| panic!("failed to run {}: {e}", slangc.display()));
    if !result.status.success() {
        panic!("slangc failed on app.slang:\n{}{}", String::from_utf8_lossy(&result.stdout), String::from_utf8_lossy(&result.stderr));
    }
}
