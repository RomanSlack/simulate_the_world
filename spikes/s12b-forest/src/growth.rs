//! S12 copy of the S5c growth code (spikes/s5c-crown-density/src/lib.rs at 2adc354, branch
//! worktree-agent-a347950d40aa2e42e), with the arch/render modules removed and Clone derives
//! added. Not modified otherwise. (S12 first used S5b at d204f66; switched 2026-12-11.)
//! Spike S5: deterministic year-by-year growth of a subalpine fir (Abies lasiocarpa)
//! with light competition, after Palubicki et al. 2009 (self-organizing trees,
//! shadow propagation, Borchert-Honda resource allocation) and the pipe model.
//!
//! Determinism rules (see README):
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

pub const SIM_VERSION: &str = "trees-conifer/growth@s5c.0";


/// S5b realism changes, each switchable so every attempt can be scored against the same
/// baseline in one binary. All off = S5 exactly (same structure hash).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cfg {
    /// Render needles explicitly from shoots (render time only, never stored).
    pub needles: bool,
    /// Year-to-year weather variation of growth (stand-wide integer climate series).
    pub weather: bool,
    /// Shed branches stay on the tree as dead snags until they decay.
    pub dead_persist: bool,
    /// Reiteration: dormant buds on old shoots refoliate the interior when light allows.
    pub reiteration: bool,
    /// Crown shape: measured branch angles and sag of old branches.
    pub crown: bool,
    /// Damage: leader loss and replacement by an upturned lateral (forks, crooks).
    pub damage: bool,
    /// Needle retention 14 instead of 10 years (genus Abies "up to 16", UNVERIFIED for AF).
    pub retention: bool,
    /// S5c: a branch's light balance counts every foliated shoot it carries, not only its
    /// buds (needles photosynthesize along the whole retained shoot, not at the bud).
    pub fol: bool,
    /// S5c: shade-tolerant shoot growth: the light that drives a bud's vigour saturates
    /// (L (1 + K) / (L + K)), so shaded buds still flush short shoots.
    pub shade: bool,
    /// S5c render only: shoot silhouette width from needle area x STAR instead of the S5 band.
    pub star: bool,
    /// S5c: pipe model from foliage: each year's foliage needs sapwood at the published
    /// leaf area to sapwood area ratio, instead of a fixed pipe per shoot tip.
    pub pipe: bool,
}

impl Cfg {
    pub fn parse(s: &str) -> Cfg {
        let mut c = Cfg::default();
        for f in s.split(',').map(|x| x.trim()).filter(|x| !x.is_empty() && *x != "base") {
            match f {
                "needles" => c.needles = true,
                "weather" => c.weather = true,
                "dead" => c.dead_persist = true,
                "reit" => c.reiteration = true,
                "crown" => c.crown = true,
                "damage" => c.damage = true,
                "ret" => c.retention = true,
                "fol" => c.fol = true,
                "shade" => c.shade = true,
                "star" => c.star = true,
                "pipe" => c.pipe = true,
                _ => panic!("unknown feature {f}"),
            }
        }
        c
    }
    pub fn name(&self) -> String {
        let mut v = Vec::new();
        for (on, n) in [
            (self.needles, "needles"),
            (self.weather, "weather"),
            (self.dead_persist, "dead"),
            (self.reiteration, "reit"),
            (self.crown, "crown"),
            (self.damage, "damage"),
            (self.retention, "ret"),
            (self.fol, "fol"),
            (self.shade, "shade"),
            (self.star, "star"),
            (self.pipe, "pipe"),
        ] {
            if on {
                v.push(n);
            }
        }
        if v.is_empty() { "base".into() } else { v.join(",") }
    }
}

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
const SALT_DECAY: u64 = 5;
const SALT_WEATHER: u64 = 6;
const SALT_REIT: u64 = 7;
const SALT_LEADER: u64 = 8;
const SALT_FORK: u64 = 9;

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

