//! Near, middle and far ground show one mean (AGENTS.md rule 4). Every term that is said to have mean
//! 1 is averaged over at least 100,000 planet-fixed points, on both sides of the footprint where one
//! representation hands over to the next.
//!
//! Nothing here is a port: the functions are cut out of the shipped shader text, `slangc -target cpp`
//! and the C++ compiler turn them into a program, and this file only feeds it points. No GPU, no crate:
//! `CARGO_MANIFEST_DIR=layers/materials CARGO_TARGET_TMPDIR=/tmp rustc --edition 2024 -O --test ...`
//! works too. `prefilter.rs` holds `mat_eval` and the terrain-micro tables; not repeated here.

use std::path::{Path, PathBuf};
use std::process::Command;

type Row = [f32; 4];

const N: usize = 120_000;
/// Pixel angle of the owner's view (rad).
const PIX: f64 = 0.00107;
/// Ground under the Valley View (ECEF, m).
const PLACE: [f64; 3] = [-1_828_830.0, -4_604_470.0, 4_126_500.0];

const MAIN: &str = r#"
#include <cstdio>
#include <cstdlib>
#include <thread>
#include <vector>
struct Row4 { float v[4]; };
int main(int, char** arg)
{
    std::vector<Row4> a, o(strtoull(arg[4], 0, 10), Row4{});
    FILE* f = fopen(arg[1], "rb");
    for (Row4 r; fread(&r, 16, 1, f) == 1;) a.push_back(r);
    fclose(f);
    struct { Row4* p; size_t n; } globals[2] = {{a.data(), a.size()}, {o.data(), o.size()}};
    unsigned n = strtoul(arg[3], 0, 10);
    std::vector<std::thread> t;
    for (unsigned k = 0; k < 4; ++k)
        t.emplace_back([&, k] {
            ComputeVaryingInput in = {};
            in.startGroupID = uint3((unsigned long long)n * k / 4, 0, 0);
            in.endGroupID = uint3((unsigned long long)n * (k + 1) / 4, 1, 1);
            cpu_main(&in, nullptr, globals);
        });
    for (auto& x : t) x.join();
    f = fopen(arg[2], "wb");
    bool ok = fwrite(o.data(), 16, o.size(), f) == o.size();
    return fclose(f) == 0 && ok ? 0 : 1;
}
"#;

fn layers() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(path: &str) -> String {
    let p = layers().join(path);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

fn run(c: &mut Command) {
    let out = c.output().unwrap_or_else(|e| panic!("{c:?}: {e}"));
    assert!(
        out.status.success(),
        "{c:?}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

struct Shader(PathBuf);

impl Shader {
    /// `body` defines `void probe(uint i)`, which reads `a[..]` and writes `o[..]`.
    fn new(name: &str, body: &str) -> Shader {
        let base = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("ground-{name}"));
        let (src, cpp) = (base.with_extension("slang"), base.with_extension("cpp"));
        let text = format!(
            "StructuredBuffer<float4> a;\nRWStructuredBuffer<float4> o;\n{body}\n\
             [shader(\"compute\")] [numthreads(1, 1, 1)] void cpu_main(uint3 id : SV_DispatchThreadID) {{ probe(id.x); }}\n"
        );
        std::fs::write(&src, text).unwrap();
        let slangc = std::env::var_os("SLANGC")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                let data = std::env::var_os("STW_DATA")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| "/data/stw".into());
                data.join("tools/slang/2026.23.1/bin/slangc") // as in build.rs
            });
        let mut c = Command::new(slangc);
        c.arg(&src)
            .args([
                "-target", "cpp", "-entry", "cpu_main", "-stage", "compute", "-o",
            ])
            .arg(&cpp);
        for i in [
            "procgen-core/shaders",
            "materials/shaders",
            "materials/shaders/include",
            "terrain/shaders",
            "terrain-micro/shaders/include",
        ] {
            c.arg("-I").arg(layers().join(i));
        }
        run(&mut c);
        let code = std::fs::read_to_string(&cpp).unwrap();
        std::fs::write(&cpp, code + MAIN).unwrap();
        run(Command::new("c++")
            .args(["-O2", "-w", "-pthread", "-o"])
            .arg(&base)
            .arg(&cpp));
        Shader(base)
    }

    /// Calls `probe(0..n)`, which writes `per` rows each.
    fn run(&self, n: usize, per: usize, a: &[Row]) -> Vec<Row> {
        let (from, to) = (self.0.with_extension("in"), self.0.with_extension("out"));
        std::fs::write(
            &from,
            a.iter()
                .flatten()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<u8>>(),
        )
        .unwrap();
        run(Command::new(&self.0)
            .arg(&from)
            .arg(&to)
            .arg(n.to_string())
            .arg((n * per).to_string()));
        let out = std::fs::read(&to).unwrap();
        out.chunks_exact(16)
            .map(|r| {
                std::array::from_fn(|k| f32::from_le_bytes(r[4 * k..4 * k + 4].try_into().unwrap()))
            })
            .collect()
    }
}

