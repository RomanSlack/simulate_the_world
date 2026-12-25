//! Baked density clipmap around the camera (clouds-0010; shaders `clipmap.slang` and
//! `bake.slang`). The march's per-sample density (3 layers, up to 8 noise octaves, about 10x
//! spike S9's cost) is evaluated once per texel into a camera-centred clipmap and refreshed
//! incrementally; the march then reads 1 to 2 filtered fetches per sample.
//!
//! * **Geometry.** `LEVELS` levels with horizontal voxel `v_L = v_0 2^L` (25 m to 3.2 km by
//!   default). Horizontal axes are gnomonic coordinates on the tangent plane of a frame anchor
//!   (`R0 (P.e) / (P.a)`), so a texel column is a vertical column of the cloud field and the
//!   level box follows the ground under the camera, not a cube in space. Vertical axis: height
//!   above the ellipsoid, 32 slices. Each level only needs the heights where its region has
//!   cloud ([`CellRange`]: lowest base and highest top of the snapshot cells under the box), so
//!   `dz_L = v_L 2^-k` is the finest power-of-two fraction of `v_L` whose slices span that
//!   range, and a level that cannot span it (fine levels) sits at the camera height clamped
//!   into the range: from above a deck the fine levels lie on the cloud tops, inside a cloud
//!   they are centred on the camera. Points of a box outside its range are clear air (zero).
//!   Each level is 256 x 256 x 32, toroidal on all axes.
//! * **Storage.** The 32 slices are packed 4 per `Rgba16Float` texel: one `Texture2DArray`
//!   of 256 x 256 x (8 levels x 8 groups), 33.6 MB. `Rgba16Float` is a core storage format, so
//!   the bake writes it directly (no staging copies, no optional device feature).
//! * **Updates.** Per frame, in priority order and within `max_texels_per_frame`: the new slabs
//!   of every valid level whose box moved (coarse first), chunks of full bakes (a level is
//!   invalid until its full bake finishes; the march then uses a coarser level or the direct
//!   density), and rows refreshed for advection (level L fully every `refresh_frames x 2^L`
//!   frames: the wind moves the field by at most a fifth of a voxel between refreshes).
//! * **Which levels exist.** A level is baked only when its voxel is at least half the
//!   smallest footprint the camera can see in the shell, so from orbit only the coarse levels
//!   run, and the finer ones are baked as the camera descends.
//! * **Determinism.** Baked texels are a pure function of (position, time of the bake); the
//!   schedule is a pure function of the camera sequence. Like the temporal history it is
//!   rendering state, reset with the history.

use glam::DVec3;
use stw_planet_shape::ellipsoid::WGS84;
use stw_render_core::GpuContext;

use crate::field::CloudField;
use crate::snapshot::{GRID_DEG, NLAT, NLON, Snapshot};

