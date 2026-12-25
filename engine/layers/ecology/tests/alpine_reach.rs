//! `alp_reaches` of `shaders/alpine.slang` leaves ground out by its height before any texture is
//! read. Held here against baked fields: no point it drops may read any zone weight.

#[path = "../../../tools/slang_cpu.rs"]
mod slang_cpu;

use slang_cpu::{Shader, item};
use stw_ecology::alpine::{ANCHOR_DEG, FAR_ANCHOR_DEG, FAR_N, FAR_STEP_M, ICE_FLOOR_M, MIPS, N, STEP_M, bake};

#[test]
fn ground_dropped_by_its_height_has_no_zone() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("shaders");
    let src = std::fs::read_to_string(dir.join("alpine.slang")).unwrap();
    let body = format!(
        "{}{}void probe(uint i) {{ AlpineFrame A = {{}}; A.up = a[0]; o[i] = float4(alp_reaches(A, a[1u + i].xyz, a[1u + i].w) ? 1.0 : 0.0, 0.0, 0.0, 0.0); }}",
        item(&src, "struct AlpineFrame"),
        item(&src, "bool alp_reaches(")
    );
    let shader = Shader::new("alpine-reach", &body, &[dir]);
    let cam_h = 2_400.0;
    let mut dropped = 0;
    for (deg, n, step) in [(ANCHOR_DEG, N, STEP_M), (FAR_ANCHOR_DEG, FAR_N, FAR_STEP_M)] {
        let a = ((40.6 / deg).round() as i32, (-111.7 / deg).round() as i32);
        let (la0, lo0) = (a.0 as f64 * deg, a.1 as f64 * deg);
        let half = n as f64 * step * 0.5;
        // walls of 60 degrees between floors at 1,500 m and tops at 3,300 m
        let height = |la: f64, lo: f64| {
            let (x, y) = ((lo - lo0) * 84_500.0 / half, (la - la0) * 111_050.0 / half);
            let wall = 1.33 * half * (0.10 * (9.0 * x).sin() + 0.09 * (8.0 * y + 2.0 * x).cos());
            (2_400.0 + wall.clamp(-900.0, 900.0)) as f32
        };
        let d = bake(&height, &|_, _| 0.5, &|_, _| None, a, deg, n, step).unwrap();
        let mut at = d.len() / 2;
        for m in 0..MIPS {
            let (w, cell) = (n >> m, step * (1u32 << m) as f64);
            let zone = |i: i64, j: i64| d[at + 4 * (j.clamp(0, w as i64 - 1) as usize * w + i.clamp(0, w as i64 - 1) as usize)];
            let mut rows = vec![[0.0, 0.0, 1.0, (cam_h - ICE_FLOOR_M.0 as f64) as f32]];
            let mut read = Vec::new();
            let every = (w / 512).max(1);
            for k in 0..(w / every) * (w / every) {
                let (i, j) = (k % (w / every) * every, k / (w / every) * every);
                // the footprint that reads this mip together with the finer one
                let fp = cell * if m == 0 { 0.1 } else { 0.51 };
                let (x, y) = ((i as f64 + 0.5) * cell - half, (j as f64 + 0.5) * cell - half);
                let h = height(la0 + y / 111_050.0, lo0 + x / 84_500.0) as f64;
                rows.push([x as f32, y as f32, (h - cam_h - (x * x + y * y) * 7.84e-8) as f32, fp as f32]);
                read.push((-1..=1).any(|dj| (-1..=1).any(|di| zone(i as i64 + di, j as i64 + dj) > 1)));
            }
            let out = shader.run(read.len(), 1, &rows);
            for (k, (o, read)) in out.iter().zip(&read).enumerate() {
                assert!(o[0] == 1.0 || !read, "step {step} mip {m}: point {k} is dropped but reads the zone");
                dropped += (o[0] == 0.0) as usize;
            }
            at += 4 * w * w;
        }
    }
    println!("{dropped} points dropped");
    assert!(dropped > 100_000);
}