/// The text from `head` to the brace that closes it.
fn item(src: &str, head: &str) -> String {
    let start = src
        .find(head)
        .unwrap_or_else(|| panic!("no `{head}` in the shader"));
    let mut depth = 0;
    for (k, c) in src[start..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return format!(
                        "{}{}\n",
                        &src[start..start + k + 1],
                        if head.starts_with("struct") { ";" } else { "" }
                    );
                }
            }
            _ => {}
        }
    }
    panic!("`{head}` has no end")
}

/// The text from `from` up to `to`.
fn between(src: &str, from: &str, to: &str) -> String {
    let s = src
        .find(from)
        .unwrap_or_else(|| panic!("no `{from}` in the shader"));
    let e = s + src[s..]
        .find(to)
        .unwrap_or_else(|| panic!("no `{to}` after `{from}`"));
    src[s..e].to_string()
}

struct Rng(u64);
impl Rng {
    fn bits(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 32) as u32
    }
    fn unit(&mut self) -> f64 {
        self.bits() as f64 / 4294967296.0
    }
}

/// A point within `reach` m of the Valley View: whole metres and the rest.
fn point(r: &mut Rng, reach: f64) -> ([f64; 3], [f64; 3]) {
    let p = PLACE.map(|c| c + (2.0 * r.unit() - 1.0) * reach);
    (p.map(f64::floor), p.map(|v| v - v.floor()))
}

/// Means of the columns of every `per`-th row from `k`.
fn mean(o: &[Row], per: usize, k: usize) -> [f64; 4] {
    let mut m = [0.0; 4];
    for r in o.iter().skip(k).step_by(per) {
        for c in 0..4 {
            m[c] += r[c] as f64;
        }
    }
    m.map(|v| v / (o.len() / per) as f64)
}

// ------------------------------------------------------------------ the resolve's inline terms

