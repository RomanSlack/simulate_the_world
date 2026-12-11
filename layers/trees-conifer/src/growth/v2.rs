//! `trees-conifer/growth@2`: the S5/growth@1 model plus the realism changes
//! that spikes S5b and S5c kept, plus the trees-conifer-0002 climb. Once
//! merged it is FROZEN like v1: a behaviour change is `v3`.
//!
//! Changes against growth@1 (each one sourced in the layer README and in
//! `layers/trees-conifer/experiments.jsonl`):
//! - needle retention 14 years instead of 10 (S5b `ret`);
//! - saturating bud light response `L (full + K) / (L + K)`, K = 10% of full
//!   light, so shaded buds keep some vigour (S5c `shade`);
//! - retained foliage counts in each branch's light balance for shedding
//!   (S5c `fol`);
//! - up to 4 internodal first-order branches per leader shoot instead of 2
//!   (trees-conifer-0002 climb, `c03-int4`);
//! - two climb switches that stay off in the pinned table: sapwood from
//!   foliage (`la_sa`) and a leader multiplier (`leader_pm`), kept in the
//!   code so the reverted attempts can be rerun.
//!
//! [`Species::s5c`] reproduces spike S5c's final growth configuration
//! (`ret,shade,fol`) bit for bit (a test checks its hash); the pinned table of
//! growth@2 is [`subalpine_fir`]. Engine glue (keys from the event, captured
//! neighbours as light cones, no wall clock) is as in growth@1.
//!
//! Determinism rules (see S5 README):
//! - every discrete decision takes its randomness from `hash4(tree, year, bud id, salt)`;
//! - the environment enters discrete decisions only as integers (voxel counts, fixed-point
//!   light and vigour), computed with integer arithmetic, so parallel sums are exact;
//! - positions are stored as integer micrometres; directions use only IEEE basic ops
//!   (+ - * / sqrt) and our own polynomial sin/cos, never libm, so they are bit-exact on
//!   any IEEE-754 machine;
//! - parallel work is either per-element maps collected in input order, or integer atomic
//!   adds (commutative), so the result does not depend on the thread count.

use rayon::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering};

const GROUND_UM: f64 = 20_000.0;

// ---------------------------------------------------------------- hashing

