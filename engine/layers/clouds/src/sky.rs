//! `clouds.sky` (clouds-0016): the sky irradiance at the camera as the sky actually is,
//! clouds included, as a per-channel ratio over the clear sky (`CloudState::sky_ratio`).
//!
//! Under broken cumulus the diffuse irradiance rises well above clear sky: the sunlit
//! cloud sides are far brighter than the blue sky they hide (Berg, Kassianov, Long and
//! Mills 2011, JGR 116 D01202, eight ARM SGP summers: instantaneous diffuse up to
//! 225 W m^-2 above clear sky). The engine's sky term came from the clear-sky SH9 alone,
//! so ground in a cloud shadow got clear-sky fill only (about 10% of sunlit at 15:00).
//!
//! Every `EVERY` frames `sky_main` (march.slang) marches `DIRS` cosine-weighted directions
//! over the camera's hemisphere with the view's `march_seg`, each ray in `PARTS` pieces on
//! separate threads, and writes the pieces' radiance and transmittance and the clear sky;
//! `ratio` composites them (cloud radiance plus the clear sky through the cloud, over the
//! clear sky, same quadrature). The copy is
//! mapped the next frame (already submitted), read without waiting, and the ratio of the
//! two sums is smoothed exponentially over `SMOOTH_S` seconds of frame time, so a cloud
//! crossing the sun does not make the ambient jump. The sun term alone carries the cloud
//! shadow (ADR 0037).
//!
//! Limits (step one): one ratio for everything in view, wherever it is (terrain 20 km away
//! gets the camera's sky), and no directional shape (a cloud bank on one side brightens
//! every normal alike). Step two (task clouds-0022): scale the SH9 per band, or a coarse
//! per-region ratio from the same march.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use stw_atmosphere::sky_pass::{consumer_bind_group, consumer_layout};
use stw_render_core::{GpuContext, Pass, PassContext, PassDesc, PassKind, ResourceId, Resources};

use crate::field::CloudField;
use crate::pass::{bind_key, compute_pipeline, spirv, uniform_entry, SharedCloudState, CLIPMAP};

pub const SKY_PASS: &str = "clouds.sky";
/// Directions per update (16 rings x 16 azimuths in `sky_main`).
pub const DIRS: u64 = 256;
/// Pieces per direction, one thread each (`SKY_PARTS` in march.slang).
pub const PARTS: usize = 8;
/// Frames between updates.
pub const EVERY: u64 = 4;
/// Time constant of the ratio's smoothing (s of frame time).
pub const SMOOTH_S: f64 = 3.0;
const BYTES: u64 = DIRS * (PARTS as u64 + 1) * 16;

const FREE: u8 = 0;
const COPIED: u8 = 1;
const MAPPING: u8 = 2;
const READY: u8 = 3;

const READS: &[ResourceId] = &[
    CLIPMAP,
    stw_atmosphere::lut_pass::TRANSMITTANCE_LUT,
    stw_atmosphere::lut_pass::MULTISCATTER_LUT,
    stw_atmosphere::sky_pass::SKY_VIEW_LUT,
    stw_atmosphere::lut_pass::MIE_PHASE_LUT,
    stw_atmosphere::sky_pass::ATMO_PARAMS,
    stw_atmosphere::sky_pass::ATMO_FRAME,
    stw_atmosphere::sky_pass::SKY_SH9,
    stw_atmosphere::sky_pass::AP_INSCATTER,
    stw_atmosphere::sky_pass::AP_TRANSMITTANCE,
];

/// The update itself. `clouds.march` runs it inside its own compute pass ([`joined`]): 2,048
/// threads leave the GPU idle while they wait for their samples, so alone they held up every
/// fourth frame by 0.3 to 0.9 ms (L40S). Nothing it reads or writes depends on the march.
pub(crate) struct SkyUpdate {
    state: SharedCloudState,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    atmo_layout: wgpu::BindGroupLayout,
    out: wgpu::Buffer,
    /// Readback ring: buffer, state, frame of the copy.
    ring: Vec<(wgpu::Buffer, Arc<AtomicU8>, u64)>,
    bind: Option<(u64, wgpu::BindGroup, wgpu::BindGroup)>,
    frame: u64,
    /// Frame of the last history reset: copies from before it are dropped.
    reset_frame: u64,
    /// Ring slot of the update recorded in this frame's march, not copied yet.
    recorded: Option<usize>,
}

