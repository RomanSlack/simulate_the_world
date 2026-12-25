//! clouds-0006 bench: the three cloud passes in a render-core frame graph with the layers The
//! Dive shows around them (terrain GPU-driven, the app's material-resolve stand-in, the
//! atmosphere), wired the way apps/stw wires them. Reads $STW_DATA (terrain pages, the ERA5
//! snapshot); writes to $STW_DATA/derived/clouds/bench/<mode>/.
//!
//! ```text
//! clouds_bench calibrate                 full-globe calibration into the cache (CPU, minutes)
//! clouds_bench time --path P [--quick] [--per-pass] [--ballast N] [--from F] [--to F]
//!     per-frame GPU time of the `clouds` group by height band (camera above 1 km / at or
//!     below, above ground), non-finite pixels per frame, nvidia-smi clocks.
//!     P: a bench/paths name, or `flythrough` (the clouds-flythrough stand-in below).
//!     Run under tools/gpu-lock (exclusive) when the timings are reported.
//! clouds_bench shots                     gallery stills (PPM) with color.hdr hashes
//! clouds_bench temporal [--stride N] [--samples N] [--quick]
//!     clouds.temporal_err inputs: temporal and no-history frames of the flythrough against a
//!     converged reference (whole ray, N jittered samples, no reprojection). PPM pairs; FLIP
//!     in tools/bench_images.py.
//! clouds_bench parity [--n N]            texture backend (field_probe) vs CPU density
//! clouds_bench parity --full [--n N]     in-cloud extinction the march divides by, fine shapes
//! clouds_bench parity --baked [--n N] [--h M] [--lat D --lon D]
//!     clouds-0010: the density the march sees (baked clipmap, else direct) vs the CPU density
//!     at the same footprint, at points along view rays from a camera M m above Twin Peaks
//! clouds_bench shadow [--utc-hour H] [--n N]
//!     clouds-0016 (ADR 0037): `clouds.sun_transmittance` at the owner view vs the CPU density
//!     marched along the sun from N random ground points within 40 km, looked up through the
//!     published mapping the way lighting-gi's `sun_vis.slang` does (bilinear, clamped).
//! ```
//! Common: `--snapshot FILE` (default era5-2012-06-25T18), `--pre X` (pre_exposure, default 1).

use std::collections::BTreeMap;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use glam::{DMat3, DVec3, UVec2};
use stw_atmosphere::AtmosphereParams;
use stw_atmosphere::lut_pass::{self, LutPass};
use stw_atmosphere::sky_pass::{self, SharedSkyState};
use stw_celestial::{EarthOrientation, SkyState, Tt};
use stw_clouds::field::CloudField;
use stw_clouds::pass::{self, CloudFrameInput, CloudSettings, MarchMode, SharedCloudState};
use stw_clouds::snapshot::NLON;
use stw_clouds::{CloudNoise, CloudParams, NP_WORLD_SEED, Snapshot, cloud_density, layer_seed};
use stw_core_coords::{CameraState as CoreCamera, near_plane, view_proj_rte_f64};
use stw_flight_camera::path::{PathFile, evaluate_path_with};
use stw_flight_camera::{DistanceSource, SurfaceQuery};
use stw_planet_shape::{ecef_to_geodetic, geodetic_to_ecef, normal_from_geodetic};
use stw_render_core::testing::BusyPass;
use stw_render_core::{ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, TimingMode};
use stw_terrain::gpu::{Budget, Look, TerrainGpu};
use stw_terrain::{SelectParams, Terrain};

const W: u32 = 1920;
const H: u32 = 1080;
const COLOR_HDR: ResourceId = pass::COLOR_HDR;
const VIS_DEPTH: ResourceId = pass::VIS_DEPTH;
const SURFACE_LDR: ResourceId = ResourceId::Shared("bench.surface_ldr");
const NF_COUNTS: ResourceId = ResourceId::Shared("bench.nonfinite");
const BALLAST: ResourceId = ResourceId::Shared("bench.ballast");
const NF_SLOTS: u64 = 8192;
/// The snapshot's valid time (the sun is computed for it; the path's sim time advects the noise).
const SNAPSHOT_UTC: (i32, u32, u32, u32, u32, f64) = (2012, 6, 25, 18, 0, 0.0);
/// Twin Peaks summit (the Dive's target).
const TWIN_PEAKS: (f64, f64) = (40.5958, -111.7311);
/// apps/stw's terrain shading constants (engine.rs), so the ground looks as in the app.
const SKY_TINT: [f32; 3] = [0.30, 0.36, 0.45];
const SKY_AMBIENT: f32 = 0.33;

fn data_dir() -> PathBuf {
    std::env::var_os("STW_DATA").map(Into::into).unwrap_or_else(|| "/data/stw".into())
}

fn threads() -> usize {
    std::env::var("STW_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or_else(|| std::thread::available_parallelism().map(|n| n.get()).unwrap_or(8))
}

struct Args(Vec<String>);

impl Args {
    fn val(&self, name: &str) -> Option<String> {
        self.0.iter().position(|a| a == name).and_then(|i| self.0.get(i + 1)).cloned()
    }
    fn num<T: std::str::FromStr>(&self, name: &str, default: T) -> T {
        self.val(name).and_then(|s| s.parse().ok()).unwrap_or(default)
    }
    fn flag(&self, name: &str) -> bool {
        self.0.iter().any(|a| a == name)
    }
}

// ------------------------------------------------------------------------- world loading

/// The calibrated snapshot and the noise (calibration cached under derived/clouds/calibration).
fn load_clouds(args: &Args) -> (Snapshot, Arc<CloudNoise>) {
    let path = args.val("--snapshot").map(PathBuf::from).unwrap_or_else(|| data_dir().join("derived/clouds/snapshots/era5-2012-06-25T18.stwc"));
    let t0 = Instant::now();
    let mut s = Snapshot::read_file(&path).unwrap_or_else(|e| panic!("read {}: {e:?}", path.display()));
    let noise = CloudNoise::new(&layer_seed(NP_WORLD_SEED));
    eprintln!("{}: snapshot and noise in {:.1} s", s.id, t0.elapsed().as_secs_f64());
    let t1 = Instant::now();
    let cached = stw_clouds::calibrate::calibrate_cached(&mut s, &noise, &data_dir().join("derived/clouds/calibration"), 4, threads()).expect("calibration cache");
    eprintln!("calibration {} in {:.1} s", if cached { "loaded from cache" } else { "solved" }, t1.elapsed().as_secs_f64());
    (s, Arc::new(noise))
}

struct TerrainSurface(Arc<Terrain>);

impl SurfaceQuery for TerrainSurface {
    fn distance(&self, p: DVec3) -> Option<(f64, DistanceSource)> {
        let (lat, lon, h) = ecef_to_geodetic(p);
        let ground = self.0.height_at(lat.to_degrees(), lon.to_degrees(), 32).0;
        Some((h - ground, DistanceSource::Terrain))
    }
}

/// One frame of a camera path.
#[derive(Clone, Copy)]
struct Shot {
    cam: CoreCamera,
    /// Height above the terrain (m).
    agl: f64,
    /// Sim time since the path start (s).
    t_s: f64,
    /// Camera velocity, ECEF (m/s).
    vel: DVec3,
}

fn ground_height(t: &Terrain, p: DVec3) -> f64 {
    let (lat, lon, _) = ecef_to_geodetic(p);
    t.height_at(lat.to_degrees(), lon.to_degrees(), 32).0
}

fn look_cam(pos: DVec3, dir: DVec3, fov_deg: f64, agl: f64) -> CoreCamera {
    let (lat, lon, _) = ecef_to_geodetic(pos);
    let up = normal_from_geodetic(lat, lon);
    CoreCamera::look_to(pos, dir, up, fov_deg.to_radians(), UVec2::new(W, H), near_plane(agl.max(0.1)))
}

fn path_shots(name: &str, terrain: &Arc<Terrain>) -> Vec<Shot> {
    let file = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../bench/paths")).join(format!("{name}.path.toml"));
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("read {}: {e}", file.display()));
    let planet = stw_flight_camera::planet::by_name("wgs84").expect("wgs84");
    let path = PathFile::parse_with_planet(&text, planet).unwrap_or_else(|e| panic!("parse {}: {e}", file.display()));
    let surface = TerrainSurface(terrain.clone());
    (0..path.frame_count())
        .map(|f| {
            let cs = evaluate_path_with(&path, f, &surface);
            let cam = CoreCamera {
                pos: cs.position,
                rot: cs.orientation,
                fov_y: cs.fov_y_rad as f64,
                viewport: UVec2::new(W, H),
                near: cs.near_m,
                cell: [0; 3],
                in_cell: DVec3::ZERO,
            };
            Shot { cam, agl: cs.d_raw_m, t_s: f as f64 / 100.0, vel: cs.velocity }
        })
        .collect()
}

/// Local east, north, up at a position.
fn enu(p: DVec3) -> (DVec3, DVec3, DVec3) {
    let (lat, lon, _) = ecef_to_geodetic(p);
    let b: DMat3 = stw_planet_shape::enu_basis(normal_from_geodetic(lat, lon));
    (b.x_axis, b.y_axis, b.z_axis)
}

