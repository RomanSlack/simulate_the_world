//! ADR 0049. An opt-in, world-anchored rainfall and spring experiment.
//! Integer water columns in units of 0.1 micron. One unit over a 25 cm
//! square is 6.25 microlitres. Never update a neighbour in place.
use glam::{DVec3, Vec2};
use stw_planet_shape::{ecef_to_geodetic, geodetic_to_ecef, normal_from_geodetic};
use stw_render_core::GpuContext;
use stw_terrain::Terrain;
use stw_water_lakes::Region;
use stw_water_rivers::Rivers;

const N: usize = 97;
const MID: usize = N * N / 2;
const DX: f64 = 0.25;
const HZ: u32 = 20;
const UNITS: f64 = 1e7;
const LITRES: f64 = DX * DX * 1000.0 / UNITS;
const NEIGHBOURS: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (-1, -1),
    (1, -1),
    (-1, 1),
];

fn xy(i: usize) -> Vec2 {
    (Vec2::new((i % N) as f32, (i / N) as f32) - (N / 2) as f32) * DX as f32
}

#[derive(Clone, Copy, PartialEq)]
enum Sink {
    Ground,
    Edge,
    Channel,
    Lake(u8),
}

#[derive(Clone, Copy, Default)]
struct Cell {
    h: i64,
    wet: f32,
    velocity: Vec2,
    // Both in 0.1 mg/m². Negative net erosion means deposition.
    suspended: i64,
    eroded: i64,
    carry: i64, // Q24 fractional transport across links and ticks
}

#[derive(Default)]
struct Budget {
    added: i64,
    absorbed: i64,
    edge: i64,
    channel: i64,
    exported_fines: i64,
    lake: i64,
}

struct Grid {
    bed: Vec<i64>,
    sink: Vec<Sink>,
    water: Vec<Cell>,
    change: Vec<i64>,
    fines: Vec<i64>,
    transport: Vec<i64>,
    speed: Vec<i64>,
    tick: u32,
    budget: Budget,
    // Low-pass the visible response over 0.5 s. Track the first moment
    // of discharge, so a dry cell cannot move the inflow centre.
    jet: glam::Vec4,
    stream: glam::Vec4,
    lake: u8,
}

impl Grid {
    fn new(bed: Vec<i64>, sink: Vec<Sink>, roughness: i64) -> Self {
        // Manning wide sheet, speed in mm/s at unit slope tabulated
        // in 0.1 mm depth bins. Integer cube root keeps routing stable.
        let speed = (0..=5000i64)
            .map(|d| {
                let x = d * d * 10_000_000_000 / roughness.pow(3);
                let (mut lo, mut hi) = (0i64, 100_000i64);
                while hi - lo > 1 {
                    let mid = (lo + hi) / 2;
                    if mid.pow(3) <= x { lo = mid } else { hi = mid }
                }
                lo
            })
            .collect();
        Self {
            bed,
            sink,
            speed,
            water: vec![Cell::default(); N * N],
            change: vec![0; N * N],
            fines: vec![0; N * N],
            transport: vec![0; N * N],
            tick: 0,
            budget: Budget::default(),
            jet: glam::Vec4::ZERO,
            stream: glam::Vec4::ZERO,
            lake: 0,
        }
    }

    fn reset(&mut self) {
        self.water.fill(Cell::default());
        self.budget = Budget::default();
        self.tick = 0;
        self.jet = glam::Vec4::ZERO;
        self.stream = glam::Vec4::ZERO;
        self.lake = 0;
    }

