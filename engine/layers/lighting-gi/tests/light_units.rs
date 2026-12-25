//! One light for every surface (docs/research/light-audit.md, section 2): the same flat, plain
//! diffuse surface must leave the resolve with the same radiance whichever layer drew it, and
//! must lose the same share of it under a cloud or behind a mountain.
//!
//! Nothing is ported. The test cuts the shading code out of the layers' shaders as it is written,
//! swaps textures for constants, and lets slangc build it for the CPU, the whole of `resolve_fs`
//! included. A function or line that is renamed or rewritten so that it cannot be cut out fails
//! here by name. What the harness decides itself is only each surface's inputs (`SURFACES`).
//!
//! `cargo test -p stw-lighting-gi --test light_units -- --nocapture table` prints the table.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

const SLANG_VERSION: &str = "2026.23.1";
const RHO: f32 = 0.2;

/// Name, irradiance of the sun across its beam and of the sky on level ground (W/m2, rgb), sun
/// elevation (deg), what the cloud and the terrain leave of the sun, share of the sky (cosine
/// weighted) the terrain leaves, mean sun cosine on the terrain that hides the rest.
/// Irradiances are round numbers near the engine's (it logged 142.8 and 28.2 green at 37 deg).
type State = (&'static str, [f32; 3], [f32; 3], f32, f32, f32, f32, f32);
const STATES: [State; 8] = [
    ("sun 60", [165., 158., 145.], [22., 30., 42.], 60., 1., 1., 1., 0.),
    ("sun 30", [145., 134., 115.], [18., 25., 35.], 30., 1., 1., 1., 0.),
    ("sun 5", [70., 45., 24.], [8., 10., 14.], 5., 1., 1., 1., 0.),
    ("sun 1", [24., 9., 2.5], [4., 5., 8.], 1., 1., 1., 1., 0.),
    ("cloud 30", [145., 134., 115.], [18., 25., 35.], 30., 0.1, 1., 1., 0.),
    ("mountain 30", [145., 134., 115.], [18., 25., 35.], 30., 1., 0., 0.6, 0.3),
    ("mountain 5", [70., 45., 24.], [8., 10., 14.], 5., 1., 0., 0.6, 0.3),
    ("moon 30", [3.4e-4, 2.9e-4, 2.3e-4], [4e-5, 5e-5, 7e-5], 30., 1., 1., 1., 0.),
];

fn read(path: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// From the line that starts with `head` to the closing brace in column 0.
fn block(path: &str, head: &str) -> String {
    let src = read(path);
    let at = src.find(&format!("\n{head}")).unwrap_or_else(|| panic!("{path}: no `{head}`; the harness must follow the change")) + 1;
    let end = at + src[at..].find("\n}").unwrap() + 2;
    let tail = if src[end..].starts_with(';') || head.starts_with("struct") { ";" } else { "" };
    format!("{}{tail}\n", &src[at..end])
}

/// The one line that holds `text`.
fn line(path: &str, text: &str) -> String {
    let src = read(path);
    let found: Vec<&str> = src.lines().filter(|l| l.contains(text)).collect();
    assert!(!found.is_empty(), "{path}: no line with `{text}`; the harness must follow the change");
    format!("{}\n", found[0])
}

/// The lines from the first with `from` to the next with `to`, both included.
fn lines(path: &str, from: &str, to: &str) -> String {
    let src = read(path);
    let at = src.find(from).unwrap_or_else(|| panic!("{path}: no `{from}`; the harness must follow the change"));
    let at = src[..at].rfind('\n').unwrap() + 1;
    let to_at = at + src[at..].find(to).unwrap_or_else(|| panic!("{path}: no `{to}` after `{from}`; the harness must follow the change"));
    let end = to_at + src[to_at..].find('\n').unwrap() + 1;
    src[at..end].to_string()
}

/// The shader with its includes in place, up to `stop`.
fn whole(path: &str, stop: &str) -> String {
    let mut out = String::new();
    for l in read(path).lines() {
        if l.starts_with(stop) {
            break;
        }
        match l.strip_prefix("#include \"") {
            Some(rest) => {
                let file = rest.split('"').next().unwrap();
                let shared = "../../../layers/";
                // the build's include path: the shader's own folder, then these
                let next = match file.strip_prefix(shared) {
                    Some(f) => format!("layers/{f}"),
                    None => [Path::new(path).parent().unwrap().to_str().unwrap(), "layers/geology/shaders", "layers/ecology/shaders", "layers/procgen-core/shaders", "layers/materials/shaders/include", "layers/water-lakes/shaders"]
                        .iter()
                        .map(|d| format!("{d}/{file}"))
                        .find(|f| Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(f).is_file())
                        .unwrap_or_else(|| panic!("{path}: include {file} not found")),
                };
                out += &whole(&next, "\u{0}");
            }
            None => {
                out += l;
                out.push('\n');
            }
        }
    }
    out
}

/// GPU declarations as plain globals. Pixels here have no neighbours, so derivatives are constants.
fn on_cpu(src: &str) -> String {
    let mut out = String::new();
    for l in src.lines() {
        let mut l = l.to_string();
        if l.starts_with("[shader(") || l.starts_with("[numthreads(") {
            continue;
        }
        if l.starts_with("[[vk::binding(") {
            l = format!("static {}", l.split_once("]] ").unwrap().1);
            for kind in ["ConstantBuffer<", "StructuredBuffer<"] {
                if let Some((_, r)) = l.split_once(kind) {
                    let (ty, name) = r.split_once("> ").unwrap();
                    let size = if kind.starts_with('S') { "[4]" } else { "" };
                    l = format!("static {ty} {}{size};", name.split(';').next().unwrap());
                }
            }
        }
        out += &l;
        out.push('\n');
    }
    for (a, b) in [
        ("Texture2DArray<", "Tex<"), ("Texture2D<", "Tex<"), ("SamplerState ", "int "), ("discard;", ";"),
        ("fwidth(", "d_w("), ("ddx(", "d_x("), ("ddy(", "d_y("), ("nointerpolation ", ""), ("[unroll]", ""), ("[loop]", ""), ("[ForceUnroll]", ""),
    ] {
        out = out.replace(a, b);
    }
    out
}

const PRELUDE: &str = r#"
struct Tex<T>
{
    T v;
    T Load(int3 p) { return v; }
    T SampleLevel(int s, float2 uv, float l) { return v; }
    T SampleLevel(int s, float3 uv, float l) { return v; }
    void GetDimensions(out uint w, out uint h) { w = 1000; h = 1000; }
    void GetDimensions(out float w, out float h) { w = 1000; h = 1000; }
};
float3 d_x(float3 v) { return float3(0.01, 0.0, 0.0); }
float3 d_y(float3 v) { return float3(0.0, 0.01, 0.0); }
float d_x(float v) { return 0.0; }
float d_y(float v) { return 0.0; }
float d_w(float v) { return 0.0; }
float2 d_w(float2 v) { return 0.0; }

static const float3 UP = float3(0.0, 0.0, 1.0);
static const float3 P = float3(0.0, -50.0, -30.0); // the pixel, camera-relative
static float3 L;           // to the sun
static float3 E_SUN, E_SKY; // W/m2, across the beam and on level ground
static float3 S, K, SCALE; // terrain's shade units (engine.rs Lighting::new) and back
static float VIS;          // light.sun_vis
static float4 SV;          // light.sky_vis
static float3 HIGH;        // sun at the pixel's height over the sun at the ground
static float3 N = float3(0.0, 0.0, 1.0); // a leaf's normal
static float DIM = 1.0;    // light the tree passes shade with, over the open light
static float3 DIM_SKY = 1.0;
"#;

/// Each surface: a function `float3 name(float rho)` in Slang, level and facing up, `rho` its
/// plain reflectance, no transmittance, nothing above it but the state's cloud and terrain.
fn program() -> String {
    let app = "apps/stw/shaders/app.slang";
    let mut s = String::from(PRELUDE);
    // the light the passes share, once lane one-light's file is there
    let shared = "layers/lighting-gi/shaders/one_light.slang";
    if Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(shared).is_file() {
        s += &whole(shared, "\u{0}");
    }
    let mut layer = |name: &str, body: String| s += &format!("\nnamespace {name}\n{{\n{}\n}}\n", on_cpu(&body));

    layer("resolve", whole(app, "// ---- app.present") + r#"
void reset(float rho)
{
    rp = (ResolveParams)0;
    rp.scale = float4(SCALE, 1.0);
    rp.inv_view_proj[0][3] = P.x;
    rp.inv_view_proj[1][3] = P.y;
    rp.inv_view_proj[2][3] = P.z;
    rp.inv_view_proj[3][3] = 1.0;
    rp.sun = float4(L, 0.0); // w 0: no gloss of stone and rock
    rp.sun_w = float4(S, 0.0);
    rp.sky_w = float4(K, 0.0);
    rp.camera = float4(0.0, 0.0, 6.371e6, 0.0);
    rp.micro = float4(0.0, 1.0, 1.0, 1.0);
    rp.sun_h_info = float4(400.0, 0.0, 1.0, 6.371e6);
    for (int i = 0; i < 16; i++) rp.sun_h[i] = float4(HIGH, 0.0);
    for (int k = 0; k < 9; k++) rp.rock_rgb[k] = float4(float3(rho), 1.0);
    vis_depth.v = 0.5;
    sun_vis.v = VIS;
    sky_vis.v = SV;
    terrain_normal.v = float4(0.5 + 0.5 * UP, 1.0);
    mat_normal.v = float4(UP, 1.0);
    mat_albedo.v = float4(1.0, 1.0, 1.0, 0.9);
    trees_surface.v = 0.0; grass_surface.v = 0.0; stone_material.v = 0.0; snow_surface.v = 0.0;
    stand_surface.v = 0.0; shrubs_surface.v = 0.0; geology_rock.v = 0.0;
    rock_albedo.v = 1.0;
    rock_normal.v = float4(UP, 1.0);
}
float3 pixel()
{
    VsOut i;
    i.pos = 0.5;
    return resolve_fs(i).rgb;
}
"#);

    layer("terrain", format!(r#"
struct Du {{ float4 sun; float4 sky; }};
static Du du;
float3 shade(float rho)
{{
    float3 albedo = rho, n = UP, up = UP, sun = L;
    du.sun = float4(L, S.r);
    du.sky = float4(K, 1.0);
{}{}    return lit;
}}
"#, line("layers/terrain/shaders/terrain.slang", "float ndl = max(dot(n, sun), 0.0);"), line("layers/terrain/shaders/terrain.slang", "float3 lit = albedo *")));

    // The resolve reads terrain's colour, terrain's material and rock from its own inputs.
    s += r#"
float3 terrain_bare(float rho) { resolve::reset(rho); resolve::rp.micro.y = 0.0; resolve::surface_ldr.v = float4(terrain::shade(rho), 1.0); return resolve::pixel(); }
float3 terrain_material(float rho) { resolve::reset(rho); resolve::surface_ldr.v = float4(terrain::shade(rho), 1.0); return resolve::pixel(); }
float3 rock(float rho)
{
    resolve::reset(rho);
    resolve::surface_ldr.v = float4(terrain::shade(rho), 1.0);
    resolve::rp.rock.x = 1.0;
    resolve::geology_rock.v = float4(1.0, 0.97, 2.0 / 255.0, 1.0);
    return resolve::pixel();
}
float3 stone(float rho)
{
    resolve::reset(rho);
    resolve::rp.block_sun[3][3] = 1.0; // stones on, their own shadow map empty
    resolve::stone_material.v = float4(float3(rho), 0.9);
    return resolve::pixel();
}
"#;
    let mut layer = |name: &str, body: String| s += &format!("\nnamespace {name}\n{{\n{}\n}}\n", on_cpu(&body));

    let f = "layers/grass/shaders/grass.slang";
    layer("grass", format!(r#"
struct Fr {{ float4 sun; float4 sun_w; float4 sky_w; float4 basis_u; }};
static Fr fr;
static const float PI = 3.14159265;
{}{}{}{}{}{}{}{}
void light() {{ tuft_near = 1.0; fr.sun = float4(L, 0.0); fr.sun_w = float4(S, 0.0); fr.sky_w = float4(K, 0.0); fr.basis_u = float4(UP, 0.0); }}
float4 blade(float rho)
{{
    light();
    float3 dp;
    float3 lit = leaf_shade2(UP, float3(0.0, 1.0, 0.0), -normalize(P), float3(rho), 0.0, tuft_vis_sun(1.0), tuft_vis_sky(1.0), false, dp);
{}    return float4(lit, share);
}}
float4 canopy(float rho)
{{
    light();
    float3 gcol = rho, gn = UP, up = UP, ground_sun, ground_lit;
    float3 foot_light = 1.0;
    struct {{ float open; }} fl0;
    fl0.open = 1.0;
{}    float3 c = ground_lit, direct = ground_sun;
    float opacity = 1.0, share;
{}    return float4(c, share);
}}
"#, whole("layers/lighting-gi/shaders/foliage_light.slang", "\u{0}"), line(f, "static float tuft_h ="), line(f, "static float tuft_near ="),
        block(f, "float2 cyl_lambert("), block(f, "float cuticle_spec("), block(f, "float3 leaf_shade2("),
        line(f, "float tuft_vis_sun("), line(f, "float tuft_vis_sky("),
        lines(f, "float ls = dot(lit,", "float share ="), line(f, "ground_sun = gcol") + &line(f, "ground_lit = ground_sun"), line(f, "share = saturate(dot(direct,")));

    let f = "layers/shrubs/shaders/near.slang";
    layer("shrub_near", format!(r#"
struct Frame {{ float4 sun; float4 sun_w; float4 sky_w; }};
static Frame F;
static const float TAU = 6.2831853;
float bark_noise(float2 q) {{ return 0.5; }}
{}{}{}
float4 shade(float rho)
{{
    F.sun = float4(L, 0.0); F.sun_w = float4(S * DIM, 0.0); F.sky_w = float4(K * DIM_SKY, 0.0);
    VOut i = (VOut)0;
    i.n = N; i.wp = P; i.uv = float2(0.5, 0.5); i.refl = rho;
    i.light = float4(1.0, 1.0, 0.0, 1.0);
    return near_fs(i).shade;
}}
"#, block(f, "struct VOut"), block(f, "struct FsOut"), block(f, "FsOut near_fs(")));

    // The far shrubs and the far stand find the ground's albedo and the light themselves.
    let far = r#"
struct Frame { float4 sun; float4 sun_w; float4 sky_w; };
static Frame F;
static Tex<float4> surface_ldr, sky_vis;
static Tex<float> sun_vis;
void light(float rho)
{
    F.sun = float4(L, 1.0); F.sun_w = float4(S, 0.0); F.sky_w = float4(K, 2.0);
    surface_ldr.v = float4(terrain::shade(rho), 1.0); sky_vis.v = SV; sun_vis.v = VIS;
}
"#;
    let ground = "    int2 px = 0;\n    float3 n = UP, up = UP, l = L;\n    float sky_n = 0.6 + 0.4 * dot(n, up);\n    float ndl = max(dot(n, l), 0.0);\n    float4 tn = float4(0.5 + 0.5 * UP, 1.0);\n    bool stored = true;\n";
    let f = "layers/shrubs/shaders/shrubs.slang";
    layer("shrub_far", format!(r#"{far}{}
float3 shade(float rho)
{{
    light(rho);
{ground}{}{}{}{}    float3 a_can = alb, can_dir = direct;
    float can_sky = 1.0;
{}    return L_can;
}}
"#, block(f, "float3 sky_factor("), lines(f, "float3 den = ", "float3 alb =").replace("up_flat", "(F.sun_w.rgb * max(dot(up, l), 0.0) + F.sky_w.rgb)"),
        line(f, "float3 sky_k ="), line(f, "float vis = "), line(f, "float3 direct = F.sun_w"), line(f, "float3 L_can =")));
    let f = "layers/trees-conifer/stand/shaders/stand.slang";
    layer("stand", format!(r#"{far}{}
float3 shade(float rho_)
{{
    light(rho_);
{ground}{}{}{}{}    float3 rho = rho_, tau = 0.0, nc = UP;
    float lit = 1.0, ndc = dot(nc, L), depth = 1.0, open = 1.0;
{}{}    return lc;
}}
"#, block(f, "float3 sky_factor("), lines(f, "float3 den = ", "float3 alb =").replace("up_flat", "(F.sun_w.rgb * max(dot(up, l), 0.0) + F.sky_w.rgb)"),
        line(f, "float3 sky_k ="), line(f, "float vis = "), line(f, "float3 fill = "), line(f, "float3 sun = 0.82"), lines(f, "float3 lc = sun * depth", ";")));

    let f = "layers/trees-broadleaf/shaders/leaves.slang";
    layer("leaf", format!(r#"
struct Frame {{ float4 sun; float4 sun_w; float4 sky_w; }};
static Frame fr;
{}static Spec specs[4];
{}{}{}{}
float4 shade(float rho)
{{
    fr.sun = float4(L, 0.0); fr.sun_w = float4(S * DIM, 0.0); fr.sky_w = float4(K * DIM_SKY, 0.0);
    specs[0] = (Spec)0;
    specs[0].refl = rho; specs[0].under = rho;
    VOut i = (VOut)0;
    i.n = N; i.wp = P; i.blade = float2(0.5, 0.5); i.tint = 1.0;
    i.light = float4(1.0, 1.0, 0.0, 1.0);
    return leaves_fs(i, true).shade;
}}
"#, block(f, "struct Spec"), block(f, "struct VOut"), block(f, "struct FsOut"), block(f, "float3 ground_bounce("), block(f, "FsOut leaves_fs(")));

    let f = "layers/trees-conifer/stand/shaders/shoots.slang";
    layer("needle", format!(r#"
struct Frame {{ float4 sun; float4 sun_w; float4 sky_w; float4 plant_snow; }};
static Frame fr;
{}{}static Spec specs[16];
{}{}{}{}{}
float4 shade(float rho)
{{
    fr = (Frame)0;
    fr.sun = float4(L, 0.0); fr.sun_w = float4(S * DIM, 0.0); fr.sky_w = float4(K * DIM_SKY, 0.0);
    specs[0] = (Spec)0;
    specs[0].refl = rho; specs[0].under = rho;
    VOut i = (VOut)0;
    i.n = N; i.side = float3(1.0, 0.0, 0.0); i.wp = P; i.uv = float2(0.5, 1.0); i.tint = 1.0;
    i.kind = NEEDLE;
    i.light = float4(1.0, 1.0, 0.0, 1.0);
    return shoots_fs(i).surface;
}}
"#, line(f, "static const uint WOOD"), block(f, "struct Spec"), block(f, "struct VOut"), block(f, "struct FsOut"), block(f, "float3 ground_bounce("), line(f, "float schlick("), block(f, "FsOut shoots_fs(")));

    let f = "layers/flowers/shaders/flowers.slang";
    layer("flower", format!(r#"
struct Frame {{ float4 basis_u; float4 sun; float4 sun_w; float4 sky_w; }};
static Frame F;
{}{}static Species species[1];
{}{}{}{}{}
float hashf(uint x) {{ return 0.5; }}
void pigment(Species S, uint form, uint slot, float2 uv, float r0, float hp, inout float3 R, inout float T, inout float bump) {{}}
{}
void light() {{ F.basis_u = float4(UP, 0.0); F.sun = float4(L, 0.0); F.sun_w = float4(::S, 0.0); F.sky_w = float4(::K, 0.0); }}
float4 petal(float rho)
{{
    light();
    species[0] = (Species)0;
    species[0].rgbt[1] = float4(float3(rho), 0.0);
    species[0].flower.w = 0.45;
    VOut i = (VOut)0;
    i.n = UP; i.rel = P; i.uva = float4(0.0, 0.5, 1.0, 0.45); i.id = uint3(0u, 1u, 0u);
    PlantTargets o = plant_fs(i);
    return float4(o.ldr.rgb, o.surf.g);
}}
float4 drift(float rho)
{{
    light();
    float3 cf = rho, cg = rho, up = UP, v = -normalize(P);
    float vf = 1.0, vg = 0.0, cover = 1.0;
{}    return float4(all, share);
}}
"#, line(f, "static const uint SLOTS"), block(f, "struct Species"), block(f, "struct VOut"), block(f, "struct PlantTargets"), block(f, "float sun_part("),
        line(f, "static const float GRASS_LAI"), line(f, "static const float GRASS_TOP"), block(f, "PlantTargets plant_fs("), lines(f, "float mu = max(dot(up,", "float share =")));

    let f = "layers/snow-ice/shaders/snow.slang";
    layer("snow", format!(r#"
struct Frame {{ float4 sun; float4 sun_w; float4 sky_w; }};
static Frame F;
float3 shade(float rho)
{{
    F.sun = float4(L, 0.0); F.sun_w = float4(S, 0.0); F.sky_w = float4(K, 0.0);
    float3 p = P, up = UP, n_snow = UP, alb = rho;
    float dist = length(p), sunAccess = 1.0, skyAccess = 1.0;
    float eventWet = 0.0, patch = 0.0, accumulation = 0.0, compression = 0.0, loose = 0.5, grain = 0.0;
{}    return lit;
}}
"#, lines(f, "float3 view = -p / max(dist", "float3 lit = alb * L;")));

    // Lit in W/m2 with the atmosphere's own functions, drawn after the resolve.
    let f = "layers/wetland/shaders/wetland.slang";
    layer("wetland", format!(r#"
struct Frame {{ float4 up; float4 axis; float4 sun; }};
static Frame wf;
{}{}bool field_at(float2 q, out Wet w) {{ w = (Wet)0; return true; }}
float stand_sun(float2 q, float z) {{ return 1.0; }}
float3 sun_radiance(float3 rel) {{ return E_SUN * HIGH; }}
float3 sky_irradiance(float3 n) {{ return E_SKY; }}
{}
float3 shade(float rho)
{{
    wf.up = float4(UP, 0.0); wf.axis = float4(UP, L.z); wf.sun = float4(L, 1.0);
    return shade_plant(P, 0.0, rho, UP, 0.8, VIS);
}}
"#, line(f, "static const float STAND_M"), block(f, "struct Wet\n"), block(f, "float3 shade_plant(")));

    s += r#"
float3 with_blade(float4 b, float rho)
{
    resolve::reset(rho);
    resolve::rp.trees.y = 1.0;
    resolve::surface_ldr.v = float4(b.rgb, 1.0);
    resolve::grass_surface.v = float4(1.0, b.a, 0.0, 1.0);
    return resolve::pixel();
}
float3 with_canopy(float4 c, float rho)
{
    resolve::reset(rho);
    resolve::rp.trees.y = 1.0;
    resolve::surface_ldr.v = float4(c.rgb, 1.0);
    resolve::grass_surface.v = float4(0.0, 0.0, c.a, 1.0);
    return resolve::pixel();
}
float3 with_tree(float4 t, float rho)
{
    resolve::reset(rho);
    resolve::rp.trees.x = 1.0;
    resolve::trees_surface.v = t;
    return resolve::pixel();
}
float3 grass_blade(float rho) { return with_blade(grass::blade(rho), rho); }
float3 grass_canopy(float rho) { return with_canopy(grass::canopy(rho), rho); }
float3 flower_near(float rho) { return with_blade(flower::petal(rho), rho); }
float3 flower_far(float rho) { return with_canopy(flower::drift(rho), rho); }
float3 shrub_leaf(float rho) { return with_tree(shrub_near::shade(rho), rho); }
float3 broadleaf(float rho) { return with_tree(leaf::shade(rho), rho); }
float3 conifer_near(float rho) { return with_tree(needle::shade(rho), rho); }
float3 shrub_far_(float rho)
{
    float3 c = shrub_far::shade(rho);
    resolve::reset(rho);
    resolve::rp.trees.w = 1.0;
    resolve::surface_ldr.v = float4(terrain::shade(rho), 1.0);
    resolve::shrubs_surface.v = float4(c, 1.0);
    return resolve::pixel();
}
float3 conifer_far(float rho)
{
    float3 c = stand::shade(rho);
    resolve::reset(rho);
    resolve::rp.trees.z = 1.0;
    resolve::surface_ldr.v = float4(terrain::shade(rho), 1.0);
    resolve::stand_surface.v = float4(c, -4.0);
    return resolve::pixel();
}
float3 snow_(float rho)
{
    resolve::reset(rho);
    resolve::rp.snow.x = 1.0;
    resolve::surface_ldr.v = float4(terrain::shade(rho), 1.0);
    resolve::snow_surface.v = float4(snow::shade(rho), 1.0);
    return resolve::pixel();
}
// Leaves facing the eye every way in the state's shade: `own` false as the resolve dims the open
// shade, true as the layer shades when its sun and sky are the dimmed ones (sky: what level
// terrain of this albedo gets there).
float3 leaves_in_shade(int kind, bool own, float rho)
{
    const float3 facing[5] = { UP, float3(1.0, 0.0, 0.0), float3(-1.0, 0.0, 0.0), float3(0.0, 1.0, 0.0), float3(0.0, 0.94, -0.34) };
    float vis = VIS;
    float4 sv = SV;
    if (own)
    {
        DIM = VIS;
        DIM_SKY = SV.z + (1.0 - SV.z) * 0.2 * (S * SV.w + 0.5 * K) / K;
        VIS = 1.0;
        SV = float4(1.0, 1.0, 1.0, 0.0);
    }
    float3 sum = 0.0;
    for (int i = 0; i < 5; i++)
    {
        N = facing[i];
        sum += kind == 0 ? shrub_leaf(rho) : kind == 1 ? broadleaf(rho) : conifer_near(rho);
    }
    N = UP;
    DIM = 1.0;
    DIM_SKY = 1.0;
    VIS = vis;
    SV = sv;
    return sum;
}
float3 wetland_plant(float rho) { return wetland::shade(rho); }
"#;

    // light.sky_vis as sun_vis.slang writes it: y is the light on the ground around the pixel.
    let y_has_terrain = !read("layers/lighting-gi/shaders/sun_vis.slang").contains("o.sky_vis.y = vcloud;");
    s += "export __extern_cpp int main()\n{\n";
    for (_, sun, sky, el, cloud, terrain, open, wall) in STATES {
        for high in [1.0f32, 1.3] {
            let tint = [1.0f32, 0.96, 0.90];
            let ratio: [f32; 3] = std::array::from_fn(|c| tint[c] * sky[c] / sun[c]);
            let a = 0.9 / (0.5 * (1.0 + ratio[0].max(ratio[1]).max(ratio[2])));
            let v3 = |f: &dyn Fn(usize) -> f32| format!("float3({:?}, {:?}, {:?})", f(0), f(1), f(2));
            let (sin, cos) = el.to_radians().sin_cos();
            s += &format!(
                "    L = float3({cos:?}, 0.0, {sin:?}); E_SUN = {}; E_SKY = {};\n    S = {}; K = {}; SCALE = {};\n    VIS = {:?}; SV = float4({open:?}, {:?}, {open:?}, {:?}); HIGH = {};\n",
                v3(&|c| sun[c]), v3(&|c| sky[c]), v3(&|c| a * tint[c]), v3(&|c| a * ratio[c]),
                v3(&|c| sun[c] / (std::f32::consts::PI * a * tint[c])),
                cloud * terrain, cloud * if y_has_terrain { terrain } else { 1.0 }, wall * cloud,
                v3(&|c| 1.0 + (high - 1.0) * [1.0, 1.5, 2.0][c]),
            );
            for (_, f) in SURFACES {
                // the answer to 0.2 more reflectance: gloss, which comes on top, drops out
                s += &format!("    {{ float3 r = {f}({RHO:?}) - {f}(0.0); printf(\"%g %g %g\\n\", r.x, r.y, r.z); }}\n");
            }
            for k in 0..2 * LEAVES.len() {
                let f = |rho: f32| format!("leaves_in_shade({}, {}, {rho:?})", k / 2, k % 2 == 1);
                s += &format!("    {{ float3 r = {} - {}; printf(\"%g %g %g\\n\", r.x, r.y, r.z); }}\n", f(RHO), f(0.0));
            }
        }
    }
    s += "    return 0;\n}\n";
    s
}

/// The surfaces that go through trees_broadleaf.surface, in the order of `leaves_in_shade`.
const LEAVES: [&str; 3] = ["shrub near", "broadleaf", "conifer near"];

/// Surface and its function in the program.
const SURFACES: [(&str, &str); 15] = [
    ("terrain", "terrain_bare"),
    ("terrain material", "terrain_material"),
    ("rock", "rock"),
    ("stone", "stone"),
    ("snow", "snow_"),
    ("grass canopy", "grass_canopy"),
    ("grass blade", "grass_blade"),
    ("flower near", "flower_near"),
    ("flower far", "flower_far"),
    ("shrub near", "shrub_leaf"),
    ("shrub far", "shrub_far_"),
    ("broadleaf", "broadleaf"),
    ("conifer near", "conifer_near"),
    ("conifer far", "conifer_far"),
    ("wetland plant", "wetland_plant"),
];

type Key = (usize, bool, &'static str); // state, sun-by-height on, surface

/// Radiance of each surface; `leaves`: the resolve's answer, then the layer's own in dimmed light.
#[derive(Default)]
struct Table {
    level: BTreeMap<Key, [f64; 3]>,
    leaves: BTreeMap<Key, [[f64; 3]; 2]>,
}

fn table() -> &'static Table {
    static T: OnceLock<Option<Table>> = OnceLock::new();
    let build = || {
        let out = slang(&program());
        let mut rows = out.lines().map(|l| {
            let v: Vec<f64> = l.split(' ').map(|x| x.parse().unwrap()).collect();
            [v[0], v[1], v[2]]
        });
        let mut t = Table::default();
        for state in 0..STATES.len() {
            for high in [false, true] {
                for (name, _) in SURFACES {
                    t.level.insert((state, high, name), rows.next().expect("a row per surface"));
                }
                for name in LEAVES {
                    t.leaves.insert((state, high, name), [rows.next().unwrap(), rows.next().unwrap()]);
                }
            }
        }
        t
    };
    // built once, also when it fails
    T.get_or_init(|| std::panic::catch_unwind(build).ok()).as_ref().expect("the shaders did not build; the first message says why")
}

fn slang(src: &str) -> String {
    let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
        let data = std::env::var_os("STW_DATA").map_or_else(|| PathBuf::from("/data/stw"), PathBuf::from);
        data.join("tools/slang").join(SLANG_VERSION).join("bin/slangc")
    });
    let base = option_env!("CARGO_TARGET_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from).join("light-units");
    let (file, exe) = (base.with_extension("slang"), base.with_extension("out"));
    std::fs::write(&file, src).unwrap();
    let built = Command::new(&slangc).arg(&file).args(["-O0", "-target", "exe", "-o"]).arg(&exe).output().unwrap();
    let log = String::from_utf8_lossy(&built.stderr);
    assert!(built.status.success() && exe.is_file(), "slangc on {}:\n{}", file.display(), log.lines().filter(|l| l.contains("error")).take(30).collect::<Vec<_>>().join("\n"));
    let out = Command::new(&exe).output().unwrap();
    String::from_utf8(out.stdout).unwrap()
}

/// Radiance over the terrain's in the same light, rgb.
fn ratio(state: usize, high: bool, name: &'static str) -> [f64; 3] {
    let (a, b) = (table().level[&(state, high, name)], table().level[&(state, high, "terrain")]);
    std::array::from_fn(|c| a[c] / b[c])
}

const SUN_30: usize = 1;
const SUN_5: usize = 2;
const CLOUD_30: usize = 4;
const MOUNTAIN_30: usize = 5;

/// `now` within `tolerance` of `before`, every channel.
fn same(name: &str, what: &str, now: [f64; 3], before: [f64; 3], tolerance: f64) {
    let k: [f64; 3] = std::array::from_fn(|c| now[c] / before[c]);
    assert!(k.iter().all(|k| (k - 1.0).abs() <= tolerance), "{name}, {what}: {k:.2?} times the terrain (rgb), allowed 1 +- {tolerance}");
}

/// A level diffuse surface in the open is as bright as terrain, sun or moon, high or low.
fn level(name: &'static str) {
    for s in [0, SUN_30, SUN_5, 3, 7] {
        same(name, STATES[s].0, ratio(s, false, name), [1.0; 3], 0.1);
    }
}

/// Under a cloud that leaves a tenth of the sun, a surface loses what terrain loses.
fn cloud(name: &'static str) {
    same(name, "cloud's shade", ratio(CLOUD_30, false, name), ratio(SUN_30, false, name), 0.15);
}

/// The same behind a mountain that hides the sun and 40% of the sky.
fn mountain(name: &'static str) {
    same(name, "mountain's shadow", ratio(MOUNTAIN_30, false, name), ratio(SUN_30, false, name), 0.15);
}

/// The same for leaves that face the eye every way (a level one alone misses the light off the
/// ground, which the resolve dims in every leaf as a mean), against their own pass in that light.
fn leaves(name: &'static str, state: usize) {
    let [resolve, own] = table().leaves[&(state, false, name)];
    same(name, STATES[state].0, resolve, own, 0.15);
}

/// Up in thinner air the sun (30, 45 and 60% stronger here) lights every surface.
fn height(name: &'static str) {
    same(name, "sun by height", ratio(SUN_30, true, name), ratio(SUN_30, false, name), 0.05);
}

/// Terrain itself against the answer on paper: rho / pi x irradiance, the hidden part of the sky
/// filled by terrain of the same rho under its own sun and half the sky.
#[test]
fn terrain_gives_what_it_gets() {
    for (i, (name, sun, sky, el, cloud, terrain, open, wall)) in STATES.into_iter().enumerate() {
        for c in 0..3 {
            let (sun, sky, rho) = (sun[c] as f64, sky[c] as f64, RHO as f64);
            let bounce = rho * (sun * (wall * cloud) as f64 + 0.5 * sky);
            let e = sun * (el as f64).to_radians().sin() * (cloud * terrain) as f64 + sky * open as f64 + (1.0 - open as f64) * bounce;
            let got = table().level[&(i, false, "terrain")][c];
            let want = rho / std::f64::consts::PI * e;
            assert!((got / want - 1.0).abs() < 0.01, "{name}, channel {c}: {got} W/m2/sr, on paper {want}");
        }
    }
}

macro_rules! contract {
    ($($test:ident: $check:ident($($arg:expr),*) $(= $bug:literal)?;)*) => {
        $(#[test] $(#[ignore = $bug])? fn $test() { $check($($arg),*) })*
    };
}

// A lane that fixes a row takes its `= "bug: ..."` away. Not every surface claims `level`: the
// far flowers and the far conifers are means over petals and boughs that face every way.
contract! {
    level_material: level("terrain material");
    level_rock: level("rock");
    level_stone: level("stone");
    level_snow: level("snow");
    level_grass_canopy: level("grass canopy");
    level_grass_blade: level("grass blade");
    level_flower_near: level("flower near");
    level_shrub_near: level("shrub near") = "bug: near.slang adds 5% of the sun whatever hides it and takes 0.75 of the sky (shrubs, foliage-light)";
    level_shrub_far: level("shrub far");
    level_broadleaf: level("broadleaf");
    level_conifer_near: level("conifer near");
    level_wetland: level("wetland plant");

    cloud_material: cloud("terrain material");
    cloud_rock: cloud("rock");
    cloud_stone: cloud("stone");
    cloud_snow: cloud("snow");
    cloud_grass_canopy: cloud("grass canopy");
    cloud_grass_blade: cloud("grass blade");
    cloud_flower_near: cloud("flower near");
    cloud_flower_far: cloud("flower far");
    cloud_shrub_near: leaves("shrub near", CLOUD_30) = "bug: the resolve splits a leaf's light by one luminance share, so its shade keeps the sun's warmth (night)";
    cloud_shrub_far: cloud("shrub far");
    cloud_broadleaf: leaves("broadleaf", CLOUD_30) = "bug: the resolve splits a leaf's light by one luminance share, so its shade keeps the sun's warmth (night)";
    cloud_conifer_near: leaves("conifer near", CLOUD_30) = "bug: the resolve splits a leaf's light by one luminance share, so its shade keeps the sun's warmth (night)";
    cloud_conifer_far: cloud("conifer far");
    cloud_wetland: cloud("wetland plant");

    mountain_material: mountain("terrain material");
    mountain_rock: mountain("rock");
    mountain_stone: mountain("stone");
    mountain_snow: mountain("snow") = "bug: the resolve takes the bounce's albedo from the ground after snow has hidden it, so it is black (one-light)";
    mountain_grass_canopy: mountain("grass canopy");
    mountain_grass_blade: mountain("grass blade") = "bug: the resolve gives blades the whole sky (one-light)";
    mountain_flower_near: mountain("flower near") = "bug: the resolve gives blades the whole sky (one-light)";
    mountain_flower_far: mountain("flower far");
    mountain_shrub_near: leaves("shrub near", MOUNTAIN_30) = "bug: the resolve gives leaves the whole sky and one share for three channels (one-light, night)";
    mountain_shrub_far: mountain("shrub far");
    mountain_broadleaf: leaves("broadleaf", MOUNTAIN_30) = "bug: the resolve gives leaves the whole sky and one share for three channels (one-light, night)";
    mountain_conifer_near: leaves("conifer near", MOUNTAIN_30) = "bug: the resolve gives leaves the whole sky and one share for three channels (one-light, night)";
    mountain_conifer_far: mountain("conifer far");
    mountain_wetland: mountain("wetland plant") = "bug: shade_plant never reads light.sky_vis (one-light, wetland)";

    height_material: height("terrain material");
    height_rock: height("rock");
    height_stone: height("stone");
    height_snow: height("snow");
    height_grass_canopy: height("grass canopy");
    height_grass_blade: height("grass blade") = "bug: the resolve leaves sun_height_k off (one-light)";
    height_flower_near: height("flower near") = "bug: the resolve leaves sun_height_k off (one-light)";
    height_shrub_near: height("shrub near") = "bug: the resolve leaves sun_height_k off (one-light)";
    height_shrub_far: height("shrub far") = "bug: the resolve leaves sun_height_k off (one-light)";
    height_broadleaf: height("broadleaf") = "bug: the resolve leaves sun_height_k off (one-light)";
    height_conifer_near: height("conifer near") = "bug: the resolve leaves sun_height_k off (one-light)";
    height_conifer_far: height("conifer far") = "bug: the resolve leaves sun_height_k off (one-light)";
    height_wetland: height("wetland plant");
}

/// Prints the whole table.
#[test]
fn table_of_ratios() {
    println!("| surface | {} | sun 30, high |", STATES.map(|s| s.0).join(" | "));
    println!("|{}", "---|".repeat(STATES.len() + 2));
    for (name, _) in SURFACES {
        let f = |r: [f64; 3]| format!("{:.2} {:.2} {:.2}", r[0], r[1], r[2]);
        let cells: Vec<String> = (0..STATES.len()).map(|s| f(ratio(s, false, name))).collect();
        println!("| {name} | {} | {} |", cells.join(" | "), f(ratio(SUN_30, true, name)));
    }
    println!("\n| leaves facing every way, over their own pass in that light | cloud 30 | mountain 30 |\n|---|---|---|");
    for name in LEAVES {
        let f = |s: usize| {
            let [a, b] = table().leaves[&(s, false, name)];
            format!("{:.2} {:.2} {:.2}", a[0] / b[0], a[1] / b[1], a[2] / b[2])
        };
        println!("| {name} | {} | {} |", f(CLOUD_30), f(MOUNTAIN_30));
    }
}
