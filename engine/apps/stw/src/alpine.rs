//! Alpine ground cover for the surface resolve (ADR 0107): bakes `stw_ecology::alpine` for the
//! anchor nearest the camera and keeps its texture. The first bake blocks (a still must not
//! depend on timing); later anchors bake on a worker thread.

use std::sync::Arc;
use std::thread::JoinHandle;

use glam::DVec3;
use stw_ecology::alpine::{self, MIPS, N, STEP_M};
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

type Baked = ((i32, i32), Option<Vec<u8>>);

pub struct Alpine {
    terrain: Arc<Terrain>,
    texture: wgpu::Texture,
    /// Anchor in the texture, and whether it holds alpine ground.
    held: Option<((i32, i32), bool)>,
    work: Option<JoinHandle<Baked>>,
}

fn bake(t: &Terrain, a: (i32, i32)) -> Baked {
    let t0 = std::time::Instant::now();
    let b = alpine::bake(&|la, lo| t.height_at(la, lo, LEVEL).0 as f32, a, N);
    eprintln!("stw: alpine field at {:?}: {} in {:.1} s", alpine::anchor_deg(a), if b.is_some() { "baked" } else { "below the zone" }, t0.elapsed().as_secs_f64());
    (a, b)
}

/// Share of the alpine ground's snow score that must be exceeded for snow to last to a day of
/// the year: broad fields in mid June, hollows under cliffs in late July, nothing in September.
fn snow_threshold(day: f64) -> f32 {
    let t = ((day - 166.0) / 75.0).clamp(-0.6, 1.5);
    (0.62 + 0.36 * t) as f32
}

impl Alpine {
    pub fn new(gpu: &GpuContext, terrain: Arc<Terrain>) -> Self {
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
        Self { terrain, texture, held: None, work: None }
    }

    pub fn view(&self) -> wgpu::TextureView {
        self.texture.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
    }

    fn upload(&mut self, gpu: &GpuContext, (a, data): Baked) {
        if let Some(d) = &data {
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
        self.held = Some((a, data.is_some()));
    }

    pub fn frame(&mut self, gpu: &GpuContext, cam: DVec3, day: f64) -> Frame {
        let (lat, lon, _) = stw_planet_shape::ecef_to_geodetic(cam);
        let want = alpine::anchor(lat.to_degrees(), lon.to_degrees());
        if self.held.is_none() {
            let b = bake(&self.terrain, want);
            self.upload(gpu, b);
        } else if self.work.as_ref().is_some_and(|w| w.is_finished()) {
            if let Ok(b) = self.work.take().unwrap().join() {
                self.upload(gpu, b);
            }
        } else if self.work.is_none() && self.held.is_some_and(|h| h.0 != want) {
            let t = self.terrain.clone();
            self.work = Some(std::thread::spawn(move || bake(&t, want)));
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
        // Joint attitudes and flow directions are constants of the planet (ENU at 40.58 N,
        // 111.62 W), not of the anchor, so their lines never move.
        let u0 = stw_planet_shape::normal_from_geodetic(40.58f64.to_radians(), (-111.62f64).to_radians());
        let e0 = DVec3::Z.cross(u0).normalize();
        let n0 = u0.cross(e0);
        let dir = |az: f64, dip: f64| {
            let (s, c) = az.to_radians().sin_cos();
            ((e0 * s + n0 * c) * dip.to_radians().sin() + u0 * dip.to_radians().cos()).normalize()
        };
        let v = |d: DVec3, w: f64| d.as_vec3().extend(w as f32).to_array();
        // Two steep joint sets and a gently dipping sheeting set, metres apart.
        let plane = [(dir(68.0, 86.0), 3.4), (dir(152.0, 82.0), 5.3), (dir(20.0, 17.0), 1.5)]
            .map(|(d, m): (DVec3, f64)| v(d / m, (cam.dot(d) / m).rem_euclid(1024.0)));
        let flow = std::array::from_fn(|k| {
            let d = dir(45.0 * k as f64, 90.0);
            v(d, cam.dot(d).rem_euclid(4096.0))
        });
        Frame {
            q: [fl.x as i32, fl.y as i32, fl.z as i32, 1],
            sub: v(units - fl, snow_threshold(day) as f64),
            rel: v(cam - origin, 1.0 / (N as f64 * STEP_M)),
            east: v(east, 0.0),
            north: v(north, 0.0),
            plane,
            flow,
        }
    }
}

/// Tree islands added to the near conifers (`ExtraTrees::place`): the same archetypes, always
/// drawn, because the stand's far layer does not know them.
pub fn add_islands(x: &mut stw_trees_broadleaf::pass::ExtraTrees, terrain: Arc<Terrain>, lakes: Option<(stw_water_lakes::Lakes, u32)>) {
    use stw_trees_conifer_stand::near::{CONIFERS, VARIANTS};
    let index = |name: &str| CONIFERS.iter().position(|c| c.name == name).expect("alpine conifer") as u32;
    let (fir, spruce) = (index("subalpine fir"), index("Engelmann spruce"));
    let inner = x.place.clone();
    x.place = Arc::new(move |lat, lon, r| {
        let mut all = inner(lat, lon, r);
        let height = |la: f64, lo: f64| terrain.height_at(la, lo, LEVEL).0;
        let wet = |la: f64, lo: f64, h: f64| lakes.as_ref().is_some_and(|(l, m)| l.water_at(la, lo, *m, h - 0.1).is_some());
        all.retain(|t| {
            let (la, lo, h) = stw_planet_shape::ecef_to_geodetic(t.base);
            !wet(la.to_degrees(), lo.to_degrees(), h)
        });
        all.extend(alpine::islands(&height, &wet, lat, lon, r).into_iter().map(|t| stw_trees_broadleaf::pass::ExtTree {
            base: stw_planet_shape::geodetic_to_ecef(t.lat.to_radians(), t.lon.to_radians(), t.h - 0.05 * t.height_m as f64),
            archetype: if t.spruce { spruce } else { fir } * VARIANTS + t.seed % VARIANTS,
            height_m: t.height_m,
            yaw: (t.seed >> 8 & 0xff) as f32 / 256.0 * std::f32::consts::TAU,
            seed: t.seed,
            fade_u: -1.0,
        }));
        all
    });
}
