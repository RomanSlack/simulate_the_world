//! What the Wasatch front promises (ADR 0058, 0069, 0070, 0077), held against the shipped
//! text of `cl_front` in cloud_field.slang, run on the CPU.
mod common;
#[path = "../../../tools/slang_cpu.rs"]
mod slang_cpu;

use glam::DVec3;
use slang_cpu::{Shader, item, patch};
use stw_clouds::snapshot::{CloudColumn, EAST_FRONT_LON, front_weight, winter_deck};
use stw_clouds::{CloudParams, density};

const COMMON: &str = include_str!("../shaders/clouds_common.slang");
const FIELD: &str = include_str!("../shaders/cloud_field.slang");
const LAT: f64 = 40.67;
/// Rows of `a` before the noise volume: 177 of parameters, then the points.
const PARAMS: usize = 177;
const POINTS: usize = 4096;

/// `cl_front` with its helpers over buffers. `o[i]`: rain edge without the shaft, rain
/// extinction, shelf mask over the same point at the shelf's base, shelf mask at the source.
fn front_shader() -> Shader {
    let constants: String = COMMON.lines().filter(|l| l.starts_with("static const")).map(|l| format!("{l}\n")).collect();
    let front = item(FIELD, "float cl_front(");
    let edge = patch(&front, "return edge * shaft * core * core * .00115 * cl_pf(28u);", "return edge;").replace("float cl_front(", "float rain_edge(");
    let mut body = constants;
    body += "uint cl_word(uint i) { return asuint(a[i >> 2u][i & 3u]); }\n";
    body += "float cl_pf(uint i) { return asfloat(cl_word(i)); }\nfloat3 cl_pf3(uint i) { return float3(cl_pf(i), cl_pf(i + 1u), cl_pf(i + 2u)); }\n";
    body += &format!("static const uint VOLUME = {}u;\n", PARAMS + 3 * POINTS);
    body += r#"
float texel(uint ch, int3 p) { uint3 q = uint3(p & 127); return a[VOLUME + (q.z * 128u + q.y) * 128u + q.x][ch]; }
float cl_sample(uint ch, float3 y)
{
    float3 s = frac(y) * 128.0 - 0.5;
    int3 i = int3(floor(s));
    float3 f = s - floor(s);
    float v = 0.0;
    for (int k = 0; k < 8; k++)
    {
        int3 c = int3(k & 1, (k >> 1) & 1, k >> 2);
        v += (c.x == 1 ? f.x : 1.0 - f.x) * (c.y == 1 ? f.y : 1.0 - f.y) * (c.z == 1 ? f.z : 1.0 - f.z) * texel(ch, i + c);
    }
    return (v - cl_pf(23u + ch)) / CL_Q_SCALE;
}
"#;
    for head in ["struct ClLayer", "float cl_octave(", "float cl_weight(", "void cl_deck_shear(", "float3 cl_dcov("] {
        body += &item(COMMON, head);
    }
    body += &front;
    body += &edge;
    // Points: offset and height; winds of the low layer and the shelf; low base and top, shelf
    // base and top. The winds are ECEF.
    body += &format!(
        r#"
void probe(uint i)
{{
    float4 p = a[{PARAMS}u + i];
    float4 u = a[{}u + i];
    float4 w = a[{}u + i];
    float3 e = cl_pf3(6u), n = cl_pf3(9u);
    ClLayer low = (ClLayer)0, mid = (ClLayer)0;
    low.z0 = w.x; low.z1 = w.y; mid.z0 = w.z; mid.z1 = w.w;
    low.sigma_l = 1.0; mid.sigma_l = 1.0;
    low.d = (e * u.x + n * u.y) * cl_pf(15u);
    mid.d = (e * u.z + n * u.w) * cl_pf(15u);
    mid.shear = e * (u.z - u.x) + n * (u.w - u.y);
    cl_deck_shear(low, mid);
    float3 dcov = cl_dcov(p.xyz);
    o[i] = float4(rain_edge(low, mid, 0u, p.xyz, p.w, 0.0, dcov), cl_front(low, mid, 0u, p.xyz, p.w, 0.0, dcov),
                  cl_front(mid, mid, 1u, p.xyz, mid.z0, 0.0, dcov), cl_front(mid, mid, 1u, p.xyz, low.z1, 0.0, dcov));
}}
"#,
        PARAMS + POINTS,
        PARAMS + 2 * POINTS
    );
    Shader::new("front", &body, &[])
}

struct Front {
    shader: Shader,
    anchor: DVec3,
    column: CloudColumn,
    noise_rows: Vec<[f32; 4]>,
}

impl Front {
    fn new() -> Self {
        let noise = common::noise();
        Self {
            shader: front_shader(),
            anchor: common::ecef(LAT, -111.85, 1400.),
            column: winter_deck("wasatch-east").unwrap().column(LAT, -111.85),
            noise_rows: noise.texels.chunks_exact(4).map(|t| std::array::from_fn(|k| f32::from(t[k]))).collect(),
        }
    }

