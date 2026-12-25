//! Horizon pages (lighting-gi-0002; spec Decision 1 far segment, Decision 2, Decision 4
//! rule 4, Outputs `light.horizon_pages`).
//!
//! For every texel of a terrain height page (level L, 64 x 64 cell centres) the horizon
//! elevation angle in [`SECTORS`] azimuths, from terrain farther than
//! `r_h = R_H_CELLS` cells of level L, out to [`MAX_DIST_M`], with Earth curvature
//! (exact 3D geometry on WGS84) and refraction (coefficient [`REFRACTION_K`]).
//!
//! **Sectors.** Sector `k` is the horizon along azimuth `k x 22.5 deg`, clockwise from
//! geodetic north at the texel. Consumers interpolate linearly in azimuth between
//! sectors and bilinearly between texels. Encoding: [`crate::horizon_angle`].
//!
//! **Levels combine by maximum, along the ray.** A texel of level L marches level L
//! samples over [4, K] cells, then level L - 1 samples over (K/2, K] cells of L - 1, then
//! L - 2 over (K/2, K] of L - 2, and so on: every distance band reads the coarsest level
//! whose cells are still at most `1/(K/2)` of the distance, from the same area-weighted
//! pyramid the terrain renders (rule 4). The maximum over all samples is the horizon.
//! Each page is self-contained (its observers are its own exact cell-centre heights), so
//! it does not depend on a parent horizon page being resident.
//!
//! This module holds the CPU parts: the f64 brute-force reference [`horizon_ref`], the
//! limb-darkened disc visibility [`disc_visible_fraction`], and [`twin_texel`], an f64
//! twin of the GPU kernel (same samples, exact arithmetic) that separates algorithm
//! error from f32 error. The GPU generator is [`crate::horizon_gpu`].
//!
//! Heights come through [`HeightPages`]: the data-pipeline page format (64 x 64 cell
//! centres plus a 2-sample border, u16 with per-page offset and scale). Until
//! `terrain.height_pages` is a shared frame resource, the bench loads the pages with the
//! pyramid stand-in loader (`stw_terrain::PageStore`) and uploads them itself.

use glam::{DMat2, DVec2, DVec3};
use stw_planet_shape::offset::{OffsetAnchor, rel_offset_f64};
use stw_planet_shape::{CellKey, WGS84, cell_metrics, enu_basis, finest_to_normal, quadratic_uv_to_st};

/// Azimuth sectors per horizon texel.
pub const SECTORS: usize = 16;
/// Refraction coefficient (spec Decision 1): apparent elevation is raised by
/// `k D / (2 R0)` for horizontal distance D.
pub const REFRACTION_K: f64 = 0.13;
/// Mean Earth radius used only in the refraction term.
pub const R0: f64 = 6_371_000.0;
/// Horizon pages count terrain from this many cells of the page's level outward (r_h).
pub const R_H_CELLS: u32 = 4;
/// Farthest occluder considered (the task's reference range).
pub const MAX_DIST_M: f64 = 150_000.0;
/// Default band length K in cells (see the module docs). Must be even.
pub const BAND_CELLS: u32 = 256;
/// Page geometry of the data-pipeline pyramid (as `stw_terrain::pages`).
pub const PAGE_CELLS: u32 = 64;
pub const PAGE_BORDER: u32 = 2;
pub const PAGE_SIDE: u32 = PAGE_CELLS + 2 * PAGE_BORDER;
pub const MIN_PAGE_LEVEL: u8 = 6;

/// Azimuth of sector `k` (radians, clockwise from north).
pub fn sector_azimuth(k: usize) -> f64 {
    k as f64 * std::f64::consts::TAU / SECTORS as f64
}

/// Azimuth of step `j` (0..SECTORS) of an arc page: the arc from sector `arc` to the next
/// one in `SECTORS` steps of 1.4 deg (hour-0630). Step 0 is sector `arc` itself; the arc's
/// far end is sector `arc + 1` of the page's ordinary horizons.
pub fn arc_azimuth(arc: u32, j: usize) -> f64 {
    (arc as f64 + j as f64 / SECTORS as f64) * std::f64::consts::TAU / SECTORS as f64
}

/// u16 encoding of an elevation angle (radians), inverse of [`crate::horizon_angle`].
pub fn encode_angle(e: f64) -> u16 {
    ((e + std::f64::consts::FRAC_PI_2) / std::f64::consts::PI * 65_535.0).round().clamp(0.0, 65_535.0) as u16
}

/// Elevation (radians) of a target at `v` (any frame) seen from an observer whose
/// local up is `up`: geometric elevation plus refraction `k D / (2 R0)`.
pub fn elevation(v: DVec3, up: DVec3) -> f64 {
    let vu = v.dot(up);
    let vh = (v - up * vu).length();
    vu.atan2(vh) + REFRACTION_K * vh / (2.0 * R0)
}

/// Ellipsoidal height of the surface at a unit geodetic normal.
pub trait Surface: Sync {
    fn height(&self, n: DVec3) -> f64;
}

/// Brute-force march parameters of [`horizon_ref`].
#[derive(Clone, Copy, Debug)]
pub struct RefParams {
    /// First distance (metres) counted: r_h.
    pub r_min: f64,
    /// Last distance (metres).
    pub r_max: f64,
    /// Smallest step (metres): half a data cell.
    pub min_step: f64,
    /// Step as a fraction of the distance once that exceeds `min_step`.
    pub rel_step: f64,
}

/// Radius of curvature of WGS84 along azimuth `az` at geodetic latitude `lat` (Euler).
pub fn euler_radius(lat: f64, az: f64) -> f64 {
    let s2 = lat.sin().powi(2);
    let w = 1.0 - WGS84.e2 * s2;
    let m = WGS84.a * (1.0 - WGS84.e2) / w.powf(1.5);
    let n = WGS84.a / w.sqrt();
    1.0 / (az.cos().powi(2) / m + az.sin().powi(2) / n)
}

