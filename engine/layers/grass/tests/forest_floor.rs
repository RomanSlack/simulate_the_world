//! ADR 0052, the forest floor: the ground between the grasses under trees (`forest_floor.slang`)
//! and the crown density that says where it lies (`stand_density.slang`), run on the CPU from the
//! shipped text.

#[path = "../../../tools/slang_cpu.rs"]
mod slang_cpu;

use std::path::{Path, PathBuf};

use slang_cpu::{Shader, item};

fn layer(p: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(p)
}

fn text(p: &str) -> String {
    std::fs::read_to_string(layer("ground-litter/shaders").join(p)).unwrap()
}

/// Finest units of the grass lattice per metre (one unit is about 2.3 mm).
const PER_M: f64 = 430.0;

fn floor_shader() -> Shader {
    let grass = std::fs::read_to_string(layer("grass/shaders/grass.slang")).unwrap();
    let body = format!(
        "#include \"procgen.slang\"
        {}{}{}
        {}
        void probe(uint i)
        {{
            float4 q = a[2u * i];
            uint4 origin = asuint(a[2u * i + 1u]);
            SteppeFloor s = forest_floor(q.xy, origin.xy, q.z);
            o[2u * i] = float4(s.rho, s.open);
            o[2u * i + 1u] = float4(s.slope, 0.0, 0.0);
        }}",
        item(&grass, "float hashf(uint s)"),
        item(&grass, "uint4 hash4(uint a"),
        text("steppe_floor.slang"),
        text("forest_floor.slang")
    );
    Shader::new("forest_floor", &body, &[layer("procgen-core/shaders")])
}

/// Points of a patch `metres` wide seen with pixels of `fu` units: (u, origin).
fn patch(metres: f64, side: usize) -> Vec<([f32; 2], [u32; 2])> {
    (0..side * side)
        .map(|k| {
            let (x, y) = ((k % side) as f64 + (k * 37 % 101) as f64 / 101.0, (k / side) as f64 + (k * 53 % 97) as f64 / 97.0);
            ([(x * metres * PER_M / side as f64) as f32, (y * metres * PER_M / side as f64) as f32], [1_234_567_890, 987_654_321])
        })
        .collect()
}

fn run(s: &Shader, at: &[([f32; 2], [u32; 2])], fu: f32) -> Vec<[f32; 4]> {
    let a: Vec<[f32; 4]> = at.iter().flat_map(|(u, g)| [[u[0], u[1], fu, 0.0], [f32::from_bits(g[0]), f32::from_bits(g[1]), 0.0, 0.0]]).collect();
    s.run(at.len(), 2, &a).chunks(2).map(|c| c[0]).collect()
}

#[test]
fn the_floor_keeps_its_colour_from_near_to_far_and_its_place() {
    let s = floor_shader();
    let mean = |v: &[[f32; 4]], c: usize| v.iter().map(|r| r[c] as f64).sum::<f64>() / v.len() as f64;
    let near = run(&s, &patch(12.0, 200), 0.05);
    for r in &near {
        assert!(r[..3].iter().all(|v| (0.0..0.4).contains(v)) && (0.0..=1.0).contains(&r[3]), "{r:?}");
    }
    let mut bad = Vec::new();
    // what the eye gets of the floor: its reflectance times the light that reaches it
    let seen = |v: &[[f32; 4]], c: usize| v.iter().map(|r| (r[c] * r[3]) as f64).sum::<f64>() / v.len() as f64;
    for fu in [2.0, 6.0, 12.0, 40.0, 200.0] {
        let far = run(&s, &patch(12.0, 100), fu);
        let ratio: Vec<f64> = (0..3).map(|c| seen(&far, c) / seen(&near, c)).collect();
        println!("pixel of {:4.0} mm: colour {ratio:.3?} of near, reflectance alone {:.3}", fu as f64 * 2.3, mean(&far, 1) / mean(&near, 1));
        if ratio.iter().any(|r| (r - 1.0).abs() > 0.10) {
            bad.push(format!("{ratio:.3?} at {fu} units"));
        }
    }
    // The same ground from an origin 4,096 units on: fixed to the planet, not to the camera.
    let here = patch(4.0, 60);
    let there: Vec<_> = here.iter().map(|(u, g)| ([u[0] - 4_096.0, u[1] - 4_096.0], [g[0] + 4_096, g[1] + 4_096])).collect();
    let (p, q) = (run(&s, &here, 0.5), run(&s, &there, 0.5));
    let off = p.iter().zip(&q).filter(|(a, b)| (0..4).any(|c| (a[c] - b[c]).abs() > 0.01)).count();
    assert!(off * 100 < p.len(), "{off} of {} places move with the camera", p.len());
    assert!(bad.is_empty(), "the colour changes with distance: {bad:#?}");
}

