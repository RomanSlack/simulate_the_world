//! GPU material function vs the CPU twin (README "How detail is produced", rule 5).
//! Needs a GPU: run under `tools/gpu-lock --shared`.

use stw_materials::{Material, Materials};
use stw_procgen_core::noise3::LatticePoint3;
use stw_render_core::GpuContext;

#[test]
fn gpu_matches_cpu_twin() {
    let gpu = GpuContext::headless().expect("gpu");
    let m = Material::talus_regolith();
    // camera near the Dive's summit (ECEF metres), points within 50 m, footprints 0.5 mm to 2 m
    let cam_m = [-1_828_830.25, -4_604_470.5, 4_126_500.75];
    let cam = LatticePoint3::from_metres(cam_m);
    let mut pts = Vec::new();
    for i in 0..20_000u32 {
        let h = stw_procgen_core::pcg4d([i, 77, 5, 9]);
        let u = |x: u32| (x as f64 / u32::MAX as f64 - 0.5) * 100.0;
        let f = 0.0005 * 2f64.powf((h[3] % 1200) as f64 / 100.0);
        pts.push([u(h[0]) as f32, u(h[1]) as f32, u(h[2]) as f32, f as f32]);
    }
    let gpu_out = Materials::probe(&gpu, &m, &cam, &pts);
    let (mut max_ratio, mut max_slope) = (0.0f32, 0.0f32);
    for (p, g) in pts.iter().zip(&gpu_out) {
        // the shader's lattice point: camera units + floor(sub + offset x 256)
        let u: [f32; 3] = std::array::from_fn(|k| cam.sub[k] + p[k] * 256.0);
        let q = LatticePoint3 { p: std::array::from_fn(|k| cam.p[k] + u[k].floor() as i32), sub: std::array::from_fn(|k| u[k] - u[k].floor()) };
        let c = m.eval(&q, p[3]);
        for ((cr, cs), (gr, gs)) in c.ratio.iter().zip(&c.slope).zip(g[0].iter().zip(&g[1])) {
            max_ratio = max_ratio.max((cr - gr).abs());
            max_slope = max_slope.max((cs - gs).abs());
        }
    }
    eprintln!("max |ratio| diff {max_ratio:e}, max |slope| diff {max_slope:e}");
    assert!(max_ratio < 1e-4, "{max_ratio}");
    assert!(max_slope < 1e-3, "{max_slope}");
}

/// Both modes run whole frames; the bake pipeline exists only where the bake pass is registered.
#[test]
fn both_modes_run() {
    use stw_materials::{ALBEDO, BAKE_PASS, Mode, PvtConfig};
    use stw_render_core::{FrameGraph, ResourceId, vis::VIS_DEPTH};
    let gpu = GpuContext::headless().expect("gpu");
    for mode in [Mode::Analytic, Mode::Pvt] {
        let mut graph = FrameGraph::new(&gpu, 8);
        let mut import = |id, format| {
            graph.import_texture(
                id,
                gpu.device.create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size: wgpu::Extent3d { width: 64, height: 64, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                }),
            )
        };
        import(VIS_DEPTH, wgpu::TextureFormat::Depth32Float); // zero: nothing drawn
        for id in ["terrain.normal", "terrain.color", "app.surface_ldr"] {
            import(ResourceId::Shared(id), wgpu::TextureFormat::Rgba16Float);
        }
        let m = Materials::new(&gpu, &mut graph, 64, 64, false, mode, PvtConfig::default());
        let cam = stw_core_coords::CameraState {
            pos: glam::DVec3::new(-1_828_830.25, -4_604_470.5, 4_126_500.75),
            rot: glam::DQuat::IDENTITY,
            fov_y: 0.8,
            viewport: glam::UVec2::new(64, 64),
            near: 0.1,
            cell: Default::default(),
            in_cell: glam::DVec3::ZERO,
        };
        for _ in 0..3 {
            m.set_frame(&gpu, &cam, glam::DVec3::Z, None);
            graph.run_frame(&gpu).unwrap();
            m.after_frame();
        }
        assert_eq!(graph.execution_order(&gpu).unwrap().contains(&BAKE_PASS), mode == Mode::Pvt);
        assert_eq!(graph.resources().texture(ALBEDO).width(), 64);
    }
}
