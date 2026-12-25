//! Hard rule 3: a hash that exists on the CPU and in a shader gives the same bits on both.
//!
//! The functions are cut out of the live source files by name (Slang and Rust alike, private
//! ones too), the Slang text is compiled as C++ behind a small vector shim, and both run over
//! the same addresses: zero, the largest and smallest i32 and u32, negatives, byte and word
//! borders, and 20,000 mixed ones. No GPU and no slangc needed; without `c++` or `rustc` the
//! test says so and passes. Add a pair by adding a row to [`twins`].

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use stw_procgen_core::noise3::{LatticePoint3, OctaveSeed3, gnoise3, grad3_index, octave_seed3};
use stw_procgen_core::{LayerSeed, rand01};

/// Whose code answers on the CPU side.
enum Cpu {
    /// Functions cut from `file`, and the statements that `put` one row.
    Text(&'static str, &'static [&'static str], &'static str),
    /// The library itself.
    Lib(fn([u32; 4], &mut Vec<u32>)),
}

struct Twin {
    name: &'static str,
    /// Shader file, functions, statements that `put` one row for the address (a, b, c, s).
    shader: (&'static str, &'static [&'static str], &'static str),
    cpu: Cpu,
    /// 0: the same bits. Else the words are f32 and may differ by this much.
    tol: f32,
}

const LOWBIAS: [(&str, &str, &str); 3] = [
    ("broadleaf_hash", "trees-broadleaf/shaders/broadleaf.slang", "hash"),
    ("leaves_hash", "trees-broadleaf/shaders/leaves.slang", "hash"),
    ("shoots_hash", "trees-conifer/stand/shaders/shoots.slang", "hash"),
];

fn twins() -> Vec<Twin> {
    use Cpu::*;
    let pcg = "procgen-core/shaders/procgen.slang";
    let mut t = vec![
        Twin {
            name: "seed4_cell",
            shader: (pcg, &["pcg4d", "seed_layer_state", "seed4_cell"], "put(seed4_cell(seed_layer_state(uint2(a, s), 7u, 3u, 3u), uint3(a, b, c), s & 7u));"),
            cpu: Lib(|[a, b, c, s], out| out.extend(LayerSeed::new(a as u64 | (s as u64) << 32, 7, 3, 3).seed4(&[a, b, c], s & 7))),
            tol: 0.0,
        },
        Twin {
            name: "seed4_object",
            shader: (pcg, &["pcg4d", "seed_layer_state", "seed4_object"], "put(seed4_object(seed_layer_state(uint2(a, s), 7u, 3u, 5u), uint3(a, b, c), 7u, s, s & 7u));"),
            cpu: Lib(|[a, b, c, s], out| out.extend(LayerSeed::new(a as u64 | (s as u64) << 32, 7, 3, 5).seed4(&[a, b, c, 7, s], s & 7))),
            tol: 0.0,
        },
        Twin {
            name: "rand01",
            shader: (pcg, &["rand01"], "put(rand01(a)); put(rand01(s));"),
            cpu: Lib(|[a, _, _, s], out| out.extend([rand01(a).to_bits(), rand01(s).to_bits()])),
            tol: 0.0,
        },
        Twin {
            name: "noise3_gradient",
            shader: (pcg, NOISE3, "OctaveSeed3 o = noise3_octave_seed(uint4(s, 1u, 2u, 3u), 1u + (s & 31u), s & 3u); put(o.s); put(o.off); put(noise3_grad_index(uint3(a, b, c), o));"),
            cpu: Lib(|[a, b, c, s], out| {
                let o = octave(s);
                out.extend(o.s);
                out.extend(o.off.0);
                out.push(grad3_index(a, b, c, &o) as u32);
            }),
            tol: 0.0,
        },
        Twin {
            name: "gnoise3",
            shader: (pcg, NOISE3, "uint w = 1u + (s & 31u); LatticePoint3 p; p.p = int3(int(a), int(b), int(c)); p.sub = float3(0.25, 0.0, 0.75); put(gnoise3(p, w, noise3_octave_seed(uint4(s, 1u, 2u, 3u), w, s & 3u)).x);"),
            cpu: Lib(|[a, b, c, s], out| {
                let p = LatticePoint3 { p: [a as i32, b as i32, c as i32], sub: [0.25, 0.0, 0.75] };
                out.push(gnoise3(&p, 1 + (s & 31), &octave(s)).v.to_bits());
            }),
            tol: 1e-6,
        },
        Twin {
            name: "qz_hash",
            shader: ("materials/shaders/include/quartzite.slang", &["qz_hash", "qz_wrap"], "put(qz_hash(int(a), b)); put(uint(qz_wrap(int(a), int(c & 63u) + 1)));"),
            cpu: Text("geology/src/niche.rs", &["qz_hash", "wrap"], "put(qz_hash(a as i32, b)); put(wrap(a as i32, (c & 63) as i32 + 1) as u32);"),
            tol: 0.0,
        },
        Twin {
            name: "alp_hash",
            shader: ("ecology/shaders/alpine.slang", &["alp_hash", "alp_unit"], "uint h = alp_hash(int3(int(a), int(b), int(c)), s); put(h); put(alp_unit(h));"),
            cpu: Text("ecology/src/alpine.rs", &["mix3", "unit"], "let h = mix3([a, b, c], s); put(h); put(unit(h).to_bits());"),
            tol: 0.0,
        },
        Twin {
            name: "alp_noise",
            shader: ("ecology/shaders/alpine.slang", &["alp_hash", "alp_unit", "alp_noise"], "put(alp_noise(int3(int(a), int(b), int(c)), float3(0.0, 0.0, 0.0), 5u + (s & 7u), s).w);"),
            cpu: Text("ecology/src/alpine.rs", &["mix3", "unit", "noise"], "put(noise([a as i32, b as i32, c as i32], 5 + (s & 7), s).to_bits());"),
            tol: 2e-6,
        },
        Twin {
            name: "steppe_cell",
            shader: ("materials/shaders/include/steppe.slang", &["cell_noise"], "put(cell_noise(int2(int(a), int(b)), s));"),
            cpu: Text("materials/src/steppe.rs", &["cell_noise"], "put(cell_noise(a as i32 as i64, b as i32 as i64, s).to_bits());"),
            tol: 0.0,
        },
        Twin {
            name: "flower_drift",
            shader: ("flowers/shaders/flowers.slang", &["fnoise"], "put(fnoise(uint2(a, b), float2(0.0, 0.0), 9u + (c & 7u), s));"),
            cpu: Text("flowers/src/place.rs", &["noise8"], "put(noise8(a, b, 9 + (c & 7), s).to_bits());"),
            tol: 1e-4,
        },
        Twin {
            name: "ground_hash",
            shader: ("terrain-micro/shaders/micro.slang", &["lowbias32", "hash4", "u01", "rnd"], "put(lowbias32(a)); uint h = hash4(a, int(b), int(c), s); put(h); put(rnd(h, s));"),
            cpu: Text("terrain-micro/src/ground.rs", &["lowbias32", "hash4", "u01", "rnd"], "put(lowbias32(a)); let h = hash4(a, b as i32, c as i32, s); put(h); put((rnd(h, s) as f32).to_bits());"),
            tol: 0.0,
        },
        Twin {
            name: "horizon_page",
            shader: ("lighting-gi/shaders/horizon.slang", &["hash2"], "put(hash2(a, b));"),
            cpu: Text("lighting-gi/src/horizon_gpu.rs", &["hash2"], "put(hash2(a, b));"),
            tol: 0.0,
        },
        Twin {
            name: "sun_page",
            shader: ("lighting-gi/shaders/sun_vis.slang", &["hp_hash"], "put(hp_hash(a, b));"),
            cpu: Text("lighting-gi/src/horizon_gpu.rs", &["hash2"], "put(hash2(a, b));"),
            tol: 0.0,
        },
        Twin {
            name: "terrain_page",
            shader: ("terrain/shaders/select.slang", &["page_hash"], "put(page_hash(a, b));"),
            cpu: Text("terrain/src/gpu_select.rs", &["page_hash"], "put(page_hash(a, b));"),
            tol: 0.0,
        },
        Twin {
            name: "river_plane",
            shader: ("water-rivers/shaders/rivers.slang", &["hash3"], "put(float(hash3(int2(int(a), int(b)), s) >> 8u) / 16777216.0);"),
            cpu: Text("water-rivers/src/planform.rs", &["hash01"], "put((hash01(a as i32 as i64, b as i32 as i64, s) as f32).to_bits());"),
            tol: 0.0,
        },
        Twin {
            name: "wetland_plane",
            shader: ("wetland/shaders/wetland.slang", &["hash2", "h01"], "put(h01(a, b));"),
            cpu: Text("water-rivers/src/planform.rs", &["hash01"], "put((hash01(a as i32 as i64, b as i32 as i64, 77) as f32).to_bits());"),
            tol: 0.0,
        },
        Twin {
            name: "dead_stem",
            shader: ("trees-broadleaf/shaders/aspen.slang", &["asp_hash", "dead_stem"], "put(dead_stem(a ^ b * 7919u ^ c, 0.9) ? 1u : 0u);"),
            cpu: Text("trees-broadleaf/src/pass.rs", &["dead_stem"], "put(dead_stem(a ^ b.wrapping_mul(7919) ^ c, 0.9) as u32);"),
            tol: 0.0,
        },
        Twin {
            name: "rock_vote_noise",
            shader: ("geology/shaders/rock.slang", &["hash3", "value_noise"], "put(value_noise(uint3(s & 7u, a, b), 12u + (c & 7u)));"),
            cpu: Text("geology/src/lib.rs", &["hash3", "value_noise"], "put(value_noise([s & 7, a, b], 12 + (c & 7)).to_bits());"),
            tol: 1e-6,
        },
        Twin {
            name: "block_shape",
            shader: ("trees-conifer/stand/shaders/shoots.slang", &["hash"], "put(hash(a));"),
            cpu: Text("terrain-micro/src/block_shape.rs", &["hash"], "put(hash(a));"),
            tol: 0.0,
        },
    ];
    t.extend(LOWBIAS.map(|(name, file, _)| Twin {
        name,
        shader: (file, &["hash"], "put(hash(a)); put(hash(b));"),
        cpu: Text("trees-conifer/stand/src/near.rs", &["shader_hash"], "put(shader_hash(a)); put(shader_hash(b));"),
        tol: 0.0,
    }));
    t
}

const NOISE3: &[&str] = &[
    "NOISE3_TAG", "NOISE3_NORM", "LatticePoint3", "OctaveSeed3", "pcg4d", "pcg3d", "seed4_cell", "grad12", "noise_inv_size", "noise_fraction", "noise_high_index",
    "fade_poly", "fade", "dfade", "noise3_octave_seed", "noise3_grad_index", "noise3_dot", "gnoise3",
];

/// The octave seed of the rows: the raw layer state (s, 1, 2, 3).
fn octave(s: u32) -> OctaveSeed3 {
    octave_seed3(&LayerSeed { state: [s, 1, 2, 3], n_words: 3 }, 1 + (s & 31), s & 3)
}

/// (a, b, c, s): every triple of the border values under four seeds, then mixed ones.
fn addresses() -> Vec<[u32; 4]> {
    let edge = [0, 1, 2, 0xff, 0x100, 0xffff, 0x1_0000, 0x7fff_ffff, 0x8000_0000, 0x8000_0001, 0xffff_ffff, 0xffff_fffe, 0xffff_0000, 1_000_000_007, (-1_635_778_560i32) as u32];
    let mut out = Vec::new();
    for s in [0, 1, 77, 0xdead_beef] {
        for a in edge {
            for b in edge {
                out.extend(edge.map(|c| [a, b, c, s]));
            }
        }
    }
    let mut x = 0x9e37_79b9u32;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        x
    };
    out.extend((0..20_000).map(|_| [next(), next(), next(), next()]));
    out
}

const SHIM: &str = r#"#include <cstdio>
#include <cstdint>
#include <cstring>
#include <cmath>
#include <vector>
typedef uint32_t uint;
template <class T> struct id { typedef T type; };
template <class T, int N> struct V;
template <class T> struct V<T, 2> {
    T x, y;
    V() {} V(T a) : x(a), y(a) {} V(T a, T b) : x(a), y(b) {}
    template <class U> explicit V(V<U, 2> o) : x(T(o.x)), y(T(o.y)) {}
};
template <class T> struct V<T, 3> {
    T x, y, z;
    V() {} V(T a) : x(a), y(a), z(a) {} V(T a, T b, T c) : x(a), y(b), z(c) {} V(V<T, 2> a, T c) : x(a.x), y(a.y), z(c) {}
    template <class U> explicit V(V<U, 3> o) : x(T(o.x)), y(T(o.y)), z(T(o.z)) {}
    V<T, 2> yz() const { return V<T, 2>(y, z); }
};
template <class T> struct V<T, 4> {
    T x, y, z, w;
    V() {} V(T a, T b, T c, T d) : x(a), y(b), z(c), w(d) {} V(V<T, 3> a, T d) : x(a.x), y(a.y), z(a.z), w(d) {}
    V<T, 3> xyz() const { return V<T, 3>(x, y, z); }
};
#define OP(o) \
    template <class T, int N> V<T, N> operator o(V<T, N> a, V<T, N> b) { for (int i = 0; i < N; i++) (&a.x)[i] = (&a.x)[i] o (&b.x)[i]; return a; } \
    template <class T, int N> V<T, N> operator o(V<T, N> a, typename id<T>::type b) { for (int i = 0; i < N; i++) (&a.x)[i] = (&a.x)[i] o b; return a; } \
    template <class T, int N> V<T, N> operator o(typename id<T>::type a, V<T, N> b) { for (int i = 0; i < N; i++) (&b.x)[i] = a o (&b.x)[i]; return b; }
template <class T, int N> V<T, N> &operator^=(V<T, N> &a, V<T, N> b) { return a = a ^ b; }
OP(+) OP(-) OP(*) OP(/) OP(^) OP(&) OP(>>)
typedef V<uint, 2> uint2; typedef V<uint, 3> uint3; typedef V<uint, 4> uint4;
typedef V<int, 2> int2; typedef V<int, 3> int3;
typedef V<float, 2> float2; typedef V<float, 3> float3; typedef V<float, 4> float4;
static float lerp(float a, float b, float t) { return a + (b - a) * t; }
static uint asuint(int x) { return uint(x); }
static uint3 asuint(int3 x) { return uint3(x); }
static float asfloat(uint x) { float f; memcpy(&f, &x, 4); return f; }
static std::vector<uint> OUT;
static void put(uint x) { OUT.push_back(x); }
static void put(float x) { uint u; memcpy(&u, &x, 4); OUT.push_back(u); }
template <int N> static void put(V<uint, N> v) { for (int i = 0; i < N; i++) put((&v.x)[i]); }
"#;

fn layers() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// The definition of `name` (function, struct or `static const`) as it stands in the file.
fn cut(text: &str, name: &str, rust: bool) -> String {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        let head = line.strip_prefix("pub ").unwrap_or(line);
        let hit = if rust {
            head.strip_prefix("fn ").is_some_and(|r| r.strip_prefix(name).is_some_and(|r| r.starts_with('(')))
        } else if let Some(r) = line.strip_prefix("struct ") {
            r.trim_end() == name
        } else if line.starts_with("static const ") {
            line.contains(&format!(" {name} ="))
        } else {
            line.starts_with(|c: char| c.is_ascii_alphabetic()) && line.contains(&format!(" {name}("))
        };
        if !hit {
            continue;
        }
        if line.starts_with("static const ") {
            return line.to_string();
        }
        let mut depth = 0;
        for (k, c) in text[start..].char_indices() {
            match c {
                '{' => depth += 1,
                '}' if depth == 1 => return format!("{}{}\n", &text[start..=start + k], if line.starts_with("struct ") { ";" } else { "" }),
                '}' => depth -= 1,
                _ => {}
            }
        }
    }
    panic!("{name} is not in the file any more: update the row in twins()");
}