    fn step(&mut self, rain: i64, source: i64, loss: i64) {
        self.change.fill(0);
        self.transport.fill(0);
        for (i, c) in self.water.iter_mut().enumerate() {
            if self.sink[i] != Sink::Ground {
                continue;
            }
            let supply = rain + if i == MID { source } else { 0 };
            let absorbed = (c.h + supply).min(loss);
            self.budget.added += supply;
            self.budget.absorbed += absorbed;
            c.h += supply - absorbed;
            c.wet = (c.wet * 0.998 + (absorbed as f32 / 4000.0)).min(1.0);
        }
        for i in N + 1..N * N - N - 1 {
            let h = self.water[i].h;
            if h == 0 {
                let c = &mut self.water[i];
                c.velocity = Vec2::ZERO;
                c.eroded -= c.suspended;
                c.suspended = 0;
                continue;
            }
            let mut drops = [0i64; 8];
            let mut max_drop = 0;
            let mut sum = 0;
            for (k, &(x, y)) in NEIGHBOURS.iter().enumerate() {
                let j = (i as i32 + x + y * N as i32) as usize;
                let head = self.bed[i] + h - self.bed[j] - self.water[j].h;
                if head <= 0 {
                    continue;
                }
                let slope = (head / 10).min(4_000_000);
                let drop = if k < 4 { slope } else { slope * 707 / 1000 };
                max_drop = max_drop.max(drop);
                drops[k] = drop * drop;
                sum += drops[k];
            }
            let mut flux = Vec2::ZERO;
            let base = self.speed[((h + 500) / 1000).min(5000) as usize];
            let speed = (base * (max_drop * 4).isqrt() / 1000).min(3000);
            // A ratio suspended / h of one means 1 g/L. The mobile
            // load relaxes toward a speed-dependent capacity. Settling
            // returns solids to the bed even in a closed depression.
            let c = &mut self.water[i];
            let capacity = h * (speed.min(2400) + rain.min(120) * 2) / 400;
            let exchange = if capacity > c.suspended {
                ((capacity - c.suspended + 11) / 12).min(self.fines[i] - c.eroded)
            } else {
                -((c.suspended - capacity + 119) / 120)
            };
            c.eroded += exchange;
            c.suspended += exchange;
            let suspended = c.suspended;
            let mut carry = c.carry;
            if sum > 0 {
                // dt/dx = 1/5. Limit each transfer by the head difference
                // shared among the eight possible donors into a hollow.
                let out = h * speed / 5000;
                for (k, &(x, y)) in NEIGHBOURS.iter().enumerate() {
                    if drops[k] == 0 {
                        continue;
                    }
                    let j = (i as i32 + x + y * N as i32) as usize;
                    let head = self.bed[i] + h - self.bed[j] - self.water[j].h;
                    let transfer =
                        ((out as i128 * drops[k] as i128 / sum as i128) as i64).min(head / 8);
                    let mass =
                        ((suspended as i128 * transfer as i128) << 24) / h as i128 + carry as i128;
                    let solids = (mass >> 24) as i64;
                    carry = mass as i64 & 0xffffff;
                    self.transport[i] -= solids;
                    self.transport[j] += solids;
                    self.change[i] -= transfer;
                    self.change[j] += transfer;
                    flux += Vec2::new(x as f32, y as f32) * (transfer as f32 / h as f32);
                }
            }
            let c = &mut self.water[i];
            c.carry = carry;
            c.velocity = c.velocity.lerp(flux * 5.0, 0.35);
            c.wet = c.wet.max((h as f32 / 2500.0).min(1.0));
        }
        self.jet *= 0.9;
        self.stream *= 0.9;
        for (i, &delta) in self.change.iter().enumerate() {
            let solids = self.transport[i];
            if self.sink[i] == Sink::Ground {
                self.water[i].suspended += solids;
            } else {
                self.budget.exported_fines += solids;
            }
            if delta == 0 {
                continue;
            }
            let inlet = match self.sink[i] {
                Sink::Ground => {
                    self.water[i].h += delta;
                    continue;
                }
                Sink::Edge => {
                    self.budget.edge += delta;
                    continue;
                }
                Sink::Channel => {
                    self.budget.channel += delta;
                    &mut self.stream
                }
                Sink::Lake(id) => {
                    self.budget.lake += delta;
                    if self.lake == 0 {
                        self.lake = id;
                    }
                    if id != self.lake {
                        continue;
                    }
                    &mut self.jet
                }
            };
            let p = xy(i);
            *inlet += glam::vec4(p.x, p.y, 1.0, solids as f32 / delta as f32)
                * (delta as f64 * LITRES * HZ as f64 * 0.1) as f32;
        }
        self.tick += 1;
    }
}

