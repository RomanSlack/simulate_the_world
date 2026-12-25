//! Near and far forms of a grove against each other, measured with the shaders' own code: slangc
//! turns leaves.slang and broadleaf.slang into C++ (tests/agree/*.slang), tests/agree/main.cpp
//! draws a patch of forest with them as pass.rs does. Table and method:
//! docs/research/agree-broadleaf-2026-12-25.md.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use stw_trees_broadleaf::crown::library;
use stw_trees_broadleaf::species::SPECIES;

fn floats(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// Archetypes and species as pass.rs uploads them.
fn dump(path: &Path) {
    let lib = library();
    let mut out = Vec::new();
    let mut put = |n: usize, bytes: Vec<u8>| {
        out.extend((n as u32).to_le_bytes());
        out.extend(bytes);
    };
    let mut first = 0u32;
    let mut b = Vec::new();
    for c in &lib {
        let a = &c.arch;
        b.extend(floats(&[c.origin.x, c.origin.y, c.origin.z, c.extent, a.crown_c.x, a.crown_c.y, a.crown_c.z, a.height_m, a.crown_r.x, a.crown_r.y, a.crown_r.z, a.species as f32]));
        for w in [first, c.leaves.len() as u32, c.shoot_m.to_bits(), a.k_ext.to_bits()] {
            b.extend(w.to_le_bytes());
        }
        first += c.leaves.len() as u32;
    }
    put(lib.len(), b);
    put(lib.len(), lib.iter().flat_map(|c| { let a = &c.arch; floats(&[a.crown_c.x, a.crown_c.y, a.crown_c.z, a.k_ext, a.crown_r.x, a.crown_r.y, a.crown_r.z, a.species as f32]) }).collect());
    put(SPECIES.len(), SPECIES.iter().flat_map(|s| {
        let (r, t, u, k) = (s.leaf_refl, s.leaf_trans, s.leaf_under, s.bark);
        let mut v = vec![s.height_m.0, s.height_m.1, s.crown_w_over_h, s.blade_m, s.stem_spread];
        v.extend(r.iter().chain(&t).chain(&k));
        v.push(s.furrow);
        v.extend([r[0], r[1], r[2], s.blade_m, u[0], u[1], u[2], s.blade_w, t[0], t[1], t[2], s.blade_at, k[0], k[1], k[2], 0.0]);
        v.extend([r[0], r[1], r[2], s.leaf as u32 as f32, t[0], t[1], t[2], s.leaf_len, k[0], k[1], k[2], s.furrow]);
        floats(&v)
    }).collect());
    put(4 * first as usize, lib.iter().flat_map(|c| c.leaves.iter().flat_map(|l| l.0.iter().flat_map(|w| w.to_le_bytes()))).collect());
    let (mut verts, mut idx, mut ranges) = (Vec::new(), Vec::new(), Vec::new());
    for m in lib.iter().flat_map(|c| &c.arch.bark) {
        ranges.extend([idx.len() as u32, m.indices.len() as u32, verts.len() as u32]);
        idx.extend_from_slice(&m.indices);
        verts.extend_from_slice(&m.vertices);
    }
    put(verts.len(), verts.iter().flat_map(|v| floats(&[v.pos[0], v.pos[1], v.pos[2], 0.0, v.nrm[0], v.nrm[1], v.nrm[2], 0.0, v.uv[0], v.uv[1], f32::from_bits(v.meta), 0.0])).collect());
    put(idx.len(), idx.iter().flat_map(|i| i.to_le_bytes()).collect());
    put(ranges.len() / 3, ranges.iter().flat_map(|i| i.to_le_bytes()).collect());
    put(lib.len(), floats(&lib.iter().map(|c| c.arch.bound_r).collect::<Vec<_>>()));
    std::fs::write(path, out).unwrap();
}

/// The harness and its data, built once; None without slangc or a C++ compiler.
fn harness() -> Option<&'static (PathBuf, PathBuf)> {
    static H: OnceLock<Option<(PathBuf, PathBuf)>> = OnceLock::new();
    H.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let data = std::env::var("STW_DATA").unwrap_or_else(|_| "/data/stw".into());
        let slangc = std::env::var("SLANGC").map(PathBuf::from).unwrap_or_else(|_| Path::new(&data).join("tools/slang/2026.23.1/bin/slangc"));
        if !slangc.is_file() || Command::new("c++").arg("--version").output().is_err() {
            eprintln!("SKIPPED: needs slangc and a C++ compiler");
            return None;
        }
        let dir = std::env::var("AGREE_DIR").map(PathBuf::from).unwrap_or_else(|_| std::env::temp_dir().join(format!("stw-agree-{}", std::process::id())));
        std::fs::create_dir_all(&dir).unwrap();
        let mut cc = Command::new("c++");
        cc.args(["-O2", "-w", "-std=c++17", "-o"]).arg(dir.join("agree")).arg(root.join("tests/agree/main.cpp"));
        for (file, entry) in [("leaves", "leaves_v"), ("leaves", "leaves_f"), ("wood", "wood_v"), ("wood", "wood_f")] {
            let cpp = dir.join(format!("{entry}.cpp"));
            let out = Command::new(&slangc).arg(root.join(format!("tests/agree/{file}_twin.slang"))).args(["-target", "cpp", "-stage", "compute", "-entry", entry, "-I"])
                .arg(root.join("../planet-shape/shaders")).arg("-I").arg(root.join("../procgen-core/shaders")).arg("-o").arg(&cpp).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            cc.arg(cpp);
        }
        let prelude = slangc.parent().unwrap().parent().unwrap().join("include/slang-cpp-prelude.h");
        let out = cc.arg(format!("-DSLANG_PRELUDE=\"{}\"", prelude.display())).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        dump(&dir.join("crowns.bin"));
        Some((dir.join("agree"), dir.join("crowns.bin")))
    }).as_ref()
}

#[test]
fn builds() {
    let Some((exe, data)) = harness() else { return };
    let out = Command::new(exe).arg(data).args(["species=6", "dist=100"]).output().unwrap();
    eprintln!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(out.status.success());
}