/// Stand-in for bench's proposed `clouds-flythrough` (spec "Metrics"): descent at
/// k = 0.46 /s onto the densest cloud near Twin Peaks (30 km to 0 along a line that flattens
/// from 30 to 0 deg), 3 s level inside it at 447 m/s, then 1 s at 13.4 km/s (R_max at 3 km).
/// The leg is chosen with the CPU density: the start point and heading (8 directions) with
/// the most extinction along the 447 m/s leg. Returns the shots and (leg start, heading).
fn flythrough(s: &Snapshot, noise: &CloudNoise, terrain: &Terrain) -> (Vec<Shot>, DVec3, DVec3) {
    let p = CloudParams::default();
    // densest node within 1 deg of Twin Peaks (cover x water path, any layer, base above ground)
    let mut best = (0.0f64, 0usize, 0usize, 0usize);
    let i_c = ((90.0 - TWIN_PEAKS.0) / 0.25).round() as i64;
    let j_c = (TWIN_PEAKS.1.rem_euclid(360.0) / 0.25).round() as i64;
    for di in -4..=4 {
        for dj in -4..=4 {
            let (i, j) = ((i_c + di) as usize, (j_c + dj).rem_euclid(NLON as i64) as usize);
            let k = i * NLON + j;
            for (l, g) in s.layers.iter().enumerate() {
                let score = (g.cover[k] as f64) * (g.water_path_g_m2[k] as f64);
                if score > best.0 {
                    best = (score, l, i, j);
                }
            }
        }
    }
    let (_, l, i, j) = best;
    let k = i * NLON + j;
    let g = &s.layers[l];
    let z = 0.5 * (g.base_m[k] + g.top_m[k]) as f64;
    let (lat0, lon0) = (90.0 - i as f64 * 0.25, j as f64 * 0.25);
    eprintln!("flythrough: layer {l} node {lat0:.2} N {lon0:.2} E cover {:.2} wp {:.0} g/m2 base {:.0} top {:.0} m; leg at {z:.0} m", g.cover[k], g.water_path_g_m2[k], g.base_m[k], g.top_m[k]);
    let leg = 447.0 * 3.0;
    let mut pick = (-1.0f64, DVec3::ZERO, DVec3::ZERO);
    for a in -7..=7 {
        for b in -7..=7 {
            let la = lat0 + a as f64 * 0.125 / 7.0;
            let lo = lon0 + b as f64 * 0.125 / 7.0;
            let start = geodetic_to_ecef(la.to_radians(), lo.to_radians(), z);
            let (e, n, _) = enu(start);
            for hd in 0..8 {
                let az = hd as f64 * std::f64::consts::FRAC_PI_4;
                let fwd = e * az.sin() + n * az.cos();
                let mut sum = 0.0;
                for q in 0..27 {
                    let x = start + fwd * (leg * (q as f64 + 0.5) / 27.0);
                    sum += cloud_density(x, 0.0, 0.0, &p, s, noise).sigma_t_per_m as f64;
                }
                if sum > pick.0 {
                    pick = (sum, start, fwd);
                }
            }
        }
    }
    let (sum, start, fwd) = pick;
    eprintln!("flythrough: leg mean sigma_t {:.2e} /m (optical depth {:.1} over the 447 m/s leg)", sum / 27.0, sum / 27.0 * leg);
    let (_, _, up) = enu(start);
    let k_rate = 0.46;
    let d0 = 30_000.0;
    let t_a = (100.0f64).ln() / k_rate; // 10 s: d0 e^-kt from 30 km to 300 m, shifted to end at 0
    let d_end = d0 * (-k_rate * t_a).exp();
    let mut shots = Vec::new();
    let n_a = (t_a * 100.0).round() as usize;
    for f in 0..n_a {
        let t = f as f64 / 100.0;
        let d = d0 * (-k_rate * t).exp() - d_end;
        let el = 30f64.to_radians() * ((d + d_end) / d0).powf(0.25) * (d / (d + d_end)).min(1.0);
        let a = (fwd * el.cos() - up * el.sin()).normalize();
        let pos = start - a * d;
        let agl = pos.length() - start.length() + z - ground_height(terrain, pos).min(z);
        shots.push(Shot { cam: look_cam(pos, a, 60.0, agl), agl, t_s: t, vel: DVec3::ZERO });
    }
    for f in 0..400 {
        let tau = f as f64 / 100.0;
        let dist = if tau < 3.0 { 447.0 * tau } else { leg + 13_400.0 * (tau - 3.0) };
        let pos = start + fwd * dist;
        let agl = z - ground_height(terrain, pos);
        shots.push(Shot { cam: look_cam(pos, fwd, 60.0, agl), agl, t_s: t_a + tau, vel: DVec3::ZERO });
    }
    for i in 0..shots.len() {
        let (a, b) = (i.saturating_sub(1), (i + 1).min(shots.len() - 1));
        shots[i].vel = (shots[b].cam.pos - shots[a].cam.pos) * (100.0 / (b - a) as f64);
    }
    (shots, start, fwd)
}

// ------------------------------------------------------------------------- bench passes

fn texture(gpu: &GpuContext, label: &str, format: wgpu::TextureFormat, usage: wgpu::TextureUsages) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// apps/stw's `app.terrain_bridge`: terrain's own targets into vis.depth and a sampled copy.
struct Bridge;

impl Pass for Bridge {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "bench.terrain_bridge", kind: PassKind::Copy, reads: &[stw_terrain::gpu::COLOR, stw_terrain::gpu::DEPTH], writes: &[VIS_DEPTH, SURFACE_LDR], max_dispatches: 0 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let r = ctx.resources;
        let (src_c, src_d) = (r.texture(stw_terrain::gpu::COLOR), r.texture(stw_terrain::gpu::DEPTH));
        let (dst_c, dst_d) = (r.texture(SURFACE_LDR), r.texture(VIS_DEPTH));
        let size = src_c.size();
        let enc = ctx.encoder();
        enc.copy_texture_to_texture(src_c.as_image_copy(), dst_c.as_image_copy(), size);
        enc.copy_texture_to_texture(src_d.as_image_copy(), dst_d.as_image_copy(), size);
    }
}

/// apps/stw's `app.surface_resolve`: terrain shade x E_sun / pi x pre_exposure into color.hdr.
struct Resolve {
    pipeline: wgpu::RenderPipeline,
    params: wgpu::Buffer,
    bind: Option<(u64, wgpu::BindGroup)>,
}

const RESOLVE_TARGET: &[ColorTarget] = &[ColorTarget { id: COLOR_HDR, clear: Some(wgpu::Color::BLACK) }];

impl Pass for Resolve {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "bench.surface_resolve", kind: PassKind::Raster(RasterTargets { color: RESOLVE_TARGET, depth: None }), reads: &[SURFACE_LDR, VIS_DEPTH], writes: &[], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let dv = r.texture(VIS_DEPTH).create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bench.surface_resolve"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.params.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(r.view(SURFACE_LDR)) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&dv) },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let mut e = ctx.raster();
        e.set_pipeline(&self.pipeline);
        e.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        e.draw(0..3, 0..1);
    }
}

/// Counts pixels of color.hdr and clouds.radiance with a NaN or Inf channel, per frame.
struct NonFinite {
    pipeline: wgpu::ComputePipeline,
    slot: wgpu::Buffer,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Pass for NonFinite {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "bench.nonfinite", kind: PassKind::Compute, reads: &[COLOR_HDR, pass::RADIANCE], writes: &[NF_COUNTS], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let slot = (ctx.frame_index % NF_SLOTS) as u32;
        ctx.gpu.queue.write_buffer(&self.slot, 0, bytemuck::cast_slice(&[slot, 0, 0, 0]));
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let r = ctx.resources;
            let bg = ctx.gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("bench.nonfinite"),
                layout: &self.pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(r.view(COLOR_HDR)) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(r.view(pass::RADIANCE)) },
                    wgpu::BindGroupEntry { binding: 5, resource: r.buffer(NF_COUNTS).as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 6, resource: self.slot.as_entire_binding() },
                ],
            });
            self.bind = Some((ctx.generation, bg));
        }
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipeline);
        c.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        c.dispatch_workgroups(W.div_ceil(16), H.div_ceil(16), 1);
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct ResolveParams {
    scale: [f32; 4],
}

struct Bench {
    graph: FrameGraph,
    terrain: Arc<Terrain>,
    tg: TerrainGpu,
    sky: SharedSkyState,
    atmo: AtmosphereParams,
    clouds: SharedCloudState,
    resolve_params: wgpu::Buffer,
    celestial: SkyState,
    pre: f64,
}

