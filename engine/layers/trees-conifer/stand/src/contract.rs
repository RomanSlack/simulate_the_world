//! The promises of ADR 0056, 0082, 0090, 0091 and 0106 that a CPU can check (README, "Contract
//! tests"). The spires' shader functions run here as they are written: their text is also C++.

use std::collections::BTreeMap;
use std::process::Command;
use std::sync::{Arc, LazyLock};

use glam::{DVec3, Vec3};
use stw_ecology::pages::PageSet;
use stw_planet_shape::ellipsoid::enu_basis;
use stw_planet_shape::{ecef_to_geodetic, geodetic_to_ecef, normal_from_geodetic, normal_to_key};
use stw_procgen_core::noise::pcg3d;

use crate::keeper::{MAP_AFTER_FRAMES, MAP_SHIFT_M, MAP_UPLOAD_FRAMES, MapKeeper, MapSource};
use crate::map::{BLOCK, GpuMap, MAP_N, RockAt, TREE_LEVEL, pack};
use crate::near::{CONIFERS, NearPlacement, PLACE_RADIUS_M, crown_dims};
use crate::pass::HANDOVER_M;

/// Mount Olympus, Wasatch (degrees).
const HOME: [f64; 2] = [40.656, -111.771];

/// Rolling mountain ground of 30 to 40 degree slopes with draws, in planet-fixed cells.
fn ground(i: u64, j: u64) -> f64 {
    let (x, y) = ((i & 0x7ff_ffff) as f64 / 2048.0, (j & 0x7ff_ffff) as f64 / 2048.0);
    2_300.0 + 160.0 * (x / 95.0).sin() + 140.0 * (y / 80.0 + 0.4 * (x / 60.0).sin()).sin() + 5.0 * (x / 6.0 + y / 9.0).sin()
}

/// Rock with a tree cover everywhere, no data but the arguments.
fn world(cover: f32, height: fn(u64, u64) -> f64) -> NearPlacement {
    let (k, _) = normal_to_key(normal_from_geodetic(HOME[0].to_radians(), HOME[1].to_radians()), 14);
    let keys: Vec<_> = (k.i - 14..k.i + 14).flat_map(|i| (k.j - 14..k.j + 14).map(move |j| (k.face as u32, i, j))).collect();
    let state = PageSet { level: 20, words: 1, data: vec![0; keys.len() * 64 * 64], keys };
    let (octaves, crown_seed) = crate::pass::seeds();
    NearPlacement {
        field: Arc::new(stw_ecology::CommunityField { state: [(20, state)].into(), cover: Default::default(), cover_table: Vec::new() }),
        forms: Vec::new(),
        octaves,
        crown_seed,
        height_key: Arc::new(move |_, i, j| height(i, j)),
        albedo: Arc::new(|_| None),
        rock: Some(Arc::new(move |_, _, _| Some(RockAt { f: 0.5, on_rock: true, cover: Some(cover), margin: Some(-2.0) }))),
        taken: None,
    }
}

static WORLD: LazyLock<Arc<NearPlacement>> = LazyLock::new(|| Arc::new(world(0.3, ground)));

/// `east`, `north` metres from home at the ground.
fn at(east: f64, north: f64) -> DVec3 {
    let (la, lo) = (HOME[0].to_radians(), HOME[1].to_radians());
    let e = enu_basis(normal_from_geodetic(la, lo));
    let (la, lo, _) = ecef_to_geodetic(geodetic_to_ecef(la, lo, 0.0) + e.x_axis * east + e.y_axis * north);
    let (k, _) = normal_to_key(normal_from_geodetic(la, lo), 32);
    geodetic_to_ecef(la, lo, ground(k.i as u64, k.j as u64))
}

fn map_at(east: f64, north: f64) -> GpuMap {
    let (la, lo, _) = ecef_to_geodetic(at(east, north));
    WORLD.gpu_map(la, lo)
}

/// Home's map and one built after a walk of 910 m: the camera is 700 m away when a rebuild starts.
static MAPS: LazyLock<[GpuMap; 2]> = LazyLock::new(|| [map_at(0.0, 0.0), map_at(700.0, -580.0)]);

fn unit(k: u32, salt: u32) -> [f64; 3] {
    pcg3d([k, salt, 0x51ed]).map(|v| v as f64 / 4_294_967_296.0)
}

/// The words of `spires.slang` around a map, run on the CPU.
struct Spires<'a> {
    map: &'a GpuMap,
    camera: DVec3,
}

