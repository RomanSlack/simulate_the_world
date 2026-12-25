//! Runs functions of shoots.slang as they are written, on the CPU: their text is also C++.
use std::process::Command;

fn function<'a>(source: &'a str, name: &str) -> &'a str {
    let at = source.find(&format!("float2 {name}(")).unwrap_or_else(|| panic!("no function {name}"));
    &source[at..at + source[at..].find("\n}\n").unwrap() + 3]
}

/// A crown keeps its foliage area while its shoots thin with distance, and no shoot changes size
/// in one step. Before the fix the crown swelled to 1.5 to 2 times its area on the way in from
/// 60 m to 33 m (needles 30 to 12 mm), and a fifth of the shoots jumped at the full count.
#[test]
fn far_shoots_keep_their_area_and_do_not_pop() {
    if Command::new("c++").arg("--version").output().is_err() {
        eprintln!("skipped: no c++ compiler");
        return;
    }
    let src = include_str!("../shaders/shoots.slang");
    let base = std::env::temp_dir().join(format!("stw-shoots-{}", std::process::id()));
    let cpp = base.with_extension("cpp");
    let code = format!(
        "#include <cmath>\n#include <cstdio>\nstruct float2 {{ float x, y; float2(float a, float b) : x(a), y(b) {{}} }};\n\
         static float min(float a, float b) {{ return a < b ? a : b; }}\nstatic float max(float a, float b) {{ return a > b ? a : b; }}\n\
         static float saturate(float x) {{ return min(max(x, 0.f), 1.f); }}\n{}{}\
         int main() {{ const int N = 1000; for (float nl = .012f; nl < .06f; nl += .009f) {{ float len = .058f + .55f * nl, fan = 1.1f * nl + .002f;\n\
         for (int i = 200; i < 2 * N; i++) {{ float sum = 0, jump = 0; for (int r = 0; r < N; r++) {{ float a[2] = {{0, 0}};\n\
         for (int s = 0; s < 2; s++) {{ float k = (i + s) * .5f; if (r < k) {{ float2 l = shoot_lod(r, k, N), q = spray_size(len, fan, l.y, l.x); a[s] = q.x * q.y / (len * fan); }} }}\n\
         sum += a[1]; jump += (a[1] - a[0]) * (a[1] - a[0]); }}\nprintf(\"%g %g\\n\", sum / N, sqrtf(jump / N)); }} }} }}\n",
        function(src, "shoot_lod"),
        function(src, "spray_size")
    );
    std::fs::write(&cpp, code).unwrap();
    let built = Command::new("c++").arg("-O1").arg(&cpp).arg("-o").arg(&base).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let out = String::from_utf8(Command::new(&base).output().unwrap().stdout).unwrap();
    let _ = (std::fs::remove_file(&cpp), std::fs::remove_file(&base));
    let (mut lo, mut hi, mut jump) = (f32::MAX, 0f32, 0f32);
    for l in out.lines() {
        let v: Vec<f32> = l.split(' ').map(|x| x.parse().unwrap()).collect();
        (lo, hi, jump) = (lo.min(v[0]), hi.max(v[0]), jump.max(v[1]));
    }
    eprintln!("foliage area {lo:.3} to {hi:.3} of the full crown's, largest step (rms, one shoot of 2000) {jump:.3}");
    assert!(lo > 0.97 && hi < 1.03 && jump < 0.1);
}