impl Bench {
    fn new(gpu: &GpuContext, terrain: Arc<Terrain>, field: CloudField, noise: Arc<CloudNoise>, timing: TimingMode, ballast: u32, pre: f64) -> Result<Bench, String> {
        let mut graph = FrameGraph::new(gpu, 64);
        graph.timing = timing;
        use wgpu::TextureUsages as U;
        graph.import_texture(VIS_DEPTH, texture(gpu, "vis.depth", wgpu::TextureFormat::Depth32Float, U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC | U::COPY_DST));
        graph.import_texture(COLOR_HDR, texture(gpu, "color.hdr", wgpu::TextureFormat::Rgba16Float, U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC));
        graph.import_texture(SURFACE_LDR, texture(gpu, "bench.surface_ldr", stw_terrain::gpu::COLOR_FORMAT, U::TEXTURE_BINDING | U::COPY_DST));
        graph.import_buffer(
            NF_COUNTS,
            gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("bench.nonfinite"), size: NF_SLOTS * 4, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }),
        );
        if ballast > 0 {
            BusyPass::import_buffer(&mut graph, gpu, BALLAST, 1 << 20);
            graph.add_pass(Box::new(BusyPass::new(gpu, "bench.ballast", BALLAST, &[], &[BALLAST], 1 << 20, ballast)));
        }
        let mut tg = TerrainGpu::new_gpu_driven(gpu, &mut graph, W, H, 16_384, 131_072, [0.0; 3]);
        tg.pin_coarse(gpu, &graph, &terrain.store, 9);
        graph.add_pass(Box::new(Bridge));
        let module = gpu.shader_module("clouds-bench", pass::spirv::BENCH);
        let resolve_pipeline = gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bench.surface_resolve"),
            layout: None,
            vertex: wgpu::VertexState { module: &module, entry_point: Some("fs_vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("resolve_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format: wgpu::TextureFormat::Rgba16Float, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let uniform = |label: &str| gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: 16, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let resolve_params = uniform("bench.resolve_params");
        graph.add_pass(Box::new(Resolve { pipeline: resolve_pipeline, params: resolve_params.clone(), bind: None }));

        let atmo = AtmosphereParams::natural_present_slc();
        lut_pass::import_luts(&mut graph, gpu);
        sky_pass::import_sky(&mut graph, gpu);
        let lut = lut_pass::shared_state(atmo);
        graph.add_pass(Box::new(LutPass::new(gpu, lut.clone())));
        let sky = sky_pass::shared_sky_state(lut);
        let (sv, comp) = sky_pass::sky_passes(gpu, sky.clone());
        graph.add_pass(Box::new(sv));
        graph.add_pass(Box::new(comp));
        for p in [lut_pass::PASS_NAME, sky_pass::SKY_PASS, sky_pass::COMPOSITE_PASS] {
            graph.set_timing_group(p, "atmosphere");
        }

        // The clouds, as apps/stw would register them (after atmosphere.composite).
        pass::import_clouds(&mut graph, gpu, W, H);
        let clouds = pass::shared_state(field, noise, CloudParams::default());
        {
            let mut st = clouds.lock().unwrap();
            st.frame.width = W;
            st.frame.height = H;
        }
        for p in pass::cloud_passes(gpu, clouds.clone()) {
            graph.add_pass(p);
        }
        for p in pass::PASSES {
            graph.set_timing_group(p, pass::TIMING_GROUP);
        }

        let nf = gpu.device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("bench.nonfinite"),
            layout: None,
            module: &module,
            entry_point: Some("nonfinite_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        graph.add_pass(Box::new(NonFinite { pipeline: nf, slot: uniform("bench.nonfinite_slot"), bind: None }));
        graph.compile(gpu)?;
        gpu.queue.write_buffer(graph.resources().buffer(NF_COUNTS), 0, &vec![0u8; (NF_SLOTS * 4) as usize]);
        let (y, mo, d, h, mi, s) = SNAPSHOT_UTC;
        let t = Tt::from_utc(y, mo, d, h, mi, s);
        let celestial = SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).map_err(|e| e.to_string())?;
        Ok(Bench { graph, terrain, tg, sky, atmo, clouds, resolve_params, celestial, pre })
    }

    fn settings(&self, f: impl FnOnce(&mut CloudSettings)) {
        f(&mut self.clouds.lock().unwrap().settings);
    }

    /// Sun irradiance at the ground below `up` (apps/stw engine.rs, without the night fade).
    fn ground_irradiance(&self, up: DVec3, sun: DVec3) -> [f64; 3] {
        let pos = up * (self.atmo.bottom_radius_m as f64 + 1.0);
        stw_atmosphere::sun_irradiance_at(pos.to_array(), sun.to_array(), self.celestial.sun_irradiance_toa, &self.atmo).map(|x| x as f64)
    }

    /// Records and submits one frame. Returns the graph's frame index.
    fn frame(&mut self, gpu: &GpuContext, shot: &Shot, reset: bool) -> Result<u64, String> {
        let cam = &shot.cam;
        let (lat, lon, h) = ecef_to_geodetic(cam.pos);
        let up = normal_from_geodetic(lat, lon);
        let sun = self.celestial.sun_dir_from(cam.pos);
        let look = Look { sun, sun_intensity: 1.0, sky: SKY_TINT, ambient: SKY_AMBIENT, haze_sigma0: 1.0 / 60_000.0, haze_scale_h: 8_000.0, clear: [0.0; 3], debug_levels: false };
        let params = SelectParams { target_px: 4.0, ..Default::default() };
        self.tg.prepare_gpu(gpu, &self.graph, &self.terrain, cam, &look, Budget::default(), &params);
        let e = self.ground_irradiance(up, sun);
        let k = self.pre / std::f64::consts::PI;
        let rp = ResolveParams { scale: [(e[0] * k) as f32, (e[1] * k) as f32, (e[2] * k) as f32, 0.0] };
        gpu.queue.write_buffer(&self.resolve_params, 0, bytemuck::bytes_of(&rp));
        let vp = view_proj_rte_f64(cam);
        {
            let mut st = self.sky.lock().unwrap();
            st.frame.view_proj = vp;
            st.frame.up = up;
            st.frame.height_m = (h - self.atmo.ground_altitude_m as f64).max(1.0);
            st.frame.sun_dir = sun;
            st.frame.solar_irradiance = self.celestial.sun_irradiance_toa.map(|x| x as f64);
            st.frame.pre_exposure = self.pre;
            st.frame.width = W;
            st.frame.height = H;
        }
        {
            let mut st = self.clouds.lock().unwrap();
            st.frame = CloudFrameInput { camera_ecef: cam.pos, view_proj: vp, fov_y_rad: cam.fov_y, width: W, height: H, pre_exposure: self.pre, seconds_since_snapshot: shot.t_s, velocity_mps: shot.vel, frame_dt_s: 0.01, reset, sun_dir: sun };
        }
        let rep = self.graph.run_frame(gpu)?;
        self.tg.end_frame();
        Ok(rep.frame_index)
    }

    fn read_texture(&mut self, gpu: &GpuContext, id: ResourceId, bpp: u32) -> (u32, u32, Vec<u8>) {
        self.graph.finish(gpu);
        let tex = self.graph.resources().texture(id);
        let (w, h) = (tex.width(), tex.height());
        let row = (w * bpp).div_ceil(256) * 256;
        let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("bench.readback"), size: (row * h) as u64, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            tex.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &buf, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(h) } },
            tex.size(),
        );
        gpu.queue.submit([enc.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map readback"));
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let mapped = buf.slice(..).get_mapped_range().expect("mapped");
        let mut out = Vec::with_capacity((w * h * bpp) as usize);
        for y in 0..h {
            out.extend_from_slice(&mapped[(y * row) as usize..(y * row + w * bpp) as usize]);
        }
        drop(mapped);
        buf.unmap();
        (w, h, out)
    }

    fn read_nonfinite(&mut self, gpu: &GpuContext) -> Vec<u32> {
        self.graph.finish(gpu);
        let src = self.graph.resources().buffer(NF_COUNTS);
        let buf = gpu.device.create_buffer(&wgpu::BufferDescriptor { label: Some("bench.nf_readback"), size: NF_SLOTS * 4, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(src, 0, &buf, 0, NF_SLOTS * 4);
        gpu.queue.submit([enc.finish()]);
        buf.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map nf"));
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
        let v = bytemuck::cast_slice::<u8, u32>(&buf.slice(..).get_mapped_range().expect("mapped")).to_vec();
        buf.unmap();
        v
    }

    /// color.hdr as linear rgb (f32), divided by pre_exposure.
    fn read_hdr(&mut self, gpu: &GpuContext) -> (Vec<[f32; 3]>, u64) {
        let (_, _, bytes) = self.read_texture(gpu, COLOR_HDR, 8);
        let hash = fnv64(&bytes);
        let h: &[u16] = bytemuck::cast_slice(&bytes);
        let inv = (1.0 / self.pre) as f32;
        let px = h.chunks_exact(4).map(|c| [0, 1, 2].map(|i| lut_pass::f16_to_f32(c[i]) * inv)).collect();
        (px, hash)
    }

    /// clouds.radiance alpha (transmittance) at march resolution, and the FNV hash of the texture.
    fn read_cloud_t(&mut self, gpu: &GpuContext) -> (u32, u32, Vec<f32>, u64) {
        let (w, h, bytes) = self.read_texture(gpu, pass::RADIANCE, 8);
        let hash = fnv64(&bytes);
        let v: &[u16] = bytemuck::cast_slice(&bytes);
        (w, h, v.chunks_exact(4).map(|c| lut_pass::f16_to_f32(c[3])).collect(), hash)
    }
}

fn fnv64(b: &[u8]) -> u64 {
    b.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &x| (h ^ x as u64).wrapping_mul(0x0000_0100_0000_01b3))
}

// ------------------------------------------------------------------------- images

/// Exposure scale mapping the 98th percentile luminance to 0.9 (bright clouds near white;
/// a log average is dominated by space in orbit views).
fn auto_scale(px: &[[f32; 3]]) -> f32 {
    let mut l: Vec<f32> = px.iter().map(|p| 0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]).filter(|l| l.is_finite() && *l > 0.0).collect();
    if l.is_empty() {
        return 1.0;
    }
    l.sort_by(|a, b| a.total_cmp(b));
    0.9 / l[(l.len() - 1) * 98 / 100].max(1e-12)
}

