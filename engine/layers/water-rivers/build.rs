//! Compiles the river shaders to SPIR-V in `$OUT_DIR` (ADR 0001) with the shared water optics
//! (`ocean/shaders`) and the atmosphere consumer functions on the include path. slangc:
//! `$SLANGC`, else `$STW_DATA/tools/slang/<pinned>/bin/slangc`.

use std::path::PathBuf;
use std::process::Command;

const SLANG_VERSION: &str = "2026.23.1"; // pinned in ADR 0001

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let layers = root.parent().unwrap();
    println!("cargo:rerun-if-changed=shaders");
    println!("cargo:rerun-if-changed=../ocean/shaders/water_sky.slang");
    println!("cargo:rerun-if-changed=../ocean/shaders/water_surface.slang");
    println!("cargo:rerun-if-changed=../atmosphere/shaders");
    println!("cargo:rerun-if-changed=../lighting-gi/shaders/one_light.slang");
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
        "stw-water-rivers: slangc not found at {}",
        slangc.display()
    );
    for name in ["rivers", "river_probe"] {
        let result = Command::new(&slangc)
            .arg(root.join(format!("shaders/{name}.slang")))
            .args([
                "-target",
                "spirv",
                "-O2",
                "-matrix-layout-column-major",
                "-fvk-use-entrypoint-name",
            ])
            .arg("-I")
            .arg(root.join("shaders"))
            .arg("-I")
            .arg(layers.join("ocean/shaders"))
            .arg("-I")
            .arg(layers.join("atmosphere/shaders"))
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
