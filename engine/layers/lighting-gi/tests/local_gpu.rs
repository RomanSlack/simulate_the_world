//! `lighting.local` against a Monte Carlo of the same analytic scene (ADR 0115): sky
//! visibility and one coloured bounce in a gully, and on the ground around a ball.
//! Needs a Vulkan device; `STW_SKIP_GPU=1` skips it.

use glam::{Mat4, Vec3};
use stw_lighting_gi::local::{LocalLight, LocalUniform};
use stw_lighting_gi::resources::COLOR_HDR;
use stw_procgen_core::seed::pcg4d;
use stw_render_core::vis::VIS_DEPTH;
use stw_render_core::{FrameGraph, GpuContext, ResourceId};

const W: u32 = 480;
const H: u32 = 270;
const NORMAL: ResourceId = ResourceId::Shared("test.normal");

/// Distance, normal and radiance of what a ray from `o` along `d` hits.
type Scene = fn(Vec3, Vec3) -> Option<(f32, Vec3, Vec3)>;

fn plane(o: Vec3, d: Vec3, n: Vec3, c: f32) -> Option<f32> {
    let t = (c - n.dot(o)) / n.dot(d);
    (t > 1e-3).then_some(t)
}

const RED: Vec3 = Vec3::new(0.6, 0.3, 0.1);
const GREY: Vec3 = Vec3::new(0.1, 0.1, 0.1);

