//! `water.surface` (lake rows): one full-screen raster draw over `color.hdr` after the
//! material resolve and before `atmosphere.composite`, blended by the pixel's water
//! fraction (shaders/lakes.slang). Reads `vis.depth`, `light.sun_vis` and the
//! atmosphere's consumer set (sun and sky radiance).

use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3};
use stw_render_core::{ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, vis::VIS_DEPTH};

use crate::wave_pass::{WAVES_RANGE_M, WaveGpu, WavesPass};
use crate::waves::{Spectrum, WaveField, WaveInput, WaveTime};
use crate::{LakeBody, Region};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/lakes.spv"));
/// The shared pass name (ocean spec "Outputs"); this crate draws its lake rows.
pub const PASS_NAME: &str = "water.surface";
pub const COLOR_HDR: ResourceId = ResourceId::Shared("color.hdr");
pub const LIGHT_SUN_VIS: ResourceId = ResourceId::Transient("light.sun_vis");
/// Body rows on the GPU (ids 0..MAX_BODIES; row 0 is the ocean's, unused here).
pub const MAX_BODIES: usize = 32;
/// Shore distance unit in the GPU coverage texture's second channel (m per step).
pub const GPU_SHORE_UNIT_M: f32 = 50.0;
/// Footprints (m) over which the per-pixel shoreline hands over to the coverage pyramid:
/// terrain's data under the lakes is Copernicus at about 19 m (v4 level 19).
pub const FINE_FOOTPRINT_M: [f32; 2] = [20.0, 80.0];
/// Noise anchor of the gust field (planet-fixed): the Great Salt Lake's centre.
pub const ANCHOR_LATLON: (f64, f64) = (41.0, -112.5);
/// Gust modulation of the slope variance (zero-mean, relative). Unmeasured first cut;
/// README Decision 3 (gust patches); `wind` will supply the field.
pub const GUST_AMPLITUDE: f32 = 0.6;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct LakeFrame {
    inv_view_proj: [[f32; 4]; 4],
    cam: [f32; 4],
    up_c: [f32; 4],
    anchor_rel: [f32; 4],
    anchor_e: [f32; 4],
    anchor_n: [f32; 4],
    region: [f32; 4],
    region_size: [f32; 4],
    grid: [f32; 4],
    grid_size: [f32; 4],
    wind: [f32; 4],
    fine: [f32; 4],
    sun: [f32; 4],
    /// Explicit waves (water-lakes-0005 step B): (active body id or 0, 0, 0, 0).
    waves: [f32; 4],
    /// Camera minus the active body's wave anchor (m, ECEF axes).
    wave_rel: [f32; 4],
    wave_e: [f32; 4],
    wave_n: [f32; 4],
    /// Tile lengths of the cascades (m).
    wave_tile: [f32; 4],
    /// Slope variance of each cascade along and across the wind: (c0 up, c0 cross, c1 up,
    /// c1 cross), (c2 up, c2 cross, 0, 0).
    wave_var0: [f32; 4],
    wave_var1: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct LakeGpu {
    level: [f32; 4],
    rrs: [f32; 4],
    k: [f32; 4],
    bed: [f32; 4],
    /// (east, north m/s: the 10 m wind vector, toward), surfactant 0..1, slope variance factor
    wind: [f32; 4],
}

/// Per-frame inputs.
#[derive(Clone, Copy, Debug)]
pub struct LakeFrameInput {
    pub camera_ecef: DVec3,
    /// Camera-relative view-projection.
    pub view_proj: DMat4,
    /// Vertical field of view / image height (radians per pixel).
    pub px_angle: f64,
    pub sun_dir: DVec3,
    /// Apply `light.sun_vis`.
    pub sun_vis: bool,
    pub pre_exposure: f64,
    /// World month (1..=12): the level's seasonal anomaly.
    pub month: u32,
    /// Seconds of world time (waves and gusts move with it; reduced mod 2,048 s here).
    pub time_s: f64,
    /// World UTC hour of day (fractional): picks the hour in the wind climatology.
    pub utc_hour: f64,
}

struct Shared {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    atmo_layout: wgpu::BindGroupLayout,
    uniforms: wgpu::Buffer,
    bodies: wgpu::Buffer,
    body_tex: wgpu::TextureView,
    cov_tex: wgpu::TextureView,
    grid_tex: wgpu::TextureView,
    sampler: wgpu::Sampler,
    waves: Rc<WaveGpu>,
    repeat: wgpu::Sampler,
}

pub struct LakesPass {
    shared: Rc<Shared>,
    reads: &'static [ResourceId],
    bind: Option<(u64, wgpu::BindGroup, wgpu::BindGroup)>,
}

/// A body's wave anchor and texel centres, (lat, lon) in radians.
type BodyPoints = ((f64, f64), Vec<(f64, f64)>);
/// The active body's field: key (body, month, tenth of an hour), field, per-cascade slope
/// variance (along, across the wind).
type ActiveField = ((u32, u32, i64), WaveField, [[f64; 2]; 3]);
/// A field built on a worker thread: the active field plus its GPU mode table and the
/// build time (ms).
type BuiltField = (ActiveField, Vec<[u32; 4]>, f64);
/// Key of a field being built and the channel its result arrives on.
type PendingField = ((u32, u32, i64), std::sync::mpsc::Receiver<BuiltField>);

/// The handle the app keeps (per-frame inputs).
pub struct Lakes {
    shared: Rc<Shared>,
    pub region: Region,
    cov_mips: u32,
    fetch_med: Vec<[f32; crate::FETCH_DIRS]>,
    /// (month, tenth of an hour) the body table was last written for.
    rows_key: std::cell::Cell<(u32, i64)>,
    /// Per body: wave anchor (lat, lon, rad) and up to 4,096 texel centres (lat, lon, rad)
    /// for the nearest-body search.
    body_pts: Vec<BodyPoints>,
    /// The active body's field and its key (body, month, tenth of an hour).
    field: std::cell::RefCell<Option<ActiveField>>,
    /// Field being built on a worker thread (key, result channel). The render thread keeps
    /// drawing the current field until the new one arrives (no frame waits on a rebuild).
    pending: std::cell::RefCell<Option<PendingField>>,
    /// Frames seen (for the `STW_LAKES_WAVES_REBUILD=N` test hook).
    frames: std::cell::Cell<u64>,
}

/// Dominant-body mip chain: each parent texel takes the most frequent non-zero id of its
/// children (so a coarse pixel finds the body its coverage belongs to).
pub fn body_mips(w: usize, h: usize, base: &[u8]) -> Vec<(usize, usize, Vec<u8>)> {
    let mut out = vec![(w, h, base.to_vec())];
    while out.last().is_some_and(|(w, h, _)| *w > 1 || *h > 1) {
        let (pw, ph, p) = out.last().unwrap();
        let (pw, ph) = (*pw, *ph);
        let (nw, nh) = ((pw / 2).max(1), (ph / 2).max(1));
        let mut v = vec![0u8; nw * nh];
        for j in 0..nh {
            for i in 0..nw {
                let mut ids = [0u8; 9];
                let mut cnt = [0u8; 9];
                let mut n = 0;
                let yr = (2 * j).min(ph - 1)..if j + 1 == nh { ph } else { (2 * j + 2).min(ph) };
                for y in yr {
                    let xr = (2 * i).min(pw - 1)..if i + 1 == nw { pw } else { (2 * i + 2).min(pw) };
                    for x in xr {
                        let id = p[y * pw + x];
                        if id == 0 {
                            continue;
                        }
                        match ids[..n].iter().position(|&a| a == id) {
                            Some(k) => cnt[k] += 1,
                            None => {
                                ids[n] = id;
                                cnt[n] = 1;
                                n += 1;
                            }
                        }
                    }
                }
                if n > 0 {
                    let best = (0..n).max_by_key(|&k| (cnt[k], std::cmp::Reverse(ids[k]))).unwrap();
                    v[j * nw + i] = ids[best];
                }
            }
        }
        out.push((nw, nh, v));
    }
    out
}

/// Area-mean mip chain of interleaved u8 channels (same rule as `stw-snow-ice`): parent
/// = rounded mean of its children, odd edges folding in the third child, so every
/// source texel counts once and coverage aggregates exactly up to rounding.
pub fn mean_mips(w: usize, h: usize, ch: usize, base: &[u8]) -> Vec<(usize, usize, Vec<u8>)> {
    let mut out = vec![(w, h, base.to_vec())];
    while out.last().is_some_and(|(w, h, _)| *w > 1 || *h > 1) {
        let (pw, ph, p) = out.last().unwrap();
        let (pw, ph) = (*pw, *ph);
        let (nw, nh) = ((pw / 2).max(1), (ph / 2).max(1));
        let span = |i: usize, n: usize, pn: usize| {
            let lo = (2 * i).min(pn - 1);
            let hi = if i + 1 == n { pn } else { (2 * i + 2).min(pn) };
            lo..hi
        };
        let mut v = vec![0u8; nw * nh * ch];
        for j in 0..nh {
            for i in 0..nw {
                for c in 0..ch {
                    let (mut s, mut n) = (0u32, 0u32);
                    for y in span(j, nh, ph) {
                        for x in span(i, nw, pw) {
                            s += p[(y * pw + x) * ch + c] as u32;
                            n += 1;
                        }
                    }
                    v[(j * nw + i) * ch + c] = ((s + n / 2) / n) as u8;
                }
            }
        }
        out.push((nw, nh, v));
    }
    out
}

fn upload(gpu: &GpuContext, label: &str, format: wgpu::TextureFormat, bpp: usize, levels: &[(usize, usize, Vec<u8>)]) -> wgpu::TextureView {
    let t = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: levels[0].0 as u32, height: levels[0].1 as u32, depth_or_array_layers: 1 },
        mip_level_count: levels.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for (mip, (w, h, data)) in levels.iter().enumerate() {
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &t, mip_level: mip as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            data,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some((w * bpp) as u32), rows_per_image: Some(*h as u32) },
            wgpu::Extent3d { width: *w as u32, height: *h as u32, depth_or_array_layers: 1 },
        );
    }
    t.create_view(&Default::default())
}