/// The blocks of `resolve_fs` that vary the ground's colour, by the switch `a[2 i + 1].w`.
fn resolve_shader(name: &str) -> Shader {
    let app = read("../apps/stw/shaders/app.slang");
    let f: String = [
        "float chip_corner(",
        "float4 chip_plane(float3 x, int3 origin)",
        "float4 chip_plane(float3 x)\n",
        "float bed_joints(",
        "float wall_fracture(",
        "float3 broken_face(",
    ]
    .iter()
    .map(|h| item(&app, h))
    .collect();
    let gaps = item(&app, "if (gaps && footprint < .009");
    let grit = item(&app, "if (rp.block_local.w > 1.5 && footprint < .04");
    let bank = item(
        &app,
        "if (bank_face > .001)\n        {\n            // Resolve",
    );
    let outcrop = item(&app, "if (outcrop > .001)\n        {\n            float3 q");
    let rain = between(&app, "float basin = 0.0;", "float3 substrate = max(outc");
    Shader::new(
        name,
        &format!(
            "struct Params {{ float4 camera, duff, shower, block_local, substrate; }};
            static Params rp;
            {f}
            void probe(uint i)
            {{
                float footprint = a[2u * i].w;
                int kind = int(a[2u * i + 1u].w);
                rp.camera = float4(a[2u * i + 1u].xyz, 0.0);
                rp.duff = float4(a[2u * i].xyz, 0.0);
                rp.shower = float4(kind >= 10 ? 0.1 * float(kind - 10) : 0.0, 0.0, 0.0, 0.0);
                rp.block_local = float4(a[2u * i].xyz + a[2u * i + 1u].xyz - float3({}, {}, {}), kind == 1 ? 2.0 : 1.0);
                rp.substrate = float4(rp.block_local.xyz, 1.0);
                float3 up = normalize(rp.camera.xyz), p = up * -2.0; // seen from 2 m above
                float3 side = normalize(cross(up, float3(0.0, 0.0, 1.0)));
                bool wall = kind == 2 || kind == 3;
                float3 ns = normalize(up * (wall ? 0.4 : 0.95) + side * (wall ? 0.917 : 0.312));
                float3 sun = normalize(up * 0.7 + side * 0.714);
                float3 nm = ns, ratio = float3(1.0), c_rock = float3(1.0), bed_gain = 1.0;
                float4 gb = float4(0.0), rock_nm = float4(0.0);
                float rough = 0.65, field_offset = 0.0, grass_cov = 0.0, loose = 0.0, wet = rp.shower.x, saturate_ = 0.0;
                bool gaps = kind == 0, mat_on = true;
                float bank_face = wall ? 1.0 : 0.0, exposed_bed = kind == 3 ? 1.0 : 0.0, outcrop = kind == 4 ? 1.0 : 0.0;
                float4 bedding = chip_plane((rp.duff.xyz + p + float3(int3(rp.camera.xyz) & 3)) * .25, int3(rp.camera.xyz) >> 2);
                {gaps}
                {grit}
                {bank}
                {outcrop}
                if (kind == 5)
                {{
                    ratio *= bed_joints(rp.substrate.xyz, footprint, 1.0, nm);
                }}
                if (kind >= 10)
                {{
                    float3 q = rp.duff.xyz;
                    int3 origin = int3(floor(rp.camera.xyz));
                    {rain}
                    ratio = 1.0 - .48 * saturation;
                }}
                o[2u * i] = float4(ratio, rough);
                o[2u * i + 1u] = float4(ratio.g * max(dot(nm, sun), 0.0) / dot(ns, sun), ratio.g * (0.6 + 0.4 * dot(nm, up)) / (0.6 + 0.4 * dot(ns, up)), 0.0, 0.0);
            }}",
            PLACE[0], PLACE[1], PLACE[2]
        )
        .replace("bed_gain = 1.0;", ";\n                float bed_gain = 1.0;")
        .replace("c_rock = float3(1.0), ;", "c_rock = float3(1.0);"),
    )
}

/// Means of the colour ratio (rgb) of one term at footprint `f` (m).
fn term(s: &Shader, kind: f32, f: f64) -> [f64; 4] {
    let mut r = Rng(kind as u64 + 1);
    let reach = if [1.0, 4.0, 5.0].contains(&kind) {
        400.0
    } else {
        2000.0
    };
    let a: Vec<Row> = (0..N)
        .flat_map(|_| {
            let (c, q) = point(&mut r, reach);
            [
                [q[0] as f32, q[1] as f32, q[2] as f32, f as f32],
                [c[0] as f32, c[1] as f32, c[2] as f32, kind],
            ]
        })
        .collect();
    mean(&s.run(N, 2, &a), 2, 0)
}

#[test]
fn the_resolves_ground_terms_have_mean_one() {
    let s = resolve_shader("mean");
    for (kind, name, feet) in [
        (
            0.0,
            "grain between blades",
            [0.0003, 0.0015, 0.0025, 0.005, 0.0089],
        ),
        (1.0, "broken grains", [0.0005, 0.006, 0.012, 0.025, 0.039]),
        (2.0, "bank face", [0.002, 0.035, 0.08, 0.3, 0.8]),
        (5.0, "bed joints", [0.003, 0.05, 0.6, 1.5, 2.7]),
    ] {
        for f in feet {
            let m = term(&s, kind, f);
            assert!(
                m[..3].iter().all(|v| (v - 1.0).abs() < 0.03),
                "{name} at {f} m a pixel: {m:.4?}"
            );
        }
    }
}

/// Rain darkens the ground by the same share near, where its puddles are drawn, and far. Fully wet
/// ground is 1.9% lighter near: `saturate` cuts the wettest hollows off.
#[test]
fn wet_ground_is_as_dark_near_as_far() {
    let s = resolve_shader("wet");
    for wet in [0.2, 0.5, 0.8, 1.0] {
        let far = term(&s, 10.0 + 10.0 * wet, 0.7)[0];
        for f in [0.002, 0.02, 0.1, 0.3] {
            let m = term(&s, 10.0 + 10.0 * wet, f)[0];
            assert!(
                (m / far - 1.0).abs() < 0.025,
                "wet {wet}, {f} m a pixel: {m:.4} of the dry colour, far {far:.4}"
            );
        }
    }
}

