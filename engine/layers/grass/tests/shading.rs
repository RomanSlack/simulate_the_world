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

/// Just enough of Slang's vectors for the leaf functions. Swizzled members are named fields.
const VECTORS: &str = "#include <cmath>\n#include <cstdio>\nusing uint = unsigned;\n#undef PI\n\
struct float2 { float x, y; float2(float a = 0) : x(a), y(a) {} float2(float a, float b) : x(a), y(b) {} };\n\
struct float3 { float x, y, z; float3(double a = 0) : x(a), y(a), z(a) {} float3(double a, double b, double c) : x(a), y(b), z(c) {} float3 operator-() const { return {-x, -y, -z}; } };\n\
struct float3x3 { float3 a, b, c; float3x3(float3 p, float3 q, float3 r) : a(p), b(q), c(r) {} };\n\
#define OP(o) static float3 operator o(float3 a, float3 b) { return {a.x o b.x, a.y o b.y, a.z o b.z}; } static float2 operator o(float2 a, float2 b) { return {a.x o b.x, a.y o b.y}; }\n\
OP(+) OP(-) OP(*) OP(/)\n\
#define SET(o) template <class T, class U> static T& operator o##=(T& a, U b) { return a = a o b; }\n\
SET(+) SET(*) SET(/)\n\
static double min(double a, double b) { return a < b ? a : b; }\nstatic double max(double a, double b) { return a > b ? a : b; }\n\
static double clamp(double x, double a, double b) { return min(max(x, a), b); }\nstatic double saturate(double x) { return clamp(x, 0, 1); }\n\
static float3 saturate(float3 a) { return {saturate(a.x), saturate(a.y), saturate(a.z)}; }\n\
static double lerp(double a, double b, double t) { return a + (b - a) * t; }\nstatic float3 lerp(float3 a, float3 b, double t) { return a + (b - a) * float3(t); }\n\
static double smoothstep(double a, double b, double x) { double t = saturate((x - a) / (b - a)); return t * t * (3 - 2 * t); }\n\
static double rsqrt(double x) { return 1 / std::sqrt(x); }\n\
static float dot(float3 a, float3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }\nstatic float dot(float2 a, float2 b) { return a.x * b.x + a.y * b.y; }\n\
static float length(float3 a) { return std::sqrt(dot(a, a)); }\nstatic float3 normalize(float3 a) { return a / float3(length(a)); }\n\
static float3 cross(float3 a, float3 b) { return {a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x}; }\n\
static float3 mul(float3x3 m, float3 v) { return {dot(m.a, v), dot(m.b, v), dot(m.c, v)}; }\n\
#define abs std::fabs\n\
struct Four { float3 xyz, rgb; };\nstatic struct { Four sun, basis_u, sun_w, sky_w; } fr;\n\
static float tuft_h = 1, tuft_near = 0;\nstatic const float PI = 3.14159265f;\n\
struct Sun { float2 xy; float z; };\nstruct LeafMean { Sun sun; float2 sky; };\n";

/// The canopy's mean leaf is the average of the blades' own shade over 16 azimuths. A change to
/// `leaf_shade2` alone would part the far grass from the near.
#[test]
fn canopy_mean_leaf_is_the_blades_leaf() {
    if !compiler() {
        return;
    }
    let grass = include_str!("../shaders/grass.slang");
    let light = include_str!("../../lighting-gi/shaders/foliage_light.slang");
    let body = |source: &str, name: &str| {
        let at = source.find(&format!(" {name}(")).unwrap_or_else(|| panic!("no function {name}"));
        let start = source[..at].rfind('\n').unwrap() + 1;
        source[start..start + source[start..].find("\n}\n").unwrap() + 3].to_string()
    };
    let tint = grass.lines().find(|l| l.contains("float3 LEAF_TINT =")).unwrap();
    let mut code = format!("{tint}\n{}", body(light, "foliage_gain"));
    for f in ["cyl_lambert", "cuticle_spec", "leaf_shade2", "leaf_mean", "mean_leaf_shade"] {
        code += &body(grass, f);
    }
    let code = code
        .replace("out float3 ", "float3& ")
        .replace("o.sun = float3(0.0);", "o.sun = Sun{float2(0.f), 0.f};")
        .replace("o.sun /= max(sum, 1e-4);", "o.sun.xy /= float2(max(sum, 1e-4)); o.sun.z /= max(sum, 1e-4);")
        .replace("lm.sun.x ", "lm.sun.xy.x ")
        .replace("lm.sun.y ", "lm.sun.xy.y ");
    let main = "static uint s = 1; static double u() { s = s * 1664525u + 1013904223u; return (s >> 8) / 16777216.0; }
        static float3 dir() { return normalize(float3(u() * 2 - 1, u() * 2 - 1, u() * 2 - 1)); }
        int main() { double worst = 0; for (int i = 0; i < 4000; i++) {
            float3 up = dir(), ea = normalize(cross(up, dir())), no = cross(up, ea), gn = normalize(up + dir() * float3(.3));
            float3 v = dir(), L = dir(); if (dot(v, up) < 0) v = -v; if (dot(L, up) < 0) L = -L;
            fr.sun.xyz = L; fr.basis_u.xyz = up; fr.sun_w.rgb = float3(1.2, 1.1, .9); fr.sky_w.rgb = float3(.2, .25, .4);
            tuft_h = u(); float3 R(.05 + .4 * u(), .05 + .4 * u(), .05 + .4 * u()); float T = u(), lean = .1 + .8 * u(), vs = u(), vk = u(); bool stems = u() < .5;
            float3 m, ms, d; double sum = 0;
            for (int k = 0; k < 16; k++) { double p = (k + .5) * PI / 8; float3 a = ea * float3(cos(p)) + no * float3(sin(p)), t = gn * float3(cos(lean)) + a * float3(sin(lean));
                float3 n = normalize(cross(t, normalize(cross(up, a)))); bool round = stems && (k & 1); float tv = dot(t, v);
                double w = round ? std::sqrt(max(1 - tv * tv, 0)) : abs(dot(n, v));
                m += float3(w) * leaf_shade2(n, t, v, R, T, vs, vk, round, d); ms += float3(w) * d; sum += w; }
            float3 d2, m2 = mean_leaf_shade(leaf_mean(gn, v, L, up, ea, no, lean, stems), R, T, vs, vk, d2);
            float3 e = m / float3(sum) - m2, f = ms / float3(sum) - d2;
            worst = max(worst, max(length(e), length(f))); } printf(\"%g\\n\", worst); }";
    let base = std::env::temp_dir().join(format!("stw-leaf-{}", std::process::id()));
    let cpp = base.with_extension("cpp");
    std::fs::write(&cpp, format!("{VECTORS}{code}{main}")).unwrap();
    let built = Command::new("c++").arg("-w").arg(&cpp).arg("-o").arg(&base).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let out = Command::new(&base).output().unwrap();
    let _ = (std::fs::remove_file(&cpp), std::fs::remove_file(&base));
    let worst: f32 = String::from_utf8(out.stdout).unwrap().trim().parse().unwrap();
    eprintln!("largest difference {worst:e} of a leaf in full sun near 1");
    assert!(worst < 1e-4, "the canopy's leaf is {worst} off the blades'");
}