/// f64 reference horizon (radians) from an observer at unit geodetic normal `n_obs`
/// and ellipsoidal height `h_obs`, along azimuth `az` (clockwise from north).
///
/// The path is the great circle in normal space leaving `n_obs` at azimuth `az`,
/// parameterized by arc length on the sphere of the local Euler radius. Every sample
/// is placed exactly on WGS84 (`point_from_normal`) and its elevation is computed in
/// 3D relative to the observer's geodetic up, plus refraction. Brute force: every
/// sample from `r_min` to `r_max` with the step of [`RefParams`], maximum taken.
pub fn horizon_ref(n_obs: DVec3, h_obs: f64, az: f64, p: &RefParams, s: &impl Surface) -> f64 {
    let enu = enu_basis(n_obs);
    let t = enu.x_axis * az.sin() + enu.y_axis * az.cos();
    let lat = n_obs.z.atan2(n_obs.x.hypot(n_obs.y));
    let r = euler_radius(lat, az);
    let po = WGS84.point_from_normal(n_obs, h_obs);
    let mut best = -std::f64::consts::FRAC_PI_2;
    let mut d = p.r_min;
    while d <= p.r_max {
        let th = d / r;
        let n = n_obs * th.cos() + t * th.sin();
        let pt = WGS84.point_from_normal(n, s.height(n));
        best = best.max(elevation(pt - po, n_obs));
        d += p.min_step.max(p.rel_step * d);
    }
    best
}

// ---------------------------------------------------------------------------------
// Sun disc visibility

/// Limb darkening I(mu)/I(1) as polynomial coefficients a_0..a_5 (celestial's Neckel and
/// Labs 1994 table at 550 nm, the luminance peak).
pub fn limb_coeffs() -> [f64; 6] {
    stw_celestial::solar::limb_darkening_coeffs(550.0)
}

/// Fraction of the limb-darkened disc's flux above a horizontal line at `y` disc radii
/// below the disc centre (`y = (sun elevation - horizon) / angular radius`): 0 for
/// y <= -1, 1 for y >= 1. Exact chord integrals of the polynomial, Simpson in the
/// chord angle (smooth integrand, 1e-10 accurate with 256 intervals).
pub fn disc_visible_fraction(y: f64) -> f64 {
    if y <= -1.0 {
        return 0.0;
    }
    if y >= 1.0 {
        return 1.0;
    }
    // Chord at height t = sin(b) contributes w(t) dt = sum_k a_k C_{k+1} cos^{k+2}(b) db,
    // C_n = integral of cos^n over (-pi/2, pi/2).
    let a = limb_coeffs();
    let c = |n: i32| -> f64 {
        // C_n by recursion C_n = (n-1)/n C_{n-2}, C_0 = pi, C_1 = 2.
        let mut v = if n % 2 == 0 { std::f64::consts::PI } else { 2.0 };
        let mut m = if n % 2 == 0 { 2 } else { 3 };
        while m <= n {
            v *= (m - 1) as f64 / m as f64;
            m += 2;
        }
        v
    };
    let w = |b: f64| -> f64 { (0..6).map(|k| a[k] * c(k as i32 + 1) * b.cos().powi(k as i32 + 2)).sum() };
    let total: f64 = (0..6).map(|k| a[k] * c(k as i32 + 1) * c(k as i32 + 2)).sum();
    let (lo, hi) = (-std::f64::consts::FRAC_PI_2, y.asin());
    let n = 256;
    let h = (hi - lo) / n as f64;
    let mut acc = w(lo) + w(hi);
    for i in 1..n {
        acc += w(lo + i as f64 * h) * if i % 2 == 1 { 4.0 } else { 2.0 };
    }
    (acc * h / 3.0 / total).clamp(0.0, 1.0)
}

/// Visibility of a disc of angular radius `radius` centred at elevation `sun_el` above a
/// locally horizontal horizon at `horizon` (all radians).
pub fn sun_visibility(sun_el: f64, horizon: f64, radius: f64) -> f64 {
    disc_visible_fraction((sun_el - horizon) / radius)
}

/// [`disc_visible_fraction`] tabulated at `n` points over y in [-1, 1] (the GPU table).
pub fn disc_table(n: usize) -> Vec<f32> {
    (0..n).map(|i| disc_visible_fraction(-1.0 + 2.0 * i as f64 / (n - 1) as f64) as f32).collect()
}

/// Horizon of a texel's 16 sectors interpolated linearly at azimuth `az`.
pub fn interp_sectors(h: &[f64; SECTORS], az: f64) -> f64 {
    let x = az.rem_euclid(std::f64::consts::TAU) / std::f64::consts::TAU * SECTORS as f64;
    let k = (x.floor() as usize) % SECTORS;
    let f = x - x.floor();
    h[k] * (1.0 - f) + h[(k + 1) % SECTORS] * f
}

// ---------------------------------------------------------------------------------
// Height pages and the f64 twin of the GPU kernel

/// Identifies a data page: level and node (face, pi, pj) at level - 6.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PageId {
    pub level: u8,
    pub face: u8,
    pub pi: u32,
    pub pj: u32,
}

/// One data page: 68 x 68 u16 samples (rows along j), `h = offset + scale * q`.
#[derive(Clone, Copy)]
pub struct PageData<'a> {
    pub q: &'a [u16],
    pub offset: f32,
    pub scale: f32,
}

impl PageData<'_> {
    /// Height of sample (x, y) in 0..68 (clamped like the shader).
    pub fn h(&self, x: i64, y: i64) -> f64 {
        let x = x.clamp(0, PAGE_SIDE as i64 - 1) as usize;
        let y = y.clamp(0, PAGE_SIDE as i64 - 1) as usize;
        self.offset as f64 + self.scale as f64 * self.q[y * PAGE_SIDE as usize + x] as f64
    }
}

/// The height pyramid as horizon pages see it (stand-in for `terrain.height_pages`).
pub trait HeightPages: Sync {
    fn page(&self, id: PageId) -> Option<PageData<'_>>;
}

