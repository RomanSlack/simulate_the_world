//! Compiles every `shaders/*.slang` file (except include-only files listed in
//! `INCLUDES`) to one SPIR-V module in `$OUT_DIR` holding all of its
//! `[shader(...)]` entry points. Modules are embedded with `include_bytes!` and
//! loaded through naga (ADR 0001: Slang -> SPIR-V -> naga).
//!
//! slangc is found via `$SLANGC`, else `$STW_DATA/tools/slang/<pinned>/bin/slangc`
//! (`$STW_DATA` defaults to `/data/stw`).

use std::path::PathBuf;
use std::process::Command;

const SLANG_VERSION: &str = "2026.23.1"; // pinned in ADR 0001
const INCLUDES: &[&str] = &["atmosphere.slang", "atmosphere_frame.slang"];

fn main() {
    let dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("shaders");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    println!("cargo:rerun-if-changed=shaders");
    println!("cargo:rerun-if-env-changed=SLANGC");
    println!("cargo:rerun-if-env-changed=STW_DATA");

    let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
        let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
        data.join("tools/slang").join(SLANG_VERSION).join("bin/slangc")
    });
    if !slangc.is_file() {
        panic!(
            "\n\nstw-atmosphere: slangc not found at {}.\n\
             Install Slang {SLANG_VERSION} (ADR 0001) under $STW_DATA/tools/slang/{SLANG_VERSION}/\n\
             (release tarball from https://github.com/shader-slang/slang/releases), or set SLANGC=/path/to/slangc.\n\n",
            slangc.display()
        );
    }

    let mut entries: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for src in entries {
        let name = src.file_name().unwrap().to_string_lossy().to_string();
        if !name.ends_with(".slang") || INCLUDES.contains(&name.as_str()) {
            continue;
        }
        let spv = out.join(name.replace(".slang", ".spv"));
        let result = Command::new(&slangc)
            .arg(&src)
            .args(["-target", "spirv", "-O2", "-matrix-layout-column-major", "-fvk-use-entrypoint-name", "-I"])
            .arg(&dir)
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