/// Bottom albedo per IOP set (lakebed_class pages do not exist yet): oolitic sand for
/// the Great Salt Lake (bright, about 0.3; UNVERIFIED), silt for Utah Lake, rock for tarns.
fn bottom_albedo(set: &str) -> [f32; 3] {
    match set {
        s if s.starts_with("gsl") => [0.32, 0.30, 0.26],
        s if s.starts_with("utah") => [0.14, 0.13, 0.11],
        _ => [0.12, 0.12, 0.11],
    }
}

/// Median fetch (m) per body and fetch direction (wind blowing toward azimuth 22.5 deg x d),
/// over the body's half-resolution fetch texels: the fetch the body's slope variance uses.
fn fetch_medians(r: &Region) -> Vec<[f32; crate::FETCH_DIRS]> {
    let mut per: Vec<Vec<[u16; crate::FETCH_DIRS]>> = vec![Vec::new(); MAX_BODIES];
    for y in 0..r.fetch_rows {
        for x in 0..r.fetch_cols {
            let id = r.body[(2 * y).min(r.rows - 1) * r.cols + (2 * x).min(r.cols - 1)] as usize;
            if id == 0 || id >= MAX_BODIES {
                continue;
            }
            let base = (y * r.fetch_cols + x) * crate::FETCH_DIRS;
            let mut f = [0u16; crate::FETCH_DIRS];
            f.copy_from_slice(&r.fetch[base..base + crate::FETCH_DIRS]);
            per[id].push(f);
        }
    }
    per.into_iter()
        .map(|mut v| {
            let mut out = [0.0f32; crate::FETCH_DIRS];
            if v.is_empty() {
                return out;
            }
            for (d, o) in out.iter_mut().enumerate() {
                let mid = v.len() / 2;
                v.select_nth_unstable_by_key(mid, |f| f[d]);
                *o = v[mid][d] as f32 * crate::FETCH_UNIT_M as f32;
            }
            out
        })
        .collect()
}