/// `clouds.sky`: records the update, or with the update joined to the march only its copy.
pub struct SkyPass {
    update: SharedSky,
    joined: bool,
}

pub(crate) type SharedSky = Arc<std::sync::Mutex<SkyUpdate>>;

/// Whether the march records the update (`STW_CLOUD_SKY_JOIN=0`: a compute pass of its own).
pub(crate) fn joined() -> bool {
    std::env::var("STW_CLOUD_SKY_JOIN").map_or(true, |v| v != "0")
}

type SkySample = (u64, [f32; 3], Vec<[f32; 4]>);

// Undo sky_main's rotating quadrature before temporal filtering. Keep
// transmission separate so the clear sky retains its angular resolution.
fn directions(v: &[[f32; 4]], old: &mut Option<Box<[[f32; 4]; 256]>>, dt: f64) {
    let a = if old.is_some() { 1.0 - (-dt / 0.55).exp() as f32 } else { 1.0 };
    let grid = old.get_or_insert_with(|| Box::new([[0.; 4]; 256]));
    let offset = v[PARTS][3] * 16. / std::f32::consts::TAU;
    for (r, ring) in v.chunks_exact(16 * (PARTS + 1)).enumerate() {
        let mut rays = [[0., 0., 0., 1.]; 16];
        for (ray, parts) in rays.iter_mut().zip(ring.chunks_exact(PARTS + 1)) {
            for p in &parts[..PARTS] {
                for c in 0..3 {
                    ray[c] += ray[3] * p[c];
                }
                ray[3] *= p[3];
            }
        }
        for j in 0..16 {
            let x = (j as f32 - offset).rem_euclid(16.);
            let left = rays[x as usize % 16];
            let right = rays[(x as usize + 1) % 16];
            let dst = &mut grid[r * 16 + j];
            for c in 0..4 {
                let value = left[c] + (right[c] - left[c]) * x.fract();
                dst[c] += (value - dst[c]) * a;
            }
        }
    }
}

impl SkyPass {
    pub(crate) fn new(update: SharedSky) -> SkyPass {
        SkyPass { update, joined: joined() }
    }
}