/// Horizontal texels per level side.
pub const N: i64 = 256;
/// Vertical slices per level (4 per texel).
pub const NZ: i64 = 32;
/// Texel groups (array layers) per level.
pub const GROUPS: i64 = NZ / 4;
pub const LEVELS: usize = 8;
/// Gnomonic radius (m).
pub const R0: f64 = 6_371_000.0;
pub const MAX_JOBS: usize = 96;
const JOB_WORDS: usize = 12;
const HEADER_WORDS: usize = 4;
pub const TEXTURE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Usable half extent, in voxels: one voxel inside the box edge (the bilinear needs both
/// neighbours inside the box).
const USABLE_H: f64 = 127.0;
const USABLE_Z: f64 = 15.0;

#[derive(Clone, Copy, Debug)]
pub struct ClipSettings {
    pub enabled: bool,
    /// Levels used (at most `LEVELS`).
    pub levels: u32,
    /// Voxel of level 0 (m).
    pub v0_m: f64,
    /// Bake budget per frame (texels; a texel is one density evaluation).
    pub max_texels_per_frame: u64,
    /// Full refresh period of level 0 (frames); level L refreshes every `refresh_frames x 2^L`.
    pub refresh_frames: u32,
    /// Distance of the camera's nadir from the frame anchor that triggers a new anchor (and a
    /// full bake of every level).
    pub reanchor_m: f64,
    /// Bake footprint in units of the level voxel.
    pub bake_fp_scale: f64,
    /// Fraction of a level box where the blend into the next level starts.
    pub blend_start: f32,
    /// Camera height above which the clipmap is off (every sample direct).
    pub max_height_m: f64,
    /// A sample uses the clipmap only if the level holding it is at most this many levels
    /// coarser than its footprint level (else the direct density): the quality knob.
    pub max_coarsening: f32,
    /// Levels up to this one are always fine enough (v_0 2^fine_level, 50 m by default: the
    /// density's finest octave is 200 m).
    pub fine_level: u32,
    /// Refresh only the slices that can hold cloud (`STW_CLIP_TRIM=0`: all 32). The others are
    /// clear by the level's cloud range, and the march never reads them.
    pub trim_refresh: bool,
}

impl Default for ClipSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            levels: LEVELS as u32,
            v0_m: 25.0,
            max_texels_per_frame: 1 << 20,
            refresh_frames: 32,
            reanchor_m: 1_500_000.0,
            bake_fp_scale: 1.0,
            blend_start: 0.8,
            max_height_m: 3_000_000.0,
            max_coarsening: 2.0,
            fine_level: 1,
            trim_refresh: std::env::var("STW_CLIP_TRIM").map_or(true, |v| v != "0"),
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ClipLevelGpu {
    pub bx: [f32; 4],
    pub ext: [f32; 4],
    pub org: [f32; 4],
    pub bake: [f32; 4],
    pub zr: [f32; 4],
}

/// Per snapshot cell, the lowest base and highest top any cloud layer can reach there through
/// the bilinear column lookup (a cloudy cell's layer reaches as far as its neighbours' base and
/// top of that layer), +inf / -inf where no layer is cloudy nearby.
#[derive(Clone, Debug)]
pub struct CellRange {
    lo: Vec<f32>,
    hi: Vec<f32>,
}

impl CellRange {
    pub fn from_snapshot(s: &Snapshot) -> CellRange {
        let n = NLAT * NLON;
        let mut lo = vec![f32::INFINITY; n];
        let mut hi = vec![f32::NEG_INFINITY; n];
        for g in &s.layers {
            for i in 0..NLAT {
                for j in 0..NLON {
                    let k = i * NLON + j;
                    let cloudy = (g.cover[k] > 0.0 || g.cover_lod0[k] > 0.0) && g.water_path_g_m2[k] > 0.0;
                    if !cloudy {
                        continue;
                    }
                    // every quad this cell is a corner of interpolates the 3 x 3 block's base and top
                    for di in -1i64..=1 {
                        let ii = (i as i64 + di).clamp(0, NLAT as i64 - 1) as usize;
                        for dj in -1i64..=1 {
                            let jj = (j as i64 + dj).rem_euclid(NLON as i64) as usize;
                            let q = ii * NLON + jj;
                            lo[k] = lo[k].min(g.base_m[q]);
                            hi[k] = hi[k].max(g.top_m[q]);
                        }
                    }
                }
            }
        }
        CellRange { lo, hi }
    }

    /// The same range in every cell (tests).
    pub fn uniform(lo: f32, hi: f32) -> CellRange {
        CellRange { lo: vec![lo; NLAT * NLON], hi: vec![hi; NLAT * NLON] }
    }

    /// (lowest base, highest top) of one cell; None where it is clear.
    pub fn cell(&self, i: usize, j: usize) -> Option<(f32, f32)> {
        let k = i * NLON + j;
        (self.hi[k] > self.lo[k]).then_some((self.lo[k], self.hi[k]))
    }

    /// (lowest base, highest top) over the cells within `radius_m` (plus one cell) of the
    /// point at geodetic (lat, lon) (rad), with a 20 m margin; None where it is clear.
    pub fn query(&self, lat: f64, lon: f64, radius_m: f64) -> Option<(f64, f64)> {
        const M_PER_DEG: f64 = 111_000.0;
        let (lat_d, lon_d) = (lat.to_degrees(), lon.to_degrees());
        let dlat = radius_m / M_PER_DEG + GRID_DEG;
        let i0 = ((90.0 - lat_d - dlat) / GRID_DEG).floor().max(0.0) as usize;
        let i1 = (((90.0 - lat_d + dlat) / GRID_DEG).ceil().max(0.0) as usize).min(NLAT - 1);
        let near_pole = lat_d.abs() + dlat >= 89.0;
        let coslat = (lat_d.abs() + dlat).min(89.0).to_radians().cos();
        let dlon = radius_m / (M_PER_DEG * coslat) + GRID_DEG;
        let (j0, nj) = if near_pole || dlon >= 180.0 {
            (0i64, NLON as i64)
        } else {
            let a = ((lon_d - dlon) / GRID_DEG).floor() as i64;
            let b = ((lon_d + dlon) / GRID_DEG).ceil() as i64;
            (a, (b - a + 1).min(NLON as i64))
        };
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for i in i0..=i1 {
            let row_lo = &self.lo[i * NLON..(i + 1) * NLON];
            let row_hi = &self.hi[i * NLON..(i + 1) * NLON];
            for jj in j0..j0 + nj {
                let j = jj.rem_euclid(NLON as i64) as usize;
                lo = lo.min(row_lo[j]);
                hi = hi.max(row_hi[j]);
            }
        }
        (hi > lo).then_some((lo as f64 - 20.0, hi as f64 + 20.0))
    }
}

/// GPU layout of `ClipFrame` (clipmap.slang).
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ClipFrameGpu {
    pub ga: [f32; 4],
    pub ge: [f32; 4],
    pub gn: [f32; 4],
    pub misc: [f32; 4],
    pub shell: [f32; 4],
    pub qual: [f32; 4],
    pub levels: [ClipLevelGpu; LEVELS],
}

#[derive(Clone, Copy, Debug, Default)]
struct Level {
    enabled: bool,
    /// Box of the baked content when valid: first column x, y and first group.
    origin: Option<[i64; 3]>,
    /// Full bake in progress: target box and rows (x columns) done.
    pending: Option<([i64; 3], i64)>,
    refresh_row: i64,
    refresh_acc: f64,
    /// Slice height the content was baked with (0: not chosen yet).
    dz: f64,
    /// Trimmed refresh: the cloudy groups [first, end) now, those that may still hold cloud, and
    /// the rows left until every column was written since the cloudy groups last changed.
    cloudy: (i64, i64),
    kept: (i64, i64),
    kept_rows: i64,
}

impl Level {
    /// First group and count to refresh in the box from `og`: the cloudy ones, and for one full
    /// cycle after a change also those that were, so that no slice keeps old cloud.
    fn refresh_groups(&mut self, og: i64, (g0, ng): (i64, i64)) -> (i64, i64) {
        let now = (g0, g0 + ng);
        if now != self.cloudy {
            self.cloudy = now;
            self.kept_rows = N;
        } else if self.kept_rows <= 0 {
            self.kept = now;
        }
        self.kept = match self.kept {
            k if k.0 >= k.1 => now,
            k if now.0 >= now.1 => k,
            k => (k.0.min(now.0), k.1.max(now.1)),
        };
        let first = self.kept.0.clamp(og, og + GROUPS);
        (first, self.kept.1.clamp(first, og + GROUPS) - first)
    }
}

/// A box of texel columns to bake, in world units of one level (columns and groups).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Job {
    pub level: usize,
    pub x0: i64,
    pub nx: i64,
    pub y0: i64,
    pub ny: i64,
    pub g0: i64,
    pub ng: i64,
}

