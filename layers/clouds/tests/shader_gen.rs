//! The committed SPIR-V must match the Slang sources, and shader code must not use 64-bit
//! types (clouds precision scheme: f32 offsets, f64 reductions on the CPU only).

use std::path::Path;
use std::process::Command;

const KERNELS: &[(&str, &str)] = &[("test_density", "density_main")];

fn dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// SPIR-V capabilities declared by a module (OpCapability = opcode 17).
fn capabilities(spv: &[u8]) -> Vec<u32> {
    let words: Vec<u32> = spv
        .chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect();
    assert_eq!(words[0], 0x0723_0203, "SPIR-V magic");
    let mut caps = Vec::new();
    let mut p = 5;
    while p < words.len() {
        let (count, op) = ((words[p] >> 16) as usize, words[p] & 0xffff);
        if op == 17 {
            caps.push(words[p + 1]);
        }
        p += count.max(1);
    }
    caps
}

#[test]
fn no_64_bit_types_in_shaders() {
    for (name, _) in KERNELS {
        let spv = std::fs::read(dir().join(format!("shaders/gen/{name}.spv"))).unwrap();
        let caps = capabilities(&spv);
        // 10 = Float64, 11 = Int64, 12 = Int64Atomics.
        for bad in [10u32, 11, 12] {
            assert!(!caps.contains(&bad), "{name}.spv declares 64-bit capability {bad}");
        }
    }
    for src in [
        "clouds.slang",
        "test_density.slang",
        "clouds_common.slang",
        "cloud_field.slang",
        "clouds_frame.slang",
        "march.slang",
        "reconstruct.slang",
        "composite.slang",
        "field_probe.slang",
    ] {
        let text = std::fs::read_to_string(dir().join("shaders").join(src)).unwrap();
        for bad in ["uint64", "int64", "double"] {
            assert!(!text.contains(bad), "{src} mentions {bad}");
        }
    }
}

#[test]
fn committed_spirv_is_fresh() {
    let slangc = std::env::var("SLANGC")
        .unwrap_or_else(|_| "/data/stw/tools/slang/2026.23.1/bin/slangc".into());
    if !Path::new(&slangc).exists() {
        eprintln!("slangc not found at {slangc}: freshness check skipped");
        return;
    }
    let tmp = std::env::temp_dir().join(format!("stw-clouds-spv-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    for (name, entry) in KERNELS {
        let out = tmp.join(format!("{name}.spv"));
        let status = Command::new(&slangc)
            .arg(dir().join(format!("shaders/{name}.slang")))
            .args(["-entry", entry, "-stage", "compute", "-target", "spirv", "-O2"])
            .args(["-fvk-use-entrypoint-name", "-o"])
            .arg(&out)
            .status()
            .unwrap();
        assert!(status.success(), "slangc failed on {name}");
        let fresh = std::fs::read(&out).unwrap();
        let committed = std::fs::read(dir().join(format!("shaders/gen/{name}.spv"))).unwrap_or_default();
        assert!(fresh == committed, "shaders/gen/{name}.spv is stale: run ./gen-shaders.sh");
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
