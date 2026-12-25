//! Runs functions of the shaders as they are written, on the CPU: Slang's scalar code is also
//! C++, so the text of the function goes through the system compiler (which cargo needs anyway).
use std::process::Command;
use stw_trees_broadleaf::crown::library;
use stw_trees_broadleaf::species::SPECIES;

const PRELUDE: &str = "#include <cmath>\n#include <cstdio>\nusing uint = unsigned;\n\
struct float2 { float x, y; float2(float a, float b) : x(a), y(b) {} };\n\
static float min(float a, float b) { return a < b ? a : b; }\nstatic float max(float a, float b) { return a > b ? a : b; }\n\
static float saturate(float x) { return min(max(x, 0.f), 1.f); }\n\
static float smoothstep(float a, float b, float x) { float t = saturate((x - a) / (b - a)); return t * t * (3 - 2 * t); }\n\
struct float3 { float x, y, z; float3(float a, float b, float c) : x(a), y(b), z(c) {} };\n\
static float3 operator-(float3 a, float3 b) { return float3(a.x - b.x, a.y - b.y, a.z - b.z); }\n\
static float3 operator/(float3 a, float3 b) { return float3(a.x / b.x, a.y / b.y, a.z / b.z); }\n\
static float dot(float3 a, float3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }\n\
struct Row { float3 xyz; };\nstruct LeafArch { Row crown_c, crown_r; };\n";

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

/// Without leaves nothing in the crown shades the bark (the twigs go with the leaf draws).
/// Before the fix a bare cottonwood kept its summer extinction: see the printed shade.
#[test]
fn bark_of_a_leafless_crown_is_not_shaded_by_leaves() {
    let src = include_str!("../shaders/broadleaf.slang");
    for c in library().iter().filter(|c| c.arch.variant == 0) {
        let a = &c.arch;
        // From the crown's centre toward a winter noon sun, 26 degrees high.
        let (sin, cos) = 26f32.to_radians().sin_cos();
        let path = 1.0 / ((cos / a.crown_r.x).powi(2) + (sin / a.crown_r.z).powi(2)).sqrt();
        eprintln!("{:22} summer sun at the crown's centre {:.3}", SPECIES[a.species as usize].name, (-a.k_ext * path).exp());
        let k = run(src, "bark_extinction", &format!(
            "float k = {:?}f; printf(\"%g\\n%g\\n%g\\n%g\\n\", bark_extinction(false, 0u, 0.f, k), bark_extinction(false, 0u, 1.f, k), bark_extinction(true, 0u, 0.f, k), bark_extinction(false, 4u, 1.f, k));",
            a.k_ext
        ));
        let near = |x: f32| (x - a.k_ext).abs() < 1e-4;
        assert!(near(k[0]) && k[1] == 0.0 && k[2] == 0.0 && near(k[3]), "{k:?} for {}", a.k_ext);
    }
}

/// Leaf sizes change continuously up to the full count and the leaf area stays. Before the fix a
/// fifth of the leaves jumped from an average third of their area to all of it at the last step.
#[test]
fn leaves_do_not_pop_at_the_full_count() {
    let src = include_str!("../shaders/leaves.slang");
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

/// The way of a light ray through the crown, also for a leaf outside the ellipsoid. Before the fix
/// such a leaf had no crown between it and the sun even on the shaded side, so past the sun map
/// crowns kept a sunlit rim all round.
#[test]
fn leaves_outside_the_ellipsoid_are_shaded_by_the_crown() {
    let src = include_str!("../shaders/leaves.slang");
    let path = |p: [f32; 3], d: [f32; 3]| {
        run(src, "crown_path", &format!(
            "LeafArch a = {{ {{ float3(0, 0, 10) }}, {{ float3(4, 4, 5) }} }}; printf(\"%g\\n\", crown_path(a, float3({}, {}, {}), float3({}, {}, {})));",
            p[0], p[1], p[2], d[0], d[1], d[2]
        ))[0]
    };
    // From the centre, from just inside and just outside the shaded edge, and from the sunny edge.
    let v = [path([0.0, 0.0, 10.0], [1.0, 0.0, 0.0]), path([-3.99, 0.0, 10.0], [1.0, 0.0, 0.0]), path([-4.01, 0.0, 10.0], [1.0, 0.0, 0.0]), path([4.01, 0.0, 10.0], [1.0, 0.0, 0.0]), path([-3.0, 4.1, 10.0], [1.0, 0.0, 0.0])];
    // How many leaves this is about, for a sun 35 degrees high.
    let sun = glam::Vec3::new(35f32.to_radians().cos(), 0.0, 35f32.to_radians().sin());
    for c in library().iter().filter(|c| c.arch.variant == 0) {
        let (a, mut out) = (&c.arch, 0);
        for l in &c.leaves[..4000] {
            let p = c.origin + glam::Vec3::new((l.0[0] & 0xffff) as f32, (l.0[0] >> 16) as f32, (l.0[1] & 0xffff) as f32) * (c.extent / 65535.0);
            let (q, e) = ((p - a.crown_c) / a.crown_r, sun / a.crown_r);
            let (aa, b, cc) = (e.dot(e), q.dot(e), q.dot(q) - 1.0);
            out += (cc > 0.0 && b < 0.0 && b * b > aa * cc && 2.0 * (b * b - aa * cc).sqrt() / aa > 1.0) as u32;
        }
        eprintln!("{:22} {:4.1}% of the leaves outside the ellipsoid with over 1 m of crown toward the sun", SPECIES[a.species as usize].name, out as f32 / 40.0);
    }
    let near = |a: f32, b: f32| (a - b).abs() < 0.05;
    assert!(near(v[0], 4.0) && near(v[1], 8.0) && near(v[2], 8.0) && v[3] == 0.0 && v[4] == 0.0, "{v:?}");
}

/// Wood must not sag away from its leaves: leaves.slang draws leaves and twigs without a snow
/// load, so the limbs of a broadleaf under snow keep their place too. Before the fix a limb 8 m
/// out sank 0.9 m below its leaves in an autumn or May storm.
#[test]
fn snow_does_not_part_broadleaf_wood_from_its_leaves() {
    let v = run(include_str!("../shaders/broadleaf.slang"), "snow_sag", "printf(\"%g\\n%g\\n\", snow_sag(0u, 8.f, 9.f, 1.f), snow_sag(4u, 3.f, 9.f, 1.f));");
    assert!(v[0] == 0.0 && v[1] > 0.3, "{v:?}");
    assert!(!include_str!("../shaders/leaves.slang").contains("snow_sag"));
}