impl Job {
    pub fn texels(&self) -> u64 {
        (self.nx * self.ny * self.ng * 4) as u64
    }
}

/// What the last `plan` did (logs and tests).
#[derive(Clone, Copy, Debug, Default)]
pub struct BakeStats {
    pub texels: u64,
    pub jobs: usize,
    /// Bit L: level L valid after this frame's bake.
    pub valid_mask: u32,
    /// Bit L: level L enabled (baked or baking).
    pub enabled_mask: u32,
    pub reanchored: bool,
}

#[derive(Clone, Copy, Debug)]
struct Frame {
    a: DVec3,
    e: DVec3,
    n: DVec3,
}

impl Frame {
    fn at(dir: DVec3) -> Frame {
        let a = dir.normalize();
        let ref_axis = if a.z.abs() > 0.999 { DVec3::X } else { DVec3::Z };
        let e = ref_axis.cross(a).normalize();
        let n = a.cross(e);
        Frame { a, e, n }
    }
}

fn floor_div(a: i64, b: i64) -> i64 {
    a.div_euclid(b)
}

fn ceil_div(a: i64, b: i64) -> i64 {
    -((-a).div_euclid(b))
}

/// First group and count of the box's groups (from `og`) that reach into the level's cloud range:
/// the complement of bake.slang's "wholly outside the range" test. Count 0 where it is clear.
fn cloudy_groups(og: i64, g: &Geo) -> (i64, i64) {
    let (zb, zt) = g.range;
    if zb > zt {
        return (og, 0);
    }
    let inside = |k: &i64| ((4 * k + 4) as f64) * g.dz >= zb - g.dz && (4 * k) as f64 * g.dz <= zt + g.dz;
    let mut ks = (og..og + GROUPS).filter(inside);
    let Some(first) = ks.next() else { return (og, 0) };
    (first, ks.next_back().unwrap_or(first) - first + 1)
}

/// CPU state of the clipmap: frame anchor, level boxes, the bake schedule.
#[derive(Clone, Debug)]
pub struct ClipPlanner {
    frame: Option<Frame>,
    levels: [Level; LEVELS],
    pub stats: BakeStats,
}

/// Per-level geometry for a frame.
#[derive(Clone, Copy, Debug)]
struct Geo {
    v: f64,
    dz: f64,
    cx: i64,
    cy: i64,
    desired: [i64; 3],
    /// The box spans the level's cloud range.
    covers_range: bool,
    /// The level's cloud range (lowest base, highest top; empty: lo > hi).
    range: (f64, f64),
}

impl Default for ClipPlanner {
    fn default() -> Self {
        Self::new()
    }
}

impl ClipPlanner {
    pub fn new() -> ClipPlanner {
        ClipPlanner { frame: None, levels: [Level::default(); LEVELS], stats: BakeStats::default() }
    }

    /// Forgets everything (history reset): the next plan re-anchors and bakes from scratch.
    pub fn reset(&mut self) {
        *self = ClipPlanner::new();
    }

    /// Level geometry. `range`: the level's cloud range; `dz_prev`: the slice height of its
    /// content (kept while the range still fits it, so a small range change does not rebake).
    fn geo(s: &ClipSettings, l: usize, xy: (f64, f64), h_cam: f64, range: Option<(f64, f64)>, dz_prev: f64) -> Geo {
        let v = s.v0_m * (1u64 << l) as f64;
        let cx = (xy.0 / v).floor() as i64;
        let cy = (xy.1 / v).floor() as i64;
        let Some((zb, zt)) = range else {
            // clear region: every point of the box is zero (empty range); placeholder box
            let dz = if dz_prev > 0.0 { dz_prev } else { v };
            let og = floor_div((h_cam / dz).floor() as i64, 4) - GROUPS / 2;
            return Geo { v, dz, cx, cy, desired: [cx - N / 2, cy - N / 2, og], covers_range: true, range: (1.0, -1.0) };
        };
        // finest dz = v 2^-k (k >= 0, dz >= v / 16) whose usable slices span the range
        let span = zt - zb;
        let fit = |dz: f64| span <= 28.0 * dz;
        let mut dz = v;
        while dz > v / 16.0 && fit(dz / 2.0) {
            dz /= 2.0;
        }
        // hysteresis: keep the previous dz while it still fits (or is v) and is at most 4x coarser
        if dz_prev > 0.0 && dz_prev <= v && dz_prev >= dz && (fit(dz_prev) || dz_prev == v) && dz_prev <= 4.0 * dz {
            dz = dz_prev;
        }
        let kb = (zb / dz).floor() as i64 - 1;
        let kt = (zt / dz).ceil() as i64 + 1;
        let gb = floor_div(kb, 4);
        let gt = ceil_div(kt, 4);
        let og = if gt - gb <= GROUPS {
            gb
        } else {
            let gc = floor_div((h_cam / dz).floor() as i64, 4);
            (gc - GROUPS / 2).clamp(gb, gt - GROUPS)
        };
        let covers_range = ((4 * og) as f64 + 0.5) * dz <= zb && ((4 * og + NZ) as f64 - 0.5) * dz >= zt;
        Geo { v, dz, cx, cy, desired: [cx - N / 2, cy - N / 2, og], covers_range, range: (zb, zt) }
    }