fn srgb(x: f32) -> u8 {
    let c = if x <= 0.003_130_8 { 12.92 * x } else { 1.055 * x.powf(1.0 / 2.4) - 0.055 };
    (c.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Writes a tonemapped (1 - exp(-x)) sRGB binary PPM.
fn write_ppm(path: &Path, px: &[[f32; 3]], scale: f32) {
    let mut out = format!("P6\n{W} {H}\n255\n").into_bytes();
    for p in px {
        for c in p {
            out.push(srgb(1.0 - (-c * scale * 2.0).exp()));
        }
    }
    std::fs::write(path, out).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
}

/// Cloud mask (T < 0.98) at march resolution as a binary PGM.
fn write_mask(path: &Path, w: u32, h: u32, t: &[f32]) {
    let mut out = format!("P5\n{w} {h}\n255\n").into_bytes();
    out.extend(t.iter().map(|&x| if x < 0.98 { 255u8 } else { 0 }));
    std::fs::write(path, out).unwrap();
}

fn out_dir(mode: &str) -> PathBuf {
    let d = data_dir().join("derived/clouds/bench").join(mode);
    std::fs::create_dir_all(&d).unwrap();
    d
}

// ------------------------------------------------------------------------- modes

fn pct(v: &[f64], p: f64) -> f64 {
    let mut s: Vec<f64> = v.iter().copied().filter(|x| x.is_finite()).collect();
    s.sort_by(|a, b| a.total_cmp(b));
    if s.is_empty() { f64::NAN } else { s[((s.len() as f64 - 1.0) * p).round() as usize] }
}

fn stats(v: &[f64]) -> serde_json::Value {
    serde_json::json!({"n": v.len(), "p50": pct(v, 0.5), "p95": pct(v, 0.95), "p99": pct(v, 0.99), "max": pct(v, 1.0)})
}

struct Setup {
    gpu: GpuContext,
    bench: Bench,
    snapshot: Snapshot,
    noise: Arc<CloudNoise>,
}

fn setup(args: &Args, timing: TimingMode, ballast: u32) -> Setup {
    let t0 = Instant::now();
    let terrain = Arc::new(Terrain::open_default().expect("terrain pages"));
    eprintln!("terrain pages in {:.1} s", t0.elapsed().as_secs_f64());
    let (snapshot, noise) = load_clouds(args);
    let gpu = GpuContext::headless().expect("gpu");
    let t1 = Instant::now();
    let field = CloudField::new(&gpu, &snapshot, &noise);
    eprintln!("cloud field: {:.1} MB VRAM, shell {:.0} to {:.0} m, upload {:.1} s", field.vram_bytes as f64 / 1e6, field.shell_m.0, field.shell_m.1, t1.elapsed().as_secs_f64());
    let pre = args.num("--pre", 1.0);
    let mut bench = Bench::new(&gpu, terrain, field, noise.clone(), timing, ballast, pre).expect("bench graph");
    // march settings (defaults: CloudSettings::default, S9's configuration)
    bench.settings(|s| {
        s.far_steps = args.num("--far", s.far_steps);
        s.near_steps = args.num("--near", s.near_steps);
        s.sun_samples = args.num("--sun", s.sun_samples);
        s.sun_fp_scale = args.num("--sun-fp", s.sun_fp_scale);
        s.refetch_m = args.num("--refetch", s.refetch_m);
        s.far_interleave = args.num("--interleave", s.far_interleave);
        // clouds-0010 clipmap: --no-clip is clouds-0006's direct density at every sample
        s.clip.enabled = !args.flag("--no-clip");
        if args.flag("--nohist") {
            s.mode = MarchMode::NoHistory;
        }
        s.clip.levels = args.num("--clip-levels", s.clip.levels);
        s.clip.max_texels_per_frame = args.num("--clip-budget", s.clip.max_texels_per_frame);
        s.clip.refresh_frames = args.num("--clip-refresh", s.clip.refresh_frames);
        s.clip.bake_fp_scale = args.num("--clip-fp", s.clip.bake_fp_scale);
        s.clip.v0_m = args.num("--clip-v0", s.clip.v0_m);
        s.clip.max_coarsening = args.num("--clip-q", s.clip.max_coarsening);
        s.clip.fine_level = args.num("--clip-fine", s.clip.fine_level);
        s.refetch_frac = args.num("--refetch-frac", s.refetch_frac);
        eprintln!("settings: {s:?}");
    });
    eprintln!("execution order: {:?}", bench.graph.execution_order(&gpu).unwrap_or_default());
    Setup { gpu, bench, snapshot, noise }
}

fn shots_for(name: &str, su: &Setup) -> Vec<Shot> {
    if name == "flythrough" { flythrough(&su.snapshot, &su.noise, &su.bench.terrain).0 } else { path_shots(name, &su.bench.terrain) }
}

fn mode_time(args: &Args) {
    let per_pass = args.flag("--per-pass");
    let ballast = args.num("--ballast", 40u32);
    let mut su = setup(args, if per_pass { TimingMode::PerPass } else { TimingMode::Groups }, ballast);
    let name = args.val("--path").unwrap_or_else(|| "dive-orbit-to-valley".into());
    let mut shots = shots_for(&name, &su);
    if args.flag("--vel-fd") {
        // camera velocity from the frame-to-frame motion instead of the path's own
        for i in 0..shots.len() {
            let (a, b) = (i.saturating_sub(1), (i + 1).min(shots.len() - 1));
            shots[i].vel = (shots[b].cam.pos - shots[a].cam.pos) * (100.0 / (b - a).max(1) as f64);
        }
    }
    let from = args.num("--from", 0usize);
    let to = args.num("--to", shots.len()).min(shots.len());
    let step = if args.flag("--quick") { 4 } else { 1 };
    let gpu = &su.gpu;
    let b = &mut su.bench;
    let t_start = Instant::now();
    let samples: Arc<std::sync::Mutex<Vec<(f64, u32, String)>>> = Default::default();
    let mut smi = std::process::Command::new("stdbuf")
        .args(["-oL", "nvidia-smi", "--query-gpu=clocks.gr,pstate,utilization.gpu", "--format=csv,noheader,nounits", "-lms", "50"])
        .stdout(std::process::Stdio::piped())
        .spawn()
        .ok();
    if let Some(out) = smi.as_mut().and_then(|c| c.stdout.take()) {
        let sm = samples.clone();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(out).lines().map_while(Result::ok) {
                let mhz = line.split(',').next().and_then(|x| x.trim().parse().ok()).unwrap_or(0);
                sm.lock().unwrap().push((t_start.elapsed().as_secs_f64(), mhz, line));
            }
        });
    }
    // warm-up at the first frame: terrain residency, atmosphere LUTs, cloud history
    let mut warm_end = 0;
    for i in 0..if step == 1 { 60 } else { 20 } {
        warm_end = b.frame(gpu, &shots[from], i == 0).expect("frame") + 1;
    }
    b.graph.finish(gpu);
    let _ = b.graph.drain_timings();
    // per graph frame: (path frame, agl, submit time)
    let mut rows: BTreeMap<u64, (usize, f64, f64)> = BTreeMap::new();
    let mut baked: BTreeMap<u64, (u64, u32)> = BTreeMap::new();
    // camera height and the regional cloud ranges (clouds-0011) per graph frame
    let mut regions: BTreeMap<u64, serde_json::Value> = BTreeMap::new();
    let mut times: BTreeMap<u64, BTreeMap<&'static str, f64>> = BTreeMap::new();
    for (k, fi) in (from..to).step_by(step).enumerate() {
        let gi = b.frame(gpu, &shots[fi], k == 0 && from > 0).expect("frame");
        rows.insert(gi, (fi, shots[fi].agl, t_start.elapsed().as_secs_f64()));
        {
            let st = b.clouds.lock().unwrap();
            if let Some(c) = &st.clipmap {
                baked.insert(gi, (c.planner.stats.texels, c.planner.stats.valid_mask));
            }
            let h = ecef_to_geodetic(shots[fi].cam.pos).2;
            regions.insert(gi, serde_json::json!([h, st.region_m, st.d_near_m]));
        }
        for ft in b.graph.drain_timings() {
            times.insert(ft.frame_index, ft.passes.iter().copied().collect());
        }
    }
    b.graph.finish(gpu);
    for ft in b.graph.drain_timings() {
        times.insert(ft.frame_index, ft.passes.iter().copied().collect());
    }
    let nf = b.read_nonfinite(gpu);
    for e in gpu.take_errors() {
        eprintln!("wgpu error: {e}");
    }
    if let Some(mut c) = smi {
        let _ = c.kill();
    }
    let samples = samples.lock().unwrap().clone();
    let max_mhz = samples.iter().map(|s| s.1).max().unwrap_or(0);
    let clock_at = |t: f64| samples.iter().min_by(|a, b| (a.0 - t).abs().total_cmp(&(b.0 - t).abs())).map(|s| s.1).unwrap_or(0);
    // bands: (name, filter, budget)
    let mut band: BTreeMap<&str, (Vec<f64>, Vec<f64>, f64)> = BTreeMap::new();
    let mut per_pass_v: BTreeMap<&str, Vec<f64>> = BTreeMap::new();
    let mut nf_frames = 0;
    let mut nf_total = 0u64;
    let mut full_clock = 0;
    let mut frames_json = Vec::new();
    for (gi, &(fi, agl, ts)) in &rows {
        let Some(t) = times.get(gi) else { continue };
        let clouds: f64 = t.iter().filter(|(k, _)| k.starts_with("clouds")).map(|(_, v)| v).sum();
        let mhz = clock_at(ts);
        let full = mhz as f64 >= 0.95 * max_mhz as f64;
        full_clock += full as usize;
        let key = if agl > 1000.0 { "above_1km" } else { "at_or_below_1km" };
        let e = band.entry(key).or_insert((Vec::new(), Vec::new(), if agl > 1000.0 { pass::BUDGET_MS_ABOVE_1KM } else { pass::BUDGET_MS_BELOW_1KM }));
        e.0.push(clouds);
        if full {
            e.1.push(clouds);
        }
        for (k, v) in t {
            per_pass_v.entry(k).or_default().push(*v);
        }
        let n = nf[(*gi % NF_SLOTS) as usize];
        if n > 0 {
            nf_frames += 1;
            nf_total += n as u64;
        }
        let fd = if fi + 1 < shots.len() { (shots[fi + 1].cam.pos - shots[fi].cam.pos).length() * 100.0 } else { f64::NAN };
        let (bt, vm) = baked.get(gi).copied().unwrap_or((0, 0));
        let reg = regions.get(gi).cloned().unwrap_or_default();
        frames_json.push(serde_json::json!([fi, agl, clouds, mhz, n, shots[fi].vel.length(), fd, bt, vm, reg]));
    }
    let warm_nf: u64 = (0..warm_end).map(|g| nf[(g % NF_SLOTS) as usize] as u64).sum();
    let bands: serde_json::Map<String, serde_json::Value> = band
        .iter()
        .map(|(k, (all, full, budget))| {
            let p99 = pct(full, 0.99);
            ((*k).to_string(), serde_json::json!({"all": stats(all), "full_clock": stats(full), "budget_ms": budget, "pass": p99 <= *budget}))
        })
        .collect();
    let passes: serde_json::Map<String, serde_json::Value> = per_pass_v.iter().map(|(k, v)| ((*k).to_string(), stats(v))).collect();
    let report = serde_json::json!({
        "path": name, "frames": rows.len(), "step": step, "from": from, "to": to,
        "gpu": su.gpu.adapter_info.name, "timing": if per_pass { "per-pass" } else { "groups" },
        "ballast_iters": ballast, "max_mhz": max_mhz, "frames_full_clock": full_clock,
        "clouds_ms_by_band": bands, "passes_ms": passes,
        "nonfinite": {"frames_with_any": nf_frames, "pixels": nf_total, "warmup_pixels": warm_nf},
        "frames": frames_json,
    });
    let out = args.val("--json").map(PathBuf::from).unwrap_or_else(|| out_dir("time").join(format!("{name}{}.json", if per_pass { "-perpass" } else { "" })));
    std::fs::write(&out, serde_json::to_string_pretty(&report).unwrap()).unwrap();
    let mut summary = report.clone();
    summary.as_object_mut().unwrap().remove("frames");
    println!("{}", serde_json::to_string_pretty(&summary).unwrap());
    eprintln!("wrote {}", out.display());
}

