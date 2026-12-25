//! Compiles every `shaders/*.slang` file to one SPIR-V module in `$OUT_DIR` holding all
//! of its entry points, with planet-shape's and procgen-core's published shader modules on
//! the include path (ADR 0001: Slang -> SPIR-V -> naga). Same rules as
//! `layers/render-core/build.rs`: slangc from `$SLANGC`, else
//! `$STW_DATA/tools/slang/<pinned>/bin/slangc` (`$STW_DATA` defaults to `/data/stw`).

use std::path::PathBuf;
use std::process::Command;

const SLANG_VERSION: &str = "2026.23.1"; // pinned in ADR 0001

fn main() {
    println!("cargo:rerun-if-changed=../lighting-gi/shaders/foliage_light.slang");
    println!("cargo:rerun-if-changed=../materials/shaders/include/foliage.slang");
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("shaders");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=shaders");
    println!("cargo:rerun-if-changed=../weather/shaders/shelter.slang");
    println!("cargo:rerun-if-changed=../wind/shaders/wind.slang");
    println!("cargo:rerun-if-changed=../plant-motion/shaders/sway.slang");
    println!("cargo:rerun-if-changed=../ground-litter/shaders/stand_density.slang");
    println!("cargo:rerun-if-changed=../ground-litter/shaders/steppe_floor.slang");
    println!("cargo:rerun-if-changed=../ground-litter/shaders/forest_floor.slang");
    println!("cargo:rerun-if-changed=../planet-shape/shaders/planet_shape.slang");
    println!("cargo:rerun-if-changed=../procgen-core/shaders/procgen.slang");
    println!("cargo:rerun-if-env-changed=SLANGC");
    println!("cargo:rerun-if-env-changed=STW_DATA");

    let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
        let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
        data.join("tools/slang").join(SLANG_VERSION).join("bin/slangc")
    });
    if !slangc.is_file() {
        panic!(
            "\n\nstw-grass: slangc not found at {}.\nInstall Slang {SLANG_VERSION} (ADR 0001) under \
             $STW_DATA/tools/slang/{SLANG_VERSION}/, or set SLANGC=/path/to/slangc.\n\n",
            slangc.display()
        );
    }

    let mut entries: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for src in entries {
        let name = src.file_name().unwrap().to_string_lossy().to_string();
        if !name.ends_with(".slang") {
            continue;
        }
        let spv = out.join(name.replace(".slang", ".spv"));
        let result = Command::new(&slangc)
            .arg(&src)
            .args(["-target", "spirv", "-O2", "-matrix-layout-column-major", "-fvk-use-entrypoint-name", "-I"])
            .arg(&dir)
            .arg("-I")
            .arg(dir.join("../../planet-shape/shaders"))
            .arg("-I")
            .arg(dir.join("../../procgen-core/shaders"))
            .arg("-o")
            .arg(&spv)
            .output()
            .unwrap_or_else(|e| panic!("failed to run {}: {e}", slangc.display()));
        if !result.status.success() {
            panic!(
                "slangc failed on {name}:\n{}{}",
                String::from_utf8_lossy(&result.stdout),
                String::from_utf8_lossy(&result.stderr)
            );
        }
    }
}
