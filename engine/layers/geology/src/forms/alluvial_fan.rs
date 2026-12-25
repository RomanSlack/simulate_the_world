//! Alluvial and debris fans at the mouths of the Wasatch canyons: what lies on the ground as a
//! function of the distance from the fan head and of the old channels, levees and lobes.
//!
//! Numbers and sources: `docs/research/rocks/alluvial-fan.md`. Everything is a pure function of
//! (fan seed, integer lane or cell address). What exists, how many and of which rock comes from
//! integer hashing and integer tables only.
//!
//! Frame: metres from the fan head, `down` along the fan's axis, `across` to its right.
//! Valid from [`RING0_M`] to the fan's radius.

/// (name, id in `stw_geology::LITHOLOGY`, reflectance of a dry stone, linear Rec.709).
/// Reflectances: `measured-optics.md`; quartzite is the mean of its grey and pink rows, gneiss has
/// no spectrum there and borrows grey granite.
pub const ROCKS: [(&str, u8, [f32; 3]); 5] = [
    ("quartzite", 2, [0.367, 0.305, 0.263]),
    ("limestone", 3, [0.268, 0.246, 0.217]),
    ("shale", 4, [0.255, 0.209, 0.169]),
    ("granite", 5, [0.236, 0.225, 0.202]),
    ("gneiss", 7, [0.236, 0.225, 0.202]),
];
/// A wet stone against a dry one (estimate, the value of `rock-bonneville`).
pub const WET_STONE: f32 = 0.65;

/// Fine earth, dry then wet (NRCS series colours): fresh flow, Holocene and Pleistocene surface.
pub const FINES: [[[f32; 3]; 2]; 3] = [
    [[0.268, 0.182, 0.086], [0.130, 0.084, 0.037]],
    [[0.156, 0.110, 0.070], [0.089, 0.059, 0.036]],
    [[0.089, 0.059, 0.036], [0.045, 0.028, 0.015]],
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fan {
    pub seed: u32,
    /// Basin area in hectares.
    pub basin_ha: u32,
    /// Head to toe, m. [`radius_m`] is an estimate; a measured radius is better.
    pub radius_m: u32,
    /// Opening angle, degrees.
    pub arc_deg: u32,
    /// Surface above the Bonneville shoreline that no flow has reached since the lake.
    pub pleistocene: bool,
    /// Bedrock of the basin in percent, order of [`ROCKS`], sum 100.
    pub rocks: [u8; 5],
}

/// Bedrock per canyon (state geologic map over measured basins), order of [`ROCKS`].
pub const TOLCATS_HEUGHS: [u8; 5] = [100, 0, 0, 0, 0];
pub const NEFFS: [u8; 5] = [57, 43, 0, 0, 0];
pub const MILL_CREEK: [u8; 5] = [24, 36, 40, 0, 0];
pub const EMIGRATION: [u8; 5] = [24, 49, 27, 0, 0];
pub const BIG_COTTONWOOD: [u8; 5] = [55, 23, 14, 8, 0];
pub const LITTLE_COTTONWOOD: [u8; 5] = [23, 10, 0, 67, 0];
pub const BELLS_TO_CORNER: [u8; 5] = [4, 0, 0, 96, 0];
pub const FARMINGTON_FRONT: [u8; 5] = [0, 0, 0, 0, 100];

/// Fall of the flow path (percent) `d` metres below the mouth: log-log fits over 55 mouths.
pub fn slope_percent(basin_km2: f64, d: f64) -> f64 {
    let s = [20.8 * basin_km2.powf(-0.34), 16.1 * basin_km2.powf(-0.32), 8.6 * basin_km2.powf(-0.17)];
    let (a, b, f) = if d < 450.0 { (s[0], s[1], (d - 150.0) / 300.0) } else { (s[1], s[2], (d - 450.0) / 350.0) };
    (a.ln() + (b.ln() - a.ln()) * f.clamp(0.0, 1.0)).exp()
}

/// Radius of a 120 degree fan of half the area of its basin^0.9 (estimate).
pub fn radius_m(basin_km2: f64) -> f64 {
    690.0 * basin_km2.powf(0.45)
}

/// Mean stone roundness: 0 broken, 0.1 talus, 0.75 lake gravel, 1 ball (estimate fitted to the
/// quadrangle descriptions; the scale of the soil lane's `worn`).
pub fn roundness(basin_ha: u32) -> f32 {
    (0.27 + 0.20 * (basin_ha as f32 / 100.0).log10()).clamp(0.12, 0.70)
}

/// Largest boulder (m) at `t` = distance over radius (Lower Gooseberry flow, 1983).
pub fn largest_boulder(t: f32) -> f32 {
    3.1 * (-3.6 * t).exp()
}

fn mix32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}
fn hash(seed: u32, a: i32, b: i32, salt: u32) -> u32 {
    mix32(seed ^ salt.wrapping_mul(0x9E37_79B9) ^ mix32(a as u32 ^ mix32(b as u32 ^ 0x51ED_270B)))
}
fn unit(h: u32) -> f32 {
    (h >> 8) as f32 / 16_777_216.0
}
fn step(a: f32, b: f32, x: f32) -> f32 {
    let u = ((x - a) / (b - a)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}
/// Bump of half support 1 and half height at 0.541; integral 16/15.
fn hat(q: f32) -> f32 {
    let u = (1.0 - q * q).max(0.0);
    u * u
}
/// Flat-topped bump of half support 1; integral 2 - 4/5 + 2/9.
fn table(q: f32) -> f32 {
    let u = (1.0 - q * q * q * q).max(0.0);
    u * u
}

/// First ring of lanes; every next ring is twice as far out, so channels fork downfan.
pub const RING0_M: u32 = 40;
/// Lane spacing (m) at the middle of a ring, and the chance in 256 that a lane holds a channel.
const LANE_M: u32 = 34;
const OLD_CHANCE: u32 = 232;
/// Hashed choices of eight or four, equally likely. Channel widths and depths at half height.
const OLD_WIDTH: [f32; 8] = [3.0, 4.5, 6.0, 7.5, 9.0, 11.0, 14.0, 19.0];
const OLD_DEPTH: [f32; 8] = [0.25, 0.40, 0.55, 0.80, 1.1, 1.5, 2.0, 2.6];
const OLD_LEVEE_W: f32 = 14.0;
const START: [u32; 4] = [0, 15, 30, 45]; // percent of the ring's inner radius beyond it
const END: [u32; 4] = [160, 200, 240, 290];
/// Fresh flows: lanes over the arc, by basin area; width, levee height; end in percent of radius.
const FLOW_CHANCE: u32 = 192;
const FLOW_WIDTH: [f32; 8] = [3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 10.0, 13.0];
const FLOW_LEVEE: [f32; 8] = [0.30, 0.40, 0.45, 0.50, 0.60, 0.70, 0.80, 0.90];
const FLOW_LEVEE_W: f32 = 2.5;
const FLOW_END: [u32; 4] = [45, 60, 75, 95];
/// Share of a lane that half a fresh flow may take at the head, where they converge.
const CROWD: f32 = 0.42;

/// One set of parallel lanes: a ring of old channels, or the fresh flows (`ring` = -1).
#[derive(Clone, Copy, Debug)]
struct Lanes {
    ring: i32,
    count: u32,
    inner_m: u32,
    /// Lane width (m) where the set begins to widen; forms are cut to fit it.
    lane_m: f32,
}

/// One old channel or fresh flow with its levees and its lobe at the lower end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Track {
    pub fresh: bool,
    pub start_m: u32,
    pub end_m: u32,
    /// Half supports of channel, levee and lobe (m); the levee crest is `crest` off the axis.
    pub channel: f32,
    pub levee: f32,
    pub lobe: f32,
    pub crest: f32,
    pub depth_m: f32,
    pub levee_m: f32,
    pub lobe_m: f32,
    /// Length (m) that the ends are measured in.
    scale: f32,
    /// Lane position of the axis, and its wander: amplitude (m), wave number, phase.
    lane: f32,
    wander: [f32; 3],
}