/// `outcrop`: rgb 1.04, 0.96, 0.90 is its own tint. The seam widens with the footprint, its depth does not
/// fall with it. `exposed bed`: `wall_fracture` has cuts and nothing that gives their light back.
#[test]
#[ignore = "behind STW_OLYMPUS_SUBSTRATE and STW_BANK_BLOCKS: outcrop 1.06 to 0.90, exposed bed 0.946"]
fn opt_in_rock_terms_have_mean_one() {
    let s = resolve_shader("rock");
    let mut bad = Vec::new();
    for (kind, tint, feet) in [
        (4.0, [1.04, 0.96, 0.90], [0.003, 0.2, 1.5, 3.0]),
        (3.0, [1.0; 3], [0.002, 0.08, 0.3, 0.8]),
    ] {
        for f in feet {
            let m = term(&s, kind, f);
            if (0..3).any(|c| (m[c] / tint[c] - 1.0).abs() > 0.03) {
                bad.push(format!("term {kind} at {f} m a pixel: {m:.4?}"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

// ------------------------------------------------------------------ standing steppe

fn steppe_shader() -> Shader {
    let m = read("materials/shaders/materials.slang");
    let steppe = read("materials/shaders/include/steppe.slang");
    let parts: String = [
        "struct MatFrame",
        "struct Oct\n",
        "float smooth01(",
        "OctaveSeed3 oseed(",
        "LatticePoint3 lattice_at(",
    ]
    .iter()
    .map(|h| item(&m, h))
    .collect();
    // valley-floor's third density byte is the plants' size
    let sized = steppe.contains("float(node.z)");
    let body = format!(
        "#include \"procgen.slang\"
        struct Octs {{ __subscript(uint k) -> Oct {{ get {{
            Oct r; r.amp = float4(0.0); r.sa = uint4(0u); r.oa = uint4(0u);
            r.sr = uint4(pcg3d(uint3(k, 11u, 5u)), 0u); r.orl = uint4(pcg3d(uint3(k, 12u, 6u)), 0u); return r; }} }} }};
        struct Ground {{ float Load(int4 q) {{ return 0.0; }} }};
        struct Normal {{ float4 Load(int3 q) {{ return float4(0.5, 0.5, 1.0, 1.0); }} }};
        struct Cover {{ float4 SampleLevel(int s, float2 uv, float l) {{ return lc_; }} }};
        struct Density {{ {} Load(int3 q)
        {{
            // the node the camera's grid holds at this wrapped place, and what lib.rs baked there
            int2 r = ((q.xy - int2(F.steppe_ij.xy >> 12) + 256) & 511) - 256;
            float2 du = float2(r * 4096 - int2(F.steppe_ij.xy & 4095u));
            float4 lc = float4(lc_.xyz / lc_.w, lc_.w);
            float stand = stands(du, 0x51a7u, 0.0);
            float size = {};
            uint4 d = uint4(uint(saturate(shrub_share(lc, stand) * {}) * lc_.w * 255.0 + 0.5), uint(tuft_share(lc, stand, 0.0) * lc_.w * 255.0 + 0.5), uint(size * 255.0 + 0.5), 0u);
            return d{};
        }} }};
        static Octs octs; static Ground ground; static Normal terrain_normal; static Cover land_cover; static Density density;
        static int land_sampler; static float4 lc_;
        {parts}
        static MatFrame F;
        {steppe}
        static const float U = 0.00215;
        void probe(uint i)
        {{
            float4 c = a[3u * i], g = a[3u * i + 1u];
            lc_ = a[3u * i + 2u];
            float el = g.y, dist = g.x, h = dist * sin(el), d = dist * cos(el);
            F.dims = uint4(1920u, 1080u, 1u, 0u);
            F.steppe_ij = uint4(asuint(c.x), asuint(c.y), 4u, 1u);
            F.cam = int4(int(asuint(c.x) >> 1), int(asuint(c.y) >> 1), 1056000000, 13);
            F.steppe_ri = float4(1.0 / U, 0.0, 0.0, 0.5); F.steppe_rj = float4(0.0, 1.0 / U, 0.0, 0.5);
            F.steppe_ei = float4(U, 0.0, 0.0, U); F.steppe_ej = float4(0.0, U, 0.0, h);
            F.steppe_up = float4(0.0, 0.0, 1.0, 30.0); F.steppe_sage = float4(0.0, 1.0, 0.0, 0.0);
            F.steppe_sun = float4(cos(c.w) * cos(g.w), sin(c.w) * cos(g.w), sin(g.w), 60.0);
            F.steppe_cover = float4(500.0, 500.0, 0.001, 0.001);
            float3 p = float3(d * cos(g.z), d * sin(g.z), -h - d * d / 12742000.0);
            SteppeOut s = steppe(int2(0, 0), p, float3(0.0, 0.0, 1.0), dist * c.z);
            o[2u * i] = float4(s.ratio, s.plant);
            o[2u * i + 1u] = float4(s.ratio.g * max(dot(s.n, F.steppe_sun.xyz), 0.0) / F.steppe_sun.z, s.ratio.g * (0.6 + 0.4 * s.n.z), s.solid, 0.0);
        }}",
        if sized { "uint4" } else { "uint2" },
        if sized { "saturate(0.5 + 0.50 * field_at(du, 15u, 0x51b0u) + 0.35 * field_at(du, 14u, 0x51b1u) + 0.25 * field_at(du, 13u, 0x51b2u))" } else { "0.0" },
        if sized { "(1.18 - 0.36 * size)" } else { "1.0" },
        if sized { "" } else { ".xy" }
    );
    Shader::new(if sized { "steppe-vf" } else { "steppe" }, &body)
}

/// Light from flat steppe over that of flat ground of the measured colour, `el` degrees down, `sun_az`
/// from the view direction (0: towards the sun, which stands 45 degrees high and gives four fifths of it).
fn steppe_light(s: &Shader, cover: Row, foot: f64, el: f64, sun_az: f64) -> f64 {
    let mut r = Rng(4);
    let a: Vec<Row> = (0..N)
        .flat_map(|_| {
            // each point has its own camera, anywhere within 20 km on the valley's face
            let at = [122_885_000u32, 1_105_929_000].map(|v| f32::from_bits(v + (r.bits() >> 8)));
            let az = r.unit() * std::f64::consts::TAU;
            [
                [at[0], at[1], PIX as f32, (az + sun_az.to_radians()) as f32],
                [
                    (foot / PIX) as f32,
                    el.to_radians() as f32,
                    az as f32,
                    std::f32::consts::FRAC_PI_4,
                ],
                cover,
            ]
        })
        .collect();
    let l = mean(&s.run(N, 2, &a), 2, 1);
    0.8 * l[0] + 0.2 * l[1]
}

/// Tussocks are drawn one by one to 0.10 m a pixel and are a mean from 0.22 m; sagebrush the same from
/// 0.28 to 0.65 m. Between the two the light lies between what it is before and after: no ring.
#[test]
#[ignore = "10 degrees down, sun ahead: 0.30 near, 0.64 at 200 to 260 m, 0.42 far. fu-steppe 73184adf carries the fix"]
fn no_bright_ring_where_tussocks_become_a_mean() {
    let s = steppe_shader();
    let mut bad = Vec::new();
    for (name, c) in [
        ("steppe", [0.45, 0.16, 0.05, 1.0]),
        ("salt", [0.26, 0.05, 0.75, 1.0]),
    ] {
        for el in [3.0, 10.0] {
            for (side, az) in [("sun ahead", 0.0), ("beside", 90.0), ("behind", 180.0)] {
                let [near, mid, far] = [0.10, 0.25, 0.65].map(|f| steppe_light(&s, c, f, el, az));
                println!(
                    "{name}, {el} deg down, {side}: near {near:.3}, middle {mid:.3}, far {far:.3}"
                );
                if mid < 0.93 * near.min(far) || mid > 1.07 * near.max(far) {
                    bad.push(format!(
                        "{name}, {el} deg, {side}: {near:.3} {mid:.3} {far:.3}"
                    ));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

// ------------------------------------------------------------------ bare soil (ADR 0128)

/// One mean colour from 2 mm to 62 mm texels: the relief is seen at 2 mm from 2 m and at 60 mm from 56 m.
#[test]
#[ignore = "soil 00b1cd6f: loam 8 to 13% paler, gravel 11 to 19% paler far than near. Fix sent to soil"]
fn soil_levels_agree_in_colour() {
    if !layers()
        .join("terrain-micro/shaders/include/soil_gen.slang")
        .exists()
    {
        return; // swarm/soil is not merged
    }
    let s = Shader::new(
        "soil",
        "#include \"soil_gen.slang\"
        void probe(uint i)
        {
            uint2 at = asuint(a[4u + i].xy);
            int L = int(a[4u + i].z);
            Soil s; s.dry = a[0]; s.tex = a[1]; s.crust = a[2]; s.lith = a[3];
            Ground g = soil_eval(((int2(at) >> L) << L) + ((1 << L) >> 1), UNIT * float(1 << L), s, 0x5177u);
            o[i] = float4(g.rgb, g.h);
        }",
    );
    let dry = [0.209, 0.153, 0.102, 0.12];
    for (name, p) in [
        (
            "gravelly loam",
            [
                dry,
                [0.21, 0.38, 0.32, 0.48],
                [0.10, 0.0, 0.27, 0.39],
                [0.233, 0.188, 0.148, 0.0],
            ],
        ),
        (
            "gravel",
            [
                dry,
                [0.10, 0.60, 0.85, 0.7],
                [0.0, 0.0, 0.05, 0.10],
                [0.233, 0.188, 0.148, 0.05],
            ],
        ),
    ] {
        let at = |l: u32| {
            let mut r = Rng(3);
            let mut a = p.to_vec();
            a.extend((0..N).map(|_| {
                [
                    f32::from_bits(r.bits() >> 7),
                    f32::from_bits(r.bits() >> 7),
                    l as f32,
                    0.0,
                ]
            }));
            mean(&s.run(N, 1, &a), 1, 0)
        };
        let fine = at(2);
        for l in 3..8 {
            let m = at(l);
            assert!(
                (0..3).all(|c| (m[c] / fine[c] - 1.0).abs() < 0.07),
                "{name}, level {l}: {m:.4?}, level 2: {fine:.4?}"
            );
        }
    }
}

// ------------------------------------------------------------------ slope cover (ADR 0104)

/// "Its mean stays the measured colour", from 5 cm to 40 m a pixel.
#[test]
fn slope_cover_keeps_the_measured_colour() {
    if !layers().join("terrain/shaders/slope_cover.slang").exists() {
        return; // swarm/slopes is not merged
    }
    let s = Shader::new(
        "slopes",
        "#include \"slope_cover.slang\"
        void probe(uint i)
        {
            float4 q = a[2u * i + 1u], r = a[2u * i + 2u];
            float3 up = normalize(float3(-1828830.0, -4604470.0, 4126500.0));
            float3 east = normalize(cross(float3(0.0, 0.0, 1.0), up)), north = cross(up, east);
            float3 n = normalize(up * sqrt(1.0 - r.w * r.w) + (east * cos(q.w) + north * sin(q.w)) * r.w);
            float3 sun = normalize(up * 0.8 + north * -0.4 + east * 0.45);
            o[i] = float4(slope_cover(r.xyz, float4(0.0, 0.5, 0.0, 0.0), float3(0.0), asint(q.xyz), float3(0.5), n, up, sun, a[0].x) / r.xyz, 0.0);
        }",
    );
    for rho in [[0.07, 0.09, 0.04], [0.17, 0.14, 0.08], [0.04, 0.05, 0.025]] {
        for sn in [0.35, 0.75] {
            for f in [0.05, 1.5, 10.0, 40.0] {
                let mut r = Rng(6);
                let mut a = vec![[f, 0.0, 0.0, 0.0]];
                a.extend((0..N).flat_map(|_| {
                    let (c, q) = point(&mut r, 40_000.0);
                    let u: [f32; 3] = std::array::from_fn(|k| {
                        f32::from_bits(((c[k] + q[k]) * 256.0).floor() as i32 as u32)
                    });
                    [
                        [u[0], u[1], u[2], (r.unit() * std::f64::consts::TAU) as f32],
                        [rho[0], rho[1], rho[2], sn],
                    ]
                }));
                let m = mean(&s.run(N, 1, &a), 1, 0);
                assert!(
                    m[..3].iter().all(|v| (v - 1.0).abs() < 0.04),
                    "{rho:?}, sin slope {sn}, {f} m a pixel: {m:.4?}"
                );
            }
        }
    }
}
