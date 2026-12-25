//! Runs shader code on the CPU: Slang's scalar and small vector code is also C++, so the text of
//! a function goes through the system compiler as it is written.
use std::process::Command;

const PRELUDE: &str = r#"#include <cmath>
#include <cstdio>
#include <cstdint>
#include <vector>
#include <algorithm>
#include <initializer_list>
using uint = uint32_t;
struct float2 { float x = 0, y = 0; float2() {} float2(float a, float b) : x(a), y(b) {}
    float2 operator*(float s) const { return {x * s, y * s}; } float2 operator/(float s) const { return {x / s, y / s}; } float2 operator-(float s) const { return {x - s, y - s}; } };
struct float3 { float x = 0, y = 0, z = 0; float3() {} float3(float a, float b, float c) : x(a), y(b), z(c) {} float3(float2 v, float c) : x(v.x), y(v.y), z(c) {}
    float3 operator*(float s) const { return {x * s, y * s, z * s}; } float3 operator+(float3 o) const { return {x + o.x, y + o.y, z + o.z}; } };
struct uint2 { uint x, y; uint2(uint a, uint b) : x(a), y(b) {} };
struct uint4 { uint x, y, z, w; };
static float min(float a, float b) { return a < b ? a : b; }
static float max(float a, float b) { return a > b ? a : b; }
static float saturate(float x) { return min(max(x, 0.f), 1.f); }
static float frac(float x) { return x - floorf(x); }
static float lerp(float a, float b, float t) { return a + (b - a) * t; }
static float3 lerp(float3 a, float3 b, float t) { return a * (1.f - t) + b * t; }
static float smoothstep(float a, float b, float x) { float t = saturate((x - a) / (b - a)); return t * t * (3.f - 2.f * t); }
static float dot(float3 a, float3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static float3 cross(float3 a, float3 b) { return {a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }
static float3 normalize(float3 v) { return v * (1.f / sqrtf(dot(v, v))); }
"#;

/// The text of function `name`.
pub fn function<'a>(source: &'a str, name: &str) -> &'a str {
    let at = source.find(&format!(" {name}(")).unwrap_or_else(|| panic!("no function {name}"));
    let start = source[..at].rfind('\n').unwrap() + 1;
    let end = start + source[start..].find("\n}\n").unwrap() + 3;
    &source[start..end]
}

/// The numbers `main` prints, with `code` in scope. `input` is on its standard input.
pub fn run(name: &str, code: &str, main: &str, input: &[u8]) -> Vec<f64> {
    use std::io::Write;
    let base = std::env::temp_dir().join(format!("stw-{name}-{}", std::process::id()));
    let cpp = base.with_extension("cpp");
    std::fs::write(&cpp, format!("{PRELUDE}{code}\nint main() {{ {main} }}\n")).unwrap();
    let built = Command::new("c++").args(["-O2", "-w"]).arg(&cpp).arg("-o").arg(&base).output().expect("a C++ compiler");
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let mut child = Command::new(&base).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let out = child.wait_with_output().unwrap();
    let _ = (std::fs::remove_file(&cpp), std::fs::remove_file(&base));
    String::from_utf8(out.stdout).unwrap().split_whitespace().map(|l| l.parse().unwrap()).collect()
}