impl Fan {
    fn arc(&self) -> f32 {
        (self.arc_deg as f32).to_radians()
    }
    fn ring(&self, ring: i32) -> Lanes {
        let inner_m = RING0_M << ring;
        // arc length at 1.5 x inner radius over the lane spacing, in integers (355/113 = pi)
        let arc_mm = u64::from(self.arc_deg) * 355 * 1000 * u64::from(inner_m) * 3 / (113 * 180 * 2);
        let count = ((arc_mm + u64::from(LANE_M) * 500) / (u64::from(LANE_M) * 1000)).max(1) as u32;
        Lanes { ring, count, inner_m, lane_m: self.arc() * inner_m as f32 / count as f32 }
    }
    fn flows(&self) -> Lanes {
        let count = match self.basin_ha {
            0..=99 => 10,
            100..=399 => 13,
            400..=1599 => 18,
            _ => 24,
        };
        Lanes { ring: -1, count, inner_m: RING0_M, lane_m: 0.0 }
    }
    /// Number of lanes of a ring (`ring` = -1: the fresh flows): lanes 0 to n - 1 lie on the fan.
    pub fn lanes(&self, ring: i32) -> i32 {
        if ring < 0 { self.flows().count as i32 } else { self.ring(ring).count as i32 }
    }
    /// The rings of old channels that reach radius `r`, inner one first.
    fn rings(r: f32) -> [Option<i32>; 2] {
        let mut k = 0;
        while r >= (RING0_M << (k + 1)) as f32 {
            k += 1;
        }
        [if k > 0 { Some(k - 1) } else { None }, Some(k)]
    }

    /// Track in lane `lane` of ring `ring`, or of the fresh flows for `ring` = -1.
    pub fn track(&self, ring: i32, lane: i32) -> Option<Track> {
        let fresh = ring < 0;
        let l = if fresh { self.flows() } else { self.ring(ring) };
        let h = hash(self.seed, ring, lane, 1);
        if h & 255 >= if fresh { FLOW_CHANCE } else { OLD_CHANCE } {
            return None;
        }
        let g = hash(self.seed, ring, lane, 2);
        let (iw, id, is, ie) = ((h >> 8 & 7) as usize, (h >> 11 & 7) as usize, (h >> 14 & 3) as usize, (h >> 16 & 3) as usize);
        let half = |w: f32| w / 1.082;
        let mut t = if fresh {
            let end_m = self.radius_m * FLOW_END[ie] / 100;
            let levee_m = FLOW_LEVEE[id];
            Track { fresh, start_m: RING0_M, end_m, channel: half(FLOW_WIDTH[iw]), levee: half(FLOW_LEVEE_W), lobe: 0.0, crest: 0.0, depth_m: 0.5 * levee_m, levee_m, lobe_m: 0.6 * levee_m, scale: 0.4 * self.radius_m as f32, lane: 0.0, wander: [0.0; 3] }
        } else {
            let (start_m, end_m) = (l.inner_m + l.inner_m * START[is] / 100, l.inner_m * END[ie] / 100);
            // forms grow lower and finer towards the toe
            let fade = 1.0 - 0.72 * step(0.45, 1.0, (start_m + end_m) as f32 * 0.5 / self.radius_m as f32);
            let d = OLD_DEPTH[id] * fade;
            Track { fresh, start_m, end_m, channel: half(OLD_WIDTH[iw]), levee: half(OLD_LEVEE_W), lobe: 0.0, crest: 0.0, depth_m: 0.68 * d, levee_m: 0.55 * d, lobe_m: 0.40 * d, scale: l.inner_m as f32, lane: 0.0, wander: [0.0; 3] }
        };
        if !fresh {
            // the whole width fits 0.8 of a lane, so three lanes hold all that can reach a point
            let fit = (0.8 * l.lane_m / (0.62 * t.channel + 1.62 * t.levee)).min(1.0);
            t.channel *= fit;
            t.levee *= fit;
        }
        t.crest = 0.62 * (t.channel + t.levee);
        t.lobe = t.channel + t.levee;
        t.lane = lane as f32 + if fresh { 0.35 + 0.3 * unit(g) } else { unit(g) };
        t.wander = [0.12 * (g & 255) as f32 / 255.0, 0.012 + 0.022 * unit(mix32(g)), std::f32::consts::TAU * unit(mix32(g ^ 0xA5A5))];
        Some(t)
    }

