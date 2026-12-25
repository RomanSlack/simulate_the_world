//! Runs functions of the shaders as they are written, on the CPU: Slang's scalar code is also
//! C++, so the text of the function goes through the system compiler (which cargo needs anyway).
use std::process::Command;

const PRELUDE: &str = "#include <cmath>\n#include <cstdio>\nusing uint = unsigned;\n\
struct float2 { float x, y; float2(float a, float b) : x(a), y(b) {} };\n\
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

/// Walking forward, no far tuft appears in one step. Before the fix the ranks over 0.83 jumped
/// by up to a whole tuft at 75 m.
#[test]
fn far_tufts_thin_without_a_seam() {
    if !compiler() {
        return;
    }
    let v = run(include_str!("../shaders/grass.slang"), "far_keep", "for (int i = 540; i < 2850; i++) { float worst = 0, sum = 0; for (int r = 0; r < 500; r++) {
        float a = far_keep(i * .1f, (r + .5f) / 500), b = far_keep((i + 1) * .1f, (r + .5f) / 500);
        worst = max(worst, fabsf(a - b)); sum += a; }
        printf(\"%g\\n%g\\n\", worst, sum / 500 * max(1.f, i * .1f / 75)); }");
    let step = v.iter().step_by(2).fold(0f32, |a, &b| a.max(b));
    let (lo, hi) = v.iter().skip(1).step_by(2).fold((f32::MAX, 0f32), |(l, h), &x| (l.min(x), h.max(x)));
    eprintln!("largest step in 10 cm {step:.3}; density over the 75 / d law {lo:.2} to {hi:.2}");
    assert!(step < 0.02, "a tuft changes by {step} in 10 cm");
    assert!(lo > 0.65 && hi < 1.08, "density {lo} to {hi} of the law");
}
