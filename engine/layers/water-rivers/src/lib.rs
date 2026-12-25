//! `stw-water-rivers`: flowing water (layers/water-rivers/README.md).
//!
//! Reads the baked product of `tools/bake_segments.py` (`$STW_DATA/derived/water-rivers/bake/v2/`,
//! format [`FORMAT`]): the reach table, channel segments in the anchor tangent plane, a uniform
//! cell grid over them, and the river mouths.
//!
//! Plane: every segment vertex is the ECEF point (lat, lon, water surface) projected
//! orthographically on the tangent plane at the anchor (east, north metres). Queries project
//! their ECEF point the same way, so the CPU here and `shaders/river_surface.slang` on the GPU
//! agree by construction. Heights stay ellipsoidal (terrain's datum chain).
//!
//! CPU contract (README "Outputs"): [`Rivers::channel_at`], [`Rivers::distance_to_water_m`],
//! [`Rivers::coverage`], [`Rivers::mouths`]. The same segment and cell buffers bind on the GPU
//! as set 2 of `water.surface` (ADR 0033 review notes); [`SegmentGpu`] is the buffer layout.

pub mod bedform;
mod falls;
mod obstacles;
pub use obstacles::Wakes;
pub mod planform;
mod surface;
pub mod pass;

use std::path::{Path, PathBuf};

use bytemuck::{Pod, Zeroable};
use glam::DVec3;

pub const FORMAT: &str = "stw.water-rivers.segments/2";

/// One channel segment, the GPU layout (64 bytes) and the file record.
/// `a`: e0 n0 e1 n1 (plane m); `b`: h0 h1 (ellipsoidal m) half_width depth (m);
/// `c`: velocity (m/s, section mean) froude reach (u32 bits) slope;
/// `d`: chainage at (e0, n0) (m along the chain from its upstream end, continuous across
/// segment joints and reaches) bed code (u32 bits, rivers.json `bed_codes`) chain (u32 bits) 0
/// (format /2, water-rivers-0010).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable, PartialEq)]
pub struct SegmentGpu {
    pub a: [f32; 4],
    pub b: [f32; 4],
    pub c: [f32; 4],
    pub d: [f32; 4],
}

impl SegmentGpu {
    pub fn reach(&self) -> u32 {
        self.c[2].to_bits()
    }
    pub fn half_width(&self) -> f32 {
        self.b[2]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bed {
    Cascade,
    StepPool,
    PlaneBed,
    PoolRiffle,
    DuneRipple,
}

impl Bed {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "cascade" => Bed::Cascade,
            "step-pool" => Bed::StepPool,
            "plane-bed" => Bed::PlaneBed,
            "pool-riffle" => Bed::PoolRiffle,
            "dune-ripple" => Bed::DuneRipple,
            _ => return None,
        })
    }
}

/// A reach (or a lidar-snapped chain of reaches) on the world date (21 June).
#[derive(Clone, Debug)]
pub struct Reach {
    pub rid: String,
    /// Downstream reach index, -1 at a mouth or the region edge.
    pub dn: i32,
    /// "lidar-v2" (snapped to 1 m lidar) or "d8-v1" (10 m D8, smoothed).
    pub source: String,
    pub q_m3s: f32,
    pub width_m: f32,
    /// Section mean depth.
    pub depth_m: f32,
    pub velocity_ms: f32,
    pub froude: f32,
    pub bed: Bed,
    pub slope: f32,
}

/// Where a river ends in a `water-lakes` body (ADR 0033 point 3).
#[derive(Clone, Copy, Debug)]
pub struct Mouth {
    pub reach: u32,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub surface_h: f64,
    pub q_m3s: f32,
    /// `water-lakes` body id.
    pub body: u8,
}

/// The channel at a point inside the wetted width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChannelSample {
    pub reach: u32,
    pub segment: u32,
    /// Water surface, ellipsoidal metres.
    pub surface_h: f64,
    /// Local depth: parabolic section with the reach's mean depth (max 1.5 x mean).
    pub depth_m: f32,
    pub half_width_m: f32,
    /// Signed offset across the channel / half width (-1 left bank .. 1 right bank, facing downstream).
    pub across: f32,
    /// Local surface velocity (m/s) along `dir`, lateral profile u ~ d^(2/3) holding the section discharge.
    pub velocity_ms: f32,
    /// Downstream unit direction in the plane (east, north).
    pub dir: [f32; 2],
}

/// Creeks above this ellipsoidal height (m) are canyon creeks: their banks carry the streamside
/// belt (ADR 0129). The valley floor below keeps the ecology field's groves and meadows.
pub const CANYON_H_M: f64 = 1450.0;

