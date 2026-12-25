//! `veg_aggregate` against brute force: every closed form is compared with ray traced crowns.
#[path = "support/crowns.rs"]
mod crowns;

use glam::Vec3;
use stw_materials::veg_aggregate::*;

const UP: Vec3 = Vec3::Z;
const OAK: VegForm = VegForm { r: 2.0, b: 1.8, hc: 2.2 };
const SPRUCE: VegForm = VegForm { r: 2.0, b: 6.0, hc: 10.0 };
const TUFT: VegForm = VegForm { r: 0.15, b: 0.2, hc: 0.22 };

fn dir(zenith: f32, azimuth: f32) -> Vec3 {
    let (z, a) = (zenith.to_radians(), azimuth.to_radians());
    Vec3::new(z.sin() * a.sin(), z.sin() * a.cos(), z.cos())
}

fn d(v: Vec3) -> [f64; 3] {
    [v.x as f64, v.y as f64, v.z as f64]
}

/// Ground normal of a slope and directions given relative to it.
fn on_slope(slope: f32, v: (f32, f32), l: (f32, f32)) -> (Vec3, Vec3, Vec3) {
    let n = dir(slope, 180.0);
    let q = glam::Quat::from_rotation_arc(UP, n);
    (n, q * dir(v.0, v.1), q * dir(l.0, l.1))
}

fn trace(f: VegForm, cover: f32, v: Vec3, l: Vec3, n: Vec3, side: usize, px: f64, vary: f64) -> crowns::Img {
    crowns::trace(f.r as f64, f.b as f64, f.hc as f64, cover as f64, d(v), d(l), d(n), d(UP), side, side, px, 7, vary)
}

/// View and sun, zenith and azimuth: nadir at noon, then the valley's looks at the mountain
/// (view zenith 72 to 86) with the sun behind, beside and in front of the camera.
const LOOKS: [((f32, f32), (f32, f32)); 8] = [
    ((0.0, 0.0), (18.0, 180.0)),
    ((60.0, 180.0), (26.0, 180.0)),
    ((60.0, 180.0), (26.0, 270.0)),
    ((60.0, 180.0), (26.0, 0.0)),
    ((74.0, 180.0), (26.0, 260.0)),
    ((74.0, 180.0), (51.0, 200.0)),
    ((74.0, 180.0), (65.0, 300.0)),
    ((86.0, 180.0), (40.0, 270.0)),
];

#[test]
fn stand_matches_ray_traced_crowns() {
    let names = ["ground", "sunlit ground", "crown sun", "crown lit share", "crown sky", "shadow"];
    let mut sum = [0.0f32; 6];
    let mut worst = [(0.0f32, String::new()), (0.0, String::new()), (0.0, String::new()), (0.0, String::new()), (0.0, String::new()), (0.0, String::new())];
    let (mut sphere, mut cases) = (0.0f32, 0.0f32);
    for (name, f) in [("oak", OAK), ("spruce", SPRUCE), ("tuft", TUFT)] {
        for cover in [0.2f32, 0.6, 0.85] {
            for slope in [0.0f32, 30.0] {
                for (v, l) in LOOKS {
                    let (n, v3, l3) = on_slope(slope, v, l);
                    let s = crowns::stat(&trace(f, cover, v3, l3, n, 90, f.r as f64 / 1.2, 0.0));
                    let w = veg_view(veg_surface_cover(cover, n.z), f, v3, l3, n, UP);
                    let got = [w.gv, w.kg, w.kc_dir, w.crown_lit, w.kc_sky, w.shadow()];
                    let want = [s.gv, s.kg, s.kc_dir, s.crown_lit, s.kc_sky, 1.0 - s.kg - s.crown_lit];
                    for i in 0..6 {
                        let e = (got[i] - want[i] as f32).abs();
                        sum[i] += e;
                        if e > worst[i].0 {
                            worst[i] = (e, format!("{name} cover {cover} slope {slope} view {v:?} sun {l:?}: {:.3} for {:.3}", got[i], want[i]));
                        }
                    }
                    // what trees_conifer.stand uses: the mean of a whole lit sphere
                    let xi = v3.dot(l3).clamp(-1.0, 1.0).acos();
                    let ball = (1.0 - w.gv) * 2.0 / 3.0 * (xi.sin() + (std::f32::consts::PI - xi) * xi.cos()) / std::f32::consts::PI;
                    sphere += (ball - s.kc_dir as f32).abs();
                    cases += 1.0;
                }
            }
        }
    }
    for i in 0..6 {
        eprintln!("{:16} mean error {:.4}, worst {:.3} ({})", names[i], sum[i] / cases, worst[i].0, worst[i].1);
    }
    eprintln!("crown sun by a whole sphere without shadows between crowns: mean error {:.4}", sphere / cases);
    let limit = [(0.012, 0.05), (0.012, 0.05), (0.025, 0.08), (0.03, 0.16), (0.04, 0.12), (0.03, 0.16)];
    for i in 0..6 {
        assert!(sum[i] / cases < limit[i].0 && worst[i].0 < limit[i].1, "{}: mean {} worst {:?}", names[i], sum[i] / cases, worst[i]);
    }
    assert!(sphere / cases > 3.0 * sum[2] / cases);
}

