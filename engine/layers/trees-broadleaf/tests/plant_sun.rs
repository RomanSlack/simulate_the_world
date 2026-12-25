//! The plants' sun lookup (ADR 0135): `plant_sun.slang` with the tiles of `sun_range.slang` gives
//! the light of the full kernel at a fraction of its loads.
use std::path::PathBuf;
use std::process::Command;

/// slangc turns the shader's own text into C++, and tests/cpu/plant_sun.cpp reads every pixel of
/// a few scenes with and without the tiles.
#[test]
fn tiles_change_no_light_and_save_the_loads() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let slangc = std::env::var_os("SLANGC").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("STW_DATA").unwrap_or_else(|| "/data/stw".into())).join("tools/slang/2026.23.1/bin/slangc")
    });
    if !slangc.is_file() || Command::new("c++").arg("--version").output().is_err() {
        eprintln!("skipped: no slangc or c++");
        return;
    }
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let (gen_, all, bin) = (dir.join("plant_sun_gen.cpp"), dir.join("plant_sun_all.cpp"), dir.join("plant_sun"));
    let run = |c: &mut Command| {
        let o = c.output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8(o.stdout).unwrap()
    };
    run(Command::new(slangc).arg(root.join("tests/cpu/plant_sun.slang")).args(["-target", "cpp", "-o"]).arg(&gen_));
    let text = "float map_load(int, int, int); float range_load(int, int, int);\n".to_owned()
        + &std::fs::read_to_string(&gen_).unwrap()
        + &std::fs::read_to_string(root.join("tests/cpu/plant_sun.cpp")).unwrap();
    std::fs::write(&all, text).unwrap();
    run(Command::new("c++").args(["-O3", "-w"]).arg(&all).arg("-o").arg(&bin));
    // Open ground, sage, an oak wood, a tall wood and blockers of any size at any height, sun at 70 degrees.
    // The highest share of the old loads each may take.
    for (scene, share) in [(0, 0.05), (1, 0.1), (3, 0.2), (5, 0.85), (6, 0.2)] {
        let out = run(Command::new(&bin).arg(scene.to_string()));
        let v: Vec<f64> = out.split_whitespace().skip(1).map(|t| t.parse().unwrap()).collect();
        // sun, pixels, shares (within 28 m, plants, lit, dark), loads of the fine and the 25 cm map: full, with
        // tiles, tile loads, mean light, mean high cover, differences: mean, largest, the same of high cover.
        assert_eq!(v.len(), 18, "{out}");
        eprint!("{out}");
        assert!(v[13] <= 1e-5 && v[14] <= 0.005 && v[16] <= 0.005, "the light changed: {out}");
        assert!(v[8] + v[9] + v[10] <= share * (v[6] + v[7]), "loads: {out}");
    }
}

/// The compute pass writes the tiles that the twin assumes.
#[test]
fn tiles_hold_the_highest_and_lowest_depth_around_them() {
    use stw_trees_broadleaf::sun_range::{RANGE_N, bind, pipeline, texture};
    if std::env::var("STW_SKIP_GPU").is_ok_and(|v| v == "1") {
        eprintln!("skipped: STW_SKIP_GPU=1");
        return;
    }
    let Ok(gpu) = stw_render_core::GpuContext::headless() else {
        eprintln!("skipped: no GPU");
        return;
    };
    let n = 4 * RANGE_N as usize;
    let mut s = 1u32;
    // Clumps: empty, full and mixed tiles.
    let map: Vec<f32> = (0..n * n)
        .map(|i| {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let clump = (i % n / 37 + i / n / 29) % 3;
            if clump == 0 || (clump == 1 && s >> 31 == 0) { 0.0 } else { 0.5 + (s >> 8) as f32 / 1e8 }
        })
        .collect();
    let size = wgpu::Extent3d { width: n as u32, height: n as u32, depth_or_array_layers: 1 };
    let src = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let layout = |w: u32| wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(w), rows_per_image: None };
    gpu.queue.write_texture(src.as_image_copy(), bytemuck::cast_slice(&map), layout(4 * n as u32), size);
    let (pipe, out) = (pipeline(&gpu), texture(&gpu));
    let bg = bind(&gpu, &pipe, &src.create_view(&Default::default()), &out.create_view(&Default::default()));
    let bytes = u64::from(RANGE_N * RANGE_N * 8);
    let back = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: None, size: bytes, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
    let mut e = gpu.device.create_command_encoder(&Default::default());
    {
        let mut p = e.begin_compute_pass(&Default::default());
        p.set_pipeline(&pipe);
        p.set_bind_group(0, &bg, &[]);
        p.dispatch_workgroups(RANGE_N / 8, RANGE_N / 8, 1);
    }
    e.copy_texture_to_buffer(out.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &back, layout: layout(8 * RANGE_N) }, wgpu::Extent3d { width: RANGE_N, height: RANGE_N, depth_or_array_layers: 1 });
    gpu.queue.submit([e.finish()]);
    back.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
    gpu.device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let data = back.slice(..).get_mapped_range();
    let got: &[[f32; 2]] = bytemuck::cast_slice(&data);
    for (i, g) in got.iter().enumerate() {
        let (tx, ty) = (4 * (i % RANGE_N as usize), 4 * (i / RANGE_N as usize));
        let mut want = [0.0f32, 1.0];
        for y in ty.saturating_sub(4)..(ty + 8).min(n) {
            for x in tx.saturating_sub(4)..(tx + 8).min(n) {
                want = [want[0].max(map[y * n + x]), want[1].min(map[y * n + x])];
            }
        }
        assert_eq!(*g, want, "tile {} {}", tx / 4, ty / 4);
    }
}
