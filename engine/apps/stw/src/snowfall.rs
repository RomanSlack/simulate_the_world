//! Airborne snow, ADR 0054. The distribution is sampled on periodic
//! ECEF cubes. Per-frame work is independent of total storm area.
use crate::glue::COLOR_HDR;
use glam::{DMat4, DVec3};
use stw_core_coords::CameraState;
use stw_planet_shape::CellKey;
use stw_render_core::{
    ColorTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets,
    vis::VIS_DEPTH,
};

#[derive(Default, Clone, Copy)]
pub struct Weather {
    pub rate_mm_h: f32,
    pub rain_mm_h: f32,
    pub travel_m: Option<f32>,
    pub temp_c: f32,
    pub wind_east_ms: f32,
    pub wind_north_ms: f32,
    pub time_s: f64,
}

#[derive(Clone, Copy)]
enum Habit {
    Auto,
    Powder,
    Aggregate,
    Wet,
    Graupel,
}

fn parse(spec: &str) -> Result<(Weather, Habit), String> {
    let usage =
        "STW_SNOWFALL requires mm/h,tempC,east_m/s,north_m/s[,auto|powder|aggregate|wet|graupel]";
    let mut fields = spec.split(',');
    let mut value = || {
        fields
            .next()
            .and_then(|s| s.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite())
            .ok_or(usage)
    };
    let weather = Weather {
        rate_mm_h: value()?,
        rain_mm_h: 0.,
        travel_m: None,
        temp_c: value()?,
        wind_east_ms: value()?,
        wind_north_ms: value()?,
        time_s: 0.,
    };
    let habit = match fields.next().unwrap_or("auto").trim() {
        "auto" => Habit::Auto,
        "powder" => Habit::Powder,
        "aggregate" => Habit::Aggregate,
        "wet" => Habit::Wet,
        "graupel" => Habit::Graupel,
        _ => return Err(usage.into()),
    };
    if fields.next().is_some() || weather.rate_mm_h < 0. {
        return Err(usage.into());
    }
    Ok((weather, habit))
}

// Representative diameter (mm), settling speed (m/s), flutter amplitude
// (m), optical extinction at 1 mm water equivalent per hour (1/m).
fn properties(habit: Habit, temp: f32) -> [f32; 4] {
    match habit {
        Habit::Powder => [1.65, 0.68, 0.038, 0.0032],
        Habit::Aggregate => [4.7, 1.02, 0.095, 0.0025],
        Habit::Wet => [5.9, 1.68, 0.046, 0.00086],
        Habit::Graupel => [2.6, 2.65, 0.009, 0.00068],
        Habit::Auto => {
            let (a, b, f) = if temp < -4.0 {
                (Habit::Powder, Habit::Aggregate, (temp + 13.) / 9.)
            } else {
                (Habit::Aggregate, Habit::Wet, (temp + 4.) / 5.)
            };
            let (a, b) = (properties(a, temp), properties(b, temp));
            std::array::from_fn(|i| a[i] + (b[i] - a[i]) * f.clamp(0., 1.))
        }
    }
}

/// Independent fractional layers and direct-beam attenuation through
/// each cloudy fraction. Keep the engine's diffuse irradiance separate.
pub fn sun_beam(
    column: &stw_clouds::CloudColumn,
    params: &stw_clouds::CloudParams,
    eye: f64,
    mu: f64,
) -> f32 {
    let mut beam = 1.;
    for layer in &column.layers {
        if layer.top_m <= eye || layer.cover <= 0. || layer.top_m <= layer.base_m {
            continue;
        }
        let fraction = (layer.top_m - eye.max(layer.base_m)) / (layer.top_m - layer.base_m);
        let tau = stw_clouds::density::layer_tau(layer, column.land, params);
        beam *= 1. - layer.cover * (1. - (-fraction * tau / mu.max(0.02)).exp());
    }
    beam as f32
}

pub const NAME: &str = "weather.snowfall";
const CUBES: [f64; 3] = [6., 18., 54.];
const COUNT: u32 = 65536;

