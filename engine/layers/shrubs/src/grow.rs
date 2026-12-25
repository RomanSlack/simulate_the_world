//! Grown steppe shrubs (ADR 0126): woody skeletons, leaves on twigs, dead wood, bark shreds and
//! flower stalks of five species, from integer hashes alone. Plant frame: metres, z up, root at 0.
//! Each plant also gets a leaf area density grid, so sun and sky reach every leaf through the
//! plant's own foliage (`shaders/steppe.slang` marches it toward the sun, `Plant::bake` the sky).
//!
//! Sizes: Artemisia tridentata, Ericameria nauseosa, Purshia tridentata, Symphoricarpos
//! oreophilus, Amelanchier utahensis in the USFS Fire Effects Information System and the Flora of
//! North America (leaf 1 to 3 cm wedge with three teeth; 3 to 6 cm thread; 0.5 to 2 cm wedge;
//! 1.5 to 3 cm oval; 2 to 3.5 cm round, toothed).

use std::f32::consts::TAU;

use bytemuck::{Pod, Zeroable};
use glam::{Vec2, Vec3};
use stw_procgen_core::noise::pcg3d;

use crate::fan;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Kind {
    Sagebrush = 0,
    Rabbitbrush = 1,
    Bitterbrush = 2,
    Snowberry = 3,
    Serviceberry = 4,
}
pub const KINDS: [Kind; 5] = [Kind::Sagebrush, Kind::Rabbitbrush, Kind::Bitterbrush, Kind::Snowberry, Kind::Serviceberry];
/// Grown individuals per species.
pub const VARIANTS: [u32; 5] = [6, 4, 3, 3, 3];

/// Individuals grown of a species: `VARIANTS`, or those of `fan` where it is on.
pub fn variants(kind: Kind) -> u32 {
    match kind {
        Kind::Sagebrush if fan::on() => fan::SAGES,
        Kind::Rabbitbrush if fan::on() => fan::RABBITS,
        k => VARIANTS[k as usize],
    }
}

/// Leaf element types (the shader's tables follow this order).
pub mod leaf {
    pub const SAGE_SPIKE: u32 = 5;
    pub const SAGE_DRY: u32 = 6;
    pub const RABBIT_FLOWER: u32 = 7;
    pub const RABBIT_DRY: u32 = 8;
    pub const BITTER_FLOWER: u32 = 9;
    pub const SNOW_FLOWER: u32 = 10;
    pub const SNOW_BERRY: u32 = 11;
    pub const SERVICE_FLOWER: u32 = 12;
    pub const SERVICE_BERRY: u32 = 13;
    pub const SHRED: u32 = 14;
    pub const LITTER: u32 = 15;
}
/// Wood types.
pub mod wood {
    pub const BARK: u32 = 0;
    pub const TWIG: u32 = 1;
    pub const DEAD: u32 = 2;
    pub const STALK_DRY: u32 = 3;
    pub const STALK_NEW: u32 = 4;
    pub const GREEN: u32 = 5;
}

/// Leaf element: base point, direction and upper-side normal (snorm 10:10:10), size, type.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Leaf {
    pub p: [f32; 3],
    pub dir: u32,
    pub n: u32,
    /// Length and width, 1/8 mm, 16 bits each.
    pub size: u32,
    /// Bits 0-3 type, 8-15 sky access, 16-31 hash.
    pub info: u32,
    /// Way out of its tuft (packed as `n`), 0: out of the whole crown.
    pub pad: u32,
}

/// Wood segment between two nodes; the tangents belong to the nodes, so strips join.
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Seg {
    pub a: [f32; 3],
    pub ra: f32,
    pub b: [f32; 3],
    pub rb: f32,
    pub ta: u32,
    pub tb: u32,
    /// Distance along the stem at a (m).
    pub along: f32,
    /// Bits 0-3 type, 8-15 sky access, 16-31 stem hash.
    pub info: u32,
}

pub const GRID: usize = 20;

pub struct Plant {
    pub kind: Kind,
    /// Nominal height and crown radius (m).
    pub h: f32,
    pub r: f32,
    pub leaves: Vec<Leaf>,
    pub segs: Vec<Seg>,
    /// Leaf area density (m^2 per m^3), x then y then z, over [-r r] x [-r r] x [0 h] x 1.15.
    pub grid: Vec<f32>,
}

/// Box of the density grid relative to the crown's radius and height.
pub const BOX: f32 = 1.15;