#[derive(Clone)]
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
    pub cfg: Cfg,
    /// Needle model (render time and leaf area): length, width (m), needles per m of shoot.
    pub needle_len_m: f64,
    pub needle_w_m: f64,
    pub needles_per_m: f64,
    /// Dead wood decay before it falls: stub on the stem, rest of a first-order limb,
    /// finer twigs (years; each branch adds up to half again from its hash).
    pub dead_stub_years: u16,
    pub dead_limb_years: u16,
    pub dead_twig_years: u16,
    /// Weather: AR(1) growth factor, per mille: x_t = phi x_(t-1) + amp e_t, e_t uniform
    /// in [-1000, 1000]; factor = 1000 + x_t, clamped to [300, 1700].
    pub wx_phi_pm: i64,
    pub wx_amp_pm: i64,
    /// Reiteration: per-year chance (per 10,000) that a live branch node of eligible age
    /// sprouts a new lateral bud, if its light is at least `reit_light_pm` of full.
    pub reit_p: u64,
    pub reit_light_pm: u64,
    pub reit_age: (u16, u16),
    /// Damage: per-year chance (per mille) of leader loss; chance (per mille) that two
    /// laterals take over (fork) instead of one.
    pub leader_loss_pm: u64,
    pub fork_pm: u64,
    /// S5c "shade": half-saturation light of shoot vigour, per mille of full light.
    pub shade_k_pm: u64,
    /// S5c "star": shoot silhouette to total needle area ratio, sun and shade shoots, and
    /// total / projected needle area.
    pub star_sun: f64,
    pub star_shade: f64,
    pub total_over_proj: f64,
    /// S5c "pipe": projected leaf area per sapwood area, m^2 per cm^2.
    pub la_sa_m2_per_cm2: f64,
}

/// Subalpine fir. Sources and calibration notes in README.md.
pub fn subalpine_fir() -> Species {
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
        cfg: Cfg::default(),
        needle_len_m: 0.020,
        needle_w_m: 0.0014,
        needles_per_m: 1200.0,
        dead_stub_years: 40,
        dead_limb_years: 20,
        dead_twig_years: 6,
        wx_phi_pm: 400,
        wx_amp_pm: 400,
        reit_p: 150,
        reit_light_pm: 150,
        reit_age: (3, 20),
        leader_loss_pm: 20,
        fork_pm: 150,
        shade_k_pm: 100,
        star_sun: 0.28, // S5c e18: Abies STAR (Stenberg 1996); 0.16 was a Pinus value
        star_shade: 0.28,
        total_over_proj: 3.21,
        la_sa_m2_per_cm2: 0.33,
    }
}

/// Stand-wide growth factor for a year (per mille), a pure function of (seed, year):
/// the same weather for every tree of a stand, different every year.
pub fn weather_pm(seed: u64, year: u16, sp: &Species) -> i64 {
    let mut x: i64 = 0;
    for t in 1..=year as u64 {
        let e = (hash4(seed, t, 0, SALT_WEATHER) % 2001) as i64 - 1000;
        x = x * sp.wx_phi_pm / 1000 + e * sp.wx_amp_pm / 1000;
    }
    (1000 + x).clamp(300, 1700)
}

impl Species {
    /// One-sided needle area per metre of foliated shoot, m^2. The S5 baseline has no
    /// needle model and assumed 0.05 m^2/m (S5 README); with `needles` the area follows
    /// from the needle model.
    pub fn needle_area_per_m(&self) -> f64 {
        if self.cfg.needles { self.needles_per_m * self.needle_len_m * self.needle_w_m } else { 0.05 }
    }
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
    /// Dead wood kept on the tree (S5b "dead"); never true in the S5 baseline.
    pub dead: bool,
    /// Year the wood died (only meaningful when dead).
    pub died: u16,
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

#[derive(Clone)]
pub struct Tree {
    pub address: u64,
    /// Hash key: mix of layer seed and address.
    pub key: u64,
    pub nodes: Vec<Node>,
    pub buds: Vec<Bud>,
    pub next_bud: u32,
    /// Diagnostics (measurement only, never hashed, never read by growth):
    /// [buds that died after too many dormant years, branches shed, nodes removed by shedding].
    pub diag: [u64; 3],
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
    pub fn new(address: u64, seed: u64, x: i32, y: i32) -> Tree {
        Tree {
            address,
            key: mix64(seed ^ mix64(address)),
            nodes: vec![Node { pos: [x, y, 0], parent: u32::MAX, radius: 0.0, born: 0, order: 0, main: true, dead: false, died: 0 }],
            buds: vec![Bud { id: 0, node: 0, dir: [0.0, 0.0, 1.0], order: 0, dormant: 0, terminal: true }],
            next_bud: 1,
            diag: [0; 3],
        }
    }

