//! Review sheet of the grown steppe shrubs without the engine: `shrubs.steppe` on a plain ground,
//! a few seconds per picture. An evaluation aid, not engine footage (no real terrain, light or camera).
//! Usage: steppe_sheet OUT.ppm MODE [day] [sun elevation] [sun azimuth from the view]
//! MODE: rows (one of each individual), near KIND (1 m away), lod KIND (1 plant at 2 to 200 m,
//! enlarged to one size), field (random plants to 200 m), steppe (the standing steppe's bushes from 1.6 m).

use std::io::Write;
use std::sync::Arc;

use glam::{DMat4, DVec3, Vec3};
use stw_planet_shape::{geodetic_to_ecef, normal_from_geodetic};
use stw_render_core::{FrameGraph, GpuContext, vis::VIS_DEPTH};
use stw_shrubs::grow::{KINDS, Kind};
use stw_shrubs::near::{NearInput, TREES_SURFACE};
use stw_shrubs::steppe::{Spot, SteppePlacement, SteppeShrubs};

const W: u32 = 1920;
const H: u32 = 1080;
const SS: u32 = 2;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize, d: f64| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(d);
    let mode = a[1].as_str();
    let kind = KINDS[a.get(2).filter(|_| matches!(mode, "near" | "lod")).and_then(|v| v.parse().ok()).unwrap_or(0usize)];
    let shift = matches!(mode, "near" | "lod") as usize;
    let (day, el, az) = (num(2 + shift, 176.0) as f32, num(3 + shift, 55.0).to_radians(), num(4 + shift, 120.0).to_radians());
    let gpu = GpuContext::headless().expect("gpu");
    let mut graph = FrameGraph::new(&gpu, 8);
    let (w, h) = (W * SS, H * SS);
    let tex = |label, format| {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    graph.import_texture(stw_render_core::taau::MOTION, tex("motion", stw_render_core::taau::MOTION_FORMAT));
    graph.import_texture(TREES_SURFACE, tex("surface", wgpu::TextureFormat::Rgba16Float));
    graph.import_texture(VIS_DEPTH, tex("depth", wgpu::TextureFormat::Depth32Float));
    let cover = stw_shrubs::ShrubCover { face: 9, ci0: 0, cj0: 0, ni: 0, nj: 0, texels: Vec::new() };
    let place = SteppePlacement::new(cover, Arc::new(stw_ecology::CommunityField::default()), Arc::new(|_, _| 1300.0));
    let steppe = SteppeShrubs::new(&gpu, &mut graph, place, false);

    let (lat, lon) = (40.7f64.to_radians(), -111.86f64.to_radians());
    let o = geodetic_to_ecef(lat, lon, 1300.0);
    let up = normal_from_geodetic(lat, lon);
    let e = DVec3::Z.cross(up).normalize();
    let n = up.cross(e);
    let spot = |x: f64, y: f64, kind: Kind, h: f32, r: f32, seed: u32| Spot { base: o + e * x + n * y, up: up.as_vec3(), kind, h, r, tint: [1.0; 3], seed, u: 0.0, fade: [1e6, 2e6] };
    let dims = |k: Kind| match k {
        Kind::Sagebrush if stw_shrubs::fan::on() => (0.80, 0.56),
        Kind::Rabbitbrush if stw_shrubs::fan::on() => (0.74, 0.52),
        Kind::Sagebrush => (0.90, 0.58),
        Kind::Rabbitbrush => (0.85, 0.56),
        Kind::Bitterbrush => (1.05, 0.72),
        Kind::Snowberry => (0.62, 0.62),
        Kind::Serviceberry => (2.3, 1.05),
    };
    // the individual is (seed >> 8) % variants
    let seed = |v: u32, i: u32| (v << 8) | ((i * 37) & 255);
    let mut list = Vec::new();
    let (eye, target, fov);
    match mode {
        "near" => {
            let v = num(6, 1.0) as f32;
            let (h, r) = if stw_shrubs::fan::on() && (kind as u32) < 2 { let h = 0.30 + 0.80 * v / (stw_shrubs::grow::variants(kind) - 1) as f32; (h, 0.70 * h) } else { dims(kind) };
            list.push(spot(0.0, 1.0 + r as f64, kind, h, r, seed(num(6, 1.0) as u32, 3)));
            (eye, target, fov) = (DVec3::new(0.0, 0.0, 0.9 * h as f64), DVec3::new(0.0, 1.0 + r as f64, 0.52 * h as f64), 40.0f64);
        }
        "lod" => {
            let (h, r) = dims(kind);
            for (i, d) in [3.0, 8.0, 20.0, 50.0, 100.0, 200.0f64].iter().enumerate() {
                let x = (i as f64 - 2.5) * 0.13 * d;
                list.push(spot(x, *d, kind, h, r, seed(1, 3)));
            }
            (eye, target, fov) = (DVec3::new(0.0, 0.0, 1.0), DVec3::new(0.0, 5.0, 0.7), 26.0);
        }
        // the standing steppe's own bushes (ADR 0194) on level ground, even cover, from 1.6 m, 20 degrees down
        "steppe" => {
            let (at, unit) = ([3_000_000_123.25, 1_234_567_890.75], 0.0023);
            for b in stw_materials::steppe::bushes(at, unit, 150.0, |_, _| [72, 0, 140, 0]) {
                let (x, y) = ((b.ij[0] - at[0]) * unit, (b.ij[1] - at[1]) * unit);
                if x.hypot(y) > 1.2 {
                    let k = if b.seed % 16 == 0 { Kind::Rabbitbrush } else { Kind::Sagebrush };
                    list.push(spot(x, y, k, b.h, b.r, b.seed));
                }
            }
            (eye, target, fov) = (DVec3::new(0.0, 0.0, 1.6), DVec3::new(0.0, 4.396, 0.0), 45.0);
        }
        "field" => {
            for i in 0..9000u32 {
                let q = stw_procgen_core::noise::pcg3d([i, 7, 11]);
                let f = |j: usize| (q[j] >> 8) as f32 / 16_777_216.0;
                let (d, t) = (200.0 * f(0).sqrt() as f64, (f(1) as f64 - 0.5) * 1.6);
                let k = KINDS[[0, 0, 0, 0, 1, 1, 0, 2, 0, 3][(q[2] % 10) as usize]];
                let (h, r) = dims(k);
                let s = 0.5 + 0.8 * f(2);
                list.push(spot(d * t.sin(), d * t.cos(), k, h * s, r * s, q[0] ^ q[2]));
            }
            (eye, target, fov) = (DVec3::new(0.0, 0.0, 1.7), DVec3::new(0.0, 10.0, 0.6), 40.0);
        }
        _ => {
            let mut row = 0.0;
            for k in KINDS {
                let (h, r) = dims(k);
                let nv = stw_shrubs::grow::variants(k);
                row += if k == Kind::Serviceberry { 3.2 } else { 1.7 };
                for v in 0..nv {
                    // sizes pick the ages where the individuals have one
                    let (h, r) = if stw_shrubs::fan::on() && (k as u32) < 2 { let h = 0.30 + 0.80 * v as f32 / (nv - 1) as f32; (h, 0.70 * h) } else { (h, r) };
                    list.push(spot((v as f64 - (nv - 1) as f64 * 0.5) * if nv > 6 { 1.05 } else { 2.5 * r as f64 }, 6.0 + row, k, h, r, seed(v, 3)));
                }
            }
            (eye, target, fov) = (DVec3::new(0.0, 0.0, 5.2), DVec3::new(0.0, 10.0, 0.4), 38.0);
        }
    }
    steppe.pin(list);
    let enu = |v: DVec3| e * v.x + n * v.y + up * v.z;
    let cam = o + enu(eye);
    let view = DMat4::look_to_rh(DVec3::ZERO, enu(target - eye).normalize(), up);
    let fov = fov.to_radians();
    let proj = DMat4::perspective_infinite_reverse_rh(fov, W as f64 / H as f64, 0.05);
    let vp = proj * view;
    let sun_l = DVec3::new(az.sin() * el.cos(), az.cos() * el.cos(), el.sin());
    let sun = enu(sun_l);
    let (sw, kw) = ([1.0f32, 0.93, 0.82], [0.13f32, 0.17, 0.25]);
    steppe.set_frame(&gpu, &NearInput { camera_ecef: cam, view_proj: vp, px_angle: fov / h as f64, sun_dir: sun, sun_w: sw, sky_w: kw, sun_proj: None, wind_field: [[0.0; 4]; stw_wind::ROWS] }, Some(day));
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    {
        let (s, d) = (graph.resources().view(TREES_SURFACE), graph.resources().view(VIS_DEPTH));
        enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: s, depth_slice: None, resolve_target: None, ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store } })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment { view: d, depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }), stencil_ops: None }),
            ..Default::default()
        });
    }
    gpu.queue.submit([enc.finish()]);
    let t0 = std::time::Instant::now();
    graph.run_frame(&gpu).expect("frame");
    let bpr = w * 8;
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (bpr * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        graph.resources().texture(TREES_SURFACE).as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bpr), rows_per_image: None } },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    gpu.queue.submit([enc.finish()]);
    buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    eprintln!("frame and readback {:.0} ms", t0.elapsed().as_secs_f64() * 1e3);
    for e in gpu.take_errors() {
        eprintln!("wgpu error: {e}");
    }
    let data = buf.slice(..).get_mapped_range().expect("mapped");
    let half = |i: usize| {
        let b = u16::from_le_bytes([data[2 * i], data[2 * i + 1]]) as u32;
        let (s, e, m) = (b >> 15, (b >> 10) & 31, b & 1023);
        let v = if e == 0 { m as f32 * 2f32.powi(-24) } else { (1.0 + m as f32 / 1024.0) * 2f32.powi(e as i32 - 15) };
        if s == 1 { -v } else { v }
    };
    // ground: valley soil and straw (optics lane), sun and sky on a flat plane
    let soil = Vec3::new(0.236, 0.186, 0.134);
    let ground = soil * (Vec3::from(sw) * el.sin() as f32 + Vec3::from(kw));
    let inv = vp.inverse();
    let (mut sum, mut hits) = (Vec3::ZERO, 0u32);
    let mut out = Vec::with_capacity((W * H * 3) as usize);
    for y in 0..H {
        for x in 0..W {
            let ndc = DVec3::new((x as f64 + 0.5) / W as f64 * 2.0 - 1.0, 1.0 - (y as f64 + 0.5) / H as f64 * 2.0, 0.5);
            let ray = inv.project_point3(ndc).normalize();
            let back = if ray.dot(up) < 0.0 { ground } else { Vec3::new(0.35, 0.50, 0.80) };
            let mut c = Vec3::ZERO;
            for j in 0..SS {
                for i in 0..SS {
                    let k = 4 * ((y * SS + j) * w + x * SS + i) as usize;
                    if half(k + 3) >= 1.0 {
                        let v = Vec3::new(half(k), half(k + 1), half(k + 2));
                        sum += v;
                        hits += 1;
                        c += v;
                    } else {
                        c += back;
                    }
                }
            }
            c /= (SS * SS) as f32;
            out.extend(c.to_array().map(|v| {
                let v = (v * 2.6).clamp(0.0, 1.0); // the photo's exposure: soil near the middle
                let s = if v < 0.003_130_8 { 12.92 * v } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
                (s * 255.0).round() as u8
            }));
        }
    }
    let m = sum / hits.max(1) as f32;
    let open = Vec3::from(sw) * el.sin() as f32 + Vec3::from(kw);
    eprintln!("{mode} {kind:?}: plant pixels mean {:.3} {:.3} {:.3}, as reflectance of a flat target {:.3} {:.3} {:.3}", m.x, m.y, m.z, m.x / open.x, m.y / open.y, m.z / open.z);
    let mut f = std::fs::File::create(&a[0]).unwrap();
    write!(f, "P6\n{W} {H}\n255\n").unwrap();
    f.write_all(&out).unwrap();
}