impl SkyUpdate {
    pub(crate) fn new(gpu: &GpuContext, state: SharedCloudState) -> SkyUpdate {
        let dev = &gpu.device;
        let cs = wgpu::ShaderStages::COMPUTE;
        let mut entries = CloudField::layout_entries(cs);
        entries.extend([
            uniform_entry(6, cs),
            wgpu::BindGroupLayoutEntry {
                binding: 25,
                visibility: cs,
                ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2Array, multisampled: false },
                count: None,
            },
            wgpu::BindGroupLayoutEntry { binding: 26, visibility: cs, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            uniform_entry(27, cs),
            wgpu::BindGroupLayoutEntry {
                binding: 28,
                visibility: cs,
                ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: false }, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            },
        ]);
        let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(SKY_PASS), entries: &entries });
        let atmo_layout = consumer_layout(dev);
        let pipeline = compute_pipeline(gpu, SKY_PASS, spirv::MARCH, "sky_main", &[&layout, &atmo_layout]);
        let out = dev.create_buffer(&wgpu::BufferDescriptor { label: Some(SKY_PASS), size: BYTES, usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC, mapped_at_creation: false });
        let ring = (0..3)
            .map(|_| {
                let b = dev.create_buffer(&wgpu::BufferDescriptor { label: Some("clouds.sky_readback"), size: BYTES, usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
                (b, Arc::new(AtomicU8::new(FREE)), 0)
            })
            .collect();
        SkyUpdate { state, pipeline, layout, atmo_layout, out, ring, bind: None, frame: 0, reset_frame: 0, recorded: None }
    }

    /// Maps copies from earlier (submitted) frames; returns the newest ratio that arrived and
    /// the frame of its copy.
    fn collect(&mut self, gpu: &GpuContext) -> Option<SkySample> {
        for (buf, st, f) in &self.ring {
            if st.load(Ordering::SeqCst) == COPIED && *f < self.frame {
                st.store(MAPPING, Ordering::SeqCst);
                let s = st.clone();
                buf.slice(..).map_async(wgpu::MapMode::Read, move |r| s.store(if r.is_ok() { READY } else { FREE }, Ordering::SeqCst));
            }
        }
        let _ = gpu.device.poll(wgpu::PollType::Poll);
        let mut newest: Option<SkySample> = None;
        for (buf, st, f) in &self.ring {
            if st.load(Ordering::SeqCst) == READY {
                let v: Vec<[f32; 4]> = bytemuck::cast_slice(&buf.slice(..).get_mapped_range().expect("mapped")).to_vec();
                buf.unmap();
                st.store(FREE, Ordering::SeqCst);
                if let Some(r) = ratio(&v)
                    && newest.as_ref().is_none_or(|n| n.0 < *f)
                {
                    newest = Some((*f, r, v));
                }
            }
        }
        newest
    }

    /// Takes in what earlier updates brought back and, on the frames that update, returns the
    /// pipeline and bind groups to dispatch (`GROUPS` workgroups), then `copy`.
    pub(crate) fn begin(&mut self, gpu: &GpuContext, res: &Resources, generation: u64) -> Option<(&wgpu::ComputePipeline, &wgpu::BindGroup, &wgpu::BindGroup)> {
        self.frame += 1;
        let got = self.collect(gpu);
        {
            let mut st = self.state.lock().unwrap();
            if st.frames <= 1 {
                // history reset (path start, teleport): drop the ratio and what is in flight
                self.reset_frame = self.frame;
                st.sky_ratio = None;
                st.sky_directions = None;
            }
            // dt since the last arrival: EVERY frames of this frame's dt
            let dt = st.frame.frame_dt_s * EVERY as f64;
            if let Some((_, r, v)) = got.filter(|g| g.0 >= self.reset_frame) {
                directions(&v, &mut st.sky_directions, dt);
                st.sky_ratio = Some(smooth(st.sky_ratio, r, dt));
            }
        }
        if self.frame % EVERY != 1 && self.state.lock().unwrap().sky_ratio.is_some() {
            return None;
        }
        let Some(k) = self.ring.iter().position(|r| r.1.load(Ordering::SeqCst) == FREE) else { return None };
        let key = bind_key(generation, self.state.lock().unwrap().field_gen);
        if self.bind.as_ref().is_none_or(|b| b.0 != key) {
            let st = self.state.lock().unwrap();
            let mut entries = st.field.bind_entries();
            let clip = st.clipmap.as_ref().expect("cloud_passes creates the clipmap");
            entries.push(wgpu::BindGroupEntry { binding: 6, resource: st.uniform.as_ref().unwrap().as_entire_binding() });
            entries.push(wgpu::BindGroupEntry { binding: 25, resource: wgpu::BindingResource::TextureView(res.view(CLIPMAP)) });
            entries.push(wgpu::BindGroupEntry { binding: 26, resource: wgpu::BindingResource::Sampler(&clip.sampler) });
            entries.push(wgpu::BindGroupEntry { binding: 27, resource: clip.uniform.as_entire_binding() });
            entries.push(wgpu::BindGroupEntry { binding: 28, resource: self.out.as_entire_binding() });
            let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(SKY_PASS), layout: &self.layout, entries: &entries });
            let ag = consumer_bind_group(gpu, res, &self.atmo_layout);
            self.bind = Some((key, bg, ag));
        }
        self.recorded = Some(k);
        let (_, bg, ag) = self.bind.as_ref().unwrap();
        Some((&self.pipeline, bg, ag))
    }

    /// Copies the update dispatched this frame into its readback buffer.
    fn copy(&mut self, enc: &mut wgpu::CommandEncoder) {
        let Some(k) = self.recorded.take() else { return };
        enc.copy_buffer_to_buffer(&self.out, 0, &self.ring[k].0, 0, BYTES);
        self.ring[k].1.store(COPIED, Ordering::SeqCst);
        self.ring[k].2 = self.frame;
    }
}

pub(crate) const GROUPS: u32 = (DIRS * PARTS as u64).div_ceil(64) as u32;

