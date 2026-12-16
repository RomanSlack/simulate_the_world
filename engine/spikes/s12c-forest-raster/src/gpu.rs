//! wgpu host: buffers for the forest library, the reference and engine pipelines, timing.

use crate::forest::{self, Library, NMIP};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, Default, Debug)]
pub struct Uni {
    pub cam_pos: [f32; 4],
    pub cam_fwd: [f32; 4],
    pub cam_right: [f32; 4],
    pub cam_up: [f32; 4],
    pub lod_pos: [f32; 4],
    pub sun: [f32; 4],
    pub sun_e: [f32; 4],
    pub sky: [f32; 4],
    pub lodp: [f32; 4],
    pub misc: [u32; 4],
    pub misc2: [f32; 4],
    pub atlas: [f32; 4],
    pub grid: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable, Default)]
struct VInfo {
    bmin: [f32; 4],
    bmax: [f32; 4],
    root: [u32; 4],
    vol_org: [f32; 4],
    vol_tex: [u32; 4],
    k: [[f32; 4]; 12], // sigma scale [mip 6][|cos zenith| bin 8], see kfit.rs
}

const UNI_SLOT: u64 = 256;
const MAX_BATCH: u32 = 64;

const HEAT_WGSL: &str = r#"
@group(0) @binding(0) var<storage, read_write> b: array<f32>;
@group(0) @binding(1) var<uniform> it: vec4<u32>;
@compute @workgroup_size(256)
fn heat(@builtin(global_invocation_id) id: vec3<u32>) {
    var x = b[id.x];
    for (var i = 0u; i < it.x; i++) { x = sin(fma(x, 1.0001, 0.0001)); }
    b[id.x] = x;
}
"#;

pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    p_ref: wgpu::ComputePipeline,
    p_eng: wgpu::ComputePipeline,
    bgl: wgpu::BindGroupLayout,
    bg: Option<wgpu::BindGroup>,
    ubuf: wgpu::Buffer,
    accum: wgpu::Buffer,
    read: wgpu::Buffer,
    pub w: u32,
    pub h: u32,
    pub max_tree_r: f32,
    pub max_h: f32,
    pub atlas_dims: [u32; 3],
    pub nvar: u32,
    qs: wgpu::QuerySet,
    ts_res: wgpu::Buffer,
    ts_read: wgpu::Buffer,
    ts_period: f64,
    heat: wgpu::ComputePipeline,
    heat_bg: wgpu::BindGroup,
    heat_ub: wgpu::Buffer,
    pub heat_iters: std::cell::Cell<u32>,
    pub heat_ms: f64,
    // kept alive
    _bufs: Vec<wgpu::Buffer>,
    ftab: wgpu::Texture,
    fmeta: wgpu::Buffer,
    stab: wgpu::Buffer,
    phase_v: wgpu::TextureView,
    atlas_v: wgpu::TextureView,
    sampler: wgpu::Sampler,
    vsampler: wgpu::Sampler,
    prims_b: wgpu::Buffer,
    nodes_b: wgpu::Buffer,
    vinfo_b: wgpu::Buffer,
    p_light: wgpu::ComputePipeline,
    p_eng2: wgpu::ComputePipeline,
    p_engf: wgpu::ComputePipeline,
    p_gsky: wgpu::ComputePipeline,
    light: wgpu::Texture,
    light_v: wgpu::TextureView,
    light_a: wgpu::Texture,
    light_b: wgpu::Texture,
    light_av: wgpu::TextureView,
    light_bv: wgpu::TextureView,
    lbuf: wgpu::Buffer,
    pub kst_b: wgpu::Buffer,
    igrid_b: wgpu::Buffer,
    ktex_v: wgpu::TextureView,
    p_igrid: wgpu::ComputePipeline,
    rord_b: wgpu::Buffer,
    rwork_b: wgpu::Buffer,
    vis_b: wgpu::Buffer,
    ind_b: wgpu::Buffer,
    p_vclear: wgpu::ComputePipeline,
    p_gsel: wgpu::ComputePipeline,
    p_rargs: wgpu::ComputePipeline,
    p_raster: wgpu::ComputePipeline,
    p_rbig: wgpu::ComputePipeline,
    p_nb: wgpu::ComputePipeline,
    nbg_b: wgpu::Buffer,
    light_s: [wgpu::Texture; 3],
    light_sv: [wgpu::TextureView; 3],
    p_trt: wgpu::ComputePipeline,
    trt_tex: wgpu::Texture,
    trt_v: wgpu::TextureView,
    trt_b: wgpu::Buffer,
}

/// S12c tree ray table geometry (must match forest.wgsl)
pub const TRT_TILES_PER: u32 = 8 * 16;
pub const TRT_TW: u32 = 40;
pub const TRT_TH: u32 = 72;
pub const TRT_TX: u32 = 96;
pub const TRT_MIPS: u32 = 4;

/// S12c instance grid: cells per side (2.2 km around the camera at 2.5 m cells)
pub const GRID_N: u32 = 880;

fn f16(x: f32) -> u16 {
    let b = x.to_bits();
    let s = ((b >> 16) & 0x8000) as u16;
    let e = ((b >> 23) & 0xff) as i32 - 127 + 15;
    let m = b & 0x7f_ffff;
    if x == 0.0 || e <= 0 {
        if e < -10 {
            return s;
        }
        let m = (m | 0x80_0000) >> (1 - e);
        return s | ((m + 0x1000) >> 13) as u16;
    }
    if e >= 31 {
        return s | 0x7bff;
    }
    let r = s as u32 | ((e as u32) << 10) | ((m + 0x1000) >> 13);
    r.min(s as u32 | 0x7bff) as u16
}