/// [`CANYON_H_M`], or no creek at all with `STW_CREEK_BELT=0` (before and after pictures).
pub fn canyon_h_m() -> f64 {
    static H: std::sync::OnceLock<f64> = std::sync::OnceLock::new();
    *H.get_or_init(|| if std::env::var("STW_CREEK_BELT").as_deref() == Ok("0") { f64::INFINITY } else { CANYON_H_M })
}

/// The nearest channel of a point on land or in water ([`Rivers::near_channel_plane`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NearChannel {
    pub segment: u32,
    /// Distance to the water's edge, negative in the water.
    pub distance_m: f64,
    /// Water surface there, ellipsoidal metres.
    pub surface_h: f64,
}

pub fn default_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("STW_WATER_RIVERS") {
        return PathBuf::from(d);
    }
    let data = std::env::var_os("STW_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| "/data/stw".into());
    data.join("derived/water-rivers/bake/v2")
}

pub struct Rivers {
    pub anchor_lat_deg: f64,
    pub anchor_lon_deg: f64,
    anchor: DVec3,
    east: DVec3,
    north: DVec3,
    pub cell_m: f64,
    /// Cell lists hold every segment within half width + pad of the cell: footprints up to
    /// sqrt(2) x pad (45 m) are complete from one cell.
    pub pad_m: f64,
    pub e0: f64,
    pub n0: f64,
    pub cols: usize,
    pub rows: usize,
    pub segments: Vec<SegmentGpu>,
    pub cell_start: Vec<u32>,
    pub cell_items: Vec<u32>,
    pub reaches: Vec<Reach>,
    pub mouths: Vec<Mouth>,
    /// The regenerated valley river and its cut-off loops (empty until [`Rivers::naturalize`]).
    pub natural: planform::Planform,
}

fn read_u32(dir: &Path, name: &str) -> Result<Vec<u32>, String> {
    let v =
        std::fs::read(dir.join(name)).map_err(|e| format!("{}: {e}", dir.join(name).display()))?;
    if v.len() % 4 != 0 {
        return Err(format!("{}: cut short, {} bytes", dir.join(name).display(), v.len()));
    }
    Ok(v.chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect())
}

/// Mean of (1.5 (1 - x^2))^(5/3) over x in [-1, 1]: normalises the lateral velocity profile so
/// that the integral of depth x velocity equals the section's mean depth x mean velocity. The
/// shader uses the literal; `velocity_profile_holds_discharge` checks it.
pub const PROFILE_NORM: f64 = 1.117606;

#[cfg(test)]
fn profile_norm() -> f64 {
    let n = 2000;
    (0..n)
        .map(|i| {
            let x = -1.0 + (i as f64 + 0.5) * 2.0 / n as f64;
            (1.5 * (1.0 - x * x)).powf(5.0 / 3.0)
        })
        .sum::<f64>()
        / n as f64
}