const SHIM: &str = r#"
#include <cmath>
#include <cstdio>
#include <cstdint>
#include <cstring>
#include <vector>
typedef uint32_t uint;
struct bool2 { bool x, y; };
struct int2; struct uint2;
struct float2 { float x, y; float2() : x(0), y(0) {} float2(float a, float b) : x(a), y(b) {} explicit float2(int2 v); float2 yx() const { return float2(y, x); } float2& xy() { return *this; } };
struct int2 { int x, y; int2(int a, int b) : x(a), y(b) {} explicit int2(float2 v) : x((int)v.x), y((int)v.y) {} };
struct uint2 { uint x, y; uint2() : x(0), y(0) {} uint2(uint a, uint b) : x(a), y(b) {} };
inline float2::float2(int2 v) : x((float)v.x), y((float)v.y) {}
struct uint3 { uint x, y, z; uint3(uint a, uint b, uint c) : x(a), y(b), z(c) {} };
struct float3 { float x, y, z; float3() : x(0), y(0), z(0) {} float3(float a, float b, float c) : x(a), y(b), z(c) {} float3(float2 a, float c) : x(a.x), y(a.y), z(c) {}
    float2& xy() { return *(float2*)this; } };
struct float4 { float x, y, z, w; float4() : x(0), y(0), z(0), w(0) {} float4(float a, float b, float c, float d) : x(a), y(b), z(c), w(d) {} float operator[](uint k) const { return (&x)[k]; } float3 xyz() const { return float3(x, y, z); } };
#define OP(o) static float2 operator o(float2 a, float2 b) { return float2(a.x o b.x, a.y o b.y); } static float2 operator o(float2 a, float b) { return float2(a.x o b, a.y o b); } \
    static float2 operator o(float a, float2 b) { return float2(a o b.x, a o b.y); } static float3 operator o(float3 a, float3 b) { return float3(a.x o b.x, a.y o b.y, a.z o b.z); }