/// Catmull-Rom weights at t in [0, 1) (terrain's interpolant).
pub fn cr_weights(t: f64) -> [f64; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [0.5 * (-t3 + 2.0 * t2 - t), 0.5 * (3.0 * t3 - 5.0 * t2 + 2.0), 0.5 * (-3.0 * t3 + 4.0 * t2 + t), 0.5 * (t3 - t2)]
}

/// Height of the level-`level` data surface at cell-edge coordinates (x, y) of that
/// level (cell c spans [c, c + 1), sample at c + 1/2): Catmull-Rom of the deepest page
/// at or above `level` holding the point (terrain's fallback rule).
pub fn surface_height(pages: &impl HeightPages, face: u8, level: u8, x: f64, y: f64) -> f64 {
    surface_height_dc(pages, face, level, x, y, 0.0)
}

/// [`surface_height`] with every Catmull-Rom tap deconvolved from an area mean to a
/// point value to second order: `h = m - dc (sum of the 4 neighbours - 4 m)`, dc = 1/24
/// for a box filter (finite-volume reconstruction). dc = 0 is the plain surface.
pub fn surface_height_dc(pages: &impl HeightPages, face: u8, level: u8, x: f64, y: f64, dc: f64) -> f64 {
    let mut l = level;
    let (mut x, mut y) = (x, y);
    loop {
        let m = ((1u64 << (l - 6)) - 1) as f64;
        let pi = (x / PAGE_CELLS as f64).floor().clamp(0.0, m) as u32;
        let pj = (y / PAGE_CELLS as f64).floor().clamp(0.0, m) as u32;
        if let Some(p) = pages.page(PageId { level: l, face, pi, pj }) {
            let lx = x - 0.5 - (pi * PAGE_CELLS) as f64 + PAGE_BORDER as f64;
            let ly = y - 0.5 - (pj * PAGE_CELLS) as f64 + PAGE_BORDER as f64;
            let (x0, y0) = (lx.floor(), ly.floor());
            let (wx, wy) = (cr_weights(lx - x0), cr_weights(ly - y0));
            let mut h = 0.0;
            for (b, wyb) in wy.iter().enumerate() {
                let mut r = 0.0;
                for (a, wxa) in wx.iter().enumerate() {
                    let (sx, sy) = (x0 as i64 - 1 + a as i64, y0 as i64 - 1 + b as i64);
                    let m = p.h(sx, sy);
                    let lap = if dc != 0.0 { p.h(sx + 1, sy) + p.h(sx - 1, sy) + p.h(sx, sy + 1) + p.h(sx, sy - 1) - 4.0 * m } else { 0.0 };
                    r += wxa * (m - dc * lap);
                }
                h += wyb * r;
            }
            return h;
        }
        assert!(l > MIN_PAGE_LEVEL, "no page at any level for face {face} ({x}, {y})");
        l -= 1;
        x *= 0.5;
        y *= 0.5;
    }
}

/// Per-page constants of the kernel (CPU twin and GPU job share them).
#[derive(Clone, Copy, Debug)]
pub struct PageFrame {
    pub id: PageId,
    /// Anchor at the page's centre vertex, ENU basis, `h_ref` = centre sample height.
    pub anchor: OffsetAnchor,
    /// Mean cell edge (metres) of level L at the page centre: the march's unit.
    pub cell_m: f64,
}

impl PageFrame {
    pub fn new(id: PageId, h_ref: f64) -> Self {
        let sh = 32 - id.level as u32;
        let ic = ((id.pi * PAGE_CELLS + PAGE_CELLS / 2) as u64) << sh;
        let jc = ((id.pj * PAGE_CELLS + PAGE_CELLS / 2) as u64) << sh;
        let (ds, dt, _) = cell_metrics(CellKey::new(id.face, id.level, id.pi * PAGE_CELLS + 32, id.pj * PAGE_CELLS + 32));
        PageFrame { id, anchor: OffsetAnchor::enu(id.face, ic, jc, h_ref), cell_m: (ds * dt).sqrt() }
    }
}

/// Kernel parameters shared by the twin and the GPU.
#[derive(Clone, Copy, Debug)]
pub struct KernelParams {
    /// Band length K in cells (even): segment n >= 1 reads level L - n over (K/2, K]
    /// cells of that level.
    pub band: u32,
    /// Step at r_h, in cells. The step grows as sqrt(distance) (crest-miss error
    /// ~ step^2 / distance stays constant) up to `step_cells`.
    pub fine_step: f64,
    pub step_cells: f64,
    /// Deconvolution weight for samples read from coarser levels than the page's (see
    /// [`surface_height_dc`]); 0 reads the plain coarse surface. Default 0, as the GPU
    /// kernel (1/24 gained under 0.01 deg p99 at K = 256 for twice the taps).
    pub deconv: f64,
    /// Samples farther than this (metres) follow the reference's great circle (lattice
    /// position from the sample's normal); nearer ones follow the straight lattice line
    /// from the texel (exact in f32 where cells are small). The two differ by about 1 km
    /// laterally at 150 km on this face, under 0.2 m at 2 km.
    pub gc_from_m: f64,
    /// Sweep (lighting-gi-0009): each texel marches its own rays only over
    /// [r_h, `near_cells`) cells; farther terrain comes from per-sector sweep lines
    /// ([`sweep_texel`]). 0 = the lighting-gi-0002 per-texel march to `MAX_DIST_M`.
    pub near_cells: f64,
    /// Pages of coarser levels than this use the per-texel march even when
    /// `near_cells` > 0.
    pub sweep_min_level: u8,
    /// Distance between sweep lines (level-L cells): 2 / G for G = 2 to 4 strips per
    /// group ([`group_strips`]). 1 needs `near_cells` >= 32 for the accuracy gate at
    /// L20 to L23; 0.5 passes it at 16 (lighting-gi-0009).
    pub line_spacing: f64,
}

impl Default for KernelParams {
    fn default() -> Self {
        KernelParams {
            band: BAND_CELLS,
            fine_step: 0.25,
            step_cells: 2.0,
            deconv: 0.0,
            gc_from_m: 2000.0,
            near_cells: 16.0,
            sweep_min_level: 0,
            line_spacing: 0.5,
        }
    }
}