    /// Plans this frame's bake and returns the jobs and the uniform. `cam`: camera ECEF (m);
    /// `h_cam`: its height above the ellipsoid; `pixel_angle`: march-resolution pixel angle
    /// (rad); `shell`: (lowest base, highest top) of the cloud field (m); `cells`: per-cell
    /// cloud ranges of the snapshot.
    pub fn plan(&mut self, s: &ClipSettings, cam: DVec3, h_cam: f64, pixel_angle: f64, shell: (f64, f64), cells: &CellRange) -> (Vec<Job>, ClipFrameGpu) {
        let nlev = (s.levels as usize).min(LEVELS);
        let mut stats = BakeStats::default();
        let off = !s.enabled || nlev == 0 || h_cam > s.max_height_m;
        if off {
            if self.frame.is_some() {
                self.reset();
            }
            self.stats = stats;
            return (Vec::new(), self.uniform(s, cam, h_cam, shell, nlev, &[], true));
        }
        let up = cam.normalize();
        let need_anchor = match &self.frame {
            None => true,
            Some(f) => f.a.dot(up).clamp(-1.0, 1.0).acos() * R0 > s.reanchor_m,
        };
        if need_anchor {
            self.levels = [Level::default(); LEVELS];
            self.frame = Some(Frame::at(up));
            stats.reanchored = true;
        }
        let f = self.frame.unwrap();
        let ca = cam.dot(f.a);
        let xy = (R0 * cam.dot(f.e) / ca, R0 * cam.dot(f.n) / ca);
        let (lat, lon, _) = WGS84.ecef_to_geodetic(cam);
        let geos: Vec<Geo> = (0..nlev)
            .map(|l| {
                let v = s.v0_m * (1u64 << l) as f64;
                // the box's corners are within sqrt(2) x 128 v (gnomonic distances only stretch)
                let range = cells.query(lat, lon, 1.5 * 128.0 * v);
                let g = Self::geo(s, l, xy, h_cam, range, self.levels[l].dz);
                if g.dz != self.levels[l].dz {
                    let lv = &mut self.levels[l];
                    lv.origin = None;
                    lv.pending = None;
                    lv.dz = g.dz;
                }
                g
            })
            .collect();

        // Levels worth baking: voxel at least half the smallest footprint the camera can see
        // in the shell (hysteresis: kept down to a quarter).
        let fp_min = (h_cam - shell.1).max(0.0) * pixel_angle;
        for (l, g) in geos.iter().enumerate() {
            let lv = &mut self.levels[l];
            let keep = if lv.enabled { g.v >= 0.25 * fp_min } else { g.v >= 0.5 * fp_min };
            if !keep {
                *lv = Level { dz: lv.dz, ..Level::default() };
            }
            lv.enabled = keep;
        }

        let mut budget = s.max_texels_per_frame;
        let mut jobs: Vec<Job> = Vec::new();
        let push = |jobs: &mut Vec<Job>, budget: &mut u64, j: Job| {
            if j.nx > 0 && j.ny > 0 && j.ng > 0 {
                *budget = budget.saturating_sub(j.texels());
                jobs.push(j);
            }
        };

        // 1. Scroll valid levels (coarse first).
        for l in (0..nlev).rev() {
            let lv = &mut self.levels[l];
            if !lv.enabled {
                continue;
            }
            let Some(o) = lv.origin else { continue };
            let d = geos[l].desired;
            if d == o {
                continue;
            }
            let delta = [d[0] - o[0], d[1] - o[1], d[2] - o[2]];
            let slabs = scroll_jobs(l, o, d);
            let cost: u64 = slabs.iter().map(Job::texels).sum();
            if delta[0].abs() >= N || delta[1].abs() >= N || delta[2].abs() >= GROUPS || cost > budget {
                lv.origin = None;
                lv.pending = Some((d, 0));
                continue;
            }
            for j in slabs {
                push(&mut jobs, &mut budget, j);
            }
            lv.origin = Some(d);
        }

        // 2. Full bakes in chunks of x rows (coarse first); a level becomes valid when done.
        for l in (0..nlev).rev() {
            let lv = &mut self.levels[l];
            if !lv.enabled || lv.origin.is_some() {
                continue;
            }
            let (target, done) = lv.pending.unwrap_or((geos[l].desired, 0));
            let row_cost = (N * GROUPS * 4) as u64;
            let rows = ((budget / row_cost) as i64).min(N - done);
            if rows <= 0 {
                lv.pending = Some((target, done));
                continue;
            }
            push(&mut jobs, &mut budget, Job { level: l, x0: target[0] + done, nx: rows, y0: target[1], ny: N, g0: target[2], ng: GROUPS });
            if done + rows >= N {
                lv.pending = None;
                lv.origin = Some(target);
                lv.refresh_row = 0;
                lv.refresh_acc = 0.0;
                // chunks of earlier frames may hold cloud of an earlier range
                lv.kept = (target[2], target[2] + GROUPS);
                lv.kept_rows = N;
            } else {
                lv.pending = Some((target, done + rows));
            }
        }

        // 3. Refresh rows of valid levels for advection (fine first: they go stale soonest).
        for l in 0..nlev {
            let lv = &mut self.levels[l];
            let Some(o) = lv.origin else { continue };
            let (g0, ng) = if s.trim_refresh { lv.refresh_groups(o[2], cloudy_groups(o[2], &geos[l])) } else { (o[2], GROUPS) };
            if jobs.len() + 2 > MAX_JOBS {
                continue;
            }
            let period = s.refresh_frames.max(1) as f64 * (1u64 << l) as f64;
            lv.refresh_acc += N as f64 / period;
            let row_cost = (N * GROUPS * 4) as u64;
            let want = lv.refresh_acc.floor() as i64;
            let rows = want.min((budget / row_cost) as i64).max(0);
            if rows == 0 {
                continue;
            }
            lv.refresh_acc -= rows as f64;
            // trimmed: the row is a storage column (x mod N), so that a scroll skips none
            let r0 = if s.trim_refresh { (lv.refresh_row - o[0]).rem_euclid(N) } else { lv.refresh_row };
            let first = rows.min(N - r0);
            lv.kept_rows -= rows;
            push(&mut jobs, &mut budget, Job { level: l, x0: o[0] + r0, nx: first, y0: o[1], ny: N, g0, ng });
            if rows > first {
                push(&mut jobs, &mut budget, Job { level: l, x0: o[0], nx: rows - first, y0: o[1], ny: N, g0, ng });
            }
            lv.refresh_row = (lv.refresh_row + rows) % N;
        }
        jobs.truncate(MAX_JOBS);

        for l in 0..nlev {
            let lv = &self.levels[l];
            stats.enabled_mask |= (lv.enabled as u32) << l;
            stats.valid_mask |= (lv.origin.is_some() as u32) << l;
        }
        stats.texels = jobs.iter().map(Job::texels).sum();
        stats.jobs = jobs.len();
        self.stats = stats;
        let u = self.uniform(s, cam, h_cam, shell, nlev, &geos, false);
        (jobs, u)
    }