    /// Basipetal pass: light flowing toward the base, split into main (same axis) and
    /// lateral shares at each node, plus subtree node counts. Integer, sequential.
    fn gather(&self, bud_light: &[u64]) -> (Vec<u64>, Vec<u64>, Vec<u32>) {
        let n = self.nodes.len();
        let mut qm = vec![0u64; n];
        let mut ql = vec![0u64; n];
        // Dead wood (S5b "dead") collects no light and does not count toward a branch's
        // upkeep; in the baseline every node is alive, so this is S5's count.
        let mut cnt: Vec<u32> = self.nodes.iter().map(|nd| !nd.dead as u32).collect();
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
            // S5c "fol": add the light collected by retained foliage, summed basipetally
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
                && !nd.dead
                && year.saturating_sub(nd.born) >= sp.shed_min_age
                && (qm[i] + ql[i]) * 1000 < cnt[i] as u64 * sp.shed_pm * sp.light_full
            {
                dead[i] = true;
                shed += 1;
            }
        }
        if sp.cfg.dead_persist {
            // Starved branches die in place and keep their wood; dead wood falls in pieces
            // as it decays: twigs first, then limbs, the stub on the stem last.
            let mut fall = vec![false; n];
            let mut any = false;
            for i in 1..n {
                let p = self.nodes[i].parent as usize;
                if fall[p] {
                    fall[i] = true;
                    continue;
                }
                if dead[i] && !self.nodes[i].dead {
                    self.nodes[i].dead = true;
                    self.nodes[i].died = year;
                }
                let nd = &self.nodes[i];
                if nd.dead {
                    let limit = if nd.order == 1 && self.nodes[p].order == 0 {
                        sp.dead_stub_years
                    } else if nd.order == 1 {
                        sp.dead_limb_years
                    } else {
                        sp.dead_twig_years
                    };
                    // Per-branch spread of decay time from the hash of (tree, node birth, index).
                    let extra = (hash4(self.key, nd.born as u64, i as u64, SALT_DECAY) % (limit as u64 / 2 + 1)) as u16;
                    if year.saturating_sub(nd.died) >= limit + extra {
                        fall[i] = true;
                        any = true;
                    }
                }
            }
            if !any {
                // Buds on newly dead wood are gone even when no wood falls this year.
                let keep: Vec<bool> = self.buds.iter().map(|b| !self.nodes[b.node as usize].dead).collect();
                if keep.iter().all(|&k| k) {
                    return shed;
                }
                let mut buds = Vec::with_capacity(self.buds.len());
                let mut light = Vec::with_capacity(self.buds.len());
                for ((b, &l), k) in self.buds.iter().zip(bud_light.iter()).zip(keep) {
                    if k {
                        buds.push(b.clone());
                        light.push(l);
                    }
                }
                self.buds = buds;
                *bud_light = light;
                return shed;
            }
            let dead_wood: Vec<bool> = self.nodes.iter().map(|nd| nd.dead).collect();
            self.compact(&fall, &dead_wood, bud_light);
            return shed;
        }
        if shed == 0 {
            return 0;
        }
        self.diag[1] += shed as u64;
        self.diag[2] += dead.iter().filter(|&&d| d).count() as u64;
        self.compact(&dead.clone(), &dead, bud_light);
        shed
    }