impl KernelParams {
    /// Step (cells of the sample's level) at distance `j` cells of that level.
    pub fn step_at(&self, j: f64) -> f64 {
        (j * self.fine_step * self.fine_step / R_H_CELLS as f64).sqrt().clamp(self.fine_step, self.step_cells)
    }

    /// Whether pages of `level` are generated by the sweep.
    pub fn sweeps(&self, level: u8) -> bool {
        self.near_cells > 0.0 && level >= self.sweep_min_level
    }

    /// The lighting-gi-0002 kernel: every texel marches all the way.
    pub fn per_texel() -> Self {
        KernelParams { near_cells: 0.0, ..Default::default() }
    }
}

/// One march sample: distance (metres in the page's march unit), the level it reads,
/// and the distance in cells of level L.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MarchSample {
    pub d: f64,
    pub level: u8,
    pub j_l: f64,
}

/// The march of a page of level `level`: segment 0 reads level L over [r_h, K] cells,
/// segment n reads level L - n over (K/2, K] cells of that level; nearest first, up to
/// `MAX_DIST_M`.
pub fn march_samples(level: u8, cell_m: f64, kp: &KernelParams) -> Vec<MarchSample> {
    let mut out = Vec::new();
    let k = kp.band as f64;
    let mut n = 0u32;
    // Each segment continues one step past the previous segment's last sample.
    let mut last = 0.0f64;
    while level as i64 - n as i64 >= MIN_PAGE_LEVEL as i64 {
        let s = (1u64 << n) as f64;
        let c = cell_m * s;
        let mut j = if n == 0 { R_H_CELLS as f64 } else { last / s + kp.step_at(last / s) };
        while j <= k + 1e-9 {
            if j * c > MAX_DIST_M {
                return out;
            }
            out.push(MarchSample { d: j * c, level: level - n as u8, j_l: j * s });
            last = j * s;
            j += kp.step_at(j);
        }
        n += 1;
    }
    out
}

/// f64 twin of the GPU kernel for one texel (tx, ty) of page `f`: all 16 sectors.
/// Same sample positions, interpolation and geometry as the kernel; exact arithmetic.
pub fn twin_texel(pages: &impl HeightPages, f: &PageFrame, tx: u32, ty: u32, kp: &KernelParams) -> [f64; SECTORS] {
    if kp.sweeps(f.id.level) {
        return sweep_texel(pages, f, tx, ty, kp);
    }
    march_texel(pages, f, tx, ty, kp)
}

/// The per-texel march of [`twin_texel`] (lighting-gi-0002).
fn march_texel(pages: &impl HeightPages, f: &PageFrame, tx: u32, ty: u32, kp: &KernelParams) -> [f64; SECTORS] {
    let id = f.id;
    let sh = 32 - id.level as u32;
    let a = &f.anchor;
    let h_o = pages.page(id).expect("the page itself is resident").h((tx + PAGE_BORDER) as i64, (ty + PAGE_BORDER) as i64);
    let (x, y) = ((id.pi * PAGE_CELLS + tx) as f64 + 0.5, (id.pj * PAGE_CELLS + ty) as f64 + 0.5);
    let cell = (1u64 << sh) as f64;
    let ac = |p: u32| (p * PAGE_CELLS + PAGE_CELLS / 2) as f64;
    // Observer in finest units relative to the anchor.
    let (oi, oj) = ((x - ac(id.pi)) * cell, (y - ac(id.pj)) * cell);
    let pos = |di: f64, dj: f64, h: f64| rel_offset_f64(a, di.floor() as i64, dj.floor() as i64, DVec2::new(di - di.floor(), dj - dj.floor()), h - a.h_ref);
    let o = pos(oi, oj, h_o);
    let n_t = finest_to_normal(id.face, a.i0.wrapping_add_signed(oi as i64), a.j0.wrapping_add_signed(oj as i64));
    let up = a.basis.transpose() * n_t;
    let ez = a.basis.transpose() * DVec3::Z;
    let east = ez.cross(up).normalize();
    let north = up.cross(east);
    let ji = (pos(oi + cell, oj, a.h_ref) - pos(oi - cell, oj, a.h_ref)) * 0.5;
    let jj = (pos(oi, oj + cell, a.h_ref) - pos(oi, oj - cell, a.h_ref)) * 0.5;
    let jinv = DMat2::from_cols(DVec2::new(ji.dot(east), ji.dot(north)), DVec2::new(jj.dot(east), jj.dot(north))).inverse();
    let samples: Vec<MarchSample> = march_samples(id.level, f.cell_m, kp);
    let p_o = WGS84.point_from_normal(n_t, h_o);
    let enu = enu_basis(n_t);
    let lat = n_t.z.atan2(n_t.x.hypot(n_t.y));
    std::array::from_fn(|k| {
        let az = sector_azimuth(k);
        let t = enu.x_axis * az.sin() + enu.y_axis * az.cos();
        let r = euler_radius(lat, az);
        let u = jinv * DVec2::new(az.sin(), az.cos()); // level-L cells per metre
        let mut best = -std::f64::consts::FRAC_PI_2;
        for s in &samples {
            let dc = if s.level < id.level { kp.deconv } else { 0.0 };
            let sc = (1u64 << s.level) as f64;
            let e = if s.d > kp.gc_from_m {
                let th = s.d / r;
                let n = n_t * th.cos() + t * th.sin();
                let uv = stw_planet_shape::cube::face_xyz_to_uv(id.face, n);
                let h = surface_height_dc(pages, id.face, s.level, quadratic_uv_to_st(uv.x) * sc, quadratic_uv_to_st(uv.y) * sc, dc);
                elevation(WGS84.point_from_normal(n, h) - p_o, n_t)
            } else {
                let q = u * s.d;
                let ds = (1u64 << (id.level - s.level)) as f64;
                let h = surface_height_dc(pages, id.face, s.level, (x + q.x) / ds, (y + q.y) / ds, dc);
                elevation(pos(oi + q.x * cell, oj + q.y * cell, h) - o, up)
            };
            best = best.max(e);
        }
        best
    })
}