/// Wind per body for the world hour: the climatology (or STW_LAKES_WIND="E,N", m/s, for
/// scoring), its fetch along the wind, and the fetch-limited slope variance factor.
fn body_wind(b: &LakeBody, utc_hour: f64, fetch: &[f32; crate::FETCH_DIRS]) -> [f32; 4] {
    let envf = |k: &str| std::env::var(k).ok().and_then(|v| v.parse::<f64>().ok());
    let ov: Vec<f64> = std::env::var("STW_LAKES_WIND").ok().map_or(vec![], |v| v.split(',').filter_map(|x| x.parse().ok()).collect());
    let (e, n) = if ov.len() == 2 {
        (ov[0], ov[1])
    } else {
        let (sp, to) = crate::wind::june_wind(crate::wind::lake_key(b), utc_hour);
        (sp * to.sin(), sp * to.cos())
    };
    let sp = e.hypot(n);
    let d = (e.atan2(n).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * crate::FETCH_DIRS as f64).round() as usize % crate::FETCH_DIRS;
    let factor = crate::wind::fetch_factor(sp, fetch[d].max(1.0) as f64) * envf("STW_LAKES_MSS_SCALE").unwrap_or(1.0);
    [e as f32, n as f32, envf("STW_LAKES_SURFACTANT").unwrap_or(0.0) as f32, factor as f32]
}