    /// Remove nodes flagged in `remove` (a flagged node's subtree must be flagged too) and
    /// buds on nodes flagged in `drop_buds`; indices are renumbered in order.
    fn compact(&mut self, remove: &[bool], drop_buds: &[bool], bud_light: &mut Vec<u64>) {
        let n = self.nodes.len();
        let dead = remove;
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
            if !dead[b.node as usize] && !drop_buds[b.node as usize] {
                let mut b = b.clone();
                b.node = remap[b.node as usize];
                buds.push(b);
                light.push(l);
            }
        }
        self.buds = buds;
        *bud_light = light;
    }

    /// One growing season. `year` is the tree's age after this season (1-based).
    fn grow(&mut self, year: u16, grid: &Grid, sp: &Species, wx_pm: i64) -> usize {
        // 0. Damage (S5b "damage"): the leader bud dies (frost, snow, insects, browsing);
        //    one lateral of the top whorl turns up and takes over, sometimes two (fork).
        if sp.cfg.damage && year > 8 && hash4(self.key, year as u64, 0, SALT_LEADER) % 1000 < sp.leader_loss_pm {
            if let Some(li) = self.buds.iter().position(|b| b.order == 0 && b.terminal) {
                let tip = self.buds[li].node;
                let mut cands: Vec<(u64, usize)> = self
                    .buds
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| b.order == 1 && b.node == tip)
                    .map(|(i, b)| (hash4(self.key, year as u64, b.id as u64, SALT_LEADER), i))
                    .collect();
                if !cands.is_empty() {
                    cands.sort();
                    let take = if cands.len() >= 2 && hash4(self.key, year as u64, 1, SALT_FORK) % 1000 < sp.fork_pm { 2 } else { 1 };
                    for &(_, i) in cands.iter().rev().take(take) {
                        let b = &mut self.buds[i];
                        b.order = 0;
                        b.terminal = true;
                    }
                    self.buds.remove(li);
                }
            }
        }
        // 1. Light at every bud (pure map, parallel, collected in order).
        let mut light: Vec<u64> = self.buds.par_iter().with_min_len(512).map(|b| grid.light(self.nodes[b.node as usize].pos, sp)).collect();
        // 2. Shed starved branches.
        let node_light: Vec<u64> = if sp.cfg.fol {
            // Foliage present during this season's light pass (same rule as the deposit).
            let oldest = (year - 1).saturating_sub(sp.needle_years);
            self.nodes
                .par_iter()
                .with_min_len(1024)
                .enumerate()
                .map(|(i, nd)| if i > 0 && nd.born >= oldest && !nd.dead { grid.light(nd.pos, sp) } else { 0 })
                .collect()
        } else {
            Vec::new()
        };
        let shed = self.shed(year, sp, &mut light, &node_light);
        // 3. Borchert-Honda allocation of vigour, acropetal, integer.
        //    S5c "shade": each bud's light enters the allocation through a saturating
        //    response L (1 + K) / (L + K) (integer), the leader's light modifier is unchanged.
        let alloc_light: Vec<u64> = if sp.cfg.shade {
            let k = sp.shade_k_pm * sp.light_full / 1000;
            light.iter().map(|&l| l * (sp.light_full + k) / (l + k).max(1)).collect()
        } else {
            light.clone()
        };
        let light_for_alloc = &alloc_light;
        let (qm, ql, _) = self.gather(light_for_alloc);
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
            .zip(light_for_alloc)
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
        let leader_um = sp.potential_leader_um(year as i64 - 1) * lmod / 1000 * vig / 1000 * wx_pm / 1000;
        let v_leader = bud_v[li].max(1);
        // 5. Bud fate and shoot construction (parallel map, input order kept).
        let key = self.key;
        let nodes = &self.nodes;
        let fates: Vec<Fate> = self
            .buds
            .par_iter()
            .zip(bud_v.par_iter())
            .with_min_len(256)
            .map(|(b, &v)| {
                let len = if b.order == 0 && b.terminal {
                    leader_um
                } else {
                    ((v * leader_um as u128 / v_leader) as i64).min(sp.cap_um[b.order as usize])
                };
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
                        self.nodes.push(Node { pos: x.pos, parent, radius: 0.0, born: year, order: x.order, main: x.main, dead: false, died: 0 });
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
                Fate::Die => self.diag[0] += 1,
            }
        }
        self.buds = buds;
        // 6b. Reiteration (S5b "reit"): latent buds on live first- and second-order wood
        //     of eligible age break where the light allows, refoliating the crown interior.
        //     Eligibility is integer (age, hash roll, light table); new buds are appended
        //     in node order, so ids stay deterministic.
        if sp.cfg.reiteration {
            let n_old = self.nodes.len();
            for i in 1..n_old {
                let nd = &self.nodes[i];
                if nd.dead || nd.order == 0 || nd.order >= 3 || nd.born == year {
                    continue;
                }
                let age = year - nd.born;
                if age < sp.reit_age.0 || age > sp.reit_age.1 {
                    continue;
                }
                let h = hash4(self.key, year as u64, i as u64, SALT_REIT);
                if h % 10_000 >= sp.reit_p {
                    continue;
                }
                if grid.light(nd.pos, sp) * 1000 < sp.reit_light_pm * sp.light_full {
                    continue;
                }
                let pp = self.nodes[nd.parent as usize].pos;
                let d = norm([(nd.pos[0] - pp[0]) as f64, (nd.pos[1] - pp[1]) as f64, (nd.pos[2] - pp[2]) as f64]);
                let mut side = cross([0.0, 0.0, 1.0], d);
                if side[0] * side[0] + side[1] * side[1] < 1e-12 {
                    side = [1.0, 0.0, 0.0];
                }
                let s = if (h >> 32) & 1 == 0 { 1.0 } else { -1.0 };
                let (sa, ca) = sincos_bam(deg_to_bam(55.0));
                let dir = norm(add(scale(d, ca), scale(norm(side), s * sa)));
                self.buds.push(Bud { id: self.next_bud, node: i as u32, dir, order: nd.order + 1, dormant: 0, terminal: false });
                self.next_bud += 1;
            }
        }
        // 7. Pipe model radii (da Vinci exponent 2); wood never shrinks.
        let n = self.nodes.len();
        let mut area = vec![0f64; n];
        let mut has_child = vec![false; n];
        for i in 1..n {
            has_child[self.nodes[i].parent as usize] = true;
        }
        let tip = sp.tip_radius_m * sp.tip_radius_m;
        // S5c "pipe": r^2 of sapwood per metre of foliated shoot (needle area / LA:SA / pi).
        let pipe_r2_per_m = sp.needle_area_per_m() / sp.la_sa_m2_per_cm2 * 1e-4 / std::f64::consts::PI;
        let oldest = year.saturating_sub(sp.needle_years);
        for i in (0..n).rev() {
            if sp.cfg.pipe {
                let nd = &self.nodes[i];
                if i > 0 && !nd.dead && nd.born > oldest {
                    let p = self.nodes[nd.parent as usize].pos;
                    let d = [(nd.pos[0] - p[0]) as f64, (nd.pos[1] - p[1]) as f64, (nd.pos[2] - p[2]) as f64];
                    area[i] += (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() * 1e-6 * pipe_r2_per_m;
                }
                if !has_child[i] && self.nodes[i].born == year {
                    // New shoots are at least a bud-scale twig thick.
                    area[i] = area[i].max(tip);
                }
            } else if !has_child[i] && !self.nodes[i].dead {
                // Dead tips carry no active pipes (their wood stays, as heartwood would).
                area[i] += tip;
            }
            let r = area[i].sqrt() as f32;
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
        for nd in &self.nodes {
            if year.saturating_sub(nd.born) < sp.needle_years {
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

pub struct Stand {
    pub trees: Vec<Tree>,
    pub grid: Grid,
    pub sp: Species,
    pub year: u16,
    pub shed_total: usize,
    /// Wall seconds spent in the shared light grid and in per-tree growth (measurement only,
    /// never read by the simulation).
    pub secs_grid: f64,
    pub secs_trees: f64,
    pub seed: u64,
}

impl Stand {
    pub fn new(seed: u64, members: &[(u64, i32, i32)]) -> Stand {
        Stand::with_cfg(seed, members, Cfg::default())
    }

    pub fn with_cfg(seed: u64, members: &[(u64, i32, i32)], cfg: Cfg) -> Stand {
        let mut sp = subalpine_fir();
        sp.cfg = cfg;
        if cfg.retention {
            sp.needle_years = 14;
        }
        if cfg.crown {
            // Denser lateral sprays: AF branch tips ramify into flat, much-branched sprays
            // (Silvics "dense, narrow crown"); S5 broke only 70% / 45% of order-2/3 buds.
            sp.break_pm = [1000, 950, 900, 750];
        }
        // Exploration only (never set in logged runs unless the log says so):
        // S5C_SET="shed_pm=5,min_shoot_um=3000" overrides species parameters.
        if let Ok(set) = std::env::var("S5C_SET") {
            for kv in set.split(',').filter(|x| !x.is_empty()) {
                let (k, v) = kv.split_once('=').expect("S5C_SET k=v");
                let n: i64 = v.parse().expect("integer value");
                match k {
                    "shed_pm" => sp.shed_pm = n as u64,
                    "min_shoot_um" => sp.min_shoot_um = n,
                    "max_dormant" => sp.max_dormant = n as u8,
                    "needle_years" => sp.needle_years = n as u16,
                    "tau_step_mm" => sp.tau_step_mm = n as u64,
                    "shed_min_age" => sp.shed_min_age = n as u16,
                    "break2" => sp.break_pm[2] = n as u64,
                    "break3" => sp.break_pm[3] = n as u64,
                    "cap1" => sp.cap_um[1] = n,
                    "cap2" => sp.cap_um[2] = n,
                    "cap3" => sp.cap_um[3] = n,
                    "fork1_um" => sp.fork1_um = n,
                    "fork2_um" => sp.fork2_um = n,
                    "shade_k_pm" => sp.shade_k_pm = n as u64,
                    "star_sun_pm" => sp.star_sun = n as f64 / 1000.0,
                    _ => panic!("unknown S5C_SET key {k}"),
                }
            }
        }
        let minx = members.iter().map(|m| m.1 as i64).min().unwrap();
        let maxx = members.iter().map(|m| m.1 as i64).max().unwrap();
        let miny = members.iter().map(|m| m.2 as i64).min().unwrap();
        let maxy = members.iter().map(|m| m.2 as i64).max().unwrap();
        let grid = Grid::new([minx, miny], [maxx, maxy], 26_000_000, sp.voxel_um);
        let trees = members.iter().map(|&(a, x, y)| Tree::new(a, seed, x, y)).collect();
        Stand { trees, grid, sp, year: 0, shed_total: 0, secs_grid: 0.0, secs_trees: 0.0, seed }
    }

    pub fn step(&mut self) {
        let year = self.year + 1;
        let sp = &self.sp;
        let grid = &mut self.grid;
        let t0 = std::time::Instant::now();
        grid.clear();
        {
            let g = &*grid;
            let oldest = (year - 1).saturating_sub(sp.needle_years);
            self.trees.par_iter().for_each(|t| {
                t.nodes[1..].par_iter().with_min_len(4096).for_each(|nd| {
                    if nd.born >= oldest && !nd.dead {
                        // Foliage amount ~ shoot length (integer mm, Manhattan length).
                        let p = t.nodes[nd.parent as usize].pos;
                        let mm = ((nd.pos[0] - p[0]).unsigned_abs() + (nd.pos[1] - p[1]).unsigned_abs() + (nd.pos[2] - p[2]).unsigned_abs()) / 1000;
                        g.deposit(nd.pos, mm.max(1));
                    }
                })
            });
        }
        grid.propagate();
        let t1 = std::time::Instant::now();
        self.secs_grid += (t1 - t0).as_secs_f64();
        let g = &*grid;
        let wx = if sp.cfg.weather { weather_pm(self.seed, year, sp) } else { 1000 };
        let shed: usize = self.trees.par_iter_mut().map(|t| t.grow(year, g, sp, wx)).sum();
        self.shed_total += shed;
        self.secs_trees += t1.elapsed().as_secs_f64();
        self.year = year;
    }

    /// blake3 over the canonical encoding of every tree (nodes and buds).
    pub fn hash(&self) -> String {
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
        v.push(n.main as u8 | (n.dead as u8) << 1); // dead bit is 0 in the S5 baseline
        if n.dead {
            v.extend_from_slice(&n.died.to_le_bytes());
        }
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

// ---------------------------------------------------------------- event log entry

/// One "grow" event (ADR 0007): the inputs that reproduce a grown stand, not its geometry.
#[derive(Clone, Debug, PartialEq)]
pub struct GrowEvent {
    /// Address of the stand (patch) the event is keyed by.
    pub address: u64,
    pub sim: String,
    pub species: String,
    pub seed: u64,
    pub years: u16,
    /// (tree address, x, y in micrometres relative to the patch origin)
    pub members: Vec<(u64, i32, i32)>,
}

impl GrowEvent {
    pub fn to_json(&self) -> String {
        let m: Vec<String> = self.members.iter().map(|(a, x, y)| format!("[{a},{x},{y}]")).collect();
        format!(
            "{{\"address\":{},\"kind\":\"grow\",\"sim\":\"{}\",\"species\":\"{}\",\"seed\":{},\"years\":{},\"members\":[{}]}}",
            self.address,
            self.sim,
            self.species,
            self.seed,
            self.years,
            m.join(",")
        )
    }
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(&self.address.to_le_bytes());
        for s in [&self.sim, &self.species] {
            v.push(s.len() as u8);
            v.extend_from_slice(s.as_bytes());
        }
        v.extend_from_slice(&self.seed.to_le_bytes());
        v.extend_from_slice(&self.years.to_le_bytes());
        varint(&mut v, self.members.len() as u64);
        for &(a, x, y) in &self.members {
            v.extend_from_slice(&a.to_le_bytes());
            v.extend_from_slice(&x.to_le_bytes());
            v.extend_from_slice(&y.to_le_bytes());
        }
        v
    }
    pub fn from_bytes(b: &[u8]) -> GrowEvent {
        let mut i = 0usize;
        let mut take = |n: usize| {
            let s = &b[i..i + n];
            i += n;
            s
        };
        let address = u64::from_le_bytes(take(8).try_into().unwrap());
        let l = take(1)[0] as usize;
        let sim = String::from_utf8(take(l).to_vec()).unwrap();
        let l = take(1)[0] as usize;
        let species = String::from_utf8(take(l).to_vec()).unwrap();
        let seed = u64::from_le_bytes(take(8).try_into().unwrap());
        let years = u16::from_le_bytes(take(2).try_into().unwrap());
        let mut count = 0u64;
        let mut shift = 0;
        loop {
            let c = take(1)[0];
            count |= ((c & 0x7f) as u64) << shift;
            shift += 7;
            if c < 0x80 {
                break;
            }
        }
        let members = (0..count)
            .map(|_| {
                let a = u64::from_le_bytes(take(8).try_into().unwrap());
                let x = i32::from_le_bytes(take(4).try_into().unwrap());
                let y = i32::from_le_bytes(take(4).try_into().unwrap());
                (a, x, y)
            })
            .collect();
        GrowEvent { address, sim, species, seed, years, members }
    }

    /// Replay: build the stand from the event alone.
    pub fn replay(&self) -> Stand {
        assert_eq!(self.sim, SIM_VERSION, "unknown simulation version");
        let mut s = Stand::new(self.seed, &self.members);
        for _ in 0..self.years {
            s.step();
        }
        s
    }
}

/// A square stand of n x n trees at the given spacing, centred on the origin.
pub fn square_stand(address: u64, n: i32, spacing_um: i32, years: u16) -> GrowEvent {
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
    GrowEvent { address, sim: SIM_VERSION.into(), species: "abies_lasiocarpa".into(), seed: 0x0571_7ee5, years, members }
}