OP(+) OP(-) OP(*) OP(/)
static float2& operator+=(float2& a, float2 b) { a = a + b; return a; }
static int2 operator+(int2 a, int2 b) { return int2(a.x + b.x, a.y + b.y); }
static bool2 operator<(int2 a, int2 b) { return { a.x < b.x, a.y < b.y }; }
static bool2 operator>=(int2 a, int2 b) { return { a.x >= b.x, a.y >= b.y }; }
static uint3 operator*(uint3 v, uint k) { return uint3(v.x * k, v.y * k, v.z * k); }
static uint3 operator+(uint3 v, uint k) { return uint3(v.x + k, v.y + k, v.z + k); }
static uint3 operator>>(uint3 v, uint k) { return uint3(v.x >> k, v.y >> k, v.z >> k); }
static uint3 operator^(uint3 a, uint3 b) { return uint3(a.x ^ b.x, a.y ^ b.y, a.z ^ b.z); }
static bool any(bool2 b) { return b.x || b.y; }
static float min(float a, float b) { return a < b ? a : b; }
static float max(float a, float b) { return a > b ? a : b; }
static int min(int a, int b) { return a < b ? a : b; }
static int max(int a, int b) { return a > b ? a : b; }
static uint min(uint a, uint b) { return a < b ? a : b; }
static float saturate(float x) { return min(max(x, 0.0f), 1.0f); }
static float clamp(float x, float a, float b) { return min(max(x, a), b); }
static float lerp(float a, float b, float t) { return a + (b - a) * t; }
static float smoothstep(float a, float b, float x) { float t = saturate((x - a) / (b - a)); return t * t * (3.0f - 2.0f * t); }
static float frac(float x) { return x - std::floor(x); }
static float sign(float x) { return x > 0 ? 1.0f : x < 0 ? -1.0f : 0.0f; }
static float dot(float2 a, float2 b) { return a.x * b.x + a.y * b.y; }
static float dot(float3 a, float3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
static float length(float2 a) { return std::sqrt(dot(a, a)); }
static float length(float3 a) { return std::sqrt(dot(a, a)); }
static float2 floor(float2 a) { return float2(std::floor(a.x), std::floor(a.y)); }
static int2 int2_of(float2 a) { return int2(a); }
static float asfloat(uint v) { float f; std::memcpy(&f, &v, 4); return f; }
using std::floor; using std::abs; using std::sqrt; using std::pow; using std::atan2;
static const float PI = 3.14159265f;
static struct { float4 map_o, map_e, map_n, map_u, map_i0, map_i1, map_j0, map_j1, hand; } F;
static std::vector<uint2> tree_map;
"#;

const MAIN: &str = r#"
template <class T> static std::vector<T> load(const char* p) {
    std::FILE* f = std::fopen(p, "rb"); std::fseek(f, 0, SEEK_END); std::vector<T> v(std::ftell(f) / sizeof(T)); std::rewind(f);
    if (std::fread((void*)v.data(), sizeof(T), v.size(), f) != v.size()) return {}; std::fclose(f); return v;
}
int main(int, char** a) {
    std::vector<float> u = load<float>(a[1]), q = load<float>(a[3]);
    std::memcpy((void*)&F, u.data(), sizeof(F));
    tree_map = load<uint2>(a[2]);
    for (size_t k = 0; k < q.size(); k += 6) {
        MapPoint m = map_point(float3(q[k], q[k + 1], q[k + 2]));
        std::printf("%.5f %.5f %.4f %.4f %.4f %.4f %.4f", m.cell.x, m.cell.y, m.h, m.je.x, m.je.y, m.jn.x, m.jn.y);
        float3 d(q[k + 3], q[k + 4], q[k + 5]);
        if (length(d) > 0.5f)
            for (int view = 1; view >= 0; view--) {
                SpireHit s = spire_trace(m, 0.0f, d, view == 1, 0.05f, uint2(0u, 0u)), w = wide::spire_trace(m, 0.0f, d, view == 1, 0.05f, uint2(0u, 0u));
                std::printf(" %d %u %u %.3f %d %u %u %.3f", s.hit > 0.5f, s.w.x, s.w.y, s.s, w.hit > 0.5f, w.w.x, w.w.y, w.s);
            }
        std::printf("\n");
    }
}
"#;

impl Spires<'_> {
    /// Camera-relative points (ECEF) and directions (east, north, up; 0: the point alone) to the
    /// shader's numbers, a row each: cell x, y, height, the four cell rates, then for the view and
    /// the sun ray hit, tree and distance as the shader finds them and as an exhaustive walk does.
    /// None without a C++ compiler.
    fn run(&self, name: &str, rays: &[(DVec3, Vec3)]) -> Option<Vec<Vec<f64>>> {
        if Command::new("c++").arg("--version").output().is_err() {
            eprintln!("skipped: no c++ compiler");
            return None;
        }
        let proc = include_str!("../../../procgen-core/shaders/procgen.slang");
        let pcg = &proc[proc.find("uint3 pcg3d(uint3 v)").unwrap()..];
        let pcg = &pcg[..pcg.find("\n}\n").unwrap() + 3];
        let src = include_str!("../shaders/spires.slang");
        let swizzle = |s: &str| s.replace(".xyz", ".xyz()").replace(".xy", ".xy()").replace(".xy()z()", ".xyz()").replace(".yx", ".yx()");
        // The same text without the skip level and over seven rows of cells instead of its own few.
        let trace = &src[src.find("SpireHit spire_trace(").unwrap()..];
        let trace = &trace[..trace.find("\n}\n").unwrap() + 3];
        let mut wide = trace.replace("skip = top < low;", "skip = false;");
        assert_ne!(wide, trace, "the skip level's test moved: adapt this test");
        let (a, b) = (wide.find("int c0 = int(floor(").expect("row walk"), wide.find("int2 c = swap").expect("row walk"));
        wide.replace_range(a..b, "int c0 = int(floor(L.y + D.y * sm)) - 3; for (int q = 0; q < 7; q++) { ");
        let code = format!("{SHIM}\n{pcg}\n{}\nnamespace wide {{\n{}\n}}\n{MAIN}", swizzle(src), swizzle(&wide));
        let base = std::path::Path::new(env!("OUT_DIR")).join(format!("spires-{name}")); // written over by the next run
        let file = |e: &str| base.with_extension(e);
        std::fs::write(file("cpp"), code).unwrap();
        let built = Command::new("c++").args(["-O2", "-w", "-fsingle-precision-constant"]).arg(file("cpp")).arg("-o").arg(&base).output().unwrap();
        assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
        let m = self.map;
        let o = (m.enu.transpose() * (self.camera - m.anchor)).as_vec3();
        let axis = |a: DVec3, w: f32| { let a = a.as_vec3(); [a.x, a.y, a.z, w] };
        let [i, j] = [m.cell_i, m.cell_j];
        let uniforms = [
            [o.x, o.y, o.z, 1.0], axis(m.enu.x_axis, m.h0 as f32), axis(m.enu.y_axis, 0.0), axis(m.enu.z_axis, 0.0),
            [i[0], i[1], i[2], i[3]], [i[4], i[5], 0.0, 0.0], [j[0], j[1], j[2], j[3]], [j[4], j[5], 0.0, 0.0],
            [HANDOVER_M[0] as f32, HANDOVER_M[1] as f32, 0.0, 0.0],
        ];
        let q: Vec<[f32; 6]> = rays.iter().map(|(p, d)| [p.x as f32, p.y as f32, p.z as f32, d.x, d.y, d.z]).collect();
        std::fs::write(file("u"), bytemuck::cast_slice::<_, u8>(&uniforms)).unwrap();
        std::fs::write(file("map"), bytemuck::cast_slice::<_, u8>(&m.words)).unwrap();
        std::fs::write(file("q"), bytemuck::cast_slice::<_, u8>(&q)).unwrap();
        let out = Command::new(&base).args([file("u"), file("map"), file("q")]).output().unwrap();
        assert!(out.status.success(), "{:?}", out.status);
        let rows: Vec<Vec<f64>> = String::from_utf8(out.stdout).unwrap().lines().map(|l| l.split(' ').map(|v| v.parse().unwrap()).collect()).collect();
        assert_eq!(rows.len(), rays.len());
        Some(rows)
    }
}