fn body_rows(bodies: &[LakeBody], month: u32, utc_hour: f64, fetch: &[[f32; crate::FETCH_DIRS]]) -> Result<Vec<LakeGpu>, String> {
    let mut rows = vec![LakeGpu::zeroed(); MAX_BODIES];
    for b in bodies {
        let (rrs, k) = crate::band_optics(&b.iop_set)?;
        let alb = bottom_albedo(&b.iop_set);
        let anom = b.monthly_anomaly_m[(month.clamp(1, 12) - 1) as usize] as f32;
        let row = rows.get_mut(b.id as usize).ok_or(format!("body id {} >= {MAX_BODIES}", b.id))?;
        *row = LakeGpu {
            level: [b.level_m as f32, anom, b.grid.is_some() as u32 as f32, b.kind.code() as f32],
            rrs: [rrs[0], rrs[1], rrs[2], b.n_water],
            k: [k[0], k[1], k[2], b.max_depth_m],
            bed: [b.bed_slope, alb[0], alb[1], alb[2]],
            wind: body_wind(b, utc_hour, &fetch[b.id as usize]),
        };
    }
    Ok(rows)
}

impl Lakes {
    /// Uploads the region (body ids with dominant-body mips, coverage and shore distance
    /// with area-mean mips, the level grid, the body table) and adds the pass.
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph, region: Region) -> Result<Self, String> {
        let dev = &gpu.device;
        let vis = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let tex = |binding, sample_type| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: vis,
            ty: wgpu::BindingType::Texture { sample_type, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        use wgpu::TextureSampleType as T;
        let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(PASS_NAME),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: vis,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                tex(1, T::Float { filterable: false }), // vis.depth (depth-only view read as float, as celestial does)
                tex(2, T::Float { filterable: false }),
                tex(3, T::Uint),
                tex(4, T::Float { filterable: true }),
                wgpu::BindGroupLayoutEntry { binding: 5, visibility: vis, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
                tex(6, T::Float { filterable: false }),
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: vis,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: vis,
                    ty: wgpu::BindingType::Texture { sample_type: T::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry { binding: 9, visibility: vis, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let atmo_layout = stw_atmosphere::sky_pass::consumer_layout(dev);
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(PASS_NAME), bind_group_layouts: &[Some(&layout), Some(&atmo_layout)], ..Default::default() });
        let module = gpu.shader_module(PASS_NAME, SPIRV);
        let pipeline = dev.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(PASS_NAME),
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &module, entry_point: Some("vs_full"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs_lakes"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    // Water over the resolved surface by its fraction; alpha (rod channel,
                    // ADR 0013) kept.
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::SrcAlpha, dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha, operation: wgpu::BlendOperation::Add },
                        alpha: wgpu::BlendComponent { src_factor: wgpu::BlendFactor::Zero, dst_factor: wgpu::BlendFactor::One, operation: wgpu::BlendOperation::Add },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniforms = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water_lakes.frame"),
            size: std::mem::size_of::<LakeFrame>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bodies = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water.body_table (lakes)"),
            size: (MAX_BODIES * std::mem::size_of::<LakeGpu>()) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let fetch_med = fetch_medians(&region);
        for b in &region.bodies {
            let w = body_wind(b, 18.0, &fetch_med[b.id as usize]);
            eprintln!("stw: lake {} wind at 18 UTC {:.1} m/s ({}), slope variance factor {:.3}", b.name, w[0].hypot(w[1]), crate::wind::lake_key(b), w[3]);
        }
        gpu.queue.write_buffer(&bodies, 0, bytemuck::cast_slice(&body_rows(&region.bodies, region.month, 18.0, &fetch_med)?));
        let (w, h) = (region.cols, region.rows);
        let body_tex = upload(gpu, "water_lakes.body", wgpu::TextureFormat::R8Uint, 1, &body_mips(w, h, &region.body));
        let rg: Vec<u8> = region
            .coverage
            .iter()
            .zip(&region.shore)
            .flat_map(|(&c, &s)| {
                let d = (-(s as f32) * crate::SHORE_UNIT_M as f32).max(0.0);
                [c, (d / GPU_SHORE_UNIT_M).round().min(255.0) as u8]
            })
            .collect();
        let cov_levels = mean_mips(w, h, 2, &rg);
        let cov_mips = cov_levels.len() as u32;
        let cov_tex = upload(gpu, "water_lakes.coverage", wgpu::TextureFormat::Rg8Unorm, 2, &cov_levels);
        let grid = region.bodies.iter().find_map(|b| b.grid.clone());
        let (gw, gh, gdata) = match &grid {
            Some(g) => (g.cols, g.rows, g.h.iter().map(|&x| x as f32).collect::<Vec<f32>>()),
            None => (1, 1, vec![0.0]),
        };
        let grid_tex = upload(gpu, "water_lakes.level_grid", wgpu::TextureFormat::R32Float, 4, &[(gw, gh, bytemuck::cast_slice(&gdata).to_vec())]);
        let sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("water_lakes.linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let repeat = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("water_lakes.repeat"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let waves = Rc::new(WaveGpu::new(gpu));
        graph.add_pass(Box::new(WavesPass { gpu: waves.clone() }));
        let body_pts = body_points(&region);
        let shared = Rc::new(Shared { pipeline, layout, atmo_layout, uniforms, bodies, body_tex, cov_tex, grid_tex, sampler, waves, repeat });
        let mut reads = vec![VIS_DEPTH, LIGHT_SUN_VIS];
        reads.extend_from_slice(stw_atmosphere::sky_pass::CONSUMER_READS);
        graph.add_pass(Box::new(LakesPass { shared: shared.clone(), reads: Box::leak(reads.into_boxed_slice()), bind: None }));
        Ok(Lakes { shared, region, cov_mips, fetch_med, rows_key: std::cell::Cell::new((0, -1)), body_pts, field: std::cell::RefCell::new(None), pending: std::cell::RefCell::new(None), frames: std::cell::Cell::new(0) })
    }

    /// Per-frame uniforms (and the body table when the month changes the anomaly).
    pub fn set_frame(&self, gpu: &GpuContext, f: &LakeFrameInput) {
        let r = &self.region;
        let mut u = LakeFrame::zeroed();
        u.inv_view_proj = f.view_proj.inverse().as_mat4().to_cols_array_2d();
        let c = f.camera_ecef;
        let (lat, lon, hc) = stw_planet_shape::ecef_to_geodetic(c);
        let up = stw_planet_shape::normal_from_geodetic(lat, lon);
        // Radius of curvature: prime vertical N at the camera's latitude (WGS84).
        let e2 = 0.006_694_379_990_14;
        let rn = 6_378_137.0 / (1.0 - e2 * lat.sin().powi(2)).sqrt();
        u.cam = [c.x as f32, c.y as f32, c.z as f32, hc as f32];
        u.up_c = [up.x as f32, up.y as f32, up.z as f32, (rn + hc) as f32];
        let (alat, alon) = (ANCHOR_LATLON.0.to_radians(), ANCHOR_LATLON.1.to_radians());
        let anchor = stw_planet_shape::geodetic_to_ecef(alat, alon, 0.0);
        let ae = DVec3::new(-alon.sin(), alon.cos(), 0.0);
        let au = stw_planet_shape::normal_from_geodetic(alat, alon);
        let an = au.cross(ae);
        let d = c - anchor;
        u.anchor_rel = [d.x as f32, d.y as f32, d.z as f32, f.time_s.rem_euclid(2048.0) as f32];
        u.anchor_e = [ae.x as f32, ae.y as f32, ae.z as f32, f.pre_exposure as f32];
        u.anchor_n = [an.x as f32, an.y as f32, an.z as f32, f.px_angle as f32];
        let texel_m = (r.step_deg * 111_195.0) as f32;
        u.region = [r.north as f32, r.west as f32, (1.0 / r.step_deg) as f32, texel_m];
        u.region_size = [r.cols as f32, r.rows as f32, self.cov_mips as f32, GPU_SHORE_UNIT_M];
        if let Some(g) = r.bodies.iter().find_map(|b| b.grid.as_ref()) {
            u.grid = [g.north as f32, g.west as f32, (1.0 / g.step_deg) as f32, g.cols as f32];
            u.grid_size = [g.rows as f32, 0.0, 0.0, 0.0];
        }
        u.wind = [0.0, 0.0, 0.0, GUST_AMPLITUDE]; // per-body wind lives in the body table
        // Debug views: STW_LAKES_DEBUG=1 water fraction in magenta; =2 the water painted as a
        // Lambertian surface of reflectance pi x STW_LAKES_REF="R,G,B[,scale]" (Rrs, 1/sr)
        // under the same irradiance, for scoring the render against satellite colour
        // (tools/colour_render.py).
        let debug: f32 = std::env::var("STW_LAKES_DEBUG").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let refv: Vec<f32> = std::env::var("STW_LAKES_REF").ok().map_or(vec![], |v| v.split(',').filter_map(|x| x.parse().ok()).collect());
        let scale = refv.get(3).copied().unwrap_or(1.0);
        u.fine = [FINE_FOOTPRINT_M[0], FINE_FOOTPRINT_M[1], debug, 0.0];
        if refv.len() >= 3 {
            u.grid_size[1..4].copy_from_slice(&[refv[0] * scale, refv[1] * scale, refv[2] * scale]);
        }
        let s = f.sun_dir;
        u.sun = [s.x as f32, s.y as f32, s.z as f32, f.sun_vis as u32 as f32];
        self.set_waves(gpu, f, lat, lon, &mut u);
        gpu.queue.write_buffer(&self.shared.uniforms, 0, bytemuck::bytes_of(&u));
        // Body table: level anomaly for the world month (the coverage raster stays the
        // build's) and wind for the world hour, rewritten every 6 minutes of world time.
        let key = (f.month, (f.utc_hour.rem_euclid(24.0) * 10.0).floor() as i64);
        if key != self.rows_key.get() {
            if let Ok(rows) = body_rows(&r.bodies, f.month, f.utc_hour, &self.fetch_med) {
                gpu.queue.write_buffer(&self.shared.bodies, 0, bytemuck::cast_slice(&rows));
            }
            self.rows_key.set(key);
        }
    }
}

impl Lakes {
    /// Explicit waves: picks the nearest body within `WAVES_RANGE_M` (none when
    /// `STW_LAKES_WAVES=0` or the wind is under 1 m/s), rebuilds its field when the body or
    /// the body table's wind changes, and writes the wave uniforms. The wave time is the
    /// world time in integer microseconds reduced mod 2,048 s (`WaveTime`).
    fn set_waves(&self, gpu: &GpuContext, f: &LakeFrameInput, lat: f64, lon: f64, u: &mut LakeFrame) {
        let wg = &self.shared.waves;
        let on = std::env::var("STW_LAKES_WAVES").map_or(true, |v| v != "0");
        let (_, _, hc) = stw_planet_shape::ecef_to_geodetic(f.camera_ecef);
        let mut best = (f64::INFINITY, 0usize);
        for (i, (_, pts)) in self.body_pts.iter().enumerate() {
            for &(plat, plon) in pts {
                let dn = (plat - lat) * 6_371_000.0;
                let de = (plon - lon) * 6_371_000.0 * lat.cos();
                let d2 = dn * dn + de * de;
                if d2 < best.0 {
                    best = (d2, i);
                }
            }
        }
        let body = &self.region.bodies[best.1];
        let level = body.level_m;
        let dist = (best.0 + (hc - level).powi(2)).sqrt();
        // Test hook: STW_LAKES_WAVES_REBUILD=N forces a rebuild every N frames (measures the
        // frame time through rebuilds).
        let frame = self.frames.get();
        self.frames.set(frame + 1);
        let epoch = std::env::var("STW_LAKES_WAVES_REBUILD").ok().and_then(|v| v.parse::<u64>().ok()).filter(|&n| n > 0).map_or(0, |n| frame / n);
        let key = (body.id as u32, f.month, (f.utc_hour.rem_euclid(24.0) * 10.0).floor() as i64 + 1000 * epoch as i64);
        let wind = body_wind(body, f.utc_hour, &self.fetch_med[body.id as usize]);
        let sp = (wind[0] as f64).hypot(wind[1] as f64);
        if !on || dist > WAVES_RANGE_M || sp < 1.0 {
            wg.active.set(0);
            return;
        }
        // Rebuild off the render thread: start a worker when the wanted field differs from
        // both the current and the pending one; swap it in when it arrives.
        let mut cache = self.field.borrow_mut();
        let mut pending = self.pending.borrow_mut();
        let have = cache.as_ref().map(|c| c.0);
        if have != Some(key) && pending.as_ref().map(|p| p.0) != Some(key) {
            let fetch = self.fetch_med[body.id as usize];
            let (name, bid, depth) = (body.name.clone(), body.id as u32, body.max_depth_m as f64);
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let t0 = std::time::Instant::now();
                let (e, n) = (wind[0] as f64, wind[1] as f64);
                let d = (e.atan2(n).rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * crate::FETCH_DIRS as f64).round() as usize % crate::FETCH_DIRS;
                let mut sp_fit = Spectrum::fit(WaveInput { u10: sp, wind_dir: n.atan2(e), fetch_m: fetch[d].max(10.0) as f64, depth_m: depth, body: bid });
                let tot = stw_ocean::brdf::slope_variance_total([wind[0], wind[1]], wind[2]);
                sp_fit.set_budget([tot[0] as f64 * wind[3] as f64, tot[1] as f64 * wind[3] as f64]);
                let field = WaveField::new(sp_fit);
                let var = [field.slope_var(0), field.slope_var(1), field.slope_var(2)];
                let modes = field.gpu_modes();
                let ms = t0.elapsed().as_secs_f64() * 1e3;
                eprintln!(
                    "stw: waves for {name} at {sp:.1} m/s, fetch {:.0} m, tiles {:.1} / {:.2} / {:.3} m, resolved slope variance {:.4} of {:.4}, built in {ms:.0} ms (worker thread)",
                    fetch[d],
                    field.cascades[0].l,
                    field.cascades[1].l,
                    field.cascades[2].l,
                    var.iter().map(|v| v[0] + v[1]).sum::<f64>(),
                    (tot[0] + tot[1]) as f64 * wind[3] as f64
                );
                let _ = tx.send(((key, field, var), modes, ms));
            });
            *pending = Some((key, rx));
        }
        if let Some((_, rx)) = pending.as_ref()
            && let Ok((af, modes, _)) = rx.try_recv()
        {
            wg.upload_modes(gpu, &modes);
            *cache = Some(af);
            *pending = None;
        }
        // Draw the current field only while it belongs to this body (an older hour of the
        // same body is fine until its replacement arrives).
        if cache.as_ref().is_none_or(|c| c.0.0 != body.id as u32) {
            wg.active.set(0);
            return;
        }
        let (_, field, var) = cache.as_ref().unwrap();
        let ticks = (f.time_s * 1e6).round() as i64;
        wg.set_frame(gpu, field, WaveTime::from_ticks(ticks));
        wg.active.set(body.id as u32);
        let ((alat, alon), _) = self.body_pts[best.1];
        let anchor = stw_planet_shape::geodetic_to_ecef(alat, alon, level);
        let ae = DVec3::new(-alon.sin(), alon.cos(), 0.0);
        let an = stw_planet_shape::normal_from_geodetic(alat, alon).cross(ae);
        let r = f.camera_ecef - anchor;
        u.waves = [body.id as f32, 0.0, 0.0, 0.0];
        u.wave_rel = [r.x as f32, r.y as f32, r.z as f32, 0.0];
        u.wave_e = [ae.x as f32, ae.y as f32, ae.z as f32, 0.0];
        u.wave_n = [an.x as f32, an.y as f32, an.z as f32, 0.0];
        let l = |c: usize| field.cascades[c].l as f32;
        u.wave_tile = [l(0), l(1), l(2), 0.0];
        u.wave_var0 = [var[0][0] as f32, var[0][1] as f32, var[1][0] as f32, var[1][1] as f32];
        u.wave_var1 = [var[2][0] as f32, var[2][1] as f32, 0.0, 0.0];
    }
}

