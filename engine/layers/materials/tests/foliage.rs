//! `shaders/include/foliage.slang` against its CPU twin, and the twin against the integrals
//! that define it. The Monte Carlo truth is `examples/foliage-truth.rs`.

use std::f32::consts::PI;
use stw_materials::foliage as f;

type C = [f32; 3];
fn dot(a: C, b: C) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn dir(cos: f32, az: f32) -> C {
    let s = (1.0 - cos * cos).max(0.0).sqrt();
    [s * az.cos(), s * az.sin(), cos]
}
/// Mean of `g` over the sphere.
fn sphere(g: impl Fn(C) -> f32) -> f32 {
    let (n, m) = (400, 200);
    let mut s = 0.0f64;
    for i in 0..n {
        for j in 0..m {
            s += g(dir((i as f32 + 0.5) / n as f32 * 2.0 - 1.0, (j as f32 + 0.5) / m as f32 * 2.0 * PI)) as f64;
        }
    }
    (s / (n * m) as f64) as f32
}

const R: C = [0.27, 0.18, 0.6];
const T: C = [0.10, 0.02, 0.4];

/// A cluster sends out what it takes in, first order: mean of 4 x phase over all directions is r + t.
#[test]
fn phase_and_clump_keep_energy() {
    let l = [0.0, 0.0, 1.0];
    for c in 0..3 {
        let w = R[c] + T[c];
        let one = sphere(|v| 4.0 * f::phase(R, T, dot(l, v))[c]);
        assert!((one / w - 1.0).abs() < 0.01, "phase {one} {w}");
        for p in [0.2, 0.35, 0.46] {
            let ww = std::array::from_fn(|i| R[i] + T[i]);
            let shoot = sphere(|v| 4.0 * f::phase(R, T, dot(l, v))[c] * f::clump_one(ww, p, dot(l, v))[c]);
            let want = w * f::clump(ww, p)[c];
            assert!((shoot / want - 1.0).abs() < 0.09 && shoot < 1.005, "p {p}: shoot {shoot} {want}");
        }
    }
    let gloss = sphere(|v| 4.0 * f::phase_gloss(dot(l, v)));
    let fresnel = 0.04 + 0.96 / 21.0; // cosine mean of Schlick
    assert!((gloss / fresnel - 1.0).abs() < 0.01, "{gloss} {fresnel}");
}

/// The gloss of a needle sends out the Fresnel share of what hits it, no more.
#[test]
fn fibre_gloss_keeps_energy() {
    let axis = [0.0, 0.0, 1.0];
    for tilt in [0.0f32, 0.4, 0.8] {
        let l = dir(tilt, 0.0);
        // power out per length over power in: mean radiance x projected width (sin) over the sphere
        let out = 4.0 * sphere(|v| f::fibre_gloss(axis, l, v, 0.15) * (1.0 - v[2] * v[2]).sqrt());
        let share = out / (1.0 - tilt * tilt).sqrt();
        assert!(share > 0.04 && share < 0.13, "tilt {tilt}: {share}");
    }
}

/// One leaf never sends out more than it receives.
#[test]
fn leaf_keeps_energy() {
    let n = [0.0, 0.0, 1.0];
    for cos in [0.1f32, 0.3, 0.6, 1.0] {
        let l = dir(cos, 0.0);
        let back = [-l[0], -l[1], -l[2]];
        for a in [0.15, 0.3, 0.5] {
            let up = sphere(|v| if v[2] > 0.0 { 4.0 * v[2] * f::leaf(n, l, v, [0.5; 3], [0.46; 3], a)[0] } else { 0.0 });
            let through = sphere(|v| if v[2] > 0.0 { 4.0 * v[2] * f::leaf(n, back, v, [0.5; 3], [0.46; 3], a)[0] } else { 0.0 });
            let share = (up + through) / cos;
            assert!(share < 1.01 && share > 0.85, "cos {cos} a {a}: {share}");
        }
    }
}

/// Nor does a sunlit canopy, hot spot included, up to the brightest leaves there are.
#[test]
fn canopy_keeps_energy() {
    for m0 in [0.2, 0.6, 1.0] {
        let l = dir(m0, 0.0);
        for (r, t) in [(0.12, 0.08), (0.45, 0.25), (0.5, 0.46)] {
            let albedo = sphere(|v| {
                if v[2] <= 0.0 {
                    return 0.0;
                }
                let x = dot(l, v);
                let m = v[2].max(0.02);
                4.0 * v[2] * f::canopy_sun(f::phase([r; 3], [t; 3], x), [r + t; 3], m0, m, f::hot(m0, m, x, 0.3))[0]
            }) / m0;
            eprintln!("sun cosine {m0}, leaf albedo {:.2}: canopy {albedo:.3}", r + t);
            assert!(albedo < 1.0 && albedo < r + t, "{albedo}");
        }
    }
}

