//! Fast look at `soil.detail` alone: a level plane with a soil from the survey, one camera per
//! view, simple sun and sky. Not the live engine: label its images "soil lab". One process draws
//! every view in a few seconds, and it prints the mean reflectance and mean light of each, near
//! and without relief, so a drift of the mean shows as a number.
//!
//! `soil-lab OUT_DIR [name ...]` (names from VIEWS), writes OUT_DIR/<name>.ppm

use glam::{DVec3, UVec2};
use stw_core_coords::CameraState;
use stw_planet_shape::{geodetic_to_ecef, normal_from_geodetic};
use stw_render_core::{FrameGraph, GpuContext, vis::VIS_DEPTH};
use stw_terrain_micro::soil::{MATERIAL, SURFACE, SoilDetail, TUFTS, TuftGrid};

const SIZE: [u32; 2] = [1280, 720];
/// name, lat, lon, heading, pitch, eye (m), vertical fov, sun azimuth, sun elevation (deg)
#[rustfmt::skip]
const VIEWS: &[(&str, [f64; 8])] = &[
    ("valley-eye",   [40.701214, -111.858794, 156.0, -35.0, 1.7,  45.0, 250.0, 62.0]),
    ("valley-knee",  [40.701214, -111.858794, 156.0, -45.0, 0.5,  50.0, 250.0, 45.0]),
    ("valley-hand",  [40.701214, -111.858794, 156.0, -55.0, 0.12, 50.0, 250.0, 45.0]),
    ("valley-low",   [40.701214, -111.858794, 240.0, -20.0, 1.7,  50.0, 292.0, 12.0]),
    ("bench-eye",    [40.706000, -111.790000, 120.0, -35.0, 1.7,  45.0, 200.0, 55.0]),
    ("bench-knee",   [40.706000, -111.790000, 120.0, -45.0, 0.5,  50.0, 110.0, 40.0]),
    ("bench-hand",   [40.706000, -111.790000, 120.0, -55.0, 0.12, 50.0, 110.0, 40.0]),
    ("bench-low",    [40.706000, -111.790000, 240.0, -20.0, 1.7,  50.0, 292.0, 12.0]),
    ("playa-eye",    [40.773450, -112.136630, 200.0, -30.0, 1.7,  45.0, 250.0, 50.0]),
    ("playa-knee",   [40.773450, -112.136630, 200.0, -45.0, 0.5,  50.0, 280.0, 30.0]),
    ("playa-low",    [40.773450, -112.136630, 300.0, -14.0, 1.7,  50.0, 292.0, 10.0]),
    ("sand-eye",     [40.552700, -111.826000, 200.0, -35.0, 1.7,  45.0, 270.0, 30.0]),
    ("sand-knee",    [40.552700, -111.826000, 200.0, -45.0, 0.5,  50.0, 270.0, 30.0]),
    ("mountain-eye", [40.605000, -111.721500, 150.0, -35.0, 1.7,  45.0, 130.0, 50.0]),
    ("mountain-knee",[40.605000, -111.721500, 150.0, -45.0, 0.5,  50.0, 130.0, 50.0]),
    ("mountain-trail", [40.604742, -111.721734, 161.0, -28.0, 1.7, 50.0, 250.0, 40.0]),
    ("mountain-roots", [40.604742, -111.721734, 161.0, -45.0, 0.6, 50.0, 250.0, 40.0]),
    ("slot",         [40.604684, -111.721703, 161.0, -50.0, 1.2, 60.0, 250.0, 40.0]),
    ("deer",         [40.701214, -111.858840, 0.0, -60.0, 1.0, 60.0, 250.0, 30.0]),
    ("coyote",       [40.701221, -111.858758, 87.0, -60.0, 1.0, 60.0, 250.0, 30.0]),
    ("sand-deer",    [40.552756, -111.826015, 0.0, -60.0, 1.0, 60.0, 270.0, 30.0]),
    ("mound",        [40.701292, -111.858763, 0.0, -45.0, 1.5, 50.0, 250.0, 40.0]),
    ("burrow",       [40.552614, -111.826137, 0.0, -45.0, 1.5, 50.0, 250.0, 40.0]),
    ("bench-trail",  [40.706104, -111.790383, 46.0, -28.0, 1.7, 50.0, 250.0, 40.0]),
    ("valley-trail", [40.701134, -111.859426, 88.0, -28.0, 1.7, 50.0, 200.0, 40.0]),
];

fn half(b: &[u8]) -> f32 {
    let h = u16::from_le_bytes([b[0], b[1]]);
    let (s, e, m) = (f32::from(1 - 2 * ((h >> 15) as i8)), i32::from((h >> 10) & 31), f32::from(h & 1023));
    s * if e == 0 { m * 2f32.powi(-24) } else { (1.0 + m / 1024.0) * 2f32.powi(e - 15) }
}