impl Rivers {
    pub fn open(dir: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(dir.join("rivers.json"))
            .map_err(|e| format!("{}: {e}", dir.join("rivers.json").display()))?;
        let j: serde_json::Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", dir.join("rivers.json").display()))?;
        if j["format"].as_str() != Some(FORMAT) {
            return Err(format!(
                "rivers.json: format {:?}, expected {FORMAT}",
                j["format"]
            ));
        }
        let f =
            |v: &serde_json::Value, k: &str| v[k].as_f64().ok_or(format!("rivers.json: no {k}"));
        // rivers.json counts what each file holds: a copy that stopped early drew dry reaches.
        let count = |name: &str, key: &str, got: usize| match f(&j, key)? as usize {
            want if want == got => Ok(()),
            want => Err(format!("{}: cut short or of another bake, {got} {key}, rivers.json has {want}", dir.join(name).display())),
        };
        let path = dir.join("segments.f32");
        let raw = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if raw.len() % 64 != 0 {
            return Err(format!("{}: cut short, {} bytes", path.display(), raw.len()));
        }
        count("segments.f32", "segments", raw.len() / 64)?;
        let segments: Vec<SegmentGpu> = raw
            .chunks_exact(64)
            .map(|c| {
                let v: [f32; 16] = std::array::from_fn(|i| {
                    f32::from_le_bytes([c[4 * i], c[4 * i + 1], c[4 * i + 2], c[4 * i + 3]])
                });
                SegmentGpu {
                    a: [v[0], v[1], v[2], v[3]],
                    b: [v[4], v[5], v[6], v[7]],
                    c: [v[8], v[9], v[10], v[11]],
                    d: [v[12], v[13], v[14], v[15]],
                }
            })
            .collect();
        let g = &j["grid"];
        let (cols, rows) = (f(g, "cols")? as usize, f(g, "rows")? as usize);
        let cell_start = read_u32(dir, "cell_start.u32")?;
        let cell_items = read_u32(dir, "cell_items.u32")?;
        count("cell_items.u32", "cell_items", cell_items.len())?;
        if cell_start.len() != rows * cols + 1
            || *cell_start.last().unwrap() as usize != cell_items.len()
        {
            return Err(format!("{}: cut short, or its cell grid is not that of rivers.json", dir.join("cell_start.u32").display()));
        }
        let mut reaches = Vec::new();
        for r in j["reaches"].as_array().ok_or("rivers.json: no reaches")? {
            reaches.push(Reach {
                rid: r["rid"].as_str().unwrap_or("").to_string(),
                dn: f(r, "dn_index")? as i32,
                source: r["source"].as_str().unwrap_or("").to_string(),
                q_m3s: f(r, "q21_m3s")? as f32,
                width_m: f(r, "width_m")? as f32,
                depth_m: f(r, "depth_m")? as f32,
                velocity_ms: f(r, "velocity_ms")? as f32,
                froude: f(r, "froude")? as f32,
                bed: Bed::parse(r["bed"].as_str().unwrap_or("")).ok_or("reach: bad bed")?,
                slope: f(r, "slope")? as f32,
            });
        }
        let mut mouths = Vec::new();
        for m in j["mouths"].as_array().ok_or("rivers.json: no mouths")? {
            mouths.push(Mouth {
                reach: f(m, "reach")? as u32,
                lat_deg: f(m, "lat")?,
                lon_deg: f(m, "lon")?,
                surface_h: f(m, "h")?,
                q_m3s: f(m, "q_m3s")? as f32,
                body: f(m, "body")? as u8,
            });
        }
        let (alat, alon) = (f(&j, "anchor_lat")?, f(&j, "anchor_lon")?);
        let (lat, lon) = (alat.to_radians(), alon.to_radians());
        let up = stw_planet_shape::ellipsoid::normal_from_geodetic(lat, lon);
        let east = DVec3::new(-lon.sin(), lon.cos(), 0.0);
        Ok(Rivers {
            anchor_lat_deg: alat,
            anchor_lon_deg: alon,
            anchor: stw_planet_shape::ellipsoid::geodetic_to_ecef(lat, lon, 0.0),
            east,
            north: up.cross(east),
            cell_m: f(&j, "cell_m")?,
            pad_m: f(&j, "pad_m")?,
            e0: f(g, "e0")?,
            n0: f(g, "n0")?,
            cols,
            rows,
            segments,
            cell_start,
            cell_items,
            reaches,
            mouths,
            natural: Default::default(),
        })
    }

    /// Anchor ECEF and the plane's east and north axes (for the GPU frame).
    pub fn plane_frame(&self) -> (DVec3, DVec3, DVec3) {
        (self.anchor, self.east, self.north)
    }

    /// Plane coordinates (east, north m) of an ECEF point.
    pub fn plane(&self, p: DVec3) -> (f64, f64) {
        let d = p - self.anchor;
        (d.dot(self.east), d.dot(self.north))
    }

    pub fn plane_geodetic(&self, lat_deg: f64, lon_deg: f64, h: f64) -> (f64, f64) {
        self.plane(stw_planet_shape::ellipsoid::geodetic_to_ecef(
            lat_deg.to_radians(),
            lon_deg.to_radians(),
            h,
        ))
    }

    fn cell(&self, e: f64, n: f64) -> Option<(usize, usize)> {
        let c = ((e - self.e0) / self.cell_m).floor();
        let r = ((n - self.n0) / self.cell_m).floor();
        if c < 0.0 || r < 0.0 || c >= self.cols as f64 || r >= self.rows as f64 {
            return None;
        }
        Some((c as usize, r as usize))
    }

    fn items(&self, c: usize, r: usize) -> &[u32] {
        let k = r * self.cols + c;
        &self.cell_items[self.cell_start[k] as usize..self.cell_start[k + 1] as usize]
    }

    /// The channel at an ECEF point (the bed or the surface; only the plane position matters).
    pub fn channel_at(&self, p: DVec3) -> Option<ChannelSample> {
        let (e, n) = self.plane(p);
        self.channel_at_plane(e, n)
    }

