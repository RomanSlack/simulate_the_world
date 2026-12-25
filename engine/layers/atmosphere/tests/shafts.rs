//! GPU test of `atmosphere.shafts` (ADR 0132) against the sizes the cloud textures can have.
//! Needs a Vulkan device; run through `tools/gpu-lock --shared cargo test`, or `STW_SOFTWARE=1`.

use std::sync::Arc;

use glam::{DMat4, DVec3};
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::read_lut;
use stw_atmosphere::shafts::{CloudInputs, CloudShade, ShaftFrame, Shafts};
use stw_atmosphere::sky_pass::{COLOR_HDR, VIS_DEPTH, standalone_graph};
use stw_planet_shape::{geodetic_to_ecef, normal_from_geodetic};
use stw_render_core::{ColorTarget, DepthTarget, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, register_pass};

const W: u32 = 160;
const H: u32 = 96;
const SUN_MAP: ResourceId = ResourceId::Shared("test.sun_transmittance");
const DEPTH: ResourceId = ResourceId::Shared("test.cloud_depth");
const RADIANCE: ResourceId = ResourceId::Shared("test.cloud_radiance");

struct Clear;

impl Pass for Clear {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: "test.clear",
            kind: PassKind::Raster(RasterTargets {
                color: &[ColorTarget { id: COLOR_HDR, clear: Some(wgpu::Color::BLACK) }],
                depth: Some(DepthTarget { id: VIS_DEPTH, clear: Some(0.0) }),
            }),
            reads: &[],
            writes: &[],
            max_dispatches: 0,
        }
    }
    fn record(&mut self, _ctx: &mut PassContext) {}
}

/// Luminance of the sky over a plain under an overcast, 6 degrees of sun ahead, with an opaque
/// cloud 5 km away in the second quarter of the width. `scale` 1: cloud textures at render
/// size; 2: at march size.
fn picture(scale: u32, strength: f32) -> Vec<f32> {
    let gpu = if std::env::var("STW_SOFTWARE").is_ok_and(|v| v == "1") {
        GpuContext::new(&stw_render_core::ContextDesc::software()).expect("llvmpipe")
    } else {
        GpuContext::headless().expect("GPU")
    };
    let (mut g, sky) = standalone_graph(&gpu, AtmosphereParams::natural_present_slc(), W, H);
    register_pass(&mut g, Box::new(Clear));
    let (w, h) = (W / scale, H / scale);
    let mut import = |id: ResourceId, w: u32, h: u32, format, bytes: Vec<u8>| {
        let size = wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        let t = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test.cloud"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(bytes.len() as u32 / h), rows_per_image: Some(h) };
        gpu.queue.write_texture(t.as_image_copy(), &bytes, layout, size);
        g.import_texture(id, t);
    };
    let cloud = |i: u32| (w / 4..w / 2).contains(&(i % w));
    import(SUN_MAP, 1, 1, wgpu::TextureFormat::R8Unorm, vec![0]);
    import(DEPTH, w, h, wgpu::TextureFormat::R32Float, (0..w * h).flat_map(|i| (if cloud(i) { 5e3f32 } else { 1e12 }).to_le_bytes()).collect());
    // Half floats: rgb 0, a = the transmittance of the cloud, 0 or 1.
    import(RADIANCE, w, h, wgpu::TextureFormat::Rgba16Float, (0..w * h).flat_map(|i| [0, 0, 0, 0, 0, 0, 0, if cloud(i) { 0 } else { 0x3c }]).collect());

    let (lat, lon) = (40f64.to_radians(), (-112f64).to_radians());
    let camera = geodetic_to_ecef(lat, lon, 100.0);
    let up = normal_from_geodetic(lat, lon);
    let west = up.cross(DVec3::Z).normalize();
    let toward = |deg: f64| west * deg.to_radians().cos() + up * deg.to_radians().sin();
    let sun = toward(6.0);
    let view_proj = DMat4::perspective_infinite_reverse_rh(40f64.to_radians(), W as f64 / H as f64, 0.1) * DMat4::look_to_rh(DVec3::ZERO, toward(12.0), up);
    {
        let mut st = sky.lock().unwrap();
        st.frame.up = up;
        st.frame.height_m = 100.0;
        st.frame.sun_dir = sun;
        st.frame.solar_irradiance = [1.0; 3];
        st.frame.pre_exposure = 1.0;
        st.frame.view_proj = view_proj;
        st.frame.width = W;
        st.frame.height = H;
    }
    let inputs = CloudInputs { sun_transmittance: SUN_MAP, depth: DEPTH, radiance: RADIANCE };
    let mut shafts = Shafts::register(&gpu, &mut g, Arc::new(|_, _| 0.0), Some(inputs), W, H);
    let clouds = CloudShade { centre: camera, axis_u: west, axis_v: up.cross(west), half_m: 1e5, layers: [[3000.0, 4000.0, 1.0], [0.0; 3], [0.0; 3]] };
    shafts.set_frame(&gpu, &ShaftFrame { camera, view_proj, sun, clouds: Some(clouds), strength });
    g.run_frame(&gpu).unwrap();
    g.finish(&gpu);
    let img = read_lut(&gpu, g.resources().texture(COLOR_HDR));
    let e = gpu.take_errors();
    assert!(e.is_empty(), "{e:?}");
    img.data.iter().map(|p| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]).collect()
}

/// `clouds.radiance` and `clouds.depth` had the march size and get the render size (ADR 0098):
/// the shade in the air must stay on the same pixels.
#[test]
fn shade_does_not_depend_on_the_size_of_the_cloud_textures() {
    let lit = picture(1, 0.0);
    let full = picture(1, 1.0);
    let half = picture(2, 1.0);
    let share = |img: &[f32], columns: std::ops::Range<u32>| {
        let sum = |v: &[f32]| (0..H).flat_map(|y| columns.clone().map(move |x| (y * W + x) as usize)).map(|i| v[i] as f64).sum::<f64>();
        sum(img) / sum(&lit)
    };
    let (cloud, clear) = (share(&full, 44..76), share(&full, 84..156));
    println!("{{\"left_of_light\": {{\"cloud\": {cloud:.4}, \"clear\": {clear:.4}}}}}");
    assert!(clear < 0.9 && cloud > clear + 0.02, "the scene must show shade and its end at the cloud: cloud {cloud}, clear {clear}");
    let mut worst = (0.0f32, 0);
    for i in 0..(W * H) as usize {
        let x = i as u32 % W;
        // The two cloud edges may differ by the half resolution blur.
        if x.abs_diff(W / 4) > 4 && x.abs_diff(W / 2) > 4 {
            let d = (full[i] - half[i]).abs() / lit[i];
            if d > worst.0 {
                worst = (d, i);
            }
        }
    }
    println!("{{\"full_vs_half\": {{\"max_share_of_light\": {:.5}, \"at\": [{}, {}]}}}}", worst.0, worst.1 as u32 % W, worst.1 as u32 / W);
    assert!(worst.0 < 0.01, "the shade moved with the cloud texture's size: {} at pixel {}", worst.0, worst.1);
}
