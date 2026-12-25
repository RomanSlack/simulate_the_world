//! Alpine ground cover for the surface resolve (ADR 0107): bakes `stw_ecology::alpine` for the
//! anchors nearest the camera, near and distant, and keeps their textures. Bakes run
//! on worker threads. The first frame waits for the near one; a still waits for every one, because
//! it must not depend on timing.

use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread::JoinHandle;

use glam::DVec3;
use stw_ecology::alpine::{self, FAR_ANCHOR_DEG, FAR_N, FAR_STEP_M, Field, Kind, MIPS, N, STEP_M};
use stw_render_core::GpuContext;
use stw_terrain::Terrain;

/// Terrain level of the landform samples (about 2 m cells under the lidar).
const LEVEL: u8 = 22;
/// The same for the distant ring (about 20 m cells).
const FAR_LEVEL: u8 = 19;

pub fn enabled() -> bool {
    std::env::var("STW_ALPINE").as_deref() != Ok("0")
}

/// `STW_ALPINE_CUTS=0`: every pixel reads the field and its textures have full size from the
/// start, to compare picture and time in one build.
fn cuts() -> bool {
    std::env::var("STW_ALPINE_CUTS").as_deref() != Ok("0")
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
    pub far: [[f32; 4]; 3],
    pub up: [f32; 4],
}

type Baked = Arc<Field>;

/// The near and the distant field as the resolve binds them, and how often they were replaced.
pub type Views = Arc<Mutex<(u64, [wgpu::TextureView; 2])>>;

/// Water level (ellipsoidal m) of the lake whose padded mask holds (lat, lon) degrees.
pub type LakeLevelFn = stw_trees_broadleaf::shore::LakeLevelFn;

type BakeFn = fn(&Terrain, Option<&LakeLevelFn>, (i32, i32)) -> Baked;

/// One square grid round the lattice point nearest the camera: its texture and the bake under way.
struct Ring {
    label: &'static str,
    n: usize,
    lattice_deg: f64,
    bake: BakeFn,
    /// One texel until there is alpine ground near (`STW_ALPINE_CUTS=0`: full size at once).
    texture: wgpu::Texture,
    /// Anchor in the texture, and whether it holds alpine ground.
    held: Option<((i32, i32), bool)>,
    work: Option<JoinHandle<Baked>>,
}

pub struct Alpine {
    terrain: Arc<Terrain>,
    lakes: Option<LakeLevelFn>,
    /// Wait for the worker (headless): which field a frame shows must not depend on how fast it
    /// was baked.
    pub wait: bool,
    /// A run whose pictures must not depend on timing: it also waits for the first distant ring.
    pub still: bool,
    /// Shaded floor under the real plants instead of painted cushions (`STW_TURF_FLOOR=1`).
    floor: bool,
    near: Ring,
    far: Ring,
    views: Views,
    cuts: bool,
    /// Snow threshold of the last frame, as f32 bits
    /// (snow-free until then, or plants placed before it would find snow everywhere)
    snow: Arc<AtomicU32>,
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
    let f = Field::shared(&|la, lo| t.height_only(la, lo, LEVEL) as f32, &plants, &|la, lo| lakes.and_then(|l| l(la, lo)), a);
    if t0.elapsed().as_secs_f64() > 0.05 {
        eprintln!("alpine: field at anchor {a:?} ({}) in {:.0} ms", if f.data.is_some() { "in the zone" } else { "none" }, t0.elapsed().as_secs_f64() * 1e3);
    }
    f
}

/// The distant ring round lattice point `a` of `FAR_ANCHOR_DEG`.
fn far_field(t: &Terrain, lakes: Option<&LakeLevelFn>, a: (i32, i32)) -> Baked {
    let plants = |la: f64, lo: f64| july(t, la, lo).map_or(1.0, alpine::plant_share);
    let t0 = std::time::Instant::now();
    let at = (a.0 as f64 * FAR_ANCHOR_DEG, a.1 as f64 * FAR_ANCHOR_DEG);
    let data = alpine::bake(&|la, lo| t.height_only(la, lo, FAR_LEVEL) as f32, &plants, &|la, lo| lakes.and_then(|l| l(la, lo)), a, FAR_ANCHOR_DEG, FAR_N, FAR_STEP_M);
    eprintln!("alpine: distant ring at {at:?} ({}) in {:.0} ms", if data.is_some() { "in the zone" } else { "none" }, t0.elapsed().as_secs_f64() * 1e3);
    Arc::new(Field { anchor: a, data, n: FAR_N })
}