    pub fn channel_at_plane(&self, e: f64, n: f64) -> Option<ChannelSample> {
        let (c, r) = self.cell(e, n)?;
        let mut best: Option<(f64, ChannelSample)> = None;
        for &i in self.items(c, r) {
            let s = &self.segments[i as usize];
            let g = SegGeom::new(s);
            let (along, across, t) = g.local(e, n);
            let hw = s.b[2] as f64;
            // capsule distance (clamped along) so bends have no gaps on their outer side
            let ac = along.clamp(0.0, g.len);
            let dist = ((along - ac).powi(2) + across * across).sqrt();
            if dist >= hw {
                continue;
            }
            let x = (dist / hw) as f32;
            let rank = dist / hw;
            if best.as_ref().is_some_and(|(b, _)| *b <= rank) {
                continue;
            }
            let depth = s.b[3];
            let local_d = 1.5 * depth * (1.0 - x * x);
            let reach = s.reach();
            let vel = (s.c[0] as f64 * (local_d as f64 / depth.max(1e-3) as f64).powf(2.0 / 3.0)
                / PROFILE_NORM) as f32;
            best = Some((
                rank,
                ChannelSample {
                    reach,
                    segment: i,
                    surface_h: s.b[0] as f64 + (s.b[1] as f64 - s.b[0] as f64) * t,
                    depth_m: local_d,
                    half_width_m: s.b[2],
                    across: -((across.signum() * dist / hw) as f32),
                    velocity_ms: vel,
                    dir: [g.dx as f32, g.dy as f32],
                },
            ));
        }
        best.map(|(_, s)| s)
    }

    /// Signed distance (m) to the nearest wetted edge in the plane: negative in water. Searches
    /// up to `max_m`; returns `f32::MAX` if no channel is that close.
    pub fn distance_to_water_m(&self, p: DVec3, max_m: f64) -> f32 {
        let (e, n) = self.plane(p);
        self.distance_to_water_plane(e, n, max_m)
    }

    pub fn distance_to_water_plane(&self, e: f64, n: f64, max_m: f64) -> f32 {
        let k = (max_m / self.cell_m).ceil() as i64 + 1;
        let c0 = ((e - self.e0) / self.cell_m).floor() as i64;
        let r0 = ((n - self.n0) / self.cell_m).floor() as i64;
        let mut best = f64::MAX;
        for r in (r0 - k).max(0)..=(r0 + k).min(self.rows as i64 - 1) {
            for c in (c0 - k).max(0)..=(c0 + k).min(self.cols as i64 - 1) {
                for &i in self.items(c as usize, r as usize) {
                    let s = &self.segments[i as usize];
                    let g = SegGeom::new(s);
                    let (along, across, _) = g.local(e, n);
                    let ac = along.clamp(0.0, g.len);
                    let d = ((along - ac).powi(2) + across * across).sqrt() - s.b[2] as f64;
                    best = best.min(d);
                }
            }
        }
        // Marsh pools and cut-off loops count as water too (wetland-0001).
        if let Some((still, _)) = self.natural.marsh.as_ref().and_then(|m| (m.0)(e, n)).filter(|v| f64::from(v.0) <= max_m) {
            best = best.min(f64::from(still));
        }
        best as f32
    }

    /// Share of the ground at `p` that belongs to the wetland layer's reeds, sedge and bare
    /// mud (0 to 1): other ground plants keep out of it.
    pub fn marsh_cover(&self, p: DVec3) -> f32 {
        let (e, n) = self.plane(p);
        self.natural.marsh.as_ref().and_then(|m| (m.0)(e, n)).map_or(0.0, |v| v.1)
    }

    /// The channel whose bank is nearest to (e, n), up to `pad_m` from its water edge (one grid
    /// cell lists every segment that close). For streamside plants and wet banks.
    pub fn near_channel_plane(&self, e: f64, n: f64) -> Option<NearChannel> {
        let (c, r) = self.cell(e, n)?;
        let mut best: Option<NearChannel> = None;
        for &i in self.items(c, r) {
            let s = &self.segments[i as usize];
            let g = SegGeom::new(s);
            let (along, across, t) = g.local(e, n);
            let ac = along.clamp(0.0, g.len);
            let d = ((along - ac).powi(2) + across * across).sqrt() - s.b[2] as f64;
            if d <= self.pad_m && best.is_none_or(|b| d < b.distance_m) {
                best = Some(NearChannel {
                    segment: i,
                    distance_m: d,
                    surface_h: s.b[0] as f64 + (s.b[1] as f64 - s.b[0] as f64) * t,
                });
            }
        }
        best
    }

    /// Water fraction of a square box footprint of side `footprint_m` centred at (e, n): the
    /// sum over segments of the overlap of the box (aligned with each segment) with the
    /// segment's rectangle, clamped to 1. The unclamped sum integrates over the plane to the
    /// wetted area (length x width) exactly, at every footprint. Complete for footprints up to
    /// [`Rivers::max_footprint_m`] (sqrt(2) x `pad_m`, larger ones are clamped to it); coarser footprints belong to the coverage pyramid (water-rivers-0005).
    /// Water fraction of the footprint: the box-filter sum, clamped, and no less than the
    /// capsule union where the footprint is small against the channel. Segment boxes leave
    /// thin wedges on the outer side of every bend (seen as seams in the live engine); round
    /// joints close them. The capsule term fades out between f = hw and f = 2 hw, so wide
    /// footprints keep the exact area of the box sum. Mirrors `river_coverage` in Slang.
    pub fn coverage_plane(&self, e: f64, n: f64, footprint_m: f64) -> f32 {
        self.coverage_plane_fp(e, n, Footprint::iso(footprint_m))
    }