// Four 11 by 11 terrain windows and up to 16 nearby tree contacts.
const SOURCES: usize = 4 * 121 + 16;
const SOURCE_IDS: usize = 25;
const HEADER: usize = SOURCE_IDS + (2usize * 121 + 16).div_ceil(4);
const PLUME_SAMPLES: u32 = 24;
const PARTICLES: u32 = 384;
const WORDS: usize = HEADER + SOURCES * 2;

// Cull whole flight envelopes before expanding each into hundreds of grains.
// Keep the original source order for both the plumes and the surviving grains.
fn visible_sources(u: &mut [[f32; 4]], near: usize, vp: DMat4, wind: DVec3, up: DVec3) -> usize {
    let dir = wind.normalize_or_zero();
    let side = up.cross(dir).normalize_or_zero();
    let w = vp.row(3) * 1.08;
    let planes = [w, w + vp.row(0), w - vp.row(0), w + vp.row(1), w - vp.row(1)];
    let mut visible = 0;
    for i in 0..near {
        let [x, y, z, span] = u[HEADER + 2 * i];
        let p = DVec3::new(x.into(), y.into(), z.into());
        if p.length_squared() > 21.01 * 21.01 {
            continue;
        }
        // Bound snowfall.slang's 4.256 m run, 0.23 m sway, 0.6 m rise
        // and either terrain slope or canopy drop, including launch jitter.
        let half = 0.5 * f64::from(span);
        let canopy = u[HEADER + 2 * i + 1][3] > 0.5;
        let drop = if canopy { half * 2.8 } else { 0.0 };
        let center = p + dir * 2.13 + up * (0.30 - drop);
        let cross = if u[HEADER + 2 * i + 1][3] < 0. { 0.65 * half } else { 0. };
        let height = 0.42 + cross + drop + if canopy { 0.0 } else { 0.18 * (half + 4.26) };
        if planes.iter().any(|plane| {
            let n = plane.truncate();
            let extent = (half + 2.13) * n.dot(dir).abs()
                + (half + 0.24) * n.dot(side).abs()
                + height * n.dot(up).abs();
            n.dot(center) + plane.w + extent < 0.0
        }) {
            continue;
        }
        u[SOURCE_IDS + visible / 4][visible % 4] = i as f32;
        visible += 1;
    }
    visible
}

pub struct Sources<'a> {
    pub depth: f32,
    pub front: bool,
    pub shelter: &'a stw_wind::Shelter,
    pub soil: bool,
    pub wetness: f32,
    pub terrain: &'a stw_terrain::Terrain,
    pub lakes: Option<&'a stw_water_lakes::Region>,
    pub month: u32,
    pub roots: &'a [[f32; 4]; 16],
    pub pack: [f32; 4],
    pub canopy: f32,
    pub bed: [[f32; 4]; 2],
}

fn lift(speed: f32, wet: f32) -> f32 {
    let threshold = 7.7 + 2.2 * wet;
    ((speed - threshold + 1.) / 6.).clamp(0., 1.).powi(2) * (1. - wet)
}

// A visual availability gate for the field-soil recipe. No exposed
// mineral supply is inferred from air temperature or missing snow alone.
fn dry_supply(soil: bool, depth: f32, wetness: f32, rate: f32) -> f32 {
    if !soil || depth > 0. { return 0.; }
    (1. - 4. * wetness - 10. * rate).clamp(0., 1.).powi(2)
}

// Integrate the along-wind part of the airborne gust over a constant
// background. Its bounded offset keeps flight phase continuous at wrap.
fn gust_offset_s(time: f64) -> f32 {
    let omega = std::f64::consts::TAU * 431. / 4096.;
    let a = time.rem_euclid(4096.) * omega;
    (-(0.31 * a.cos() + (0.115 / 3.) * (3. * a).cos()) / omega) as f32
}

// A sliding 11 by 11 window per level. Modulo indexing reuses the
// overlap after a step. Match the full address even across cube faces.
// Cache only the immutable terrain query, never snow, moisture or wind.
#[derive(Clone, Copy)]
struct Bedrock {
    key: CellKey,
    height: f64,
    normal: DVec3,
}

fn bed_slot(band: usize, key: CellKey) -> usize {
    band * 121 + ((key.j % 11) * 11 + key.i % 11) as usize
}