fn source(file: &str, names: &[&str], rust: bool) -> String {
    let text = std::fs::read_to_string(layers().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
    names.iter().map(|n| cut(&text, n, rust)).collect()
}

/// Compiles both sides once and returns the words of every twin: (shader, CPU).
/// Works in a folder of its own per `test`, kept in the target folder.
fn run(test: &str, twins: &[Twin], rows: &[[u32; 4]]) -> Option<Vec<[Vec<u32>; 2]>> {
    let mut cpp = SHIM.to_string();
    let mut rs = String::from("#![allow(dead_code, unused)]\nstatic mut OUT: Vec<u32> = Vec::new();\n#[allow(static_mut_refs)]\nfn put(x: u32) { unsafe { OUT.push(x) } }\n");
    let pcg = source("procgen-core/shaders/procgen.slang", &["pcg3d", "pcg4d", "rand01"], false) + &source("flowers/shaders/flowers.slang", &["hashf"], false);
    let (mut calls_cpp, mut calls_rs) = (String::new(), String::new());
    for (n, t) in twins.iter().enumerate() {
        let (file, names, row) = t.shader;
        let body = source(file, names, false).replace("[unroll]", "").replace(".xyz", ".xyz()").replace(".yz", ".yz()");
        let base: String = if file.starts_with("procgen-core") { String::new() } else { pcg.clone() };
        write!(cpp, "namespace {} {{\n{base}{body}static void row(uint a, uint b, uint c, uint s) {{ {row} }}\n}}\n", t.name).unwrap();
        write!(calls_cpp, "    if (n == {n}) {}::row(r[0], r[1], r[2], r[3]);\n", t.name).unwrap();
        if let Cpu::Text(file, names, row) = &t.cpu {
            let pcg = source("procgen-core/src/noise.rs", &["pcg3d"], true) + &source("procgen-core/src/seed.rs", &["pcg4d"], true);
            write!(rs, "mod {} {{ use super::put;\n{pcg}{}pub fn row([a, b, c, s]: [u32; 4]) {{ {row} }}\n}}\n", t.name, source(file, names, true)).unwrap();
            writeln!(calls_rs, "        if n == {n} {{ {}::row(r); }}", t.name).unwrap();
        }
    }
    write!(
        cpp,
        "int main(int, char **v) {{\n  FILE *f = fopen(v[1], \"rb\"); std::vector<uint> rows; uint r[4]; while (fread(r, 4, 4, f) == 4) rows.insert(rows.end(), r, r + 4);\n  for (int n = 0; n < {}; n++) {{\n    OUT.clear();\n    for (size_t k = 0; k < rows.size(); k += 4) {{ uint *r = &rows[k];\n{calls_cpp}    }}\n    uint len = uint(OUT.size()); fwrite(&len, 4, 1, stdout); fwrite(OUT.data(), 4, len, stdout);\n  }}\n}}\n",
        twins.len()
    )
    .unwrap();
    write!(
        rs,
        "#[allow(static_mut_refs)]\nfn main() {{\n  use std::io::Write;\n  let b = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();\n  let rows: Vec<[u32; 4]> = b.chunks_exact(16).map(|r| std::array::from_fn(|k| u32::from_le_bytes(r[4 * k..4 * k + 4].try_into().unwrap()))).collect();\n  for n in 0..{} {{\n    unsafe {{ OUT.clear() }};\n    for &r in &rows {{\n{calls_rs}    }}\n    let o = unsafe {{ &OUT }};\n    let mut w: Vec<u8> = (o.len() as u32).to_le_bytes().to_vec();\n    w.extend(o.iter().flat_map(|x| x.to_le_bytes()));\n    std::io::stdout().write_all(&w).unwrap();\n  }}\n}}\n",
        twins.len()
    )
    .unwrap();

    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("shader-twins-{test}"));
    std::fs::create_dir_all(&dir).unwrap();
    let bin: Vec<u8> = rows.iter().flatten().flat_map(|x| x.to_le_bytes()).collect();
    std::fs::write(dir.join("rows"), bin).unwrap();
    std::fs::write(dir.join("shader.cpp"), &cpp).unwrap();
    std::fs::write(dir.join("cpu.rs"), &rs).unwrap();
    // The literals of Slang are f32, its integers wrap, and nothing may be fused.
    let cxx = Command::new("c++").args(["-O1", "-w", "-fwrapv", "-fsingle-precision-constant", "-ffp-contract=off", "shader.cpp", "-o", "shader"]).current_dir(&dir).output();
    let rustc = Command::new(std::env::var("RUSTC").unwrap_or("rustc".into())).args(["--edition", "2024", "-O", "cpu.rs", "-o", "cpu"]).current_dir(&dir).output();
    let (Ok(cxx), Ok(rustc)) = (cxx, rustc) else {
        eprintln!("skipped: no c++ or rustc on this machine");
        return None;
    };
    assert!(cxx.status.success(), "{}", String::from_utf8_lossy(&cxx.stderr));
    assert!(rustc.status.success(), "{}", String::from_utf8_lossy(&rustc.stderr));
    let read = |exe: &str| -> Vec<Vec<u32>> {
        let o = Command::new(dir.join(exe)).arg(dir.join("rows")).output().unwrap();
        assert!(o.status.success(), "{exe}: {}", String::from_utf8_lossy(&o.stderr));
        let w: Vec<u32> = o.stdout.chunks_exact(4).map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
        let mut at = 0;
        twins.iter().map(|_| { let n = w[at] as usize; at += n + 1; w[at - n..at].to_vec() }).collect()
    };
    let (gpu, cpu) = (read("shader"), read("cpu"));
    Some(
        gpu.into_iter()
            .zip(cpu)
            .zip(twins)
            .map(|((g, mut c), t)| {
                if let Cpu::Lib(f) = t.cpu {
                    rows.iter().for_each(|&r| f(r, &mut c));
                }
                [g, c]
            })
            .collect(),
    )
}

