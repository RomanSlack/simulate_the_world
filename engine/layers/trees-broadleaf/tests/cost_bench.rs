//! The two broadleaf passes alone, on flat ground with the real placement: GPU time per pass, and
//! the surface and sun map written to `$CB_OUT/$STW_TREE_CUTS/` to compare the cost cuts (one
//! process each, see `tools/cost_bench.sh`). Needs a GPU and the ecology fields.
use glam::{DMat4, DVec3, DVec4};
use std::sync::Arc;
use stw_planet_shape::{ellipsoid::{enu_basis, normal_from_geodetic}, geodetic_to_ecef};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, taau::{MOTION, MOTION_FORMAT}, vis::VIS_DEPTH};
use stw_trees_broadleaf::{SURFACE, TreeFrameInput, TreesBroadleaf, pass::{SUN_DEPTH, Site}};

const W: u32 = 1920;
const H: u32 = 1080;

struct Clear;
impl Pass for Clear {
    fn desc(&self) -> PassDesc {
        const COLOR: &[ColorTarget] = &[ColorTarget { id: MOTION, clear: Some(wgpu::Color::TRANSPARENT) }];
        PassDesc { name: "clear", kind: PassKind::Raster(RasterTargets { color: COLOR, depth: Some(DepthTarget { id: VIS_DEPTH, clear: Some(0.0) }) }), reads: &[], writes: &[], max_dispatches: 1 }
    }
    fn record(&mut self, _: &mut PassContext) {}
}

fn read(gpu: &GpuContext, tex: &wgpu::Texture, bytes: u32, aspect: wgpu::TextureAspect) -> Vec<u8> {
    let (w, h) = (tex.width(), tex.height());
    let row = (w * bytes).next_multiple_of(256);
    let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: (row * h) as u64, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo { texture: tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect },
        wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
        wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
    );
    gpu.queue.submit([enc.finish()]);
    buf.map_async(wgpu::MapMode::Read, .., |r| r.unwrap());
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    let data = buf.get_mapped_range(..).expect("mapped");
    data.chunks(row as usize).flat_map(|r| &r[..(w * bytes) as usize]).copied().collect()
}

