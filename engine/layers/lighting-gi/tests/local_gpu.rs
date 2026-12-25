//! `lighting.local` against a Monte Carlo of the same analytic scene (ADR 0115): sky
//! visibility and one coloured bounce in a gully, and on the ground around a ball.
//! Needs a Vulkan device; `STW_SKIP_GPU=1` skips it.

use glam::{Mat4, Vec3};
use stw_lighting_gi::local::{LocalLight, LocalUniform};
use stw_lighting_gi::resources::COLOR_HDR;
use stw_procgen_core::seed::pcg4d;
use stw_render_core::vis::VIS_DEPTH;
use stw_render_core::{FrameGraph, GpuContext, ResourceId};

#[allow(dead_code)]
#[path = "../examples/canopy-ref.rs"]
mod canopy;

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

/// The pass's factor per pixel, mean of 32 frames.
fn run(gpu: &GpuContext, mut u: LocalUniform, depth: &[f32], normal: &[[f32; 4]], color: &[[f32; 4]]) -> Vec<Vec3> {
    use wgpu::TextureUsages as U;
    let [w, h, ..] = u.size;
    let mut g = FrameGraph::new(gpu, 4);
    let tex = |format, usage| {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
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
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * px), rows_per_image: Some(h) },
            t.size(),
        );
    };
    let zt = tex(wgpu::TextureFormat::R32Float, U::TEXTURE_BINDING | U::COPY_DST);
    put(&zt, bytemuck::cast_slice(depth), 4);
    let nt = tex(wgpu::TextureFormat::Rgba32Float, U::TEXTURE_BINDING | U::COPY_DST);
    put(&nt, bytemuck::cast_slice(normal), 16);
    let half: Vec<u16> = color.iter().flatten().map(|v| half_bits(*v)).collect();
    let ct = tex(wgpu::TextureFormat::Rgba16Float, U::TEXTURE_BINDING | U::COPY_DST | U::COPY_SRC | U::RENDER_ATTACHMENT);
    g.import_texture(VIS_DEPTH, zt);
    g.import_texture(NORMAL, nt);
    g.import_texture(COLOR_HDR, ct.clone());
    let pass = LocalLight::new(gpu, NORMAL, w, h);
    let params = pass.params.clone();
    g.add_pass(Box::new(pass));
    g.compile(gpu).unwrap();
    let mut sum = vec![Vec3::ZERO; color.len()];
    const FRAMES: u32 = 32;
    for f in 0..FRAMES {
        put(&ct, bytemuck::cast_slice(&half), 8);
        u.size[2] = f;
        gpu.queue.write_buffer(&params, 0, bytemuck::bytes_of(&u));
        g.run_frame(gpu).unwrap();
        for (s, (o, i)) in sum.iter_mut().zip(read(gpu, &ct, w, h).iter().zip(color)) {
            for c in 0..3 {
                s[c] += o[c] / i[c].max(1e-6) / FRAMES as f32;
            }
        }
    }
    sum
}