/// Trees of a map by planet-fixed cell.
fn cells(m: &GpuMap) -> BTreeMap<(u32, u32), [u32; 2]> {
    (0..MAP_N * MAP_N).filter(|&k| m.words[k][0] != 0).map(|k| ((m.origin[0] + (k % MAP_N) as u32, m.origin[1] + (k / MAP_N) as u32), m.words[k])).collect()
}

/// ADR 0090, 1 and 6: a rebuilt map holds the same trees, and the same skip level, wherever it
/// overlaps the old one.
#[test]
fn rebuilding_the_map_changes_nothing() {
    let [a, b] = &*MAPS;
    assert_ne!(a.origin, b.origin);
    let [ca, cb] = [a, b].map(cells);
    let inside = |m: &GpuMap, c: (u32, u32)| (m.origin[0]..m.origin[0] + MAP_N as u32).contains(&c.0) && (m.origin[1]..m.origin[1] + MAP_N as u32).contains(&c.1);
    let shared = |x: &BTreeMap<(u32, u32), [u32; 2]>, other: &GpuMap| x.iter().map(|(c, w)| (*c, *w)).filter(|(c, _)| inside(other, *c)).collect::<BTreeMap<_, _>>();
    let (sa, sb) = (shared(&ca, b), shared(&cb, a));
    assert!(sa.len() > 300_000, "{} trees shared", sa.len());
    assert!(sa == sb, "{} and {} trees, {} differ", sa.len(), sb.len(), sa.iter().filter(|(c, w)| sb.get(c) != Some(w)).count());
    // Skip blocks lie on planet-fixed blocks, so a ray meets the same tops.
    let nb = MAP_N / BLOCK;
    let top = |m: &GpuMap, i: u32, j: u32| m.words[MAP_N * MAP_N + (j - m.origin[1]) as usize / BLOCK * nb + (i - m.origin[0]) as usize / BLOCK][0];
    for m in [a, b] {
        assert_eq!([m.origin[0] % BLOCK as u32, m.origin[1] % BLOCK as u32], [0, 0]);
    }
    for (i, j) in ca.keys().filter(|c| inside(b, **c)) {
        assert_eq!(top(a, *i, *j), top(b, *i, *j));
    }
}

/// ADR 0090, 3: near instances and the map hold the same trees: cell, place, height, species,
/// variant and handover hash. ADR 0106, 1 and 2: their archetype has that species and form.
#[test]
fn near_trees_are_the_maps_trees() {
    let m = &MAPS[0];
    let map = cells(m);
    let near = WORLD.trees_around(HOME[0], HOME[1], PLACE_RADIUS_M);
    let extra = WORLD.clone().extra_trees(PLACE_RADIUS_M, HANDOVER_M);
    let drawn = (extra.place)(HOME[0], HOME[1], PLACE_RADIUS_M);
    assert!(near.len() > 30_000 && drawn.len() == near.len(), "{} and {}", near.len(), drawn.len());
    for ((base, t), x) in near.iter().zip(&drawn) {
        let (la, lo, h) = ecef_to_geodetic(*base);
        let (k, sub) = normal_to_key(normal_from_geodetic(la, lo), TREE_LEVEL as u8);
        let w = map.get(&(k.i, k.j)).unwrap_or_else(|| panic!("near tree {t:?} is not in the map"));
        assert_eq!(*w, pack(t));
        let jit = [w[1] & 255, w[1] >> 8 & 255].map(|v| (v as f64 + 0.5) / 256.0);
        assert!((sub.x - jit[0]).abs() < 1e-3 && (sub.y - jit[1]).abs() < 1e-3, "{sub} against {jit:?}");
        assert!(((w[0] & 65_535) as f64 * 0.1 - 500.0 - h).abs() < 0.06 && ((w[0] >> 16 & 255) as f32 * 0.125 - x.height_m).abs() < 0.07);
        assert_eq!((x.base, x.archetype / crate::shoots::PER_SPECIES, ((x.fade_u * 256.0 - 0.5) as u32)), (*base, w[1] >> 29, w[1] >> 16 & 255));
        let a = &extra.archetypes[x.archetype as usize];
        assert_eq!((a.species as u32, a.variant), (w[1] >> 29, w[1] >> 24 & 3));
    }
    // None of the map's trees near home is missing.
    let here: std::collections::BTreeSet<_> = near.iter().map(|(p, _)| { let (la, lo, _) = ecef_to_geodetic(*p); let (k, _) = normal_to_key(normal_from_geodetic(la, lo), TREE_LEVEL as u8); (k.i, k.j) }).collect();
    let (k, _) = normal_to_key(normal_from_geodetic(HOME[0].to_radians(), HOME[1].to_radians()), TREE_LEVEL as u8);
    for c in map.keys().filter(|c| c.0.abs_diff(k.i) < 90 && c.1.abs_diff(k.j) < 90) {
        assert!(here.contains(c), "map tree {c:?} has no near instance");
    }
}

