//! Compiles `shaders/stand.slang` and `shaders/shoots.slang` to SPIR-V in `$OUT_DIR` (ADR 0001: Slang -> SPIR-V -> naga),
//! with `procgen-core`'s (seeds, 3D noise) and `ecology`'s (community field) shader modules on
//! the include path. slangc: `$SLANGC`, else `$STW_DATA/tools/slang/<pinned>/bin/slangc`.

use std::path::PathBuf;
use std::process::Command;

const SLANG_VERSION: &str = "2026.23.1"; // pinned in ADR 0001

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let layers = root.parent().unwrap().parent().unwrap();
    println!("cargo:rerun-if-changed=shaders");
    println!("cargo:rerun-if-changed=../../wind/shaders/wind.slang");
    println!("cargo:rerun-if-changed=../../plant-motion/shaders/sway.slang");
    println!("cargo:rerun-if-changed=../../materials/shaders/include/veg_aggregate.slang");
    println!("cargo:rerun-if-changed=../../ecology/shaders/ecology.slang");
    println!("cargo:rerun-if-changed=../../ecology/shaders/autumn.slang");
    println!("cargo:rerun-if-changed=../../ecology/shaders/clones.slang");
    println!("cargo:rerun-if-changed=../../ecology/shaders/season.slang");
    println!("cargo:rerun-if-changed=../../procgen-core/shaders/procgen.slang");
    println!("cargo:rerun-if-changed=../../geology/shaders/rock_unmix.slang");
    println!("cargo:rerun-if-changed=../../geology/shaders/formation.slang");
    println!("cargo:rerun-if-changed=../../lighting-gi/shaders/one_light.slang");
    println!("cargo:rerun-if-env-changed=SLANGC");
    println!("cargo:rerun-if-env-changed=STW_DATA");
    let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
        let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
        data.join("tools/slang").join(SLANG_VERSION).join("bin/slangc")
    });
    assert!(slangc.is_file(), "stw-trees-conifer-stand: slangc not found at {} (see render-core build.rs)", slangc.display());
    for name in ["stand", "shoots"] {
        let result = Command::new(&slangc)
            .arg(root.join(format!("shaders/{name}.slang")))
            .args(["-target", "spirv", "-O2", "-matrix-layout-column-major", "-fvk-use-entrypoint-name"])
            .arg("-I")
            .arg(root.join("shaders"))
            .arg("-I")
            .arg(layers.join("ecology/shaders"))
            .arg("-I")
            .arg(layers.join("procgen-core/shaders"))
            .arg("-I")
            .arg(layers.join("geology/shaders"))
            .arg("-o")
            .arg(out.join(format!("{name}.spv")))
            .output()
            .unwrap_or_else(|e| panic!("failed to run {}: {e}", slangc.display()));
        assert!(
            result.status.success(),
            "slangc failed on {name}.slang:\n{}{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
    }
}