pub struct Runoff {
    grid: Grid,
    origin: DVec3,
    east: DVec3,
    north: DVec3,
    start: f64,
    duration: u32,
    // Rain and infiltration in column units per second, spring per step.
    rain: i64,
    loss: i64,
    spring: i64,
    texture: wgpu::Texture,
    pixels: Vec<[u8; 4]>,
}

impl Runoff {
    pub fn texture(gpu: &GpuContext) -> Option<wgpu::Texture> {
        std::env::var_os("STW_RUNOFF")?;
        let texture = crate::glue::texture(
            gpu,
            "runoff",
            N as u32,
            (N * 2) as u32,
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        Some(texture)
    }

    pub fn new(
        texture: Option<wgpu::Texture>,
        terrain: &Terrain,
        field: Option<&stw_geology::RockField>,
        lakes: Option<&Region>,
        rivers: Option<&Rivers>,
        month: u32,
    ) -> Result<Option<Self>, String> {
        let Ok(raw) = std::env::var("STW_RUNOFF") else {
            return Ok(None);
        };
        let usage =
            "STW_RUNOFF expects lat,lon,rain_mm_h,spring_l_s,loss_mm_h,duration_s,start_unix_s";
        let args = raw
            .split(',')
            .map(|s| s.trim().parse::<f64>())
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| usage)?;
        let &[lat, lon, rain, spring, loss, duration, start] = args.as_slice() else {
            return Err(usage.into());
        };
        if args.iter().any(|x| !x.is_finite())
            || lat.abs() > 90.0
            || lon.abs() > 180.0
            || !(0.0..=1000.0).contains(&rain)
            || !(0.0..=1000.0).contains(&loss)
            || !(0.0..=100.0).contains(&spring)
            || !(0.05..=120.0).contains(&duration)
        {
            return Err(usage.into());
        }
        let (la, lo) = (lat.to_radians(), lon.to_radians());
        let h = terrain.height_at(lat, lon, 24).0;
        let origin = geodetic_to_ecef(la, lo, h);
        let east = DVec3::new(-lo.sin(), lo.cos(), 0.0);
        let north = normal_from_geodetic(la, lo).cross(east);
        let stock = std::env::var("STW_FINES_G_M2")
            .ok()
            .map(|s| {
                s.parse::<f64>()
                    .ok()
                    .filter(|x| (0.0..=1000.).contains(x))
                    .ok_or("STW_FINES_G_M2 must be 0 to 1000")
            })
            .transpose()?;
        let mut fines = Vec::with_capacity(N * N);
        let mut bed = Vec::with_capacity(N * N);
        let mut sink = Vec::with_capacity(N * N);
        for i in 0..N * N {
            let offset = xy(i).as_dvec2();
            let p = origin + east * offset.x + north * offset.y;
            let (lat, lon, _) = ecef_to_geodetic(p);
            let (lat, lon) = (lat.to_degrees(), lon.to_degrees());
            let (mut z, normal) = terrain.height_at(lat, lon, 24);
            // Exposure is a proxy for availability, not a soil survey.
            let exposed = field
                .and_then(|r| {
                    let (face, u, v) = stw_geology::cube_key_f64(p);
                    (0..r.levels.len()).rev().find_map(|level| {
                        r.word(
                            level,
                            face,
                            (u as u64 >> (32 - level)) as u32,
                            (v as u64 >> (32 - level)) as u32,
                        )
                    })
                })
                .map_or(0., |w| stw_geology::decode(w).f as f64);
            let support = ((normal.dot(p.normalize()) - 0.5) * 2.0).clamp(0., 1.);
            let available = stock.unwrap_or(0.12 + 14. * support.powi(2) * (1. - exposed).powi(2));
            fines.push((available * 10000.).round() as i64);
            let mut kind = if i % N == 0 || i % N == N - 1 || i / N == 0 || i / N == N - 1 {
                Sink::Edge
            } else {
                Sink::Ground
            };
            if let Some(r) = lakes
                && let Some((x, y)) = r.texel(lat, lon)
                && let Some(b) = r.body(r.body[y * r.cols + x])
            {
                let level = b.surface_h(lat, lon, month);
                if z < level {
                    kind = Sink::Lake(b.id);
                    z = level;
                }
            }
            if kind == Sink::Ground && rivers.is_some_and(|r| r.channel_at(p).is_some()) {
                kind = Sink::Channel;
            }
            bed.push((z * 1000.0).round() as i64 * 10_000);
            sink.push(kind);
        }
        if spring > 0.0 && sink[MID] != Sink::Ground {
            return Err("STW_RUNOFF spring is inside the receiving water".into());
        }
        let roughness = (15.0 + 20.0 * (loss / 20.0).min(1.0)).round() as i64;
        let rate = |mm: f64| (mm * UNITS / 3_600_000.0).round() as i64;
        let mut grid = Grid::new(bed, sink, roughness);
        grid.fines = fines;
        eprintln!(
            "runoff: available at source {:.2} g/m²",
            grid.fines[MID] as f64 / 10000.
        );
        eprintln!(
            "runoff: source {lat},{lon} at {h:.3} m, n={:.3}, rain {rain} mm/h, spring {spring} L/s",
            roughness as f64 * 0.001
        );
        Ok(Some(Self {
            grid,
            origin,
            east,
            north,
            start,
            duration: (duration * HZ as f64).round() as u32,
            rain: rate(rain),
            loss: rate(loss),
            spring: (spring / LITRES / HZ as f64).round() as i64,
            texture: texture.unwrap(),
            pixels: vec![[0; 4]; 2 * N * N],
        }))
    }