/// ADR 0090, consequences: "a tree has one position". The shader finds the cell of a point by a
/// quadratic around the map's middle, so a tree stands where that puts its cell, and it must stand
/// there after a rebuild too.
#[test]
fn trees_stay_in_place_when_the_map_is_rebuilt() {
    for (far, limit) in [(420.0, 0.05), (1_500.0, 0.05), (4_000.0, 0.25)] {
        // Camera where a rebuild finds it; both maps cover the ground around it.
        let camera = at(500.0, -400.0) + at(0.0, 0.0).normalize() * 2.0;
        let points: Vec<DVec3> = (0..400).map(|k| { let u = unit(k, 1); let (s, c) = (u[0] * std::f64::consts::TAU).sin_cos(); at(500.0 + far * u[1].sqrt() * c, -400.0 + far * u[1].sqrt() * s) }).collect();
        let rays: Vec<_> = points.iter().map(|p| (*p - camera, Vec3::ZERO)).collect();
        let mut worst = 0.0f64;
        let mut high = 0.0f64;
        for m in MAPS.iter() {
            let Some(rows) = (Spires { map: m, camera }).run(&format!("place{far:.0}-{}", m.origin[0]), &rays) else { return };
            for (p, r) in points.iter().zip(&rows) {
                let (la, lo, h) = ecef_to_geodetic(*p);
                let (k, sub) = normal_to_key(normal_from_geodetic(la, lo), TREE_LEVEL as u8);
                let d = [(k.i - m.origin[0]) as f64 + sub.x - r[0], (k.j - m.origin[1]) as f64 + sub.y - r[1]];
                worst = worst.max(d[0].hypot(d[1]) * 4.6);
                high = high.max((h - r[2]).abs());
            }
        }
        eprintln!("within {far} m: a point's cell is off by {worst:.3} m at most, its height by {high:.3} m");
        assert!(worst < limit && high < limit.max(0.3), "within {far} m: {worst} m, height {high} m");
    }
}

/// ADR 0090, 4: a tree is one object for every pixel that sees it. The walk over the cells must
/// find what an exhaustive one finds: no crown is cut by the row it stands in or by the skip level.
#[test]
fn rays_miss_no_tree() {
    let m = &MAPS[0];
    let camera = at(0.0, 0.0);
    let rays: Vec<_> = (0..20_000)
        .map(|k| {
            let (u, v) = (unit(k, 2), unit(k, 3));
            let g = 0.03 + 1.2 * v[1] * v[1];
            let (s, c) = (v[0] * std::f64::consts::TAU).sin_cos();
            (at(3_000.0 * (u[0] - 0.5), 3_000.0 * (u[1] - 0.5)) - camera, DVec3::new(c, s, g).normalize().as_vec3())
        })
        .collect();
    let Some(rows) = (Spires { map: m, camera }).run("rays", &rays) else { return };
    for (name, o) in [("view", 7), ("sun", 15)] {
        let hits = rows.iter().filter(|r| r[o + 4] == 1.0).count();
        let missed = rows.iter().filter(|r| r[o + 4] == 1.0 && r[o] == 0.0).count();
        let other = rows.iter().filter(|r| r[o + 4] == 1.0 && r[o] == 1.0 && r[o + 1..o + 3] != r[o + 5..o + 7]).count();
        let extra = rows.iter().filter(|r| r[o + 4] == 0.0 && r[o] == 1.0).count();
        eprintln!("{name} rays: {hits} of {} meet a tree, {missed} missed, {other} met another tree, {extra} met one that is not there", rows.len());
        assert!(hits > 3_000 && extra == 0);
        assert!(missed + other <= hits / 1_000, "{name} rays: {missed} of {hits} trees missed, {other} taken for another");
    }
}