/// First address where the two sides differ, as text.
fn difference(t: &Twin, rows: &[[u32; 4]], [g, c]: &[Vec<u32>; 2]) -> Option<String> {
    assert_eq!(g.len(), c.len(), "{}: row lengths differ", t.name);
    let per = g.len() / rows.len();
    assert!(per > 0 && g.len().is_multiple_of(rows.len()), "{}", t.name);
    let off = |(g, c): (&u32, &u32)| if t.tol == 0.0 { g != c } else { !((f32::from_bits(*g) - f32::from_bits(*c)).abs() <= t.tol) };
    let bad = g.iter().zip(c).filter(|&x| off(x)).count();
    let k = g.iter().zip(c).position(off)?;
    Some(format!("{}: {bad} of {} words differ, first at (a, b, c, s) = {:x?} word {}: shader {:#x}, cpu {:#x}", t.name, g.len(), rows[k / per], k % per, g[k], c[k]))
}

#[test]
fn shared_hashes_give_the_same_bits() {
    const TEST: &str = "same-bits";
    let (twins, rows) = (twins(), addresses());
    let Some(words) = run(TEST, &twins, &rows) else { return };
    let bad: Vec<String> = twins.iter().zip(&words).filter_map(|(t, w)| difference(t, &rows, w)).collect();
    println!("{} twins x {} addresses", twins.len(), rows.len());
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
    // The comparison itself sees one wrong bit.
    for (t, w) in twins.iter().zip(&words) {
        let mut w = w.clone();
        let last = w[0].len() - 1;
        w[0][last] ^= if t.tol == 0.0 { 1 } else { 0x4000_0000 };
        assert!(difference(t, &rows, &w).is_some(), "{} would not see a wrong bit", t.name);
    }
}

