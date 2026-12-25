//! Alpine ground cover for the surface resolve (ADR 0107): bakes `stw_ecology::alpine` for the
//! anchor nearest the camera and keeps its texture. The first bake blocks (a still must not
//! depend on timing); later anchors bake on a worker thread.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread::JoinHandle;

use glam::DVec3;
use stw_ecology::alpine::{self, Field, Kind, MIPS, N, STEP_M};
use stw_render_core::GpuContext;
use stw_terrain::Terrain;

/// Terrain level of the landform samples (about 2 m cells under the lidar).
const LEVEL: u8 = 22;

pub fn enabled() -> bool {
    std::env::var("STW_ALPINE").as_deref() != Ok("0")
}

/// The shader's `AlpineFrame` (layers/ecology/shaders/alpine.slang).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Frame {
    pub q: [i32; 4],
    pub sub: [f32; 4],
    pub rel: [f32; 4],
    pub east: [f32; 4],
    pub north: [f32; 4],
    pub plane: [[f32; 4]; 3],
    pub flow: [[f32; 4]; 4],
}

type Baked = Arc<Field>;

/// Water level (ellipsoidal m) of the lake whose padded mask holds (lat, lon) degrees.
pub type LakeLevelFn = stw_trees_broadleaf::shore::LakeLevelFn;

pub struct Alpine {
    terrain: Arc<Terrain>,
    lakes: Option<LakeLevelFn>,
    texture: wgpu::Texture,
    /// Anchor in the texture, and whether it holds alpine ground.
    held: Option<((i32, i32), bool)>,
    work: Option<JoinHandle<Baked>>,
    /// Day of year of the last frame.
    day: Arc<AtomicU32>,
}

/// Linear July albedo at (lat, lon) degrees.
fn july(t: &Terrain, la: f64, lo: f64) -> Option<[f32; 3]> {
    let n = stw_planet_shape::normal_from_geodetic(la.to_radians(), lo.to_radians());
    t.albedo.as_ref().and_then(|s| s.at_normal(n, 32)).map(|(c, _)| c)
}

/// The shared landform field over this terrain and its July albedo.
pub fn field(t: &Terrain, lakes: Option<&LakeLevelFn>, a: (i32, i32)) -> Baked {
    let plants = |la: f64, lo: f64| july(t, la, lo).map_or(1.0, alpine::plant_share);
    let t0 = std::time::Instant::now();
    let f = Field::shared(&|la, lo| t.height_at(la, lo, LEVEL).0 as f32, &plants, &|la, lo| lakes.and_then(|l| l(la, lo)), a);
    if t0.elapsed().as_secs_f64() > 0.05 {
        eprintln!("alpine: field at anchor {a:?} ({}) in {:.0} ms", if f.data.is_some() { "in the zone" } else { "none" }, t0.elapsed().as_secs_f64() * 1e3);
    }
    f
}

/// Bakes the first view's field on a worker while the rest of the engine loads: `Field::shared`
/// hands it to whoever asks for it next, and lets them wait for the remainder only.
/// `STW_ALPINE_EARLY=0`: bake when first asked for, as before.
pub fn start_early(t: Arc<Terrain>, lakes: Option<LakeLevelFn>, (lat, lon): (f64, f64)) {
    if std::env::var("STW_ALPINE_EARLY").as_deref() != Ok("0") {
        std::thread::spawn(move || {
            let t0 = std::time::Instant::now();
            let f = field(&t, lakes.as_ref(), alpine::anchor(lat, lon));
            eprintln!("stw: alpine field ({}) baked in {:.0} ms while loading", if f.data.is_some() { "in the zone" } else { "none" }, t0.elapsed().as_secs_f64() * 1e3);
        });
    }
}

impl Alpine {
    /// The field and today's snow threshold for the plant layers.
    pub fn ground_fn(&self) -> stw_grass::AlpineFn {
        let (t, lakes, day) = (self.terrain.clone(), self.lakes.clone(), self.day.clone());
        Arc::new(move |lat, lon| (field(&t, lakes.as_ref(), alpine::anchor(lat, lon)), alpine::snow_threshold(day.load(Ordering::Relaxed) as f64)))
    }