/// ADR 0026 decision 3 with ADR 0090, 5: between 420 and 300 m a tree is drawn by the instances
/// or by the stand, never by both or by neither.
#[test]
fn each_tree_is_drawn_once_across_the_handover() {
    let share = |d: f64| { let t = ((d - HANDOVER_M[0]) / (HANDOVER_M[1] - HANDOVER_M[0])).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
    let camera = at(0.0, 0.0) + at(0.0, 0.0).normalize() * 1.7;
    let enu = MAPS[0].enu.transpose();
    let near = WORLD.trees_around(HOME[0], HOME[1], 600.0);
    let rays: Vec<_> = near.iter().map(|(b, _)| (*b - camera, Vec3::ZERO)).collect();
    let Some(rows) = (Spires { map: &MAPS[0], camera }).run("once", &rays) else { return };
    let (mut twice, mut never, mut band) = (0, 0, 0);
    for ((base, t), r) in near.iter().zip(&rows) {
        // trees-broadleaf set_frame; spires.slang `drawn`, seen from the pixel at the tree's foot
        let exact = (*base - camera).length();
        let instance = (((t.fade as f32 + 0.5) / 256.0) as f64) < share(exact);
        let w = pack(t);
        let stand = (enu * (*base - camera) + DVec3::Z * ((w[0] & 65_535) as f64 * 0.1 - 500.0 - r[2])).length();
        let spire = ((w[1] >> 16 & 255) as f64 + 0.5) / 256.0 >= share(stand);
        band += (HANDOVER_M[1]..HANDOVER_M[0]).contains(&exact) as u32;
        twice += (instance && spire) as u32;
        never += (!instance && !spire) as u32;
    }
    eprintln!("{band} trees in the handover: {twice} drawn twice, {never} by neither");
    assert!(band > 1_000 && twice + never <= band / 500);
}

/// ADR 0106, 1: near trees have the map's crown radius and base. An instance is an archetype
/// scaled as a whole, and a crown's width does not grow with its height.
#[test]
fn near_crowns_have_the_maps_width() {
    let extra = WORLD.clone().extra_trees(PLACE_RADIUS_M, HANDOVER_M);
    let (mut near, mut map) = (0.0f64, 0.0f64);
    let mut worst = (1.0f32, 0.0f32, 0u8);
    for ((_, t), x) in WORLD.trees_around(HOME[0], HOME[1], 1_000.0).iter().zip((extra.place)(HOME[0], HOME[1], 1_000.0)) {
        let a = &extra.archetypes[x.archetype as usize];
        let sp = CONIFERS.get(a.species as usize).unwrap_or(&crate::near::SNAG);
        let r = crown_dims(sp, a.variant, a.height_m).0 * t.height_m / a.height_m;
        near += (r * t.height_m) as f64;
        map += (t.radius_m * t.height_m) as f64;
        let k = r / t.radius_m;
        if k.max(1.0 / k) > worst.0.max(1.0 / worst.0) {
            worst = (k, t.height_m, t.species);
        }
    }
    eprintln!("silhouette of near trees over the map's: mean {:.3}, worst {:.2} ({} m, species {})", near / map, worst.0, worst.1, worst.2);
    assert!((near / map - 1.0).abs() < 0.05 && worst.0.max(1.0 / worst.0) < 1.34);
}

/// Farthest a camera on the ground gets from the centre of its anchor cell, anywhere on Earth (m).
fn anchor_reach_m() -> f64 {
    use stw_planet_shape::{cube::key_point, CellKey};
    use stw_trees_broadleaf::pass::ANCHOR_LEVEL;
    let n = 1u32 << (ANCHOR_LEVEL - 1); // corners of the cells are centres' neighbours one level down
    let mut reach = 0.0f64;
    for face in 0..6u8 {
        for (i, j) in (0..32 * 32).map(|k| (k % 32 * (n / 16), k / 32 * (n / 16))) {
            let c = key_point(CellKey::new(face, ANCHOR_LEVEL, i, j), 0.0);
            for d in 0..4u32 {
                // the four level 24 cells at the cell's corners
                let s = |c: u32, far: u32| (c << 10) + 1023 * far;
                reach = reach.max((key_point(CellKey::new(face, 24, s(i, d & 1), s(j, d >> 1)), 0.0) - c).length());
            }
        }
    }
    eprintln!("a camera is at most {reach:.0} m from its anchor");
    reach
}

/// ADR 0090, 5: the near set reaches past the handover wherever the camera stands in its anchor
/// cell, or trees that the stand has let go are drawn by nobody.
#[test]
fn near_trees_reach_past_the_handover() {
    assert!(PLACE_RADIUS_M > anchor_reach_m() + HANDOVER_M[0]);
}

/// The same for the live app's first frames, which place a smaller circle.
#[test]
fn the_first_near_trees_reach_past_the_handover() {
    let left = stw_trees_broadleaf::pass::FIRST_RADIUS_M - anchor_reach_m();
    assert!(left > HANDOVER_M[0], "near trees reach {left:.0} m from the camera, the stand lets go from {} m", HANDOVER_M[0]);
}

/// Mean cover on both sides of the map's edge (ADR 0090, 2; ADR 0091): beyond it the stand shows
/// the measured cover, so the map's trees must cover as much ground.
#[test]
fn map_trees_cover_what_was_measured() {
    let mut off = Vec::new();
    for cover in [0.05f32, 0.1, 0.2, 0.3, 0.45, 0.6] {
        let w = world(cover, ground);
        const N: usize = 384; // two periods of the ground each way
        const S: usize = 6; // samples per cell side
        let o = &MAPS[0].origin;
        let face = normal_to_key(normal_from_geodetic(HOME[0].to_radians(), HOME[1].to_radians()), 21).0.face;
        let trees = w.trees(face, o[0], o[1], N).trees;
        let mut on = vec![false; N * N * S * S];
        for t in &trees {
            let c = [t.ci, t.cj].map(|c| c as f32).iter().zip(t.jit).map(|(c, j)| (c + (j as f32 + 0.5) / 256.0) * S as f32).collect::<Vec<_>>();
            let r = t.radius_m / 4.3 * S as f32;
            let k = r.ceil() as i32;
            for y in -k..=k {
                for x in -k..=k {
                    let (px, py) = (c[0].floor() as i32 + x, c[1].floor() as i32 + y);
                    let d = (px as f32 + 0.5 - c[0]).hypot(py as f32 + 0.5 - c[1]);
                    if d < r && px >= 0 && py >= 0 && (px as usize) < N * S && (py as usize) < N * S {
                        on[py as usize * N * S + px as usize] = true;
                    }
                }
            }
        }
        let got = on.iter().filter(|v| **v).count() as f32 / on.len() as f32;
        eprintln!("measured cover {cover:.2}: the map's crowns cover {got:.3} with {:.2} trees per cell", trees.len() as f32 / (N * N) as f32);
        off.push(got / cover);
    }
    assert!(off.iter().all(|k| (0.8..1.25).contains(k)), "map cover over measured cover: {off:.2?}");
}

/// ADR 0091: one lattice of crowns from 0.45 to 1.25 of the form, light falling off at 0.8 per m.
#[test]
fn volume_crowns_keep_the_adrs_numbers() {
    let src = include_str!("../shaders/stand.slang");
    assert!(src.contains("CROWN_EXT = 0.8;"));
    assert!(src.contains("float sz = 0.45 + 0.8 * float("));
    // Block by block, by the block's own planet-fixed number: a rebuilt map keeps the pattern.
    assert!(src.contains("(int2(floor(mp.cell)) + F.map_cell.xy) >> 3"), "the ragged edge of the mapped trees hangs on the map's window");
}

/// A map without trees: its words and origin name the place it was built for.
struct Marks;

fn mark(lat: f64, lon: f64) -> [u32; 2] {
    [lat, lon].map(|a| (a.to_degrees() * 1e6).round() as i32 as u32)
}

impl MapSource for Marks {
    fn build(&self, lat: f64, lon: f64) -> GpuMap {
        let enu = enu_basis(normal_from_geodetic(lat, lon));
        GpuMap { words: vec![mark(lat, lon); 1_000], anchor: geodetic_to_ecef(lat, lon, 0.0), enu, cell_i: [0.0; 6], cell_j: [0.0; 6], count: 0, h0: 0.0, origin: mark(lat, lon) }
    }
}

/// A camera flown through the map's keeper. Checks each frame that the buffer drawn is whole and
/// is the map the shader is told about.
struct Flight {
    keeper: MapKeeper,
    buffers: [Vec<[u32; 2]>; 2],
}

impl Flight {
    fn new(live: bool) -> Self {
        Flight { keeper: MapKeeper { deterministic: !live, ..Default::default() }, buffers: [vec![[0; 2]; 1_000], vec![[0; 2]; 1_000]] }
    }
    /// Distance (m) from the camera to the middle of the map drawn.
    fn frame(&mut self, camera: DVec3) -> Option<f64> {
        let shown = self.keeper.front();
        let had = self.keeper.map().is_some();
        let b = &mut self.buffers;
        self.keeper.step(&Arc::new(Marks), camera, |k, first, words| {
            assert!(!had || k != shown, "the map on screen is written over");
            b[k][first..first + words.len()].copy_from_slice(words);
        });
        let m = self.keeper.map()?;
        assert!(self.buffers[self.keeper.front()].iter().all(|w| *w == m.origin), "the buffer drawn is not the map's");
        let d = m.enu.transpose() * (camera - m.anchor);
        Some(d.x.hypot(d.y))
    }
}

/// Map cells beyond this distance of its middle are left to the statistics (stand.slang `mapped`:
/// 30 to 120 cells from the edge; cells of 4 m at least here).
const MAP_REACH_M: f64 = (MAP_N as f64 / 2.0 - 120.0) * 4.0;
/// Frames from asking for a map to drawing it.
const SWAP: u64 = MAP_AFTER_FRAMES + MAP_UPLOAD_FRAMES as u64;

/// A list of stills between places 700 m apart and more (winter's `restart`): each has its own map
/// from its first frame, whatever was being built or uploaded when the camera left.
#[test]
fn a_restart_maps_the_new_place_at_once() {
    for left_after in [1, 5, 300, SWAP - 20, 2 * SWAP] {
        let mut f = Flight::new(false);
        for k in 0..left_after {
            // far enough from the first map to have a second one under way
            f.frame(at(if k > 0 { 900.0 } else { 0.0 }, 0.0));
        }
        for (e, n) in [(0.0, 2_000.0), (720.0, 2_000.0), (0.0, -90_000.0)] {
            f.keeper.restart();
            assert!(f.keeper.map().is_none());
            let d = f.frame(at(e, n)).expect("a map on the first frame");
            assert!(d < 1.0, "left after {left_after} frames: the map is {d:.0} m away");
            f.frame(at(e, n));
        }
    }
}

/// A camera that jumps without a restart gets its map after one swap, or two if one was under way.
#[test]
fn a_jump_gets_its_map() {
    for under_way in [0, 1, 200, SWAP - 5] {
        let mut f = Flight::new(false);
        f.frame(at(0.0, 0.0));
        for _ in 0..under_way {
            f.frame(at(900.0, 0.0));
        }
        let frames = (1..=3 * SWAP).find(|_| f.frame(at(9_000.0, 0.0)).is_some_and(|d| d < MAP_SHIFT_M)).expect("no map after three swaps");
        eprintln!("jump with a build {under_way} frames old: mapped after {frames} frames");
        assert!(frames <= if under_way == 0 { SWAP + 1 } else { 2 * SWAP + 2 });
    }
}

/// In steady flight the ground of the handover, and 1 km around the camera, stays on the map.
#[test]
fn a_flight_stays_on_the_map() {
    let farthest = |metres_per_frame: f64| {
        let mut f = Flight::new(false);
        (0..6 * SWAP).map(|k| f.frame(at(k as f64 * metres_per_frame, 0.0)).expect("a map")).fold(0.0, f64::max)
    };
    let d = farthest(150.0 / 60.0);
    eprintln!("at 150 m/s and 60 frames a second the camera is up to {d:.0} m from the map's middle, which reaches {MAP_REACH_M:.0} m");
    assert!(d + 1_000.0 < MAP_REACH_M);
}

/// Range to the target (km) and pitch (degrees) along the Dive's path from second 8, every 2 s at
/// 100 frames a second (bench path, sampled with cause-pop350's replay).
const DIVE: [(f64, f64); 18] = [
    (6078.5, 85.0), (3429.9, 85.0), (1763.2, 85.0), (877.3, 84.4), (361.06, 80.6), (133.48, 75.0), (50.415, 69.7), (19.652, 65.4), (7.399, 61.0),
    (2.7287, 56.6), (0.9998, 52.3), (0.3691, 47.9), (0.1392, 43.5), (0.0544, 39.2), (0.0224, 34.8), (0.0098, 30.4), (0.0046, 26.1), (0.0025, 21.7),
];

/// The Dive's last kilometres, replayed as a headless run does: once the target is under 3 km
/// away, the ground 1 km around it is on the map, or conifers appear out of bare ground at 420 m.
#[test]
fn the_dive_ends_on_the_map() {
    let mut f = Flight::new(false);
    let (target, up) = (at(0.0, 0.0), at(0.0, 0.0).normalize());
    let east = enu_basis(normal_from_geodetic(HOME[0].to_radians(), HOME[1].to_radians())).x_axis;
    let (mut bare, mut near) = (0, 0);
    for k in 0..(DIVE.len() - 1) * 200 {
        let (a, b, t) = (DIVE[k / 200], DIVE[k / 200 + 1], (k % 200) as f64 / 200.0);
        let (range, pitch) = (1e3 * a.0 * (b.0 / a.0).powf(t), (a.1 + (b.1 - a.1) * t).to_radians());
        f.frame(target - east * range * pitch.cos() + up * range * pitch.sin());
        if range < 3_000.0 {
            near += 1;
            let off = f.keeper.map().map_or(f64::MAX, |m| { let d = m.enu.transpose() * (target - m.anchor); d.x.hypot(d.y) });
            bare += (off + 1_000.0 > MAP_REACH_M) as u32;
        }
    }
    assert_eq!(bare, 0, "of {near} frames with the target nearer than 3 km, frames with ground around it off the map");
}

/// ADR 0090, 2: at one measured cover, trees pack into the hollows and leave the ridges.
#[test]
fn trees_gather_in_the_hollows() {
    let m = &MAPS[0];
    let map = cells(m);
    let h = |i: i64, j: i64| ground(((i as u64) << 11) + 1_024, ((j as u64) << 11) + 1_024);
    let (mut hollow, mut ridge) = ([0u32; 2], [0u32; 2]);
    for k in 0..160_000i64 {
        let (i, j) = (m.origin[0] as i64 + 900 + k % 400, m.origin[1] as i64 + 900 + k / 400);
        // the ground 30 m away against the ground here
        let c = (h(i + 7, j) + h(i - 7, j) + h(i, j + 7) + h(i, j - 7)) / 4.0 - h(i, j);
        let side = if c > 1.5 { &mut hollow } else if c < -1.5 { &mut ridge } else { continue };
        side[0] += 1;
        side[1] += map.contains_key(&(i as u32, j as u32)) as u32;
    }
    let share = |s: [u32; 2]| s[1] as f32 / s[0] as f32;
    eprintln!("cells with a tree: {:.2} in hollows ({}), {:.2} on ridges ({})", share(hollow), hollow[0], share(ridge), ridge[0]);
    assert!(hollow[0] > 5_000 && ridge[0] > 5_000 && share(hollow) > 1.3 * share(ridge));
}