    /// Channel, levee and lobe weight of the set at (r, lane position `v`), and relief (m).
    fn set_at(&self, l: Lanes, r: f32, v: f32, rag: f32) -> ([f32; 3], f32) {
        let width = self.arc() * r / l.count as f32;
        let (mut w, mut z) = ([0.0f32; 3], 0.0);
        let base = v.floor() as i32;
        for lane in base - 1..=base + 1 {
            let Some(t) = self.track(l.ring, lane) else { continue };
            let (f, lobe) = t.along(r);
            if f + lobe <= 0.0 {
                continue;
            }
            let k = t.fit(width);
            let x = (v - t.lane) * width - t.sway(r, width) + if t.fresh { 1.6 } else { 3.0 } * k * rag;
            let heap = HEAPS[0] + HEAPS[1] * sway(r, 0.35, t.wander[2] + if x > 0.0 { 2.0 } else { 0.0 });
            let front = k * t.lobe * nose(r, t.end_m as f32, t.scale);
            let a = [f * hat(x / (k * t.channel)), f * heap * hat((x.abs() - k * t.crest) / (k * t.levee)), lobe * table(x / front)];
            (0..3).for_each(|i| w[i] += a[i]);
            z += -t.depth_m * a[0] + t.levee_m * a[1] + t.lobe_m * a[2];
        }
        let sum: f32 = w.iter().sum();
        if sum > 1.0 {
            w = w.map(|a| a / sum);
        }
        (w, z)
    }

    /// Expected weights of the set at radius `r`: every hashed choice with its chance.
    fn set_mean(&self, l: Lanes, r: f32) -> [f32; 3] {
        let width = self.arc() * r / l.count as f32;
        let fresh = l.ring < 0;
        let (mut along, mut across) = ([0.0f32; 2], [0.0f32; 3]);
        for i in 0..4 {
            for (j, end) in END.iter().enumerate() {
                let (s, e, scale) = if fresh { (RING0_M, self.radius_m * FLOW_END[j] / 100, 0.4 * self.radius_m as f32) } else { (l.inner_m + l.inner_m * START[i] / 100, l.inner_m * end / 100, l.inner_m as f32) };
                let a = along_track(r, s as f32, e as f32, scale);
                along[0] += a.0 / 16.0;
                along[1] += a.1 * nose(r, e as f32, scale) / 16.0;
            }
        }
        for i in 0..8 {
            let (mut c, mut b) = if fresh { (FLOW_WIDTH[i] / 1.082, FLOW_LEVEE_W / 1.082) } else { (OLD_WIDTH[i] / 1.082, OLD_LEVEE_W / 1.082) };
            if !fresh {
                let fit = (0.8 * l.lane_m / (0.62 * c + 1.62 * b)).min(1.0);
                c *= fit;
                b *= fit;
            }
            let k = if fresh { (CROWD * width / (0.62 * c + 1.62 * b)).min(1.0) } else { 1.0 };
            across[0] += k * c * (16.0 / 15.0) / 8.0;
            across[1] += k * 2.0 * b * (16.0 / 15.0) / 8.0;
            across[2] += k * (c + b) * (2.0 - 0.8 + 2.0 / 9.0) / 8.0;
        }
        let p = (if fresh { FLOW_CHANCE } else { OLD_CHANCE }) as f32 / 256.0 / width;
        [p * along[0] * across[0], p * along[0] * HEAPS[0] * across[1], p * along[1] * across[2]]
    }
}