fn read(gpu: &GpuContext, t: &wgpu::Texture) -> Vec<[f32; 4]> {
    let row = (SIZE[0] * 8).next_multiple_of(256);
    let b = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("soil-lab.read"),
        size: u64::from(row * SIZE[1]),
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut e = gpu.device.create_command_encoder(&Default::default());
    e.copy_texture_to_buffer(
        t.as_image_copy(),
        wgpu::TexelCopyBufferInfo { buffer: &b, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } },
        t.size(),
    );
    gpu.queue.submit([e.finish()]);
    b.slice(..).map_async(wgpu::MapMode::Read, |_| ());
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let d = b.slice(..).get_mapped_range().expect("mapped");
    (0..SIZE[1])
        .flat_map(|y| (0..SIZE[0]).map(move |x| (y * row + x * 8) as usize))
        .map(|i| std::array::from_fn(|c| half(&d[i + 2 * c..])))
        .collect()
}

fn main() {
    let mut args = std::env::args().skip(1);
    let out = std::path::PathBuf::from(args.next().expect("OUT_DIR"));
    let names: Vec<String> = args.collect();
    std::fs::create_dir_all(&out).unwrap();
    let gpu = GpuContext::headless().unwrap();
    let [w, h] = SIZE;
    let mut graph = FrameGraph::new(&gpu, 4);
    let tex = |label, format| {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    };
    let put = |t: &wgpu::Texture, d: &[u32]| {
        gpu.queue.write_texture(t.as_image_copy(), bytemuck::cast_slice(d), wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w * 4), rows_per_image: None }, t.size());
    };
    let depth = tex("vis.depth", wgpu::TextureFormat::R32Float);
    let normal = tex("terrain.normal", wgpu::TextureFormat::Rgb10a2Unorm);
    graph.import_texture(VIS_DEPTH, depth.clone());
    graph.import_texture(stw_terrain::gpu::NORMAL, normal.clone());
    // STW_GROUND_HISTORY=1: with the history of ADR 0182, on a slope of STW_LAB_SLOPE (rise toward
    // the north) among STW_LAB_TUFTS made-up tufts a square metre
    let var = |n: &str, d: f64| std::env::var(n).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let history = var("STW_GROUND_HISTORY", 0.0) == 1.0;
    let slope = var("STW_LAB_SLOPE", 0.06);
    let per_cell = var("STW_LAB_TUFTS", 2.0) / 16.0;
    let grid: Vec<u32> = (0..384 * 384)
        .map(|i| {
            let h = stw_terrain_micro::history::hash([i % 384, i / 384], 77);
            let (r, l) = (6 + (h >> 24 & 15), 90 + (h >> 16 & 127));
            if f64::from(h & 1023) < 1024.0 * per_cell { l << 22 | r << 16 | (h.rotate_left(9) & 0xffff) } else { 0 }
        })
        .collect();
    let tufts = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("tufts"), size: 384 * 384 * 4, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    gpu.queue.write_buffer(&tufts, 0, bytemuck::cast_slice(&grid));
    graph.import_buffer(TUFTS, tufts);
    let ground = move |lat: f64, lon: f64| {
        let up = normal_from_geodetic(lat.to_radians(), lon.to_radians());
        let east = DVec3::new(-lon.to_radians().sin(), lon.to_radians().cos(), 0.0);
        (up - up.cross(east) * slope).normalize()
    };
    let mut soil = SoilDetail::new(&gpu, &mut graph, w, h, history.then(|| Box::new(ground) as _));
    for (name, [lat, lon, head, pitch, eye, fov, saz, sel]) in VIEWS {
        if !names.is_empty() && !names.iter().any(|n| n == name) {
            continue;
        }
        let (la, lo) = (lat.to_radians(), lon.to_radians());
        let up = normal_from_geodetic(la, lo);
        let east = DVec3::new(-lo.sin(), lo.cos(), 0.0);
        let north = up.cross(east);
        let aim = |az: f64, el: f64| {
            let (a, e) = (az.to_radians(), el.to_radians());
            (east * a.sin() + north * a.cos()) * e.cos() + up * e.sin()
        };
        let sun = aim(*saz, *sel);
        // the view, then four more turned by a quarter pixel each: what flickers under them has
        // detail finer than the pixels (the engine has no anti-aliasing to hide it)
        let mut lum: Vec<Vec<f32>> = Vec::new();
        let mut far = Vec::new();
        for turn in 0..5 {
        let head = head + 0.25 * f64::from(turn) * fov / f64::from(h);
        let cam = CameraState::look_to(geodetic_to_ecef(la, lo, 1400.0 + eye), aim(head, *pitch), up, fov.to_radians(), UVec2::new(w, h), 0.01);
        let (ty, inv) = ((cam.fov_y * 0.5).tan(), cam.rot.inverse());
        let n = inv * up;
        let z: Vec<u32> = (0..w * h)
            .map(|i| {
                let x = ((f64::from(i % w) + 0.5) / f64::from(w) * 2.0 - 1.0) * ty * f64::from(w) / f64::from(h);
                let y = (1.0 - (f64::from(i / w) + 0.5) / f64::from(h) * 2.0) * ty;
                let down = -(DVec3::new(x, y, -1.0).dot(n));
                if down > 1e-6 { (cam.near * down / eye) as f32 } else { 0.0 }.to_bits()
            })
            .collect();
        put(&depth, &z);
        if turn == 0 {
            far = z.iter().map(|&b| cam.near as f32 / f32::from_bits(b)).collect();
        }
        let q = |v: f64| ((v * 0.5 + 0.5) * 1023.0).round() as u32;
        put(&normal, &vec![q(up.x) | q(up.y) << 10 | q(up.z) << 20 | 3 << 30; (w * h) as usize]);
        let t = std::time::Instant::now();
        for _ in 0..if turn == 0 { if history { 160 } else { 80 } } else { 2 } {
            soil.set_frame(&gpu, &cam, sun, *eye, Some(TuftGrid { origin: geodetic_to_ecef(la, lo, 1400.0), east, north }));
            graph.run_frame(&gpu).unwrap();
        }
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let (s, m) = (read(&gpu, graph.resources().texture(SURFACE)), read(&gpu, graph.resources().texture(MATERIAL)));
        // sun and clear-sky irradiance ratio of a June afternoon, thinner at low sun
        let k = (-0.12 / sel.to_radians().sin().max(0.05)).exp() as f32;
        let (es, ek) = ([3.2 * k, 3.0 * k.powf(1.6), 2.75 * k.powf(2.6)], [0.40f32, 0.52, 0.75]);
        let (mut px, mut mean) = (Vec::with_capacity((w * h * 3) as usize), [0f64; 5]);
        let level = 1.0 / (0.20 * (es[1] * sel.to_radians().sin() as f32 + ek[1]));
        for (s, m) in s.iter().zip(&m) {
            let v = glam::Vec3::new(s[0], s[1], s[2]);
            let (ao, nv) = (v.length(), v.normalize_or_zero());
            let sunlit = nv.dot(sun.as_vec3()).max(0.0) * m[3];
            let sky = (0.6 + 0.4 * nv.dot(up.as_vec3())) * ao;
            for c in 0..3 {
                let l = if s[3] > 0.0 { m[c] * (es[c] * sunlit + ek[c] * sky) } else { 0.12 / level };
                let x = (l * level * 0.42).clamp(0.0, 1.0);
                px.push((255.0 * if x <= 0.003_130_8 { x * 12.92 } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 }) as u8);
            }
            if s[3] > 0.99 {
                for (a, b) in mean.iter_mut().zip([m[0], m[1], m[2], sunlit / sel.to_radians().sin() as f32, sky]) {
                    *a += f64::from(b);
                }
            }
        }
        lum.push(px.chunks(3).map(|c| (f32::from(c[1]) / 255.0).powf(2.2)).collect());
        if turn > 0 {
            continue;
        }
        let cnt = s.iter().filter(|s| s[3] > 0.99).count().max(1) as f64;
        println!("{name}: reflectance {:.3} {:.3} {:.3}, sun {:.3}, sky {:.3} of flat ground; 80 frames {ms:.0} ms", mean[0] / cnt, mean[1] / cnt, mean[2] / cnt, mean[3] / cnt, mean[4] / cnt);
        let mut f = format!("P6\n{w} {h}\n255\n").into_bytes();
        f.extend(px);
        std::fs::write(out.join(format!("{name}.ppm")), f).unwrap();
        }
        let mut band = [[0f64; 2]; 4];
        for (i, &d) in far.iter().enumerate() {
            let v: [f32; 5] = std::array::from_fn(|k| lum[k][i]);
            let m = v.iter().sum::<f32>() / 5.0;
            let sd = (v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / 5.0).sqrt();
            if d < 24.0 {
                let b = &mut band[[2.0, 5.0, 10.0].iter().filter(|&&e| d > e).count()];
                *b = [b[0] + f64::from(sd / m.max(1e-3)), b[1] + 1.0];
            }
        }
        println!("  flicker at a quarter pixel, 0-2-5-10-24 m: {}", band.map(|b| if b[1] > 0.0 { format!("{:.3}", b[0] / b[1]) } else { "-".into() }).join(" "));
    }
}