    #[allow(clippy::too_many_arguments)]
    fn uniform(&self, s: &ClipSettings, cam: DVec3, h_cam: f64, shell: (f64, f64), nlev: usize, geos: &[Geo], off: bool) -> ClipFrameGpu {
        let mut u = ClipFrameGpu {
            ga: [0.0; 4],
            ge: [0.0; 4],
            gn: [0.0; 4],
            misc: [0.0, 0.0, (1.0 / s.v0_m) as f32, s.blend_start],
            shell: [shell.0 as f32, shell.1 as f32, h_cam as f32, 0.0],
            qual: [s.max_coarsening, s.fine_level as f32, 0.0, 0.0],
            levels: [ClipLevelGpu::default(); LEVELS],
        };
        if off {
            return u;
        }
        let f = self.frame.unwrap();
        let ca = cam.dot(f.a);
        let (tx, ty) = (cam.dot(f.e) / ca, cam.dot(f.n) / ca);
        let (xc, yc) = (R0 * tx, R0 * ty);
        u.ga = [f.a.x as f32, f.a.y as f32, f.a.z as f32, R0 as f32];
        u.ge = [f.e.x as f32, f.e.y as f32, f.e.z as f32, ca as f32];
        u.gn = [f.n.x as f32, f.n.y as f32, f.n.z as f32, tx as f32];
        u.misc[0] = ty as f32;
        u.misc[1] = nlev as f32;
        for (l, g) in geos.iter().enumerate() {
            let lv = &self.levels[l];
            let vn = g.v * N as f64;
            let frac = |x: f64| x - x.floor();
            let (o, valid) = match lv.origin {
                Some(o) => (o, 1.0),
                None => (g.desired, 0.0),
            };
            u.levels[l] = ClipLevelGpu {
                bx: [((o[0] + N / 2) as f64 * g.v - xc) as f32, ((o[1] + N / 2) as f64 * g.v - yc) as f32, ((4 * o[2] + NZ / 2) as f64 * g.dz) as f32, valid],
                ext: [(USABLE_H * g.v) as f32, if g.covers_range { 0.0 } else { (USABLE_Z * g.dz) as f32 }, (1.0 / vn) as f32, (1.0 / g.dz) as f32],
                org: [frac(xc / vn) as f32, frac(yc / vn) as f32, (l as i64 * GROUPS) as f32, (s.bake_fp_scale * g.v) as f32],
                bake: [(xc - g.cx as f64 * g.v) as f32, (yc - g.cy as f64 * g.v) as f32, g.dz as f32, g.v as f32],
                zr: [g.range.0 as f32, g.range.1 as f32, 0.0, 0.0],
            };
        }
        u
    }