/// Weight of (channel with levees, lobe) at `r` for a track from `start` to `end`.
fn along_track(r: f32, start: f32, end: f32, scale: f32) -> (f32, f32) {
    let (head, tail) = (step(0.0, 0.15 * scale, r - start), (end - r) / scale);
    let open = step(0.10, 0.30, tail);
    (head * open, if tail > 0.0 { head * (1.0 - open) } else { 0.0 })
}
/// Width of the lobe against its full width: the front is round.
fn nose(r: f32, end: f32, scale: f32) -> f32 {
    ((end - r) / (0.12 * scale)).clamp(1e-3, 1.0).sqrt()
}
/// The wave of a track's axis, or of its levee height, at `r`: two sines, -1 to 1.
fn sway(r: f32, wave: f32, phase: f32) -> f32 {
    0.7 * (r * wave + phase).sin() + 0.3 * (r * wave * 2.7 + 1.9 * phase).sin()
}
/// Value noise (-0.5 to 0.5) on a 5 m lattice in the fan's frame: no edge is a smooth line.
fn ragged(seed: u32, down: f32, across: f32) -> f32 {
    let (x, y) = (down / 5.0, across / 5.0);
    let (i, j) = (x.floor(), y.floor());
    let (u, v) = (step(0.0, 1.0, x - i), step(0.0, 1.0, y - j));
    let n = |a: i32, b: i32| unit(hash(seed, i as i32 + a, j as i32 + b, 4)) - 0.5;
    let (a, b) = (n(0, 0) + (n(1, 0) - n(0, 0)) * u, n(0, 1) + (n(1, 1) - n(0, 1)) * u);
    a + (b - a) * v
}
/// Levees are heaps in a row, not rails: mean and swing of their weight along the track.
const HEAPS: [f32; 2] = [0.72, 0.28];

impl Track {
    /// Metres that the axis lies beside its lane at `r`.
    fn sway(&self, r: f32, lane_width: f32) -> f32 {
        self.wander[0] * lane_width.min(50.0) * sway(r, self.wander[1], self.wander[2])
    }
    fn along(&self, r: f32) -> (f32, f32) {
        along_track(r, self.start_m as f32, self.end_m as f32, self.scale)
    }
    /// Fresh flows crowd at the head, where a lane is narrower than they are.
    fn fit(&self, lane_width: f32) -> f32 {
        if self.fresh { (CROWD * lane_width / (0.62 * self.channel + 1.62 * self.levee)).min(1.0) } else { 1.0 }
    }
}

/// What the ground is made of at a point. Colours linear Rec.709, dry then wet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// Share of the ground under stones larger than 2 mm, and their mean roundness.
    pub stone_cover: f32,
    pub roundness: f32,
    pub litter: f32,
    /// Share of the ground under plants. A hint: the ecology layer decides which.
    pub plants: f32,
    pub fines: [[f32; 3]; 2],
    /// Stones and fine earth together, without litter and plants.
    pub bare: [[f32; 3]; 2],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// Distance from the head over the radius.
    pub t: f32,
    /// Height above the smooth fan (m). Only where the terrain has no lidar.
    pub relief_m: f32,
    /// Weight of old channel, levee, lobe, then of fresh channel, levee, lobe.
    pub zones: [f32; 6],
    pub ground: Ground,
}

type Mat = [f32; 16];

#[derive(Clone, Copy, PartialEq)]
enum Zone {
    Surface,
    Channel,
    Levee,
    Lobe,
}

impl Fan {
    fn stone(&self) -> [f32; 3] {
        let mut c = [0.0; 3];
        for (share, rock) in self.rocks.iter().zip(ROCKS) {
            (0..3).for_each(|i| c[i] += f32::from(*share) / 100.0 * rock.2[i]);
        }
        c
    }

    /// Parameters of one kind of ground, all linear in area so that means are exact.
    fn material(&self, t: f32, zone: Zone, fresh: bool) -> Mat {
        let age = if fresh { 0 } else { 1 + usize::from(self.pleistocene) };
        let old = 0.32 * (-1.85 * t).exp() * if self.pleistocene { 0.9 } else { 1.0 };
        let flow = 0.60 * (-1.3 * t).exp();
        let (cover, litter, plants) = match (zone, fresh) {
            (Zone::Channel, true) => (1.3 * flow, 0.02, 0.05), // washed gravel and cobble lag
            (_, true) => (flow, 0.05, 0.05),
            (Zone::Surface, _) => (old, 0.35, 0.65),
            (Zone::Channel, _) => (0.7 * old, 0.50, 0.75), // fine earth gathers in old channels
            (Zone::Levee, _) => (1.6 * old, 0.30, 0.55),
            (Zone::Lobe, _) => (1.3 * old, 0.35, 0.60),
        };
        let plants = if self.pleistocene && !fresh { plants + 0.10 } else { plants };
        let (f, s) = (FINES[age], self.stone());
        let mut m = [0.0; 16];
        m[0] = cover;
        m[1] = cover * roundness(self.basin_ha);
        m[2] = litter;
        m[3] = plants;
        for i in 0..3 {
            m[4 + i] = f[0][i];
            m[7 + i] = f[1][i];
            m[10 + i] = cover * s[i] + (1.0 - cover) * f[0][i];
            m[13 + i] = cover * s[i] * WET_STONE + (1.0 - cover) * f[1][i];
        }
        m
    }

    fn paint(&self, m: &mut Mat, t: f32, w: [f32; 3], fresh: bool) {
        let rest = 1.0 - w.iter().sum::<f32>();
        m.iter_mut().for_each(|v| *v *= rest);
        for (zone, a) in [Zone::Channel, Zone::Levee, Zone::Lobe].into_iter().zip(w) {
            let k = self.material(t, zone, fresh);
            m.iter_mut().zip(k).for_each(|(v, x)| *v += a * x);
        }
    }