/// Per body (in `region.bodies` order): the wave anchor (centroid of its texels) and up to
/// 4,096 texel centres, all (lat, lon) in radians.
fn body_points(r: &Region) -> Vec<BodyPoints> {
    r.bodies
        .iter()
        .map(|b| {
            let texels: Vec<(usize, usize)> = (0..r.rows).flat_map(|y| (0..r.cols).map(move |x| (x, y))).filter(|&(x, y)| r.body[y * r.cols + x] == b.id).collect();
            let ll = |&(x, y): &(usize, usize)| ((r.north - (y as f64 + 0.5) * r.step_deg).to_radians(), (r.west + (x as f64 + 0.5) * r.step_deg).to_radians());
            let n = texels.len().max(1) as f64;
            let c = texels.iter().map(ll).fold((0.0, 0.0), |a, p| (a.0 + p.0 / n, a.1 + p.1 / n));
            let stride = texels.len().div_ceil(4096).max(1);
            (c, texels.iter().step_by(stride).map(ll).collect())
        })
        .collect()
}

impl Pass for LakesPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: PASS_NAME, kind: PassKind::Raster(RasterTargets { color: &[ColorTarget { id: COLOR_HDR, clear: None }], depth: None }), reads: self.reads, writes: &[], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        let res = ctx.resources;
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let tv = wgpu::BindingResource::TextureView;
            let depth = res.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let own = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(PASS_NAME),
                layout: &sh.layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: sh.uniforms.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: tv(&depth) },
                    wgpu::BindGroupEntry { binding: 2, resource: tv(res.view(LIGHT_SUN_VIS)) },
                    wgpu::BindGroupEntry { binding: 3, resource: tv(&sh.body_tex) },
                    wgpu::BindGroupEntry { binding: 4, resource: tv(&sh.cov_tex) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&sh.sampler) },
                    wgpu::BindGroupEntry { binding: 6, resource: tv(&sh.grid_tex) },
                    wgpu::BindGroupEntry { binding: 7, resource: sh.bodies.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 8, resource: tv(&sh.waves.slopes) },
                    wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::Sampler(&sh.repeat) },
                ],
            });
            let atmo = stw_atmosphere::sky_pass::consumer_bind_group(ctx.gpu, res, &sh.atmo_layout);
            self.bind = Some((ctx.generation, own, atmo));
        }
        let (_, own, atmo) = self.bind.as_ref().unwrap();
        let mut r = ctx.raster();
        r.set_pipeline(&sh.pipeline);
        r.set_bind_group(0, own, &[]);
        r.set_bind_group(1, atmo, &[]);
        r.draw(0..3, 0..1);
    }
}