#[test]
fn filtered_contrast_matches_ray_traced_crowns() {
    let (mut sum, mut cases) = (0.0f32, 0.0f32);
    for f in [OAK, SPRUCE] {
        for cover in [0.2f32, 0.6] {
            for (v, l) in [LOOKS[0], LOOKS[2], LOOKS[4], LOOKS[6]] {
                let (n, v3, l3) = on_slope(0.0, v, l);
                let side = 256usize;
                let px = f.r as f64 / 4.0;
                let im = trace(f, cover, v3, l3, n, side, px, 0.25);
                let lum: Vec<f64> = (0..side * side).map(|i| match im.kind[i] { 0 => 0.2, 1 => 0.03, 2 => 0.1 * im.cosl[i] as f64 + 0.015, _ => 0.012 }).collect();
                let sd = |k: usize| {
                    let m = side / k;
                    let blocks: Vec<f64> = (0..m * m).map(|b| (0..k * k).map(|i| lum[(b / m * k + i / k) * side + b % m * k + i % k]).sum::<f64>() / (k * k) as f64).collect();
                    let mean = blocks.iter().sum::<f64>() / blocks.len() as f64;
                    (blocks.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / blocks.len() as f64).sqrt()
                };
                let w = veg_view(cover, f, v3, l3, n, UP);
                for k in [4usize, 8, 16] {
                    let want = (sd(k) / sd(1)) as f32;
                    let got = veg_keep(w.area, k as f32 * px as f32);
                    eprintln!("r {} b {} cover {cover} view {v:?} sun {l:?} pixel {:.1} m: {got:.3} for {want:.3}", f.r, f.b, k as f64 * px);
                    sum += (got - want).abs();
                    cases += 1.0;
                }
            }
        }
    }
    eprintln!("mean error {:.3}", sum / cases);
    assert!(sum / cases < 0.08, "{}", sum / cases);
}

fn forest() -> VegMatter {
    VegMatter { ground: Vec3::ZERO, crown: Vec3::new(0.030, 0.036, 0.016), leaf: Vec3::new(0.010, 0.013, 0.001) }
}

#[test]
fn satellite_shadow_is_counted_once() {
    // The albedo already holds the noon shadows. Seen again from above at noon, the stand must
    // return that albedo, not a darker one, whatever the cover.
    let cos_sun = 17.3f32.to_radians().cos();
    let l = Vec3::new((1.0 - cos_sun * cos_sun).sqrt(), 0.0, cos_sun);
    for f in [OAK, SPRUCE] {
        for cover in [0.05f32, 0.3, 0.6, 0.85] {
            for occ in [0.4f32, 1.0] {
                for alb in [Vec3::new(0.026, 0.025, 0.015), Vec3::new(0.099, 0.075, 0.043)] {
                    let w = veg_view(cover, f, UP, l, UP, UP);
                    let m = veg_unshadow(alb, forest(), &w, cos_sun, occ, 0.01, 0.6);
                    let lt = veg_ref_light(cos_sun);
                    let p = veg_pixel(&w, &veg_terms(&w, lt, l, UP, UP, alb), &m);
                    let open = veg_open_light(lt, l, UP, UP);
                    let got = p.mean * occ + m.ground * open * (1.0 - occ);
                    assert!((got / alb - Vec3::ONE).abs().max_element() < 1e-4, "{got} for {alb}");
                    // and multiplying shadow onto the page instead would darken it by this much
                    assert!(w.shadow() > 0.0);
                    // the parts put the mean back together
                    let sum = p.lit * p.share + p.shade * (1.0 - p.share);
                    assert!((sum - p.mean).abs().max_element() < 1e-5 * p.mean.max_element().max(1.0));
                }
            }
        }
    }
}