pub(crate) struct Rng([u32; 2], u32);
impl Rng {
    pub(crate) fn f(&mut self) -> f32 {
        self.1 += 1;
        (pcg3d([self.0[0], self.0[1], self.1])[0] >> 8) as f32 / 16_777_216.0
    }
    pub(crate) fn r(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    pub(crate) fn n(&mut self, a: u32, b: u32) -> u32 {
        a + ((self.f() * (b - a + 1) as f32) as u32).min(b - a)
    }
    pub(crate) fn sph(&mut self) -> Vec3 {
        let z = self.r(-1.0, 1.0);
        let a = self.r(0.0, TAU);
        let r = (1.0 - z * z).max(0.0).sqrt();
        Vec3::new(r * a.cos(), r * a.sin(), z)
    }
}

pub(crate) fn pack(v: Vec3) -> u32 {
    let q = |x: f32| ((x.clamp(-1.0, 1.0) * 511.0).round() as i32 & 1023) as u32;
    q(v.x) | (q(v.y) << 10) | (q(v.z) << 20)
}

pub(crate) struct Grower {
    /// Hash of the last stem; a stalk's heads take it, so they come and go together.
    pub(crate) last: u32,
    pub(crate) g: Rng,
    pub(crate) leaves: Vec<Leaf>,
    pub(crate) segs: Vec<Seg>,
}

/// How a species carries its leaves on a shoot.
#[derive(Clone, Copy)]
pub(crate) struct Foliage {
    pub(crate) kind: u32,
    pub(crate) len: [f32; 2],
    /// Width over length.
    pub(crate) wid: f32,
    /// Angle from the shoot (rad), and how far the blades turn to the sky (0 to 1).
    pub(crate) out: f32,
    pub(crate) flat: f32,
    /// Leaves per metre of shoot.
    pub(crate) per_m: f32,
}

impl Grower {
    pub(crate) fn leaf(&mut self, p: Vec3, dir: Vec3, n: Vec3, len: f32, wid: f32, kind: u32) {
        let d = dir.normalize_or(Vec3::Z);
        let n = (n - d * n.dot(d)).normalize_or(d.any_orthonormal_vector());
        let q = |x: f32| ((x * 8000.0).round() as u32).clamp(1, 65535);
        let h = (self.g.f() * 65535.0) as u32;
        self.leaves.push(Leaf { p: p.to_array(), dir: pack(d), n: pack(n), size: q(len) | (q(wid) << 16), info: kind | (h << 16), pad: 0 });
    }