    /// Position, flow in litres/s and suspended mass flux in grams/s.
    pub fn stream_inlet(&self, fade: f32) -> Option<(DVec3, f32, f32)> {
        let q = self.grid.stream;
        if fade <= 0. || q.z < 0.001 || q.w <= 0. {
            return None;
        }
        let sink = self.origin + (self.east * q.x as f64 + self.north * q.y as f64) / q.z as f64;
        Some((sink, q.z * fade, q.w * fade))
    }

    pub fn update(
        &mut self,
        gpu: &GpuContext,
        camera: DVec3,
        world_t: f64,
        params: &mut crate::glue::ResolveParams,
    ) -> Option<stw_water_lakes::pass::Inflow> {
        let t = world_t - self.start;
        // One bounded event with two minutes of recession. Outside its
        // interval there is no forcing or displayed tile.
        let remaining = self.duration as f64 / HZ as f64 + 120.0 - t;
        if t <= 0.0 || remaining <= 0.0 {
            return None;
        }
        let step = (t * HZ as f64).floor() as u32;
        let g = &mut self.grid;
        if step < g.tick {
            g.reset();
        }
        if step == 0 {
            return None;
        }
        if g.tick < step {
            while g.tick < step {
                let k = g.tick as i64;
                let portion = |rate| ((k + 1) * rate / HZ as i64) - (k * rate / HZ as i64);
                let (rain, spring) = if g.tick < self.duration {
                    (portion(self.rain), self.spring)
                } else {
                    (0, 0)
                };
                g.step(rain, spring, portion(self.loss));
                if g.tick.is_multiple_of(HZ * 5) {
                    let b = &g.budget;
                    eprintln!(
                        "runoff: exported {:.3} g, lake concentration {:.3} g/L",
                        b.exported_fines as f64 * DX * DX / 10000.,
                        g.jet.w / g.jet.z.max(1e-6)
                    );
                    let litres = |v: i64| v as f64 * LITRES;
                    eprintln!(
                        "runoff: t={}s in={:.3} L, infiltration={:.3}, perimeter={:.3}, channels={:.3}, lakes={:.3}, lake rate={:.3} L/s",
                        g.tick / HZ,
                        litres(b.added),
                        litres(b.absorbed),
                        litres(b.edge),
                        litres(b.channel),
                        litres(b.lake),
                        g.jet.z
                    );
                }
            }
            let (film, load) = self.pixels.split_at_mut(N * N);
            for ((px, mass), c) in film.iter_mut().zip(load).zip(&g.water) {
                let optical = c.suspended as f32 / 10000.;
                mass[0] = (255. * (optical / 64.).sqrt()).round() as u8;
                mass[1] = (255. * (-c.eroded).max(0) as f32 / 80000.).round() as u8;
                let v = c.velocity * 32.0 + 128.0;
                *px = [
                    v.x.round() as u8,
                    v.y.round() as u8,
                    (255.0 * (c.h as f32 / 1e6).sqrt()).round() as u8,
                    (255.0 * c.wet).round() as u8,
                ];
            }
            gpu.queue.write_texture(
                self.texture.as_image_copy(),
                bytemuck::cast_slice(&self.pixels),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(N as u32 * 4),
                    rows_per_image: None,
                },
                self.texture.size(),
            );
        }
        let fade = (remaining * 0.2).min(1.0) as f32;
        params.runoff = (camera - self.origin).as_vec3().extend(fade).to_array();
        params.runoff_e = self
            .east
            .as_vec3()
            .extend(1.0 / (N as f32 * DX as f32))
            .to_array();
        params.runoff_n = self.north.as_vec3().extend(t as f32).to_array();
        let seconds_left = self.duration as f64 / HZ as f64 - t;
        let mm_h = self.rain as f64 * 3_600_000.0 / UNITS;
        let strength = (mm_h / 90.0).min(1.0).sqrt() * (1.0 + seconds_left / 0.4).clamp(0., 1.);
        params.rain = [strength as f32, t as f32, params.runoff_e[3], 0.0];
        if g.jet.z < 0.001 {
            return None;
        }
        let sink = self.origin
            + (self.east * g.jet.x as f64 + self.north * g.jet.y as f64) / g.jet.z as f64;
        Some(stw_water_lakes::pass::Inflow {
            position: sink,
            dir: [0.; 2],
            fines_g_l: g.jet.w / g.jet.z,
            width: 0.,
            body: g.lake,
            discharge: g.jet.z * fade * 0.001,
        })
    }
}