    /// As [`Rivers::coverage_plane`] for an elliptic footprint (water-rivers-0009); axes are
    /// clamped to [1 mm, `max_footprint_m`], minor <= major. Mirrors `river_coverage_fp`.
    pub fn coverage_plane_fp(&self, e: f64, n: f64, fp: Footprint) -> f32 {
        let Some((c, r)) = self.cell(e, n) else {
            return 0.0;
        };
        let major = fp.major.clamp(1e-3, self.max_footprint_m());
        let fp = Footprint {
            major,
            minor: fp.minor.clamp(1e-3, major),
            ..fp
        };
        let (mut sum, mut cap) = (0.0f64, 0.0f64);
        for &i in self.items(c, r) {
            let s = &self.segments[i as usize];
            sum += segment_coverage_fp(s, e, n, fp);
            cap = cap.max(capsule_coverage_fp(s, e, n, fp));
        }
        sum.min(1.0).max(cap) as f32
    }

    pub fn coverage(&self, p: DVec3, footprint_m: f64) -> f32 {
        let (e, n) = self.plane(p);
        self.coverage_plane(e, n, footprint_m)
    }

    /// Unclamped coverage sum (for the area identity test).
    pub fn coverage_sum(&self, e: f64, n: f64, footprint_m: f64) -> f64 {
        let Some((c, r)) = self.cell(e, n) else {
            return 0.0;
        };
        let f = footprint_m.clamp(1e-3, self.max_footprint_m());
        let mut sum = 0.0;
        for &i in self.items(c, r) {
            sum += segment_coverage(&self.segments[i as usize], e, n, f);
        }
        sum
    }

    /// Largest footprint the cell lists answer completely: a box of side f aligned with a
    /// segment reaches f / sqrt(2) from its centre, and cells hold segments within half width + pad.
    pub fn max_footprint_m(&self) -> f64 {
        self.pad_m * std::f64::consts::SQRT_2
    }

    pub fn mouths(&self) -> &[Mouth] {
        &self.mouths
    }
}

struct SegGeom {
    e0: f64,
    n0: f64,
    dx: f64,
    dy: f64,
    len: f64,
}

impl SegGeom {
    fn new(s: &SegmentGpu) -> Self {
        let (e0, n0) = (s.a[0] as f64, s.a[1] as f64);
        let (ex, ey) = (s.a[2] as f64 - e0, s.a[3] as f64 - n0);
        let len = (ex * ex + ey * ey).sqrt().max(1e-6);
        SegGeom {
            e0,
            n0,
            dx: ex / len,
            dy: ey / len,
            len,
        }
    }
    /// (along, across, t): along the segment from its start, across (left positive), t = clamped along / len.
    fn local(&self, e: f64, n: f64) -> (f64, f64, f64) {
        let (re, rn) = (e - self.e0, n - self.n0);
        let along = re * self.dx + rn * self.dy;
        let across = -re * self.dy + rn * self.dx;
        (along, across, (along / self.len).clamp(0.0, 1.0))
    }
}

/// A pixel's ground footprint (water-rivers-0009): an ellipse with axis `major` along the
/// unit vector `dir` (river plane) and `minor` across it. Each segment sees the box of its
/// extents along and across the segment, so the unclamped coverage sum still integrates to
/// the wetted area exactly. Mirrors `RiverFootprint` in Slang.
#[derive(Clone, Copy, Debug)]
pub struct Footprint {
    pub dir: [f64; 2],
    pub major: f64,
    pub minor: f64,
}

impl Footprint {
    pub fn iso(f: f64) -> Self {
        Self {
            dir: [1.0, 0.0],
            major: f,
            minor: f,
        }
    }

    /// Extents (along, across) in the frame of unit direction (tx, ty).
    pub fn extents(&self, tx: f64, ty: f64) -> (f64, f64) {
        let c = tx * self.dir[0] + ty * self.dir[1];
        let c2 = c * c;
        let s2 = (1.0 - c2).max(0.0);
        let (m2, n2) = (self.major * self.major, self.minor * self.minor);
        ((m2 * c2 + n2 * s2).sqrt(), (m2 * s2 + n2 * c2).sqrt())
    }
}