    /// Curved, wandering stem from `a` (leaving along `da`) to `b`; returns its nodes.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn stem(&mut self, a: Vec3, da: Vec3, b: Vec3, ra: f32, rb: f32, n: usize, wander: f32, kind: u32) -> Vec<Vec3> {
        let len = (b - a).length();
        let da = da.normalize_or(Vec3::Z) * len;
        let db = (b - a) * 1.2 - da * 0.35;
        let ax = (b - a).normalize_or(Vec3::Z);
        let e = ax.any_orthonormal_vector();
        let f = ax.cross(e);
        let sign = if self.g.f() < 0.5 { -1.0 } else { 1.0 };
        let (ph, turns) = (self.g.r(0.0, TAU), self.g.r(0.5, 1.2) * sign);
        let (ph2, turns2) = (self.g.r(0.0, TAU), self.g.r(1.7, 2.8) * -sign);
        let mut nodes = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let (t2, t3) = (t * t, t * t * t);
            let mut p = a * (2.0 * t3 - 3.0 * t2 + 1.0) + da * (t3 - 2.0 * t2 + t) + b * (3.0 * t2 - 2.0 * t3) + db * (t3 - t2);
            if i > 0 && i < n {
                // a slow twist with a quicker crook on it
                let w = wander * len * (t * (1.0 - t) * 4.0).sqrt();
                let (a1, a2) = (ph + turns * TAU * t, ph2 + turns2 * TAU * t);
                p += (e * a1.cos() + f * a1.sin()) * w * 0.75 + (e * a2.cos() + f * a2.sin()) * w * 0.32 + self.g.sph() * w * 0.10;
            }
            p.z = p.z.max(a.z.min(-0.02) * (1.0 - t));
            nodes.push(p);
        }
        let tan = |i: usize| (nodes[(i + 1).min(n)] - nodes[i.saturating_sub(1)]).normalize_or(ax);
        let hash = (self.g.f() * 65535.0) as u32;
        self.last = hash;
        let mut along = 0.0;
        for i in 0..n {
            let r = |i: usize| (ra + (rb - ra) * (i as f32 / n as f32).powf(0.8)) * if a.z < -0.1 { 1.0 + 0.55 * (-7.0 * i as f32 / n as f32).exp() } else { 1.0 };
            self.segs.push(Seg { a: nodes[i].to_array(), ra: r(i), b: nodes[i + 1].to_array(), rb: r(i + 1), ta: pack(tan(i)), tb: pack(tan(i + 1)), along, info: kind | (hash << 16) });
            along += (nodes[i + 1] - nodes[i]).length();
        }
        nodes
    }

    /// Bark hanging off an old stem in fibrous strips.
    pub(crate) fn shred(&mut self, nodes: &[Vec3], ra: f32, rb: f32, per_m: f32) {
        for w in 0..nodes.len() - 1 {
            let (a, b) = (nodes[w], nodes[w + 1]);
            let n = ((b - a).length() * per_m + self.g.f()) as u32;
            let ax = (b - a).normalize_or(Vec3::Z);
            for _ in 0..n {
                let t = self.g.f();
                let r = ra + (rb - ra) * (w as f32 + t) / (nodes.len() - 1) as f32;
                let s = self.g.sph();
                let out = (s - ax * s.dot(ax)).normalize_or(Vec3::X);
                let up = if self.g.f() < 0.7 { -1.0 } else { 1.0 };
                let lift = 0.03 + 0.30 * self.g.f().powi(3);
                let len = self.g.r(0.015, 0.060);
                let wid = self.g.r(0.002, 0.007);
                self.leaf(a + (b - a) * t + out * r * 0.97, ax * up + out * lift, out, len, wid, leaf::SHRED);
            }
        }
    }

    /// Leafy shoot: a thin twig and leaves in a spiral, denser toward its tip.
    pub(crate) fn shoot(&mut self, p: Vec3, dir: Vec3, len: f32, r: f32, f: &Foliage, twig: u32) -> Vec3 {
        let d = dir.normalize_or(Vec3::Z);
        let bend = (Vec3::Z - d * d.z) * 0.25 + self.g.sph() * 0.12;
        let q = p + (d + bend) * len;
        self.stem(p, d, q, r, r * 0.45, 2, 0.03, twig);
        let e = d.any_orthonormal_vector();
        let g = d.cross(e);
        let n = (len * f.per_m + self.g.f()) as u32;
        let mut az = self.g.r(0.0, TAU);
        for i in 0..n {
            let t = 1.0 - 0.92 * ((i as f32 + self.g.f()) / n as f32).powf(1.25);
            az += 2.4 + self.g.r(-0.35, 0.35);
            let rad = e * az.cos() + g * az.sin();
            let out = f.out * self.g.r(0.6, 1.35) * (1.15 - 0.45 * t);
            let ld = (d + bend * t) * out.cos() + rad * out.sin() + self.g.sph() * 0.16;
            let up = (d * out.sin() - rad * out.cos()).lerp(Vec3::Z, f.flat) + self.g.sph() * 0.38;
            let l = self.g.r(f.len[0], f.len[1]) * (1.12 - 0.35 * t);
            let w = l * f.wid * self.g.r(0.8, 1.2);
            self.leaf(p + (d + bend * t) * (len * t), ld, up, l, w, f.kind);
        }
        q
    }

    /// Flower spike of sagebrush: a stiff stalk with small nodding heads, this year's or last's.
    fn spike(&mut self, p: Vec3, dir: Vec3, len: f32, dry: bool) {
        let d = (dir * 0.35 + Vec3::Z + self.g.sph() * 0.16).normalize();
        let q = p + d * len;
        self.stem(p, d, q, 0.0016, 0.0007, 3, 0.02, if dry { wood::STALK_DRY } else { wood::STALK_NEW });
        for _ in 0..(len * if dry { 420.0 } else { 520.0 }) as u32 {
            let t = self.g.r(0.3, 1.0);
            let s = self.g.sph();
            let off = s * 0.017 * (1.15 - t);
            let l = self.g.r(0.0035, 0.0065);
            let n = self.g.sph();
            self.leaf(p + d * (len * t) + off, s + Vec3::Z * 0.4, n, l, l * 0.7, if dry { leaf::SAGE_DRY } else { leaf::SAGE_SPIKE });
            let i = self.leaves.len() - 1;
            self.leaves[i].info = (self.leaves[i].info & 0xffff) | (self.last << 16);
        }
    }

    /// Flat-topped or round cluster of florets at a tip.
    pub(crate) fn cluster(&mut self, p: Vec3, radius: f32, n: u32, size: [f32; 2], wid: f32, kind: u32) {
        for _ in 0..n {
            let s = self.g.sph();
            let q = p + s * Vec3::new(1.0, 1.0, 0.55) * radius * self.g.r(0.3, 1.0);
            let l = self.g.r(size[0], size[1]);
            let d = s * 0.6 + Vec3::Z * 0.9;
            let n = s + Vec3::Z + self.g.sph() * 0.5;
            self.leaf(q, d, n, l, l * wid, kind);
        }
    }
}