    /// Runs the shader over points (latitude, longitude, height) at `t` seconds.
    fn run(&self, points: &[(f64, f64, f64)], t: f64, deck: f32) -> Vec<[f32; 4]> {
        assert!(points.len() <= POINTS);
        let params = CloudParams { fine_shapes: true, deck_fraction: deck, ..CloudParams::default() };
        let mut words = stw_clouds::gpu::param_words(self.anchor, t, (0, 0, 1, 1), &params, common::noise());
        words[29] = EAST_FRONT_LON.to_bits();
        words[30] = (LAT as f32).to_bits();
        words.resize(PARAMS * 4, 0);
        let mut a: Vec<[f32; 4]> = words.chunks_exact(4).map(|w| std::array::from_fn(|k| f32::from_bits(w[k]))).collect();
        let [low, mid, _] = &self.column.layers;
        let mut rows = [vec![[0f32; 4]; POINTS], vec![[0f32; 4]; POINTS], vec![[0f32; 4]; POINTS]];
        for (i, &(lat, lon, h)) in points.iter().enumerate() {
            let d = (common::ecef(lat, lon, h) - self.anchor).as_vec3();
            rows[0][i] = [d.x, d.y, d.z, h as f32];
            rows[1][i] = [low.wind_u, low.wind_v, mid.wind_u, mid.wind_v].map(|v| v as f32);
            rows[2][i] = [low.base_m, low.top_m, mid.base_m, mid.top_m].map(|v| v as f32);
        }
        a.extend(rows.into_iter().flatten());
        a.extend(&self.noise_rows);
        self.shader.run(points.len(), 1, &a)
    }
}

/// 32 x 32 places around the front, at four heights from the valley to the shelf.
fn places() -> Vec<(f64, f64, f64)> {
    (0..POINTS)
        .map(|i| {
            let (x, y, z) = (i % 32, i / 32 % 32, i / 1024);
            (40.45 + 0.014 * y as f64, -112.0 + 0.012 * x as f64, [1300., 1900., 2600., 3300.][z])
        })
        .collect()
}

/// ADR 0077: "The CPU expression needs to track the shader."
#[test]
fn rain_arrives_on_the_ground_where_the_shaft_is_drawn() {
    let front = Front::new();
    let points = places();
    for t in [0., 900., 2400.] {
        let (mut worst, mut partial) = (0f32, 0);
        for (&(lat, lon, h), gpu) in points.iter().zip(front.run(&points, t, 1.)) {
            let cpu = density::front_rain_edge(common::ecef(lat, lon, h), &front.column, t, common::noise());
            worst = worst.max((cpu - gpu[0]).abs());
            partial += i32::from(cpu > 0.02 && cpu < 0.98);
            // Drops only where the edge has arrived.
            assert!(gpu[1] == 0. || cpu > 0., "a shaft at {lat}, {lon}, {h} m, {t} s, and no rain arrival");
        }
        println!("t {t}: largest difference {worst:.4}, {partial} points inside the edge");
        assert!(worst < 0.02, "arrival differs by {worst} at {t} s");
        assert!(partial > 20, "the edge is not in the picture at {t} s");
    }
}

/// ADR 0069: "Reject detached shafts, precipitation above the source layer."
#[test]
fn shafts_hang_from_the_shelf_and_end_at_its_height() {
    let front = Front::new();
    let [low, mid, _] = front.column.layers;
    let mut points = places();
    for p in points.iter_mut().skip(2048) {
        p.2 = low.top_m + 1.;
    }
    for t in [0., 900., 2400.] {
        let out = front.run(&points, t, 1.);
        assert!(out[2048..].iter().all(|g| g[1] == 0.), "rain above the source layer at {t} s");
        assert!(out[..2048].iter().any(|g| g[1] > 1e-4), "no rain at all at {t} s");
        // The low layer's top lies inside the shelf that feeds it.
        assert!(low.top_m > mid.base_m && low.top_m < mid.top_m);
        for (g, p) in out[2048..].iter().zip(&points[2048..]) {
            assert!(g[0] < 0.01 || g[3] > 0., "a shaft starts under clear sky at {p:?}, {t} s");
        }
        // No deck, no rain.
        assert!(front.run(&points, t, 0.).iter().all(|g| g[1] == 0.));
    }
}

/// The front is a function of its clock: forwards, backwards and after a jump alike.
#[test]
fn rain_arrival_replays() {
    let noise = common::noise();
    let column = winter_deck("wasatch-east").unwrap().column(LAT, -111.85);
    let at = |k: usize| density::front_rain_edge(common::ecef(LAT, -111.85, 1350.), &column, k as f64 * 15., noise).to_bits();
    let ran: Vec<_> = (0..240).map(at).collect();
    assert!((0..240).rev().all(|k| at(k) == ran[k]) && (0..240).all(|i| at(i * 77 % 240) == ran[i * 77 % 240]));
    assert!(f32::from_bits(ran[0]) == 0. && f32::from_bits(ran[239]) == 1.);
}

/// ADR 0070: "full through 80 km and zero at 280 km from the event centre", a smooth ramp.
#[test]
fn the_region_is_full_to_80_km_and_gone_at_280() {
    let centre = common::ecef(LAT, f64::from(EAST_FRONT_LON), 0.).normalize();
    let north = DVec3::Z.cross(centre).normalize().cross(-centre).normalize();
    let east = north.cross(centre).normalize();
    for k in 0..72 {
        let (s, c) = (f64::from(k) * 5f64.to_radians()).sin_cos();
        let weight = |km: f64| {
            let a = km / 6371.;
            let dir = centre * a.cos() + (north * c + east * s) * a.sin();
            // `front_weight` reads the angles of the vector it gets, on the 0.25 degree nodes.
            front_weight(dir)
        };
        // A node cell is up to 35 km across its diagonal.
        assert!((weight(40.) - 1.).abs() < 1e-9 && weight(320.) == 0.);
        assert!(weight(75.) > 0.98 && weight(280.) < 0.02);
        let mut last = 1.;
        for km in 40..320 {
            let w = weight(f64::from(km));
            assert!(w <= last + 0.004 && last - w < 0.02, "a step of {} at {km} km", last - w);
            last = w;
        }
    }
}