// ---------------------------------------------------------------------------------
// Sweep (lighting-gi-0009)
//
// Per sector, parallel lines in the page's lattice (direction `delta` of the azimuth at
// the page centre, one level-L cell apart). Texel t lies between lines floor(c_t) and
// floor(c_t) + 1 (c = perpendicular lattice coordinate); the texels between two lines
// form a strip. Each strip samples its two lines at the same distances D (metres from
// the strip's exit, the largest along-line coordinate of its texels): heights of the
// line points, straight lattice line up to `gc_from_m`, then the great circle leaving
// the exit point at the azimuth. A texel's far horizon on a line is the highest sample
// with D - x_t in [near_cells cells, MAX_DIST_M] (x_t: the texel's along-line position),
// found by maximum slope in parabola-corrected heights g = h - x^2 / (2 R_eff) (exact
// argmax of the small-angle elevation with curvature and refraction; the GPU prunes the
// samples with convex hulls), then evaluated exactly on the sphere of the Euler radius.
// The texel's far horizon is linear in c between its two lines; its near horizon
// (r_h to near_cells) is the per-texel march; the horizon is the larger of the two.

/// Per-sector constants of the sweep, from the page-centre Jacobian.
#[derive(Clone, Copy, Debug)]
pub struct SectorGeo {
    /// Unit lattice direction (level-L cells along i and j) of the sector's azimuth.
    pub delta: DVec2,
    /// Metres per lattice cell along `delta`.
    pub m_c: f64,
    /// Inverse Euler radius along the azimuth at the page centre.
    pub inv_r: f64,
}

/// Sweep geometry of sector `k` of page `f`. Metres are measured on the ellipsoid
/// (height 0), so a line's distances are arc lengths of the sphere model.
pub fn sector_geo(f: &PageFrame, k: usize) -> SectorGeo {
    sector_geo_at(f, sector_azimuth(k))
}

/// [`sector_geo`] along any azimuth `az`.
pub fn sector_geo_at(f: &PageFrame, az: f64) -> SectorGeo {
    let a = &f.anchor;
    let cell = (1u64 << (32 - f.id.level as u32)) as i64;
    let pos = |di: i64, dj: i64| rel_offset_f64(a, di, dj, DVec2::ZERO, -a.h_ref);
    let n = a.normal();
    let up = a.basis.transpose() * n;
    let ez = a.basis.transpose() * DVec3::Z;
    let east = ez.cross(up).normalize();
    let north = up.cross(east);
    let ji = (pos(cell, 0) - pos(-cell, 0)) * 0.5;
    let jj = (pos(0, cell) - pos(0, -cell)) * 0.5;
    let jinv = DMat2::from_cols(DVec2::new(ji.dot(east), ji.dot(north)), DVec2::new(jj.dot(east), jj.dot(north))).inverse();
    let u = jinv * DVec2::new(az.sin(), az.cos());
    let lat = n.z.atan2(n.x.hypot(n.y));
    SectorGeo { delta: u / u.length(), m_c: 1.0 / u.length(), inv_r: 1.0 / euler_radius(lat, az) }
}

/// Perpendicular and along-line lattice coordinates (c, a) of texel (tx, ty), level-L
/// cells from the page centre.
pub fn texel_ca(delta: DVec2, tx: u32, ty: u32) -> (f64, f64) {
    let (x, y) = (tx as f64 - 31.5, ty as f64 - 31.5);
    (-delta.y * x + delta.x * y, delta.x * x + delta.y * y)
}

/// Strips per sweep group (lines `spacing` cells apart, groups 2 cells across):
/// G = 2 / spacing, an integer from 2 to 4.
pub fn group_strips(spacing: f64) -> i64 {
    let g = (2.0 / spacing).round();
    assert!((2.0..=4.0).contains(&g) && (g * spacing - 2.0).abs() < 1e-9, "line spacing 2 / G cells, G = 2 to 4");
    g as i64
}

/// Group of strip `s` (strips floor(c / spacing)).
pub fn strip_group(s: i64, spacing: f64) -> i64 {
    s.div_euclid(group_strips(spacing))
}

/// Smallest and largest along-line coordinate of the texels of strip group `g`.
pub fn group_extent(delta: DVec2, g: i64, spacing: f64) -> Option<(f64, f64)> {
    let mut r: Option<(f64, f64)> = None;
    for ty in 0..PAGE_CELLS {
        for tx in 0..PAGE_CELLS {
            let (c, a) = texel_ca(delta, tx, ty);
            if strip_group((c / spacing).floor() as i64, spacing) == g {
                r = Some(r.map_or((a, a), |(lo, hi)| (lo.min(a), hi.max(a))));
            }
        }
    }
    r
}

/// Sample distances D (metres from the group's exit) and levels of a strip group's
/// lines; `span_m` = exit minus the group's smallest along-line coordinate, in metres.
/// A: from -span + N cells at the constant step of distance N, while D < N cells.
/// B: D = (sqrt(N) + beta i)^2 cells up to K: the per-texel march's step, which grows as
///    sqrt(distance) (`KernelParams::step_at`; the 2-cell cap is reached at K).
/// C: segment n >= 1 reads level L - n over (K/2, K] cells of that level with the same
///    growth: D = (sqrt(K/2) + beta (m + 1))^2 2^n cells, m < `sweep_per_segment`.
pub fn sweep_samples(level: u8, cell_m: f64, span_m: f64, kp: &KernelParams) -> Vec<(f64, u8)> {
    let (n, k) = (kp.near_cells, kp.band as f64);
    let s0 = kp.step_at(n);
    let na = (span_m / (s0 * cell_m)).ceil() as usize;
    let mut out: Vec<(f64, u8)> = (0..na).map(|i| (-span_m + (n + i as f64 * s0) * cell_m, level)).collect();
    let beta = sweep_beta(kp);
    let nb = ((k.sqrt() - n.sqrt()) / beta + 1e-6).floor() as usize + 1;
    out.extend((0..nb).map(|i| ((n.sqrt() + beta * i as f64).powi(2) * cell_m, level)));
    let per = sweep_per_segment(kp);
    let mut seg = 1u32;
    while level as i64 - seg as i64 >= MIN_PAGE_LEVEL as i64 && k * (1u64 << (seg - 1)) as f64 * cell_m < MAX_DIST_M + span_m {
        let s = (1u64 << seg) as f64;
        out.extend((0..per).map(|m| (((k / 2.0).sqrt() + beta * (m + 1) as f64).powi(2) * s * cell_m, level - seg as u8)));
        seg += 1;
    }
    out
}