/// Lattice hashes by position (columns, rows, layers of cells): word 0 of a row, and how many
/// low bits of it are used.
fn lattices() -> Vec<Twin> {
    let none = || Cpu::Lib(|_, out| out.push(0));
    let t = |name, file, names, row| Twin { name, shader: (file, names, row), cpu: none(), tol: 0.0 };
    vec![
        t("ground", "terrain-micro/shaders/micro.slang", &["lowbias32", "hash4"], "put(hash4(s, int(a), int(b), 1u + c));"),
        t("rivers", "water-rivers/shaders/rivers.slang", &["hash3"], "put(hash3(int2(int(a), int(b)), s + c));"),
        t("wetland", "wetland/shaders/wetland.slang", &["hash2"], "put(hash2(int2(int(a), int(b)), s + c));"),
        t("rock", "geology/shaders/rock.slang", &["hash3"], "put(hash3(4u | (23u << 3u), a, b));"),
        t("aspen", "trees-broadleaf/shaders/aspen.slang", &["asp_hash"], "put(asp_hash(uint2(a, b), s));"),
        t("alpine", "ecology/shaders/alpine.slang", &["alp_hash"], "put(alp_hash(int3(int(a), int(b), int(c)), s));"),
        t("steppe", "materials/shaders/include/steppe.slang", &[], "put(pcg3d(uint3(a, b, s)).x);"),
        t("crowns", "procgen-core/shaders/procgen.slang", &["pcg3d"], "put(pcg3d(uint3(a ^ s, b ^ 0x51a7u, c ^ 0x77u)).x);"),
        t("wind", "wind/shaders/wind.slang", &["wind_hash"], "put(wind_hash(uint2(a & 4095u, b & 4095u) + (1u + (c & 1u)) * uint2(8192u, 40960u)).x);"),
    ]
}