impl Sources<'_> {
    fn write(
        &self,
        u: &mut [[f32; 4]],
        cam: DVec3,
        up: DVec3,
        wind: DVec3,
        w: Weather,
        bedrock: &mut [Option<Bedrock>],
    ) -> (usize, usize) {
        use stw_planet_shape::{
            cell_metrics, geodetic_from_normal, geodetic_to_ecef, key_center_normal,
            normal_to_key,
        };
        let dry = dry_supply(self.soil, self.pack[0], self.wetness, w.rate_mm_h + w.rain_mm_h);
        let wet = if dry > 0. {
            self.wetness
        } else {
            self.pack[1].max(w.temp_c / 2.).clamp(0., 1.)
        };
        let speed = wind.length() as f32;
        let loose = dry + (self.pack[0] / 0.025).clamp(0., 1.) * (-self.pack[2]).exp();
        let across = up.cross(wind.normalize_or_zero());
        let mut count = 0;
        let mut near = 0;
        if loose > 0. && lift(speed * 1.4, wet) > 0. {
            for (band, level) in [23, 21, 18, 15].into_iter().enumerate() {
                let (center, _) = normal_to_key(up, level);
                for dy in -5..=5 {
                    for dx in -5..=5 {
                        let i = center.i.wrapping_add_signed(dx);
                        let j = center.j.wrapping_add_signed(dy);
                        if i >= 1 << level || j >= 1 << level {
                            continue;
                        }
                        let key = CellKey::new(center.face, level, i, j);
                        let n = key_center_normal(key);
                        let (lat, lon) = geodetic_from_normal(n);
                        let (a, b) = (lat.to_degrees(), lon.to_degrees());
                        let slot = &mut bedrock[bed_slot(band, key)];
                        let (h, normal) = match *slot {
                            Some(hit) if hit.key == key => (hit.height, hit.normal),
                            _ => {
                                let (height, normal) = self.terrain.height_at(a, b, level + 2);
                                *slot = Some(Bedrock { key, height, normal });
                                (height, normal)
                            }
                        };
                        let exposure = (-normal.dot(wind.normalize())).clamp(-0.5, 0.5) as f32;
                        let pos = geodetic_to_ecef(lat, lon, h) - cam;
                        let span = cell_metrics(key).0 as f32;
                        let r = pos.length() as f32 / span;
                        let edge = (4.5 - r).clamp(0., 1.)
                            * if level == 23 {
                                1.
                            } else if level == 21 {
                                (r * 4. - 3.5).clamp(0., 1.)
                            } else {
                                (r * 8. - 3.5).clamp(0., 1.)
                            };
                        let local = stw_wind::local_speed(self.shelter, pos.as_vec3());
                        let mut amount = loose * edge * lift(speed * local * (1. + 0.8 * exposure), wet);
                        if dry > 0. {
                            // Exclude ocean and bare, steep outcrops. The lake
                            // check below is shared with wind-scoured snow.
                            if h <= 0. { continue; }
                            amount *= ((normal.dot(n) - 0.83) / 0.14).clamp(0., 1.) as f32;
                        }
                        if amount <= 0.
                            || self.lakes.is_some_and(|l| {
                                l.texel(a, b)
                                    .and_then(|(x, y)| l.body(l.body[y * l.cols + x]))
                                    .is_some_and(|body| h <= body.surface_h(a, b, self.month))
                            })
                        {
                            continue;
                        }
                        let id = i.wrapping_mul(73856093)
                            ^ j.wrapping_mul(19349663)
                            ^ (u32::from(center.face) << 20)
                            ^ u32::from(level);
                        u[2 * count] = pos.as_vec3().extend(span).to_array();
                        // The negative range identifies dry soil and stores
                        // the local crosswind grade without another buffer.
                        let kind = if dry > 0. {
                            -1. - (normal.dot(across) / normal.dot(n)).clamp(-0.65, 0.65) as f32
                        } else {
                            0.
                        };
                        u[2 * count + 1] = [amount, (id & 0xffffff) as f32, exposure, kind];
                        count += 1;
                    }
                }
                if level == 21 {
                    near = count;
                }
            }
        }
        if self.canopy > 0. && lift(speed * 1.18, wet) > 0. {
            for &[x, y, z, r] in self.roots {
                if r <= 0. {
                    continue;
                }
                let flow = stw_wind::local_speed(self.shelter, glam::Vec3::new(x, y, z));
                let shed = self.canopy * lift(speed * 1.18 * flow, wet);
                if shed <= 0. {
                    continue;
                }
                let height = (60. * r).clamp(1.5, 18.);
                let base = DVec3::new(x as f64, y as f64, z as f64);
                u[2 * count] = (base + up * f64::from(height * 0.72))
                    .as_vec3()
                    .extend(height * 0.23)
                    .to_array();
                u[2 * count + 1] = [shed, (r.to_bits() & 0xffffff) as f32, 0., 1.];
                // Pack close sources first, retaining their world IDs.
                u.swap(2 * count, 2 * near);
                u.swap(2 * count + 1, 2 * near + 1);
                near += 1;
                count += 1;
            }
        }
        (count, near)
    }
}