#[test]
#[ignore = "timing, needs the ecology fields and a GPU"]
fn passes_alone() {
    let gpu = GpuContext::headless().expect("a GPU");
    let cuts = std::env::var("STW_TREE_CUTS").unwrap_or("all".into());
    let out = std::path::PathBuf::from(std::env::var("CB_OUT").expect("CB_OUT")).join(&cuts);
    std::fs::create_dir_all(&out).unwrap();
    let load = |d: &str| stw_ecology::CommunityField::load(&stw_ecology::CommunityField::default_dir().join(d)).expect("field");
    let mut field = load("valley");
    if stw_ecology::clones::groves_on() {
        field.merge(load("dive"));
    }
    let field = Arc::new(field);
    let frames: usize = std::env::var("CB_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(200);
    // Latitude, longitude, heading, pitch, eye (m), vertical field of view, sun azimuth and height (degrees).
    for (name, lat, lon, head, pitch, eye, fov, saz, sel) in [
        ("backlit", 40.695578_f64, -111.858071_f64, 262.0_f64, 12.0_f64, 2.0_f64, 60.0_f64, 293.0_f64, 10.0_f64),
        ("olympus", 40.6560, -111.7900, 95.0, -8.0, 300.0, 45.0, 280.0, 25.0),
        ("grove", 40.632404, -111.642418, 20.0, 4.0, 1.7, 50.0, 220.0, 68.0),
        ("above", 40.6260, -111.6424, 0.0, -30.0, 700.0, 50.0, 220.0, 68.0),
    ] {
        let mut graph = FrameGraph::new(&gpu, 8);
        for (id, format) in [(VIS_DEPTH, wgpu::TextureFormat::Depth32Float), (MOTION, MOTION_FORMAT)] {
            graph.import_texture(id, gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(id.name()),
                size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            }));
        }
        graph.add_pass(Box::new(Clear));
        let trees = TreesBroadleaf::new(&gpu, &mut graph, W, H, field.clone(), Site { height: Arc::new(|_, _| 0.0), soil: None }, None);
        trees.leave(stw_trees_broadleaf::species::GAMBEL_OAK);
        let up = normal_from_geodetic(lat.to_radians(), lon.to_radians());
        let enu = enu_basis(up);
        let dir = |az: f64, el: f64| enu * DVec3::new(az.to_radians().sin() * el.to_radians().cos(), az.to_radians().cos() * el.to_radians().cos(), el.to_radians().sin());
        let (fw, sun) = (dir(head, pitch), dir(saz, sel));
        let right = fw.cross(up).normalize();
        let top = right.cross(fw);
        let ty = (0.5 * fov).to_radians().tan();
        let tx = ty * W as f64 / H as f64;
        // Reversed Z, infinite, near plane 0.1 m.
        let view_proj = DMat4::from_cols((right / tx).extend(0.0), (top / ty).extend(0.0), DVec4::new(0.0, 0.0, 0.0, 0.1), fw.extend(0.0)).transpose();
        let camera = geodetic_to_ecef(lat.to_radians(), lon.to_radians(), eye);
        let mut cpu = Vec::new();
        for i in 0..frames + 20 {
            let at = |k: f64| stw_wind::Instant { time_s: 100.0 + k / 60.0, travel_m: [4.0 * (100.0 + k / 60.0), 0.0] };
            // Every run ends on the same instant of the same wind.
            let k = (i as f64 - frames as f64 - 19.0).max(-60.0);
            let t0 = std::time::Instant::now();
            trees.set_frame(&gpu, &TreeFrameInput {
                camera_ecef: camera,
                view_proj,
                px_angle: 2.0 * ty / H as f64,
                sun_dir: sun,
                sun_w: [1.0; 3],
                sky_w: [0.2; 3],
                leaf_off: false,
                plant_snow: [0.0; 4],
                wind_field: stw_wind::field_rows(camera, up, [4.0, 0.0], &stw_wind::OPEN, at(k), at(k - 1.0)),
                snow_depth_m: 0.0,
                doy: 177.0,
            });
            cpu.push(t0.elapsed().as_secs_f64() * 1e3);
            graph.run_frame(&gpu).expect("frame");
        }
        graph.finish(&gpu);
        let errors = gpu.take_errors();
        assert!(errors.is_empty(), "{errors:?}");
        let mid = |v: &mut Vec<f64>| {
            v.sort_by(f64::total_cmp);
            (v[v.len() / 10], v[v.len() / 2])
        };
        let mut line = String::new();
        let timings = graph.drain_timings();
        for pass in ["trees_broadleaf.sun", "trees_broadleaf.draw"] {
            let mut v: Vec<f64> = timings.iter().skip(20).flat_map(|t| t.passes.iter().filter(|p| p.0 == pass).map(|p| p.1)).collect();
            let (low, half) = mid(&mut v);
            line += &format!(" {pass} p10 {low:.3} p50 {half:.3}");
        }
        let (low, half) = mid(&mut cpu[20..].to_vec());
        let s = trees.stats();
        println!("BENCH {} cuts {cuts} {name}:{line} | set_frame cpu p10 {low:.2} p50 {half:.2} ms | placed {} drawn {:?}", gpu.adapter_info.name, s.placed, s.drawn);
        std::fs::write(out.join(format!("{name}.surface")), read(&gpu, graph.resources().texture(SURFACE), 8, wgpu::TextureAspect::All)).unwrap();
        std::fs::write(out.join(format!("{name}.sun")), read(&gpu, graph.resources().texture(SUN_DEPTH), 4, wgpu::TextureAspect::DepthOnly)).unwrap();
    }
}