/// Known: x A ^ y B is the same for (-x, -y) when x and y end in equally many zero bits (a third of
/// all cells), so these repeat, turned by half a circle, around the point where both are zero. Only
/// `rivers` and `wetland` can come near such a point, the origin of the river plane.
const MIRRORED: &[&str] = &["rivers", "wetland", "rock", "aspen", "alpine"];

/// Neighbouring cells look unrelated along every axis and diagonal, near zero and far out on the
/// negative side, and no two cells of a neighbourhood share a hash more often than chance has it.
#[test]
fn lattice_hashes_favour_no_direction() {
    const TEST: &str = "directions";
    const N: u32 = 128;
    let twins = lattices();
    let bases = [[0u32, 0], [-64i32 as u32, -64i32 as u32], [(-1_147_000_000i32) as u32, 1_057_000_000], [2_863_311_530, 1_431_655_765]];
    let rows: Vec<[u32; 4]> = bases.iter().flat_map(|b| (0..N * N).map(|k| [b[0].wrapping_add(k % N), b[1].wrapping_add(k / N), b[0] >> 20, 77])).collect();
    let Some(words) = run(TEST, &twins, &rows) else { return };
    let mut bad = Vec::new();
    for (t, [w, _]) in twins.iter().zip(&words) {
        let (mut worst, mut twice, mut mirrored) = ((0f64, String::new()), 0, 0);
        for (q, block) in w.chunks_exact((N * N) as usize).enumerate() {
            let mut sorted = block.to_vec();
            sorted.sort_unstable();
            let equal = sorted.windows(2).filter(|p| p[0] == p[1]).count();
            *(if q == 1 { &mut mirrored } else { &mut twice }) += equal;
            for (bits, f) in [("high", (|h: u32| (h >> 16) as f64) as fn(u32) -> f64), ("low", |h| (h & 255) as f64)] {
                let v: Vec<f64> = block.iter().map(|&h| f(h)).collect();
                let mean = v.iter().sum::<f64>() / v.len() as f64;
                let var = v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / v.len() as f64;
                for (dx, dy) in [(1i32, 0i32), (0, 1), (1, 1), (1, -1), (2, 0), (0, 2), (4, 0), (0, 4), (8, 0), (0, 8), (16, 0), (0, 16)] {
                    let (mut c, mut n) = (0.0, 0);
                    for y in 0..N as i32 {
                        for x in 0..N as i32 - dx {
                            let yy = y + dy;
                            if (0..N as i32).contains(&yy) {
                                c += (v[(y * N as i32 + x) as usize] - mean) * (v[(yy * N as i32 + x + dx) as usize] - mean);
                                n += 1;
                            }
                        }
                    }
                    let r = (c / n as f64 / var).abs() * (n as f64).sqrt(); // in standard errors
                    if r > worst.0 {
                        worst = (r, format!("{bits} bits, step ({dx}, {dy}), block {q}"));
                    }
                }
            }
        }
        println!("{:8} worst correlation {:.1} standard errors ({}), {twice} equal hashes, {mirrored} around zero", t.name, worst.0, worst.1);
        // 96 values looked at per hash: 5 is out of reach of chance (6e-7 each).
        if worst.0 > 5.0 || twice > 2 || (mirrored > 2) != MIRRORED.contains(&t.name) {
            bad.push(t.name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