#[test]
fn crown_density_stays_put_when_its_window_moves() {
    // The lattice of 16 cubed bytes holds planet-fixed values; two windows one 16 m cell apart
    // must give one place the same cover, and no place within 96 m may read outside the lattice.
    let body = format!(
        "static uint g_window;
        struct Bytes {{ __subscript(uint i) -> uint4 {{ get {{ return i < 256u ? asuint(a[g_window * 257u + 1u + i]) : uint4(0x7fffffffu); }} }} }};
        struct Duff {{ float4 woodland_offset; Bytes woodland; }};
        static Duff duff_;
        #define DUFF_FRAME duff_
        {}
        void probe(uint i)
        {{
            float4 q = a[514u + i];
            g_window = uint(q.w);
            duff_.woodland_offset = a[g_window * 257u];
            float3 uv = duff_.woodland_offset.xyz + q.xyz * duff_.woodland_offset.w;
            bool outside = length(q.xyz) < 96.0 && (any(uv < 0.0) || any(uv >= 15.0));
            o[i] = float4(stand_cover(q.xyz), outside ? 1.0 : 0.0, 0.0, 0.0);
        }}",
        text("stand_density.slang")
    );
    let s = Shader::new("stand_density", &body, &[]);
    let byte = |c: [i64; 3]| {
        let h = (c[0].wrapping_mul(73_856_093) ^ c[1].wrapping_mul(19_349_663) ^ c[2].wrapping_mul(83_492_791)) as u32;
        (h ^ h >> 13).wrapping_mul(0x5bd1_e995) >> 25 // 0 to 127
    };
    // the camera just before and just after it crosses a 16 m line of the lattice
    let eyes = [[-1_111_999.99, -4_500_007.0, 4_123_456.0], [-1_112_000.01, -4_500_007.0, 4_123_456.0]];
    let mut a = Vec::new();
    for eye in eyes {
        let anchor = eye.map(|v: f64| (v / 16.0).floor() as i64 - 8);
        let off: [f32; 3] = std::array::from_fn(|k| (eye[k] / 16.0 - anchor[k] as f64) as f32);
        a.push([off[0], off[1], off[2], 1.0 / 16.0]);
        for w in 0..256i64 {
            a.push(std::array::from_fn(|c| {
                let word = (0..4).map(|b| {
                    let k = w * 16 + c as i64 * 4 + b;
                    byte([anchor[0] + k % 16, anchor[1] + k / 16 % 16, anchor[2] + k / 256]) << (8 * b)
                });
                f32::from_bits(word.fold(0, |x, y| x | y))
            }));
        }
    }
    let n = 20_000;
    let point = |k: usize| -> [f64; 3] { std::array::from_fn(|c| ((k * [7_919, 6_101, 4_793][c] + c * 977) % 20_011) as f64 / 20_011.0 * 192.0 - 96.0) };
    for (w, eye) in eyes.iter().enumerate() {
        a.extend((0..n).map(|k| {
            let p = point(k);
            [(p[0] + eyes[0][0] - eye[0]) as f32, p[1] as f32, p[2] as f32, w as f32]
        }));
    }
    let out = s.run(2 * n, 1, &a);
    let (mut inside, mut worst, mut some) = (0, 0.0f32, 0.0f32);
    for k in 0..n {
        assert_eq!(out[k][1] + out[n + k][1], 0.0, "{:?} reads outside the lattice", point(k));
        if point(k).iter().map(|v| v * v).sum::<f64>().sqrt() < 95.9 {
            inside += 1;
            worst = worst.max((out[k][0] - out[n + k][0]).abs());
            some = some.max(out[k][0]);
        }
    }
    println!("{inside} places, cover up to {some:.2}, largest change {worst:.5}");
    assert!(inside > 5_000 && some > 0.5 && worst < 1e-3);
}

#[test]
fn the_density_grid_has_the_size_the_uniforms_expect() {
    assert_eq!(std::mem::size_of::<stw_grass::Woodland>(), 4_112);
}