/// Locate actual entry into seasonal water. Some baked downstream
/// endpoints are kilometres offshore. Do this once, never per frame.
pub fn entrances(
    terrain: &Terrain,
    lakes: &Region,
    rivers: &Rivers,
    month: u32,
) -> Vec<stw_water_lakes::pass::Inflow> {
    let (anchor, east, north) = rivers.plane_frame();
    let up = east.cross(north);
    let mut sites = Vec::new();
    let mut previous = None;
    for seg in &rivers.segments {
        let [e, n, x, y] = seg.a;
        let [z, _, half, _] = seg.b;
        let p = anchor + east * e as f64 + north * n as f64;
        let (_, _, h) = ecef_to_geodetic(p);
        let (lat, lon, _) = ecef_to_geodetic(p + up * (z as f64 - h));
        let (la, lo) = (lat.to_degrees(), lon.to_degrees());
        let lake = lakes
            .texel(la, lo)
            .and_then(|(i, j)| lakes.body(lakes.body[j * lakes.cols + i]));
        let dir = Vec2::new(x - e, y - n).normalize_or_zero();
        let mut wet = false;
        if let Some(body) = lake {
            let level = body.surface_h(la, lo, month);
            wet = terrain.height_at(la, lo, 24).0 < level;
            if wet
                && let Some((end, false)) = previous
                && end == [e, n]
                && dir != Vec2::ZERO
            {
                let position = geodetic_to_ecef(lat, lon, level);
                let discharge = rivers.reaches[seg.reach() as usize].q_m3s;
                if !sites.iter().any(|s: &stw_water_lakes::pass::Inflow| {
                    s.body == body.id && s.position.distance(position) < 6.0 * s.width as f64
                }) {
                    eprintln!(
                        "river inlet {la:.6},{lo:.6} level={level:.2} width={:.2} Q={discharge:.2} heading={:.1}",
                        2. * half,
                        dir.x.atan2(dir.y).to_degrees()
                    );
                    sites.push(stw_water_lakes::pass::Inflow {
                        position,
                        discharge,
                        body: body.id,
                        dir: dir.to_array(),
                        fines_g_l: 0.,
                        width: 2. * half,
                    });
                }
            }
        }
        previous = Some(([x, y], wet));
    }
    sites
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp(receiver: Sink) -> Grid {
        let mut sink = vec![Sink::Ground; N * N];
        for (i, s) in sink.iter_mut().enumerate() {
            if i % N == 0 || i % N == N - 1 || i / N == 0 || i / N == N - 1 {
                *s = Sink::Edge;
            }
            if i % N == N / 2 + 8 {
                *s = receiver;
            }
        }
        let bed = (0..N * N)
            .map(|i| -(i as i64 % N as i64) * 500_000)
            .collect();
        Grid::new(bed, sink, 25)
    }

    fn balance(g: &Grid) {
        assert!(g.water.iter().all(|c| c.h >= 0));
        let b = &g.budget;
        assert!(
            g.water
                .iter()
                .zip(&g.fines)
                .all(|(c, &s)| c.suspended >= 0 && c.eroded <= s)
        );
        assert_eq!(
            g.water.iter().map(|c| c.eroded - c.suspended).sum::<i64>(),
            b.exported_fines
        );
        assert_eq!(
            b.added,
            b.absorbed + b.edge + b.channel + b.lake + g.water.iter().map(|c| c.h).sum::<i64>()
        );
    }

    #[test]
    fn dry_rain_infiltrates_before_flow() {
        let mut g = ramp(Sink::Channel);
        for _ in 0..12 {
            g.step(3, 0, 4);
        }
        assert_eq!(g.budget.added, g.budget.absorbed);
        assert!(g.water[MID].wet > 0.0);
        balance(&g);
    }

    #[test]
    fn finite_stock_washes_out_and_replays() {
        let mut g = ramp(Sink::Lake(2));
        g.fines[MID] = 120_000;
        for _ in 0..2 {
            g.reset();
            for _ in 0..120 {
                g.step(0, 100_000, 0);
                balance(&g);
            }
            assert!(g.budget.exported_fines > 0);
            assert_eq!(g.water[MID].eroded, 120_000);
            assert_eq!(g.water[MID].suspended, 0);
        }
    }

    #[test]
    fn channel_receives_sediment_and_reset_clears_it() {
        let mut g = ramp(Sink::Channel);
        g.fines.fill(120_000);
        for _ in 0..80 {
            g.step(0, 100_000, 0);
            balance(&g);
        }
        assert!(g.stream.z > 0. && g.stream.w > 0.);
        assert_eq!(g.jet, glam::Vec4::ZERO);
        g.reset();
        assert_eq!(g.stream, glam::Vec4::ZERO);
    }

    #[test]
    fn retained_pool_spills_after_sill() {
        let mut g = ramp(Sink::Edge);
        g.bed[MID] -= 900_000;
        g.step(0, 350_000, 0);
        assert_eq!(g.water[MID].h, 350_000);
        g.step(0, 200_000, 0);
        assert!(g.water[MID + 1].h > 0);
        balance(&g);
    }

    #[test]
    fn discharge_has_transit_time_and_is_conserved() {
        for sink in [Sink::Channel, Sink::Lake(3), Sink::Edge] {
            let mut g = ramp(sink);
            g.step(0, 100_000, 5);
            assert_eq!(g.budget.channel + g.budget.lake + g.budget.edge, 0);
            for _ in 0..100 {
                g.step(0, 100_000, 5);
                balance(&g);
            }
            match sink {
                Sink::Lake(id) => {
                    assert_eq!(id, g.lake);
                    assert!(g.jet.z > 0.0 && g.budget.lake > 0);
                }
                Sink::Channel => assert!(g.budget.channel > 0),
                _ => assert!(g.budget.edge > 0),
            }
            let depth = g.water[MID].h;
            for _ in 0..50 {
                g.step(0, 0, 5);
            }
            assert!(g.water[MID].h < depth && g.water[MID].wet > 0.0);
            balance(&g);
        }
    }

    #[test]
    fn replay_reproduces_every_column() {
        let mut g = ramp(Sink::Lake(1));
        let run = |g: &mut Grid| {
            for _ in 0..60 {
                g.step(33, 40_000, 4);
            }
            g.water
                .iter()
                .map(|c| (c.h, c.wet.to_bits(), c.velocity))
                .collect::<Vec<_>>()
        };
        let first = run(&mut g);
        g.reset();
        assert_eq!(first, run(&mut g));
    }
}