/// [`segment_coverage`] for an elliptic footprint. Mirrors `river_segment_coverage_fp`.
pub fn segment_coverage_fp(s: &SegmentGpu, e: f64, n: f64, fp: Footprint) -> f64 {
    let g = SegGeom::new(s);
    let (along, across, _) = g.local(e, n);
    let hw = s.b[2] as f64;
    let (ea, ec) = fp.extents(g.dx, g.dy);
    let ov_a = ((along + 0.5 * ea).min(g.len) - (along - 0.5 * ea).max(0.0)).max(0.0);
    let ov_c = ((across + 0.5 * ec).min(hw) - (across - 0.5 * ec).max(-hw)).max(0.0);
    ov_a * ov_c / (ea * ec)
}

/// [`capsule_coverage`] with the footprint's extent across the segment. Mirrors
/// `river_capsule_coverage_fp`.
pub fn capsule_coverage_fp(s: &SegmentGpu, e: f64, n: f64, fp: Footprint) -> f64 {
    let g = SegGeom::new(s);
    let (_, ec) = fp.extents(g.dx, g.dy);
    capsule_coverage(s, e, n, ec)
}

/// Overlap of a box of side f centred at (e, n), aligned with the segment, with the segment's
/// rectangle [0, len] x [-hw, hw], divided by f^2. Mirrors `river_segment_coverage` in
/// shaders/river_surface.slang.
pub fn segment_coverage(s: &SegmentGpu, e: f64, n: f64, f: f64) -> f64 {
    let g = SegGeom::new(s);
    let (along, across, _) = g.local(e, n);
    let hw = s.b[2] as f64;
    let h = 0.5 * f;
    let ov_a = ((along + h).min(g.len) - (along - h).max(0.0)).max(0.0);
    let ov_c = ((across + h).min(hw) - (across - h).max(-hw)).max(0.0);
    ov_a * ov_c / (f * f)
}

