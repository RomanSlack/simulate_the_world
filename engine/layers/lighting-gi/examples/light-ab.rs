//! Cost and equality of `lighting.sun` and `lighting.local` on real terrain without the app
//! (lane cost-lighting): the app's own horizon feed, a CPU ray cast for the depth buffer and
//! screen-space blades standing in for grass. One process per shader version (`STW_LIGHT_SPV`).
//!
//! `light-ab OUT_DIR LAT,LON HEADING,PITCH EYE_M FOV SUN_AZ,SUN_EL BLADES(0|1) [TURN(0|1)]`
//! writes the raw light of the last frame and per-pass times; compare with bench/cost_lighting.py.
//! TURN: the first half of the frames looks the other way, so pages also arrive after the first set.

#[allow(dead_code)]
#[path = "../../../apps/stw/src/horizon.rs"]
mod horizon;

use glam::{DVec3, Mat4, Vec3, Vec4};
use horizon::{HorizonFeed, HorizonPass, NearView};
use rayon::prelude::*;
use stw_lighting_gi::local::{LocalLight, LocalUniform};
use stw_lighting_gi::resources::{COLOR_HDR, LIGHT_HORIZON_PAGES, LIGHT_SKY_VIS, LIGHT_SUN_VIS};
use stw_lighting_gi::sun::{HeightPool, SunDebugTerm, SunDesc, SunFrame, SunParams};
use stw_lighting_gi::{LightingDesc, LightingMode, add_lighting, constant_sky_sh9};
use stw_planet_shape::{WGS84, ecef_to_geodetic, enu_basis, normal_from_geodetic, normal_to_key};
use stw_render_core::vis::{VIS_BUFFER, VIS_DEPTH};
use stw_render_core::{FrameGraph, GpuContext, ResourceId, TimingMode};
use stw_terrain::Terrain;

const W: u32 = 1920;
const H: u32 = 1080;
const FRAMES: u32 = 360;
const NORMAL: ResourceId = ResourceId::Shared("ab.normal");

fn height(t: &Terrain, n: DVec3, level: u8) -> (f64, DVec3) {
    let (k, frac) = normal_to_key(n, 32);
    t.height_at_key(k.face, k.i as u64, k.j as u64, frac, level)
}

fn hash(x: u32, y: u32, k: u32) -> f32 {
    stw_procgen_core::seed::pcg4d([x, y, k, 11])[0] as f32 / u32::MAX as f32
}

fn half_bits(v: f32) -> u16 {
    if v == 0.0 {
        return 0;
    }
    let b = v.to_bits();
    ((((b >> 23) & 255) as i32 - 112) as u16) << 10 | ((b >> 13) & 1023) as u16
}

/// Distance and normal of the terrain along a ray, None beyond 60 km.
fn cast(t: &Terrain, o: DVec3, dir: DVec3, px: f64) -> Option<(f64, DVec3)> {
    let at = |s: f64| {
        let p = o + dir * s;
        let (la, lo, h) = ecef_to_geodetic(p);
        let level = (23.0 - (s * px / 1.19).log2().max(0.0)).round().clamp(10.0, 23.0) as u8;
        let (g, n) = height(t, normal_from_geodetic(la, lo), level);
        (h - g, n)
    };
    let (mut a, mut s) = (0.0, 0.3);
    while s < 60_000.0 {
        let (c, _) = at(s);
        if c < 0.0 {
            for _ in 0..14 {
                let m = 0.5 * (a + s);
                if at(m).0 < 0.0 { s = m } else { a = m }
            }
            return Some((s, at(s).1));
        }
        if c > 4000.0 && dir.dot(o.normalize()) > 0.2 {
            return None;
        }
        a = s;
        s += (0.35 * c).max(0.002 * s).max(0.02);
    }
    None
}