#[inline]
pub fn mix64(mut x: u64) -> u64 {
    // splitmix64 finalizer
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

#[inline]
pub fn hash4(a: u64, b: u64, c: u64, d: u64) -> u64 {
    let h = mix64(a ^ 0x9e37_79b9_7f4a_7c15);
    let h = mix64(h.wrapping_add(b));
    let h = mix64(h.wrapping_add(c));
    mix64(h.wrapping_add(d))
}

const SALT_BREAK: u64 = 1;
const SALT_WHORL_N: u64 = 2;
const SALT_WHORL_PHASE: u64 = 3;
const SALT_INTERNODAL: u64 = 4;
const SALT_ANGLE: u64 = 0x100; // + bud slot
const SALT_JITTER: u64 = 0x1000; // + 3 * segment + axis

/// Uniform in [0, 1), exact (53-bit integer scaled by a power of two).
#[inline]
fn unit(h: u64) -> f64 {
    (h >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}
#[inline]
fn signed(h: u64) -> f64 {
    unit(h) * 2.0 - 1.0
}

// ---------------------------------------------------------------- deterministic math

/// sin and cos of a binary angle (2^32 = one turn), Taylor series with basic ops only.
pub fn sincos_bam(a: u32) -> (f64, f64) {
    let quadrant = a >> 30;
    let r = a & 0x3fff_ffff;
    let x = r as f64 * (std::f64::consts::FRAC_PI_2 / 1_073_741_824.0);
    let x2 = x * x;
    let s = x
        * (1.0
            + x2 * (-1.0 / 6.0
                + x2 * (1.0 / 120.0
                    + x2 * (-1.0 / 5040.0
                        + x2 * (1.0 / 362_880.0
                            + x2 * (-1.0 / 39_916_800.0
                                + x2 * (1.0 / 6_227_020_800.0
                                    + x2 * (-1.0 / 1_307_674_368_000.0
                                        + x2 * (1.0 / 355_687_428_096_000.0)))))))));
    let c = 1.0
        + x2 * (-0.5
            + x2 * (1.0 / 24.0
                + x2 * (-1.0 / 720.0
                    + x2 * (1.0 / 40_320.0
                        + x2 * (-1.0 / 3_628_800.0
                            + x2 * (1.0 / 479_001_600.0
                                + x2 * (-1.0 / 87_178_291_200.0
                                    + x2 * (1.0 / 20_922_789_888_000.0))))))));
    match quadrant {
        0 => (s, c),
        1 => (c, -s),
        2 => (-s, -c),
        _ => (-c, s),
    }
}

pub fn deg_to_bam(deg: f64) -> u32 {
    ((deg / 360.0) * 4_294_967_296.0) as i64 as u32
}

type V3 = [f64; 3];
#[inline]
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
#[inline]
fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
#[inline]
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
#[inline]
fn norm(a: V3) -> V3 {
    let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
    if l == 0.0 { [0.0, 0.0, 1.0] } else { scale(a, 1.0 / l) }
}
/// Two unit vectors perpendicular to d (and to each other).
fn basis(d: V3) -> (V3, V3) {
    let helper = if d[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let u = norm(cross(d, helper));
    let v = cross(d, u);
    (u, v)
}

// ---------------------------------------------------------------- species

pub struct Species {
    pub name: &'static str,
    /// Potential leader extension, open grown: (age in years, mm per year), linear between.
    pub leader_inc: &'static [(i64, i64)],
    pub needle_years: u16,
    pub whorl_min: u64,
    pub whorl_extra: u64,
    pub internodal_max: u64,
    pub whorl_angle_deg: f64,
    pub fork_angle_deg: f64,
    /// Apical control in Borchert-Honda allocation, per mille (500 = no bias).
    pub lambda_pm: u128,
    /// Maximum annual shoot length per branch order, micrometres.
    pub cap_um: [i64; 4],
    /// Probability that a bud with enough vigour breaks, per mille, per order.
    pub break_pm: [u64; 4],
    pub min_shoot_um: i64,
    pub whorl_bud_um: i64,
    pub internodal_min_um: i64,
    pub fork1_um: i64,
    pub fork2_um: i64,
    pub max_dormant: u8,
    /// Shed a branch when its collected light < shed_pm per mille of full light per node.
    pub shed_pm: u64,
    pub shed_min_age: u16,
    pub seg_max_um: i64,
    pub droop: [f64; 4],
    pub jitter: [f64; 4],
    pub tip_radius_m: f64,
    pub voxel_um: i64,
    /// Optical depth table: light[i] = light_full * ratio^i, i = shadow_mm / tau_step_mm.
    pub tau_step_mm: u64,
    pub light_table: Vec<u64>,
    pub light_full: u64,
    /// Per-tree vigour spread (site micro-variation), per mille, +/-.
    pub vigour_spread_pm: u64,
    /// Captured neighbours: foliage deposited per voxel inside the crown cone
    /// (mm of shoot, the same unit trees deposit) and the crown base as a
    /// fraction of height, per mille.
    pub neighbor_foliage_mm: u32,
    pub neighbor_crown_base_pm: i64,
    /// trees-conifer-0010 candidate (off in growth@1 to growth@3): when > 0, a
    /// captured neighbour carries this much foliage (mm of shoot) per m^2 of
    /// its crown-outline area (pi crown_r^2), spread evenly over its cone, in
    /// place of `neighbor_foliage_mm` per voxel.
    pub neighbor_mass_mm_per_m2: u64,
    /// trees-conifer-0010 candidate (empty in growth@1 to growth@3): open-grown
    /// crown-outline radius by age, (age yr, mm), piecewise linear, flat past
    /// the last row. When set, a neighbour's radius back in time is
    /// min(captured radius, this curve) instead of scaling with height.
    pub neighbor_r_open: &'static [(i64, i64)],
    /// trees-conifer-0010 candidate (false in growth@1 to growth@3): with
    /// `neighbor_mass_mm_per_m2`, split a neighbour's foliage equally among
    /// the height layers of its cone instead of equally among its voxels.
    pub neighbor_layered: bool,
    /// trees-conifer-0010 candidate (0 in growth@1 to growth@3): with
    /// `neighbor_r_open`, crown base as a fraction of height (per mille) =
    /// clamp(this - 1000 r / r_open(age), `neighbor_crown_base_pm`, 600):
    /// a crown held narrower than an open-grown one has receded.
    pub neighbor_base_c0_pm: i64,
    /// trees-conifer-0010 candidate (0 = off in growth@1 to growth@3): with
    /// `neighbor_mass_mm_per_m2`, the mass comes from the captured radius but
    /// the cone it is spread over has radius x this per mille (real crowns
    /// reach past their outline-equivalent circle into the gaps between them).
    pub neighbor_spread_pm: i64,
    /// S5c `fol`: a branch's light balance for shedding counts the light of
    /// every foliated shoot it carries, not only its buds.
    pub fol: bool,
    /// S5c `shade`: half-saturation light of bud vigour, per mille of full
    /// light (0 = off, growth@1 behaviour).
    pub shade_k_pm: u64,
    // ---- trees-conifer-0002 climb (all off in Species::s5c) ----
    /// Leaf area per sapwood area for the pipe model, m^2 per cm^2 (0 = growth@1's
    /// fixed pipe per shoot tip).
    pub la_sa: f64,
    /// One-sided needle area per metre of foliated shoot, m^2 (S5 assumption).
    pub needle_area_per_m: f64,
    /// Leader potential multiplier, per mille (1000 = S5's curve).
    pub leader_pm: i64,
    // ---- trees-conifer-0011 (all off in growth@1 to growth@3) ----
    /// Lateral shoot cap by depth below the leader tip: the cap of every
    /// lateral order is multiplied by `cap_top_pm` per mille at the tip,
    /// falling linearly to `cap_deep_pm` at `cap_depth_mm` and flat below
    /// (lateral extension declines with depth in the crown). 0 = off.
    pub cap_top_pm: i64,
    pub cap_deep_pm: i64,
    pub cap_depth_mm: i64,
    /// With `la_sa`: the new-shoot minimum radius (`tip_radius_m`) thickens
    /// only that shoot, instead of also adding its area to every segment
    /// below it, so stems carry the foliage area alone. false = growth@3.
    pub tip_floor_local: bool,
    // ---- trees-conifer-0014 (all off in growth@1 to growth@4) ----
    /// Lateral shoot cap multiplier by depth below the leader tip, (depth mm,
    /// per mille), piecewise linear, flat outside. When non-empty it replaces
    /// the linear `cap_top_pm` / `cap_deep_pm` rule. Empty = off.
    pub cap_table: &'static [(i64, i64)],
    /// With `cap_table`: the table caps only the main axes of first-order
    /// limbs (order-1 shoots); higher orders keep the linear depth rule (or
    /// `cap_table_hi`). Shaded limbs lose apical control: the limb stops
    /// lengthening while its side shoots keep filling it in. false = every
    /// lateral order.
    pub cap_table_order1: bool,
    /// With `cap_table_order1`: depth table for the higher lateral orders (2
    /// and 3), same form as `cap_table`. Empty = the linear depth rule.
    pub cap_table_hi: &'static [(i64, i64)],
    /// Lateral shoot cap multiplier by the age of the first-order limb the
    /// shoot sits on (years since the limb's first segment was born), (years,
    /// per mille), piecewise linear, flat outside; multiplies the depth cap.
    /// Within-branch decline of extension with branch age. Empty = off.
    pub limb_age_table: &'static [(i64, i64)],
    /// Needle retention by depth below the leader tip, (depth mm, years),
    /// piecewise linear, flat outside; replaces `needle_years` everywhere
    /// foliage is counted (deposit, `fol`, stem area, statistics). Shade
    /// needles deep in the crown live longer. A shoot's retention may only grow
    /// slower than its age (slope x leader growth < 1 year per year), so shed
    /// foliage never returns. Empty = off.
    pub needle_table: &'static [(i64, i64)],
    /// A lateral shoot whose tip ends at or below this height (um, stand z; the
    /// ground is z = 0, see `GROUND_UM`) sets no buds: the branch stops there
    /// (ground contact). 0 = off (growth@1 to @4 run branches along the ground).
    pub ground_stop_um: i64,
    /// Lateral shoot cap multiplier by the horizontal distance of the bud
    /// from the stem base, (mm, per mille), piecewise linear, flat outside;
    /// multiplies the depth cap. Extension falls once a branch reaches a
    /// limiting length (hydraulic path length). Empty = off.
    pub reach_table: &'static [(i64, i64)],
}

/// growth@2's pinned subalpine fir table: S5c plus up to 4 internodal
/// first-order branches per leader shoot (trees-conifer-0002 `c03-int4`,
/// kept on both seed sets; the count is judgment, UNVERIFIED for AF).
/// The climb fields `la_sa` and `leader_pm` stay off (reverted attempts).
pub fn subalpine_fir() -> Species {
    Species { internodal_max: 4, ..Species::s5c() }
}

impl Species {
    /// Spike S5c's final growth configuration (`ret,shade,fol`; `star` is
    /// render only): growth@1's table with 14-year needles, K = 10%, `fol` on.
    pub fn s5c() -> Species {
        Species { needle_years: 14, fol: true, shade_k_pm: 100, ..Species::s5() }
    }

    /// growth@1's (S5's) subalpine fir table with every growth@2 change off:
    /// grows S5's tree bit for bit (a test checks it).
    pub fn s5() -> Species {
        s5_fir()
    }
}

fn s5_fir() -> Species {
    // Beer-Lambert light from foliage optical depth, integer table built by repeated
    // integer multiplication (no libm exp): one step = 64 mm of foliated shoot per
    // voxel column = tau 0.0237 (README: 0.05 m2 needle area per m of shoot, 0.04 m2
    // voxel footprint, k * clumping = 0.3). ratio = 1000/1024 = exp(-0.0237).
    let light_full: u64 = 1 << 16;
    let mut light_table = Vec::with_capacity(4096);
    let mut l = light_full << 16;
    for _ in 0..4096 {
        light_table.push(l >> 16);
        l = l * 1000 / 1024;
    }
    Species {
        name: "abies_lasiocarpa",
        leader_inc: &[(0, 20), (15, 50), (25, 120), (40, 220), (60, 240), (80, 220), (150, 100), (400, 10)],
        needle_years: 10,
        whorl_min: 3,
        whorl_extra: 2,
        internodal_max: 2,
        whorl_angle_deg: 72.0,
        fork_angle_deg: 48.0,
        lambda_pm: 560,
        cap_um: [400_000, 60_000, 40_000, 25_000],
        break_pm: [1000, 900, 700, 450],
        min_shoot_um: 6_000,
        whorl_bud_um: 12_000,
        internodal_min_um: 150_000,
        fork1_um: 20_000,
        fork2_um: 40_000,
        max_dormant: 3,
        shed_pm: 15,
        shed_min_age: 3,
        seg_max_um: 150_000,
        droop: [0.0, 0.035, 0.05, 0.05],
        jitter: [0.03, 0.06, 0.10, 0.12],
        tip_radius_m: 0.0012,
        voxel_um: 200_000,
        tau_step_mm: 64,
        light_table,
        light_full,
        vigour_spread_pm: 150,
        neighbor_foliage_mm: NEIGHBOR_FOLIAGE_MM,
        neighbor_crown_base_pm: 100,
        neighbor_mass_mm_per_m2: 0,
        neighbor_r_open: &[],
        neighbor_layered: false,
        neighbor_base_c0_pm: 0,
        neighbor_spread_pm: 0,
        fol: false,
        shade_k_pm: 0,
        la_sa: 0.0,
        needle_area_per_m: 0.05,
        leader_pm: 1000,
        cap_top_pm: 0,
        cap_deep_pm: 1000,
        cap_depth_mm: 1,
        tip_floor_local: false,
        cap_table: &[],
        cap_table_order1: false,
        cap_table_hi: &[],
        limb_age_table: &[],
        needle_table: &[],
        ground_stop_um: 0,
        reach_table: &[],
    }
}

/// Calibrated on S5's 80-year open-grown fir: foliage it deposited in its
/// last year divided by the 0.2 m voxels inside its crown cone (crown base
/// 10% of height): 1,840,353 mm in 17,903 voxels = 102 (`two-trees
/// calibrate`). That mean undershades (real foliage sits in the crown shell):
/// against S5's 5x5 stand centre tree at 80 years (`two-trees compare`),
/// 102 gave segments +62%, 204 gave +23%, 306 gives +9.5% (height +3.3%,
/// crown radius -11.9%). 3 x 102 is fitted on that one tree.
pub const NEIGHBOR_FOLIAGE_MM: u32 = 306;

impl Species {
    pub fn potential_leader_um(&self, age: i64) -> i64 {
        let t = self.leader_inc;
        if age <= t[0].0 {
            return t[0].1 * 1000;
        }
        for w in t.windows(2) {
            let (a0, v0) = w[0];
            let (a1, v1) = w[1];
            if age <= a1 {
                return (v0 * 1000 * (a1 - age) + v1 * 1000 * (age - a0)) / (a1 - a0);
            }
        }
        t[t.len() - 1].1 * 1000
    }

    /// Needle retention in years of foliage `depth_um` below the leader tip
    /// (`needle_table`, else `needle_years`). Integer.
    #[inline]
    pub fn needle_years_at(&self, depth_um: i64) -> u16 {
        if self.needle_table.is_empty() { self.needle_years } else { piecewise(self.needle_table, depth_um.max(0) / 1000).clamp(1, u16::MAX as i64) as u16 }
    }

    /// Open-grown height at `age` years: the leader potential summed over the years.
    pub fn potential_height_um(&self, age: i64) -> i64 {
        (0..age.max(0)).map(|a| self.potential_leader_um(a)).sum()
    }
}

/// A captured neighbour (spec section 10): `[dE_mm, dN_mm, height_mm,
/// crown_r_mm, species, age_yr]` at the end of the grow process. Before
/// that it is grown back in time on the species curve: height and crown
/// radius scale with `potential_height(age then) / potential_height(age_yr)`.
/// Both captured species use the fir curve in v1 (a recorded simplification).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Neighbor {
    pub de_um: i64,
    pub dn_um: i64,
    pub height_mm: i64,
    pub crown_r_mm: i64,
    /// 0 = abies-lasiocarpa, 1 = picea-engelmannii.
    pub species: u8,
    pub age_yr: u32,
}

impl Neighbor {
    /// (height, crown radius) in um at the given age, or None before germination.
    pub fn size_at(&self, age: i64, sp: &Species) -> Option<(i64, i64)> {
        let full = sp.potential_height_um(self.age_yr as i64);
        if age <= 0 || full <= 0 {
            return None;
        }
        let now = sp.potential_height_um(age);
        let h = (self.height_mm as i128 * 1000 * now as i128 / full as i128) as i64;
        let r = if sp.neighbor_r_open.is_empty() {
            (self.crown_r_mm as i128 * 1000 * now as i128 / full as i128) as i64
        } else {
            (self.crown_r_mm * 1000).min(piecewise(sp.neighbor_r_open, age) * 1000)
        };
        (h > 0 && r > 0).then_some((h, r))
    }
}

/// Piecewise-linear integer lookup in (x, y) rows sorted by x, flat outside.
fn piecewise(t: &[(i64, i64)], x: i64) -> i64 {
    if x <= t[0].0 {
        return t[0].1;
    }
    for w in t.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if x <= x1 {
            return (y0 * (x1 - x) + y1 * (x - x0)) / (x1 - x0);
        }
    }
    t[t.len() - 1].1
}

// ---------------------------------------------------------------- light grid

pub struct Grid {
    pub origin: [i64; 3],
    pub dims: [usize; 3],
    pub vox: i64,
    count: Vec<AtomicU32>,
    shadow: Vec<u64>,
}

impl Grid {
    pub fn new(min_xy: [i64; 2], max_xy: [i64; 2], height_um: i64, vox: i64) -> Grid {
        let margin = 4_000_000;
        let origin = [min_xy[0] - margin, min_xy[1] - margin, 0];
        let nx = ((max_xy[0] - min_xy[0] + 2 * margin) / vox + 1) as usize;
        let ny = ((max_xy[1] - min_xy[1] + 2 * margin) / vox + 1) as usize;
        let nz = (height_um / vox + 1) as usize;
        let n = nx * ny * nz;
        Grid {
            origin,
            dims: [nx, ny, nz],
            vox,
            count: (0..n).map(|_| AtomicU32::new(0)).collect(),
            shadow: vec![0; n],
        }
    }
    pub fn cells(&self) -> usize {
        self.count.len()
    }
    #[inline]
    fn idx(&self, p: [i32; 3]) -> Option<usize> {
        let x = (p[0] as i64 - self.origin[0]).div_euclid(self.vox);
        let y = (p[1] as i64 - self.origin[1]).div_euclid(self.vox);
        let z = (p[2] as i64 - self.origin[2]).div_euclid(self.vox);
        let [nx, ny, nz] = self.dims;
        if x < 0 || y < 0 || z < 0 || x >= nx as i64 || y >= ny as i64 || z >= nz as i64 {
            return None;
        }
        Some((z as usize * ny + y as usize) * nx + x as usize)
    }
    fn clear(&mut self) {
        self.count.par_iter_mut().for_each(|c| *c.get_mut() = 0);
    }
    #[inline]
    fn deposit(&self, p: [i32; 3], mm: u32) {
        if let Some(i) = self.idx(p) {
            // Integer add is commutative: any thread order gives the same counts.
            self.count[i].fetch_add(mm, Ordering::Relaxed);
        }
    }
    /// Shadow propagation as a downward cone: S(z) = C(z) + blur3x3(S(z+1)), from the
    /// top layer down. The 3x3 mean spreads each caster's foliage over a 45 degree cone
    /// while conserving its mass, so S approximates the foliage per column area seen
    /// looking up (optical depth). Integer and per-cell independent within a layer.
    fn propagate(&mut self) {
        let [nx, ny, nz] = self.dims;
        let layer = nx * ny;
        let (count, shadow) = (&self.count, &mut self.shadow);
        let top = (nz - 1) * layer;
        shadow[top..].par_iter_mut().enumerate().for_each(|(i, s)| *s = count[top + i].load(Ordering::Relaxed) as u64);
        // Sequential: one rayon dispatch per layer (130 layers x 80 years) cost more than
        // the work itself on a loaded machine (S5 bench: 2.6 s parallel vs 1.5 s serial).
        for z in (0..nz - 1).rev() {
            let (lo, hi) = shadow.split_at_mut((z + 1) * layer);
            let above = &hi[..layer];
            let out = &mut lo[z * layer..];
            out.chunks_mut(nx * 8).enumerate().for_each(|(chunk, o)| {
                let mut h = [vec![0u64; nx], vec![0u64; nx], vec![0u64; nx]];
                for (r, o) in o.chunks_mut(nx).enumerate() {
                    let y = chunk * 8 + r;
                    for (k, hk) in h.iter_mut().enumerate() {
                        let yy = y as isize + k as isize - 1;
                        if yy < 0 || yy >= ny as isize {
                            hk.fill(0);
                            continue;
                        }
                        let a = &above[yy as usize * nx..(yy as usize + 1) * nx];
                        for x in 0..nx {
                            let l = if x > 0 { a[x - 1] } else { 0 };
                            let rr = if x + 1 < nx { a[x + 1] } else { 0 };
                            hk[x] = l + a[x] + rr;
                        }
                    }
                    for x in 0..nx {
                        let c = count[z * layer + y * nx + x].load(Ordering::Relaxed) as u64;
                        o[x] = c + (h[0][x] + h[1][x] + h[2][x]) / 9;
                    }
                }
            });
        }
    }
    /// Deposit a neighbour crown: `mm` of foliage in every voxel whose centre
    /// lies in the cone with apex at height `h` above (x0, y0), base radius
    /// `r` at height `zb`. Integer only:
    /// inside iff dx^2 + dy^2 <= (r (h - z) / (h - zb))^2, compared as
    /// (dx^2 + dy^2)(h - zb)^2 <= (r (h - z))^2 in i128.
    pub fn deposit_cone(&self, x0: i64, y0: i64, zb: i64, h: i64, r: i64, mm: u32) {
        if h <= zb || mm == 0 {
            return;
        }
        let v = self.vox;
        let [nx, ny, nz] = self.dims;
        let lo = |c: i64, o: i64| ((c - o).div_euclid(v)).max(0);
        let (ix0, ix1) = (lo(x0 - r, self.origin[0]), lo(x0 + r, self.origin[0]).min(nx as i64 - 1));
        let (iy0, iy1) = (lo(y0 - r, self.origin[1]), lo(y0 + r, self.origin[1]).min(ny as i64 - 1));
        let (iz0, iz1) = (lo(zb, self.origin[2]), lo(h, self.origin[2]).min(nz as i64 - 1));
        let span = (h - zb) as i128;
        for iz in iz0..=iz1 {
            let z = self.origin[2] + iz * v + v / 2;
            if z < zb || z > h {
                continue;
            }
            let rr = r as i128 * (h - z) as i128;
            let rr2 = rr * rr;
            for iy in iy0..=iy1 {
                let dy = (self.origin[1] + iy * v + v / 2 - y0) as i128;
                for ix in ix0..=ix1 {
                    let dx = (self.origin[0] + ix * v + v / 2 - x0) as i128;
                    if (dx * dx + dy * dy) * span * span <= rr2 {
                        let i = (iz as usize * ny + iy as usize) * nx + ix as usize;
                        self.count[i].fetch_add(mm, Ordering::Relaxed);
                    }
                }
            }
        }
    }

    /// Voxels of this grid that [`Grid::deposit_cone`] would fill (same
    /// integer test and clipping), for mass-conserving neighbours.
    pub fn cone_count(&self, x0: i64, y0: i64, zb: i64, h: i64, r: i64) -> u64 {
        if h <= zb {
            return 0;
        }
        let v = self.vox;
        let [nx, ny, nz] = self.dims;
        let lo = |c: i64, o: i64| ((c - o).div_euclid(v)).max(0);
        let (ix0, ix1) = (lo(x0 - r, self.origin[0]), lo(x0 + r, self.origin[0]).min(nx as i64 - 1));
        let (iy0, iy1) = (lo(y0 - r, self.origin[1]), lo(y0 + r, self.origin[1]).min(ny as i64 - 1));
        let (iz0, iz1) = (lo(zb, self.origin[2]), lo(h, self.origin[2]).min(nz as i64 - 1));
        let span = (h - zb) as i128;
        let mut n = 0u64;
        for iz in iz0..=iz1 {
            let z = self.origin[2] + iz * v + v / 2;
            if z < zb || z > h {
                continue;
            }
            let rr = r as i128 * (h - z) as i128;
            let rr2 = rr * rr;
            for iy in iy0..=iy1 {
                let dy = (self.origin[1] + iy * v + v / 2 - y0) as i128;
                for ix in ix0..=ix1 {
                    let dx = (self.origin[0] + ix * v + v / 2 - x0) as i128;
                    if (dx * dx + dy * dy) * span * span <= rr2 {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    /// Neighbour crown with `total_mm` of foliage split equally among the
    /// voxel layers of its cone (constant foliage per metre of height, so
    /// density rises toward the apex), each layer spread evenly over its
    /// voxels. Same cone test and clipping as [`Grid::deposit_cone`]. Integer.
    pub fn deposit_cone_layered(&self, x0: i64, y0: i64, zb: i64, h: i64, r: i64, total_mm: u64) {
        if h <= zb || total_mm == 0 {
            return;
        }
        let v = self.vox;
        let [nx, ny, nz] = self.dims;
        let lo = |c: i64, o: i64| ((c - o).div_euclid(v)).max(0);
        let (ix0, ix1) = (lo(x0 - r, self.origin[0]), lo(x0 + r, self.origin[0]).min(nx as i64 - 1));
        let (iy0, iy1) = (lo(y0 - r, self.origin[1]), lo(y0 + r, self.origin[1]).min(ny as i64 - 1));
        let (iz0, iz1) = (lo(zb, self.origin[2]), lo(h, self.origin[2]).min(nz as i64 - 1));
        let span = (h - zb) as i128;
        // Pass 1: voxels per layer; pass 2: deposit total / layers / voxels in the layer.
        let mut per_layer = Vec::new();
        for pass in 0..2 {
            let layers = per_layer.iter().filter(|&&c| c > 0).count() as u64;
            for iz in iz0..=iz1 {
                let z = self.origin[2] + iz * v + v / 2;
                if z < zb || z > h {
                    if pass == 0 {
                        per_layer.push(0u64);
                    }
                    continue;
                }
                let li = (iz - iz0) as usize;
                let mm = if pass == 1 && per_layer[li] > 0 { (total_mm / layers / per_layer[li]).min(u32::MAX as u64) as u32 } else { 0 };
                if pass == 1 && mm == 0 {
                    continue;
                }
                let rr = r as i128 * (h - z) as i128;
                let rr2 = rr * rr;
                let mut n = 0u64;
                for iy in iy0..=iy1 {
                    let dy = (self.origin[1] + iy * v + v / 2 - y0) as i128;
                    for ix in ix0..=ix1 {
                        let dx = (self.origin[0] + ix * v + v / 2 - x0) as i128;
                        if (dx * dx + dy * dy) * span * span <= rr2 {
                            if pass == 1 {
                                let i = (iz as usize * ny + iy as usize) * nx + ix as usize;
                                self.count[i].fetch_add(mm, Ordering::Relaxed);
                            }
                            n += 1;
                        }
                    }
                }
                if pass == 0 {
                    per_layer.push(n);
                }
            }
        }
    }

    /// Total foliage deposited (calibration).
    pub fn total_count(&self) -> u64 {
        self.count.iter().map(|c| c.load(Ordering::Relaxed) as u64).sum()
    }

    /// Voxels inside a cone (calibration), same test as [`Grid::deposit_cone`].
    pub fn cone_voxels(&self, x0: i64, y0: i64, zb: i64, h: i64, r: i64) -> u64 {
        let tmp = Grid::new([x0 - r, y0 - r], [x0 + r, y0 + r], h + self.vox, self.vox);
        tmp.deposit_cone(x0, y0, zb, h, r, 1);
        tmp.total_count()
    }

    #[inline]
    pub fn light(&self, p: [i32; 3], sp: &Species) -> u64 {
        match self.idx(p) {
            Some(i) => {
                let k = (self.shadow[i] / sp.tau_step_mm) as usize;
                if k < sp.light_table.len() { sp.light_table[k] } else { 0 }
            }
            None => sp.light_full,
        }
    }
}

// ---------------------------------------------------------------- tree

#[derive(Clone, Debug)]
pub struct Node {
    /// Segment end point, integer micrometres, stand coordinates.
    pub pos: [i32; 3],
    pub parent: u32,
    pub radius: f32,
    pub born: u16,
    pub order: u8,
    /// True if this segment continues its parent's axis.
    pub main: bool,
}

#[derive(Clone, Debug)]
pub struct Bud {
    pub id: u32,
    pub node: u32,
    pub dir: V3,
    pub order: u8,
    pub dormant: u8,
    pub terminal: bool,
}

pub struct Tree {
    pub address: u64,
    /// Hash key: mix of layer seed and address.
    pub key: u64,
    pub nodes: Vec<Node>,
    pub buds: Vec<Bud>,
    pub next_bud: u32,
}

enum Parent {
    Existing(u32),
    Local(u32),
}
struct NewNode {
    pos: [i32; 3],
    parent: Parent,
    order: u8,
    main: bool,
}
struct NewBud {
    node_local: u32,
    dir: V3,
    order: u8,
    terminal: bool,
}
enum Fate {
    Grow(Vec<NewNode>, Vec<NewBud>),
    Dormant,
    Die,
}

#[derive(Default, Clone, Debug)]
pub struct TreeStats {
    pub nodes: usize,
    pub buds: usize,
    pub foliage_nodes: usize,
    pub height_m: f64,
    pub crown_radius_m: f64,
    pub dbh_cm: f64,
    pub shed_branches: usize,
}

impl Tree {
    /// A seedling at (x, y) um. `key` drives every hash of this tree;
    /// `address` only enters the S5-compatible hash.
    pub fn new(address: u64, key: u64, x: i32, y: i32) -> Tree {
        Tree {
            address,
            key,
            nodes: vec![Node { pos: [x, y, 0], parent: u32::MAX, radius: 0.0, born: 0, order: 0, main: true }],
            buds: vec![Bud { id: 0, node: 0, dir: [0.0, 0.0, 1.0], order: 0, dormant: 0, terminal: true }],
            next_bud: 1,
        }
    }

    /// Height of the leader tip (the node of the terminal order-0 bud), um.
    pub fn top_z(&self) -> i32 {
        self.buds.iter().find(|b| b.order == 0 && b.terminal).map_or(self.nodes[0].pos[2], |b| self.nodes[b.node as usize].pos[2])
    }

    /// Basipetal pass: light flowing toward the base, split into main (same axis) and
    /// lateral shares at each node, plus subtree node counts. Integer, sequential.
    fn gather(&self, bud_light: &[u64]) -> (Vec<u64>, Vec<u64>, Vec<u32>) {
        let n = self.nodes.len();
        let mut qm = vec![0u64; n];
        let mut ql = vec![0u64; n];
        let mut cnt = vec![1u32; n];
        for (b, &l) in self.buds.iter().zip(bud_light) {
            if b.terminal { qm[b.node as usize] += l } else { ql[b.node as usize] += l }
        }
        for i in (1..n).rev() {
            let p = self.nodes[i].parent as usize;
            let q = qm[i] + ql[i];
            if self.nodes[i].main { qm[p] += q } else { ql[p] += q }
            cnt[p] += cnt[i];
        }
        (qm, ql, cnt)
    }

    /// Branch shedding (Palubicki 2009): a lateral branch whose collected light is too
    /// small for its size is removed. Returns number of shed branches.
    fn shed(&mut self, year: u16, sp: &Species, bud_light: &mut Vec<u64>, node_light: &[u64]) -> usize {
        let (mut qm, ql, cnt) = self.gather(bud_light);
        if !node_light.is_empty() {
            // S5c `fol`: add the light collected by retained foliage, summed basipetally
            // (integer, sequential, so exact).
            let mut f = node_light.to_vec();
            for i in (1..f.len()).rev() {
                let p = self.nodes[i].parent as usize;
                f[p] += f[i];
            }
            for (q, x) in qm.iter_mut().zip(&f) {
                *q += x;
            }
        }
        let n = self.nodes.len();
        let mut dead = vec![false; n];
        let mut shed = 0;
        for i in 1..n {
            let nd = &self.nodes[i];
            if dead[nd.parent as usize] {
                dead[i] = true;
                continue;
            }
            if !nd.main
                && year.saturating_sub(nd.born) >= sp.shed_min_age
                && (qm[i] + ql[i]) * 1000 < cnt[i] as u64 * sp.shed_pm * sp.light_full
            {
                dead[i] = true;
                shed += 1;
            }
        }
        if shed == 0 {
            return 0;
        }
        self.compact(&dead, bud_light);
        shed
    }

    /// Remove the nodes flagged in `dead` (a flagged node's subtree must be
    /// flagged too) and the buds on them; indices are renumbered in order.
    fn compact(&mut self, dead: &[bool], bud_light: &mut Vec<u64>) {
        let n = self.nodes.len();
        let mut remap = vec![u32::MAX; n];
        let mut kept = Vec::with_capacity(n);
        for i in 0..n {
            if !dead[i] {
                remap[i] = kept.len() as u32;
                let mut nd = self.nodes[i].clone();
                if nd.parent != u32::MAX {
                    nd.parent = remap[nd.parent as usize];
                }
                kept.push(nd);
            }
        }
        self.nodes = kept;
        let mut buds = Vec::with_capacity(self.buds.len());
        let mut light = Vec::with_capacity(self.buds.len());
        for (b, &l) in self.buds.iter().zip(bud_light.iter()) {
            if !dead[b.node as usize] {
                let mut b = b.clone();
                b.node = remap[b.node as usize];
                buds.push(b);
                light.push(l);
            }
        }
        self.buds = buds;
        *bud_light = light;
    }

    /// First-order limbs on the stem nodes born in year `whorl`, in node order
    /// (the order is stable: compaction keeps it). Each is the index of the
    /// limb's first segment.
    pub fn limbs(&self, whorl: u16) -> Vec<usize> {
        (1..self.nodes.len())
            .filter(|&i| {
                let nd = &self.nodes[i];
                let p = &self.nodes[nd.parent as usize];
                nd.order == 1 && p.order == 0 && p.born == whorl
            })
            .collect()
    }

    /// `break-limb`: remove limb `k` of whorl `whorl` (see [`Tree::limbs`])
    /// with everything it carries. The stem keeps its wood (radii never shrink).
    pub fn break_limb(&mut self, whorl: u16, k: usize) -> Result<(), String> {
        let root = *self.limbs(whorl).get(k).ok_or_else(|| format!("no limb {k} in whorl {whorl}"))?;
        let mut dead = vec![false; self.nodes.len()];
        dead[root] = true;
        for i in root + 1..self.nodes.len() {
            dead[i] = dead[self.nodes[i].parent as usize];
        }
        let mut light = vec![0; self.buds.len()];
        self.compact(&dead, &mut light);
        Ok(())
    }

    /// One growing season. `year` is the tree's age after this season (1-based).
    fn grow(&mut self, year: u16, grid: &Grid, sp: &Species) -> usize {
        // 1. Light at every bud (pure map, parallel, collected in order).
        let mut light: Vec<u64> = self.buds.par_iter().with_min_len(512).map(|b| grid.light(self.nodes[b.node as usize].pos, sp)).collect();
        // 2. Shed starved branches. With `fol`, the light at every foliated shoot
        //    (same age rule as the deposit) counts too.
        let node_light: Vec<u64> = if sp.fol {
            let tz = self.top_z() as i64;
            self.nodes
                .par_iter()
                .with_min_len(1024)
                .enumerate()
                .map(|(i, nd)| {
                    let oldest = (year - 1).saturating_sub(sp.needle_years_at(tz - nd.pos[2] as i64));
                    if i > 0 && nd.born >= oldest { grid.light(nd.pos, sp) } else { 0 }
                })
                .collect()
        } else {
            Vec::new()
        };
        let shed = self.shed(year, sp, &mut light, &node_light);
        // 3. Borchert-Honda allocation of vigour, acropetal, integer. With `shade`
        //    each bud's light enters through L (full + K) / (L + K); the leader's
        //    light modifier below still uses the raw light.
        let alloc_light: Vec<u64> = if sp.shade_k_pm > 0 {
            let k = sp.shade_k_pm * sp.light_full / 1000;
            light.iter().map(|&l| l * (sp.light_full + k) / (l + k).max(1)).collect()
        } else {
            light.clone()
        };
        let (qm, ql, _) = self.gather(&alloc_light);
        let n = self.nodes.len();
        let lam = sp.lambda_pm;
        let mut vm = vec![0u128; n];
        let mut vl = vec![0u128; n];
        let split = |v: u128, m: u64, l: u64| -> (u128, u128) {
            let wm = lam * m as u128;
            let wl = (1000 - lam) * l as u128;
            if wm + wl == 0 {
                return (0, 0);
            }
            let a = v * wm / (wm + wl);
            (a, v - a)
        };
        let v0 = (qm[0] + ql[0]) as u128 * 1024;
        (vm[0], vl[0]) = split(v0, qm[0], ql[0]);
        for i in 1..n {
            let nd = &self.nodes[i];
            let p = nd.parent as usize;
            let q = qm[i] + ql[i];
            let v = if nd.main { vm[p] } else if ql[p] == 0 { 0 } else { vl[p] * q as u128 / ql[p] as u128 };
            (vm[i], vl[i]) = split(v, qm[i], ql[i]);
        }
        let bud_v: Vec<u128> = self
            .buds
            .iter()
            .zip(&alloc_light)
            .map(|(b, &l)| {
                let k = b.node as usize;
                if b.terminal { vm[k] } else if ql[k] == 0 { 0 } else { vl[k] * l as u128 / ql[k] as u128 }
            })
            .collect();
        // 4. Leader extension = species potential x light modifier; everything else
        //    scales with its vigour relative to the leader.
        let li = self.buds.iter().position(|b| b.order == 0 && b.terminal).expect("leader bud");
        let lmod = (light[li] * 1000 / sp.light_full).clamp(200, 1000) as i64;
        // Per-tree site vigour (integer hash of the tree key): lets a stand differentiate.
        let vig = (1000 - sp.vigour_spread_pm + mix64(self.key ^ 0x76) % (2 * sp.vigour_spread_pm + 1)) as i64;
        let leader_um = sp.potential_leader_um(year as i64 - 1) * lmod / 1000 * vig / 1000 * sp.leader_pm / 1000;
        let v_leader = bud_v[li].max(1);
        // trees-conifer-0011: lateral cap by depth below the leader tip (integer).
        let top_z = self.nodes[self.buds[li].node as usize].pos[2] as i64;
        // trees-conifer-0014: first-order limb birth year per node (forward pass:
        // parents precede children), only when the limb-age rule is on.
        let limb_born: Vec<u16> = if sp.limb_age_table.is_empty() {
            Vec::new()
        } else {
            let mut lb = vec![0u16; self.nodes.len()];
            for i in 1..self.nodes.len() {
                let nd = &self.nodes[i];
                let p = nd.parent as usize;
                lb[i] = if nd.order == 0 || self.nodes[p].order == 0 { nd.born } else { lb[p] };
            }
            lb
        };
        let base_xy = [self.nodes[0].pos[0] as i64, self.nodes[0].pos[1] as i64];
        let cap_of = |b: &Bud| -> i64 {
            let mut cap = sp.cap_um[b.order as usize];
            if b.order > 0 && !sp.reach_table.is_empty() {
                let p = self.nodes[b.node as usize].pos;
                let (dx, dy) = (p[0] as i64 - base_xy[0], p[1] as i64 - base_xy[1]);
                let reach_mm = ((dx * dx + dy * dy) as u64).isqrt() as i64 / 1000;
                cap = cap * piecewise(sp.reach_table, reach_mm) / 1000;
            }
            if b.order > 0 && !sp.limb_age_table.is_empty() {
                let age = year as i64 - limb_born[b.node as usize] as i64;
                cap = cap * piecewise(sp.limb_age_table, age) / 1000;
            }
            if !sp.cap_table.is_empty() && (!sp.cap_table_order1 || b.order == 1) {
                let depth = ((top_z - self.nodes[b.node as usize].pos[2] as i64) / 1000).max(0);
                return cap * piecewise(sp.cap_table, depth) / 1000;
            }
            if sp.cap_table_order1 && !sp.cap_table_hi.is_empty() {
                let depth = ((top_z - self.nodes[b.node as usize].pos[2] as i64) / 1000).max(0);
                return cap * piecewise(sp.cap_table_hi, depth) / 1000;
            }
            if sp.cap_top_pm == 0 {
                return cap;
            }
            let depth = ((top_z - self.nodes[b.node as usize].pos[2] as i64) / 1000).clamp(0, sp.cap_depth_mm);
            let pm = sp.cap_top_pm + (sp.cap_deep_pm - sp.cap_top_pm) * depth / sp.cap_depth_mm;
            cap * pm / 1000
        };
        // 5. Bud fate and shoot construction (parallel map, input order kept).
        let key = self.key;
        let nodes = &self.nodes;
        let fates: Vec<Fate> = self
            .buds
            .par_iter()
            .zip(bud_v.par_iter())
            .with_min_len(256)
            .map(|(b, &v)| {
                let len = if b.order == 0 && b.terminal { leader_um } else { ((v * leader_um as u128 / v_leader) as i64).min(cap_of(b)) };
                let roll = hash4(key, year as u64, b.id as u64, SALT_BREAK) % 1000;
                let can = len >= sp.min_shoot_um && (b.order == 0 && b.terminal || roll < sp.break_pm[b.order as usize]);
                if can {
                    let (a, c) = build_shoot(key, year, b, nodes[b.node as usize].pos, len, sp);
                    Fate::Grow(a, c)
                } else if b.order == 0 && b.terminal || b.dormant < sp.max_dormant {
                    Fate::Dormant
                } else {
                    Fate::Die
                }
            })
            .collect();
        // 6. Stitch in bud order: deterministic indices and bud ids.
        let old_buds = std::mem::take(&mut self.buds);
        let mut buds = Vec::with_capacity(old_buds.len() * 2);
        for (b, f) in old_buds.into_iter().zip(fates) {
            match f {
                Fate::Grow(nn, nb) => {
                    let base = self.nodes.len() as u32;
                    for x in nn {
                        let parent = match x.parent {
                            Parent::Existing(p) => p,
                            Parent::Local(l) => base + l,
                        };
                        self.nodes.push(Node { pos: x.pos, parent, radius: 0.0, born: year, order: x.order, main: x.main });
                    }
                    for x in nb {
                        buds.push(Bud {
                            id: self.next_bud,
                            node: base + x.node_local,
                            dir: x.dir,
                            order: x.order,
                            dormant: 0,
                            terminal: x.terminal,
                        });
                        self.next_bud += 1;
                    }
                }
                Fate::Dormant => buds.push(Bud { dormant: b.dormant.saturating_add(1), ..b }),
                Fate::Die => {}
            }
        }
        self.buds = buds;
        // 7. Pipe model radii (da Vinci exponent 2); wood never shrinks.
        let n = self.nodes.len();
        let mut area = vec![0f64; n];
        let mut has_child = vec![false; n];
        for i in 1..n {
            has_child[self.nodes[i].parent as usize] = true;
        }
        let tip = sp.tip_radius_m * sp.tip_radius_m;
        // `la_sa` > 0: sapwood from foliage (S5c `pipe`): each foliated shoot needs
        // needle area / LA:SA of sapwood below it; r^2 per metre of shoot.
        let pipe_r2_per_m = if sp.la_sa > 0.0 { sp.needle_area_per_m / sp.la_sa * 1e-4 / std::f64::consts::PI } else { 0.0 };
        let tz = self.top_z() as i64;
        for i in (0..n).rev() {
            let mut own = 0.0;
            if sp.la_sa > 0.0 {
                let nd = &self.nodes[i];
                let oldest = year.saturating_sub(sp.needle_years_at(tz - nd.pos[2] as i64));
                if i > 0 && nd.born > oldest {
                    let p = self.nodes[nd.parent as usize].pos;
                    let d = [(nd.pos[0] - p[0]) as f64, (nd.pos[1] - p[1]) as f64, (nd.pos[2] - p[2]) as f64];
                    area[i] += (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() * 1e-6 * pipe_r2_per_m;
                }
                if !has_child[i] && nd.born == year {
                    // New shoots are at least a bud-scale twig thick.
                    if sp.tip_floor_local {
                        own = tip;
                    } else {
                        area[i] = area[i].max(tip);
                    }
                }
            } else if !has_child[i] {
                area[i] += tip;
            }
            let r = if sp.tip_floor_local { area[i].max(own).sqrt() as f32 } else { area[i].sqrt() as f32 };
            if r > self.nodes[i].radius {
                self.nodes[i].radius = r;
            }
            if i > 0 {
                let p = self.nodes[i].parent as usize;
                area[p] += area[i];
            }
        }
        shed
    }

    pub fn stats(&self, year: u16, sp: &Species) -> TreeStats {
        let base = self.nodes[0].pos;
        let mut s = TreeStats { nodes: self.nodes.len(), buds: self.buds.len(), ..Default::default() };
        let mut best_dbh_z = i64::MAX;
        let tz = self.top_z() as i64;
        for nd in &self.nodes {
            if year.saturating_sub(nd.born) < sp.needle_years_at(tz - nd.pos[2] as i64) {
                s.foliage_nodes += 1;
            }
            let dz = (nd.pos[2] - base[2]) as f64 / 1e6;
            if nd.order == 0 {
                s.height_m = s.height_m.max(dz);
                let z = nd.pos[2] as i64 - base[2] as i64;
                if z >= 1_300_000 && z < best_dbh_z {
                    best_dbh_z = z;
                    s.dbh_cm = nd.radius as f64 * 200.0;
                }
            }
            let dx = (nd.pos[0] - base[0]) as f64 / 1e6;
            let dy = (nd.pos[1] - base[1]) as f64 / 1e6;
            s.crown_radius_m = s.crown_radius_m.max((dx * dx + dy * dy).sqrt());
        }
        s
    }
}

fn build_shoot(key: u64, year: u16, b: &Bud, start: [i32; 3], len: i64, sp: &Species) -> (Vec<NewNode>, Vec<NewBud>) {
    let y = year as u64;
    let bid = b.id as u64;
    let o = b.order as usize;
    let nseg = ((len + sp.seg_max_um - 1) / sp.seg_max_um).max(1);
    let seg = (len / nseg) as f64;
    let mut dir = b.dir;
    let mut p = [start[0] as f64, start[1] as f64, start[2] as f64];
    let mut nodes = Vec::with_capacity(nseg as usize);
    let mut buds = Vec::new();
    for s in 0..nseg as u64 {
        let j = [
            signed(hash4(key, y, bid, SALT_JITTER + 3 * s)),
            signed(hash4(key, y, bid, SALT_JITTER + 3 * s + 1)),
            signed(hash4(key, y, bid, SALT_JITTER + 3 * s + 2)),
        ];
        dir = add(dir, scale(j, sp.jitter[o]));
        if o == 0 {
            dir = add(dir, [0.0, 0.0, 0.4]);
        } else {
            dir[2] -= sp.droop[o];
        }
        dir = norm(dir);
        p = add(p, scale(dir, seg));
        if p[2] < GROUND_UM {
            // Branches that reach the ground run along it instead of into it.
            p[2] = GROUND_UM;
            dir[2] = dir[2].max(0.0);
            dir = norm(dir);
        }
        let pos = [p[0].round() as i32, p[1].round() as i32, p[2].round() as i32];
        p = [pos[0] as f64, pos[1] as f64, pos[2] as f64];
        nodes.push(NewNode {
            pos,
            parent: if s == 0 { Parent::Existing(b.node) } else { Parent::Local(s as u32 - 1) },
            order: b.order,
            main: if s == 0 { b.terminal } else { true },
        });
    }
    let tip = nseg as u32 - 1;
    if o > 0 && sp.ground_stop_um > 0 && p[2] <= sp.ground_stop_um as f64 {
        // trees-conifer-0014: a lateral tip on (or this close to) the ground sets no buds.
        return (nodes, buds);
    }
    buds.push(NewBud { node_local: tip, dir, order: b.order, terminal: true });
    if o == 0 {
        // Annual whorl of first-order branches at the leader tip.
        // Bud number grows with shoot vigour (preformation): weak leaders make few laterals.
        let k = (sp.whorl_min + hash4(key, y, bid, SALT_WHORL_N) % (sp.whorl_extra + 1)).min((len / sp.whorl_bud_um) as u64);
        let phase = hash4(key, y, bid, SALT_WHORL_PHASE) as u32;
        let (u, v) = basis(dir);
        let mut slot = 0u64;
        let lateral = |node_local: u32, phi: u32, slot: u64, buds: &mut Vec<NewBud>| {
            let h = hash4(key, y, bid, SALT_ANGLE + slot);
            let th = deg_to_bam(sp.whorl_angle_deg + 8.0 * signed(h));
            let (st, ct) = sincos_bam(th);
            let (sf, cf) = sincos_bam(phi);
            let side = add(scale(u, cf), scale(v, sf));
            buds.push(NewBud { node_local, dir: norm(add(scale(dir, ct), scale(side, st))), order: 1, terminal: false });
        };
        for i in 0..k {
            let jit = (signed(hash4(key, y, bid, SALT_ANGLE + 64 + i)) * 0.08 * 4_294_967_296.0 / k as f64) as i64 as u32;
            let phi = phase.wrapping_add((i * (u32::MAX as u64 / k)) as u32).wrapping_add(jit);
            lateral(tip, phi, slot, &mut buds);
            slot += 1;
        }
        // Weaker internodal branches along the annual shoot.
        let ni = if len >= sp.internodal_min_um { hash4(key, y, bid, SALT_INTERNODAL) % (sp.internodal_max + 1) } else { 0 };
        for i in 0..ni {
            let at = (nseg as u64 - 1) * (i + 1) / (ni + 1);
            if at as u32 == tip {
                continue;
            }
            let phi = hash4(key, y, bid, SALT_ANGLE + 128 + i) as u32;
            lateral(at as u32, phi, slot, &mut buds);
            slot += 1;
        }
    } else if o < 3 {
        // Planar fork at the tip: one lateral to each side in the horizontal plane.
        let mut h = cross([0.0, 0.0, 1.0], dir);
        if h[0] * h[0] + h[1] * h[1] + h[2] * h[2] < 1e-12 {
            h = [1.0, 0.0, 0.0];
        }
        let h = norm(h);
        // Two laterals on vigorous shoots, one (random side) on medium, none on weak.
        let sides: &[(u64, f64)] = if len >= sp.fork2_um {
            &[(0, 1.0), (1, -1.0)]
        } else if len >= sp.fork1_um {
            if hash4(key, y, bid, SALT_WHORL_N) & 1 == 0 { &[(0, 1.0)] } else { &[(1, -1.0)] }
        } else {
            &[]
        };
        for &(slot, sign) in sides {
            let a = deg_to_bam(sp.fork_angle_deg + 10.0 * signed(hash4(key, y, bid, SALT_ANGLE + slot)));
            let (sa, ca) = sincos_bam(a);
            buds.push(NewBud {
                node_local: tip,
                dir: norm(add(scale(dir, ca), scale(h, sign * sa))),
                order: b.order + 1,
                terminal: false,
            });
        }
    }
    (nodes, buds)
}

// ---------------------------------------------------------------- stand

/// Trees growing together under one light grid, plus captured neighbours.
pub struct Stand {
    pub trees: Vec<Tree>,
    pub neighbors: Vec<Neighbor>,
    /// Length of the grow process; neighbours are captured at its end.
    pub years_total: u16,
    pub grid: Grid,
    pub sp: Species,
    pub year: u16,
    pub shed_total: usize,
}

/// One member: (address, key, x um, y um).
pub type Member = (u64, u64, i32, i32);

/// S5's tree key derivation from a stand seed.
pub fn s5_key(seed: u64, address: u64) -> u64 {
    mix64(seed ^ mix64(address))
}

/// The light grid for members and neighbours. Without neighbours this is
/// exactly S5's grid (so S5 hashes reproduce).
fn make_grid(roots: &[(i32, i32)], neighbors: &[Neighbor], sp: &Species) -> Grid {
    let mut minx = roots.iter().map(|m| m.0 as i64).min().unwrap();
    let mut maxx = roots.iter().map(|m| m.0 as i64).max().unwrap();
    let mut miny = roots.iter().map(|m| m.1 as i64).min().unwrap();
    let mut maxy = roots.iter().map(|m| m.1 as i64).max().unwrap();
    let mut height = 26_000_000;
    for n in neighbors {
        let r = n.crown_r_mm * 1000;
        minx = minx.min(n.de_um - r);
        maxx = maxx.max(n.de_um + r);
        miny = miny.min(n.dn_um - r);
        maxy = maxy.max(n.dn_um + r);
        height = height.max(n.height_mm * 1000 + 1_000_000);
    }
    Grid::new([minx, miny], [maxx, maxy], height, sp.voxel_um)
}

impl Stand {
    /// growth@2: the pinned species table.
    pub fn new(members: &[Member], neighbors: Vec<Neighbor>, years_total: u16) -> Stand {
        Stand::with_species(members, neighbors, years_total, subalpine_fir())
    }

    /// Any species table (port test, climb experiments). Replayed states
    /// always use [`subalpine_fir`].
    pub fn with_species(members: &[Member], neighbors: Vec<Neighbor>, years_total: u16, sp: Species) -> Stand {
        let roots: Vec<(i32, i32)> = members.iter().map(|m| (m.2, m.3)).collect();
        let grid = make_grid(&roots, &neighbors, &sp);
        let trees = members.iter().map(|&(a, k, x, y)| Tree::new(a, k, x, y)).collect();
        Stand { trees, neighbors, years_total, grid, sp, year: 0, shed_total: 0 }
    }

    /// The spikes' `Stand::new(seed, members)`: keys from the seed, no neighbours.
    pub fn seeded(seed: u64, members: &[(u64, i32, i32)], sp: Species) -> Stand {
        let m: Vec<Member> = members.iter().map(|&(a, x, y)| (a, s5_key(seed, a), x, y)).collect();
        Stand::with_species(&m, Vec::new(), 0, sp)
    }

    /// Rebuild the (stateless) light grid after decoding trees.
    pub fn from_parts(trees: Vec<Tree>, neighbors: Vec<Neighbor>, years_total: u16, year: u16, shed_total: usize) -> Stand {
        let sp = subalpine_fir();
        let roots: Vec<(i32, i32)> = trees.iter().map(|t| (t.nodes[0].pos[0], t.nodes[0].pos[1])).collect();
        let grid = make_grid(&roots, &neighbors, &sp);
        Stand { trees, neighbors, years_total, grid, sp, year, shed_total }
    }

    pub fn step(&mut self) {
        let year = self.year + 1;
        let sp = &self.sp;
        let grid = &mut self.grid;
        grid.clear();
        {
            let g = &*grid;
            self.trees.par_iter().for_each(|t| {
                let tz = t.top_z() as i64;
                t.nodes[1..].par_iter().with_min_len(4096).for_each(|nd| {
                    let oldest = (year - 1).saturating_sub(sp.needle_years_at(tz - nd.pos[2] as i64));
                    if nd.born >= oldest {
                        // Foliage amount ~ shoot length (integer mm, Manhattan length).
                        let p = t.nodes[nd.parent as usize].pos;
                        let mm = ((nd.pos[0] - p[0]).unsigned_abs() + (nd.pos[1] - p[1]).unsigned_abs() + (nd.pos[2] - p[2]).unsigned_abs()) / 1000;
                        g.deposit(nd.pos, mm.max(1));
                    }
                })
            });
            // Captured neighbours at their age this season (integer adds commute
            // with the trees' deposits, so order does not matter).
            for n in &self.neighbors {
                let age = n.age_yr as i64 - (self.years_total as i64 - year as i64);
                if let Some((h, r)) = n.size_at(age, sp) {
                    let mut base_pm = sp.neighbor_crown_base_pm;
                    if sp.neighbor_base_c0_pm > 0 && !sp.neighbor_r_open.is_empty() {
                        let ro = piecewise(sp.neighbor_r_open, age).max(1) * 1000;
                        base_pm = (sp.neighbor_base_c0_pm - r * 1000 / ro).clamp(sp.neighbor_crown_base_pm, 600);
                    }
                    let zb = h * base_pm / 1000;
                    if sp.neighbor_mass_mm_per_m2 > 0 {
                        // Foliage = mass per m^2 x pi r^2 (pi as 355/113).
                        let total = sp.neighbor_mass_mm_per_m2 as u128 * 355 * (r as u128 * r as u128) / 113 / 1_000_000_000_000;
                        let r = if sp.neighbor_spread_pm > 0 { r * sp.neighbor_spread_pm / 1000 } else { r };
                        if sp.neighbor_layered {
                            g.deposit_cone_layered(n.de_um, n.dn_um, zb, h, r, total as u64);
                        } else {
                            let vox = g.cone_count(n.de_um, n.dn_um, zb, h, r) as u128;
                            let mm = if vox == 0 { 0 } else { (total / vox).min(u32::MAX as u128) as u32 };
                            g.deposit_cone(n.de_um, n.dn_um, zb, h, r, mm);
                        }
                    } else {
                        g.deposit_cone(n.de_um, n.dn_um, zb, h, r, sp.neighbor_foliage_mm);
                    }
                }
            }
        }
        grid.propagate();
        let g = &*grid;
        let shed: usize = self.trees.par_iter_mut().map(|t| t.grow(year, g, sp)).sum();
        self.shed_total += shed;
        self.year = year;
    }

    /// The spikes' blake3 over every tree (nodes and buds), for the port-fidelity test.
    pub fn spike_hash(&self) -> String {
        let mut h = blake3::Hasher::new();
        for t in &self.trees {
            h.update(&t.address.to_le_bytes());
            h.update(&encode_raw(t));
            for b in &t.buds {
                h.update(&b.id.to_le_bytes());
                h.update(&b.node.to_le_bytes());
                for c in b.dir {
                    h.update(&c.to_bits().to_le_bytes());
                }
                h.update(&[b.order, b.dormant, b.terminal as u8]);
            }
        }
        h.finalize().to_hex().to_string()
    }
}

// ---------------------------------------------------------------- encodings

/// In-memory layout, 24 bytes per node: pos i32x3, parent u32, radius f32, born u16, order u8, main u8.
pub fn encode_raw(t: &Tree) -> Vec<u8> {
    let mut v = Vec::with_capacity(t.nodes.len() * 24);
    for n in &t.nodes {
        for c in n.pos {
            v.extend_from_slice(&c.to_le_bytes());
        }
        v.extend_from_slice(&n.parent.to_le_bytes());
        v.extend_from_slice(&n.radius.to_le_bytes());
        v.extend_from_slice(&n.born.to_le_bytes());
        v.push(n.order);
        v.push(n.main as u8);
    }
    v
}

fn varint(v: &mut Vec<u8>, mut x: u64) {
    while x >= 0x80 {
        v.push((x as u8) | 0x80);
        x >>= 7;
    }
    v.push(x as u8);
}

/// Compact, lossy render format, field-separated streams: parent offset (varint),
/// position delta from parent quantized to 0.1 mm (i16 x 3), radius in 0.01 mm (u16),
/// born (u8), order|main (u8). Quantization is on absolute positions, so error stays
/// under 0.05 mm per axis and does not accumulate along a path.
pub fn encode_compact(t: &Tree) -> Vec<u8> {
    let q = |p: [i32; 3]| [(p[0] + 50).div_euclid(100), (p[1] + 50).div_euclid(100), (p[2] + 50).div_euclid(100)];
    let n = t.nodes.len();
    let (mut s_par, mut s_pos, mut s_rad, mut s_born, mut s_ord) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let base = q(t.nodes[0].pos);
    for c in base {
        s_pos.extend_from_slice(&c.to_le_bytes());
    }
    for i in 1..n {
        let nd = &t.nodes[i];
        varint(&mut s_par, (i as u32 - nd.parent) as u64);
        let a = q(nd.pos);
        let b = q(t.nodes[nd.parent as usize].pos);
        for k in 0..3 {
            let d = (a[k] - b[k]).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            s_pos.extend_from_slice(&d.to_le_bytes());
        }
        let r = ((nd.radius as f64) * 100_000.0).round().min(65535.0) as u16;
        s_rad.extend_from_slice(&r.to_le_bytes());
        s_born.push(nd.born.min(255) as u8);
        s_ord.push(nd.order | ((nd.main as u8) << 7));
    }
    let mut v = Vec::new();
    for s in [s_par, s_pos, s_rad, s_born, s_ord] {
        v.extend_from_slice(&(s.len() as u32).to_le_bytes());
        v.extend_from_slice(&s);
    }
    v
}

/// Segments for plotting: x0 y0 z0 x1 y1 z1 radius order age, f32 each, metres.
pub fn encode_segments(t: &Tree, year: u16) -> Vec<u8> {
    let mut v = Vec::with_capacity(t.nodes.len() * 36);
    for n in &t.nodes[1..] {
        let p = t.nodes[n.parent as usize].pos;
        let vals = [
            p[0] as f32 / 1e6,
            p[1] as f32 / 1e6,
            p[2] as f32 / 1e6,
            n.pos[0] as f32 / 1e6,
            n.pos[1] as f32 / 1e6,
            n.pos[2] as f32 / 1e6,
            n.radius,
            n.order as f32,
            (year - n.born) as f32,
        ];
        for x in vals {
            v.extend_from_slice(&x.to_le_bytes());
        }
    }
    v
}

/// S5's stand seed.
pub const S5_SEED: u64 = 0x0571_7ee5;

/// S5's square stand of n x n trees at the given spacing, centred on the
/// origin: (address, x, y) per member, for [`Stand::seeded`] with [`S5_SEED`].
pub fn square_stand(address: u64, n: i32, spacing_um: i32) -> Vec<(u64, i32, i32)> {
    let mut members = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let a = address.wrapping_mul(1000) + (j * n + i) as u64;
            // Planting jitter up to +/- 0.4 m (none for a single tree), from the address.
            let (jx, jy) = if n > 1 { ((mix64(a ^ 1) % 800_001) as i32 - 400_000, (mix64(a ^ 2) % 800_001) as i32 - 400_000) } else { (0, 0) };
            let x = (i - (n - 1) / 2) * spacing_um + jx;
            let y = (j - (n - 1) / 2) * spacing_um + jy;
            members.push((a, x, y));
        }
    }
    members
}

// ---------------------------------------------------------------- engine glue

/// Tree key of a grown object: its placement cell words and index, and the
/// event's salt. The layer id is deliberately left out (the name to u16
/// table is provisional, spec open question 4).
pub fn tree_key(cell_words: [u32; 3], index: u32, salt: u32) -> u64 {
    let h = mix64(0x7472_6565_7331 ^ salt as u64);
    let h = mix64(h ^ cell_words[0] as u64 ^ (cell_words[1] as u64) << 32);
    let h = mix64(h ^ cell_words[2] as u64 ^ (index as u64) << 32);
    mix64(h)
}

const MAGIC: &[u8; 4] = b"TCG2";

/// Canonical state encoding (integer-only; f32 radii and f64 bud directions
/// as their IEEE bit patterns, which are exact integers). `state_hash` is
/// BLAKE3 of these bytes. Layout, little endian: magic, years_total u16,
/// year u16, shed_total u64, neighbours (u32 count; de, dn, height, crown_r
/// i64, species u8, age u32), trees (u32 count; address u64, key u64,
/// next_bud u32, nodes u32 count + 24 B each as [`encode_raw`], buds u32
/// count + 35 B each: id u32, node u32, dir 3 x u64 bits, order, dormant,
/// terminal u8).
pub fn encode_state(s: &Stand) -> Vec<u8> {
    let nodes: usize = s.trees.iter().map(|t| t.nodes.len()).sum();
    let buds: usize = s.trees.iter().map(|t| t.buds.len()).sum();
    let mut v = Vec::with_capacity(32 + s.neighbors.len() * 37 + nodes * 24 + buds * 35 + s.trees.len() * 28);
    v.extend_from_slice(MAGIC);
    v.extend_from_slice(&s.years_total.to_le_bytes());
    v.extend_from_slice(&s.year.to_le_bytes());
    v.extend_from_slice(&(s.shed_total as u64).to_le_bytes());
    v.extend_from_slice(&(s.neighbors.len() as u32).to_le_bytes());
    for n in &s.neighbors {
        for x in [n.de_um, n.dn_um, n.height_mm, n.crown_r_mm] {
            v.extend_from_slice(&x.to_le_bytes());
        }
        v.push(n.species);
        v.extend_from_slice(&n.age_yr.to_le_bytes());
    }
    v.extend_from_slice(&(s.trees.len() as u32).to_le_bytes());
    for t in &s.trees {
        v.extend_from_slice(&t.address.to_le_bytes());
        v.extend_from_slice(&t.key.to_le_bytes());
        v.extend_from_slice(&t.next_bud.to_le_bytes());
        v.extend_from_slice(&(t.nodes.len() as u32).to_le_bytes());
        v.extend_from_slice(&encode_raw(t));
        v.extend_from_slice(&(t.buds.len() as u32).to_le_bytes());
        for b in &t.buds {
            v.extend_from_slice(&b.id.to_le_bytes());
            v.extend_from_slice(&b.node.to_le_bytes());
            for c in b.dir {
                v.extend_from_slice(&c.to_bits().to_le_bytes());
            }
            v.extend_from_slice(&[b.order, b.dormant, b.terminal as u8]);
        }
    }
    v
}

struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let s = self.b.get(self.i..self.i + n).ok_or("truncated growth state")?;
        self.i += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }
    fn u64(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }
}

pub fn decode_state(b: &[u8]) -> Result<Stand, String> {
    let mut r = Reader { b, i: 0 };
    if r.take(4)? != MAGIC {
        return Err("not a trees-conifer/growth@2 state".into());
    }
    let years_total = r.u16()?;
    let year = r.u16()?;
    let shed_total = r.u64()? as usize;
    let mut neighbors = Vec::new();
    for _ in 0..r.u32()? {
        let (de_um, dn_um, height_mm, crown_r_mm) = (r.u64()? as i64, r.u64()? as i64, r.u64()? as i64, r.u64()? as i64);
        neighbors.push(Neighbor { de_um, dn_um, height_mm, crown_r_mm, species: r.u8()?, age_yr: r.u32()? });
    }
    let mut trees = Vec::new();
    for _ in 0..r.u32()? {
        let (address, key, next_bud) = (r.u64()?, r.u64()?, r.u32()?);
        let n = r.u32()? as usize;
        let mut nodes = Vec::with_capacity(n);
        for _ in 0..n {
            let pos = [r.u32()? as i32, r.u32()? as i32, r.u32()? as i32];
            let parent = r.u32()?;
            let radius = f32::from_bits(r.u32()?);
            let born = r.u16()?;
            let order = r.u8()?;
            let main = r.u8()? != 0;
            nodes.push(Node { pos, parent, radius, born, order, main });
        }
        let nb = r.u32()? as usize;
        let mut buds = Vec::with_capacity(nb);
        for _ in 0..nb {
            let id = r.u32()?;
            let node = r.u32()?;
            let dir = [f64::from_bits(r.u64()?), f64::from_bits(r.u64()?), f64::from_bits(r.u64()?)];
            let (order, dormant, terminal) = (r.u8()?, r.u8()?, r.u8()? != 0);
            buds.push(Bud { id, node, dir, order, dormant, terminal });
        }
        if nodes.is_empty() {
            return Err("tree without nodes".into());
        }
        trees.push(Tree { address, key, nodes, buds, next_bud });
    }
    if r.i != b.len() || trees.is_empty() {
        return Err("bad growth state length".into());
    }
    Ok(Stand::from_parts(trees, neighbors, years_total, year, shed_total))
}
