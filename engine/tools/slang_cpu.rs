//! Runs functions of a Slang shader on the CPU, for tests that hold the shipped text itself and
//! not a twin of it: `slangc -target cpp`, the C++ compiler (`$CXX`, else `c++`), which makes a
//! program that reads and writes the two buffers as files. About 5 s to build.
//!
//! A test takes it with `#[path = "../../../tools/slang_cpu.rs"] mod slang_cpu;`.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

const SLANG_VERSION: &str = "2026.23.1"; // pinned in ADR 0001

/// Reads the values of `a` from the file argv[1], calls the shader for 0..argv[3] on four threads
/// and writes the argv[4] values of `o` to argv[2].
const MAIN: &str = r#"
#include <cstdio>
#include <cstdlib>
#include <cmath>
#include <thread>
#include <vector>
struct Row { float v[4]; };
int main(int, char** arg)
{
    std::vector<Row> a, o(strtoull(arg[4], 0, 10), Row{NAN, NAN, NAN, NAN});
    FILE* f = fopen(arg[1], "rb");
    for (Row r; fread(&r, 16, 1, f) == 1;) a.push_back(r);
    fclose(f);
    struct { Row* p; size_t n; } globals[2] = {{a.data(), a.size()}, {o.data(), o.size()}};
    unsigned n = strtoul(arg[3], 0, 10);
    std::vector<std::thread> t;
    for (unsigned k = 0; k < 4; ++k)
        t.emplace_back([&, k] {
            ComputeVaryingInput in = {};
            in.startGroupID = uint3((unsigned long long)n * k / 4, 0, 0);
            in.endGroupID = uint3((unsigned long long)n * (k + 1) / 4, 1, 1);
            cpu_main(&in, nullptr, globals);
        });
    for (auto& x : t) x.join();
    f = fopen(arg[2], "wb");
    bool ok = fwrite(o.data(), 16, o.size(), f) == o.size();
    return fclose(f) == 0 && ok ? 0 : 1;
}
"#;

pub struct Shader(PathBuf);

impl Shader {
    /// `body` defines `void probe(uint i)`, which reads `a[..]` and writes `o[..]` (both float4).
    pub fn new(name: &str, body: &str, includes: &[PathBuf]) -> Shader {
        let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}-{}", std::process::id()));
        let (src, cpp) = (base.with_extension("slang"), base.with_extension("cpp"));
        let text = format!(
            "StructuredBuffer<float4> a;\nRWStructuredBuffer<float4> o;\n{body}\n\
             [shader(\"compute\")] [numthreads(1, 1, 1)] void cpu_main(uint3 id : SV_DispatchThreadID) {{ probe(id.x); }}\n"
        );
        std::fs::write(&src, text).unwrap();
        let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
            let data = std::env::var_os("STW_DATA").map(PathBuf::from).unwrap_or_else(|| "/data/stw".into());
            data.join("tools/slang").join(SLANG_VERSION).join("bin/slangc")
        });
        let mut c = Command::new(slangc);
        c.arg(&src).args(["-target", "cpp", "-entry", "cpu_main", "-stage", "compute", "-o"]).arg(&cpp);
        for i in includes {
            c.arg("-I").arg(i);
        }
        run(&mut c);
        let code = std::fs::read_to_string(&cpp).unwrap();
        std::fs::write(&cpp, code + MAIN).unwrap();
        run(Command::new(std::env::var("CXX").unwrap_or_else(|_| "c++".into())).args(["-O2", "-w", "-pthread", "-o"]).arg(&base).arg(&cpp));
        let _ = (std::fs::remove_file(src), std::fs::remove_file(cpp));
        Shader(base)
    }

    /// Calls `probe(0..n)`; it may write `per` values each, `o[i * per + k]`.
    pub fn run(&self, n: usize, per: usize, a: &[[f32; 4]]) -> Vec<[f32; 4]> {
        static CALL: AtomicU32 = AtomicU32::new(0);
        let call = CALL.fetch_add(1, Ordering::Relaxed);
        let (from, to) = (self.0.with_extension(format!("{call}.a")), self.0.with_extension(format!("{call}.o")));
        std::fs::write(&from, a.iter().flatten().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>()).unwrap();
        run(Command::new(&self.0).arg(&from).arg(&to).arg(n.to_string()).arg((n * per).to_string()));
        let out = std::fs::read(&to).unwrap();
        let _ = (std::fs::remove_file(from), std::fs::remove_file(to));
        out.chunks_exact(16).map(|r| std::array::from_fn(|k| f32::from_le_bytes(r[4 * k..4 * k + 4].try_into().unwrap()))).collect()
    }
}

/// The text of the function or struct of `src` that begins with `head`.
pub fn item(src: &str, head: &str) -> String {
    let start = src.find(head).unwrap_or_else(|| panic!("no `{head}` in the shader"));
    let mut depth = 0;
    for (k, c) in src[start..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    let end = if head.starts_with("struct") { ";" } else { "" };
                    return format!("{}{end}\n", &src[start..start + k + 1]);
                }
            }
            _ => {}
        }
    }
    panic!("`{head}` has no end")
}

/// Replaces the one place where `from` stands.
pub fn patch(src: &str, from: &str, to: &str) -> String {
    assert_eq!(src.matches(from).count(), 1, "`{from}` must stand once in the shader");
    src.replace(from, to)
}

fn run(c: &mut Command) {
    let t = std::time::Instant::now();
    let out = c.output().unwrap_or_else(|e| panic!("{c:?}: {e}"));
    assert!(out.status.success(), "{c:?}\n{}", String::from_utf8_lossy(&out.stderr));
    if t.elapsed().as_secs_f32() > 1.0 { eprintln!("{:.1} s: {:?}", t.elapsed().as_secs_f32(), c.get_program()); }
}