/// Renders `warm` frames of history ending at `shots[at]` (path motion), then reads back.
type Readback = (Vec<[f32; 3]>, u64, (u32, u32, Vec<f32>, u64), u32);

fn render_at(su: &mut Setup, shots: &[Shot], at: usize, warm: usize) -> Readback {
    let start = at.saturating_sub(warm);
    let gpu = &su.gpu;
    let b = &mut su.bench;
    // terrain residency at the start, history reset
    for _ in 0..24 {
        b.frame(gpu, &shots[start], true).expect("frame");
        b.graph.finish(gpu);
    }
    // Two passes over the motion: the first streams in every terrain page it touches (page
    // loads finish at timing-dependent frames, which made 2 of 10 shots differ between runs),
    // the second, from a history reset, is the one read back.
    let mut gi = 0;
    for _ in 0..2 {
        for (k, s) in shots.iter().enumerate().take(at + 1).skip(start) {
            gi = b.frame(gpu, s, k == start).expect("frame");
            b.graph.finish(gpu);
        }
    }
    let (px, hash) = b.read_hdr(gpu);
    let ct = b.read_cloud_t(gpu);
    let nf = b.read_nonfinite(gpu)[(gi % NF_SLOTS) as usize];
    (px, hash, ct, nf)
}

fn static_shots(cam: CoreCamera, agl: f64, n: usize) -> Vec<Shot> {
    (0..n).map(|i| Shot { cam, agl, t_s: i as f64 / 100.0, vel: DVec3::ZERO }).collect()
}

fn mode_shots(args: &Args) {
    let mut su = setup(args, TimingMode::Groups, 0);
    let dir = out_dir("shots");
    let dive = path_shots("dive-orbit-to-valley", &su.bench.terrain);
    let (fly, start, fwd) = flythrough(&su.snapshot, &su.noise, &su.bench.terrain);
    let n_fly_a = fly.len() - 400;
    let t = su.bench.terrain.clone();
    // ground: at the Dive target (Twin Peaks), 2 m up, looking at the leg start
    let tp = geodetic_to_ecef(TWIN_PEAKS.0.to_radians(), TWIN_PEAKS.1.to_radians(), 0.0);
    let tp_g = ground_height(&t, tp);
    let summit = geodetic_to_ecef(TWIN_PEAKS.0.to_radians(), TWIN_PEAKS.1.to_radians(), tp_g + 2.0);
    let ground = static_shots(look_cam(summit, (start - summit).normalize(), 70.0, 2.0), 2.0, 64);
    // seam: 25 km west of Twin Peaks, 600 m above the summit, looking east 2 deg up
    let (e, _, up) = enu(summit);
    let west = summit - e * 25_000.0 + up * 600.0;
    let seam = static_shots(look_cam(west, (e * 2f64.to_radians().cos() + up * 2f64.to_radians().sin()).normalize(), 40.0, west.length() - summit.length() + 600.0), 1000.0, 64);
    // the cloud deck seen from above: 8 km behind the leg start, 4 km above it, 20 deg down
    let (_, _, up_s) = enu(start);
    let above = start - fwd * 8000.0 + up_s * 4000.0;
    let approach = static_shots(look_cam(above, (fwd * 20f64.to_radians().cos() - up_s * 20f64.to_radians().sin()).normalize(), 60.0, 7000.0), 7000.0, 64);
    // dive frames by height above ground; flythrough descent frame 3 km above the leg
    let first_below = |v: &[Shot], agl: f64| v.iter().position(|s| s.agl < agl).unwrap_or(v.len() - 1);
    let leg_r = start.length();
    let descent = fly.iter().position(|s| s.cam.pos.length() - leg_r < 3000.0).unwrap_or(0);
    let list: Vec<(&str, &[Shot], usize, usize)> = vec![
        ("820-clouds-orbit-10000km", &dive, 250, 48),
        ("821-clouds-orbit-400km", &dive, first_below(&dive, 400_000.0), 48),
        ("822-clouds-dive-30km", &dive, first_below(&dive, 30_000.0), 48),
        ("823-clouds-dive-5km", &dive, first_below(&dive, 5_000.0), 48),
        ("824-clouds-deck-from-above", &approach, 63, 63),
        ("825-clouds-descent-3km-above", &fly, descent, 48),
        ("826-clouds-in-cloud-447ms", &fly, n_fly_a + 150, 48),
        ("827-clouds-in-cloud-13kms", &fly, n_fly_a + 340, 48),
        ("828-clouds-ground-twin-peaks", &ground, 63, 63),
        ("829-clouds-seam-wasatch", &seam, 63, 63),
    ];
    let only = args.val("--only");
    let mut summary = Vec::new();
    for (name, shots, at, warm) in list {
        if only.as_deref().is_some_and(|o| !name.contains(o)) {
            continue;
        }
        let at = at.min(shots.len() - 1);
        let (px, hash, (cw, ch, ct, chash), nf) = render_at(&mut su, shots, at, warm);
        let scale = auto_scale(&px);
        write_ppm(&dir.join(format!("{name}.ppm")), &px, scale);
        write_mask(&dir.join(format!("{name}-mask.pgm")), cw, ch, &ct);
        let cloudy = ct.iter().filter(|&&x| x < 0.98).count() as f64 / ct.len() as f64;
        let s = &shots[at];
        let (lat, lon, h) = ecef_to_geodetic(s.cam.pos);
        println!("{name}: frame {at} lat {:.4} lon {:.4} h {h:.0} m agl {:.0} m; cloud pixels {:.1}%; nonfinite {nf}; hash color {hash:016x} clouds {chash:016x}", lat.to_degrees(), lon.to_degrees(), s.agl, 100.0 * cloudy);
        summary.push(serde_json::json!({"name": name, "frame": at, "h_m": h, "agl_m": s.agl, "cloud_frac": cloudy, "nonfinite": nf, "hash_color": format!("{hash:016x}"), "hash_clouds": format!("{chash:016x}"), "exposure_scale": scale}));
    }
    for e in su.gpu.take_errors() {
        eprintln!("wgpu error: {e}");
    }
    let tag = args.val("--tag").unwrap_or_else(|| "run".into());
    std::fs::write(dir.join(format!("shots-{tag}.json")), serde_json::to_string_pretty(&summary).unwrap()).unwrap();
}

fn mode_temporal(args: &Args) {
    let mut su = setup(args, TimingMode::Groups, 0);
    let quick = args.flag("--quick");
    let stride = args.num("--stride", if quick { 50usize } else { 20 });
    let n_ref = args.num("--samples", if quick { 32u32 } else { 64 });
    let dir = out_dir("temporal");
    let (fly, _, _) = flythrough(&su.snapshot, &su.noise, &su.bench.terrain);
    let first = args.num("--first", 200usize);
    let picks: Vec<usize> = (first..fly.len()).step_by(stride).collect();
    let gpu = &su.gpu;
    let b = &mut su.bench;
    // pass A: temporal along the path; pass B: no history along the path
    for (tag, mode) in [("temporal", MarchMode::Temporal), ("nohist", MarchMode::NoHistory)] {
        b.settings(|s| s.mode = mode);
        for _ in 0..24 {
            b.frame(gpu, &fly[0], true).expect("frame");
        }
        for (fi, s) in fly.iter().enumerate() {
            b.frame(gpu, s, false).expect("frame");
            if picks.contains(&fi) {
                let (px, _) = b.read_hdr(gpu);
                let raw: Vec<f32> = px.iter().flatten().copied().collect();
                std::fs::write(dir.join(format!("{tag}-{fi:05}.f32")), bytemuck::cast_slice(&raw)).unwrap();
            }
        }
        eprintln!("{tag}: {} frames, {} kept", fly.len(), picks.len());
    }
    // pass C: converged reference at each pick (whole ray, n_ref jittered samples, running mean)
    let mut rows = Vec::new();
    for &fi in &picks {
        let s = fly[fi];
        b.settings(|st| st.mode = MarchMode::Reference { sample: 0 });
        for _ in 0..16 {
            b.frame(gpu, &s, true).expect("frame");
        }
        for k in 0..n_ref {
            b.settings(|st| st.mode = MarchMode::Reference { sample: k });
            b.frame(gpu, &s, false).expect("frame");
        }
        let (rpx, _) = b.read_hdr(gpu);
        let (cw, ch, ct, _) = b.read_cloud_t(gpu);
        let scale = auto_scale(&rpx);
        write_ppm(&dir.join(format!("ref-{fi:05}.ppm")), &rpx, scale);
        write_mask(&dir.join(format!("mask-{fi:05}.pgm")), cw, ch, &ct);
        for tag in ["temporal", "nohist"] {
            let f = dir.join(format!("{tag}-{fi:05}.f32"));
            let raw = std::fs::read(&f).unwrap();
            let v: &[f32] = bytemuck::cast_slice(&raw);
            let px: Vec<[f32; 3]> = v.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
            write_ppm(&dir.join(format!("{tag}-{fi:05}.ppm")), &px, scale);
            let _ = std::fs::remove_file(&f);
        }
        let cloudy = ct.iter().filter(|&&x| x < 0.98).count() as f64 / ct.len() as f64;
        rows.push(serde_json::json!({"frame": fi, "t_s": s.t_s, "agl_m": s.agl, "cloud_frac": cloudy}));
    }
    let nf = b.read_nonfinite(gpu);
    let nf_total: u64 = nf.iter().map(|&x| x as u64).sum();
    for e in gpu.take_errors() {
        eprintln!("wgpu error: {e}");
    }
    let report = serde_json::json!({"stride": stride, "samples": n_ref, "picks": rows, "nonfinite_pixels_all_frames": nf_total, "path_frames": fly.len()});
    std::fs::write(dir.join("temporal.json"), serde_json::to_string_pretty(&report).unwrap()).unwrap();
    println!("temporal: {} picks, {} reference samples each, nonfinite pixels {nf_total}; run tools/bench_images.py flip {}", picks.len(), n_ref, dir.display());
}

