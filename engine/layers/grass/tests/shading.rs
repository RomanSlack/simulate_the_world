//! Runs functions of the shaders as they are written, on the CPU: Slang's scalar code is also
//! C++, so the text of the function goes through the system compiler (which cargo needs anyway).
use std::process::Command;

const PRELUDE: &str = "#include <cmath>\n#include <cstdio>\n#include <initializer_list>\nusing uint = unsigned;\n\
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

/// The text of function `name` of `source`.
fn function<'a>(source: &'a str, name: &str) -> &'a str {
    let at = source.find(&format!(" {name}(")).unwrap_or_else(|| panic!("no function {name}"));
    let start = source[..at].rfind('\n').unwrap() + 1;
    &source[start..start + source[start..].find("\n}\n").unwrap() + 3]
}

/// The text of `source` from `from` up to `to`.
fn between<'a>(source: &'a str, from: &str, to: &str) -> &'a str {
    let start = source.find(from).unwrap_or_else(|| panic!("no text {from}"));
    &source[start..start + source[start..].find(to).unwrap_or_else(|| panic!("no text {to}"))]
}

/// The numbers `body` prints, one per line, with `code` in scope.
fn run(tag: &str, code: &str, body: &str) -> Vec<f32> {
    let base = std::env::temp_dir().join(format!("stw-{tag}-{}", std::process::id()));
    let cpp = base.with_extension("cpp");
    std::fs::write(&cpp, format!("{PRELUDE}{code}int main() {{ {body} }}\n")).unwrap();
    let built = Command::new("c++").arg(&cpp).arg("-o").arg(&base).output().unwrap();
    assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
    let out = Command::new(&base).output().unwrap();
    let _ = (std::fs::remove_file(&cpp), std::fs::remove_file(&base));
    String::from_utf8(out.stdout).unwrap().lines().map(|l| l.parse().unwrap()).collect()
}

const GRASS: &str = include_str!("../shaders/grass.slang");
/// What the placement text below needs besides [`PRELUDE`].
const PLACE: &str = "static float lerp(float a, float b, float t) { return a + (b - a) * t; }\n\
static float smoothstep(float a, float b, float x) { float t = saturate((x - a) / (b - a)); return t * t * (3 - 2 * t); }\n\
static float length(float x) { return fabsf(x); }\n\
struct { struct { float y; } debug; struct { float w; } anchor_rel; } fr;\n\
struct { struct { float z; } shape; struct { uint x, y; } count; } S;\n";

/// Walking forward, no far tuft appears in one step. Before the fix the ranks over 0.83 jumped
/// by up to a whole tuft at 75 m.
#[test]
fn far_tufts_thin_without_a_seam() {
    if !compiler() {
        return;
    }
    let v = run("far_keep", function(GRASS, "far_keep"), "for (int i = 540; i < 2850; i++) { float worst = 0, sum = 0; for (int r = 0; r < 500; r++) {
        float a = far_keep(i * .1f, (r + .5f) / 500), b = far_keep((i + 1) * .1f, (r + .5f) / 500);
        worst = max(worst, fabsf(a - b)); sum += a; }
        printf(\"%g\\n%g\\n\", worst, sum / 500 * max(1.f, i * .1f / 75)); }");
    let step = v.iter().step_by(2).fold(0f32, |a, &b| a.max(b));
    let (lo, hi) = v.iter().skip(1).step_by(2).fold((f32::MAX, 0f32), |(l, h), &x| (l.min(x), h.max(x)));
    eprintln!("largest step in 10 cm {step:.3}; density over the 75 / d law {lo:.2} to {hi:.2}");
    assert!(step < 0.02, "a tuft changes by {step} in 10 cm");
    assert!(lo > 0.65 && hi < 1.08, "density {lo} to {hi} of the law");
}

/// Every leaf and stalk a tuft keeps gets a blade of its bucket's draw. Before the fix two counts
/// rounded up made 17 of 16, and the one left out was the only stalk: bluebunch wheatgrass and
/// mountain brome lost all their seed heads in one step at 20 m.
#[test]
fn no_stalk_is_left_out_of_the_draw() {
    if !compiler() {
        return;
    }
    let consts: String = ["BUCKET_BLADES[4]", "WMIN_PX", "LENS_REF"].iter().map(|c| format!("{};\n", between(GRASS, &format!("static const {} {c} =", if c.contains('[') { "uint" } else { "float" }), ";"))).collect();
    let rule = if GRASS.contains(" lod_bucket(") { format!("{}{}", function(GRASS, "lens_dist"), function(GRASS, "lod_bucket")) } else { String::new() };
    let budget = between(GRASS, "float ppm = fr.anchor_rel.w / dist;", "// One bucket across the whole near band");
    let code = format!(
        "{PLACE}{consts}{rule}static void tuft(float dist) {{ {budget}
        float leaves = 0, stalks = 0;
        for (uint b = 0; b < BUCKET_BLADES[bucket]; b++) {{
            if (b < dl_n) leaves += saturate(fl - b);
            else if (b < dl_n + dc_n) stalks += saturate(fcn - (b - dl_n)); }}
        printf(\"%g\\n%g\\n\", leaves / fl, stalks / fcn); }}\n"
    );
    for s in stw_grass::SPECIES {
        let body = format!(
            "S.count.x = {}; S.count.y = {}; S.shape.z = {};
            for (float ppr : {{1158.f, 2316.f, 4102.f}}) {{ fr.anchor_rel.w = ppr; for (int i = 10; i < 540; i++) tuft(i * .1f); }}",
            s.leaves, s.culms, s.width_m
        );
        let v = run(&format!("budget-{}", s.code), &code, &body);
        let worst = |k: usize| v.iter().skip(k).step_by(2).fold(f32::MAX, |a, &b| a.min(b));
        assert!(worst(0) > 0.99 && worst(1) > 0.99, "{}: down to {:.2} of the leaves and {:.2} of the stalks drawn", s.code, worst(0), worst(1));
    }
}

/// Buckets are drawn far to near and every blade writes depth, so a far tuft must share the bucket
/// of the clumps at its distance. Before the fix all far tufts came first, and at 22 to 54 m each
/// nearly transparent wisp cut a hole into the blades behind it.
#[test]
fn far_tufts_are_drawn_with_the_clumps_beside_them() {
    if !compiler() {
        return;
    }
    let place = function(GRASS, "place_far_cs");
    let bucket = if place.contains("uint bucket = ") { between(place, "uint bucket = ", "\n").to_string() } else { format!("uint bucket = {};", between(&place[place.find("args[").unwrap() + 5..], "", " *")) };
    let code = format!("{PLACE}{};\n{}{}", between(GRASS, "static const float LENS_REF =", ";"), function(GRASS, "lens_dist"), function(GRASS, "lod_bucket"));
    let body = format!(
        "for (float ppr : {{1158.f, 4102.f}}) {{ fr.anchor_rel.w = ppr; for (float pos = 20; pos < 285; pos += .5f) {{ {bucket}
        printf(\"%g\\n\", float(bucket) - float(lod_bucket(lens_dist(pos)))); }} }}"
    );
    let off = run("far-bucket", &code, &body).iter().filter(|&&d| d != 0.0).count();
    assert_eq!(off, 0, "far tufts out of order at {off} of 1060 distances");
}