/// Growth of sqrt(distance in cells) per sample: the step `fine_step sqrt(j / r_h)` of
/// [`KernelParams::step_at`] in closed form.
pub fn sweep_beta(kp: &KernelParams) -> f64 {
    kp.fine_step / (2.0 * (R_H_CELLS as f64).sqrt())
}

/// Samples per coarse segment (K/2 to K cells of its level, sqrt growth).
pub fn sweep_per_segment(kp: &KernelParams) -> usize {
    let k = kp.band as f64;
    ((k.sqrt() - (k / 2.0).sqrt()) / sweep_beta(kp) - 1e-6).ceil() as usize
}

/// Elevation (radians, with refraction) of a point at height `h_s` and arc distance `d`
/// from an observer at height `h_o`, on the sphere of radius `1 / inv_r`.
pub fn sphere_elevation(d: f64, h_s: f64, h_o: f64, inv_r: f64) -> f64 {
    let th = d * inv_r;
    let rr = 1.0 / inv_r + h_s;
    let vu = h_s - h_o - rr * 2.0 * (0.5 * th).sin().powi(2);
    let vh = rr * th.sin();
    vu.atan2(vh) + REFRACTION_K / (2.0 * R0) * vh
}

/// Far horizon of an observer at along-line position `x_t` (metres from the exit) and
/// height `h_o` over one line's samples (`xs`, `hs`).
pub fn line_far(xs: &[f64], hs: &[f64], x_t: f64, h_o: f64, near_m: f64, inv_r: f64) -> f64 {
    let inv_reff = inv_r - REFRACTION_K / R0;
    let g = |x: f64, h: f64| h - 0.5 * x * x * inv_reff;
    let g_t = g(x_t, h_o);
    let mut best: Option<(f64, usize)> = None;
    for i in 0..xs.len() {
        let d = xs[i] - x_t;
        if d >= near_m && d <= MAX_DIST_M {
            let slope = (g(xs[i], hs[i]) - g_t) / d;
            if best.is_none_or(|(b, _)| slope > b) {
                best = Some((slope, i));
            }
        }
    }
    best.map_or(-std::f64::consts::FRAC_PI_2, |(_, i)| sphere_elevation(xs[i] - x_t, hs[i], h_o, inv_r))
}

/// f64 twin of the sweep for texel (tx, ty) of page `f`: all 16 sectors.
pub fn sweep_texel(pages: &impl HeightPages, f: &PageFrame, tx: u32, ty: u32, kp: &KernelParams) -> [f64; SECTORS] {
    let near = sweep_near(pages, f, tx, ty, kp);
    let far = sweep_far(pages, f, tx, ty, kp);
    std::array::from_fn(|k| near[k].max(far[k]))
}

/// A texel's place among its sector's sweep lines: lines `l0` and `l0 + 1` (weight `e`
/// on the second), the group's along-line extent, and the texel's distance `x_t`
/// (metres, negative) from the group's exit.
struct TexelLines {
    g: SectorGeo,
    az: f64,
    l0: i64,
    e: f64,
    a_lo: f64,
    a_hi: f64,
    x_t: f64,
}

fn texel_lines(f: &PageFrame, k: usize, tx: u32, ty: u32, sp: f64) -> TexelLines {
    let g = sector_geo(f, k);
    let (c_t, a_t) = texel_ca(g.delta, tx, ty);
    let l0 = (c_t / sp).floor() as i64;
    let (a_lo, a_hi) = group_extent(g.delta, strip_group(l0, sp), sp).expect("the texel's own group");
    TexelLines { az: sector_azimuth(k), l0, e: c_t / sp - l0 as f64, a_lo, a_hi, x_t: (a_t - a_hi) * g.m_c, g }
}

/// Sweep line `lam` of a texel's sector: exit point `pe` (level-L cells), and the exit's
/// normal and the sector's tangent there for the great circle.
struct Line {
    pe: DVec2,
    n_e: DVec3,
    t: DVec3,
}

impl Line {
    fn new(f: &PageFrame, tl: &TexelLines, lam: i64, sp: f64) -> Line {
        let id = f.id;
        let fin = (1u64 << (32 - id.level as u32)) as f64;
        let base = DVec2::new((id.pi * PAGE_CELLS + PAGE_CELLS / 2) as f64, (id.pj * PAGE_CELLS + PAGE_CELLS / 2) as f64);
        let nhat = DVec2::new(-tl.g.delta.y, tl.g.delta.x);
        let pe = base + nhat * (lam as f64 * sp) + tl.g.delta * tl.a_hi;
        let n_e = finest_to_normal(id.face, (pe.x * fin).round() as u64, (pe.y * fin).round() as u64);
        let enu = enu_basis(n_e);
        Line { pe, n_e, t: enu.x_axis * tl.az.sin() + enu.y_axis * tl.az.cos() }
    }

    /// Level-L lattice position `d` metres past the exit: on the great circle when `gc`,
    /// else on the straight lattice line at the page-centre scale.
    fn at(&self, f: &PageFrame, tl: &TexelLines, d: f64, gc: bool) -> DVec2 {
        if gc {
            let th = d * tl.g.inv_r;
            let uv = stw_planet_shape::cube::face_xyz_to_uv(f.id.face, self.n_e * th.cos() + self.t * th.sin());
            DVec2::new(quadratic_uv_to_st(uv.x), quadratic_uv_to_st(uv.y)) * (1u64 << f.id.level) as f64
        } else {
            self.pe + tl.g.delta * (d / tl.g.m_c)
        }
    }
}