    pub fn new(gpu: &GpuContext, terrain: Arc<Terrain>, lakes: Option<LakeLevelFn>) -> Self {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("app.alpine_field"),
            size: wgpu::Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: 2 },
            mip_level_count: MIPS,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        Self { terrain, lakes, texture, held: None, work: None, day: Default::default() }
    }

    pub fn view(&self) -> wgpu::TextureView {
        self.texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
    }

    fn upload(&mut self, gpu: &GpuContext, f: Baked) {
        if let Some(d) = &f.data {
            let mut at = 0;
            for layer in 0..2 {
                for m in 0..MIPS {
                    let w = N as u32 >> m;
                    let len = (4 * w * w) as usize;
                    gpu.queue.write_texture(
                        wgpu::TexelCopyTextureInfo { texture: &self.texture, mip_level: m, origin: wgpu::Origin3d { x: 0, y: 0, z: layer }, aspect: wgpu::TextureAspect::All },
                        &d[at..at + len],
                        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4 * w), rows_per_image: Some(w) },
                        wgpu::Extent3d { width: w, height: w, depth_or_array_layers: 1 },
                    );
                    at += len;
                }
            }
        }
        self.held = Some((f.anchor, f.data.is_some()));
    }

    pub fn frame(&mut self, gpu: &GpuContext, cam: DVec3, day: u32) -> Frame {
        self.day.store(day, Ordering::Relaxed);
        let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(cam);
        let want = alpine::anchor(lat.to_degrees(), lon.to_degrees());
        if self.held.is_none() {
            let t0 = std::time::Instant::now();
            let b = field(&self.terrain, self.lakes.as_ref(), want);
            eprintln!("stw: the first frame waited {:.0} ms for its alpine field", t0.elapsed().as_secs_f64() * 1e3);
            self.upload(gpu, b);
        } else if self.work.as_ref().is_some_and(|w| w.is_finished()) {
            if let Ok(b) = self.work.take().unwrap().join() {
                self.upload(gpu, b);
            }
        } else if self.work.is_none() && self.held.is_some_and(|h| h.0 != want) {
            let (t, lakes) = (self.terrain.clone(), self.lakes.clone());
            self.work = Some(std::thread::spawn(move || field(&t, lakes.as_ref(), want)));
        }
        let Some((a, true)) = self.held else { return Frame::default() };
        let (la, lo) = alpine::anchor_deg(a);
        let up = stw_planet_shape::normal_from_geodetic(la.to_radians(), lo.to_radians());
        let east = DVec3::Z.cross(up).normalize();
        let north = up.cross(east);
        // Grid plane origin: any height does, only the horizontal parts are read.
        let origin = stw_planet_shape::geodetic_to_ecef(la.to_radians(), lo.to_radians(), 3_000.0);
        let units = cam * 256.0;
        let fl = units.floor();
        // Flow directions are constants of the planet (ENU at 40.58 N,
        // 111.62 W), not of the anchor, so their lines never move.
        let u0 = stw_planet_shape::normal_from_geodetic(40.58f64.to_radians(), (-111.62f64).to_radians());
        let e0 = DVec3::Z.cross(u0).normalize();
        let n0 = u0.cross(e0);
        let dir = |az: f64, dip: f64| {
            let (s, c) = az.to_radians().sin_cos();
            ((e0 * s + n0 * c) * dip.to_radians().sin() + u0 * dip.to_radians().cos()).normalize()
        };
        let v = |d: DVec3, w: f64| d.as_vec3().extend(w as f32).to_array();
        let plane = alpine::joints().map(DVec3::from_array).map(|d| v(d, cam.dot(d).rem_euclid(1024.0)));
        let flow = std::array::from_fn(|k| {
            let d = dir(45.0 * k as f64, 90.0);
            v(d, cam.dot(d).rem_euclid(4096.0))
        });
        Frame {
            q: [fl.x as i32, fl.y as i32, fl.z as i32, 1],
            sub: v(units - fl, alpine::snow_threshold(day as f64) as f64),
            rel: v(cam - origin, 1.0 / (N as f64 * STEP_M)),
            east: v(east, 0.0),
            north: v(north, 0.0),
            plane,
            flow,
        }
    }
}

/// Willow scrub is under 3 px high beyond this at 1080p and 45 degrees.
const WILLOW_RADIUS_M: f64 = 420.0;

/// Whether (lat, lon) degrees is slab or talus.
pub type RockFn = Arc<dyn Fn(f64, f64) -> bool + Send + Sync>;