#[test]
fn texture_keeps_the_mean_and_the_contrast() {
    // unit normal deviates by quantile
    let n = 4001;
    let z: Vec<f32> = (0..n).map(|i| ((2.0 * (i as f32 + 0.5) / n as f32 - 1.0).atanh()) / 0.851).collect();
    for share in [0.1f32, 0.35, 0.5, 0.8] {
        for keep in [0.0f32, 0.2, 0.5, 0.9] {
            let p: Vec<f32> = z.iter().map(|z| veg_lit_share(share, keep, *z)).collect();
            let mean = p.iter().sum::<f32>() / n as f32;
            let sd = (p.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / n as f32).sqrt();
            let want = keep * (share * (1.0 - share)).sqrt();
            assert!((mean - share).abs() < 0.012, "share {share} keep {keep}: mean {mean}");
            assert!((sd - want).abs() < 0.03, "share {share} keep {keep}: sd {sd} for {want}");
        }
    }
    // octaves of 2 px and longer add up to what survives a 1 px filter
    for area in [0.02f32, 1.5, 12.0] {
        for foot in [0.1f32, 0.65, 3.2] {
            let v: f32 = (0..40).map(|o| veg_octave(area, 2.0 * foot * 2f32.powi(o)).powi(2)).sum();
            assert!((v.sqrt() - veg_keep(area, foot)).abs() < 1e-3, "{} {}", v.sqrt(), veg_keep(area, foot));
        }
    }
}