/// The near part of [`sweep_texel`]: [r_h, `near_cells`) cells from the texel in each
/// sector's direction, steps as the per-texel march, sphere-model elevation (under
/// 0.005 deg from exact 3D over whole rays, lighting-gi-0009). Samples farther than
/// `gc_from_m` lie on the texel's own great circle along the sector; nearer ones on the
/// straight lattice line through the texel (page-centre direction and scale).
pub fn sweep_near(pages: &impl HeightPages, f: &PageFrame, tx: u32, ty: u32, kp: &KernelParams) -> [f64; SECTORS] {
    let id = f.id;
    let h_o = pages.page(id).expect("the page itself is resident").h((tx + PAGE_BORDER) as i64, (ty + PAGE_BORDER) as i64);
    let p_t = DVec2::new((id.pi * PAGE_CELLS + tx) as f64 + 0.5, (id.pj * PAGE_CELLS + ty) as f64 + 0.5);
    let fin = (1u64 << (32 - id.level as u32)) as f64;
    let n_t = finest_to_normal(id.face, (p_t.x * fin) as u64, (p_t.y * fin) as u64);
    let enu = enu_basis(n_t);
    let scale_l = (1u64 << id.level) as f64;
    std::array::from_fn(|k| {
        let g = sector_geo(f, k);
        let az = sector_azimuth(k);
        let t = enu.x_axis * az.sin() + enu.y_axis * az.cos();
        let mut best = -std::f64::consts::FRAC_PI_2;
        let mut j = R_H_CELLS as f64;
        while j <= kp.near_cells - 1e-4 && j * f.cell_m <= MAX_DIST_M {
            let d = j * f.cell_m;
            let p = if d > kp.gc_from_m {
                let th = d * g.inv_r;
                let uv = stw_planet_shape::cube::face_xyz_to_uv(id.face, n_t * th.cos() + t * th.sin());
                DVec2::new(quadratic_uv_to_st(uv.x), quadratic_uv_to_st(uv.y)) * scale_l
            } else {
                p_t + g.delta * (d / g.m_c)
            };
            best = best.max(sphere_elevation(d, surface_height(pages, id.face, id.level, p.x, p.y), h_o, g.inv_r));
            j += kp.step_at(j);
        }
        best
    })
}

/// The far part (beyond `near_cells`) of [`sweep_texel`]: the lerp of the two lines.
pub fn sweep_far(pages: &impl HeightPages, f: &PageFrame, tx: u32, ty: u32, kp: &KernelParams) -> [f64; SECTORS] {
    let id = f.id;
    let h_o = pages.page(id).expect("the page itself is resident").h((tx + PAGE_BORDER) as i64, (ty + PAGE_BORDER) as i64);
    let sp = kp.line_spacing;
    std::array::from_fn(|k| {
        let tl = texel_lines(f, k, tx, ty, sp);
        let samples = sweep_samples(id.level, f.cell_m, (tl.a_hi - tl.a_lo) * tl.g.m_c, kp);
        let xs: Vec<f64> = samples.iter().map(|s| s.0).collect();
        let far = |lam: i64| -> f64 {
            let line = Line::new(f, &tl, lam, sp);
            let hs: Vec<f64> = samples
                .iter()
                .map(|&(d, lv)| {
                    let p = line.at(f, &tl, d, d > kp.gc_from_m);
                    let ds = (1u64 << (id.level - lv)) as f64;
                    surface_height(pages, id.face, lv, p.x / ds, p.y / ds)
                })
                .collect();
            line_far(&xs, &hs, tl.x_t, h_o, kp.near_cells * f.cell_m, tl.g.inv_r)
        };
        far(tl.l0) * (1.0 - tl.e) + far(tl.l0 + 1) * tl.e
    })
}

/// Unit geodetic normal and finest-unit lattice point of texel (tx, ty) of a page.
pub fn texel_normal(id: PageId, tx: u32, ty: u32) -> DVec3 {
    let sh = 32 - id.level as u32;
    let i = (((id.pi * PAGE_CELLS + tx) as u64) << sh) + (1u64 << (sh - 1));
    let j = (((id.pj * PAGE_CELLS + ty) as u64) << sh) + (1u64 << (sh - 1));
    finest_to_normal(id.face, i, j)
}

#[cfg(test)]
mod tests {
    use super::*;
    use stw_planet_shape::normal_from_geodetic;

    const LAT: f64 = 40.6;
    const LON: f64 = -111.9;

    struct Flat;
    impl Surface for Flat {
        fn height(&self, _: DVec3) -> f64 {
            0.0
        }
    }

    fn ang(a: DVec3, b: DVec3) -> f64 {
        a.cross(b).length().atan2(a.dot(b))
    }

    /// Point at arc length d along azimuth az from n (the reference's own path).
    fn along(n: DVec3, az: f64, d: f64) -> DVec3 {
        let enu = enu_basis(n);
        let lat = n.z.atan2(n.x.hypot(n.y));
        let th = d / euler_radius(lat, az);
        n * th.cos() + (enu.x_axis * az.sin() + enu.y_axis * az.cos()) * th.sin()
    }

    fn fine() -> RefParams {
        RefParams { r_min: 10.0, r_max: MAX_DIST_M, min_step: 1.0, rel_step: 1e-4 }
    }

