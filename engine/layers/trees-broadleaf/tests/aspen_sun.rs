//! Runs a function of leaves.slang as it is written, on the CPU: its text is also C++.
use std::process::Command;

fn function<'a>(source: &'a str, name: &str) -> &'a str {
    let at = source.find(&format!(" {name}(")).unwrap_or_else(|| panic!("no function {name}"));
    let start = source[..at].rfind('\n').unwrap() + 1;
    let end = source[start..].find("}\n").unwrap();
    &source[start..start + end + 2]
}

/// Thinned aspen stems are drawn wider through the length of their rotation. The leaves' optical
/// depth weighs the stored axes with the squared sun direction, so that must stay a unit vector:
/// before the fix a stem at 2 km (2.4 times as wide) had 5.7 times the depth along the horizontal
/// axes and its leaves went dark.
#[test]
fn widened_stems_keep_the_optical_depth_of_their_leaves() {
    let src = include_str!("../shaders/leaves.slang");
    let base = std::env::temp_dir().join(format!("stw-aspen-sun-{}", std::process::id()));
    let cpp = base.with_extension("cpp");
    let code = format!(
        "#include <cmath>\n#include <cstdio>\n#include <initializer_list>\nstruct float2 {{ float x, y; float2(float a, float b) : x(a), y(b) {{}} }};\n\
         struct float3 {{ float x, y, z; float3(float a, float b, float c) : x(a), y(b), z(c) {{}} }};\n\
         static float length(float2 v) {{ return sqrtf(v.x * v.x + v.y * v.y); }}\nstatic float max(float a, float b) {{ return a > b ? a : b; }}\n\
         {}{}int main() {{ for (float w : {{.05f, 1.f, 1.7f, 2.4f, 2.9f}}) {{ float3 s = sun_in_crown(float3(.6f, .3f, .7416f), float2(.8f * w, .6f * w));\n\
         printf(\"%g %g %g\\n\", s.x, s.y, s.z); }} }}\n",
        function(src, "yaw"),
        function(src, "sun_in_crown")
    );
    std::fs::write(&cpp, code).unwrap();
    let Ok(built) = Command::new("c++").arg(&cpp).arg("-o").arg(&base).output() else {
        eprintln!("skipped: no c++ on this machine");
        return;
    };
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let out = String::from_utf8(Command::new(&base).output().unwrap().stdout).unwrap();
    let _ = (std::fs::remove_file(&cpp), std::fs::remove_file(&base));
    for l in out.lines() {
        let v: Vec<f32> = l.split(' ').map(|x| x.parse().unwrap()).collect();
        // The sun turned back by the yaw (0.8, 0.6), at every width.
        assert!((v[0] - 0.66).abs() < 1e-3 && (v[1] + 0.12).abs() < 1e-3 && (v[2] - 0.7416).abs() < 1e-3, "{l}");
    }
    assert_eq!(out.lines().count(), 5);
    assert!(src.contains("float3 sl = sun_in_crown(fr.sun.xyz, irot);"));
}