/// CPU twin of `col_full_sigma`: optical depth over depth of every layer that spans the point,
/// with the ice layer's depth bound.
fn full_sigma(x: DVec3, fp: f64, p: &CloudParams, s: &Snapshot) -> f64 {
    let (lat, lon, h) = ecef_to_geodetic(x);
    let col = s.column(lat.to_degrees(), lon.to_degrees());
    (0..3)
        .map(|l| {
            let c = &col.layers[l];
            let deep = c.top_m - c.base_m;
            let d = if l == 2 { deep.min((2.0 * fp).max(2000.0)) } else { deep };
            let inside = deep > 0.0 && h > c.base_m && h < c.base_m + d;
            if inside { stw_clouds::density::layer_tau(c, col.land, p) / (d * stw_clouds::density::PROFILE_INTEGRAL) } else { 0.0 }
        })
        .sum()
}

fn mode_parity(args: &Args) {
    let (s, noise) = load_clouds(args);
    let gpu = GpuContext::headless().expect("gpu");
    let field = CloudField::new(&gpu, &s, &noise);
    let full = args.flag("--full");
    let p = CloudParams { fine_shapes: full, ..CloudParams::default() };
    let dt_s = 1234.5;
    let anchor = geodetic_to_ecef(TWIN_PEAKS.0.to_radians(), TWIN_PEAKS.1.to_radians(), 3000.0);
    field.write_params(&gpu, anchor, dt_s, &p, &noise);
    let n = args.num("--n", 200_000usize);
    let (e, nn, up) = enu(anchor);
    let mut h = 0x9e0_0006u64;
    let mut rnd = || {
        h = h.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = h;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut pts = Vec::with_capacity(4 * n);
    let mut cpu = Vec::with_capacity(n);
    for k in 0..n {
        let r = 50_000.0;
        let o = (e * ((2.0 * rnd() - 1.0) * r) + nn * ((2.0 * rnd() - 1.0) * r) + up * (-2500.0 + 12_000.0 * rnd())).as_vec3();
        let fp = match k % 4 {
            0 => 0.0,
            1 => 300.0 * rnd(),
            2 => 3000.0 * rnd(),
            _ => 20_000.0 * rnd(),
        } as f32;
        let x = anchor + o.as_dvec3();
        if full {
            let fp = fp.max(1.0);
            pts.extend([o.x, o.y, o.z, -fp]);
            cpu.push(full_sigma(x, f64::from(fp), &p, &s));
        } else {
            pts.extend([o.x, o.y, o.z, fp]);
            cpu.push(f64::from(cloud_density(x, dt_s, fp as f64, &p, &s, &noise).sigma_t_per_m));
        }
    }
    let dev = &gpu.device;
    let module = gpu.shader_module("field_probe", pass::spirv::FIELD_PROBE);
    let mut entries = CloudField::layout_entries(wgpu::ShaderStages::COMPUTE);
    for (b, ro) in [(20u32, true), (21, false)] {
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: b,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: ro }, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        });
    }
    let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("field_probe"), entries: &entries });
    let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("field_probe"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
    let pipe = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("field_probe"), layout: Some(&pl), module: &module, entry_point: Some("field_probe_main"), compilation_options: Default::default(), cache: None });
    let mut out = Vec::with_capacity(2 * n);
    for start in (0..n).step_by(65_536) {
        let m = 65_536.min(n - start);
        let pb = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("points"), size: (16 * m) as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        gpu.queue.write_buffer(&pb, 0, bytemuck::cast_slice(&pts[4 * start..4 * (start + m)]));
        let ob = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("out"), size: (8 * m) as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let rb = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("rb"), size: (8 * m) as u64, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut be = field.bind_entries();
        be.push(wgpu::BindGroupEntry { binding: 20, resource: pb.as_entire_binding() });
        be.push(wgpu::BindGroupEntry { binding: 21, resource: ob.as_entire_binding() });
        let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("field_probe"), layout: &layout, entries: &be });
        let mut enc = dev.create_command_encoder(&Default::default());
        {
            let mut c = enc.begin_compute_pass(&Default::default());
            c.set_pipeline(&pipe);
            c.set_bind_group(0, &bg, &[]);
            c.dispatch_workgroups((m as u32).div_ceil(64), 1, 1);
        }
        enc.copy_buffer_to_buffer(&ob, 0, &rb, 0, (8 * m) as u64);
        gpu.queue.submit([enc.finish()]);
        rb.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        let _ = dev.poll(wgpu::PollType::wait_indefinitely());
        out.extend_from_slice(bytemuck::cast_slice::<u8, f32>(&rb.slice(..).get_mapped_range().expect("mapped")));
        rb.unmap();
    }
    let max_sigma = cpu.iter().copied().fold(0.0, f64::max);
    let mut band_max = [0f64; 4];
    let mut band_sum = [0f64; 4];
    let mut band_n = [0usize; 4];
    let mut n_over = 0;
    for (k, c) in cpu.iter().enumerate() {
        let err = (out[2 * k] as f64 - c).abs();
        let fp = pts[4 * k + 3].abs();
        let b = if fp < 100.0 { 0 } else if fp < 300.0 { 1 } else if fp < 3000.0 { 2 } else { 3 };
        band_max[b] = band_max[b].max(err);
        band_sum[b] += err;
        band_n[b] += 1;
        if err > 0.01 * max_sigma {
            n_over += 1;
        }
    }
    let cloudy = cpu.iter().filter(|c| **c > 0.0).count();
    let rep = serde_json::json!({
        "gpu": gpu.adapter_info.name, "points": n, "cloudy": cloudy, "max_sigma_per_m": max_sigma,
        "max_err_pct_of_max_by_fp": (band_max.map(|e| 100.0 * e / max_sigma.max(1e-30))),
        "mean_err_pct_of_max_by_fp": ([0usize, 1, 2, 3].map(|b| 100.0 * band_sum[b] / band_n[b].max(1) as f64 / max_sigma.max(1e-30))),
        "points_above_1pct": n_over,
        "footprint_bands_m": ["<100", "100-300", "300-3000", ">3000"],
    });
    println!("{}", serde_json::to_string_pretty(&rep).unwrap());
    for e in gpu.take_errors() {
        eprintln!("wgpu error: {e}");
    }
}

