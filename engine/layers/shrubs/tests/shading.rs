//! Runs functions of the shaders as they are written, on the CPU: Slang's scalar code is also
//! C++, so the text of the function goes through the system compiler (which cargo needs anyway).
use std::process::Command;

const PRELUDE: &str = "#include <cmath>\n#include <cstdio>\nusing uint = unsigned;\n\
struct float2 { float x, y; float2(float a, float b) : x(a), y(b) {} };\n\
struct float3 { float x, y, z; float3(float a, float b, float c) : x(a), y(b), z(c) {} };\n\
static float3 operator/(float3 a, float s) { return float3(a.x / s, a.y / s, a.z / s); }\nstatic float3 operator-(float3 a) { return float3(-a.x, -a.y, -a.z); }\n\
static float dot(float3 a, float3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }\nstatic float length(float3 a) { return std::sqrt(dot(a, a)); }\n\
static float3 cross(float3 a, float3 b) { return float3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x); }\n\
static float min(float a, float b) { return a < b ? a : b; }\nstatic float max(float a, float b) { return a > b ? a : b; }\n\
static float saturate(float x) { return min(max(x, 0.f), 1.f); }\n";

/// Whether the shader text can be compiled here.
fn compiler() -> bool {
    let found = Command::new("c++").arg("--version").output().is_ok();
    if !found {
        eprintln!("skipped: no c++ compiler");
    }
    found
}

/// The numbers `body` prints, one per line, with function `name` of `source` in scope.
fn run(source: &str, name: &str, body: &str) -> Vec<f32> {
    let at = source.find(&format!(" {name}(")).unwrap_or_else(|| panic!("no function {name}"));
    let start = source[..at].rfind('\n').unwrap() + 1;
    let end = start + source[start..].find("\n}\n").unwrap() + 3;
    let base = std::env::temp_dir().join(format!("stw-{name}-{}", std::process::id()));
    let cpp = base.with_extension("cpp");
    std::fs::write(&cpp, format!("{PRELUDE}{}int main() {{ {body} }}\n", &source[start..end])).unwrap();
    let built = Command::new("c++").arg(&cpp).arg("-o").arg(&base).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let out = Command::new(&base).output().unwrap();
    let _ = (std::fs::remove_file(&cpp), std::fs::remove_file(&base));
    String::from_utf8(out.stdout).unwrap().lines().map(|l| l.parse().unwrap()).collect()
}

/// Leaf sizes change continuously up to the full count and the leaf area stays. Before the fix a
/// fifth of the leaves jumped from an average third of their area to all of it at the last step.
#[test]
fn leaves_do_not_pop_at_the_full_count() {
    if !compiler() {
        return;
    }
    let src = include_str!("../shaders/near.slang");
    // Length factor of 1000 leaves at two counts one leaf in 2000 apart, over the whole range.
    let v = run(src, "leaf_lod", "for (int i = 50; i <= 1999; i++) { float worst = 0, sum = 0; for (int r = 0; r < 1000; r++) {
        float2 a = leaf_lod(r, i * .5f, 1000), b = leaf_lod(r, (i + 1) * .5f, 1000);
        float la = r < i * .5f ? a.x * sqrtf(a.y) : 0, lb = r < (i + 1) * .5f ? b.x * sqrtf(b.y) : 0;
        worst += (la - lb) * (la - lb); sum += lb * lb; }
        printf(\"%g\\n%g\\n\", sqrtf(worst / 1000), sum / 1000); }");
    let (mut jump, mut area) = (0f32, 0f32);
    for (n, s) in v.chunks(2).enumerate() {
        // Below 100 leaves one leaf is already a step of a percent.
        if n > 150 {
            jump = jump.max(s[0]);
            area = area.max((s[1] - 1.0).abs());
        }
    }
    eprintln!("largest change of leaf length (rms) {jump:.4}, of leaf area {area:.4}");
    assert!(jump < 0.05 && area < 0.02, "rms length jump {jump}, area error {area}");
}

/// On a one pixel wide summit both side neighbours are sky, about 1e29 m away. The cross product
/// overflows, and the normal came out as (0, 0, 0): canopy light was then divided by its floor.
#[test]
fn a_summit_between_two_sky_pixels_has_a_normal() {
    if !compiler() {
        return;
    }
    let src = include_str!("../shaders/shrubs.slang");
    // Looking slightly up at a summit 7 km away; dx to the sky, dy on the ground.
    let v = run(src, "pixel_normal", "float3 p(6900, 0, 900), up(0, 0, 1); float3 dys[3] = { float3(3, 0, 4), float3(1e29f, 0, 1e28f), float3(0, 0, 0) };
        for (float3 dy : dys) { float3 n = pixel_normal(float3(1e27f, 8e28f, 0), dy, p, up); printf(\"%g\\n%g\\n\", length(n), n.z); }
        float3 n = pixel_normal(float3(0, 2, 0), float3(3, 0, 4), p, up); printf(\"%g\\n%g\\n\", length(n), dot(n, p));");
    for c in v[..6].chunks(2) {
        assert!((c[0] - 1.0).abs() < 1e-5 && c[1] > 0.0, "normal of length {}, up {}", c[0], c[1]);
    }
    assert!((v[6] - 1.0).abs() < 1e-5 && v[7] < 0.0, "ordinary ground faces the camera: {:?}", &v[6..]);
}