/// Whether the worker's result is taken this frame.
fn due<T>(work: &Option<JoinHandle<T>>, wait: bool) -> bool {
    work.as_ref().is_some_and(|w| wait || w.is_finished())
}

impl Alpine {
    /// The field and today's snow threshold for the plant layers.
    pub fn ground_fn(&self) -> stw_grass::AlpineFn {
        let (t, lakes, snow) = (self.terrain.clone(), self.lakes.clone(), self.snow.clone());
        Arc::new(move |lat, lon| (field(&t, lakes.as_ref(), alpine::anchor(lat, lon)), f32::from_bits(snow.load(Ordering::Relaxed))))
    }

    pub fn new(gpu: &GpuContext, terrain: Arc<Terrain>, lakes: Option<LakeLevelFn>) -> Self {
        let near = Ring::new(gpu, "app.alpine_field", N, alpine::ANCHOR_DEG, field);
        let far = Ring::new(gpu, "app.alpine_far", FAR_N, FAR_ANCHOR_DEG, far_field);
        let views = Arc::new(Mutex::new((0, [near.view(), far.view()])));
        Self { terrain, lakes, wait: false, still: false, floor: std::env::var("STW_TURF_FLOOR").is_ok_and(|v| v == "1"), near, far, views, cuts: cuts(), snow: Arc::new(AtomicU32::new(alpine::snow_threshold(250.0, 0).to_bits())) }
    }

    pub fn views(&self) -> Views {
        self.views.clone()
    }

    pub fn frame(&mut self, gpu: &GpuContext, cam: DVec3, day: u32, year: i32) -> Frame {
        let snow = alpine::snow_threshold(day as f64, year);
        self.snow.store(snow.to_bits(), Ordering::Relaxed);
        let (la, lo, h) = stw_planet_shape::ecef_to_geodetic(cam);
        let (lat, lon) = (la.to_degrees(), lo.to_degrees());
        // Both bakes start before either is waited for. Grass and trees need the near field in the
        // first frame anyway, so that frame waits for it.
        for r in [&mut self.near, &mut self.far] {
            r.start(&self.terrain, self.lakes.as_ref(), lat, lon);
        }
        let (first, first_far) = (self.near.held.is_none(), self.still && self.far.held.is_none());
        let new = [self.near.take(gpu, self.wait || first), self.far.take(gpu, self.wait || first_far)];
        if new.contains(&true) {
            let mut v = self.views.lock().unwrap();
            *v = (v.0 + 1, [self.near.view(), self.far.view()]);
        }
        let on = [&self.near, &self.far].map(|r| r.held.is_some_and(|h| h.1));
        if on == [false; 2] {
            return Frame::default();
        }
        let v = |d: DVec3, w: f64| d.as_vec3().extend(w as f32).to_array();
        // Plane of a grid: camera from its origin and its axes. Any origin height does, only the
        // horizontal parts are read.
        let plane_of = |r: &Ring, step_m: f64| {
            let a = r.held.map_or((0, 0), |h| h.0);
            let (la, lo) = (a.0 as f64 * r.lattice_deg, a.1 as f64 * r.lattice_deg);
            let (cn, ce) = alpine::cell_m(a, r.lattice_deg, step_m);
            let scale = |cell: f64| 1.0 / (r.n as f64 * cell);
            let up = stw_planet_shape::normal_from_geodetic(la.to_radians(), lo.to_radians());
            let east = DVec3::Z.cross(up).normalize();
            let origin = stw_planet_shape::geodetic_to_ecef(la.to_radians(), lo.to_radians(), 3_000.0);
            [v(cam - origin, 0.0), v(east, scale(ce)), v(up.cross(east), scale(cn))]
        };
        let [rel, east, north] = plane_of(&self.near, STEP_M);
        let far = plane_of(&self.far, FAR_STEP_M);
        let units = cam * 256.0;
        let fl = units.floor();
        // Flow directions are constants of the planet (ENU at 40.58 N, 111.62 W), not of the
        // anchor, so their lines never move.
        let u0 = stw_planet_shape::normal_from_geodetic(40.58f64.to_radians(), (-111.62f64).to_radians());
        let e0 = DVec3::Z.cross(u0).normalize();
        let n0 = u0.cross(e0);
        let plane = alpine::joints().map(DVec3::from_array).map(|d| v(d, cam.dot(d).rem_euclid(1024.0)));
        let flow = std::array::from_fn(|k| {
            let (s, c) = (45.0 * k as f64).to_radians().sin_cos();
            let d = (e0 * s + n0 * c).normalize();
            v(d, cam.dot(d).rem_euclid(4096.0))
        });
        Frame {
            q: [fl.x as i32, fl.y as i32, fl.z as i32, on[0] as i32 + 2 * on[1] as i32 + 4 * self.floor as i32],
            sub: v(units - fl, snow as f64),
            rel,
            east,
            north,
            plane,
            flow,
            far,
            up: v(stw_planet_shape::normal_from_geodetic(la, lo), if self.cuts { h - alpine::ICE_FLOOR_M.0 as f64 } else { 1e9 }),
        }
    }
}