/// clouds-0010: baked clipmap vs the f64 CPU density. The camera sits `--h` m (ellipsoidal,
/// default 4,500: the worst frames of the Dive descend through the mid layer there) above
/// Twin Peaks; points lie on random view rays at distances 10 m to 100 km (log-uniform) inside
/// the cloud shell, each with the march's footprint (distance x half-resolution pixel angle at
/// 60 deg). Every level is baked in one go; the probe uses `clip_sigma` exactly as the march does.
fn mode_parity_baked(args: &Args) {
    use stw_clouds::clipmap::{self, ClipSettings, Clipmap};
    let (s, noise) = load_clouds(args);
    let gpu = GpuContext::headless().expect("gpu");
    let field = CloudField::new(&gpu, &s, &noise);
    let p = CloudParams::default();
    let dt_s = 1234.5;
    let h_cam: f64 = args.num("--h", 4500.0);
    let anchor = geodetic_to_ecef(args.num("--lat", TWIN_PEAKS.0).to_radians(), args.num("--lon", TWIN_PEAKS.1).to_radians(), h_cam);
    field.write_params(&gpu, anchor, dt_s, &p, &noise);
    let pa = 2.0 * (30f64.to_radians()).tan() / 540.0;
    let tex = clipmap::create_texture(&gpu);
    let view = clipmap::array_view(&tex);
    let mut clip = Clipmap::new(&gpu, pass::spirv::BAKE);
    let d = ClipSettings::default();
    let cs = ClipSettings {
        max_texels_per_frame: u64::MAX,
        bake_fp_scale: args.num("--clip-fp", 1.0),
        v0_m: args.num("--clip-v0", d.v0_m),
        max_coarsening: args.num("--clip-q", d.max_coarsening),
        fine_level: args.num("--clip-fine", d.fine_level),
        ..d
    };
    clip.prepare(&gpu, &cs, anchor, h_cam, pa, field.shell_m, &field.cells);
    eprintln!("baked: {:?}, shell {:?}", clip.planner.stats, field.shell_m);
    {
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        {
            let mut c = enc.begin_compute_pass(&Default::default());
            if let Some((pl, bg, wx, wy)) = clip.dispatch_args(&gpu, &field, &view, 0) {
                c.set_pipeline(pl);
                c.set_bind_group(0, bg, &[]);
                c.dispatch_workgroups(wx, wy, 1);
            }
        }
        gpu.queue.submit([enc.finish()]);
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    }
    let n = args.num("--n", 200_000usize);
    let mut hs = 0x9e0_0010u64;
    let mut rnd = || {
        hs = hs.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = hs;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    };
    let (zb, zt) = field.shell_m;
    let mut pts: Vec<f32> = Vec::with_capacity(4 * n);
    let mut offs: Vec<DVec3> = Vec::with_capacity(n);
    while offs.len() < n {
        let z = 2.0 * rnd() - 1.0;
        let ph = std::f64::consts::TAU * rnd();
        let r = (1.0 - z * z).sqrt();
        let dir = DVec3::new(r * ph.cos(), r * ph.sin(), z);
        let t = 10f64.powf(1.0 + 4.0 * rnd());
        let o = dir * t;
        let (_, _, hh) = ecef_to_geodetic(anchor + o);
        if hh < zb || hh > zt {
            continue;
        }
        pts.extend([o.x as f32, o.y as f32, o.z as f32, (t * pa) as f32]);
        offs.push(o);
    }
    let dev = &gpu.device;
    let module = gpu.shader_module("clip_probe", pass::spirv::CLIP_PROBE);
    let cst = wgpu::ShaderStages::COMPUTE;
    let buf_entry = |b: u32, ty: wgpu::BufferBindingType| wgpu::BindGroupLayoutEntry { binding: b, visibility: cst, ty: wgpu::BindingType::Buffer { ty, has_dynamic_offset: false, min_binding_size: None }, count: None };
    let mut entries = CloudField::layout_entries(cst);
    entries.push(buf_entry(20, wgpu::BufferBindingType::Storage { read_only: true }));
    entries.push(buf_entry(21, wgpu::BufferBindingType::Storage { read_only: false }));
    entries.push(wgpu::BindGroupLayoutEntry {
        binding: 25,
        visibility: cst,
        ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false },
        count: None,
    });
    entries.push(wgpu::BindGroupLayoutEntry { binding: 26, visibility: cst, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None });
    entries.push(buf_entry(27, wgpu::BufferBindingType::Uniform));
    let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("clip_probe"), entries: &entries });
    let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("clip_probe"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
    let pipe = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("clip_probe"), layout: Some(&pl), module: &module, entry_point: Some("clip_probe_main"), compilation_options: Default::default(), cache: None });
    let mut out = Vec::with_capacity(2 * n);
    for start in (0..n).step_by(65_536) {
        let m = 65_536.min(n - start);
        let pb = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("points"), size: (16 * m) as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        gpu.queue.write_buffer(&pb, 0, bytemuck::cast_slice(&pts[4 * start..4 * (start + m)]));
        let ob = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("out"), size: (8 * m) as u64, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let rb = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("rb"), size: (8 * m) as u64, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let mut be = field.bind_entries();
        be.push(wgpu::BindGroupEntry { binding: 20, resource: pb.as_entire_binding() });
        be.push(wgpu::BindGroupEntry { binding: 21, resource: ob.as_entire_binding() });
        be.push(wgpu::BindGroupEntry { binding: 25, resource: wgpu::BindingResource::TextureView(&view) });
        be.push(wgpu::BindGroupEntry { binding: 26, resource: wgpu::BindingResource::Sampler(&clip.sampler) });
        be.push(wgpu::BindGroupEntry { binding: 27, resource: clip.uniform.as_entire_binding() });
        let bg = dev.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("clip_probe"), layout: &layout, entries: &be });
        let mut enc = dev.create_command_encoder(&Default::default());
        {
            let mut c = enc.begin_compute_pass(&Default::default());
            c.set_pipeline(&pipe);
            c.set_bind_group(0, &bg, &[]);
            c.dispatch_workgroups((m as u32).div_ceil(64), 1, 1);
        }
        enc.copy_buffer_to_buffer(&ob, 0, &rb, 0, (8 * m) as u64);
        gpu.queue.submit([enc.finish()]);
        rb.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("map"));
        let _ = dev.poll(wgpu::PollType::wait_indefinitely());
        out.extend_from_slice(bytemuck::cast_slice::<u8, f32>(&rb.slice(..).get_mapped_range().expect("mapped")));
        rb.unmap();
    }
    // CPU reference at the sample footprint (what the direct march evaluated), and at the
    // level's bake footprint (separates interpolation from band-limiting).
    let fpl = |l: i32| cs.bake_fp_scale * cs.v0_m * 2f64.powi(l);
    let mut cpu = Vec::with_capacity(n);
    let mut cpu_lv = Vec::with_capacity(n);
    for (k, o) in offs.iter().enumerate() {
        let fp = pts[4 * k + 3] as f64;
        let c = cloud_density(anchor + *o, dt_s, fp, &p, &s, &noise).sigma_t_per_m as f64;
        cpu.push(c);
        let lod = out[2 * k + 1];
        let c2 = if lod >= 0.0 {
            let l = lod.floor() as i32;
            let w = (lod - l as f32) as f64;
            let a = cloud_density(anchor + *o, dt_s, fpl(l).max(fp), &p, &s, &noise).sigma_t_per_m as f64;
            if w > 0.0 { a * (1.0 - w) + w * cloud_density(anchor + *o, dt_s, fpl(l + 1).max(fp), &p, &s, &noise).sigma_t_per_m as f64 } else { a }
        } else {
            c
        };
        cpu_lv.push(c2);
    }
    let max_sigma = cpu.iter().copied().fold(0.0, f64::max).max(1e-30);
    let mut by: BTreeMap<i32, (usize, f64, f64, f64, f64)> = BTreeMap::new();
    let (mut sum, mut mx, mut sum_i, mut mx_i, mut cloudy, mut over) = (0.0, 0.0f64, 0.0, 0.0f64, 0usize, 0usize);
    for k in 0..n {
        let g = out[2 * k] as f64;
        let e = (g - cpu[k]).abs();
        let ei = (g - cpu_lv[k]).abs();
        sum += e;
        mx = mx.max(e);
        sum_i += ei;
        mx_i = mx_i.max(ei);
        cloudy += (cpu[k] > 0.0 || g > 0.0) as usize;
        over += (e > 0.01 * max_sigma) as usize;
        let l = if out[2 * k + 1] < 0.0 { -1 } else { out[2 * k + 1].floor() as i32 };
        let b = by.entry(l).or_insert((0, 0.0, 0.0, 0.0, 0.0));
        b.0 += 1;
        b.1 += e;
        b.2 = b.2.max(e);
        b.3 += ei;
        b.4 = b.4.max(ei);
    }
    let pct = |x: f64| 100.0 * x / max_sigma;
    let levels: serde_json::Map<String, serde_json::Value> = by
        .iter()
        .map(|(l, b)| {
            let name = if *l < 0 { "direct".to_string() } else { format!("L{l}") };
            (name, serde_json::json!({"points": b.0, "mean_err_pct": pct(b.1 / b.0 as f64), "max_err_pct": pct(b.2), "interp_mean_err_pct": pct(b.3 / b.0 as f64), "interp_max_err_pct": pct(b.4)}))
        })
        .collect();
    let rep = serde_json::json!({
        "gpu": gpu.adapter_info.name, "points": n, "cloudy_points": cloudy, "camera_h_m": h_cam,
        "max_sigma_per_m": max_sigma, "shell_m": [zb, zt],
        "mean_err_pct_of_max": pct(sum / n as f64), "max_err_pct_of_max": pct(mx),
        "mean_err_pct_of_max_cloudy": pct(sum / cloudy.max(1) as f64),
        "points_above_1pct": over,
        "interp_only": {"mean_err_pct_of_max": pct(sum_i / n as f64), "max_err_pct_of_max": pct(mx_i)},
        "by_level": levels,
        "note": "error = |march density (baked where a level holds the point) - CPU f64 density at the march footprint|; interp_only compares with the CPU density at the level's bake footprint",
    });
    println!("{}", serde_json::to_string_pretty(&rep).unwrap());
    for e in gpu.take_errors() {
        eprintln!("wgpu error: {e}");
    }
}