    /// The ground at (down, across). `lidar`: height (m) of the real terrain above its own mean
    /// over 20 m, where the terrain resolves the old channels; they are then taken from it.
    pub fn at(&self, down: f32, across: f32, lidar: Option<f32>) -> Point {
        let r = down.hypot(across).max(RING0_M as f32);
        let t = (r / self.radius_m as f32).min(1.0);
        let pos = across.atan2(down) / self.arc() + 0.5; // 0 to 1 over the fan
        let rag = ragged(self.seed, down, across);
        let mut m = self.material(t, Zone::Surface, false);
        let (mut z, mut zones) = (0.0, [0.0; 6]);
        if let Some(h) = lidar {
            let w = zones_from_relief(h);
            self.paint(&mut m, t, w, false);
            zones[..3].copy_from_slice(&w);
        } else {
            for ring in Self::rings(r).into_iter().flatten() {
                let l = self.ring(ring);
                let (w, dz) = self.set_at(l, r, pos * l.count as f32, rag);
                self.paint(&mut m, t, w, false);
                let rest = 1.0 - w.iter().sum::<f32>();
                (0..3).for_each(|i| zones[i] = zones[i] * rest + w[i]);
                z += dz;
            }
        }
        let l = self.flows();
        let (w, dz) = self.set_at(l, r, pos * l.count as f32, rag);
        self.paint(&mut m, t, w, true);
        let rest = 1.0 - w.iter().sum::<f32>();
        (0..3).for_each(|i| zones[i] *= rest);
        zones[3..].copy_from_slice(&w);
        Point { t, relief_m: if lidar.is_some() { 0.0 } else { z + dz }, zones, ground: ground(m) }
    }

    /// Mean of [`Fan::at`] over the arc at distance `r` from the head: the far view.
    pub fn mean(&self, r: f32) -> Ground {
        let r = r.max(RING0_M as f32);
        let t = (r / self.radius_m as f32).min(1.0);
        let mut m = self.material(t, Zone::Surface, false);
        for ring in Self::rings(r).into_iter().flatten() {
            self.paint(&mut m, t, self.set_mean(self.ring(ring), r), false);
        }
        self.paint(&mut m, t, self.set_mean(self.flows(), r), true);
        ground(m)
    }
}

fn ground(m: Mat) -> Ground {
    let c = |i: usize| [m[i], m[i + 1], m[i + 2]];
    Ground { stone_cover: m[0], roundness: m[1] / m[0].max(1e-6), litter: m[2], plants: m[3], fines: [c(4), c(7)], bare: [c(10), c(13)] }
}