/// Tree islands added to the near conifers (`ExtraTrees::place`): the same archetypes, always
/// drawn, because the stand's far layer does not know them.
/// Returns the test for rock underfoot that the shore willows use: it reads the field of the
/// placement in progress, never bakes one, so it may be called from rayon workers.
pub fn add_islands(x: &mut stw_trees_broadleaf::pass::ExtraTrees, terrain: Arc<Terrain>, lakes: Option<LakeLevelFn>) -> RockFn {
    use stw_trees_conifer_stand::{near::CONIFERS, shoots::archetype_of};
    let index = |name: &str| CONIFERS.iter().position(|c| c.name == name).expect("alpine conifer") as u32;
    let (fir, spruce) = (index("subalpine fir"), index("Engelmann spruce"));
    // a crown of the pass itself: its library lies before the extra archetypes
    use stw_trees_broadleaf::{crown::VARIANTS as OWN_VARIANTS, species::{DRUMMOND_WILLOW, SPECIES}};
    let willow = (DRUMMOND_WILLOW as u32 * OWN_VARIANTS).wrapping_sub(SPECIES.len() as u32 * OWN_VARIANTS);
    let inner = x.place.clone();
    let held: Arc<std::sync::Mutex<Option<Arc<alpine::Field>>>> = Default::default();
    let (slot, t) = (held.clone(), terrain.clone());
    x.place = Arc::new(move |lat, lon, r| {
        let mut all = inner(lat, lon, r);
        let height = |la: f64, lo: f64| terrain.height_at(la, lo, LEVEL).0;
        // The lake and ground within a root's depth of its level. The lidar surface of a tarn is up to
        // 0.7 m (June high stand) under it; 0.35 m deeper lies the slope under the outlet (`is_spill`).
        let wet = |la: f64, lo: f64, h: f64| lakes.as_ref().and_then(|l| l(la, lo)).is_some_and(|s| (-1.05..0.7).contains(&(h - s)));
        all.retain(|t| {
            // the ground's height: a base is sunk by a share of the tree's, which reads as a spill
            let (la, lo, _) = stw_planet_shape::ecef_to_geodetic(t.base);
            let (la, lo) = (la.to_degrees(), lo.to_degrees());
            !wet(la, lo, height(la, lo))
        });
        let ground = field(&terrain, lakes.as_ref(), alpine::anchor(lat, lon));
        *held.lock().unwrap() = Some(ground.clone());
        let wood = |la: f64, lo: f64| july(&terrain, la, lo).map_or(0.0, |c| alpine::wood_share(c, ground.stone(la, lo)));
        let mix = |la: f64, lo: f64, h: f64, nu: f32| {
            ground.mix(la, lo, stw_planet_shape::geodetic_to_ecef(la.to_radians(), lo.to_radians(), h).to_array(), nu, 2.0)
        };
        let mut trees = alpine::islands(&height, &wood, &wet, lat, lon, r);
        if ground.data.is_some() {
            trees.extend(alpine::willows(&height, &mix, &wet, lat, lon, r.min(WILLOW_RADIUS_M)));
        }
        all.extend(trees.into_iter().map(|t| stw_trees_broadleaf::pass::ExtTree {
            base: stw_planet_shape::geodetic_to_ecef(t.lat.to_radians(), t.lon.to_radians(), t.h - 0.05 * t.height_m as f64),
            archetype: match t.kind {
                // open-grown forms (1, 2) or a bush (3), never the bare stem of a closed stand (0)
                Kind::Spruce => archetype_of(spruce, if t.height_m < 5.5 { 3 } else { 1 + t.seed % 2 }, t.height_m),
                Kind::Fir => archetype_of(fir, if t.height_m < 5.5 { 3 } else { 1 + t.seed % 2 }, t.height_m),
                Kind::Willow => willow.wrapping_add(t.seed % OWN_VARIANTS),
            },
            height_m: t.height_m,
            yaw: (t.seed >> 8 & 0xff) as f32 / 256.0 * std::f32::consts::TAU,
            seed: t.seed,
            fade_u: -1.0,
        }));
        all
    });
    Arc::new(move |la, lo| {
        let Some(f) = slot.lock().unwrap().clone().filter(|f| f.data.is_some()) else { return false };
        let p = stw_planet_shape::geodetic_to_ecef(la.to_radians(), lo.to_radians(), t.height_at(la, lo, LEVEL).0);
        let m = f.mix(la, lo, p.to_array(), 1.0, 2.0);
        m.w * (m.slab + m.talus) > 0.5
    })
}