impl Gpu {
    pub fn new(lib: &Library, w: u32, h: u32) -> Gpu {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor { backends: wgpu::Backends::VULKAN, ..wgpu::InstanceDescriptor::new_without_display_handle() });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: std::env::var("S12_CPU").is_ok(),
            apply_limit_buckets: false,
        }))
        .expect("no Vulkan adapter");
        let info = adapter.get_info();
        eprintln!("adapter: {} ({:?}, driver {})", info.name, info.backend, info.driver_info);
        let al = adapter.limits();
        let limits = wgpu::Limits {
            max_storage_buffer_binding_size: al.max_storage_buffer_binding_size,
            max_buffer_size: al.max_buffer_size,
            max_storage_buffers_per_shader_stage: al.max_storage_buffers_per_shader_stage,
            ..wgpu::Limits::default()
        };
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("s12"),
            required_features: wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::FLOAT32_FILTERABLE | wgpu::Features::SHADER_INT64 | wgpu::Features::SHADER_INT64_ATOMIC_MIN_MAX | wgpu::Features::SHADER_INT64_ATOMIC_ALL_OPS,
            required_limits: limits,
            ..Default::default()
        }))
        .expect("device");
        let ts_period = queue.get_timestamp_period() as f64;

        // ---- geometry: concatenate all variants and levels, rebase indices
        let mut prims: Vec<forest::Prim> = Vec::new();
        let mut nodes: Vec<forest::Node> = Vec::new();
        let mut vinfo: Vec<VInfo> = Vec::new();
        // S12c raster order: per (variant, level) needles sorted by hash, then wood sorted by hash (global prim
        // indices), after a header of 4 u32 per (variant, level): needle start, needle count, wood start, wood count
        let mut rinfo: Vec<u32> = Vec::new();
        let mut rlist: Vec<u32> = Vec::new();
        // S12_NVAR limits variants (llvmpipe smoke tests: 128 MB binding limit)
        let nv = std::env::var("S12_NVAR").ok().and_then(|v| v.parse().ok()).unwrap_or(lib.variants.len()).min(lib.variants.len());
        // atlas slot: max dims rounded to 32, plus a 32-texel empty gap in x, y, z
        let mut md = [0usize; 3];
        for v in lib.vols.iter().take(nv) {
            for k in 0..3 {
                md[k] = md[k].max(v.dims[0][k]);
            }
        }
        let slot = [md[0].div_ceil(32) * 32 + 32, md[1].div_ceil(32) * 32 + 32, md[2].div_ceil(32) * 32 + 32];
        let adims = [(slot[0] * nv) as u32, slot[1] as u32, slot[2] as u32];
        // S12_NOK=1: no coverage fit (k = 1), for A/B runs
        let kt = if std::env::var("S12_NOK").is_ok() { vec![1.0f32; lib.variants.len() * 48] } else { crate::kfit::kfit(lib, &crate::data_dir().join("kfit-v3.bin")) };
        let mut max_r: f32 = 0.0;
        let mut max_h: f32 = 0.0;
        for (vi, v) in lib.variants.iter().enumerate().take(nv) {
            let mut root = [0u32; 4];
            for l in 0..3 {
                let po = prims.len() as u32;
                let no = nodes.len() as u32;
                root[l] = no;
                {
                    let lp = &v.prims[l];
                    let mut nd: Vec<u32> = (0..lp.len() as u32).filter(|&i| lp[i as usize].kind == 0).collect();
                    let mut wd: Vec<u32> = (0..lp.len() as u32).filter(|&i| lp[i as usize].kind != 0).collect();
                    nd.sort_by(|a, b| lp[*a as usize].h.partial_cmp(&lp[*b as usize].h).unwrap().then(a.cmp(b)));
                    wd.sort_by(|a, b| lp[*a as usize].h.partial_cmp(&lp[*b as usize].h).unwrap().then(a.cmp(b)));
                    rinfo.extend([rlist.len() as u32, nd.len() as u32, (rlist.len() + nd.len()) as u32, wd.len() as u32]);
                    rlist.extend(nd.iter().map(|i| i + po));
                    rlist.extend(wd.iter().map(|i| i + po));
                }
                prims.extend_from_slice(&v.prims[l]);
                nodes.extend(v.nodes[l].iter().map(|n| {
                    let mut m = *n;
                    m.a += if n.n > 0 { po } else { no };
                    m
                }));
            }
            let r = (v.bmin[0].abs().max(v.bmax[0].abs()).powi(2) + v.bmin[1].abs().max(v.bmax[1].abs()).powi(2)).sqrt();
            max_r = max_r.max(r);
            max_h = max_h.max(v.bmax[2]);
            let vol = &lib.vols[vi];
            vinfo.push(VInfo {
                bmin: [v.bmin[0], v.bmin[1], v.bmin[2], v.bmax[2]],
                bmax: [v.bmax[0], v.bmax[1], v.bmax[2], r],
                root,
                vol_org: [vol.origin[0], vol.origin[1], vol.origin[2], 0.0],
                vol_tex: [(vi * slot[0] + 16) as u32, 16, 16, 0],
                k: { let mut k = [[0f32; 4]; 12]; for i in 0..48 { k[i / 4][i % 4] = kt[vi * 48 + i]; } k },
            });
        }
        eprintln!(
            "gpu: prims {} ({:.0} MB), nodes {} ({:.0} MB), atlas {:?} ({:.0} MB mip0), max tree r {:.2} h {:.2}",
            prims.len(),
            prims.len() as f64 * 48.0 / 1e6,
            nodes.len(),
            nodes.len() as f64 * 32.0 / 1e6,
            adims,
            adims[0] as f64 * adims[1] as f64 * adims[2] as f64 * 8.0 / 1e6,
            max_r,
            max_h
        );
        use wgpu::util::DeviceExt;
        let sto = wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST;
        let prims_b = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("prims"), contents: bytemuck::cast_slice(&prims), usage: sto });
        let nodes_b = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("nodes"), contents: bytemuck::cast_slice(&nodes), usage: sto });
        let vinfo_b = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("vinfo"), contents: bytemuck::cast_slice(&vinfo), usage: sto });
        drop(prims);
        drop(nodes);
        let hdr = rinfo.len() as u32;
        for (k, x) in rinfo.iter_mut().enumerate() {
            if k % 2 == 0 {
                *x += hdr;
            }
        }
        rinfo.extend(rlist);
        let rord_b = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("rord"), contents: bytemuck::cast_slice(&rinfo), usage: sto });
        drop(rinfo);

        // ---- volume atlas with prefiltered mips (Rgba16Float: sigma_h, sigma_v, wood frac, needle albedo)
        let atlas = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("atlas"),
            size: wgpu::Extent3d { width: adims[0], height: adims[1], depth_or_array_layers: adims[2] },
            mip_level_count: NMIP as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        for m in 0..NMIP {
            let d = [(adims[0] >> m) as usize, (adims[1] >> m) as usize, (adims[2] >> m) as usize];
            let mut buf = vec![0u16; d[0] * d[1] * d[2] * 4];
            for (vi, vol) in lib.vols.iter().enumerate().take(nv) {
                let vd = vol.dims[m];
                let off = [(vi * slot[0] + 16) >> m, 16 >> m, 16 >> m];
                for z in 0..vd[2] {
                    for y in 0..vd[1] {
                        for x in 0..vd[0] {
                            let s = vol.data[m][x + vd[0] * (y + vd[1] * z)];
                            let t = ((off[0] + x) + d[0] * ((off[1] + y) + d[1] * (off[2] + z))) * 4;
                            buf[t] = f16(0.5 * (s[0] + s[1]));
                            buf[t + 1] = f16(s[2]);
                            buf[t + 2] = f16(s[3]);
                            buf[t + 3] = f16(s[4]);
                        }
                    }
                }
            }
            queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &atlas, mip_level: m as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                bytemuck::cast_slice(&buf),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(d[0] as u32 * 8), rows_per_image: Some(d[1] as u32) },
                wgpu::Extent3d { width: d[0] as u32, height: d[1] as u32, depth_or_array_layers: d[2] as u32 },
            );
        }
        let phase = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("phase"),
            size: wgpu::Extent3d { width: forest::PH_L as u32, height: forest::PH_V as u32, depth_or_array_layers: forest::PH_P as u32 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &phase, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            bytemuck::cast_slice(&lib.phase),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(forest::PH_L as u32 * 16), rows_per_image: Some(forest::PH_V as u32) },
            wgpu::Extent3d { width: forest::PH_L as u32, height: forest::PH_V as u32, depth_or_array_layers: forest::PH_P as u32 },
        );
        let ftab = Self::make_ftab(&device, &queue, 1, 1, 1, &[[1.0; 4]]); // V calibration 1 until a bake is loaded
        // visible-facet shading table (sfit.rs); S12_NOS=1: zeros (falls back to the facet phase table)
        let st = if std::env::var("S12_NOS").is_ok() { vec![0.0f32; (crate::sfit::SL * crate::sfit::SV * crate::sfit::SP * crate::sfit::SM + crate::sfit::SV) * 4] } else { crate::sfit::sfit(lib, 3, &crate::data_dir().join("sfit-v3.bin")) };
        let stab = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("stab"), contents: bytemuck::cast_slice(&st), usage: sto });
        let fmeta = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("fmeta"), contents: bytemuck::cast_slice(&[[1f32; 4]; 64]), usage: sto }); // 8 white-sky + 8 x 6 sky calibration
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        // voxel atlas: nearest within a mip, linear between mips. Trilinear filtering of sigma
        // spreads an opaque voxel over 2x2 voxels and overstates coverage (experiments e02).
        // S12_VLINEAR=1 restores trilinear for A/B runs.
        let vf = if std::env::var("S12_VLINEAR").is_ok() { wgpu::FilterMode::Linear } else { wgpu::FilterMode::Nearest };
        let vsampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: vf,
            min_filter: vf,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let ubuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("uni"), size: UNI_SLOT * MAX_BATCH as u64, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let npx = (w * h) as u64;
        let accum = device.create_buffer(&wgpu::BufferDescriptor { label: Some("accum"), size: npx * 32, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let read = device.create_buffer(&wgpu::BufferDescriptor { label: Some("read"), size: npx * 32, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });

        use wgpu::ShaderStages as S;
        let sb = |b: u32, ro: bool| wgpu::BindGroupLayoutEntry { binding: b, visibility: S::COMPUTE, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: ro }, has_dynamic_offset: false, min_binding_size: None }, count: None };
        let tx = |b: u32| wgpu::BindGroupLayoutEntry { binding: b, visibility: S::COMPUTE, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D3, multisampled: false }, count: None };
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry { binding: 0, visibility: S::COMPUTE, ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: true, min_binding_size: None }, count: None },
                sb(1, true),
                sb(2, true),
                sb(3, true),
                tx(4),
                wgpu::BindGroupLayoutEntry { binding: 5, visibility: S::COMPUTE, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                sb(11, true),
                wgpu::BindGroupLayoutEntry { binding: 10, visibility: S::COMPUTE, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                tx(6),
                sb(7, false),
                tx(8),
                sb(9, true),
                tx(12),
                sb(13, false),
                sb(14, true),
                tx(15),
                tx(16),
                sb(17, false),
                tx(18),
                sb(19, true),
                sb(20, false),
                sb(21, false),
                tx(22),
                tx(23),
                tx(24),
                sb(25, false),
                wgpu::BindGroupLayoutEntry { binding: 26, visibility: S::COMPUTE, ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }, count: None },
                sb(27, false),
            ],
        });
        let atlas_v = atlas.create_view(&Default::default());
        let phase_v = phase.create_view(&Default::default());
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("forest"), source: wgpu::ShaderSource::Wgsl(include_str!("forest.wgsl").into()) });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
        let mk = |e: &str| device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some(e), layout: Some(&pl), module: &module, entry_point: Some(e), compilation_options: Default::default(), cache: None });
        let p_ref = mk("ref_main");
        let p_eng = mk("eng_main");
        let p_light = mk("light_main");
        let p_eng2 = mk("eng2_main");
        let p_engf = mk("engf_main");
        let p_gsky = mk("gsky_main");
        let p_igrid = mk("igrid_main");
        let p_vclear = mk("vclear_main");
        let p_gsel = mk("gsel_main");
        let p_rargs = mk("rargs_main");
        let p_raster = mk("raster_main");
        let p_rbig = mk("rbig_main");
        let p_nb = mk("nb_main");
        let p_trt = mk("trt_bake_main");
        let ntile = nv as u32 * TRT_TILES_PER * 5;
        let trt_dim = [TRT_TX * TRT_TW, ntile.div_ceil(TRT_TX) * TRT_TH];
        let trt_tex = device.create_texture(&wgpu::TextureDescriptor { label: Some("trt"), size: wgpu::Extent3d { width: trt_dim[0], height: trt_dim[1], depth_or_array_layers: 1 }, mip_level_count: TRT_MIPS, sample_count: 1, dimension: wgpu::TextureDimension::D2, format: wgpu::TextureFormat::Rgba16Float, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[], texture_binding_view_dimension: None });
        let trt_v = trt_tex.create_view(&Default::default());
        let trt_words: u64 = (0..TRT_MIPS).map(|m| (trt_dim[0] >> m) as u64 * (trt_dim[1] >> m) as u64 * 2).sum();
        let trt_b = device.create_buffer(&wgpu::BufferDescriptor { label: Some("trt_out"), size: trt_words * 4, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        eprintln!("tree ray table atlas {}x{} ({:.0} MB with mips)", trt_dim[0], trt_dim[1], trt_words as f64 * 4.0 / 1e6);
        let nbg_b = device.create_buffer(&wgpu::BufferDescriptor { label: Some("nbg"), size: 64 * 16 * 16 * 40 * 8, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        let rwork_b = device.create_buffer(&wgpu::BufferDescriptor { label: Some("rwork"), size: (4718720u64 + 2 * 1048576) * 4, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let vis_b = device.create_buffer(&wgpu::BufferDescriptor { label: Some("vis"), size: (w * h) as u64 * 8, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        let ind_b = device.create_buffer(&wgpu::BufferDescriptor { label: Some("ind"), size: 64, usage: wgpu::BufferUsages::INDIRECT | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let igrid_b = device.create_buffer(&wgpu::BufferDescriptor { label: Some("igrid"), size: (GRID_N * GRID_N) as u64 * 32, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        let light = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("light"),
            size: wgpu::Extent3d { width: adims[0], height: adims[1], depth_or_array_layers: adims[2] },
            mip_level_count: NMIP as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rg16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let light_v = light.create_view(&Default::default());
        let mk_l = |label: &str| device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: adims[0], height: adims[1], depth_or_array_layers: adims[2] },
            mip_level_count: NMIP as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let light_a = mk_l("lightA");
        let light_b = mk_l("lightB");
        let light_av = light_a.create_view(&Default::default());
        let light_s = [
            device.create_texture(&wgpu::TextureDescriptor { label: Some("lightS"), size: wgpu::Extent3d { width: adims[0], height: adims[1], depth_or_array_layers: adims[2] }, mip_level_count: NMIP as u32, sample_count: 1, dimension: wgpu::TextureDimension::D3, format: wgpu::TextureFormat::Rg16Float, usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST, view_formats: &[], texture_binding_view_dimension: None }),
            mk_l("lightSA"),
            mk_l("lightSB"),
        ];
        let light_sv = [light_s[0].create_view(&Default::default()), light_s[1].create_view(&Default::default()), light_s[2].create_view(&Default::default())];
        let light_bv = light_b.create_view(&Default::default());
        // S12b stand coverage fit; S12_NOKST=1 or a missing file: ones
        let kst: Vec<f32> = if std::env::var("S12_NOKST").is_ok() { vec![1.0; 48] } else { std::fs::read(crate::data_dir().join("kstand-v1.bin")).ok().filter(|b| b.len() == 192).map(|b| bytemuck::pod_collect_to_vec(&b)).unwrap_or(vec![1.0; 48]) };
        eprintln!("kstand: {}", if kst.iter().all(|&k| k == 1.0) { "off".to_string() } else { format!("{:.3?}", &kst) });
        let kst_b = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("kst"), contents: bytemuck::cast_slice(&kst), usage: sto });
        // S12c: kfit (per variant, mip, |cos zenith| bin) x kstand (mip, bin) as one R32Float texture [bin 8][mip 6][variant]
        let mut kt3 = vec![0f32; 8 * 6 * nv];
        for v in 0..nv {
            for m in 0..6 {
                for b in 0..8 {
                    kt3[b + 8 * (m + 6 * v)] = kt[v * 48 + m * 8 + b] * kst[m * 8 + b];
                }
            }
        }
        let ktex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ktex"),
            size: wgpu::Extent3d { width: 8, height: 6, depth_or_array_layers: nv as u32 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &ktex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            bytemuck::cast_slice(&kt3),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(32), rows_per_image: Some(6) },
            wgpu::Extent3d { width: 8, height: 6, depth_or_array_layers: nv as u32 },
        );
        let ktex_v = ktex.create_view(&Default::default());
        let lbuf = device.create_buffer(&wgpu::BufferDescriptor { label: Some("lbuf"), size: (adims[0].div_ceil(64) * 64) as u64 * adims[1] as u64 * adims[2] as u64 * 4, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let qs = device.create_query_set(&wgpu::QuerySetDescriptor { label: None, ty: wgpu::QueryType::Timestamp, count: 4 });
        let ts_res = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 32, usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let ts_read = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 32, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let hm = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("heat"), source: wgpu::ShaderSource::Wgsl(HEAT_WGSL.into()) });
        let heat = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("heat"), layout: None, module: &hm, entry_point: Some("heat"), compilation_options: Default::default(), cache: None });
        let hb = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 256 * 256 * 4, usage: wgpu::BufferUsages::STORAGE, mapped_at_creation: false });
        let heat_ub = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let heat_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &heat.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: hb.as_entire_binding() }, wgpu::BindGroupEntry { binding: 1, resource: heat_ub.as_entire_binding() }],
        });
        let mut g = Gpu {
            bg: None,
            device,
            queue,
            p_ref,
            p_eng,
            bgl,
            ubuf,
            accum,
            read,
            w,
            h,
            max_tree_r: max_r * 1.15,
            max_h: max_h * 1.15 + 0.1,
            atlas_dims: adims,
            nvar: nv as u32,
            qs,
            ts_res,
            ts_read,
            ts_period,
            heat,
            heat_bg,
            heat_ub,
            heat_iters: std::cell::Cell::new(2000),
            heat_ms: 3.0,
            _bufs: vec![hb],
            ftab,
            fmeta,
            stab,
            phase_v,
            atlas_v,
            sampler,
            vsampler,
            prims_b,
            nodes_b,
            vinfo_b,
            p_light,
            p_eng2,
            p_engf,
            p_gsky,
            light,
            light_v,
            light_a,
            light_b,
            light_av,
            light_bv,
            lbuf,
            kst_b,
            igrid_b,
            ktex_v,
            p_igrid,
            rord_b,
            rwork_b,
            vis_b,
            ind_b,
            p_vclear,
            p_gsel,
            p_rargs,
            p_raster,
            p_rbig,
            p_nb,
            nbg_b,
            light_s,
            light_sv,
            p_trt,
            trt_tex,
            trt_v,
            trt_b,
        };
        g.rebind();
        g
    }

    fn make_ftab(device: &wgpu::Device, queue: &wgpu::Queue, nx: u32, ny: u32, nz: u32, data: &[[f32; 4]]) -> wgpu::Texture {
        let t = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ftab"),
            size: wgpu::Extent3d { width: nx, height: ny, depth_or_array_layers: nz },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            bytemuck::cast_slice(data),
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(nx * 16), rows_per_image: Some(ny) },
            wgpu::Extent3d { width: nx, height: ny, depth_or_array_layers: nz },
        );
        t
    }

    /// Install a far-field table: (mu_s, mu_v, dphi) -> (sun radiance per irradiance rgb, coverage), plus white-sky factor.
    pub fn set_ftab(&mut self, n: [u32; 3], data: &[[f32; 4]], white_sky: &[[f32; 4]]) {
        self.ftab = Self::make_ftab(&self.device, &self.queue, n[0], n[1], n[2], data);
        self.queue.write_buffer(&self.fmeta, 0, bytemuck::cast_slice(white_sky));
        self.rebind();
    }

    fn rebind(&mut self) {
        let fv = self.ftab.create_view(&Default::default());
        self.bg = Some(self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bg"),
            layout: &self.bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: &self.ubuf, offset: 0, size: std::num::NonZeroU64::new(std::mem::size_of::<Uni>() as u64) }) },
                wgpu::BindGroupEntry { binding: 1, resource: self.prims_b.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: self.nodes_b.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: self.vinfo_b.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&self.atlas_v) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::Sampler(&self.vsampler) },
                wgpu::BindGroupEntry { binding: 11, resource: self.stab.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&self.phase_v) },
                wgpu::BindGroupEntry { binding: 7, resource: self.accum.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&fv) },
                wgpu::BindGroupEntry { binding: 9, resource: self.fmeta.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(&self.light_v) },
                wgpu::BindGroupEntry { binding: 13, resource: self.lbuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 14, resource: self.kst_b.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 15, resource: wgpu::BindingResource::TextureView(&self.light_av) },
                wgpu::BindGroupEntry { binding: 16, resource: wgpu::BindingResource::TextureView(&self.light_bv) },
                wgpu::BindGroupEntry { binding: 17, resource: self.igrid_b.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 18, resource: wgpu::BindingResource::TextureView(&self.ktex_v) },
                wgpu::BindGroupEntry { binding: 19, resource: self.rord_b.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 20, resource: self.rwork_b.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 21, resource: self.vis_b.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 22, resource: wgpu::BindingResource::TextureView(&self.light_sv[0]) },
                wgpu::BindGroupEntry { binding: 23, resource: wgpu::BindingResource::TextureView(&self.light_sv[1]) },
                wgpu::BindGroupEntry { binding: 24, resource: wgpu::BindingResource::TextureView(&self.light_sv[2]) },
                wgpu::BindGroupEntry { binding: 25, resource: self.nbg_b.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 26, resource: wgpu::BindingResource::TextureView(&self.trt_v) },
                wgpu::BindGroupEntry { binding: 27, resource: self.trt_b.as_entire_binding() },
            ],
        }));
    }

    pub fn base_uni(&self) -> Uni {
        Uni {
            misc: [self.w, self.h, 0, 0],
            atlas: [self.atlas_dims[0] as f32, self.atlas_dims[1] as f32, self.atlas_dims[2] as f32, 0.0],
            ..Default::default()
        }
    }

    fn fill(&self, u: &mut Uni) {
        u.misc[0] = self.w;
        u.misc[1] = self.h;
        u.misc2[0] = self.max_tree_r;
        u.misc2[2] = self.nvar as f32;
        u.sky[3] = self.max_h;
        u.atlas = [self.atlas_dims[0] as f32, self.atlas_dims[1] as f32, self.atlas_dims[2] as f32, u.atlas[3]];
        u.grid = [(u.cam_pos[0] / forest::CELL).floor() - (GRID_N / 2) as f32, (u.cam_pos[1] / forest::CELL).floor() - (GRID_N / 2) as f32, GRID_N as f32, 0.0];
    }
    /// S12c pre-passes of an engine frame (instance grid, visibility buffer), recorded into the frame's
    /// command encoder; `ts` writes the frame's begin timestamp on the first pre-pass. Returns true if any ran.
    fn pre_passes(&self, enc: &mut wgpu::CommandEncoder, u: &Uni, slot: u32, ts: bool) -> bool {
        let off = [slot * UNI_SLOT as u32];
        let mut first = ts;
        let mut any = false;
        let mut pass = |enc: &mut wgpu::CommandEncoder, p: &wgpu::ComputePipeline, n: [u32; 3], ind: Option<u64>| {
            let tw = if first { Some(wgpu::ComputePassTimestampWrites { query_set: &self.qs, beginning_of_pass_write_index: Some(0), end_of_pass_write_index: None }) } else { None };
            first = false;
            any = true;
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: None, timestamp_writes: tw });
            cp.set_pipeline(p);
            cp.set_bind_group(0, self.bg.as_ref().unwrap(), &off);
            match ind {
                Some(o) => cp.dispatch_workgroups_indirect(&self.ind_b, o),
                None => cp.dispatch_workgroups(n[0], n[1], n[2]),
            }
        };
        if u.misc[2] & (1 << 17) != 0 {
            pass(enc, &self.p_igrid, [(GRID_N * GRID_N).div_ceil(64), 1, 1], None);
        }
        if u.misc[2] & (1 << 20) != 0 {
            pass(enc, &self.p_vclear, [(self.w * self.h).div_ceil(64), 1, 1], None);
            pass(enc, &self.p_gsel, [(80 * 80u32).div_ceil(64), 1, 1], None);
            pass(enc, &self.p_rargs, [1, 1, 1], None);
            enc.copy_buffer_to_buffer(&self.rwork_b, 16, &self.ind_b, 0, 32);
            pass(enc, &self.p_raster, [0; 3], Some(0));
            pass(enc, &self.p_rargs, [1, 1, 1], None);
            enc.copy_buffer_to_buffer(&self.rwork_b, 16, &self.ind_b, 0, 32);
            pass(enc, &self.p_rbig, [0; 3], Some(16));
            if u.misc[2] & (1 << 21) != 0 {
                pass(enc, &self.p_nb, [(64 * 16 * 16 * 40u32).div_ceil(64), 1, 1], None);
            }
        }
        any
    }

    /// S12c: raster counters of the last frame (trees, segments, workgroups, big prims)
    pub fn raster_stats(&self) -> [u32; 4] {
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&self.rwork_b, 0, &self.read, 0, 16);
        self.queue.submit([enc.finish()]);
        self.read.slice(..16).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let v: Vec<u32> = bytemuck::cast_slice(&self.read.slice(..16).get_mapped_range().unwrap()).to_vec();
        self.read.unmap();
        [v[0], v[1], v[2], v[3]]
    }

    fn eng_pipe(&self, u: &Uni) -> &wgpu::ComputePipeline {
        if u.misc[2] & (1 << 28) != 0 {
            &self.p_engf
        } else if u.misc[2] & 2048 != 0 {
            &self.p_eng2
        } else {
            &self.p_eng
        }
    }

    /// Accumulate `n` samples (ref) or frames (engine) starting at index `first`.
    /// Engine frame 0 overwrites; ref starts from a cleared buffer when first == 0.
    pub fn run(&self, reference: bool, u: &Uni, first: u32, n: u32) {
        if first == 0 {
            let mut enc = self.device.create_command_encoder(&Default::default());
            enc.clear_buffer(&self.accum, 0, None);
            self.queue.submit([enc.finish()]);
        }
        let mut done = 0;
        while done < n {
            let b = (n - done).min(if reference { 4 } else { MAX_BATCH });
            let mut data = vec![0u8; (UNI_SLOT * b as u64) as usize];
            for k in 0..b {
                let mut uk = *u;
                self.fill(&mut uk);
                uk.misc[3] = first + done + k;
                let o = (UNI_SLOT * k as u64) as usize;
                data[o..o + std::mem::size_of::<Uni>()].copy_from_slice(bytemuck::bytes_of(&uk));
            }
            self.queue.write_buffer(&self.ubuf, 0, &data);
            let mut enc = self.device.create_command_encoder(&Default::default());
            for k in 0..b {
                if !reference {
                    self.pre_passes(&mut enc, u, k, false);
                }
                let mut cp = enc.begin_compute_pass(&Default::default());
                cp.set_pipeline(if reference { &self.p_ref } else { self.eng_pipe(u) });
                cp.set_bind_group(0, self.bg.as_ref().unwrap(), &[(UNI_SLOT * k as u64) as u32]);
                cp.dispatch_workgroups(self.w.div_ceil(8), self.h.div_ceil(8), 1);
            }
            self.queue.submit([enc.finish()]);
            self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
            done += b;
        }
    }

    /// S12b: bake the light atlas (stand-context sun T and sky V per voxel) for the sun in `u`,
    /// mips `m0`.. in z chunks; returns GPU-side wall seconds.
    pub fn bake_light(&self, u: &Uni, m0: usize) -> f64 {
        let t = self.bake_light_set(u, m0, false);
        if u.misc[2] & (1 << 23) != 0 {
            eprintln!("tree ray table baked in {:.2} s", self.bake_trt(u));
        }
        // S12c: own-tree (solo) atlas for near lighting when --nbl is on
        if u.misc[2] & (1 << 21) != 0 {
            let ts = self.bake_light_set(u, m0, true);
            eprintln!("solo light atlas baked in {ts:.2} s");
        }
        t
    }
    /// S12c: tree ray table from the volume and the stand-context light atlas (needs the atlas baked first)
    pub fn bake_trt(&self, u: &Uni) -> f64 {
        let t0 = std::time::Instant::now();
        let ntile = self.nvar * TRT_TILES_PER;
        let dim0 = [TRT_TX * TRT_TW, (ntile * 5).div_ceil(TRT_TX) * TRT_TH];
        let mut base = 0u64;
        for m in 0..TRT_MIPS {
            let chunk = 64u32;
            let mut z = 0;
            while z < ntile {
                let mut uk = *u;
                self.fill(&mut uk);
                uk.misc[2] &= 1 << 18; // keep --ktex only
                uk.lodp = [m as f32, z as f32, base as f32, 0.0];
                self.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(&uk));
                let mut enc = self.device.create_command_encoder(&Default::default());
                {
                    let mut cp = enc.begin_compute_pass(&Default::default());
                    cp.set_pipeline(&self.p_trt);
                    cp.set_bind_group(0, self.bg.as_ref().unwrap(), &[0]);
                    cp.dispatch_workgroups((TRT_TW >> m).div_ceil(8), (TRT_TH >> m).div_ceil(8), chunk.min(ntile - z));
                }
                self.queue.submit([enc.finish()]);
                self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
                z += chunk;
            }
            let d = [dim0[0] >> m, dim0[1] >> m];
            let mut enc = self.device.create_command_encoder(&Default::default());
            enc.copy_buffer_to_texture(
                wgpu::TexelCopyBufferInfo { buffer: &self.trt_b, layout: wgpu::TexelCopyBufferLayout { offset: base * 4, bytes_per_row: Some(d[0] * 8), rows_per_image: Some(d[1]) } },
                wgpu::TexelCopyTextureInfo { texture: &self.trt_tex, mip_level: m, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                wgpu::Extent3d { width: d[0], height: d[1], depth_or_array_layers: 1 },
            );
            self.queue.submit([enc.finish()]);
            self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
            base += d[0] as u64 * d[1] as u64 * 2;
        }
        t0.elapsed().as_secs_f64()
    }
    fn bake_light_set(&self, u: &Uni, m0: usize, solo: bool) -> f64 {
        let t0 = std::time::Instant::now();
        for m in m0..NMIP {
            let dims = [self.atlas_dims[0] >> m, self.atlas_dims[1] >> m, self.atlas_dims[2] >> m];
            let chunk = 16u32;
            let mut z = 0;
            while z < dims[2] {
                let mut uk = *u;
                self.fill(&mut uk);
                uk.misc[2] = if solo { 1 << 22 } else { 0 };
                uk.atlas[3] = m as f32;
                uk.lodp[0] = z as f32;
                self.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(&uk));
                let mut enc = self.device.create_command_encoder(&Default::default());
                {
                    let mut cp = enc.begin_compute_pass(&Default::default());
                    cp.set_pipeline(&self.p_light);
                    cp.set_bind_group(0, self.bg.as_ref().unwrap(), &[0]);
                    cp.dispatch_workgroups(dims[0].div_ceil(4), dims[1].div_ceil(4), chunk.min(dims[2] - z).div_ceil(4));
                }
                self.queue.submit([enc.finish()]);
                self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
                z += chunk;
            }
            let pitch = dims[0].div_ceil(64) * 64;
            let n = pitch as u64 * dims[1] as u64 * dims[2] as u64 * 4;
            let ext = wgpu::Extent3d { width: dims[0], height: dims[1], depth_or_array_layers: dims[2] };
            let mut enc = self.device.create_command_encoder(&Default::default());
            let set = if solo { [&self.light_s[0], &self.light_s[1], &self.light_s[2]] } else { [&self.light, &self.light_a, &self.light_b] };
            for (tex, off, bpt) in [(set[0], 0u64, 4u32), (set[1], n, 8), (set[2], 3 * n, 8)] {
                enc.copy_buffer_to_texture(
                    wgpu::TexelCopyBufferInfo { buffer: &self.lbuf, layout: wgpu::TexelCopyBufferLayout { offset: off, bytes_per_row: Some(pitch * bpt), rows_per_image: Some(dims[1]) } },
                    wgpu::TexelCopyTextureInfo { texture: tex, mip_level: m as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                    ext,
                );
            }
            self.queue.submit([enc.finish()]);
            self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        }
        if solo {
            return t0.elapsed().as_secs_f64();
        }
        // stand-mean ground sky visibility into fmeta[56].x
        let mut uk = *u;
        self.fill(&mut uk);
        uk.misc[2] = 0;
        self.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(&uk));
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut cp = enc.begin_compute_pass(&Default::default());
            cp.set_pipeline(&self.p_gsky);
            cp.set_bind_group(0, self.bg.as_ref().unwrap(), &[0]);
            cp.dispatch_workgroups(64, 1, 1);
        }
        enc.copy_buffer_to_buffer(&self.lbuf, 0, &self.read, 0, 4096 * 4);
        self.queue.submit([enc.finish()]);
        self.read.slice(..4096 * 4).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let v: Vec<f32> = bytemuck::cast_slice(&self.read.slice(..4096 * 4).get_mapped_range().unwrap()).to_vec();
        self.read.unmap();
        let gs = v.iter().map(|&x| x as f64).sum::<f64>() / v.len() as f64;
        self.queue.write_buffer(&self.fmeta, 56 * 16, bytemuck::cast_slice(&[gs as f32, 0.0, 0.0, 0.0]));
        eprintln!("ground sky visibility (stand mean) {gs:.4}");
        t0.elapsed().as_secs_f64()
    }

    /// Read the accumulation buffer, normalised by its sample count: per pixel
    /// [r, g, b, 1, coverage, sunlit-visible-ground, ground, 0].
    pub fn readback(&self) -> Vec<f32> {
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&self.accum, 0, &self.read, 0, (self.w * self.h) as u64 * 32);
        self.queue.submit([enc.finish()]);
        self.read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let mut v: Vec<f32> = bytemuck::cast_slice(&self.read.slice(..).get_mapped_range().unwrap()).to_vec();
        self.read.unmap();
        for px in v.chunks_mut(8) {
            let n = px[3].max(1e-9);
            for c in px.iter_mut() {
                *c /= n;
            }
        }
        v
    }

    /// One timed engine frame (heater untimed before it). Returns (engine ms, heater ms).
    pub fn timed_frame(&self, u: &Uni, heat: bool) -> (f64, f64) {
        let mut uk = *u;
        self.fill(&mut uk);
        uk.misc[3] = 0;
        self.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(&uk));
        self.queue.write_buffer(&self.heat_ub, 0, bytemuck::cast_slice(&[self.heat_iters.get(), 0, 0, 0]));
        let mut enc = self.device.create_command_encoder(&Default::default());
        if heat {
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("heat"), timestamp_writes: Some(wgpu::ComputePassTimestampWrites { query_set: &self.qs, beginning_of_pass_write_index: Some(2), end_of_pass_write_index: Some(3) }) });
            cp.set_pipeline(&self.heat);
            cp.set_bind_group(0, &self.heat_bg, &[]);
            cp.dispatch_workgroups(256, 1, 1);
        }
        let pre = self.pre_passes(&mut enc, &uk, 0, true);
        {
            let mut cp = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some("forest"), timestamp_writes: Some(wgpu::ComputePassTimestampWrites { query_set: &self.qs, beginning_of_pass_write_index: if pre { None } else { Some(0) }, end_of_pass_write_index: Some(1) }) });
            cp.set_pipeline(self.eng_pipe(u));
            cp.set_bind_group(0, self.bg.as_ref().unwrap(), &[0]);
            cp.dispatch_workgroups(self.w.div_ceil(8), self.h.div_ceil(8), 1);
        }
        let nq = if heat { 4 } else { 2 };
        enc.resolve_query_set(&self.qs, 0..nq, &self.ts_res, 0);
        enc.copy_buffer_to_buffer(&self.ts_res, 0, &self.ts_read, 0, 8 * nq as u64);
        self.queue.submit([enc.finish()]);
        self.ts_read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).unwrap();
        let t: Vec<u64> = bytemuck::cast_slice(&self.ts_read.slice(..).get_mapped_range().unwrap()).to_vec();
        self.ts_read.unmap();
        let ms = |a: u64, b: u64| b.saturating_sub(a) as f64 * self.ts_period / 1e6;
        let e = ms(t[0], t[1]);
        let mut hm = 0.0;
        if heat {
            hm = ms(t[2], t[3]).max(0.01);
            let k = (self.heat_ms / hm).clamp(0.5, 2.0);
            self.heat_iters.set(((self.heat_iters.get() as f64 * k) as u32).clamp(16, 400_000));
        }
        (e, hm)
    }
}