impl Ring {
    fn new(gpu: &GpuContext, label: &'static str, n: usize, lattice_deg: f64, bake: BakeFn) -> Self {
        let side = if cuts() { 1 } else { n };
        Self { label, n, lattice_deg, bake, texture: Self::texture(gpu, label, side), held: None, work: None }
    }

    fn texture(gpu: &GpuContext, label: &str, side: usize) -> wgpu::Texture {
        gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: side as u32, height: side as u32, depth_or_array_layers: 2 },
            mip_level_count: MIPS.min(side.ilog2() + 1),
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        })
    }

    fn view(&self) -> wgpu::TextureView {
        self.texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
    }

    /// Bakes on a worker for the lattice point nearest the camera, unless it is held or under way.
    fn start(&mut self, terrain: &Arc<Terrain>, lakes: Option<&LakeLevelFn>, lat: f64, lon: f64) {
        let want = ((lat / self.lattice_deg).round() as i32, (lon / self.lattice_deg).round() as i32);
        if self.work.is_none() && self.held.is_none_or(|h| h.0 != want) {
            let (t, lakes, bake) = (terrain.clone(), lakes.cloned(), self.bake);
            self.work = Some(std::thread::spawn(move || bake(&t, lakes.as_ref(), want)));
        }
    }

    /// Takes the bake if it is finished, or waits for it. Whether the texture was replaced.
    fn take(&mut self, gpu: &GpuContext, wait: bool) -> bool {
        if !due(&self.work, wait) {
            return false;
        }
        self.work.take().unwrap().join().is_ok_and(|b| self.upload(gpu, b))
    }

    fn upload(&mut self, gpu: &GpuContext, f: Baked) -> bool {
        debug_assert_eq!(f.n, self.n, "{}", self.label);
        let grow = f.data.is_some() && self.texture.width() as usize != self.n;
        if grow {
            self.texture = Self::texture(gpu, self.label, self.n);
        }
        if let Some(d) = &f.data {
            let mut at = 0;
            for layer in 0..2 {
                for m in 0..MIPS {
                    let w = self.n as u32 >> m;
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
        grow
    }
}

/// Islands ask the near grid what they stand on: it reaches 4.1 km from an anchor that lies up to
/// 1.4 km from the camera, and its broadest means need 160 m more.
const ISLAND_RADIUS_M: f64 = 2_500.0;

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
            // the ground's height: a base is sunk by a share of the tree's height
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
        let mut trees = alpine::islands(&height, &wood, &wet, lat, lon, r.min(ISLAND_RADIUS_M));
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

#[cfg(test)]
mod tests {
    use super::due;

    /// A still at the second pose of a list showed the first pose's field, or its own, by the
    /// speed of the machine.
    #[test]
    fn a_waiting_run_takes_the_field_however_slow_the_bake() {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let work = Some(std::thread::spawn(move || rx.recv().is_ok()));
        assert!(!due(&work, false) && due(&work, true));
        tx.send(()).unwrap();
        assert!(work.is_some_and(|w| w.join().unwrap()));
        assert!(!due::<bool>(&None, true));
    }
}