pub struct Snowfall {
    pub standalone: Weather,
    bedrock: Vec<Option<Bedrock>>,
    habit: Habit,
    params: wgpu::Buffer,
    count: std::rc::Rc<std::cell::Cell<u32>>,
}

struct Draw {
    pipeline: wgpu::RenderPipeline,
    params: wgpu::Buffer,
    count: std::rc::Rc<std::cell::Cell<u32>>,
    bind: Option<(u64, wgpu::BindGroup)>,
}

impl Snowfall {
    pub fn register(
        gpu: &GpuContext,
        graph: &mut FrameGraph,
        module: &wgpu::ShaderModule,
    ) -> Result<Option<Self>, String> {
        let (standalone, habit) = match std::env::var("STW_SNOWFALL") {
            Ok(s) => parse(&s)?,
            Err(_) if std::env::var_os("STW_SNOW_EVENT").is_some() || std::env::var_os("STW_WIND").is_some() || std::env::args().skip_while(|a| a != "--weather").nth(1).is_some_and(|w| w.starts_with("storm")) => {
                (Weather::default(), Habit::Auto)
            }
            Err(_) => return Ok(None),
        };
        let d = &gpu.device;
        let params = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some(NAME),
            size: (16 * WORDS) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(NAME),
            layout: None,
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs_snowfall"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some("fs_snowfall"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba16Float,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::COLOR,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let count = std::rc::Rc::new(std::cell::Cell::new(0));
        graph.add_pass(Box::new(Draw {
            pipeline,
            params: params.clone(),
            count: count.clone(),
            bind: None,
        }));
        Ok(Some(Self {
            standalone,
            bedrock: vec![None; 4 * 121],
            habit,
            params,
            count,
        }))
    }