    #[test]
    fn horizon_dip_over_a_smooth_ellipsoid() {
        // Observer 1,000 m above a bare ellipsoid. Elevation of ground at distance D is
        // -h/D - D/(2 R_az) + k D/(2 R0) (small angles); its maximum is the dip
        // -sqrt(2 h (1/R_az - k/R0)) at D* = 121 km, inside the 150 km range.
        let n = normal_from_geodetic(LAT.to_radians(), LON.to_radians());
        for az_deg in [0.0f64, 45.0, 90.0] {
            let az: f64 = az_deg.to_radians();
            let r = euler_radius(LAT.to_radians(), az);
            let h0 = 1000.0;
            let want = -(2.0 * h0 * (1.0 / r - REFRACTION_K / R0)).sqrt();
            let got = horizon_ref(n, h0, az, &fine(), &Flat);
            assert!((got - want).abs().to_degrees() < 2e-3, "az {az_deg}: {} vs {} deg", got.to_degrees(), want.to_degrees());
        }
    }

    struct Cone {
        apex: DVec3,
        height: f64,
        base: f64,
    }
    impl Surface for Cone {
        fn height(&self, n: DVec3) -> f64 {
            self.height * (1.0 - ang(n, self.apex) * R0 / self.base).max(0.0)
        }
    }

    #[test]
    fn analytic_cone() {
        // A 1,500 m cone with a 5 km base radius, 20 km away. Outside its base the apex
        // is the highest-angle point (tan of the slope line falls with distance), so the
        // horizon is the elevation of the apex, small-angle form with curvature and
        // refraction: atan(H/D) - (D / 2 R_az) cos^2(e) + k D / (2 R0).
        let n = normal_from_geodetic(LAT.to_radians(), LON.to_radians());
        let az = 60f64.to_radians();
        let d = 20_000.0;
        let cone = Cone { apex: along(n, az, d), height: 1500.0, base: 5000.0 };
        let r = euler_radius(LAT.to_radians(), az);
        let e = (1500.0f64 / d).atan();
        let want = e - d / (2.0 * r) * e.cos().powi(2) + REFRACTION_K * d / (2.0 * R0);
        let got = horizon_ref(n, 0.0, az, &fine(), &cone);
        assert!((got - want).abs().to_degrees() < 3e-3, "{} vs {} deg", got.to_degrees(), want.to_degrees());
        // Perpendicular to it the cone is out of sight: the flat-ground horizon.
        let side = horizon_ref(n, 0.0, az + std::f64::consts::FRAC_PI_2, &fine(), &cone);
        let flat = horizon_ref(n, 0.0, az + std::f64::consts::FRAC_PI_2, &fine(), &Flat);
        assert_eq!(side, flat);
    }

    struct Cap {
        centre: DVec3,
        rs: f64,
        hc: f64,
    }
    impl Surface for Cap {
        fn height(&self, n: DVec3) -> f64 {
            let r = ang(n, self.centre) * R0;
            let z = self.rs * self.rs - r * r;
            if z <= 0.0 { 0.0 } else { (z.sqrt() - (self.rs - self.hc)).max(0.0) }
        }
    }

    #[test]
    fn analytic_sphere_cap() {
        // A spherical cap (sphere radius 3 km, cap height 800 m) centred 10 km away.
        // Flat-earth tangent from the eye: e = asin(Rs / L) - atan((Rs - Hc) / D), L the
        // distance to the sphere centre; curvature and refraction enter at the tangent
        // point (envelope theorem): - (D_t / 2 R_az) cos^2(e) + k D_t / (2 R0).
        let n = normal_from_geodetic(LAT.to_radians(), LON.to_radians());
        let az = 200f64.to_radians();
        let (d, rs, hc) = (10_000.0f64, 3000.0f64, 800.0f64);
        let cap = Cap { centre: along(n, az, d), rs, hc };
        let l = (d * d + (rs - hc).powi(2)).sqrt();
        let e = (rs / l).asin() - ((rs - hc) / d).atan();
        let dt = (l * l - rs * rs).sqrt() * e.cos();
        let r = euler_radius(LAT.to_radians(), az);
        let want = e - dt / (2.0 * r) * e.cos().powi(2) + REFRACTION_K * dt / (2.0 * R0);
        let got = horizon_ref(n, 0.0, az, &fine(), &cap);
        assert!((got - want).abs().to_degrees() < 3e-3, "{} vs {} deg", got.to_degrees(), want.to_degrees());
    }

    #[test]
    fn disc_fraction_is_a_limb_darkened_cdf() {
        assert_eq!(disc_visible_fraction(-1.0), 0.0);
        assert_eq!(disc_visible_fraction(1.0), 1.0);
        assert!((disc_visible_fraction(0.0) - 0.5).abs() < 1e-9);
        for y in [0.1, 0.3, 0.7, 0.95] {
            assert!((disc_visible_fraction(y) + disc_visible_fraction(-y) - 1.0).abs() < 1e-9);
        }
        // Limb darkening concentrates flux at the centre: the inner half-height band
        // holds more than the uniform disc's 60.9% (2 (y sqrt(1-y^2) + asin y) / pi at 0.5).
        let uniform = 2.0 * (0.5 * 0.75f64.sqrt() + 0.5f64.asin()) / std::f64::consts::PI;
        let band = disc_visible_fraction(0.5) - disc_visible_fraction(-0.5);
        assert!(band > uniform && band < 0.8, "{band} vs uniform {uniform}");
    }

    #[test]
    fn angle_encoding_round_trips() {
        for e in [-1.5, -0.3, 0.0, 0.01, 0.7, 1.5] {
            let back = crate::horizon_angle(encode_angle(e)) as f64;
            assert!((back - e).abs() < 0.5 * std::f64::consts::PI / 65_535.0 + 1e-6);
        }
    }

    #[test]
    fn march_covers_r_h_to_max_without_gaps() {
        let kp = KernelParams::default();
        let s = march_samples(23, 0.75, &kp);
        assert_eq!(s[0], MarchSample { d: 3.0, level: 23, j_l: 4.0 });
        let cell = |l: u8| (1u64 << (23 - l)) as f64 * 0.75;
        for w in s.windows(2) {
            assert!(w[1].d > w[0].d && w[1].d - w[0].d <= kp.step_cells * cell(w[1].level) + 1e-9);
        }
        assert!(s.last().unwrap().d > MAX_DIST_M - 2.0 * cell(s.last().unwrap().level));
    }
}
