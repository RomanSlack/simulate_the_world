//! Runs a whole shader as it is written, on the CPU: its text goes through the system C++ compiler
//! (which cargo needs anyway) behind the vectors and textures of `slang_cpu.hpp`. A test that
//! passes here says something about the shader itself, not about a copy of it.
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// Compiles `source` with `main` (C++ inside namespace `slang`, ending in a function
/// `void cpu_main()`). `edits` replace text first, for what a CPU cannot do; each must be found.
/// `STW_SHADER_EDIT="from=>to"` breaks the shader on purpose, to see a test fail without a rebuild.
/// `None` when this machine has no C++ compiler.
pub fn compile(name: &str, source: &str, edits: &[(&str, &str)], main: &str) -> Option<PathBuf> {
    if Command::new("c++").arg("--version").output().is_err() {
        eprintln!("skipped: no c++ compiler");
        return None;
    }
    let mut text = source.to_string();
    for (from, to) in edits {
        assert!(text.contains(from), "{name}: the shader no longer has `{from}`: update the test");
        text = text.replace(from, to);
    }
    if let Ok(e) = std::env::var("STW_SHADER_EDIT") {
        let (from, to) = e.split_once("=>").expect("from=>to");
        assert!(text.contains(from), "STW_SHADER_EDIT: no `{from}` in {name}");
        text = text.replace(from, to);
    }
    let mut body = String::new();
    for line in text.lines() {
        if line.starts_with("[shader(") || line.starts_with("[numthreads(") {
            continue;
        }
        // drop semantics: ` : SV_Name`
        let mut rest = line;
        while let Some(at) = rest.find(" : SV_") {
            body.push_str(&rest[..at]);
            let tail = &rest[at + 6..];
            rest = &tail[tail.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(tail.len())..];
        }
        body.push_str(rest);
        body.push('\n');
    }
    let base = std::env::temp_dir().join(format!("stw-{name}-{}", std::process::id()));
    let cpp = base.with_extension("cpp");
    let head = include_str!("slang_cpu.hpp");
    std::fs::write(&cpp, format!("{head}\n{body}\n{main}\n}} // namespace slang\nint main() {{ slang::cpu_main(); }}\n")).unwrap();
    let built = Command::new("c++").args(["-std=c++20", "-O1", "-w", "-fsingle-precision-constant"]).arg(&cpp).arg("-o").arg(&base).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr).chars().take(6000).collect::<String>());
    let _ = std::fs::remove_file(&cpp);
    Some(base)
}

/// Runs the program on `input` and returns its output as f32.
pub fn run(exe: &PathBuf, input: &[u8]) -> Vec<f32> {
    let mut child = Command::new(exe).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let input = input.to_vec();
    let feed = std::thread::spawn(move || stdin.write_all(&input));
    let out = child.wait_with_output().unwrap();
    feed.join().unwrap().unwrap();
    assert!(out.status.success(), "{:?}", out.status);
    out.stdout.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect()
}