    /// Shader job words for `jobs` (header plus 12 words per job; header word 2, threads per
    /// dispatch row, is set by the caller), and the total thread count (texels / 4).
    pub fn job_words(&self, s: &ClipSettings, cam: DVec3, jobs: &[Job]) -> (Vec<u32>, u32) {
        let mut w = vec![0u32; HEADER_WORDS + MAX_JOBS * JOB_WORDS];
        let Some(f) = self.frame else { return (w, 0) };
        let ca = cam.dot(f.a);
        let (xc, yc) = (R0 * cam.dot(f.e) / ca, R0 * cam.dot(f.n) / ca);
        let mut prefix = 0u64;
        for (k, j) in jobs.iter().enumerate().take(MAX_JOBS) {
            let v = s.v0_m * (1u64 << j.level) as f64;
            let cx = (xc / v).floor() as i64;
            let cy = (yc / v).floor() as i64;
            let b = HEADER_WORDS + k * JOB_WORDS;
            w[b] = j.level as u32;
            w[b + 1] = j.nx as u32;
            w[b + 2] = j.ny as u32;
            w[b + 3] = j.ng as u32;
            w[b + 4] = ((j.x0 - cx) as i32) as u32;
            w[b + 5] = ((j.y0 - cy) as i32) as u32;
            w[b + 6] = j.x0.rem_euclid(N) as u32;
            w[b + 7] = j.y0.rem_euclid(N) as u32;
            w[b + 8] = (j.g0 as i32) as u32;
            w[b + 9] = prefix as u32;
            prefix += (j.nx * j.ny * j.ng) as u64;
        }
        w[0] = jobs.len().min(MAX_JOBS) as u32;
        w[1] = prefix as u32;
        (w, prefix as u32)
    }
}

/// Slabs of box `d` not inside box `o` (|delta| below the box size on every axis).
fn scroll_jobs(level: usize, o: [i64; 3], d: [i64; 3]) -> Vec<Job> {
    let mut v = Vec::new();
    let new_range = |o: i64, d: i64, n: i64| if d > o { (o + n, d - o) } else { (d, o - d) };
    let inter = |o: i64, d: i64, n: i64| (o.max(d), (o.min(d) + n - o.max(d)).max(0));
    // x slab: new columns, all y and groups of the new box
    if d[0] != o[0] {
        let (x0, nx) = new_range(o[0], d[0], N);
        v.push(Job { level, x0, nx, y0: d[1], ny: N, g0: d[2], ng: GROUPS });
    }
    let (xi, nxi) = inter(o[0], d[0], N);
    if d[1] != o[1] {
        let (y0, ny) = new_range(o[1], d[1], N);
        v.push(Job { level, x0: xi, nx: nxi, y0, ny, g0: d[2], ng: GROUPS });
    }
    let (yi, nyi) = inter(o[1], d[1], N);
    if d[2] != o[2] {
        let (g0, ng) = new_range(o[2], d[2], GROUPS);
        v.push(Job { level, x0: xi, nx: nxi, y0: yi, ny: nyi, g0, ng });
    }
    v
}

/// GPU side: the bake pipeline, its job buffer and the clipmap uniform.
pub struct Clipmap {
    pub planner: ClipPlanner,
    pub uniform: wgpu::Buffer,
    pub jobs: wgpu::Buffer,
    pub sampler: wgpu::Sampler,
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    bind: Option<(u64, wgpu::BindGroup)>,
    /// Columns to bake this frame (0: no dispatch).
    columns: u32,
}

/// The clipmap texture (import it into the graph as `pass::CLIPMAP`).
pub fn create_texture(gpu: &GpuContext) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("clouds.clipmap"),
        size: wgpu::Extent3d { width: N as u32, height: N as u32, depth_or_array_layers: (LEVELS as i64 * GROUPS) as u32 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: TEXTURE_FORMAT,
        usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

/// D2Array view of the clipmap texture.
pub fn array_view(t: &wgpu::Texture) -> wgpu::TextureView {
    t.create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() })
}

pub const VRAM_BYTES: u64 = (N * N * LEVELS as i64 * GROUPS * 8) as u64;