/// Walls at 45 degrees down to y = -3, level ground above; the left wall is lit.
fn gully(o: Vec3, d: Vec3) -> Option<(f32, Vec3, Vec3)> {
    let s = std::f32::consts::FRAC_1_SQRT_2;
    let hits = [
        (Vec3::new(s, s, 0.0), -3.0 * s, RED, -1.0),
        (Vec3::new(-s, s, 0.0), -3.0 * s, GREY, 1.0),
        (Vec3::Y, 0.0, GREY, 0.0),
    ];
    hits.into_iter()
        .filter_map(|(n, c, l, side)| {
            let t = plane(o, d, n, c)?;
            let x = (o + d * t).x;
            let inside = if side == 0.0 { x.abs() >= 3.0 } else { x * side >= 0.0 && x.abs() < 3.0 };
            (inside && n.dot(d) < 0.0).then_some((t, n, l))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

/// A lit ball of radius 0.5 m on level ground at y = -1.
fn ball(o: Vec3, d: Vec3) -> Option<(f32, Vec3, Vec3)> {
    let c = Vec3::new(0.0, -0.5, -4.0);
    let b = (o - c).dot(d);
    let q = b * b - (o - c).length_squared() + 0.25;
    let near = -b - q.max(0.0).sqrt();
    if q > 0.0 && near > 1e-3 {
        return Some((near, (o + d * near - c) * 2.0, RED));
    }
    plane(o, d, Vec3::Y, -1.0).map(|t| (t, Vec3::Y, GREY))
}

/// One flat leaf, tilted towards the camera, in open sky.
fn leaf(o: Vec3, d: Vec3) -> Option<(f32, Vec3, Vec3)> {
    let (c, n) = (Vec3::new(0.0, 0.0, -0.6), Vec3::new(0.0, 0.3, 1.0).normalize());
    let t = plane(o, d, n, n.dot(c))?;
    ((o + d * t - c).length() < 0.15).then_some((t, n, RED))
}

fn truth(scene: Scene, p: Vec3, n: Vec3, seed: u32) -> (f32, Vec3) {
    let (mut vis, mut bounce) = (0.0, Vec3::ZERO);
    let t = n.any_orthonormal_vector();
    let b = n.cross(t);
    const N: u32 = 1024;
    for i in 0..N {
        let h = pcg4d([i, seed, 5, 9]);
        let (u, a) = ((h[0] >> 8) as f32 / 16_777_216.0, (h[1] >> 8) as f32 / 16_777_216.0 * std::f32::consts::TAU);
        let d = t * (u.sqrt() * a.cos()) + b * (u.sqrt() * a.sin()) + n * (1.0 - u).sqrt();
        match scene(p + n * 1e-3, d) {
            Some((_, _, l)) => bounce += l,
            None => vis += 1.0,
        }
    }
    (vis / N as f32, bounce / N as f32)
}

/// Mean and mean absolute error of the pass's factor against the truth, over a pixel grid.
fn compare(gpu: &GpuContext, scene: Scene, alpha: f32, eye: Vec3, look: Vec3, thick: f32, want: fn(Vec3, Vec3) -> bool) -> (Vec3, Vec3, f32) {
    use wgpu::TextureUsages as U;
    let vp = Mat4::perspective_infinite_reverse_rh(1.0, W as f32 / H as f32, 0.05) * Mat4::look_at_rh(Vec3::ZERO, look - eye, Vec3::Y);
    let inv = vp.inverse();
    let n = (W * H) as usize;
    let (mut depth, mut normal, mut color) = (vec![0f32; n], vec![[0f32; 4]; n], vec![[0f32; 4]; n]);
    let mut pts = vec![None; n];
    for y in 0..H {
        for x in 0..W {
            let ndc = Vec3::new((x as f32 + 0.5) / W as f32 * 2.0 - 1.0, 1.0 - (y as f32 + 0.5) / H as f32 * 2.0, 1.0);
            let d = inv.project_point3(ndc).normalize();
            let i = (y * W + x) as usize;
            if let Some((t, nn, l)) = scene(eye, d) {
                let c = vp * (d * t).extend(1.0);
                depth[i] = c.z / c.w;
                normal[i] = (nn * 0.5 + 0.5).extend(1.0).to_array();
                color[i] = l.extend(alpha).to_array();
                pts[i] = Some((eye + d * t, nn));
            }
        }
    }
    let mut g = FrameGraph::new(gpu, 4);
    let tex = |format, usage| {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    let put = |t: &wgpu::Texture, data: &[u8], px: u32| {
        gpu.queue.write_texture(
            t.as_image_copy(),
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * px), rows_per_image: Some(H) },
            t.size(),
        );
    };
    let zt = tex(wgpu::TextureFormat::R32Float, U::TEXTURE_BINDING | U::COPY_DST);
    put(&zt, bytemuck::cast_slice(&depth), 4);
    let nt = tex(wgpu::TextureFormat::Rgba32Float, U::TEXTURE_BINDING | U::COPY_DST);
    put(&nt, bytemuck::cast_slice(&normal), 16);
    let half: Vec<u16> = color.iter().flatten().map(|v| half_bits(*v)).collect();
    let ct = tex(wgpu::TextureFormat::Rgba16Float, U::TEXTURE_BINDING | U::COPY_DST | U::COPY_SRC | U::RENDER_ATTACHMENT);
    g.import_texture(VIS_DEPTH, zt);
    g.import_texture(NORMAL, nt);
    g.import_texture(COLOR_HDR, ct.clone());
    let pass = LocalLight::new(gpu, NORMAL, W, H);
    let params = pass.params.clone();
    g.add_pass(Box::new(pass));
    g.compile(gpu).unwrap();
    let mut sum = vec![Vec3::ZERO; n];
    const FRAMES: u32 = 32;
    for f in 0..FRAMES {
        put(&ct, bytemuck::cast_slice(&half), 8);
        let u = LocalUniform {
            inv_view_proj: inv.to_cols_array_2d(),
            sky: [1.0; 4],
            camera: [0.0, 6.0e6, 0.0, 2.0 * 0.5f32.tan() / H as f32],
            radius: [10.0, 0.25, 40.0, 400.0],
            thick: [thick, 0.012, 0.0, 1.0],
            size: [W, H, f, 24],
        };
        gpu.queue.write_buffer(&params, 0, bytemuck::bytes_of(&u));
        g.run_frame(gpu).unwrap();
        for (s, (o, i)) in sum.iter_mut().zip(read(gpu, &ct).iter().zip(&color)) {
            for c in 0..3 {
                s[c] += o[c] / i[c].max(1e-6) / FRAMES as f32;
            }
        }
    }
    let (mut a, mut b, mut err, mut m) = (Vec3::ZERO, Vec3::ZERO, 0.0, 0.0);
    for y in (6..H).step_by(12) {
        for x in (6..W).step_by(12) {
            let i = (y * W + x) as usize;
            if let Some((p, nn)) = pts[i]
                && want(p, nn)
            {
                let (v, l) = truth(scene, p, nn, i as u32);
                let t = Vec3::splat(v) + l;
                a += sum[i];
                b += t;
                err += (sum[i] - t).abs().element_sum() / 3.0;
                m += 1.0;
            }
        }
    }
    (a / m, b / m, err / m)
}

fn half_bits(v: f32) -> u16 {
    // Test values are 0 or normal halves.
    if v == 0.0 {
        return 0;
    }
    let b = v.to_bits();
    ((((b >> 23) & 255) as i32 - 112) as u16) << 10 | ((b >> 13) & 1023) as u16
}

fn read(gpu: &GpuContext, t: &wgpu::Texture) -> Vec<[f32; 3]> {
    let row = (W * 8).next_multiple_of(256);
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (row * H) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut e = gpu.device.create_command_encoder(&Default::default());
    e.copy_texture_to_buffer(
        t.as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(H) } },
        t.size(),
    );
    gpu.queue.submit([e.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buf.slice(..).get_mapped_range().expect("mapped");
    let f = |b: &[u8]| {
        let h = u16::from_le_bytes([b[0], b[1]]) as u32;
        if h & 0x7c00 == 0 { 0.0 } else { f32::from_bits(((h & 0x7fff) << 13) + (112 << 23)) }
    };
    (0..H).flat_map(|y| (0..W).map(move |x| (y * row + x * 8) as usize)).map(|o| [f(&data[o..]), f(&data[o + 2..]), f(&data[o + 4..])]).collect()
}

#[test]
fn matches_monte_carlo_where_the_scene_is_visible() {
    if std::env::var_os("STW_SKIP_GPU").is_some() {
        // Not eprintln: the test harness hides that when a test passes.
        let _ = std::io::Write::write_all(&mut std::io::stderr(), b"skipped, not tested: STW_SKIP_GPU=1 (matches_monte_carlo_where_the_scene_is_visible)\n");
        return;
    }
    let gpu = GpuContext::headless().expect("reference device");
    // Down the gully: the walls (z range where both are on screen).
    let (a, b, e) = compare(&gpu, gully, 1.0, Vec3::new(0.0, 6.0, 4.0), Vec3::new(0.0, -2.0, -4.0), 50.0, |p, _| p.y < -0.3 && p.z.abs() < 5.0);
    eprintln!("gully: pass {a:.3} truth {b:.3} mean abs error {e:.3}");
    let (c, d, f) = compare(&gpu, ball, 1.0, Vec3::ZERO, Vec3::new(0.0, -0.8, -4.0), 0.8, |p, n| {
        n.y > 0.999 && (p - Vec3::new(0.0, -1.0, -4.0)).length() < 1.2 && p.y < -0.99
    });
    eprintln!("ball:  pass {c:.3} truth {d:.3} mean abs error {f:.3}");
    assert!(e < 0.05, "gully error {e}");
    assert!(f < 0.08, "ball error {f}");
}

/// A leaf is lit from both sides: with nothing else around, it must not shade itself.
#[test]
fn a_leaf_does_not_shade_itself() {
    if std::env::var_os("STW_SKIP_GPU").is_some() {
        // Not eprintln: the test harness hides that when a test passes.
        let _ = std::io::Write::write_all(&mut std::io::stderr(), b"skipped, not tested: STW_SKIP_GPU=1 (a_leaf_does_not_shade_itself)\n");
        return;
    }
    let gpu = GpuContext::headless().expect("reference device");
    let (a, _, _) = compare(&gpu, leaf, 3.0, Vec3::ZERO, Vec3::NEG_Z, 0.25, |p, _| (p - Vec3::new(0.0, 0.0, -0.6)).length() < 0.12);
    eprintln!("leaf:  pass {a:.3}, open sky is 1");
    assert!((a - 1.0).abs().max_element() < 0.05, "leaf factor {a}");
}