#[test]
fn skyline_matches_crowns_on_a_ridge() {
    let mut rng = crowns::Rng(99);
    let bend = 80.0f64;
    for (f, cover) in [(SPRUCE, 0.3f32), (OAK, 0.6)] {
        let (r, b, hc) = (f.r as f64, f.b as f64, f.hc as f64);
        let lam = -(1.0 - cover as f64).ln() / (std::f64::consts::PI * r * r);
        let reach = (2.0 * bend * (hc + b)).sqrt() + 1.0;
        let width = 3000.0;
        let list: Vec<(f64, f64)> = (0..(lam * width * 2.0 * reach) as usize).map(|_| (rng.f() * width, (rng.f() * 2.0 - 1.0) * reach)).collect();
        for z in [0.3f64, 0.75, 0.85, 0.92, 0.97] {
            let h = z * (hc + b);
            let rays = 1500;
            let hit = (0..rays).filter(|i| {
                let x = (*i as f64 + 0.5) / rays as f64 * width;
                list.iter().any(|(cx, s)| {
                    let k = (h + s * s / (2.0 * bend) - hc) / b;
                    k.abs() < 1.0 && (x - cx).abs() < r * (1.0 - k * k).sqrt()
                })
            }).count() as f32 / rays as f32;
            let got = veg_skyline(cover, f, h as f32, bend as f32);
            eprintln!("skyline cover {cover} height {h:.1} m: {got:.3} for {hit:.3}");
            assert!((got - hit).abs() < 0.07, "{got} for {hit}");
        }
        assert_eq!(veg_skyline(cover, f, f.hc + f.b + 0.1, bend as f32), 0.0);
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Case {
    form: [f32; 4],
    v: [f32; 4],
    l: [f32; 4],
    n: [f32; 4],
}

/// Needs a GPU: run under `tools/gpu-lock --shared`. `STW_SKIP_GPU=1` skips it.
#[test]
fn gpu_matches_cpu() {
    if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
        eprintln!("STW_SKIP_GPU=1: GPU parity test skipped");
        return;
    }
    let mut rng = crowns::Rng(5);
    let mut u = |a: f32, b: f32| a + (b - a) * rng.f() as f32;
    let mut cases = Vec::new();
    while cases.len() < 4096 {
        let n = dir(u(0.0, 45.0), u(0.0, 360.0));
        let (v, l) = (dir(u(0.0, 120.0), u(0.0, 360.0)), dir(u(0.0, 85.0), u(0.0, 360.0)));
        let f = [OAK, SPRUCE, TUFT][cases.len() % 3];
        if v.dot(n) > 0.03 {
            cases.push(Case { form: [f.r, f.b, f.hc, u(0.0, 0.95)], v: v.extend(u(0.0, 0.95)).into(), l: l.extend(u(-2.0, 2.0)).into(), n: n.extend(u(0.0, f.hc + f.b)).into() });
        }
    }
    let gpu = stw_render_core::GpuContext::headless().expect("gpu");
    let got = probe(&gpu, &cases);
    let mut worst = 0.0f32;
    for (c, g) in cases.iter().zip(got.chunks(4)) {
        let f = VegForm { r: c.form[0], b: c.form[1], hc: c.form[2] };
        let xyz = |a: [f32; 4]| Vec3::new(a[0], a[1], a[2]);
        let (v, l, n) = (xyz(c.v), xyz(c.l), xyz(c.n));
        let w = veg_view(c.form[3], f, v, l, n, UP);
        let cs = 0.954f32;
        let at_ref = veg_view(c.form[3], f, UP, Vec3::new((1.0 - cs * cs).sqrt(), 0.0, cs), UP, UP);
        let alb = Vec3::new(0.050, 0.046, 0.025);
        let m = veg_unshadow(alb, forest(), &at_ref, cs, 0.8, 0.01, 0.6);
        let lt = VegLight { sun: Vec3::new(1.0, 0.96, 0.90), sky: Vec3::new(0.10, 0.15, 0.24) };
        let p = veg_pixel(&w, &veg_terms(&w, lt, l, n, UP, alb), &m);
        let want = [
            [w.gv, w.kg, w.dg, w.crown_lit],
            [w.kc_dir, w.kc_tr, w.kc_sky, w.area / (f.r * f.r)],
            [p.mean.x, p.mean.y, p.mean.z, p.share],
            [p.shade.y, veg_lit_share(p.share, c.v[3], c.l[3]), veg_skyline(c.form[3], f, c.n[3], 80.0), 0.0],
        ];
        let have = [g[0], [g[1][0], g[1][1], g[1][2], g[1][3] / (f.r * f.r)], g[2], [g[3][1], g[3][2], g[3][3], 0.0]];
        for (a, b) in want.iter().flatten().zip(have.iter().flatten()) {
            assert!(b.is_finite(), "{:?}", g);
            worst = worst.max((a - b).abs());
        }
    }
    eprintln!("GPU against CPU over 4096 stands: worst difference {worst:e}");
    assert!(worst < 4e-3, "{worst}");
}

fn probe(gpu: &stw_render_core::GpuContext, cases: &[Case]) -> Vec<[f32; 4]> {
    run_probe(gpu, "veg_probe_main", cases, (cases.len() as u32).div_ceil(64), 1)
}

fn run_probe(gpu: &stw_render_core::GpuContext, entry: &str, cases: &[Case], groups: u32, passes: u32) -> Vec<[f32; 4]> {
    use wgpu::BufferUsages as B;
    let dev = &gpu.device;
    let module = gpu.shader_module("veg_probe", stw_materials::VEG_PROBE_SPIRV);
    let pipeline = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("veg_probe"),
        layout: None,
        module: &module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    });
    let size = (cases.len() * 64) as u64;
    let buf = |usage| dev.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
    let (input, out, read) = (buf(B::STORAGE | B::COPY_DST), buf(B::STORAGE | B::COPY_SRC), buf(B::MAP_READ | B::COPY_DST));
    gpu.queue.write_buffer(&input, 0, bytemuck::cast_slice(cases));
    let bind = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: input.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: out.as_entire_binding() }],
    });
    let mut enc = dev.create_command_encoder(&Default::default());
    {
        let mut p = enc.begin_compute_pass(&Default::default());
        p.set_pipeline(&pipeline);
        p.set_bind_group(0, &bind, &[]);
        for _ in 0..passes {
            p.dispatch_workgroups(groups, 1, 1);
        }
    }
    enc.copy_buffer_to_buffer(&out, 0, &read, 0, size);
    gpu.queue.submit([enc.finish()]);
    read.slice(..).map_async(wgpu::MapMode::Read, |_| ());
    let _ = dev.poll(wgpu::PollType::wait_indefinitely());
    bytemuck::cast_slice(&read.slice(..).get_mapped_range().expect("mapped")).to_vec()
}

