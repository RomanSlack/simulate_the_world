//! `shaders/season.slang` as it is written, on the CPU (its text is also C++): the leaf season of
//! aspen, maple and birch has no jump and closes over the year.
use std::process::Command;

const PRELUDE: &str = "#include <cmath>\n#include <cstdio>\nusing uint = unsigned;\n\
struct float2 { float x, y; float2(float a, float b) : x(a), y(b) {} };\n\
struct float3 { union { float x, r; }; union { float y, g; }; union { float z, b; }; float3() {} float3(float a, float b, float c) : x(a), y(b), z(c) {} };\n\
struct float4 { float x, y, z, w; float4(float a, float b, float c, float d) : x(a), y(b), z(c), w(d) {} };\n\
static float3 operator+(float3 a, float3 b) { return float3(a.x + b.x, a.y + b.y, a.z + b.z); }\n\
static float3 operator*(float3 a, float3 b) { return float3(a.x * b.x, a.y * b.y, a.z * b.z); }\n\
static float3 operator*(float3 a, float b) { return a * float3(b, b, b); }\n\
static float3 operator*(float b, float3 a) { return a * b; }\n\
static float3 operator/(float3 a, float b) { return a * (1 / b); }\n\
static float dot(float3 a, float3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }\n\
static float max(float a, float b) { return a > b ? a : b; }\n\
static float min(float a, float b) { return a < b ? a : b; }\n\
static float clamp(float x, float a, float b) { return x < a ? a : x > b ? b : x; }\n\
static float saturate(float x) { return clamp(x, 0, 1); }\n\
static float lerp(float a, float b, float t) { return a + (b - a) * t; }\n\
static float3 lerp(float3 a, float3 b, float t) { return a * (1 - t) + b * t; }\n\
static float smoothstep(float a, float b, float x) { float t = clamp((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); }\n";

/// (leaves on the tree, their red) of a clone on days 1 to 367 in quarters, per kind and trait.
fn curves() -> Option<Vec<Vec<[f32; 2]>>> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/shaders/");
    let mut src = include_str!("../shaders/season.slang").to_string();
    // Lane autumn takes the colours from a shared file and adds the elevation as an argument.
    let shared = "#include \"autumn.slang\"";
    if src.contains(shared) {
        let text = std::fs::read_to_string(format!("{dir}autumn.slang")).unwrap();
        src = src.replace(shared, &text.replace("out float ", "float& ").replace("out uint ", "uint& "));
    }
    let more = if src.contains("uint kind, float elevation_m)") { ", 2500.f" } else { "" };
    let base = std::env::temp_dir().join(format!("stw-season-{}", std::process::id()));
    let cpp = base.with_extension("cpp");
    let main = format!(
        "int main() {{ for (uint kind = 0; kind < 3; kind++) for (uint clone = 0; clone < 256; clone += 51) for (int q = 4; q <= 367 * 4; q++) {{
        Season s = leaf_season(clone | clone << 8, q * .25f, kind{more});
        printf(\"%g %g\\n\", s.keep, s.keep * lerp(.04f, s.refl.x, s.turned)); }} }}"
    );
    std::fs::write(&cpp, format!("{PRELUDE}{src}\n{main}\n")).unwrap();
    let Ok(built) = Command::new("c++").arg(&cpp).arg("-o").arg(&base).output() else {
        eprintln!("skipped: no c++ on this machine");
        return None;
    };
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let out = String::from_utf8(Command::new(&base).output().unwrap().stdout).unwrap();
    let _ = (std::fs::remove_file(&cpp), std::fs::remove_file(&base));
    let number = |x: &str| x.parse::<f32>().unwrap();
    let v: Vec<[f32; 2]> = out.lines().map(|l| l.split_once(' ').unwrap()).map(|(a, b)| [number(a), number(b)]).collect();
    Some(v.chunks(367 * 4 - 3).map(<[_]>::to_vec).collect())
}

#[test]
fn leaf_season_has_no_jump_and_closes_over_the_year() {
    let Some(curves) = curves() else { return };
    assert_eq!(curves.len(), 18);
    for (k, c) in curves.iter().enumerate() {
        for (q, w) in c.windows(2).enumerate() {
            // A quarter of the steepest day (15 days of leaf-out: 0.1 a day).
            assert!((w[0][0] - w[1][0]).abs() < 0.026 && (w[0][1] - w[1][1]).abs() < 0.015, "curve {k}, day {}: {w:?}", 1.0 + q as f32 / 4.0);
        }
        // Day 365 to 1, 366 to 1, and the last instant of a leap year to the first of the next.
        for end in [364, 365, 366] {
            assert_eq!(c[end * 4], c[0], "curve {k}, day {}", end + 1);
        }
        assert!(c.iter().any(|v| v[0] > 0.99), "curve {k} never has all its leaves");
    }
}