/// Cloudy over clear sky irradiance from `sky_main`'s output: per direction `PARTS` pieces
/// (radiance, transmittance) front to back, then the clear sky.
pub fn ratio(v: &[[f32; 4]]) -> Option<[f32; 3]> {
    let mut a = [0.0f64; 3];
    let mut b = [0.0f64; 3];
    for d in v.chunks_exact(PARTS + 1) {
        let mut t = 1.0f64;
        let clear = d[PARTS];
        for p in &d[..PARTS] {
            for c in 0..3 {
                a[c] += t * p[c] as f64;
            }
            t *= p[3] as f64;
        }
        for c in 0..3 {
            a[c] += t * clear[c] as f64;
            b[c] += clear[c] as f64;
        }
    }
    if a.iter().chain(b.iter()).any(|x| !x.is_finite()) || b.iter().any(|&x| x <= 0.0) {
        return None;
    }
    Some(std::array::from_fn(|c| (a[c] / b[c]) as f32))
}

/// Exponential smoothing of the ratio towards `new` over `dt` seconds (None: snap).
pub fn smooth(old: Option<[f32; 3]>, new: [f32; 3], dt: f64) -> [f32; 3] {
    match old {
        Some(o) => {
            let k = 1.0 - (-dt.max(0.0) / SMOOTH_S).exp();
            std::array::from_fn(|c| o[c] + (new[c] - o[c]) * k as f32)
        }
        _ => new,
    }
}

impl Pass for SkyPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: SKY_PASS, kind: PassKind::Copy, reads: READS, writes: &[], max_dispatches: 1 }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let mut u = self.update.lock().unwrap();
        let (gpu, res, generation) = (ctx.gpu, ctx.resources, ctx.generation);
        if !self.joined
            && let Some((pipeline, bg, ag)) = u.begin(gpu, res, generation)
        {
            let mut c = ctx.encoder().begin_compute_pass(&wgpu::ComputePassDescriptor { label: Some(SKY_PASS), timestamp_writes: None });
            c.set_pipeline(pipeline);
            c.set_bind_group(0, bg, &[]);
            c.set_bind_group(1, ag, &[]);
            c.dispatch_workgroups(GROUPS, 1, 1);
        }
        u.copy(ctx.encoder());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_and_rotating_sky() {
        let stride = PARTS + 1;
        let mut v = vec![[0., 0., 0., 1.]; DIRS as usize * stride];
        v[PARTS][3] = 0.;
        let mut grid = None;
        directions(&v, &mut grid, 1.);
        assert!(grid.as_ref().unwrap().iter().all(|p| *p == [0., 0., 0., 1.]));

        // A half-bin rotation straddles north of east and south of east.
        v[PARTS][3] = std::f32::consts::TAU / 32.;
        v[15 * stride] = [2., 0., 0., 0.5];
        v[15 * stride + 1] = [0., 4., 0., 0.5];
        grid = None;
        directions(&v, &mut grid, 1.);
        let sky = grid.unwrap();
        assert_eq!(sky[0], [1., 1., 0., 0.625]);
        assert_eq!(sky[15], sky[0]);
        assert_eq!(sky[16], [0., 0., 0., 1.]);
    }

    #[test]
    fn ratio_of_sums() {
        // direction 1: first piece L 2 (red), T 0.5, the rest clear: 2 + 0.5 x clear
        // direction 2: no cloud
        let mut v = Vec::new();
        v.push([2.0, 0.0, 0.0, 0.5]);
        v.extend([[0.0, 0.0, 0.0, 1.0]; PARTS - 1]);
        v.push([1.0, 1.0, 2.0, 0.0]);
        v.extend([[0.0, 0.0, 0.0, 1.0]; PARTS]);
        v.push([1.0, 1.0, 2.0, 0.0]);
        assert_eq!(ratio(&v), Some([1.75, 0.75, 0.75]));
        let mut z = vec![[0.0, 0.0, 0.0, 1.0]; PARTS];
        z.push([0.0, 1.0, 1.0, 0.0]);
        assert_eq!(ratio(&z), None);
    }

    #[test]
    fn smoothing_converges() {
        let mut r = smooth(None, [1.0; 3], 0.04);
        assert_eq!(r, [1.0; 3]);
        for _ in 0..1000 {
            r = smooth(Some(r), [2.0; 3], 0.04);
        }
        assert!((r[0] - 2.0).abs() < 1e-3);
        // one step moves about dt / SMOOTH_S of the way
        let s = smooth(Some([1.0; 3]), [2.0; 3], 0.04);
        assert!((s[0] - 1.0 - 0.04 / SMOOTH_S as f32).abs() < 1e-4);
    }
}