/// Prints what one `veg_view` per pixel costs at 1920x1080. Not a gate:
/// `cargo test ... -- --ignored gpu_cost --nocapture` under the GPU lock.
#[test]
#[ignore]
fn gpu_cost() {
    let gpu = stw_render_core::GpuContext::headless().expect("gpu");
    let mut rng = crowns::Rng(8);
    let mut u = |a: f32, b: f32| a + (b - a) * rng.f() as f32;
    let cases: Vec<Case> = (0..4096)
        .map(|_| Case { form: [2.0, 6.0, 10.0, u(0.1, 0.9)], v: dir(u(0.0, 85.0), u(0.0, 360.0)).extend(0.5).into(), l: dir(u(10.0, 70.0), 0.0).extend(0.0).into(), n: UP.extend(1.0).into() })
        .collect();
    let time = |evals: f32| {
        let cases: Vec<Case> = cases.iter().map(|c| Case { l: [c.l[0], c.l[1], c.l[2], evals], ..*c }).collect();
        let run = |passes: u32| {
            let t = std::time::Instant::now();
            run_probe(&gpu, "veg_cost_main", &cases, 1920 * 1080 / 64, passes);
            t.elapsed().as_secs_f64() * 1e3
        };
        run(100);
        (0..5).map(|_| (run(210) - run(10)) / 200.0).fold(f64::MAX, f64::min)
    };
    eprintln!("{}: {:.3} ms per 1920x1080 pixels", gpu.adapter_info.name, (time(9.0) - time(1.0)) / 8.0);
}

fn probe(gpu: &stw_render_core::GpuContext, cases: &[Case]) -> Vec<[f32; 4]> {
    run_probe(gpu, "veg_probe_main", cases, (cases.len() as u32).div_ceil(64), 1)
}

fn run_probe(gpu: &stw_render_core::GpuContext, entry: &str, cases: &[Case], groups: u32, passes: u32) -> Vec<[f32; 4]> {
    use wgpu::BufferUsages as B;
    let dev = &gpu.device;
    let module = gpu.shader_module("veg_probe", stw_materials::VEG_PROBE_SPIRV);
    let pipeline = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("veg_probe"),
        layout: None,
        module: &module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    });
    let size = (cases.len() * 64) as u64;
    let buf = |usage| dev.create_buffer(&wgpu::BufferDescriptor { label: None, size, usage, mapped_at_creation: false });
    let (input, out, read) = (buf(B::STORAGE | B::COPY_DST), buf(B::STORAGE | B::COPY_SRC), buf(B::MAP_READ | B::COPY_DST));
    gpu.queue.write_buffer(&input, 0, bytemuck::cast_slice(cases));
    let bind = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: input.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: out.as_entire_binding() }],
    });
    let mut enc = dev.create_command_encoder(&Default::default());
    {
        let mut p = enc.begin_compute_pass(&Default::default());
        p.set_pipeline(&pipeline);
        p.set_bind_group(0, &bind, &[]);
        for _ in 0..passes {
            p.dispatch_workgroups(groups, 1, 1);
        }
    }
    enc.copy_buffer_to_buffer(&out, 0, &read, 0, size);
    gpu.queue.submit([enc.finish()]);
    read.slice(..).map_async(wgpu::MapMode::Read, |_| ());
    let _ = dev.poll(wgpu::PollType::wait_indefinitely());
    bytemuck::cast_slice(&read.slice(..).get_mapped_range().expect("mapped")).to_vec()
}

/// Prints what one 1920x1080 pass of the probe (two `veg_view` and the light sums per pixel)
/// costs. Not a gate: `cargo test ... -- --ignored gpu_cost --nocapture` under the GPU lock.
#[test]
#[ignore]
fn gpu_cost() {
    let gpu = stw_render_core::GpuContext::headless().expect("gpu");
    let mut rng = crowns::Rng(8);
    let mut u = |a: f32, b: f32| a + (b - a) * rng.f() as f32;
    let some: Vec<Case> = (0..4096)
        .map(|_| Case { form: [2.0, 6.0, 10.0, u(0.1, 0.9)], v: dir(u(0.0, 85.0), u(0.0, 360.0)).extend(0.5).into(), l: dir(u(10.0, 70.0), 0.0).extend(0.0).into(), n: UP.extend(1.0).into() })
        .collect();
    let cases: Vec<Case> = some.iter().cycle().take(1920 * 540).copied().collect();
    let time = |n: u32| {
        let t = std::time::Instant::now();
        probe_n(&gpu, &cases, n);
        t.elapsed().as_secs_f64() * 1e3
    };
    time(20);
    let (one, many) = (time(1), time(201));
    eprintln!("{}: {:.3} ms per 1920x1080 pass", gpu.adapter_info.name, 2.0 * (many - one) / 200.0);
}