fn read(gpu: &GpuContext, t: &wgpu::Texture, px: u32) -> Vec<u8> {
    let row = (W * px).next_multiple_of(256);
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
    let d = buf.slice(..).get_mapped_range().expect("mapped");
    (0..H).flat_map(|y| d[(y * row) as usize..(y * row + W * px) as usize].to_vec()).collect()
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize| -> Vec<f64> { a[i].split(',').map(|v| v.parse().unwrap()).collect() };
    let out = std::path::PathBuf::from(&a[0]);
    std::fs::create_dir_all(&out).unwrap();
    let (ll, look, eye, fov, sun) = (num(1), num(2), num(3)[0], num(4)[0].to_radians(), num(5));
    let blades = a[6] == "1";
    let turn = a.get(7).is_some_and(|v| v == "1");
    let t = Terrain::open_default().expect("terrain pages");
    let n = normal_from_geodetic(ll[0].to_radians(), ll[1].to_radians());
    let cam = WGS84.point_from_normal(n, height(&t, n, 23).0 + eye);
    let enu = enu_basis(n);
    let along = |az: f64, el: f64| {
        let (az, el) = (az.to_radians(), el.to_radians());
        (enu.x_axis * az.sin() + enu.y_axis * az.cos()) * el.cos() + enu.z_axis * el.sin()
    };
    let sun = along(sun[0], sun[1]);
    let view = |heading: f64| {
        Mat4::perspective_infinite_reverse_rh(fov as f32, W as f32 / H as f32, 0.1) * Mat4::look_to_rh(Vec3::ZERO, along(heading, look[1]).as_vec3(), n.as_vec3())
    };
    let vp = view(look[0]);
    let inv = vp.inverse();
    let px = 2.0 * (fov * 0.5).tan() / f64::from(H);

    // Depth, normal and colour (alpha: ambient share, + 2 on a blade), as the resolve leaves them.
    let start = std::time::Instant::now();
    let rows: Vec<(f32, [f32; 4], [f32; 4])> = (0..W * H)
        .into_par_iter()
        .map(|i| {
            let (x, y) = (i % W, i / W);
            let ndc = Vec4::new((x as f32 + 0.5) / W as f32 * 2.0 - 1.0, 1.0 - (y as f32 + 0.5) / H as f32 * 2.0, 1.0, 1.0);
            let q = inv * ndc;
            let d = (q.truncate() / q.w).normalize();
            let Some((mut s, nn)) = cast(&t, cam, d.as_dvec3(), px) else { return (0.0, [0.0; 4], [0.0, 0.0, 0.0, 0.0]) };
            let (bx, by) = (x / 5, (y + (hash(x / 5, 0, 1) * 40.0) as u32) / 40);
            let blade = blades && s < 80.0 && hash(bx, by, 2) < 0.4;
            if blade {
                s *= f64::from(0.99 - 0.05 * hash(bx, by, 3));
            }
            let c = vp * (d * s as f32).extend(1.0);
            let v = 0.05 + 0.3 * hash(x / 3, y / 3, 4);
            (c.z / c.w, (nn.as_vec3() * 0.5 + 0.5).extend(1.0).to_array(), [v, v * 0.9, v * 0.6, if blade { 2.4 } else { 0.3 }])
        })
        .collect();
    eprintln!("ray cast {:.1} s, sky {:.3}", start.elapsed().as_secs_f64(), rows.iter().filter(|r| r.0 <= 0.0).count() as f64 / rows.len() as f64);
    let depth: Vec<f32> = rows.iter().map(|r| r.0).collect();
    let normal: Vec<u16> = rows.iter().flat_map(|r| r.1.map(half_bits)).collect();
    let color: Vec<u16> = rows.iter().flat_map(|r| r.2.map(half_bits)).collect();

    use wgpu::TextureUsages as U;
    let gpu = GpuContext::headless().expect("device");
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
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(W * px), rows_per_image: Some(H) };
        gpu.queue.write_texture(t.as_image_copy(), data, layout, t.size());
    };
    let zt = tex(wgpu::TextureFormat::R32Float, U::TEXTURE_BINDING | U::COPY_DST);
    put(&zt, bytemuck::cast_slice(&depth), 4);
    let nt = tex(wgpu::TextureFormat::Rgba16Float, U::TEXTURE_BINDING | U::COPY_DST);
    put(&nt, bytemuck::cast_slice(&normal), 8);
    let ct = tex(wgpu::TextureFormat::Rgba16Float, U::TEXTURE_BINDING | U::COPY_DST | U::COPY_SRC | U::RENDER_ATTACHMENT);
    let mut g = FrameGraph::new(&gpu, 32);
    g.timing = TimingMode::PerPass;
    g.import_texture(VIS_DEPTH, zt);
    g.import_texture(NORMAL, nt);
    g.import_texture(COLOR_HDR, ct.clone());
    let vb = wgpu::BufferDescriptor { label: None, size: 64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false };
    g.import_buffer(VIS_BUFFER, gpu.device.create_buffer(&vb));
    let params = SunParams { sky_from_horizon: true, sky_near_steps: 0, near_steps: 40, near_range_texels: 4.4, near_max_levels: 7, near_footprint: 1.0, near_start_footprints: 1.0, ..Default::default() };
    let lighting = add_lighting(
        &mut g,
        &gpu,
        &LightingDesc { width: W, height: H, mode: LightingMode::Live, world_seed: 0, horizon_pages: 1, sky_sh9: constant_sky_sh9([0.0; 3]), sun: Some(SunDesc { cascades: None, params, ..Default::default() }) },
    );
    let feed = HorizonFeed::new(&gpu);
    g.import_buffer(LIGHT_HORIZON_PAGES, feed.borrow().hz.out.clone());
    g.add_pass(Box::new(HorizonPass(feed.clone())));
    let local = LocalLight::new(&gpu, NORMAL, W, H);
    let local_params = local.params.clone();
    g.add_pass(Box::new(local));
    {
        let f = feed.borrow();
        let (pages, dir, table, mask) = f.hz.pool();
        lighting.set_height_pool(HeightPool { pages: pages.clone(), dir: dir.clone(), table: table.clone(), mask });
    }
    let mut stats = String::new();
    let mut log = |g: &mut FrameGraph| {
        for t in g.drain_timings() {
            let p: serde_json::Map<String, serde_json::Value> = t.passes.iter().map(|(n, ms)| (n.to_string(), (*ms).into())).collect();
            stats += &format!("{}\n", serde_json::json!({"type": "gpu", "passes": p}));
        }
    };
    for f in 0..FRAMES {
        let seen = if turn && f < FRAMES / 2 { view(look[0] + 180.0) } else { vp };
        let nv = NearView { inv_view_proj: seen.as_dmat4().inverse(), px_angle: px, sun };
        let descs = feed.borrow_mut().update(&gpu, &t.store, cam, eye, Some(&nv));
        lighting.write_sun(
            &gpu,
            &SunFrame {
                camera: cam,
                view_proj: vp,
                sun_dir: sun,
                angular_radius: 0.004_625,
                height_above_ground: eye,
                caster_count: 0,
                horizon_pages: &descs,
                cloud: None,
                frame_index: f,
                debug: SunDebugTerm::Combined,
            },
        );
        put(&ct, bytemuck::cast_slice(&color), 8);
        let mut lu = LocalUniform::new(W, H, f);
        lu.inv_view_proj = inv.to_cols_array_2d();
        lu.sky = [0.2, 0.25, 0.35, 1.0];
        lu.camera = [cam.x as f32, cam.y as f32, cam.z as f32, px as f32];
        gpu.queue.write_buffer(&local_params, 0, bytemuck::bytes_of(&lu));
        g.run_frame(&gpu).unwrap();
        log(&mut g);
        if f + 1 == FRAMES {
            eprintln!("pages {} near resident {} of {}", descs.len(), feed.borrow().stats.near_resident, feed.borrow().stats.near_wanted);
        }
    }
    g.finish(&gpu);
    log(&mut g);
    std::fs::write(out.join("stats.jsonl"), stats).unwrap();
    let sv: Vec<u8> = read(&gpu, g.resources().texture(LIGHT_SUN_VIS), 2)
        .chunks(2)
        .flat_map(|c| stw_lighting_gi::sun_scenes::f16_to_f32(u16::from_le_bytes([c[0], c[1]])).to_le_bytes())
        .collect();
    std::fs::write(out.join("ab.sunvis.f32"), sv).unwrap();
    std::fs::write(out.join("ab.skyvis.u8x4"), read(&gpu, g.resources().texture(LIGHT_SKY_VIS), 4)).unwrap();
    std::fs::write(out.join("ab.hdr.f16x4"), read(&gpu, &ct, 8)).unwrap();
    let errs = gpu.take_errors();
    assert!(errs.is_empty(), "{errs:?}");
}