    /// Whether this frame has anything to draw (after [`Snowfall::set_frame`]).
    pub fn draws(&self) -> bool {
        self.count.get() > 0
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_frame(
        &mut self,
        gpu: &GpuContext,
        w: Weather,
        cam: &CameraState,
        vp: DMat4,
        up: DVec3,
        light: [f32; 3],
        sun: DVec3,
        direct: [f32; 3],
        sources: Sources,
    ) {
        let rate = (w.rate_mm_h + w.rain_mm_h).clamp(0., 50.);
        let east = DVec3::Z.cross(up).try_normalize().unwrap_or(DVec3::Y);
        let north = up.cross(east);
        let wind = east * w.wind_east_ms as f64 + north * w.wind_north_ms as f64;
        let mut u = [[0f32; 4]; WORDS];
        let (plumes, near) = sources.write(&mut u[HEADER..], cam.pos, up, wind, w, &mut self.bedrock);
        if rate <= 0. && plumes == 0 {
            self.count.set(0);
            return;
        }

        u[..4].copy_from_slice(&vp.as_mat4().to_cols_array_2d());
        u[4] = east.as_vec3().extend(w.wind_east_ms).to_array();
        u[5] = north.as_vec3().extend(w.wind_north_ms).to_array();
        u[6] = up
            .as_vec3()
            .extend(w.time_s.rem_euclid(4096.) as f32)
            .to_array();
        u[7] = [
            cam.viewport.x as f32,
            cam.viewport.y as f32,
            cam.near as f32,
            (0.5 * cam.viewport.y as f64 / (0.5 * cam.fov_y).tan()) as f32,
        ];
        u[8] = properties(self.habit, w.temp_c);
        // One continuous population through mixed precipitation. A liquid
        // drop falls faster and flutters much less than a wet aggregate.
        let liquid = w.rain_mm_h / (w.rate_mm_h + w.rain_mm_h).max(1e-6);
        for (x, drop) in u[8].iter_mut().zip([1.65, 5.8, 0.001, 0.000086]) {
            *x += liquid * (drop - *x);
        }
        u[16][3] = liquid;
        u[8][3] *= rate.powf(0.84);
        let fraction = (rate / 4.).sqrt().min(1.);
        u[9] = [
            light[0],
            light[1],
            light[2],
            (rate / 4.).min(1.).sqrt().max(0.03),
        ];
        for (i, span) in CUBES.into_iter().enumerate() {
            u[10 + i] = cam
                .pos
                .rem_euclid(DVec3::splat(span))
                .as_vec3()
                .extend(span as f32)
                .to_array();
        }
        // Three Fourier modes with integral periods over the outer ECEF
        // cell. Blend bounded displacements from two eight-second windows
        // so changes of wind do not integrate over the entire epoch.
        let t = w.time_s.rem_euclid(4096.);
        let a = (t / 8.).fract();
        let b = (t / 8. + 0.5).fract();
        let f = 2. * (a - 0.5).abs();
        let f = f * f * (3. - 2. * f);
        let origin = cam.pos.rem_euclid(DVec3::splat(CUBES[2]));
        for (i, wave) in [[2., -1., 3.], [-2., 5., 1.], [7., 5., -4.]]
            .into_iter()
            .enumerate()
        {
            let k = DVec3::from_array(wave) * (std::f64::consts::TAU / CUBES[2]);
            let pa = k.dot(origin - wind * (8. * (a - 0.5)));
            let pb = k.dot(origin - wind * (8. * (b - 0.5))) + 1.37;
            let x = pa.cos() * (1. - f) + pb.cos() * f;
            let y = pa.sin() * (1. - f) + pb.sin() * f;
            u[13 + i] = k.as_vec3().extend(y.atan2(x) as f32).to_array();
            u[16][i] = x.hypot(y) as f32;
        }
        let first = 1 + (COUNT as f32 * fraction).ceil() as u32;
        u[17][0] = first as f32;
        u[17][1] = w.travel_m.unwrap_or((t * wind.length()) as f32)
            + gust_offset_s(t) * wind.length() as f32;
        u[18] = sun.as_vec3().extend(sources.depth).to_array();
        u[19] = [direct[0], direct[1], direct[2], if sources.front { liquid } else { 0. }];
        u[17][2] = (plumes as u32 * PLUME_SAMPLES) as f32;
        u[17][3] = PARTICLES as f32;
        u[20..22].copy_from_slice(&sources.bed);
        // Rain shafts on kilometre scales. Keep the large ECEF phase on
        // the CPU. Assume steady drift aloft, independent of local gusts.
        // Whole cycles prevent a jump when the 4096 second clock wraps.
        if liquid > 0. {
            let bands = [([2., -1., 1.], -2.), ([-3., 5., 2.], 6.), ([8., 3., -5.], -5.)];
            for (i, (wave, cycles)) in bands.into_iter().enumerate() {
                let k = DVec3::from_array(wave) * (std::f64::consts::TAU / 9600.);
                let phase = k.dot(cam.pos) - cycles * t * (std::f64::consts::TAU / 4096.);
                u[22 + i] = k.as_vec3().extend(phase.rem_euclid(std::f64::consts::TAU) as f32).to_array();
            }
        }
        let visible = visible_sources(&mut u, near, vp, wind, up);
        self.count.set(first + plumes as u32 * PLUME_SAMPLES + visible as u32 * PARTICLES);
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&u[..HEADER + 2 * plumes]));
    }
}

