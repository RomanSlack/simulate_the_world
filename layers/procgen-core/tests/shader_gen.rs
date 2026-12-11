//! The committed SPIR-V must match the Slang sources, and shader code must not
//! use 64-bit types (spec: no u64 arithmetic in shader code).

use std::path::Path;
use std::process::Command;

const KERNELS: &[(&str, &str)] = &[
    ("test_keys", "keys_main"),
    ("test_seeds", "seeds_main"),
    ("test_noise", "noise_main"),
    ("test_noise3", "noise3_main"),
    ("bench_noise", "bench_main"),
    ("test_place", "place_main"),
];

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
        let path = dir().join(format!("shaders/gen/{name}.spv"));
        let Ok(spv) = std::fs::read(&path) else {
            continue;
        };
        let caps = capabilities(&spv);
        // 9 = Float16? no: 10 = Float64, 11 = Int64, 12 = Int64Atomics.
        for bad in [10u32, 11, 12] {
            assert!(
                !caps.contains(&bad),
                "{name}.spv declares 64-bit capability {bad}"
            );
        }
    }
    for src in ["procgen.slang", "test_keys.slang", "test_place.slang"] {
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
    let tmp = std::env::temp_dir().join(format!("stw-procgen-spv-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    for (name, entry) in KERNELS {
        let src = dir().join(format!("shaders/{name}.slang"));
        if !src.exists() {
            continue;
        }
        let out = tmp.join(format!("{name}.spv"));
        let status = Command::new(&slangc)
            .args([
                src.to_str().unwrap(),
                "-entry",
                entry,
                "-stage",
                "compute",
                "-target",
                "spirv",
                "-O2",
                "-fvk-use-entrypoint-name",
                "-o",
            ])
            .arg(&out)
            .status()
            .unwrap();
        assert!(status.success(), "slangc failed on {name}");
        let fresh = std::fs::read(&out).unwrap();
        let committed =
            std::fs::read(dir().join(format!("shaders/gen/{name}.spv"))).unwrap_or_default();
        assert!(
            fresh == committed,
            "shaders/gen/{name}.spv is stale: run ./gen-shaders.sh"
        );
    }
    let _ = std::fs::remove_dir_all(&tmp);
}