/// A canopy of leaves that absorb nothing returns all of the sky's light.
#[test]
fn white_canopy_under_the_sky() {
    for m in [0.05, 0.3, 1.0] {
        let k = f::canopy_sky([0.5; 3], [0.5; 3], m, 0.0, 0.0)[0];
        assert!((k - 1.0).abs() < 1e-3, "{k}");
    }
}

/// The fill changes smoothly with the sun's height, also where the sun's ray and the scattered light
/// fade equally fast (there it went to zero and below, one colour at a time).
#[test]
fn fill_sun_has_no_dark_band() {
    let w: C = [0.13, 0.45, 0.7];
    for tau in [0.3, 1.0, 3.0] {
        let at = |m0: f32| f::fill_sun(w, tau, tau / m0);
        for i in 0..4500 {
            let m0 = 0.5 + i as f32 * 1e-4;
            let (a, b) = (at(m0), at(m0 + 1e-3));
            for c in 0..3 {
                assert!(a[c] > 0.0 && (a[c] / b[c] - 1.0).abs() < 0.05, "w {} tau {tau} sun cosine {m0}: {} then {}", w[c], a[c], b[c]);
            }
        }
    }
}

/// Resolved leaves and the closed form are one model: the light at each depth, summed over
/// what the eye sees of that depth, is the canopy's.
#[test]
fn depth_sums_to_canopy() {
    let w: C = [0.13, 0.45, 0.9];
    for m0 in [0.2, 0.5, 0.95] {
        for m in [0.15, 0.6, 1.0] {
            let far = f::canopy_sun([0.0; 3], w, m0, m, 0.0);
            let mut sum = [0.0f64; 3];
            let d = 0.002;
            for i in 0..10_000 {
                let tau = (i as f32 + 0.5) * d;
                let j = f::fill_sun(w, tau, tau / m0);
                for c in 0..3 {
                    sum[c] += (w[c] * j[c] * (-tau / m).exp() * d / m) as f64;
                }
            }
            for c in 0..3 {
                assert!((sum[c] as f32 / far[c] - 1.0).abs() < 0.03, "m0 {m0} m {m} w {}: {} {}", w[c], sum[c], far[c]);
            }
        }
    }
}

/// Every pair of shares survives the alpha of an Rgba16Float target (10 mantissa bits).
#[test]
fn shares_survive_a_half_float() {
    for i in 0..=100 {
        for j in 0..=100 - i {
            let (s, b) = (i as f32 / 100.0, j as f32 / 100.0);
            let a = f::shares(s, b);
            assert!((4.0..8.0).contains(&a) && (a * 256.0).fract() == 0.0, "{a}");
            let [s1, b1] = f::shares_of(a);
            assert!((s1 - s).abs() <= 0.5 / 31.0 + 1e-6 && (b1 - b).abs() <= 0.5 / 31.0 + 1e-6, "{s} {b}: {s1} {b1}");
        }
    }
}

#[test]
fn gpu_matches_cpu_twin() {
    if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
        eprintln!("skipped: STW_SKIP_GPU=1");
        return;
    }
    let gpu = stw_render_core::GpuContext::headless().expect("gpu");
    let count = 4096usize;
    let mut input: Vec<[[f32; 4]; 5]> = Vec::new();
    for i in 0..count as u32 {
        let h: Vec<f32> = (0..4).flat_map(|k| stw_procgen_core::pcg4d([i, k, 7, 3])).map(|u| (u >> 8) as f32 / 16_777_216.0).collect();
        let unit = |a: f32, b: f32, lo: f32| dir(lo + (1.0 - lo) * a, 2.0 * PI * b);
        let (n, l, v) = (unit(h[0], h[1], -1.0), unit(h[2], h[3], 0.03), unit(h[4], h[5], 0.03));
        let r = [0.5 * h[6], 0.5 * h[7], 0.5 * h[8]];
        let t = [0.45 * h[9], 0.45 * h[10], 0.45 * h[11]];
        input.push([
            [n[0], n[1], n[2], 0.5 * h[12]],
            [l[0], l[1], l[2], 0.01 + 0.5 * h[13]],
            [v[0], v[1], v[2], h[14]],
            [r[0], r[1], r[2], 3.0 * h[15]],
            [t[0], t[1], t[2], 5.0 * h[1]],
        ]);
    }
    let out = gpu_probe(&gpu, &input);
    let mut worst = [0.0f32; 8];
    for (q, g) in input.iter().zip(out.chunks_exact(8)) {
        let c = cpu_probe(q);
        for k in 0..8 {
            for j in 0..4 {
                worst[k] = worst[k].max((c[k][j] - g[k][j]).abs() / (0.05 + c[k][j].abs()));
            }
        }
    }
    eprintln!("largest difference by output row: {worst:?}");
    assert!(worst.iter().all(|w| *w < 2e-3), "{worst:?}");
}