impl Clipmap {
    pub fn new(gpu: &GpuContext, spirv: &[u8]) -> Clipmap {
        let dev = &gpu.device;
        let cs = wgpu::ShaderStages::COMPUTE;
        let mut entries = CloudField::layout_entries(cs);
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: 27,
            visibility: cs,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        });
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: 31,
            visibility: cs,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Storage { read_only: true }, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        });
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: 32,
            visibility: cs,
            ty: wgpu::BindingType::StorageTexture { access: wgpu::StorageTextureAccess::WriteOnly, format: TEXTURE_FORMAT, view_dimension: wgpu::TextureViewDimension::D2Array },
            count: None,
        });
        let layout = dev.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("clouds.bake"), entries: &entries });
        let module = gpu.shader_module("clouds.bake", spirv);
        let pl = dev.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("clouds.bake"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("clouds.bake"),
            layout: Some(&pl),
            module: &module,
            entry_point: Some("bake_main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let uniform = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("clouds.clip_frame"),
            size: std::mem::size_of::<ClipFrameGpu>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let jobs = dev.create_buffer(&wgpu::BufferDescriptor {
            label: Some("clouds.bake_jobs"),
            size: ((HEADER_WORDS + MAX_JOBS * JOB_WORDS) * 4) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = dev.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("clouds.clip_sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Clipmap { planner: ClipPlanner::new(), uniform, jobs, sampler, pipeline, layout, bind: None, columns: 0 }
    }

    /// Plans the frame and uploads the jobs and the uniform (the field's parameter words must
    /// be this frame's: the bake reads the camera anchor from them).
    #[allow(clippy::too_many_arguments)]
    pub fn prepare(&mut self, gpu: &GpuContext, s: &ClipSettings, cam: DVec3, h_cam: f64, pixel_angle: f64, shell: (f64, f64), cells: &CellRange) {
        let (jobs, u) = self.planner.plan(s, cam, h_cam, pixel_angle, shell, cells);
        let (mut words, cols) = self.planner.job_words(s, cam, &jobs);
        self.columns = cols;
        gpu.queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&u));
        if cols > 0 {
            words[2] = self.dispatch_size().0 * 64;
            gpu.queue.write_buffer(&self.jobs, 0, bytemuck::cast_slice(&words));
        }
    }

    /// Dispatch size for this frame's columns, and the header's threads per dispatch row.
    fn dispatch_size(&self) -> (u32, u32) {
        let groups = self.columns.div_ceil(64);
        let wx = groups.min(32_768);
        (wx, groups.div_ceil(wx.max(1)))
    }

    /// Pipeline, bind group and dispatch size of this frame's bake, or None when there is
    /// nothing to bake. `target`: the clipmap texture's D2Array view; `generation` rebuilds the
    /// bind group when it changes.
    pub fn dispatch_args(&mut self, gpu: &GpuContext, field: &CloudField, target: &wgpu::TextureView, generation: u64) -> Option<(&wgpu::ComputePipeline, &wgpu::BindGroup, u32, u32)> {
        if self.columns == 0 {
            return None;
        }
        if self.bind.as_ref().is_none_or(|b| b.0 != generation) {
            let mut e = field.bind_entries();
            e.push(wgpu::BindGroupEntry { binding: 27, resource: self.uniform.as_entire_binding() });
            e.push(wgpu::BindGroupEntry { binding: 31, resource: self.jobs.as_entire_binding() });
            e.push(wgpu::BindGroupEntry { binding: 32, resource: wgpu::BindingResource::TextureView(target) });
            let bg = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("clouds.bake"), layout: &self.layout, entries: &e });
            self.bind = Some((generation, bg));
        }
        let (wx, wy) = self.dispatch_size();
        Some((&self.pipeline, &self.bind.as_ref().unwrap().1, wx, wy))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stw_planet_shape::ellipsoid::WGS84;

    fn cam_at(h: f64) -> DVec3 {
        WGS84.geodetic_to_ecef(40.6f64.to_radians(), (-111.7f64).to_radians(), h)
    }

    #[test]
    fn uniform_is_std140_sized() {
        assert_eq!(std::mem::size_of::<ClipFrameGpu>(), 6 * 16 + LEVELS * 80);
    }

    #[test]
    fn scroll_slabs_cover_exactly_the_new_box() {
        let o = [10, -5, 3];
        let d = [13, -7, 4];
        let jobs = scroll_jobs(0, o, d);
        let n = N;
        let g = GROUPS;
        let inside = |b: [i64; 3], x: i64, y: i64, z: i64| x >= b[0] && x < b[0] + n && y >= b[1] && y < b[1] + n && z >= b[2] && z < b[2] + g;
        let mut count = 0;
        for j in &jobs {
            for x in j.x0..j.x0 + j.nx {
                for y in j.y0..j.y0 + j.ny {
                    for z in j.g0..j.g0 + j.ng {
                        assert!(inside(d, x, y, z) && !inside(o, x, y, z));
                        count += 1;
                    }
                }
            }
        }
        let mut expect = 0;
        for x in d[0]..d[0] + n {
            for y in d[1]..d[1] + n {
                for z in d[2]..d[2] + g {
                    expect += (!inside(o, x, y, z)) as i64;
                }
            }
        }
        assert_eq!(count, expect);
    }

    #[test]
    fn refresh_covers_every_slice_the_march_reads() {
        let s = ClipSettings { trim_refresh: true, ..Default::default() };
        for (lo, hi) in [(1500.0, 3000.0), (1500.0, 12_000.0), (700.0, 760.0), (9000.0, 11_000.0)] {
            for h_cam in [1300.0, 2500.0, 10_000.0, 60_000.0] {
                for l in 0..LEVELS {
                    let g = ClipPlanner::geo(&s, l, (0.0, 0.0), h_cam, Some((lo, hi)), 0.0);
                    let og = g.desired[2];
                    let (g0, ng) = cloudy_groups(og, &g);
                    // clip_fetch reads the slices around h for lo <= h <= hi, those of them in the box
                    let first = (lo / g.dz - 0.5).floor() as i64;
                    let last = (hi / g.dz - 0.5).floor() as i64 + 1;
                    for k in (first..=last).filter(|k| (4 * og..4 * og + NZ).contains(k)) {
                        assert!((4 * g0..4 * (g0 + ng)).contains(&k), "level {l}, cloud {lo} to {hi} m, camera {h_cam} m: slice {k} is never refreshed");
                    }
                }
            }
        }
    }

    #[test]
    fn trimmed_refresh_leaves_no_old_cloud() {
        // level 0, 25 m slices: the cloud range shrinks inside the same box while the camera
        // stands or flies either way; one refresh cycle (8 frames) later the slices above hold none
        let s = ClipSettings { trim_refresh: true, levels: 1, refresh_frames: 8, max_texels_per_frame: 1 << 25, ..Default::default() };
        let (wide, narrow) = (CellRange::uniform(1500.0, 2150.0), CellRange::uniform(1500.0, 1700.0));
        let up = cam_at(1800.0).normalize();
        let east = Frame::at(up).e;
        for step in [0.0, 30.0, 70.0, -30.0] {
            let mut p = ClipPlanner::new();
            let mut held = vec![[false; GROUPS as usize]; N as usize];
            let mut refreshed = 0;
            for frame in 0..60 {
                let cam = cam_at(1800.0) + east * (step * f64::from(frame));
                let cells = if frame < 30 { &wide } else { &narrow };
                let (jobs, u) = p.plan(&s, cam, 1800.0, 0.002, (1500.0, 2150.0), cells);
                let (dz, zr) = (f64::from(u.levels[0].bake[2]), u.levels[0].zr);
                assert_eq!(dz, 25.0, "the range change must not rebake the level");
                let cloudy = |g: i64| (4 * g + 4) as f64 * dz >= f64::from(zr[0]) - dz && (4 * g) as f64 * dz <= f64::from(zr[1]) + dz;
                for j in jobs.iter().filter(|j| j.ny == N) {
                    for x in j.x0..j.x0 + j.nx {
                        for g in j.g0..j.g0 + j.ng {
                            held[x.rem_euclid(N) as usize][g.rem_euclid(GROUPS) as usize] = cloudy(g);
                        }
                    }
                }
                let og = p.levels[0].origin.unwrap()[2];
                let old = held.iter().map(|h| (og..og + GROUPS).filter(|&g| h[g.rem_euclid(GROUPS) as usize] && !cloudy(g)).count()).sum::<usize>();
                if frame == 30 {
                    assert!(old > 0, "the test must start from old cloud");
                }
                assert!(frame < 40 || old == 0, "step {step} m, frame {frame}: {old} groups hold old cloud");
                refreshed = jobs.iter().map(|j| j.ng).min().unwrap();
            }
            assert!(refreshed < GROUPS, "the refresh is trimmed again after the cycle");
        }
    }

    #[test]
    fn levels_become_valid_and_scroll_within_budget() {
        let s = ClipSettings { max_texels_per_frame: 1 << 25, ..Default::default() };
        let mut p = ClipPlanner::new();
        let shell = (1500.0, 12_000.0);
        let cells = CellRange::uniform(1500.0, 12_000.0);
        let mut cam = cam_at(4000.0);
        let (jobs, _) = p.plan(&s, cam, 4000.0, 0.002, shell, &cells);
        assert!(p.stats.reanchored && !jobs.is_empty());
        assert_eq!(p.stats.valid_mask, 0xff, "every level baked in one frame with an ample budget");
        // move 30 m east: level 0 scrolls by about one column, nothing goes invalid
        let east = DVec3::new(-(-111.7f64).to_radians().sin(), (-111.7f64).to_radians().cos(), 0.0);
        cam += east * 30.0;
        let (jobs, _) = p.plan(&s, cam, 4000.0, 0.002, shell, &cells);
        assert_eq!(p.stats.valid_mask, 0xff);
        let scroll: u64 = jobs.iter().filter(|j| j.level == 0 && j.ny == N && j.nx <= 2).map(|j| j.texels()).sum();
        assert!(scroll > 0 && scroll <= 2 * (N * NZ) as u64, "level 0 scroll texels {scroll}");
    }

    #[test]
    fn orbit_bakes_only_coarse_levels() {
        let s = ClipSettings::default();
        let mut p = ClipPlanner::new();
        let cells = CellRange::uniform(1500.0, 12_000.0);
        let _ = p.plan(&s, cam_at(500_000.0), 500_000.0, 0.002, (1500.0, 12_000.0), &cells);
        // smallest visible footprint about 980 m: levels with v >= 490 m (L5 and up)
        assert_eq!(p.stats.enabled_mask, 0b1110_0000);
        let _ = p.plan(&s, cam_at(3_500_000.0), 3_500_000.0, 0.002, (1500.0, 12_000.0), &cells);
        assert_eq!(p.stats.enabled_mask, 0);
    }

    #[test]
    fn fine_levels_sit_on_the_cloud_tops_from_above() {
        let s = ClipSettings::default();
        let mut p = ClipPlanner::new();
        let cells = CellRange::uniform(5000.0, 9000.0);
        let (_, u) = p.plan(&s, cam_at(11_000.0), 11_000.0, 0.002, (0.0, 20_000.0), &cells);
        // level 0: 25 m slices just under the 9,020 m top; level 3 (200 m) spans the range
        let l0 = u.levels[0];
        assert!(l0.ext[1] > 0.0 && (l0.bx[2] + l0.ext[1] - 9020.0).abs() < 100.0, "{l0:?}");
        assert_eq!(u.levels[3].ext[1], 0.0);
        assert!(u.levels[7].bake[2] <= 200.0, "coarse levels slice the 4 km range finely: {:?}", u.levels[7]);
        // a clear region still plans a box, but every point is outside its (empty) range
        let clear = CellRange::uniform(f32::INFINITY, f32::NEG_INFINITY);
        let mut p = ClipPlanner::new();
        let (_, u) = p.plan(&s, cam_at(11_000.0), 11_000.0, 0.002, (0.0, 20_000.0), &clear);
        assert!(u.levels[0].zr[0] > u.levels[0].zr[1]);
    }

    #[test]
    fn gnomonic_box_centre_is_the_camera_cell() {
        let s = ClipSettings::default();
        let mut p = ClipPlanner::new();
        let cells = CellRange::uniform(1500.0, 12_000.0);
        let (_, u) = p.plan(&s, cam_at(3000.0), 3000.0, 0.002, (1500.0, 12_000.0), &cells);
        for l in 0..LEVELS {
            let v = 25.0 * (1 << l) as f32;
            assert!(u.levels[l].bx[0].abs() <= v && u.levels[l].bx[1].abs() <= v, "level {l}: {:?}", u.levels[l].bx);
        }
    }
}