/// clouds-0016: the published sun-transmittance map against a CPU march from ground points.
fn mode_shadow(args: &Args) {
    use stw_clouds::shadow::{SIZE, SUN_TRANSMITTANCE};
    let mut su = setup(args, TimingMode::Groups, 0);
    let hour: f64 = args.num("--utc-hour", 21.0);
    let n: usize = args.num("--n", 400);
    let (y, mo, d, _, _, _) = SNAPSHOT_UTC;
    let (hh, rem) = ((hour.floor() as u32), hour.fract() * 60.0);
    let t = if hh < 24 { Tt::from_utc(y, mo, d, hh, rem.floor() as u32, rem.fract() * 60.0) } else { Tt::from_utc(y, mo, d + 1, hh - 24, rem.floor() as u32, rem.fract() * 60.0) };
    su.bench.celestial = SkyState::compute(t, EarthOrientation::assume_ut1_eq_utc(t)).unwrap();
    // The owner view (docs/goals/valley-view.md): Valley View, 1.7 m eye, heading 156 deg.
    let terrain = su.bench.terrain.clone();
    let (lat0, lon0) = (40.701214f64.to_radians(), (-111.858794f64).to_radians());
    let g = ground_height(&terrain, geodetic_to_ecef(lat0, lon0, 0.0));
    let pos = geodetic_to_ecef(lat0, lon0, g + 1.7);
    let (e, nn, up) = enu(pos);
    let hd = 156f64.to_radians();
    // `--alt M`: the camera M metres above that ground (audit-sky); the checks stay on the ground.
    let eye = 1.7 + args.num("--alt", 0.0);
    let cam = geodetic_to_ecef(lat0, lon0, g + eye);
    let mut shots = static_shots(look_cam(cam, (nn * hd.cos() + e * hd.sin()).normalize(), 40.0, eye), eye, stw_clouds::shadow::LOW_SUN_FACTOR as usize * stw_clouds::shadow::ShadowSettings::default().slices as usize + 2);
    // `--fps F`: let the clouds drift at F frames per second for `--frames` frames; the map that is
    // published then is some builds old and is read where the wind has carried it.
    if let Some(fps) = args.val("--fps").map(|x| x.parse::<f64>().unwrap()) {
        let first = shots[0];
        shots = (0..args.num("--frames", 1100)).map(|i| Shot { t_s: i as f64 / fps, ..first }).collect();
    }
    let now = shots.last().unwrap().t_s;
    for (k, sh) in shots.iter().enumerate() {
        su.bench.frame(&su.gpu, sh, k == 0).expect("frame");
        su.bench.graph.finish(&su.gpu);
    }
    for e in su.gpu.take_errors() {
        eprintln!("wgpu error: {e}");
    }
    let sun = su.bench.celestial.sun_dir_from(pos);
    let marched = su.bench.clouds.lock().unwrap().sun_map.expect("no published map");
    let col = stw_clouds::cloud_column(pos, &su.snapshot);
    let map = su.bench.clouds.lock().unwrap().sun_map_at(pos, &col, now).unwrap();
    let (_, _, bytes) = su.bench.read_texture(&su.gpu, SUN_TRANSMITTANCE, 2);
    let row = (SIZE * 2).div_ceil(256) * 256;
    let texel = |i: i64, j: i64| -> f64 {
        let (i, j) = (i.clamp(0, SIZE as i64 - 1) as u32, j.clamp(0, SIZE as i64 - 1) as u32);
        let o = (j * row + 2 * i) as usize;
        lut_pass::f16_to_f32(u16::from_le_bytes([bytes[o], bytes[o + 1]])) as f64
    };
    {
        let all: Vec<f64> = (0..SIZE as i64 * SIZE as i64).map(|k| texel(k % SIZE as i64, k / SIZE as i64)).collect();
        let mean = all.iter().sum::<f64>() / all.len() as f64;
        let lo = all.iter().cloned().fold(f64::INFINITY, f64::min);
        eprintln!("map: mean {mean:.4} min {lo:.4} max {:.4}; sun {sun:?}; centre - camera {:?}", all.iter().cloned().fold(0.0, f64::max), map.centre - pos);
        let pgm: Vec<u8> = all.iter().map(|x| (x.clamp(0.0, 1.0) * 255.0) as u8).collect();
        let mut out = format!("P5 {SIZE} {SIZE} 255\n").into_bytes();
        out.extend(pgm);
        std::fs::write(out_dir("shadow").join(format!("map-{hour}.pgm")), out).unwrap();
    }
    // sun_vis.slang: uv = 0.5 + dot(p - centre, axis) / (2 half), bilinear, clamp to edge.
    let lookup = |map: &stw_clouds::shadow::SunMapping, p: DVec3| -> f64 {
        let u = 0.5 + (p - map.centre).dot(map.axis_u) / (2.0 * map.half_m);
        let v = 0.5 + (p - map.centre).dot(map.axis_v) / (2.0 * map.half_m);
        let (x, y) = (u * SIZE as f64 - 0.5, v * SIZE as f64 - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (i, j) = (x0 as i64, y0 as i64);
        (texel(i, j) * (1.0 - fx) + texel(i + 1, j) * fx) * (1.0 - fy) + (texel(i, j + 1) * (1.0 - fx) + texel(i + 1, j + 1) * fx) * fy
    };
    let (z0, z1) = su.bench.clouds.lock().unwrap().field.shell_m;
    let params = su.bench.clouds.lock().unwrap().params.clone();
    let fp = 2.0 * map.half_m / SIZE as f64 * stw_clouds::shadow::ShadowSettings::default().fp_texels;
    let elev = sun.dot(up).asin();
    // CPU: from the ground point along the sun, 20 m steps over the shell.
    let cpu_t = |p: DVec3| -> f64 {
        let mut tau = 0.0f64;
        let mut t = 0.0;
        let dt = 20.0;
        loop {
            let q = p + sun * (t + 0.5 * dt);
            let (_, _, h) = ecef_to_geodetic(q);
            if h > z1 {
                break;
            }
            if h >= z0 {
                tau += cloud_density(q, now, fp, &params, &su.snapshot, &su.noise).sigma_t_per_m as f64 * dt;
            }
            t += dt;
        }
        (-tau).exp()
    };
    let mut rng = 0x9e37_79b9_7f4a_7c15u64;
    let mut rnd = || {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng >> 11) as f64 / (1u64 << 53) as f64
    };
    let (mut err, mut err_still) = (Vec::new(), Vec::new());
    let mut agree = 0;
    let mut shadowed = 0;
    let mut rows = Vec::new();
    for _ in 0..n {
        let (dx, dy) = ((rnd() * 2.0 - 1.0) * 40_000.0, (rnd() * 2.0 - 1.0) * 40_000.0);
        let q = pos + e * dx + nn * dy;
        let (la, lo, _) = ecef_to_geodetic(q);
        let p = geodetic_to_ecef(la, lo, ground_height(&terrain, q));
        let (c, gv) = (cpu_t(p), lookup(&map, p));
        err.push((gv - c).abs());
        err_still.push((lookup(&marched, p) - c).abs());
        agree += usize::from((c < 0.5) == (gv < 0.5));
        shadowed += usize::from(c < 0.5);
        rows.push(serde_json::json!({"dx": dx, "dy": dy, "cpu": c, "gpu": gv}));
    }
    // Texel centres (the README tolerance): the CPU march along texel (i, j)'s own line, from
    // the point where it meets the height of the ground at the camera.
    let mut err_c = Vec::new();
    let mut err_full = Vec::new();
    for _ in 0..n {
        let span = (40_000.0 / map.half_m * SIZE as f64 / 2.0) as i64;
        let (i, j) = (SIZE as i64 / 2 + ((rnd() * 2.0 - 1.0) * span as f64) as i64, SIZE as i64 / 2 + ((rnd() * 2.0 - 1.0) * span as f64) as i64);
        let tx = 2.0 * map.half_m / SIZE as f64;
        let x = (i as f64 + 0.5) * tx - map.half_m;
        let y = (j as f64 + 0.5) * tx - map.half_m;
        // On the line, near the camera: the camera's offset from the centre minus its
        // components along the axes, then the texel's offsets.
        let off = pos - map.centre;
        let mut p = pos - map.axis_u * off.dot(map.axis_u) - map.axis_v * off.dot(map.axis_v) + map.axis_u * x + map.axis_v * y;
        for _ in 0..4 {
            let (_, _, h) = ecef_to_geodetic(p);
            p += sun * ((g - h) / elev.sin());
        }
        let c = cpu_t(p);
        err_c.push((texel(i, j) - c).abs());
        if (texel(i, j) - c).abs() > 0.3 {
            // heights (m) where the CPU finds cloud on this line, and the tau there
            let mut hs = Vec::new();
            let mut t = 0.0;
            loop {
                let q = p + sun * t;
                let (_, _, h) = ecef_to_geodetic(q);
                if h > z1 {
                    break;
                }
                let sg = cloud_density(q, now, fp, &params, &su.snapshot, &su.noise).sigma_t_per_m;
                if sg > 0.0 {
                    hs.push((h.round(), (t / 1000.0 * 10.0).round() / 10.0, sg));
                }
                t += 100.0;
            }
            let summary: Vec<_> = hs.iter().step_by((hs.len() / 12).max(1)).collect();
            eprintln!("texel ({i},{j}) gpu {:.3} cpu {:.3}: cloud at (h m, path km, sigma) {:?}", texel(i, j), c, summary);
        }
        // The whole line from the shell bottom (what the map integrates; differs from the
        // receiver's own transmittance where cloud lies below the receiver's height).
        let low = p - sun * ((g - z0) / elev.sin());
        err_full.push((texel(i, j) - cpu_t(low)).abs());
    }
    let over_c = err_c.iter().filter(|x| **x > 0.02).count();
    let over = err.iter().filter(|x| **x > 0.02).count();
    let rep = serde_json::json!({
        "utc_hour": hour, "sun_elev_deg": elev.to_degrees(), "points": n, "cpu_shadowed": shadowed,
        "abs_err": stats(&err), "map_age_s": now - marched.time_s, "abs_err_map_left_where_marched": stats(&err_still), "frac_over_0.02": over as f64 / n as f64,
        "texel_centre_abs_err": stats(&err_c), "texel_centre_frac_over_0.02": over_c as f64 / n as f64,
        "texel_centre_whole_line_abs_err": stats(&err_full), "texel_centre_whole_line_frac_over_0.02": err_full.iter().filter(|x| **x > 0.02).count() as f64 / n as f64, "binary_agree": agree as f64 / n as f64,
        "shell_m": [z0, z1], "points_detail": rows,
    });
    let dir = out_dir("shadow");
    std::fs::write(dir.join(format!("shadow-{hour}.json")), serde_json::to_string_pretty(&rep).unwrap()).unwrap();
    let mut r = rep.clone();
    r.as_object_mut().unwrap().remove("points_detail");
    println!("{}", serde_json::to_string_pretty(&r).unwrap());
}

fn main() {
    let args = Args(std::env::args().collect());
    match args.0.get(1).map(String::as_str) {
        Some("calibrate") => {
            let _ = load_clouds(&args);
        }
        Some("time") => mode_time(&args),
        Some("shots") => mode_shots(&args),
        Some("temporal") => mode_temporal(&args),
        Some("parity") if args.flag("--baked") => mode_parity_baked(&args),
        Some("parity") => mode_parity(&args),
        Some("shadow") => mode_shadow(&args),
        _ => {
            eprintln!("usage: clouds_bench calibrate|time|shots|temporal|parity [options] (see the file header)");
            std::process::exit(2);
        }
    }
    let _ = std::io::stdout().flush();
}