fn cpu_probe(q: &[[f32; 4]; 5]) -> [[f32; 4]; 8] {
    let xyz = |a: [f32; 4]| [a[0], a[1], a[2]];
    let (n, l, v, r, t) = (xyz(q[0]), xyz(q[1]), xyz(q[2]), xyz(q[3]), xyz(q[4]));
    let (p, kappa, erect, tau, ts) = (q[0][3], q[1][3], q[2][3], q[3][3], q[4][3]);
    let x = dot(l, v);
    let w: C = std::array::from_fn(|i| r[i] + t[i]);
    let (m0, m) = (f::mu_leaf(l[2], erect), f::mu_leaf(v[2], erect));
    let hot = f::hot(m0, m, x, kappa);
    let nf = if dot(n, v) < 0.0 { n.map(|c| -c) } else { n };
    let one = f::lean(f::phase(r, t, x), f::fibre_body([0.0, 0.0, 1.0], l, v, r, t), erect);
    let a = |c: C, w: f32| [c[0], c[1], c[2], w];
    let (far, sky) = (f::canopy_sun(one, w, m0, m, hot), f::canopy_sky(r, t, m, erect, p));
    [
        a(f::leaf(nf, l, v, r, t, 0.3), f::phase_gloss(x)),
        a(one, hot),
        a(f::fibre_body(n, l, v, r, t), f::fibre_gloss(n, l, v, 0.3)),
        a(f::clump_one(w, p, x), f::sun_seen(ts, tau, hot)),
        a(f::clump_fill(w, p), f::crown_mu(n[2], 1.0 + ts)),
        a(f::fill_sun(w, tau, ts), m0),
        a(f::sky(r, t, nf[2], tau, p), m),
        a(std::array::from_fn(|i| far[i] + sky[i]), f::shares_of(f::shares(p, 1.0 - p))[1]),
    ]
}

fn gpu_probe(gpu: &stw_render_core::GpuContext, input: &[[[f32; 4]; 5]]) -> Vec<[f32; 4]> {
    use wgpu::BufferUsages as B;
    let dev = &gpu.device;
    let module = gpu.shader_module("foliage.probe", stw_materials::FOLIAGE_PROBE_SPIRV);
    let pipeline = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("foliage.probe"),
        layout: None,
        module: &module,
        entry_point: Some("probe_main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let buffer = |size: usize, usage| dev.create_buffer(&wgpu::BufferDescriptor { label: Some("foliage.probe"), size: size as u64, usage, mapped_at_creation: false });
    let size = input.len() * 8 * 16;
    let (src, dst, read) = (buffer(input.len() * 80, B::STORAGE | B::COPY_DST), buffer(size, B::STORAGE | B::COPY_SRC), buffer(size, B::MAP_READ | B::COPY_DST));
    gpu.queue.write_buffer(&src, 0, bytemuck::cast_slice(input));
    let bind = dev.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: src.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: dst.as_entire_binding() }],
    });
    let mut enc = dev.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_compute_pass(&Default::default());
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &bind, &[]);
        pass.dispatch_workgroups((input.len() as u32).div_ceil(64), 1, 1);
    }
    enc.copy_buffer_to_buffer(&dst, 0, &read, 0, size as u64);
    gpu.queue.submit([enc.finish()]);
    read.slice(..).map_async(wgpu::MapMode::Read, |_| ());
    let _ = dev.poll(wgpu::PollType::wait_indefinitely());
    bytemuck::cast_slice(&read.slice(..).get_mapped_range().expect("mapped")).to_vec()
}