/// Smoothed inside-ness of the segment's capsule (radius hw), weighted to vanish for
/// footprints wider than 2 hw. Mirrors `river_capsule_coverage` in Slang.
pub fn capsule_coverage(s: &SegmentGpu, e: f64, n: f64, f: f64) -> f64 {
    let g = SegGeom::new(s);
    let (along, across, _) = g.local(e, n);
    let hw = s.b[2] as f64;
    let ac = along.clamp(0.0, g.len);
    let dist = ((along - ac).powi(2) + across * across).sqrt();
    let inside = ((hw - dist) / f + 0.5).clamp(0.0, 1.0);
    inside * (2.0 * hw / f - 1.0).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(e0: f32, n0: f32, e1: f32, n1: f32, hw: f32) -> SegmentGpu {
        SegmentGpu {
            a: [e0, n0, e1, n1],
            b: [100.0, 99.0, hw, 0.5],
            c: [1.0, 0.4, f32::from_bits(0), 0.01],
            d: [0.0, f32::from_bits(2), f32::from_bits(0), 0.0],
        }
    }

    #[test]
    fn coverage_integrates_to_area() {
        // Riemann sum of one segment's coverage over a fine grid equals length x width.
        let s = seg(3.0, -2.0, 43.0, 28.0, 4.0); // length 50 m, width 8 m -> 400 m2
        for f in [0.5, 3.0, 17.0, 60.0] {
            let step = 0.25;
            let mut acc = 0.0;
            let mut y = -80.0;
            while y < 110.0 {
                let mut x = -80.0;
                while x < 130.0 {
                    acc += segment_coverage(&s, x + 0.5 * step, y + 0.5 * step, f) * step * step;
                    x += step;
                }
                y += step;
            }
            assert!((acc / 400.0 - 1.0).abs() < 2e-3, "footprint {f}: {acc}");
        }
    }

    #[test]
    fn elliptic_footprint_integrates_to_area() {
        // The extents box keeps the area identity for any footprint orientation.
        let s = seg(3.0, -2.0, 43.0, 28.0, 4.0); // 400 m2
        for (major, minor, ang) in [(20.0f64, 2.0, 0.3f64), (40.0, 1.0, 1.4), (6.0, 6.0, 0.0)] {
            let fp = Footprint {
                dir: [ang.cos(), ang.sin()],
                major,
                minor,
            };
            let step = 0.25;
            let mut acc = 0.0;
            let mut y = -80.0;
            while y < 110.0 {
                let mut x = -80.0;
                while x < 130.0 {
                    acc +=
                        segment_coverage_fp(&s, x + 0.5 * step, y + 0.5 * step, fp) * step * step;
                    x += step;
                }
                y += step;
            }
            assert!((acc - 400.0).abs() < 0.5, "{major} x {minor}: {acc}");
        }
        // isotropic equals the square box
        let f = Footprint::iso(3.0);
        assert!(
            (segment_coverage_fp(&s, 20.0, 10.0, f) - segment_coverage(&s, 20.0, 10.0, 3.0)).abs()
                < 1e-12
        );
    }

    #[test]
    fn capsule_closes_bend_wedge() {
        // Two 10 m segments turning 20 degrees: on the outer side of the joint the boxes
        // leave a wedge; the capsule term fills it at fine footprints, not at wide ones.
        let a = seg(0.0, 0.0, 10.0, 0.0, 4.0);
        let (c, s) = (20f32.to_radians().cos(), 20f32.to_radians().sin());
        let b = seg(10.0, 0.0, 10.0 + 10.0 * c, 10.0 * s, 4.0);
        let (e, n) = (10.4, -3.5); // outer side, just past the joint
        let boxes = segment_coverage(&a, e, n, 0.1) + segment_coverage(&b, e, n, 0.1);
        assert!(boxes < 0.5, "wedge expected, boxes {boxes}");
        let cap = capsule_coverage(&a, e, n, 0.1).max(capsule_coverage(&b, e, n, 0.1));
        assert!(cap > 0.99, "capsule {cap}");
        assert_eq!(capsule_coverage(&a, 5.0, 0.0, 8.0), 0.0); // f >= 2 hw: box sum only
    }

    #[test]
    fn coverage_fine_is_indicator() {
        let s = seg(0.0, 0.0, 10.0, 0.0, 2.0);
        assert!((segment_coverage(&s, 5.0, 1.0, 0.01) - 1.0).abs() < 1e-9);
        assert_eq!(segment_coverage(&s, 5.0, 2.5, 0.01), 0.0);
        assert!((segment_coverage(&s, 5.0, 2.0, 1.0) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn velocity_profile_holds_discharge() {
        // integral over x of 1.5 d (1 - x^2) x v (local d / d)^(2/3) / norm = 2 d v
        let n = 4000;
        let norm = profile_norm();
        assert!((norm - PROFILE_NORM).abs() < 1e-5, "{norm}");
        let q: f64 = (0..n)
            .map(|i| {
                let x: f64 = -1.0 + (i as f64 + 0.5) * 2.0 / n as f64;
                let ld = 1.5 * (1.0 - x * x);
                ld * ld.powf(2.0 / 3.0) / norm * 2.0 / n as f64
            })
            .sum();
        assert!((q - 2.0).abs() < 1e-3, "{q}");
    }

    /// A copy that stopped early must not draw as dry reaches.
    #[test]
    fn a_bake_that_was_cut_short_does_not_open() {
        let dir = std::env::temp_dir().join(format!("stw-rivers-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let json = format!(
            r#"{{"format":"{FORMAT}","anchor_lat":40.0,"anchor_lon":-111.0,"cell_m":64.0,"pad_m":32.0,
            "grid":{{"cols":1,"rows":1,"e0":0.0,"n0":0.0}},"segments":2,"cell_items":2,"reaches":[],"mouths":[]}}"#
        );
        std::fs::write(dir.join("rivers.json"), json).unwrap();
        let words = |name: &str, w: &[u32]| std::fs::write(dir.join(name), bytemuck::cast_slice(w)).unwrap();
        words("cell_start.u32", &[0, 2]);
        words("cell_items.u32", &[0, 1]);
        words("segments.f32", &[0; 32]);
        assert_eq!(Rivers::open(&dir).err(), None);
        words("segments.f32", &[0; 16]);
        assert!(Rivers::open(&dir).err().is_some_and(|e| e.contains("segments.f32")));
        words("segments.f32", &[0; 32]);
        words("cell_items.u32", &[0]);
        assert!(Rivers::open(&dir).err().is_some_and(|e| e.contains("cell_items.u32")));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn product() -> Option<Rivers> {
        let d = default_dir();
        if !d.join("rivers.json").is_file() {
            eprintln!("skipped: no product at {}", d.display());
            return None;
        }
        Some(Rivers::open(&d).expect("open product"))
    }

    #[test]
    fn product_checkpoints_and_queries() {
        let Some(r) = product() else { return };
        let j: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(default_dir().join("rivers.json")).unwrap(),
        )
        .unwrap();
        // the plane in Rust (planet-shape) matches the baker (numpy) to a millimetre
        for c in j["checkpoints"].as_array().unwrap() {
            let (e, n) = r.plane_geodetic(
                c["lat"].as_f64().unwrap(),
                c["lon"].as_f64().unwrap(),
                c["h"].as_f64().unwrap(),
            );
            assert!(
                (e - c["e"].as_f64().unwrap()).abs() < 1e-3
                    && (n - c["n"].as_f64().unwrap()).abs() < 1e-3,
                "{c}"
            );
        }
        // every segment midpoint is in water, on its own reach or a joining one, at its surface height
        let mut tested = 0;
        for (i, s) in r.segments.iter().enumerate().step_by(97) {
            let (e, n) = (
                0.5 * (s.a[0] + s.a[2]) as f64,
                0.5 * (s.a[1] + s.a[3]) as f64,
            );
            let c = r
                .channel_at_plane(e, n)
                .unwrap_or_else(|| panic!("segment {i}: midpoint not in water"));
            assert!(
                r.distance_to_water_plane(e, n, 100.0)
                    <= -0.99 * c.half_width_m.min(s.half_width()) + 1e-3
            );
            if c.segment as usize == i {
                assert!((c.surface_h - 0.5 * (s.b[0] + s.b[1]) as f64).abs() < 1e-3);
                // f32 plane coordinates: about 2 mm steps at 30 km from the anchor
                assert!(
                    c.depth_m > 0.0 && c.across.abs() * c.half_width_m < 5e-3,
                    "{c:?} {s:?}"
                );
            }
            // a point 3 widths to the side of an isolated segment is dry and its distance is about 3 - 1 half widths
            tested += 1;
        }
        assert!(tested > 100);
        // distance grows away from a channel and agrees with the coverage being zero there
        let s = r.segments[r.segments.len() / 2];
        let g = SegGeom::new(&s);
        let (e, n) = (
            0.5 * (s.a[0] + s.a[2]) as f64,
            0.5 * (s.a[1] + s.a[3]) as f64,
        );
        let mut last = f32::MIN;
        for k in 1..6 {
            let off = s.half_width() as f64 + k as f64 * 2.0;
            let d = r.distance_to_water_plane(e - g.dy * off, n + g.dx * off, 500.0);
            assert!(
                d > 0.0 && d <= (off - s.half_width() as f64) as f32 + 1e-3,
                "k {k}: {d}"
            );
            assert!(d >= last - 1e-3);
            last = d;
        }
        // mouths: the Jordan reaches the Great Salt Lake (body 1)
        assert!(
            r.mouths().iter().any(|m| m.body == 1 && m.q_m3s > 20.0),
            "{:?}",
            r.mouths()
        );
    }

    #[test]
    fn product_coverage_area_identity() {
        // Acceptance: the coverage of a reach summed over coarse footprints equals its wetted
        // area within 1%, and the cell lists are complete (cell query = brute force).
        let Some(r) = product() else { return };
        let f = 16.0;
        let mut checked = 0;
        for reach in (0..r.reaches.len() as u32).step_by(211) {
            let segs: Vec<&SegmentGpu> = r.segments.iter().filter(|s| s.reach() == reach).collect();
            if segs.is_empty() {
                continue;
            }
            let area: f64 = segs
                .iter()
                .map(|s| SegGeom::new(s).len * 2.0 * s.b[2] as f64)
                .sum();
            let pad = 2.0 * f;
            let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
            for s in &segs {
                for (x, y) in [(s.a[0], s.a[1]), (s.a[2], s.a[3])] {
                    x0 = x0.min(x as f64 - pad);
                    y0 = y0.min(y as f64 - pad);
                    x1 = x1.max(x as f64 + pad);
                    y1 = y1.max(y as f64 + pad);
                }
            }
            // integral of the footprint-f coverage field (pixels sample it at their centres; a
            // grid at spacing f aliases against rotated segments by a few % per short reach)
            let st = f / 4.0;
            let mut acc = 0.0;
            let mut y = y0;
            while y < y1 {
                let mut x = x0;
                while x < x1 {
                    acc += segs
                        .iter()
                        .map(|s| segment_coverage(s, x + 0.5 * st, y + 0.5 * st, f))
                        .sum::<f64>()
                        * st
                        * st;
                    x += st;
                }
                y += st;
            }
            assert!(
                (acc / area - 1.0).abs() < 0.01,
                "reach {reach}: coverage {acc} vs area {area}"
            );
            checked += 1;
        }
        assert!(checked > 10);
        // cell lists complete: at points around segments, the cell query equals the sum over all segments
        for (i, s) in r.segments.iter().enumerate().step_by(1009) {
            for (de, dn) in [(0.0, 0.0), (3.0, -2.0), (-9.0, 7.0), (20.0, 20.0)] {
                let (e, n) = (s.a[0] as f64 + de, s.a[1] as f64 + dn);
                for fp in [0.5, 16.0, r.max_footprint_m()] {
                    let brute: f64 = r
                        .segments
                        .iter()
                        .map(|t| segment_coverage(t, e, n, fp))
                        .sum();
                    let cell = r.coverage_sum(e, n, fp);
                    assert!(
                        (brute - cell).abs() < 1e-9,
                        "segment {i} offset ({de}, {dn}) footprint {fp}: {cell} vs {brute}"
                    );
                }
            }
        }
    }
}