/// Crowns made of rounded heads on a few thick, crooked trunks.
struct Heads {
    h: f32,
    r: f32,
    trunks: [u32; 2],
    trunk_r: f32,
    heads: [u32; 2],
    head_r: f32,
    /// Lowest head centre and flattening of the dome.
    z_lo: f32,
    dome: f32,
    branchlets: u32,
    shoots: u32,
    shoot: [f32; 2],
    wander: f32,
    dead: f32,
    shred: f32,
    /// Crown asymmetry.
    lean: f32,
    /// Low heads round the rim, as a share of the others.
    skirt: f32,
}

fn heads(g: &mut Grower, f: &Heads, fo: &Foliage, kind: Kind) {
    let nh = g.g.n(f.heads[0], f.heads[1]);
    let nt = g.g.n(f.trunks[0], f.trunks[1]);
    let az0 = g.g.r(0.0, TAU);
    let lean = Vec2::from_angle(g.g.r(0.0, TAU)) * f.lean * f.r;
    let mut hs: Vec<(Vec3, f32, bool)> = Vec::new();
    for i in 0..nh {
        let q = (i as f32 + 0.5) / nh as f32;
        let hr = f.head_r * f.r * g.g.r(0.75, 1.3) * (1.12 - 0.25 * q);
        let rr = (q.sqrt() * f.r * g.g.r(0.9, 1.1) - 0.35 * hr).clamp(0.0, f.r - 0.7 * hr);
        let a = az0 + 2.399_963 * i as f32 + g.g.r(-0.35, 0.35);
        let top = f.h * (1.0 - f.dome * (rr / f.r).powi(2)) * g.g.r(0.80, 1.06);
        let z = (top - hr * 0.8).max(f.z_lo * f.h).max(0.55 * hr);
        let p = Vec3::new(rr * a.cos() + lean.x * (1.0 - q), rr * a.sin() + lean.y * (1.0 - q), z);
        let dead = q > 0.3 && g.g.f() < f.dead;
        hs.push((p, hr, dead));
    }
    let ns = (f.skirt * nh as f32) as u32;
    for i in 0..ns {
        let hr = f.head_r * f.r * g.g.r(0.65, 0.95);
        let a = az0 + (i as f32 + g.g.r(0.1, 0.9)) / ns as f32 * TAU;
        let rr = f.r * g.g.r(0.60, 0.86);
        hs.push((Vec3::new(rr * a.cos(), rr * a.sin(), hr * g.g.r(0.62, 0.95)), hr, g.g.f() < f.dead));
    }
    // trunks: each takes the heads nearest its azimuth
    let ta0 = g.g.r(0.0, TAU);
    let mut groups: Vec<Vec<usize>> = vec![Vec::new(); nt as usize];
    for (i, (p, ..)) in hs.iter().enumerate() {
        let a = (p.y.atan2(p.x) - ta0).rem_euclid(TAU) / TAU * nt as f32;
        groups[(a as usize).min(nt as usize - 1)].push(i);
    }
    for list in groups.iter().filter(|l| !l.is_empty()) {
        let mean = list.iter().map(|&i| hs[i].0).sum::<Vec3>() / list.len() as f32;
        let flat = Vec3::new(mean.x, mean.y, 0.0);
        let root = flat.normalize_or(Vec3::X) * f.trunk_r * g.g.r(0.5, 1.6) + Vec3::Z * -0.14;
        let fork = Vec3::new(mean.x * 0.5, mean.y * 0.5, mean.z * g.g.r(0.34, 0.50));
        let tr = f.trunk_r * (0.55 + 0.45 * (list.len() as f32 / 3.0).min(1.3)) * g.g.r(0.8, 1.15);
        let d0 = flat.normalize_or(Vec3::Z) * 0.45 + Vec3::Z + g.g.sph() * 0.35;
        let n0 = g.stem(root, d0, fork, tr, tr * 0.72, 16, f.wander, wood::BARK);
        g.shred(&n0, tr, tr * 0.72, f.shred);
        let out_dir = fork - n0[n0.len() - 2];
        for &i in list {
            let (c, hr, dead) = hs[i];
            let foot = c - Vec3::Z * hr * 0.75 - Vec3::new(c.x, c.y, 0.0) * 0.10;
            let foot = Vec3::new(foot.x, foot.y, foot.z.max(0.04));
            // boughs leave the trunk at different heights
            let at = n0[n0.len() - 1 - (g.g.f() * 6.0) as usize];
            let br = tr * g.g.r(0.42, 0.62);
            let tip = br * 0.42;
            let db = out_dir + (foot - at) * 1.2 + g.g.sph() * 0.1;
            let nb = g.stem(at, db, foot, br, tip, 10, f.wander * 0.9, if dead { wood::DEAD } else { wood::BARK });
            g.shred(&nb, br, tip, f.shred * 0.55);
            let count = ((f.branchlets as f32) * (hr / (f.head_r * f.r)).powi(2) * g.g.r(0.85, 1.15)) as u32;
            for b in 0..count {
                // upper hemisphere and the sides, by golden angle
                let v = 1.0 - 1.45 * (b as f32 + 0.5) / count as f32;
                let a = 2.399_963 * b as f32 + az0;
                let w = (1.0 - v * v).max(0.0).sqrt();
                let u = Vec3::new(w * a.cos(), w * a.sin(), v) + g.g.sph() * 0.22;
                let mut e = c + u * hr * g.g.r(0.55, 0.80);
                e.z = e.z.max(0.05);
                let from = nb[nb.len() - 1 - (g.g.f() * 4.5) as usize];
                let r0 = tip * g.g.r(0.45, 0.7);
                let bare = dead || g.g.f() < f.dead * 0.45;
                let k = if bare { wood::DEAD } else { wood::TWIG };
                let n = g.stem(from, u * 0.6 + Vec3::Z * 0.6 + (e - from), e, r0, r0 * 0.5, 4, f.wander * 0.6, k);
                for s in 0..f.shoots {
                    let t = 0.40 + 0.60 * (s as f32 + g.g.f()) / f.shoots as f32;
                    let x = t * 3.999;
                    let p = n[x as usize].lerp(n[x as usize + 1], x.fract());
                    let d = u * 0.75 + Vec3::Z * 0.55 + g.g.sph() * 0.62;
                    let l = g.g.r(f.shoot[0], f.shoot[1]);
                    if bare || g.g.f() < 0.05 {
                        // dead twig: forks once
                        let q = p + d.normalize() * l * 1.1;
                        g.stem(p, d, q, r0 * 0.45, 0.0006, 3, 0.09, wood::DEAD);
                        let m = p.lerp(q, 0.45);
                        let d2 = d + g.g.sph() * 1.1;
                        g.stem(m, d2, m + d2.normalize() * l * 0.55, r0 * 0.3, 0.0005, 2, 0.08, wood::DEAD);
                        continue;
                    }
                    let q = g.shoot(p, d, l, (r0 * 0.5).max(0.0011), fo, wood::TWIG);
                    let top = u.z > 0.15;
                    match kind {
                        Kind::Sagebrush if top => {
                            if g.g.f() < 0.13 {
                                let l = g.g.r(0.10, 0.24);
                                g.spike(q, d, l, true);
                            }
                            if g.g.f() < 0.34 {
                                let l = g.g.r(0.12, 0.30);
                                g.spike(q, d, l, false);
                            }
                        }
                        Kind::Bitterbrush => {
                            for _ in 0..g.g.n(2, 6) {
                                let p = p.lerp(q, g.g.r(0.2, 1.0));
                                g.cluster(p, 0.008, 1, [0.012, 0.017], 1.0, leaf::BITTER_FLOWER);
                            }
                        }
                        Kind::Serviceberry => {
                            if g.g.f() < 0.55 {
                                g.cluster(q, 0.022, 6, [0.016, 0.024], 1.0, leaf::SERVICE_FLOWER);
                                if g.g.f() < 0.5 {
                                    g.cluster(q - Vec3::Z * 0.02, 0.018, 4, [0.007, 0.010], 1.0, leaf::SERVICE_BERRY);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
}

/// Brooms: many slender stems from one root crown.
struct Broom {
    h: f32,
    r: f32,
    stems: [u32; 2],
    stem_r: f32,
    /// Stems bow outward (1, snowberry) or stand up (0, rabbitbrush).
    arch: f32,
    twigs: u32,
    twig: [f32; 2],
    /// Where along the stem the twigs start.
    from: f32,
    base: f32,
    bark: u32,
    dead: f32,
}

fn broom(g: &mut Grower, f: &Broom, fo: &Foliage, kind: Kind) {
    let n = g.g.n(f.stems[0], f.stems[1]);
    let az0 = g.g.r(0.0, TAU);
    for i in 0..n {
        let q = (i as f32 + 0.5) / n as f32;
        let a = az0 + 2.399_963 * i as f32 + g.g.r(-0.3, 0.3);
        let o = Vec3::new(a.cos(), a.sin(), 0.0);
        let rr = q.sqrt() * f.r * g.g.r(0.82, 1.02);
        let z = f.h * (1.0 - 0.62 * (rr / f.r).powi(2)) * g.g.r(0.78, 1.04);
        let tip = o * rr + Vec3::Z * z;
        let foot = o * f.base * q.sqrt() * g.g.r(0.4, 1.0) + Vec3::Z * -0.10;
        let dead = g.g.f() < f.dead;
        let r0 = f.stem_r * g.g.r(0.65, 1.25);
        let d0 = o * lerp(0.55, 0.5, f.arch) * (rr / f.r) + Vec3::Z * lerp(0.75, 1.5, f.arch);
        let nodes = g.stem(foot, d0, tip, r0, r0 * 0.38, 7, 0.035, if dead { wood::DEAD } else { f.bark });
        if kind == Kind::Rabbitbrush {
            g.shred(&nodes[..3], r0, r0 * 0.7, 22.0);
        }
        for t in 0..f.twigs {
            let x = lerp(f.from, 0.985, (t as f32 + g.g.f()) / f.twigs as f32) * 6.999;
            let p = nodes[x as usize].lerp(nodes[x as usize + 1], x.fract());
            let ax = (nodes[x as usize + 1] - nodes[x as usize]).normalize_or(Vec3::Z);
            let s = g.g.sph();
            let side = (s - ax * s.dot(ax)).normalize_or(o);
            let d = if f.arch > 0.5 { ax * 0.55 + side * 0.75 + Vec3::Z * 0.25 } else { ax * 0.9 + side * 0.42 + Vec3::Z * 0.35 };
            let l = g.g.r(f.twig[0], f.twig[1]);
            if dead {
                g.stem(p, d, p + d.normalize() * l * 0.8, r0 * 0.3, 0.0006, 3, 0.07, wood::DEAD);
                continue;
            }
            let e = g.shoot(p, d, l, r0 * 0.32, fo, if f.bark == wood::GREEN { wood::GREEN } else { wood::TWIG });
            match kind {
                Kind::Rabbitbrush if e.z > 0.45 * z => {
                    g.cluster(e, 0.020, 16, [0.009, 0.014], 0.30, leaf::RABBIT_FLOWER);
                    if g.g.f() < 0.30 {
                        g.cluster(e, 0.014, 6, [0.007, 0.011], 0.35, leaf::RABBIT_DRY);
                    }
                }
                Kind::Snowberry => {
                    if g.g.f() < 0.35 {
                        g.cluster(e - Vec3::Z * 0.008, 0.010, 3, [0.008, 0.011], 0.5, leaf::SNOW_FLOWER);
                        g.cluster(e - Vec3::Z * 0.010, 0.012, 3, [0.008, 0.012], 1.0, leaf::SNOW_BERRY);
                    }
                }
                _ => {}
            }
        }
    }
}

/// Fallen leaves, bark and twigs on the ground under a crown.
fn litter(g: &mut Grower, r: f32, n: u32, size: [f32; 2]) {
    for _ in 0..n {
        let d = r * 0.95 * g.g.f().powf(0.6);
        let a = g.g.r(0.0, TAU);
        let l = g.g.r(size[0], size[1]);
        let dir = g.g.sph() * Vec3::new(1.0, 1.0, 0.15);
        let n = Vec3::Z + g.g.sph() * 0.35;
        let w = l * g.g.r(0.14, 0.42);
        let z = g.g.r(0.002, 0.014);
        g.leaf(Vec3::new(d * a.cos(), d * a.sin(), z), dir, n, l, w, leaf::LITTER);
    }
}

pub(crate) fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Grows individual `variant` of a species.
pub fn grow(kind: Kind, variant: u32) -> Plant {
    let s = pcg3d([kind as u32 ^ 0x7374_6570, variant, crate::GENERATOR_VERSION]);
    let mut g = Grower { last: 0, g: Rng([s[0], s[1]], 0), leaves: Vec::new(), segs: Vec::new() };
    let old = (variant as f32 + 0.5) / VARIANTS[kind as usize] as f32; // young and dense to old and open
    let (h, r) = match kind {
        Kind::Sagebrush | Kind::Rabbitbrush if fan::on() => fan::grow_fan(&mut g, kind, variant),
        Kind::Sagebrush => {
            let f = Heads {
                h: 0.90, r: 0.58, trunks: [2, 4], trunk_r: lerp(0.018, 0.034, old), heads: [14, 18], head_r: 0.37,
                // closed domes down to the grass (photo vv009, 1360 to 1470, 690 to 790); old ones open up
                z_lo: lerp(0.08, 0.20, old), dome: lerp(0.72, 0.60, old), branchlets: 13, shoots: 8, shoot: [0.05, 0.115], wander: lerp(0.10, 0.17, old), skirt: lerp(0.95, 0.45, old),
                dead: lerp(0.02, 0.14, old), shred: 90.0, lean: lerp(0.05, 0.15, old),
            };
            let fo = Foliage { kind: 0, len: [0.011, 0.023], wid: 0.25, out: 0.70, flat: 0.12, per_m: 520.0 };
            heads(&mut g, &f, &fo, kind);
            (f.h, f.r)
        }
        Kind::Bitterbrush => {
            let f = Heads {
                h: 1.05, r: 0.72, trunks: [3, 5], trunk_r: 0.022, heads: [11, 15], head_r: 0.36,
                z_lo: 0.16, dome: 0.55, branchlets: 12, shoots: 7, shoot: [0.08, 0.20], wander: 0.11, skirt: 0.35, dead: 0.10, shred: 14.0, lean: 0.15,
            };
            let fo = Foliage { kind: 2, len: [0.008, 0.017], wid: 0.50, out: 1.0, flat: 0.25, per_m: 420.0 };
            heads(&mut g, &f, &fo, kind);
            (f.h, f.r)
        }
        Kind::Serviceberry => {
            let f = Heads {
                h: 2.3, r: 1.05, trunks: [6, 9], trunk_r: 0.020, heads: [18, 24], head_r: 0.36,
                z_lo: 0.16, dome: 0.55, branchlets: 17, shoots: 6, shoot: [0.10, 0.20], wander: 0.055, skirt: 0.40, dead: 0.05, shred: 0.0, lean: 0.10,
            };
            let fo = Foliage { kind: 4, len: [0.022, 0.036], wid: 0.82, out: 1.15, flat: 0.55, per_m: 110.0 };
            heads(&mut g, &f, &fo, kind);
            (f.h, f.r)
        }
        Kind::Rabbitbrush => {
            let f = Broom { h: 0.85, r: 0.56, stems: [62, 80], stem_r: 0.0042, arch: 0.0, twigs: 11, twig: [0.09, 0.20], from: 0.36, base: 0.07, bark: wood::GREEN, dead: 0.10 };
            let fo = Foliage { kind: 1, len: [0.026, 0.052], wid: 0.050, out: 0.50, flat: 0.0, per_m: 260.0 };
            broom(&mut g, &f, &fo, kind);
            (f.h, f.r)
        }
        Kind::Snowberry => {
            let f = Broom { h: 0.62, r: 0.62, stems: [60, 78], stem_r: 0.0030, arch: 1.0, twigs: 10, twig: [0.07, 0.17], from: 0.30, base: 0.26, bark: wood::TWIG, dead: 0.07 };
            let fo = Foliage { kind: 3, len: [0.014, 0.025], wid: 0.68, out: 1.25, flat: 0.65, per_m: 150.0 };
            broom(&mut g, &f, &fo, kind);
            (f.h, f.r)
        }
    };
    let fallen = [[0.012, 0.03], [0.02, 0.05], [0.01, 0.03], [0.012, 0.025], [0.02, 0.035]][kind as usize];
    litter(&mut g, r, (1500.0 * (r / 0.58).powi(2)) as u32, fallen);
    let mut p = Plant { kind, h, r, leaves: g.leaves, segs: g.segs, grid: Vec::new() };
    p.finish(&mut g.g);
    p
}

impl Plant {
    /// Foliage first in shuffled order (a prefix is a thinned plant), wood by radius, light.
    fn finish(&mut self, g: &mut Rng) {
        for i in (1..self.leaves.len()).rev() {
            let j = (g.f() * (i + 1) as f32) as usize;
            self.leaves.swap(i, j.min(i));
        }
        self.segs.sort_by(|a, b| b.ra.total_cmp(&a.ra));
        self.grid = vec![0.0; GRID * GRID * GRID];
        let cell = Vec3::new(2.0 * self.r, 2.0 * self.r, self.h) * BOX / GRID as f32;
        let vol = cell.x * cell.y * cell.z;
        let leaves = self.leaves.iter().filter(|l| (l.info & 15) < 5).map(|l| (Vec3::from(l.p), (l.size & 0xffff) as f32 * (l.size >> 16) as f32 / 6.4e7 * 0.62));
        // projected area of the wood, twice, as a two-sided leaf counts half
        let wood = self.segs.iter().map(|s| {
            let (a, b) = (Vec3::from(s.a), Vec3::from(s.b));
            ((a + b) * 0.5, 2.0 * (b - a).length() * (s.ra + s.rb))
        });
        for (p, area) in leaves.chain(wood).collect::<Vec<_>>() {
            self.grid_add(p, area / vol);
        }
        let dirs: Vec<Vec3> = (0..14)
            .map(|i| {
                let z = (0.06 + 0.94 * (i as f32 + 0.5) / 14.0f32).sqrt();
                let a = 2.399_963 * i as f32;
                let w = (1.0 - z * z).max(0.0).sqrt();
                Vec3::new(w * a.cos(), w * a.sin(), z)
            })
            .collect();
        let bake = |p: Vec3| {
            let t: f32 = dirs.iter().map(|d| (-self.depth(p, *d)).exp()).sum::<f32>() / dirs.len() as f32;
            ((t.clamp(0.0, 1.0) * 255.0).round() as u32) << 8
        };
        let sky: Vec<u32> = self.leaves.iter().map(|l| bake(Vec3::from(l.p))).collect();
        let sky_s: Vec<u32> = self.segs.iter().map(|s| bake((Vec3::from(s.a) + Vec3::from(s.b)) * 0.5)).collect();
        self.leaves.iter_mut().zip(sky).for_each(|(l, s)| l.info |= s);
        self.segs.iter_mut().zip(sky_s).for_each(|(l, s)| l.info |= s);
    }

    fn cell_of(&self, p: Vec3) -> Vec3 {
        Vec3::new(p.x / (2.0 * self.r * BOX) + 0.5, p.y / (2.0 * self.r * BOX) + 0.5, p.z / (self.h * BOX)) * GRID as f32 - 0.5
    }

    fn grid_add(&mut self, p: Vec3, v: f32) {
        let c = self.cell_of(p).round().clamp(Vec3::ZERO, Vec3::splat(GRID as f32 - 1.0));
        self.grid[(c.z as usize * GRID + c.y as usize) * GRID + c.x as usize] += v;
    }

    fn density(&self, p: Vec3) -> f32 {
        let c = self.cell_of(p);
        let f = c.floor();
        let t = c - f;
        let at = |x: f32, y: f32, z: f32| {
            let i = Vec3::new(x, y, z);
            if i.min_element() < 0.0 || i.max_element() >= GRID as f32 { 0.0 } else { self.grid[(z as usize * GRID + y as usize) * GRID + x as usize] }
        };
        let mut s = 0.0;
        for k in 0..8 {
            let o = Vec3::new((k & 1) as f32, (k >> 1 & 1) as f32, (k >> 2) as f32);
            let w = (o * t + (Vec3::ONE - o) * (Vec3::ONE - t)).to_array().iter().product::<f32>();
            if w > 0.0 {
                s += w * at(f.x + o.x, f.y + o.y, f.z + o.z);
            }
        }
        s
    }

    /// Optical depth from a point outward (leaf projection 0.5), as the shader's.
    pub fn depth(&self, p: Vec3, d: Vec3) -> f32 {
        let end = 1.6 * self.r.max(self.h);
        let (mut t, mut sum) = (0.02 * end, 0.0);
        for _ in 0..9 {
            let dt = 0.055 * end + 0.32 * t;
            sum += self.density(p + d * (t + 0.5 * dt)) * dt;
            t += dt;
        }
        0.5 * sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plants_are_dense_and_bounded() {
        for k in KINDS {
            for v in 0..variants(k) {
                let p = grow(k, v);
                let area: f32 = p.leaves.iter().filter(|l| (l.info & 15) < 5).map(|l| (l.size & 0xffff) as f32 * (l.size >> 16) as f32 / 6.4e7 * 0.62).sum();
                let lai = area / (std::f32::consts::PI * p.r * p.r);
                let top = p.leaves.iter().map(|l| l.p[2]).fold(0.0, f32::max);
                let wide = p.leaves.iter().map(|l| l.p[0].hypot(l.p[1])).fold(0.0, f32::max);
                println!("{k:?} {v}: {} leaves, {} segments, LAI {lai:.2}, top {top:.2} of {:.2}, radius {wide:.2} of {:.2}", p.leaves.len(), p.segs.len(), p.h, p.r);
                assert!(lai > 0.4 && lai < 5.0, "{k:?} {v}: LAI {lai}");
                assert!(top < 1.6 * p.h && wide < 1.5 * p.r, "{k:?} {v}: outgrew its crown");
                // memory only (32 B a leaf): what is drawn follows the pixels covered
                assert!(p.leaves.len() < 220_000 && p.segs.len() < 30_000, "{k:?} {v}: {} {}", p.leaves.len(), p.segs.len());
            }
        }
    }

    #[test]
    fn same_plant_every_time() {
        let (a, b) = (grow(Kind::Sagebrush, 2), grow(Kind::Sagebrush, 2));
        assert_eq!(bytemuck::cast_slice::<_, u8>(&a.leaves), bytemuck::cast_slice::<_, u8>(&b.leaves));
        assert_eq!(bytemuck::cast_slice::<_, u8>(&a.segs), bytemuck::cast_slice::<_, u8>(&b.segs));
    }
}