impl Pass for Draw {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: NAME,
            kind: PassKind::Raster(RasterTargets {
                color: &[ColorTarget {
                    id: COLOR_HDR,
                    clear: None,
                }],
                depth: None,
            }),
            reads: &[VIS_DEPTH, stw_terrain::gpu::SNOW_BED],
            writes: &[],
            max_dispatches: 1,
        }
    }
    fn record(&mut self, ctx: &mut PassContext) {
        let n = self.count.get();
        if n == 0 {
            return;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != ctx.generation) {
            let depth =
                ctx.resources
                    .texture(VIS_DEPTH)
                    .create_view(&wgpu::TextureViewDescriptor {
                        aspect: wgpu::TextureAspect::DepthOnly,
                        ..Default::default()
                    });
            let bg = ctx
                .gpu
                .device
                .create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(NAME),
                    layout: &self.pipeline.get_bind_group_layout(0),
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: self.params.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(ctx.resources.view(stw_terrain::gpu::SNOW_BED)),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&depth),
                        },
                    ],
                });
            self.bind = Some((ctx.generation, bg));
        }
        let mut r = ctx.raster();
        r.set_pipeline(&self.pipeline);
        r.set_bind_group(0, &self.bind.as_ref().unwrap().1, &[]);
        r.draw(0..4, 0..n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn culling_keeps_grains_that_can_blow_into_view() {
        let vp = DMat4::perspective_infinite_reverse_rh(1., 1., 0.01);
        let mut u = [[0.; 4]; WORDS];
        for (i, z) in [6., -5., 2., -25.].into_iter().enumerate() {
            u[HEADER + i * 2] = [0., 0., z, 1.];
        }
        assert_eq!(visible_sources(&mut u, 4, vp, -DVec3::Z, DVec3::Y), 2);
        assert_eq!(&u[SOURCE_IDS][..2], &[1., 2.]);
    }

    #[test]
    fn terrain_windows_keep_overlapping_addresses() {
        let mut slots = [None; 4 * 121];
        for start in [9, 10] {
            let mut reused = 0;
            for (band, level) in [23, 21, 18, 15].into_iter().enumerate() {
                for j in 9..20 {
                    for i in start..start + 11 {
                        let key = CellKey::new(1, level, i, j);
                        let old = slots[bed_slot(band, key)].replace(key);
                        reused += usize::from(old == Some(key));
                    }
                }
            }
            assert_eq!(reused, if start == 9 { 0 } else { 440 });
        }
    }

    #[test]
    fn gust_travel_tracks_air_through_clock_wrap() {
        for t in [0., 0.125, 7., 4095.999, 4096., 4096.001] {
            let speed = 1. + (gust_offset_s(t + 0.001) - gust_offset_s(t - 0.001)) / 0.002;
            let air = stw_wind::response([1., 0.], t, 0.);
            assert!((speed - air[0]).abs() < 0.0001);
        }
    }

    #[test]
    fn dust_requires_exposed_dry_material() {
        assert_eq!(dry_supply(false, 0., 0., 0.), 0.);
        assert_eq!(dry_supply(true, 0.01, 0., 0.), 0.);
        assert_eq!(dry_supply(true, 0., 0., 0.1), 0.);
        assert_eq!(dry_supply(true, 0., 0., 0.05), 0.25);
        assert_eq!(dry_supply(true, 0., 0.3, 0.), 0.);
        assert_eq!(dry_supply(true, 0., 0.125, 0.), 0.25);
        assert_eq!(dry_supply(true, 0., 0., 0.), 1.);
    }

    #[test]
    fn transport_requires_wind_and_loose_snow() {
        assert_eq!(lift(5., 0.), 0.);
        assert_eq!(lift(18., 1.), 0.);
        assert!(lift(11., 0.) > lift(11., 0.5));
    }
    #[test]
    fn reject_bad_forcing() {
        for spec in ["-1,-6,0,0", "1,0,0", "1,0,NaN,1", "1,0,0,0,unknown"] {
            assert!(parse(spec).is_err());
        }
    }
    #[test]
    fn wet_snow_settles_faster_and_extinguishes_less() {
        let a = properties(Habit::Auto, -13.);
        let b = properties(Habit::Auto, 1.);
        assert!(a[1] < b[1] && a[3] > b[3]);
    }
}