/// Mean and mean absolute error of the pass's factor against the truth, over a pixel grid.
fn compare(gpu: &GpuContext, scene: Scene, alpha: f32, eye: Vec3, look: Vec3, thick: f32, want: fn(Vec3, Vec3) -> bool) -> (Vec3, Vec3, f32) {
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
    let u = LocalUniform {
        inv_view_proj: inv.to_cols_array_2d(),
        sky: [1.0; 4],
        camera: [0.0, 6.0e6, 0.0, 2.0 * 0.5f32.tan() / H as f32],
        radius: [10.0, 0.25, 40.0, 400.0],
        thick: [thick, 0.012, 0.0, 1.0],
        size: [W, H, 0, 24],
    };
    let sum = run(gpu, u, &depth, &normal, &color);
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

fn read(gpu: &GpuContext, t: &wgpu::Texture, w: u32, h: u32) -> Vec<[f32; 3]> {
    let row = (w * 8).next_multiple_of(256);
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (row * h) as u64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut e = gpu.device.create_command_encoder(&Default::default());
    e.copy_texture_to_buffer(
        t.as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
        t.size(),
    );
    gpu.queue.submit([e.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = buf.slice(..).get_mapped_range().expect("mapped");
    let f = |b: &[u8]| {
        let v = u16::from_le_bytes([b[0], b[1]]) as u32;
        if v & 0x7c00 == 0 { 0.0 } else { f32::from_bits(((v & 0x7fff) << 13) + (112 << 23)) }
    };
    (0..h).flat_map(|y| (0..w).map(move |x| (y * row + x * 8) as usize)).map(|o| [f(&data[o..]), f(&data[o + 2..]), f(&data[o + 4..])]).collect()
}

#[test]
fn matches_monte_carlo_where_the_scene_is_visible() {
    if std::env::var_os("STW_SKIP_GPU").is_some() {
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
        return;
    }
    let gpu = GpuContext::headless().expect("reference device");
    let (a, _, _) = compare(&gpu, leaf, 3.0, Vec3::ZERO, Vec3::NEG_Z, 0.25, |p, _| (p - Vec3::new(0.0, 0.0, -0.6)).length() < 0.12);
    eprintln!("leaf:  pass {a:.3}, open sky is 1");
    assert!((a - 1.0).abs().max_element() < 0.05, "leaf factor {a}");
}

/// How much of the light lost inside a stand and beside a trunk the live passes resolve, by
/// distance: `lighting.local` at its live settings and a CPU copy of `lighting.sun`'s contact
/// ray, against rays. The shaders' stand means (foliage_light.slang) and root_sky may only add
/// what is missing. Prints; run with --ignored --nocapture.
#[test]
#[ignore = "measurement, not a check"]
fn resolved_share_by_distance() {
    use rayon::prelude::*;
    let gpu = GpuContext::headless().expect("reference device");
    const S: [u32; 2] = [800, 480];
    const PX: f32 = 1.069e-3; // 60 deg over 1,080 rows
    let straw = Vec3::new(0.36, 0.28, 0.10);
    let soil = Vec3::new(0.22, 0.18, 0.125);
    let open = canopy::Scene::grass(16.0, 60, 0.36, 0.003, 0.06, 11);
    let dense = canopy::Scene::grass(28.0, 90, 0.36, 0.003, 0.06, 11);
    let sky_fit = |h: f32| 1.0 - 0.62 * (1.0 - h).clamp(0.0, 1.0).powf(2.2);
    let stand = |s: &canopy::Scene, o: Vec3, d: Vec3| {
        s.hit_endless(o, d).map(|(t, n, blade)| {
            let h = (o + d * t).z / s.height;
            (t, n, if blade { straw * 0.8 * sky_fit(h) } else { soil * 0.45 }, blade)
        })
    };
    const R: f32 = 0.2;
    let trunk = |o: Vec3, d: Vec3| {
        let (a, b, c) = (d.x * d.x + d.y * d.y, o.x * d.x + o.y * d.y, o.x * o.x + o.y * o.y - R * R);
        let q = b * b - a * c;
        let t = (-b - q.max(0.0).sqrt()) / a.max(1e-9);
        let z = o.z + d.z * t;
        if q > 0.0 && t > 1e-3 && (0.0..6.0).contains(&z) {
            let p = o + d * t;
            return Some((t, Vec3::new(p.x, p.y, 0.0) / R, Vec3::splat(0.04), true));
        }
        (d.z < 0.0).then(|| (-o.z / d.z, Vec3::Z, Vec3::splat(0.1), false))
    };
    type Hit<'a> = Box<dyn Fn(Vec3, Vec3) -> Option<(f32, Vec3, Vec3, bool)> + Sync + 'a>;
    let scenes: [(&str, Hit, f32); 3] =
        [("open", Box::new(|o, d| stand(&open, o, d)), open.height), ("dense", Box::new(|o, d| stand(&dense, o, d)), dense.height), ("trunk", Box::new(trunk), 6.0)];
    println!("scene dist_m bin n | sky: pass truth_vis truth(vis+bounce) fit | sun65: contact blurred truth fit | sun20: ...");
    for (name, scene, height, arm) in scenes.iter().flat_map(|s| [0, 1].map(|a| (s.0, &s.1, s.2, a))) {
        println!("arm {arm}: blade edges taken for ground (0) or for blades (1)");
        for dist in [2.2f32, 4.0, 7.0, 12.0, 25.0, 50.0] {
            let is_trunk = name == "trunk";
            let look = if is_trunk { Vec3::new(0.0, 0.0, 0.0) } else { Vec3::new(1.2, 1.2, 0.1) };
            let eye = look + Vec3::new(0.0, -(dist * dist - 1.7 * 1.7).sqrt(), 1.7);
            const NEAR: f32 = 0.05;
            let fov = 2.0 * (0.5 * PX * S[1] as f32).atan();
            let vp = Mat4::perspective_infinite_reverse_rh(fov, S[0] as f32 / S[1] as f32, NEAR) * Mat4::look_at_rh(Vec3::ZERO, look - eye, Vec3::Z);
            let inv = vp.inverse();
            let ray = |x: f32, y: f32| inv.project_point3(Vec3::new(x / S[0] as f32 * 2.0 - 1.0, 1.0 - y / S[1] as f32 * 2.0, 1.0)).normalize();
            let hits: Vec<_> = (0..S[0] * S[1]).into_par_iter().map(|i| scene(eye, ray((i % S[0]) as f32 + 0.5, (i / S[0]) as f32 + 0.5))).collect();
            let at = |x: i32, y: i32| (y * S[0] as i32 + x) as usize;
            let dir = |i: usize| ray((i as u32 % S[0]) as f32 + 0.5, (i as u32 / S[0]) as f32 + 0.5);
            let depth: Vec<f32> = hits.iter().enumerate().map(|(i, h)| h.map_or(0.0, |h| NEAR / (vp * (dir(i) * h.0).extend(1.0)).w)).collect();
            let normal: Vec<_> = hits.iter().map(|h| h.map_or([0.0; 4], |_| (Vec3::Z * 0.5 + 0.5).extend(1.0).to_array())).collect();
            // Blades are coverage blended and write depth wherever they touch a pixel: 4 x 4 rays.
            let cover: Vec<(f32, f32)> = (0..S[0] * S[1])
                .into_par_iter()
                .map(|i| {
                    let (mut c, mut near) = (0.0, f32::MAX);
                    for k in 0..16u32 {
                        let d = ray((i % S[0]) as f32 + 0.125 + 0.25 * (k % 4) as f32, (i / S[0]) as f32 + 0.125 + 0.25 * (k / 4) as f32);
                        if let Some((t, .., true)) = scene(eye, d) {
                            c += 1.0 / 16.0;
                            near = near.min((vp * (d * t).extend(1.0)).w);
                        }
                    }
                    (c, near)
                })
                .collect();
            let depth: Vec<f32> = depth.iter().zip(&cover).map(|(z, c)| if c.0 > 0.0 { NEAR / c.1 } else { *z }).collect();
            let color: Vec<_> = hits.iter().zip(&cover).map(|(h, c)| h.map_or([0.0; 4], |h| {
                let plant = c.0 > if arm == 0 { 0.5 } else { 0.0 };
                h.2.extend(if plant { 3.0 } else { 1.0 }).to_array()
            })).collect();
            let mut u = LocalUniform::new(S[0], S[1], 0);
            u.inv_view_proj = inv.to_cols_array_2d();
            u.sky = [1.0; 4];
            u.camera = [0.0, 0.0, 6.0e6, PX];
            let pass = run(&gpu, u, &depth, &normal, &color);
            // sun_vis.slang contact_ray at its live settings, sun from the left and a little behind the camera.
            let contact = |i: usize, l: Vec3, seed: u32| {
                let Some((t, n, ..)) = hits[i] else { return 1.0 };
                let p = dir(i) * t;
                let fp = t * PX;
                let n = if n.dot(p) > 0.0 { -n } else { n };
                let back = n.dot(l) < 0.0;
                let m = if back { -n } else { n };
                let rc = (240.0 * fp).min(3.0);
                let steps = (rc / (5.0 * fp)).ceil().min(48.0) as u32;
                let jit = (pcg4d([i as u32, seed, 3, 1])[0] >> 8) as f32 / 16_777_216.0;
                for k in 0..steps {
                    let s = rc / steps as f32 * (k as f32 + jit);
                    let q = p + m * (1.5 * fp) + l * s;
                    let c = vp * q.extend(1.0);
                    let (x, y) = ((c.x / c.w * 0.5 + 0.5) * S[0] as f32, (0.5 - c.y / c.w * 0.5) * S[1] as f32);
                    if c.w <= 0.0 || x < 0.0 || y < 0.0 || x >= S[0] as f32 || y >= S[1] as f32 {
                        break;
                    }
                    let ds = depth[at(x as i32, y as i32)];
                    if ds > 0.0 {
                        let (ws, f) = (NEAR / ds, c.w * PX);
                        let own = back && (m.dot(q * (ws / c.w)) - m.dot(p)).abs() < 2.0 * f + 0.02 + 0.1 * s;
                        if c.w - ws > f && c.w - ws < 0.005 + 0.02 * s + 2.0 * f && !own {
                            return 0.0;
                        }
                    }
                }
                1.0
            };
            let suns = [65f32, 20.0].map(|e| Vec3::new(-0.8 * e.to_radians().cos(), -0.6 * e.to_radians().cos(), e.to_radians().sin()));
            let pts: Vec<(i32, i32)> = (170..310).step_by(3).flat_map(|y| (200..600).step_by(5).map(move |x| (x, y))).collect();
            // (bin, [pass rgb, vis, truth rgb, fit, (contact, blurred, truth, fit) x 2])
            let rows: Vec<(usize, [f64; 16])> = pts
                .into_par_iter()
                .filter_map(|(x, y)| {
                    let i = at(x, y);
                    let (t, n, _, blade) = hits[i]?;
                    if !blade && cover[i].0 > 0.0 {
                        return None;
                    }
                    let p = eye + dir(i) * t;
                    let r = p.truncate().length() / R;
                    if is_trunk && (blade || r > 5.0) {
                        return None;
                    }
                    let h = if is_trunk { r / 5.0 } else { (p.z / height).clamp(0.0, 0.999) };
                    let bin = if blade { 1 + (h * 3.0) as usize } else if is_trunk { (h * 4.0).min(3.0) as usize } else { 0 };
                    let up = if n.dot(dir(i)) > 0.0 { -n } else { n };
                    let (mut vis, mut full, mut all) = (0.0, Vec3::ZERO, 0.0);
                    for k in 0..192u32 {
                        let g = pcg4d([k, i as u32, 5, 9]);
                        let (a, z) = ((g[0] >> 8) as f32 / 16_777_216.0 * std::f32::consts::TAU, (g[1] >> 8) as f32 / 16_777_216.0);
                        let q = (1.0 - z * z).sqrt();
                        let d = Vec3::new(q * a.cos(), q * a.sin(), z);
                        let wt = n.dot(d).abs();
                        all += wt;
                        match scene(p + up * (2e-4 * up.dot(d).signum()), d) {
                            Some((_, _, l, _)) => full += l * wt,
                            None => {
                                vis += wt;
                                full += Vec3::splat(wt);
                            }
                        }
                    }
                    let mut o = [0f64; 16];
                    let fit = if is_trunk { 1.0 - (1.0 / r.max(1.0)).asin() * (1.0 - smooth(2.0, 5.0, r)) / std::f32::consts::PI } else if blade { sky_fit(h) } else { 1.0 };
                    for c in 0..3 {
                        o[c] = pass[i][c] as f64;
                        o[4 + c] = (full[c] / all) as f64;
                    }
                    o[3] = (vis / all) as f64;
                    o[7] = fit as f64;
                    for (k, l) in suns.iter().enumerate() {
                        const N: u32 = 8;
                        let (mut own, mut blur) = (0.0, 0.0);
                        for f in 0..N {
                            let v = contact(i, *l, f);
                            own += v / N as f32;
                            let (mut sum, mut best) = (0.0, v);
                            for j in 0..8 {
                                let a = 2.4 * j as f32 + 0.6;
                                let e = 1.6 + 0.5 * j as f32;
                                let s = contact(at(x + (a.cos() * e).round() as i32, y + (a.sin() * e).round() as i32), *l, f);
                                sum += s / 8.0;
                                best = best.max(s);
                            }
                            let near = sum * 0.8 + v * 0.2;
                            blur += (near + (best - near) * smooth(12.0, 40.0, t)) / N as f32;
                        }
                        let seen = scene(p + up * (2e-4 * up.dot(*l).signum()), *l).is_none();
                        let f = if blade && !is_trunk { (-0.45 * (1.0 - h).powf(3.5) / l.z.max(0.12)).exp() } else { 1.0 };
                        for (c, v) in [own, blur, seen as u32 as f32, f].into_iter().enumerate() {
                            o[8 + 4 * k + c] = v as f64;
                        }
                    }
                    Some((bin, o))
                })
                .collect();
            for bin in 0..4 {
                let v: Vec<_> = rows.iter().filter(|r| r.0 == bin).collect();
                if v.len() < 20 {
                    continue;
                }
                let m: Vec<f64> = (0..16).map(|k| v.iter().map(|r| r.1[k]).sum::<f64>() / v.len() as f64).collect();
                print!("{name} {dist:4.1} {bin} {:5} |", v.len());
                for (k, x) in m.iter().enumerate() {
                    print!("{}{x:.3}", if k == 8 || k == 12 { " | " } else { " " });
                }
                println!();
            }
        }
    }
}

/// Sky over the soil between tufts against the closed form of grass.slang's tuft_foot:
/// base x prod(1 - a exp(-l^2 / (b r^2))). Prints the fit; CPU only.
#[test]
#[ignore = "measurement, not a check"]
fn tuft_foot_sky() {
    use rayon::prelude::*;
    let scenes = [canopy::Scene::grass(8.0, 60, 0.36, 0.003, 0.06, 5), canopy::Scene::grass(16.0, 60, 0.36, 0.003, 0.06, 11), canopy::Scene::grass(28.0, 90, 0.36, 0.003, 0.06, 11)];
    let mut pts = Vec::new();
    for (k, s) in scenes.iter().enumerate() {
        let p: Vec<(usize, Vec<f32>, f32)> = (0..3000u32)
            .into_par_iter()
            .map(|i| {
                let g = pcg4d([i, k as u32, 77, 1]);
                let p = Vec3::new((g[0] >> 8) as f32 / 16_777_216.0 * canopy::TILE, (g[1] >> 8) as f32 / 16_777_216.0 * canopy::TILE, 1e-3);
                let mut vis = 0.0;
                for j in 0..256u32 {
                    let h = pcg4d([j, i, 5, 9]);
                    let (u, a) = ((h[0] >> 8) as f32 / 16_777_216.0, (h[1] >> 8) as f32 / 16_777_216.0 * std::f32::consts::TAU);
                    let d = Vec3::new(u.sqrt() * a.cos(), u.sqrt() * a.sin(), (1.0 - u).sqrt());
                    vis += s.hit_endless(p, d).is_none() as u32 as f32 / 256.0;
                }
                let near = |x: f32| x - canopy::TILE * (x / canopy::TILE).round();
                (k, s.tufts.iter().map(|t| (near(t[0] - p.x).powi(2) + near(t[1] - p.y).powi(2)) / (t[2] * t[2])).filter(|q| *q < 9.0).collect(), vis)
            })
            .collect();
        println!("stand {k}: {} tufts, crown radius {:.3}, mean sky {:.3}", s.tufts.len(), s.tufts.iter().map(|t| t[2]).sum::<f32>() / s.tufts.len() as f32, p.iter().map(|p| p.2).sum::<f32>() / p.len() as f32);
        for (lo, hi) in [(0.0, 0.05), (0.05, 0.2), (0.2, 0.5), (0.5, 1.0), (1.0, 2.0), (2.0, 4.0)] {
            let v: Vec<f32> = p.iter().filter(|p| p.1.iter().copied().fold(9.0, f32::min) >= lo && p.1.iter().copied().fold(9.0, f32::min) < hi).map(|p| p.2).collect();
            println!("  nearest (l/r)^2 {lo}-{hi}: n {} sky {:.3}", v.len(), v.iter().sum::<f32>() / v.len().max(1) as f32);
        }
        pts.extend(p);
    }
    let err = |c: f32, a: f32, b: f32, floor: f32| {
        let mut e = [[0.0f32; 3]; 3];
        for (k, q, v) in &pts {
            let m = (c * q.iter().map(|q| 1.0 - a * (-q / b).exp()).product::<f32>()).max(floor);
            e[*k][0] += (m - v).powi(2) / 3000.0;
            e[*k][1] += m / 3000.0;
        }
        (((e[0][0] + e[1][0] + e[2][0]) / 3.0).sqrt(), [e[0][1], e[1][1], e[2][1]])
    };
    println!("now (1, 0.45, 0.30, floor 0.42): rms and means {:?}", err(1.0, 0.45, 0.30, 0.42));
    let grid = |lo: f32, hi: f32, n: usize| (0..n).map(move |i| lo + (hi - lo) * i as f32 / (n - 1) as f32);
    let best = grid(0.85, 1.0, 7)
        .flat_map(|c| grid(0.1, 0.9, 17).flat_map(move |a| grid(0.2, 4.0, 20).map(move |b| (c, a, b))))
        .collect::<Vec<_>>()
        .into_par_iter()
        .map(|(c, a, b)| (err(c, a, b, 0.0), c, a, b))
        .min_by(|x, y| x.0.0.total_cmp(&y.0.0))
        .unwrap();
    println!("best base {}, a {}, b {}: rms and means {:?}", best.1, best.2, best.3, best.0);
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
