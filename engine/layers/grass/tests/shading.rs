//! Runs functions of the shaders as they are written, on the CPU: Slang's scalar code is also
//! C++, so the text of the function goes through the system compiler (which cargo needs anyway).
use std::process::Command;

const PRELUDE: &str = "#include <cmath>\n#include <cstdio>\n#include <initializer_list>\nusing uint = unsigned;\n\
struct float2 { float x, y; float2(float a = 0, float b = 0) : x(a), y(b) {} };\n\
static float2 operator+(float2 a, float2 b) { return {a.x + b.x, a.y + b.y}; }\nstatic float2 operator-(float2 a, float2 b) { return {a.x - b.x, a.y - b.y}; }\n\
static float2 operator/(float2 a, float b) { return {a.x / b, a.y / b}; }\nstatic float length(float2 a) { return sqrtf(a.x * a.x + a.y * a.y); }\n\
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

/// Hollows collect water whichever way they run. The grid's axes are not east and north: at Salt
/// Lake i runs south, and the sum along the wrong axes gave a swale running north nothing, one
/// running east a quarter and a bowl an eighth of its curvature, so swales never turned green.
#[test]
fn swales_are_wet_in_every_direction() {
    if !compiler() {
        return;
    }
    let text = between(&GRASS[GRASS.find("// Wetness from the lidar").unwrap()..], "", "wet = nw * saturate(");
    // one lattice step at 40.7 N, 111.9 W: i (0, -.983), j (.919, .241) east and north; l2f is the inverse
    let code = "struct float4 { float x, y, z, w; };
        static float4 operator-(float4 a, float4 b) { return {a.x - b.x, a.y - b.y, a.z - b.z, a.w - b.w}; }
        static float4 operator/(float4 a, float b) { return {a.x / b, a.y / b, a.z / b, a.w / b}; }
        struct { float4 l2f; } fr = {{.2668f, -1.0173f, 1.0881f, 0.f}};
        static float A, B, C; // curvature along east, north, and mixed
        struct { float4 SampleLevel(int, float2 t, float) { float e = .919f * t.y, n = -.983f * t.x + .241f * t.y; return {-(A * e + C * n), -(C * e + B * n), 1.f, 0.f}; } } norm_tex;\n";
    let body = format!(
        "int lin = 0; float nsz = 1; float2 tq(.3f, .7f);
        for (int k = 0; k < 12; k++) {{ float a = k * .2618f; A = .02f * cosf(a) * cosf(a); B = .02f * sinf(a) * sinf(a); C = .02f * cosf(a) * sinf(a);
        {text} printf(\"%g\\n\", -div / .02f); }}"
    );
    let v = run("swale", code, &body);
    assert!(v.iter().all(|x| (x - 1.0).abs() < 0.1), "share of the curvature seen, every 15 degrees: {v:.2?}");
}

/// Far tufts see the creeks and banks the blades before them see: none stands in a creek the 4.4 m
/// ground misses, and beside a mountain lake they are as short and green as the blades.
#[test]
fn far_tufts_follow_the_blades_water() {
    if !compiler() {
        return;
    }
    let place = &GRASS[GRASS.find("void place_far_cs(").unwrap()..];
    let text = between(place, "if (e.y > .35) return;", "clumps[bucket");
    let code = "struct int2 { int x, y; }; struct int4 { int x, y, z, w; }; struct uint2 { uint x, y; };
        struct uint4 { uint x, y, z, w; uint4(uint a = 0, uint b = 0, uint c = 0, uint d = 0) : x(a), y(b), z(c), w(d) {} };
        struct float3 { float x, y, z; float2 xy() { return {x, y}; } }; static float3 operator+(float3 a, float3 b) { return {a.x + b.x, a.y + b.y, a.z + b.z}; }
        struct float4 { float x, y, z, w; float4(float a = 0, float b = 0, float c = 0, float d = 0) : x(a), y(b), z(c), w(d) {} float4(float3 v, float d) : x(v.x), y(v.y), z(v.z), w(d) {} };
        static float length(float3 a) { return sqrtf(a.x * a.x + a.y * a.y + a.z * a.z); }
        static float abs(float x) { return fabsf(x); }
        static float smoothstep(float a, float b, float x) { float t = saturate((x - a) / (b - a)); return t * t * (3 - 2 * t); }
        static int clamp(int x, int a, int b) { return x < a ? a : x > b ? b : x; }
        static uint asuint(float x) { uint u; __builtin_memcpy(&u, &x, 4); return u; }
        struct { int4 grid; struct { float3 xyz; } anchor_rel; int anchor, view_proj; } fr = {{256, 256, -32768, -32768}, {{0, 0, 0}}, 0, 0};
        static float metres = 0, WET = 0, BANK = 0; const float FAR_R0 = 210, FAR_R1 = 285; const uint CAPACITY = 9;
        static float2 grid_wet(float, float) { return {WET, BANK}; }
        static float3 rel_offset(int, int, int, float2, float) { return {metres, 0, 0}; }
        static float3 to_ecef(float3 v) { return v; } static float3 to_local(float3 v) { return v; }
        static uint4 hash4(uint, uint, uint, uint) { return {0, 0, 0, 0}; } static float hashf(uint) { return 0; }
        static float explicit_weight(float) { return 0; } static float far_keep(float, float) { return 1; }
        static float4 mul(int, float4) { return {0, 0, 0, 100}; }
        static uint lod_bucket(float) { return 0; } static float lens_dist(float x) { return x; }
        static uint args[8]; static void InterlockedAdd(uint& to, uint by, uint& was) { was = to; to += by; }
        static uint inoise8(uint2, uint, uint) { return 127; } static uint patch8(uint2, uint) { return 200; }
        struct Clump { float4 pos; uint4 info; };\n";
    let text = text.replace(").xy)", ").xy())");
    let body = format!(
        "int2 u = {{0, 0}}; uint2 absu = {{0, 0}}; uint4 h = {{0, 0, 0, 0}}; uint q = 0; float2 e(0, 0);
        auto tuft = [&](int at, float d, float wet, float bank) {{
            float size = 0, cured = 0; u.x = at; metres = d; WET = wet; BANK = bank;
            [&] {{ {text} __builtin_memcpy(&size, &o.info.w, 4); cured = float(o.info.x >> 24); }}();
            printf(\"%g\\n%g\\n\", size, cured); }};
        tuft(16000, 35, 0, 0); tuft(16000, 35, 1, 0); tuft(16000, 35, 0, 1); tuft(40000, 90, 1, 1);"
    );
    let v = run("far-water", code, &body);
    assert_eq!(v[..2], [1.0, 200.0], "dry ground");
    assert_eq!(v[2], 0.0, "a tuft stands in a creek");
    assert!((v[4] - 0.31).abs() < 1e-3 && v[5] == 75.0, "lake bank: size {} cured {}, the blades have .31 and 75", v[4], v[5]);
    assert_eq!(v[6..], [1.0, 200.0], "outside the blades' window its edge texels must not count");
}

/// Wind bends a blade, it does not stretch it. The push used to be added to the rest shape: a
/// leaning stalk grew by 28 % at 20 m/s, one leaning into the wind shrank by 18 %.
#[test]
fn wind_keeps_the_length_of_a_blade() {
    if !compiler() {
        return;
    }
    let text = between(GRASS, "float3 drift = gusts[0] * give * len;", "if (kinked)");
    let turned = if GRASS.contains("float3 turned(") { function(GRASS, "turned") } else { "" };
    let code = format!(
        "struct float3 {{ float x, y, z; }};
        static float3 operator+(float3 a, float3 b) {{ return {{a.x + b.x, a.y + b.y, a.z + b.z}}; }}
        static float3 operator-(float3 a, float3 b) {{ return {{a.x - b.x, a.y - b.y, a.z - b.z}}; }}
        static float3 operator*(float3 a, float s) {{ return {{a.x * s, a.y * s, a.z * s}}; }}
        static float3 operator*(float s, float3 a) {{ return a * s; }}
        static float length(float3 a) {{ return sqrtf(a.x * a.x + a.y * a.y + a.z * a.z); }}
        static float3 normalize(float3 a) {{ return a * (1 / length(a)); }}
        {} {} {turned}\n",
        function(GRASS, "bez"),
        function(GRASS, "bez_d"),
    );
    // stalks (give 1.3) and leaves (.8), upright to well bent, at 10 and 20 m/s either way
    let body = format!(
        "float3 up = {{0, 0, 1}}; float len = .5f, buried = 0;
        for (float give : {{1.3f, .8f}}) for (float lean : {{.05f, .45f, .9f}}) for (float wind : {{-20.f, -10.f, 10.f, 20.f}}) {{
            float push = .69f * wind / (7 + fabsf(wind)) * 1.17f, l1 = lean * 1.6f + .1f;
            float3 gusts[2] = {{{{push, 0, 0}}, {{0, 0, 0}}}}, p0 = {{0, 0, 0}};
            float3 p1 = p0 + float3{{sinf(lean), 0, cosf(lean)}} * (len * .5f), p2 = p1 + float3{{sinf(l1), 0, cosf(l1)}} * (len * .5f);
            float bent = 0, still = 0, off = 1; float3 a = p0, b = p0;
            for (int k = 1; k <= 200; k++) {{
                float t = k / 200.f, span = t; {text}
                bent += length(pc - a); still += length(pc + before - b);
                float3 d = normalize(pc - a); off = min(off, d.x * tg.x + d.z * tg.z); a = pc; b = pc + before; }}
            printf(\"%g\\n%g\\n%g\\n\", bent / still, still / len, off); }}"
    );
    let v = run("length", &code, &body);
    let ratio: Vec<f32> = v.chunks(3).map(|c| c[0]).collect();
    println!("tangent, least cosine {:.3}", v.chunks(3).map(|c| c[2]).fold(1.0, f32::min));
    assert!(ratio.iter().all(|r| (r - 1.0).abs() < 0.01), "length in the wind over length at rest: {ratio:.2?}");
}