/// Old channel, levee and lobe weight from the relief that the terrain already has (m).
pub fn zones_from_relief(h: f32) -> [f32; 3] {
    [step(0.08, 0.50, -h), step(0.08, 0.50, h), 0.0]
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boulder {
    pub down: f32,
    pub across: f32,
    /// Middle diameter (m).
    pub size: f32,
    /// Index into [`ROCKS`].
    pub rock: usize,
    pub roundness: f32,
    /// Share of its height below the ground.
    pub buried: f32,
    pub fresh: bool,
}

/// Smallest stone counted as a boulder (m), and the falloff of the number above a size.
pub const SMALLEST_BOULDER: f32 = 0.25;
const SIZE_POWER: f32 = 2.5;
/// Boulders per kilometre of one levee, by eighths of the radius: fresh, old.
const LEVEE_PER_KM: [[u32; 8]; 2] = [[330, 230, 160, 105, 65, 30, 0, 0], [80, 55, 38, 25, 15, 7, 0, 0]];
/// Side (m) of a cell that holds at most one boulder of the open fan, and the chance in 256.
pub const FIELD_CELL_M: i32 = 16;
const FIELD_CHANCE: [u32; 8] = [40, 29, 20, 13, 8, 4, 0, 0];

impl Fan {
    fn boulder(&self, h: u32, down: f32, across: f32, least: f32, fresh: bool) -> Boulder {
        let t = down.hypot(across) / self.radius_m as f32;
        let most = largest_boulder(t).max(least);
        let u = unit(mix32(h ^ 0x1111));
        let size = least * (1.0 - u * (1.0 - (least / most).powf(SIZE_POWER))).powf(-1.0 / SIZE_POWER);
        // shale breaks up on the way: a quarter of its share survives as boulders (estimate)
        let share = |i: usize| u32::from(self.rocks[i]) * if i == 2 { 1 } else { 4 };
        let total: u32 = (0..5).map(share).sum();
        let mut pick = mix32(h ^ 0x2222) % total.max(1);
        let mut rock = 0;
        while rock < 4 && pick >= share(rock) {
            pick -= share(rock);
            rock += 1;
        }
        let g = mix32(h ^ 0x3333);
        let spread = 0.4 * (unit(g) - 0.5);
        let sunk = unit(mix32(g));
        Boulder { down, across, size, rock, roundness: (roundness(self.basin_ha) + spread).clamp(0.0, 1.0), buried: if fresh { 0.10 + 0.25 * sunk } else { 0.30 + 0.35 * sunk }, fresh }
    }

    /// Number of boulders on the two levees of a track.
    pub fn levee_boulders(&self, t: &Track) -> u32 {
        let mid = (t.start_m + t.end_m) / 2;
        let eighth = (mid * 8 / self.radius_m.max(1)).min(7) as usize;
        let per_km = LEVEE_PER_KM[usize::from(!t.fresh)];
        if !t.fresh {
            return t.end_m.saturating_sub(t.start_m) * 2 * per_km[eighth] / 1000;
        }
        // a flow runs through many eighths of the radius
        (0..8).map(|e| self.eighth(t, e) * 2 * per_km[e as usize] / 1000).sum()
    }
    /// Length (m) of a track inside eighth `e` of the radius.
    fn eighth(&self, t: &Track, e: u32) -> u32 {
        (self.radius_m * (e + 1) / 8).min(t.end_m).saturating_sub((self.radius_m * e / 8).max(t.start_m))
    }

    /// Boulder `i` of [`Fan::levee_boulders`] on the track of (`ring`, `lane`).
    pub fn levee_boulder(&self, ring: i32, lane: i32, t: &Track, i: u32) -> Boulder {
        let h = hash(self.seed ^ 0x00B0_1DE5, ring, lane, 16 + i);
        let (mut lo, mut hi) = (t.start_m, t.end_m);
        if t.fresh {
            let mut n = i;
            for e in 0..8 {
                let here = self.eighth(t, e) * 2 * LEVEE_PER_KM[0][e as usize] / 1000;
                if n < here {
                    lo = lo.max(self.radius_m * e / 8);
                    hi = hi.min(self.radius_m * (e + 1) / 8);
                    break;
                }
                n -= here;
            }
        }
        let r = lo as f32 + (hi - lo) as f32 * unit(mix32(h ^ 0x4444));
        let l = if t.fresh { self.flows() } else { self.ring(ring) };
        let width = self.arc() * r / l.count as f32;
        let k = t.fit(width);
        let g = mix32(h ^ 0x5555);
        let side = if g & 1 == 0 { 1.0 } else { -1.0 };
        let off = side * k * (t.crest + 0.45 * t.levee * (unit(g) + unit(mix32(g)) - 1.0));
        let x = off + t.sway(r, width);
        let a = ((t.lane + x / width) / l.count as f32 - 0.5) * self.arc();
        self.boulder(h, r * a.cos(), r * a.sin(), SMALLEST_BOULDER, t.fresh)
    }

    /// The boulder of one cell of the open fan, half a metre across or more.
    /// Cells cover the whole circle: the caller drops what lies outside the arc.
    pub fn field_boulder(&self, cell: [i32; 2]) -> Option<Boulder> {
        let c = cell.map(|v| i64::from(v * FIELD_CELL_M + FIELD_CELL_M / 2));
        let r = (c[0] * c[0] + c[1] * c[1]).isqrt() as u32;
        if r < RING0_M || r >= self.radius_m {
            return None;
        }
        let h = hash(self.seed, cell[0], cell[1], 3);
        if h & 255 >= FIELD_CHANCE[(r * 8 / self.radius_m) as usize] {
            return None;
        }
        let g = mix32(h);
        let side = FIELD_CELL_M as f32;
        let p = [(cell[0] as f32 + unit(g)) * side, (cell[1] as f32 + unit(mix32(g))) * side];
        Some(self.boulder(g, p[0], p[1], 0.5, false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fan(seed: u32, km2: f64, rocks: [u8; 5]) -> Fan {
        Fan { seed, basin_ha: (km2 * 100.0) as u32, radius_m: radius_m(km2) as u32, arc_deg: 120, pleistocene: seed % 5 == 4, rocks }
    }
    fn near(a: f32, b: f32, rel: f32, what: &str) {
        assert!((a - b).abs() <= rel * b.abs(), "{what}: {a} against {b}");
    }
    fn pct(v: &mut [f32], p: f64) -> f32 {
        v.sort_by(f32::total_cmp);
        v[((v.len() - 1) as f64 * p) as usize]
    }

    /// Height minus its 20 m sigma mean, as the lidar study did.
    fn high_pass(z: &[f32], dx: f32) -> Vec<f32> {
        let n = (60.0 / dx) as i32;
        let w: Vec<f32> = (-n..=n).map(|i| (-0.5 * (i as f32 * dx / 20.0).powi(2)).exp()).collect();
        (n as usize..z.len() - n as usize)
            .map(|i| z[i] - w.iter().enumerate().map(|(k, a)| a * z[i + k - n as usize]).sum::<f32>() / w.iter().sum::<f32>())
            .collect()
    }
    /// (height, width at half prominence) of every ridge at least 0.12 m proud.
    fn ridges(z: &[f32], dx: f32) -> Vec<(f32, f32)> {
        let mut out = vec![];
        for i in 1..z.len() - 1 {
            if !(z[i] > z[i - 1] && z[i] >= z[i + 1]) {
                continue;
            }
            let base = |it: &mut dyn Iterator<Item = usize>| {
                let mut lo = z[i];
                for j in it {
                    if z[j] > z[i] {
                        break;
                    }
                    lo = lo.min(z[j]);
                }
                lo
            };
            let p = z[i] - base(&mut (0..i).rev()).max(base(&mut (i + 1..z.len())));
            if p >= 0.12 {
                let half = z[i] - 0.5 * p;
                let a = (0..i).rev().find(|&j| z[j] < half).map_or(0, |j| j);
                let b = (i + 1..z.len()).find(|&j| z[j] < half).map_or(z.len(), |j| j);
                out.push((p, (b - a) as f32 * dx));
            }
        }
        out
    }
    /// Relief of the old channels alone: the lidar windows hold no fresh flow.
    fn old(f: &Fan, r: f32, a: f32) -> f32 {
        Fan::rings(r).into_iter().flatten().map(|k| f.ring(k)).map(|l| f.set_at(l, r, (a / f.arc() + 0.5) * l.count as f32, ragged(f.seed, r * a.cos(), r * a.sin())).1).sum()
    }
    /// Ridge height, ridge width, channel depth, channel width (medians), ridge spacing, sd.
    fn relief(t: std::ops::Range<f32>) -> [f32; 6] {
        let (mut up, mut dn, mut len, mut sq, mut n) = (vec![], vec![], 0.0, 0.0, 0.0);
        for seed in 0..60 {
            let mut f = fan(seed, 3.0, NEFFS);
            f.arc_deg = 100;
            for k in 0..5 {
                let r = f.radius_m as f32 * (t.start + (t.end - t.start) * k as f32 / 5.0);
                let m = (r * 1.6 / 0.5) as i32;
                let z: Vec<f32> = (0..m).map(|i| (i as f32 * 0.5 / r) - 0.8).map(|a| old(&f, r, a)).collect();
                let z = high_pass(&z, 0.5);
                up.extend(ridges(&z, 0.5));
                dn.extend(ridges(&z.iter().map(|v| -v).collect::<Vec<_>>(), 0.5));
                len += z.len() as f32 * 0.5;
                sq += z.iter().map(|v| v * v).sum::<f32>();
                n += z.len() as f32;
            }
        }
        let med = |v: &[(f32, f32)], k: usize| pct(&mut v.iter().map(|p| if k == 0 { p.0 } else { p.1 }).collect::<Vec<_>>(), 0.5);
        [med(&up, 0), med(&up, 1), med(&dn, 0), med(&dn, 1), len / up.len() as f32, (sq / n).sqrt()]
    }

    #[test]
    fn old_channels_match_the_lidar() {
        let [rh, rw, cd, cw, gap, sd] = relief(0.2..0.6);
        println!("upper: ridge {rh:.2} m high {rw:.1} m wide, channel {cd:.2} deep {cw:.1} wide, spacing {gap:.1} m, sd {sd:.2}");
        assert!((0.29..=0.63).contains(&rh) && (10.0..=19.0).contains(&rw));
        assert!((0.32..=0.64).contains(&cd) && (7.0..=12.5).contains(&cw));
        assert!((30.0..=41.0).contains(&gap) && (0.30..=0.56).contains(&sd));
        let [rh, _, cd, _, _, sd] = relief(0.85..0.99);
        println!("toe: ridge {rh:.2}, channel {cd:.2}, sd {sd:.2}");
        assert!((0.18..=0.35).contains(&rh) && (0.18..=0.35).contains(&cd) && (0.10..=0.25).contains(&sd));
    }

    #[test]
    fn far_mean_is_the_near_mean() {
        for (km2, rocks) in [(1.0, TOLCATS_HEUGHS), (9.0, NEFFS), (60.0, LITTLE_COTTONWOOD)] {
            for t in [0.12f32, 0.3, 0.5, 0.7, 0.9] {
                let (mut s, mut m, mut n) = ([0.0f64; 9], [0.0f64; 9], 0.0);
                let flat = |g: &Ground| [g.stone_cover, g.litter, g.plants, g.bare[0][0], g.bare[0][1], g.bare[0][2], g.bare[1][0], g.bare[1][1], g.bare[1][2]];
                for seed in 0..1500 {
                    let f = fan(seed, km2, rocks);
                    let r = t * f.radius_m as f32;
                    for i in 0..40 {
                        let a = f.arc() * ((i as f32 + unit(mix32(seed * 64 + i))) / 40.0 - 0.5);
                        let g = f.at(r * a.cos(), r * a.sin(), None).ground;
                        flat(&g).iter().zip(&mut s).for_each(|(v, s)| *s += f64::from(*v));
                        flat(&f.mean(r)).iter().zip(&mut m).for_each(|(v, s)| *s += f64::from(*v));
                        n += 1.0;
                    }
                }
                for i in 0..9 {
                    near((s[i] / n) as f32, (m[i] / n) as f32, 0.03, &format!("{km2} km2, t {t}, value {i}"));
                }
            }
        }
    }

    #[test]
    fn stones_thin_out_and_pale_flows_are_rare() {
        for (km2, share) in [(1.0f64, 0.097f32), (10.0, 0.066)] {
            let (mut fresh, mut n) = (0.0, 0.0);
            for seed in 0..400 {
                let f = fan(seed, km2, NEFFS);
                for i in 0..200 {
                    // uniform in area
                    let r = f.radius_m as f32 * ((i as f32 + 0.5) / 200.0).sqrt();
                    let a = f.arc() * (unit(mix32(seed * 512 + i)) - 0.5);
                    if r > RING0_M as f32 {
                        fresh += f.at(r * a.cos(), r * a.sin(), None).zones[3..].iter().sum::<f32>();
                        n += 1.0;
                    }
                }
            }
            println!("{km2} km2: fresh share {:.3}, table {share}", fresh / n);
            assert!(fresh / n > share / 1.6 && fresh / n < share * 1.6);
        }
        let f = fan(1, 3.0, NEFFS);
        let c: Vec<f32> = (1..10).map(|i| f.mean(f.radius_m as f32 * i as f32 / 10.0).stone_cover).collect();
        assert!(c.windows(2).all(|w| w[1] < w[0]), "{c:?}");
        assert!(c[0] > 0.25 && c[0] < 0.50 && c[8] < 0.12, "{c:?}");
        for seed in 0..1000 {
            let f = fan(seed, 0.5 + seed as f64 * 0.1, MILL_CREEK);
            let (r, a) = (60.0 + (seed % 7) as f32 * 40.0, (seed % 11) as f32 * 0.15 - 0.8);
            let g = f.at(r * a.cos(), r * a.sin(), None).ground;
            assert!((0.02..=0.80).contains(&g.stone_cover) && (0.12..=0.70).contains(&g.roundness), "{g:?}");
            // reddish-brown earth, darker when wet
            for i in 0..3 {
                assert!(g.bare[1][i] < 0.75 * g.bare[0][i]);
            }
            assert!(g.bare[0][0] > g.bare[0][1] && g.bare[0][1] > g.bare[0][2]);
        }
    }

    #[test]
    fn boulders_shrink_downfan_and_keep_their_spacing() {
        // Lower Gooseberry: size of the largest at four distances
        for (t, d) in [(0.12, 2.0), (0.32, 1.0), (0.50, 0.5), (0.80, 0.2)] {
            near(largest_boulder(t), d, 0.15, "largest boulder");
        }
        let (mut proud, mut area, mut kinds) = (0.0, 0.0, [0u32; 5]);
        let mut top = [0.0f32; 8];
        for seed in 0..1000 {
            let f = fan(seed, 3.0, MILL_CREEK);
            for x in 0..40 {
                for y in -10..10 {
                    let r = ((x as f32 + 0.5) * 16.0).hypot((y as f32 + 0.5) * 16.0) / f.radius_m as f32;
                    if (0.1..0.6).contains(&r) {
                        area += 0.0256;
                    }
                    let Some(b) = f.field_boulder([x, y]) else { continue };
                    assert_eq!(Some(b), f.field_boulder([x, y]));
                    let t = b.down.hypot(b.across) / f.radius_m as f32;
                    assert!(b.size >= 0.5 && b.size <= largest_boulder(t).max(0.5) * 1.001);
                    top[((t * 8.0) as usize).min(7)] = top[((t * 8.0) as usize).min(7)].max(b.size);
                    kinds[b.rock] += 1;
                    if b.size * (1.0 - b.buried) > 0.3 && (0.1..0.6).contains(&r) {
                        proud += 1.0;
                    }
                }
            }
        }
        println!("{:.2} boulders per ha stand over 0.3 m; largest by eighth {top:.2?}; kinds {kinds:?}", proud / area);
        assert!((0.1..=2.9).contains(&(proud / area)));
        assert!(top[0] > top[2] && top[2] > top[4]);
        // quartzite 24 and limestone 36 parts against a quarter of shale's 40
        let n: u32 = kinds.iter().sum();
        near(kinds[0] as f32 / n as f32, 24.0 / 70.0, 0.05, "quartzite share");
        near(kinds[2] as f32 / n as f32, 10.0 / 70.0, 0.08, "shale share");
    }

    #[test]
    fn levee_boulders_lie_on_levees() {
        let (mut on, mut all, mut fresh_n, mut fresh_m) = (0, 0, 0, 0);
        for seed in 0..300 {
            let f = fan(seed, 3.0, BELLS_TO_CORNER);
            for ring in [-1, 2, 3] {
                for lane in 0..f.lanes(ring) {
                    let Some(t) = f.track(ring, lane) else { continue };
                    assert_eq!(Some(t), f.track(ring, lane));
                    assert!(t.fresh == (ring < 0) && t.levee_m <= if t.fresh { 0.9 } else { 1.5 } && t.start_m < t.end_m);
                    let n = f.levee_boulders(&t);
                    if t.fresh {
                        fresh_n += n;
                        fresh_m += (f.radius_m / 4).min(t.end_m) - t.start_m;
                    }
                    for i in 0..n {
                        let b = f.levee_boulder(ring, lane, &t, i);
                        assert!(b.size >= SMALLEST_BOULDER && b.size <= 3.1);
                        let p = f.at(b.down, b.across, None);
                        all += 1;
                        // a weight of its own set, or under a younger form
                        on += u32::from(p.zones[if t.fresh { 4 } else { 1 }] > 0.25 || (!t.fresh && p.zones[3..].iter().sum::<f32>() > 0.3) || p.zones[2] + p.zones[5] > 0.3);
                    }
                }
            }
        }
        println!("{all} levee boulders, {:.0} % on a levee or lobe; fresh flows {:.2} per m of upper quarter", 100.0 * on as f32 / all as f32, fresh_n as f32 / fresh_m as f32);
        assert!(on * 100 > all * 85);
    }

    #[test]
    fn slope_and_roundness_follow_the_basin() {
        // percent, measured at the mouth of (km2): 300 to 600 m below it; scatter 0.18 dex
        for (km2, s) in [(2.1, 18.8), (4.7, 13.8), (9.0, 11.5), (10.0, 5.3), (56.3, 3.9), (132.8, 6.3)] {
            let d = (slope_percent(km2, 450.0) / s).log10().abs();
            assert!(d < 0.36, "{km2} km2: {d}");
        }
        assert!(slope_percent(3.0, 100.0) > slope_percent(3.0, 450.0) && slope_percent(3.0, 450.0) > slope_percent(3.0, 900.0));
        // between talus (0.1) and lake gravel (0.75); Tolcats, Neffs, Big Cottonwood
        let r = [30, 210, 900, 13_300].map(roundness);
        assert!(r[0] > 0.1 && r.windows(2).all(|w| w[1] > w[0]) && r[3] < 0.75, "{r:?}");
        for r in [TOLCATS_HEUGHS, NEFFS, MILL_CREEK, EMIGRATION, BIG_COTTONWOOD, LITTLE_COTTONWOOD, BELLS_TO_CORNER, FARMINGTON_FRONT] {
            assert_eq!(r.iter().map(|v| u32::from(*v)).sum::<u32>(), 100);
        }
    }

    #[test]
    fn stones_follow_the_lidar_channels() {
        let f = fan(3, 3.0, NEFFS);
        let c = |h| f.at(300.0, 20.0, Some(h)).ground.stone_cover;
        assert!(c(0.6) > c(0.0) && c(0.0) > c(-0.6));
        assert_eq!(f.at(300.0, 20.0, Some(0.6)).relief_m, 0.0);
    }
}
