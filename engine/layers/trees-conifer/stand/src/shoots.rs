//! Near conifers as wood, twigs and needles (proposed ADR 0106).
//!
//! [`grow`] builds one tree at a reference height: stem, whorled boughs that sag and turn up by
//! species, two orders of side twigs, all cut into **shoots** of about 6 cm (16 bytes each). The
//! crown's outline is [`crown_dims`] and the species' profile, the same numbers the traced
//! spires use, so a tree keeps its shape when it is approached. Twigs in the shaded core lose
//! their needles, boughs below the crown are dead.
//!
//! `shaders/shoots.slang` pulls the shoots and makes every needle in the vertex stage. A shoot
//! gets as many needles as the pixel can hold and their width grows to keep the leaf area;
//! farther away a shoot is one quad and the number of shoots falls (stochastic simplification,
//! Cook et al. 2007), so there is no level switch to see.

use std::cell::{Cell, RefCell};
use std::f32::consts::TAU;
use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{DMat4, DVec3, DVec4, Vec3};
use stw_render_core::{ColorTarget, DepthTarget, FrameGraph, GpuContext, Pass, PassContext, PassDesc, PassKind, RasterTargets, ResourceId, taau::{MOTION, MOTION_FORMAT}, vis::VIS_DEPTH};
use stw_trees_broadleaf::grow::{Archetype, LODS, Mesh, Rng, Vertex};
use stw_trees_broadleaf::pass::{ExtInst, SUN_DEPTH, SURFACE, SURFACE_FORMAT, TreeFrameInput, TreesBroadleaf};

use crate::near::{CONIFERS, ConiferSpecies, SNAG, SNAG_TOP, VARIANTS, crown_dims};

pub const SPIRV: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/shoots.spv"));
pub const PASS_NAME: &str = "trees_conifer.shoots";

/// Reference heights (m) of a tree's archetypes: variants 0 to 2, then the bushy variant 3.
/// Instances scale the nearest one, so twigs and needles keep their size within a third.
const HEIGHTS: [&[f32]; 2] = [&[6.0, 10.0, 17.0], &[2.6, 5.0]];
/// Archetypes per species.
pub const PER_SPECIES: u32 = 11;
/// Shoots per draw chunk.
const CHUNK: usize = 128;
/// Thinnest branch drawn as a tube, per level of detail (m); thinner wood is the shoots' own.
const TUBE_RADIUS: [f32; LODS] = [0.007, 0.03, 0.12];

/// Archetype index of a tree of the map.
pub fn archetype_of(species: u32, variant: u32, h: f32) -> u32 {
    let bush = (variant % VARIANTS == 3) as usize;
    let hs = HEIGHTS[bush];
    let best = (0..hs.len()).min_by(|&a, &b| (h / hs[a]).ln().abs().total_cmp(&(h / hs[b]).ln().abs())).unwrap_or(0);
    species * PER_SPECIES + if bush == 1 { 9 + best as u32 } else { (variant % VARIANTS) * 3 + best as u32 }
}

/// One twig segment. a: x, y (16 bits each); b: z (16), axis (octahedral, 8 + 8); c: roll (8),
/// length (8, 0.6 mm), kind (4), radius (4, 0.6 mm x 1.3^k), hash (8); d: optical depth to the
/// crown surface along +x, -x, +y, -y, +z, -z (5 bits each, 1 / 8).
#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable, PartialEq)]
pub struct Shoot {
    pub a: u32,
    pub b: u32,
    pub c: u32,
    pub d: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Kind {
    /// Needles of the last few years.
    Live = 0,
    /// The end of a twig: needles close over the bud.
    Tip = 1,
    /// Live wood that has dropped its needles.
    Bare = 2,
    /// Dead twig, some with lichen.
    Dead = 3,
    Cone = 4,
}

#[derive(Clone, Copy, Debug)]
struct Seg {
    p: Vec3,
    dir: Vec3,
    up: Vec3,
    len: f32,
    r: f32,
    kind: Kind,
}

#[derive(Clone, Copy, Debug)]
pub struct Chunk {
    pub centre: Vec3,
    pub radius: f32,
    pub first: u32,
    pub count: u32,
}

pub struct Tree {
    pub arch: Archetype,
    /// Shoots in chunk order (a chunk is part of one bough).
    pub shoots: Vec<Shoot>,
    pub chunks: Vec<Chunk>,
    pub corner: Vec3,
    pub edge: f32,
}

/// How boughs hang: extra sag toward the tip and upturn of the last third (radians, at the crown
/// base; both fade to the top), twig spacing (m), share of side twigs hanging.
struct Habit {
    sag: f32,
    lift: f32,
    spacing: f32,
    hang: f32,
    live_m: f32,
}

fn habit(species: usize) -> Habit {
    match species {
        0 => Habit { sag: 0.65, lift: 0.65, spacing: 0.052, hang: 0.35, live_m: 2.0 },
        1 => Habit { sag: 0.35, lift: 0.40, spacing: 0.056, hang: 0.0, live_m: 1.9 },
        2 => Habit { sag: 0.60, lift: 0.40, spacing: 0.043, hang: 0.05, live_m: 1.7 },
        3 => Habit { sag: 0.55, lift: 0.95, spacing: 0.043, hang: 0.60, live_m: 1.8 },
        _ => Habit { sag: 0.4, lift: 0.2, spacing: 0.12, hang: 0.2, live_m: 0.0 },
    }
}

struct Axis {
    pts: Vec<Vec3>,
    len: f32,
}

impl Axis {
    fn at(&self, x: f32) -> (Vec3, Vec3) {
        let n = self.pts.len() - 1;
        let t = (x / self.len * n as f32).clamp(0.0, n as f32 - 1e-3);
        let k = t as usize;
        let d = self.pts[k + 1] - self.pts[k];
        (self.pts[k] + d * (t - k as f32), d.normalize())
    }
}

fn horizontal(d: Vec3) -> Vec3 {
    let s = d.cross(Vec3::Z);
    if s.length_squared() < 1e-3 { Vec3::X } else { s.normalize() }
}

/// Cuts `axis` from `x0` to its end into shoots.
#[allow(clippy::too_many_arguments)]
fn cut(out: &mut Vec<Seg>, axis: &Axis, x0: f32, r: [f32; 2], up: Vec3, kind: impl Fn(f32) -> Kind, step: f32) {
    let span = axis.len - x0;
    if span < 0.012 {
        return;
    }
    let n = (span / step).round().max(1.0) as usize;
    for k in 0..n {
        let (a, b) = (x0 + span * k as f32 / n as f32, x0 + span * (k + 1) as f32 / n as f32);
        let (p, q) = (axis.at(a).0, axis.at(b).0);
        let d = q - p;
        let len = d.length();
        if len < 1e-3 {
            continue;
        }
        let mut kd = kind(0.5 * (a + b));
        if k + 1 == n && kd == Kind::Live {
            kd = Kind::Tip;
        }
        out.push(Seg { p, dir: d / len, up, len, r: r[0] + (r[1] - r[0]) * (0.5 * (a + b) / axis.len), kind: kd });
    }
}

/// A side twig: straight at first, then bending by `bend` (added to the direction per metre).
fn twig(p: Vec3, d: Vec3, len: f32, bend: Vec3, rng: &mut Rng) -> Axis {
    let n = ((len / 0.06).ceil() as usize).clamp(1, 8);
    let s = len / n as f32;
    let (mut q, mut d) = (p, d);
    let mut pts = vec![p];
    for _ in 0..n {
        d = (d + bend * s + rng.unit() * 0.05).normalize();
        q += d * s;
        pts.push(q);
    }
    Axis { pts, len }
}

struct Bark {
    pts: Vec<Vec3>,
    radii: Vec<f32>,
}

fn tube(m: &mut Mesh, b: &Bark, sides: usize) {
    let base = m.vertices.len() as u32;
    let mut side = horizontal(b.pts[1] - b.pts[0]);
    let mut along = 0.0;
    for (k, p) in b.pts.iter().enumerate() {
        let d = if k + 1 < b.pts.len() { (b.pts[k + 1] - *p).normalize() } else { (*p - b.pts[k - 1]).normalize() };
        side = (side - d * d.dot(side)).normalize();
        let up = d.cross(side);
        if k > 0 {
            along += (*p - b.pts[k - 1]).length();
        }
        let r = b.radii[k].max(0.002);
        for s in 0..=sides {
            let (sn, cs) = (s as f32 / sides as f32 * TAU).sin_cos();
            let n = side * cs + up * sn;
            m.vertices.push(Vertex { pos: (*p + n * r).to_array(), nrm: n.to_array(), uv: [s as f32 / sides as f32, along], meta: (r * 1000.0) as u32 });
        }
    }
    let ring = sides as u32 + 1;
    for k in 0..b.pts.len() as u32 - 1 {
        for s in 0..sides as u32 {
            let a = base + k * ring + s;
            let c = a + ring;
            m.indices.extend_from_slice(&[a, a + 1, c + 1, a, c + 1, c]);
        }
    }
}

/// Spreads the stem's foot into five or six roots that run on below the ground.
fn roots(v: &mut [Vertex], phase: f32) {
    let r0 = v.iter().filter(|v| v.pos[2] > 1.0).map(|v| v.meta as f32 * 0.001).fold(0.0, f32::max);
    for v in v {
        let z = v.pos[2];
        let foot = (-(z + 0.05).max(0.0) / (1.6 * r0).max(0.05)).exp();
        let a = v.uv[0] * TAU;
        let rib = 0.5 + 0.5 * (5.0 * a + phase + 1.3 * (2.0 * a + 2.0 * phase).sin()).cos();
        // The bole itself is never quite round.
        let out = r0 * (foot * (0.55 * rib * rib - 0.06) + 0.035 * (2.0 * a + phase).cos() + 0.025 * (3.0 * a - phase + 1.7 * z).sin());
        for k in 0..2 {
            v.pos[k] += v.nrm[k] * out;
        }
        // Slope of the flare and of the ribs' flanks.
        let da = foot * 0.55 * rib * -(5.0 * a + phase + 1.3 * (2.0 * a + 2.0 * phase).sin()).sin() * 5.0 * r0 / (v.meta as f32 * 0.001 + out).max(0.02) * 0.6;
        let n = Vec3::from_array(v.nrm);
        let t = Vec3::new(-n.y, n.x, 0.0);
        v.nrm = (n - t * da.clamp(-1.2, 1.2) + Vec3::Z * (foot * (0.5 + 0.7 * rib)).min(1.2)).normalize().to_array();
    }
}

/// A bough with its side twigs. `dead` boughs carry no needles.
#[allow(clippy::too_many_arguments)]
fn bough(segs: &mut Vec<Seg>, bark: &mut Vec<Bark>, hb: &Habit, start: Vec3, az: f32, a0: f32, len: f32, low: f32, r0: f32, dead: bool, rng: &mut Rng) {
    // The axis: sags with its weight, the young end turns up to the light.
    let n = ((len / 0.09).ceil() as usize).clamp(3, 40);
    let s = len / n as f32;
    let heavy = (len / 1.6).min(1.4) * if dead { 1.8 } else { 1.0 };
    let (sag, lift) = (hb.sag * low * heavy * rng.range(0.7, 1.3), if dead { 0.0 } else { hb.lift * low * rng.range(0.6, 1.3) });
    let mut p = start;
    let mut az = az;
    let mut pts = vec![p];
    let mut wander = 0.0;
    for k in 0..n {
        let t = (k as f32 + 0.5) / n as f32;
        wander = 0.8 * wander + rng.range(-0.05, 0.05);
        // Now and then the leader of a limb died and a side twig took over: a bend.
        if len > 0.8 && rng.f() < 0.09 {
            wander += rng.range(-0.22, 0.22);
        }
        az += wander * 0.5;
        let e = ((t - 0.5) / 0.5).max(0.0);
        let a = a0 - sag * (1.0 - (1.0 - t) * (1.0 - t)) + (sag + lift) * e * e + wander;
        p += Vec3::new(a.cos() * az.cos(), a.cos() * az.sin(), a.sin()) * s;
        pts.push(p);
    }
    let axis = Axis { pts, len };
    let r1 = 0.0016f32.min(r0);
    if r0 > TUBE_RADIUS[0] {
        // A collar where it leaves the stem, then knuckles along it.
        let m = (len / 0.16).ceil().max(2.0) as usize;
        let step = len / m as f32;
        let collar = [0.0, 1.2 * r0, 2.6 * r0, 5.0 * r0].into_iter().filter(|&x| x < 0.8 * step);
        let xs: Vec<f32> = collar.chain((1..=m).map(|k| step * k as f32)).collect();
        let radii = xs.iter().map(|&x| (r0 + (r1 - r0) * (x / len).powf(0.8)) * (1.0 + 0.55 * (-x / (1.8 * r0)).exp() + if x > 5.0 * r0 { rng.range(-0.07, 0.10) } else { 0.0 })).collect();
        bark.push(Bark { pts: xs.iter().map(|&x| axis.at(x).0).collect(), radii });
    }
    let live_from = (len - hb.live_m * rng.range(0.8, 1.2)).max(0.10 * len);
    let wood = |x: f32| if dead { Kind::Dead } else if x < live_from { Kind::Bare } else { Kind::Live };
    cut(segs, &axis, 0.0, [r0, r1], Vec3::Z, wood, 0.062);
    // Side twigs, alternating, longest a third of the way in.
    let reach = 0.16 + 0.22 * len;
    let mut x = 0.10 * len + rng.range(0.0, 0.05);
    let mut side = 1.0;
    while x < len - 0.03 {
        let (q, d) = axis.at(x);
        side = -side;
        let inner = x < live_from;
        x += hb.spacing * rng.range(0.75, 1.25) * if dead { 1.8 } else { 1.0 };
        if (dead && rng.f() < 0.45) || (inner && !dead && rng.f() < 0.25) {
            continue;
        }
        let l = (0.62 * (len - x)).min(reach) * rng.range(0.6, 1.12) * if inner || dead { 0.7 } else { 1.0 };
        let l = l.max(0.045);
        let hang = if rng.f() < hb.hang { rng.range(0.5, 1.4) } else { rng.range(-0.15, 0.2) };
        let ang = rng.range(0.80, 1.08);
        let across = horizontal(d) * side;
        let dir = (d * ang.cos() + across * ang.sin() - Vec3::Z * hang * 0.6).normalize();
        let bend = d * 1.1 - Vec3::Z * (hang.max(0.0) * 2.2) + Vec3::Z * 0.25;
        let tw = twig(q, dir, l, bend, rng);
        let bare = dead || (inner && rng.f() < 0.35);
        let kind = |_: f32| if bare { Kind::Dead } else { Kind::Live };
        let r2 = 0.0011 + 0.0045 * l;
        cut(segs, &tw, 0.0, [r2, 0.0009], Vec3::Z, kind, 0.058);
        // Second order.
        let mut y = 0.03 + rng.range(0.0, 0.03);
        let mut s2 = side;
        while l > 0.09 && y < l - 0.025 {
            let (q2, d2) = tw.at(y);
            s2 = -s2;
            y += hb.spacing * 0.8 * rng.range(0.7, 1.3);
            if bare && rng.f() < 0.6 {
                continue;
            }
            let l2 = (0.55 * (l - y) + 0.02).clamp(0.03, 0.17) * rng.range(0.7, 1.15);
            let up = if hang > 0.4 { across } else { Vec3::Z };
            let ax = d2.cross(up).normalize_or_zero() * s2;
            let a2 = rng.range(0.75, 1.0);
            let t2 = twig(q2, (d2 * a2.cos() + ax * a2.sin()).normalize(), l2, d2 * 1.5, rng);
            cut(segs, &t2, 0.0, [0.0011, 0.0008], up, kind, 0.058);
        }
    }
}

/// The stub of a limb that broke off long ago: thick, short, its end closed.
fn stub(start: Vec3, az: f32, a: f32, len: f32, r: f32) -> Bark {
    let d = Vec3::new(a.cos() * az.cos(), a.cos() * az.sin(), a.sin());
    Bark { pts: [0.0, 0.25 * len, 0.75 * len, len, len + 0.08 * r].map(|x| start + d * x).to_vec(), radii: vec![1.7 * r, 1.15 * r, r, 0.9 * r, 0.002] }
}

/// Grows conifer `species` (index into [`CONIFERS`], the last is the snag), `variant`, `h` m tall.
pub fn grow(species: u8, variant: u32, h: f32) -> Tree {
    let sp: &ConiferSpecies = CONIFERS.get(species as usize).unwrap_or(&SNAG);
    let snag = species as usize >= CONIFERS.len();
    let hb = habit(species as usize);
    let mut rng = Rng::new([crate::LAYER_ID as u32, 0x5348_4f54 ^ species as u32, variant ^ (h * 16.0) as u32, 2]);
    let (r_max, base) = crown_dims(sp, variant, h);
    let radius_at = |t: f32| r_max * (1.0 - t).max(0.0).powf(sp.profile);
    // Stem: a slight lean and sweep.
    let (lean, lean_az, sweep) = (rng.range(0.0, 0.04), rng.range(0.0, TAU), rng.range(-0.02, 0.02));
    let r_dbh = 0.5 * sp.dbh_over_h * h;
    let stem_at = |z: f32| Vec3::new(lean_az.cos(), lean_az.sin(), 0.0) * (lean * z + sweep * z * z / h) + Vec3::Z * z;
    let stem_r = |z: f32| r_dbh * (1.12 * (1.0 - z / h)).max(0.012).powf(0.9) + r_dbh * 0.38 * (-z.max(-0.5 * r_dbh) / (1.8 * r_dbh)).exp();
    // A snag's top has snapped off, at the same share of its height as in the far spires.
    let top_z = if snag { SNAG_TOP[(variant % VARIANTS) as usize] * h } else { h };
    let zs: Vec<f32> = {
        // Dense rings in the flare, then every half metre.
        let mut v: Vec<f32> = vec![-0.9, -0.55, -0.3, -0.14];
        v.extend((0..10).map(|k| 6.0 * r_dbh * (k as f32 / 10.0).powf(1.6)));
        let (z0, n) = (6.0 * r_dbh, ((top_z - 6.0 * r_dbh) / 0.5).ceil().max(4.0) as usize);
        v.extend((0..=n).map(|k| z0 + (top_z - z0) * k as f32 / n as f32));
        if snag {
            v.insert(v.len() - 1, top_z - 0.12);
        }
        v
    };
    let mut bark = vec![Bark { pts: zs.iter().map(|&z| stem_at(z)).collect(), radii: zs.iter().map(|&z| if snag && z >= top_z { 0.004 } else { stem_r(z) }).collect() }]; // the break is closed
    let mut segs: Vec<Seg> = Vec::new();

    // Dead boughs below the live crown: shaded out, thin, broken.
    let mut z = (0.06 * h).max(0.35);
    while z < base {
        if rng.f() < 0.45 + 0.5 * sp.stubs {
            let az = rng.range(0.0, TAU);
            // Whole near the crown, broken off shorter toward the ground.
            let len = r_max * rng.range(0.12, 1.0) * (0.45 + 0.55 * z / base);
            let r0 = (0.004 + 0.0045 * len).min(0.5 * stem_r(z));
            bough(&mut segs, &mut bark, &hb, stem_at(z) + Vec3::new(az.cos(), az.sin(), 0.0) * stem_r(z) * 0.9, az, rng.range(-0.55, 0.0), len, 1.0, r0, true, &mut rng);
        }
        if r_dbh > 0.05 && rng.f() < 0.45 {
            let az = rng.range(0.0, TAU);
            let r = rng.range(0.07, 0.16) * stem_r(z).min(0.09);
            let foot = stem_at(z) + Vec3::new(az.cos(), az.sin(), 0.0) * stem_r(z) * 0.92;
            bark.push(stub(foot, az, rng.range(-0.3, 0.5), rng.range(0.02, 0.13), r));
        }
        z += sp.whorl_m * rng.range(0.10, 0.32);
    }
    // Live whorls, with single boughs between them.
    let mut z = if snag { base } else { 0.55 * base };
    let mut az0 = rng.range(0.0, TAU);
    let small = (h / 12.0).clamp(0.45, 1.0);
    while z < top_z - 0.25 {
        let t = ((z - base) / (h - base)).max(0.0);
        let n = sp.per_whorl.0 + rng.u32() % (sp.per_whorl.1 - sp.per_whorl.0 + 1);
        az0 += 137.5f32.to_radians();
        let ang = (sp.angle_base + (sp.angle_top - sp.angle_base) * t.powf(0.8)).to_radians();
        let miss = sp.missing.0 + (sp.missing.1 - sp.missing.0) * t;
        let gap = 0.82 * sp.whorl_m * small * rng.range(0.8, 1.2) * (1.0 - 0.35 * t);
        // Vigour of the year: some whorls reach out, others stay short.
        let year = rng.range(0.84, 1.08);
        for k in 0..n + 3 {
            if rng.f() < miss.max(1.0 - (z / base).powi(2)) {
                continue;
            }
            let between = k >= n;
            let az = if between { rng.range(0.0, TAU) } else { az0 + k as f32 * TAU / n as f32 + rng.range(-0.3, 0.3) };
            let zb = if between { z + gap * rng.range(0.25, 0.75) } else { z + gap * rng.range(-0.16, 0.16) };
            if zb > top_z - 0.12 {
                continue;
            }
            let a = ang + rng.range(-0.24, 0.22);
            let r_stem = stem_r(zb);
            let len = (radius_at(((zb - base) / (h - base)).max(0.0)) * year * rng.range(0.78, 1.08) * if between { 0.72 } else { 1.0 } / a.cos().max(0.5) - r_stem).max(0.10);
            let r0 = (0.0032 + 0.0062 * len).min(0.5 * r_stem);
            let old = snag || (t < 0.35 && rng.f() < 0.22);
            bough(&mut segs, &mut bark, &hb, stem_at(zb) + Vec3::new(az.cos(), az.sin(), 0.0) * r_stem * 0.9, az, a, len, 1.0 - t, r0, old, &mut rng);
        }
        z += gap;
    }
    // Leader.
    if !snag {
        let top = Axis { pts: vec![stem_at(h - 0.45), stem_at(h - 0.2), stem_at(h)], len: 0.45 };
        cut(&mut segs, &top, 0.0, [0.006, 0.002], Vec3::X, |_| Kind::Live, 0.06);
    }

    // Cones in the upper crown: fir cones stand on the boughs, the others hang.
    if !snag && h > 9.0 {
        let live: Vec<usize> = (0..segs.len()).filter(|&k| segs[k].kind == Kind::Live && segs[k].p.z > h * 0.72 && segs[k].r > 0.0016).collect();
        let n = (live.len() / 60).min(70);
        for _ in 0..n {
            let s = segs[live[rng.u32() as usize % live.len()]];
            let fir = species == 1 || species == 2;
            let dir = if fir { Vec3::Z } else { (Vec3::NEG_Z + rng.unit() * 0.3).normalize() };
            segs.push(Seg { p: s.p + s.dir * s.len * 0.5, dir, up: s.dir, len: rng.range(0.05, 0.075) * if fir { 1.25 } else { 1.0 }, r: 0.012, kind: Kind::Cone });
        }
    }

    shade_core(&mut segs, &mut rng, sp);
    pack(sp, species, variant, h, (r_max, base), stem_at(0.5 * (base + h)), segs, bark, &mut rng)
}

/// Silhouette area of a live shoot (m^2).
fn silhouette(s: &Seg, needle: f32) -> f32 {
    if matches!(s.kind, Kind::Live | Kind::Tip) { s.len * (1.1 * needle + 0.002) } else { s.len * 2.0 * s.r }
}

const VOX: f32 = 0.16;

/// Optical depth from the voxel at each point to the crown's surface along the six axes.
struct Depths {
    lo: Vec3,
    n: [usize; 3],
    d: Vec<[f32; 6]>,
}

impl Depths {
    fn new(segs: &[Seg], needle: f32) -> Self {
        let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
        for s in segs {
            lo = lo.min(s.p);
            hi = hi.max(s.p);
        }
        let lo = lo - VOX;
        let n = ((hi - lo) / VOX).to_array().map(|v| v as usize + 2);
        let mut a = vec![0.0f32; n[0] * n[1] * n[2]];
        let at = |c: [usize; 3]| (c[2] * n[1] + c[1]) * n[0] + c[0];
        for s in segs {
            let c = ((s.p + s.dir * 0.5 * s.len - lo) / VOX).to_array().map(|v| v.max(0.0) as usize);
            a[at([c[0].min(n[0] - 1), c[1].min(n[1] - 1), c[2].min(n[2] - 1)])] += silhouette(s, needle);
        }
        let mut d = vec![[0.0f32; 6]; a.len()];
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for i in 0..n[u] {
                for j in 0..n[v] {
                    for dir in 0..2 {
                        let mut sum = 0.0;
                        for k in 0..n[axis] {
                            let mut c = [0; 3];
                            c[u] = i;
                            c[v] = j;
                            c[axis] = if dir == 0 { n[axis] - 1 - k } else { k };
                            let own = 0.75 * a[at(c)] / (VOX * VOX);
                            d[at(c)][2 * axis + dir] = sum + 0.35 * own;
                            sum += own;
                        }
                    }
                }
            }
        }
        Depths { lo, n, d }
    }
    fn at(&self, p: Vec3) -> [f32; 6] {
        let c = ((p - self.lo) / VOX).to_array().map(|v| v.max(0.0) as usize);
        let c = [c[0].min(self.n[0] - 1), c[1].min(self.n[1] - 1), c[2].min(self.n[2] - 1)];
        self.d[(c[2] * self.n[1] + c[1]) * self.n[0] + c[0]]
    }
}

/// Shoots that see too little light have dropped their needles.
fn shade_core(segs: &mut [Seg], rng: &mut Rng, sp: &ConiferSpecies) {
    let depth = Depths::new(segs, sp.needle_m);
    for s in segs.iter_mut().filter(|s| matches!(s.kind, Kind::Live | Kind::Tip)) {
        let d = depth.at(s.p);
        let light = 0.45 * (-d[4]).exp() + 0.1375 * d[..4].iter().map(|v| (-v).exp()).sum::<f32>();
        if light < rng.range(0.015, 0.075) {
            s.kind = Kind::Dead;
        }
    }
}

fn oct(n: Vec3) -> [u32; 2] {
    let s = n.x.abs() + n.y.abs() + n.z.abs();
    let (mut x, mut y) = (n.x / s, n.y / s);
    if n.z < 0.0 {
        let (a, b) = ((1.0 - y.abs()) * x.signum(), (1.0 - x.abs()) * y.signum());
        (x, y) = (a, b);
    }
    [x, y].map(|v| ((v * 0.5 + 0.5) * 255.0).round() as u32)
}

fn unoct(o: [u32; 2]) -> Vec3 {
    let f = o.map(|v| v as f32 / 255.0 * 2.0 - 1.0);
    let mut n = Vec3::new(f[0], f[1], 1.0 - f[0].abs() - f[1].abs());
    let t = (-n.z).max(0.0);
    n.x += if n.x >= 0.0 { -t } else { t };
    n.y += if n.y >= 0.0 { -t } else { t };
    n.normalize()
}

#[allow(clippy::too_many_arguments)]
fn pack(sp: &ConiferSpecies, species: u8, variant: u32, h: f32, (r_max, base): (f32, f32), crown_c: Vec3, segs: Vec<Seg>, wood: Vec<Bark>, rng: &mut Rng) -> Tree {
    let depth = Depths::new(&segs, sp.needle_m);
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    for s in &segs {
        lo = lo.min(s.p);
        hi = hi.max(s.p);
    }
    let edge = (hi - lo).max_element() + 1e-3;
    let mut shoots = Vec::with_capacity(segs.len());
    let mut chunks = Vec::new();
    for part in segs.chunks(CHUNK) {
        let first = shoots.len() as u32;
        let centre = part.iter().map(|s| s.p).sum::<Vec3>() / part.len() as f32;
        let radius = part.iter().map(|s| (s.p - centre).length()).fold(0.0, f32::max) + 0.10;
        for s in part {
            let q = ((s.p - lo) / edge * 65_535.0).round().to_array().map(|v| v.clamp(0.0, 65_535.0) as u32);
            let o = oct(s.dir);
            // Roll of the shoot's upper side about its (packed) axis.
            let ax = unoct(o);
            let u0 = if ax.z.abs() < 0.9 { Vec3::Z } else { Vec3::X }.cross(ax).normalize();
            let v0 = ax.cross(u0);
            let up = s.up - ax * ax.dot(s.up);
            let roll = ((up.dot(v0).atan2(up.dot(u0)) / TAU).rem_euclid(1.0) * 256.0) as u32 & 255;
            let len = (s.len / 0.0006).round().clamp(1.0, 255.0) as u32;
            let rad = ((s.r / 0.0006).max(1.0).ln() / 1.3f32.ln()).round().clamp(0.0, 15.0) as u32;
            let d = depth.at(s.p + s.dir * 0.5 * s.len).map(|v| ((v * 8.0) as u32).min(31));
            shoots.push(Shoot {
                a: q[0] | q[1] << 16,
                b: q[2] | o[0] << 16 | o[1] << 24,
                c: roll | len << 8 | (s.kind as u32) << 16 | rad << 20 | (rng.u32() >> 24) << 24,
                d: (0..6).fold(0, |w, k| w | d[k] << (5 * k)),
            });
        }
        // Random order inside a chunk: a prefix is a fair sample.
        shuffle(&mut shoots[first as usize..], rng);
        chunks.push(Chunk { centre, radius, first, count: part.len() as u32 });
    }
    let rng_phase = rng.range(0.0, TAU);
    let mut bark: [Mesh; LODS] = Default::default();
    for (l, m) in bark.iter_mut().enumerate() {
        for (k, b) in wood.iter().enumerate() {
            if k > 0 && b.radii[0] < TUBE_RADIUS[l] {
                continue;
            }
            let sides = if k == 0 { [28, 12, 5][l] } else { [if b.radii[0] > 0.02 { 10 } else { 6 }, 4, 3][l] };
            let from = m.vertices.len();
            tube(m, b, sides);
            if k == 0 {
                roots(&mut m.vertices[from..], rng_phase);
            }
        }
    }
    let half = 0.5 * (h - base);
    let area: f32 = segs.iter().map(|s| silhouette(s, sp.needle_m)).sum();
    let centre = Vec3::new(0.0, 0.0, 0.5 * h);
    let arch = Archetype {
        species,
        variant,
        height_m: h,
        bark,
        leaves: Default::default(),
        crown_c,
        crown_r: Vec3::new(r_max, r_max, half),
        k_ext: 0.5 * 0.7 * area / (4.0 / 3.0 * std::f32::consts::PI * r_max * r_max * half),
        cards: 0,
        leaf_area_m2: area,
        crown_area_m2: std::f32::consts::PI * r_max * r_max,
        bound_r: segs.iter().map(|s| (s.p - centre).length()).fold(0.5 * h, f32::max) + 0.2,
    };
    Tree { arch, shoots, chunks, corner: lo, edge }
}

fn shuffle(v: &mut [Shoot], rng: &mut Rng) {
    for k in (1..v.len()).rev() {
        v.swap(k, rng.u32() as usize % (k + 1));
    }
}

/// Every archetype, species-major, [`PER_SPECIES`] each. Grown once per process.
pub fn library() -> &'static [Tree] {
    static LIB: std::sync::OnceLock<Vec<Tree>> = std::sync::OnceLock::new();
    LIB.get_or_init(|| {
        let t0 = std::time::Instant::now();
        let mut jobs = Vec::new();
        for s in 0..=CONIFERS.len() as u8 {
            for v in 0..VARIANTS {
                jobs.extend(HEIGHTS[(v == 3) as usize].iter().map(|&h| (s, v, h)));
            }
        }
        let next = std::sync::atomic::AtomicUsize::new(0);
        let mut out: Vec<(usize, Tree)> = std::thread::scope(|sc| {
            let w: Vec<_> = (0..4)
                .map(|_| {
                    sc.spawn(|| {
                        let mut out = Vec::new();
                        loop {
                            let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            let Some(&(s, v, h)) = jobs.get(k) else { return out };
                            out.push((k, grow(s, v, h)));
                        }
                    })
                })
                .collect();
            w.into_iter().flat_map(|w| w.join().expect("conifer growth")).collect()
        });
        out.sort_by_key(|t| t.0);
        let n: usize = out.iter().map(|t| t.1.shoots.len()).sum();
        eprintln!("trees-conifer: {} conifers, {n} shoots ({:.0} MB) grown in {:.0} ms", out.len(), 32e-6 * n as f64, t0.elapsed().as_secs_f64() * 1e3);
        out.into_iter().map(|t| t.1).collect()
    })
}

// ---- drawing ----

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct FrameU {
    view_proj: [[f32; 4]; 4],
    enu_e: [f32; 4],
    enu_n: [f32; 4],
    enu_u: [f32; 4],
    sun: [f32; 4],
    sun_w: [f32; 4],
    sky_w: [f32; 4],
    plant_snow: [f32; 4],
    wind_field: stw_wind::FieldRows,
    /// y: 1 the sun map exists; z: debug.
    misc: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct ArchU {
    corner: [f32; 4],
    crown: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct SpecU {
    /// Needle reflectance (upper side); w: needle length (m).
    refl: [f32; 4],
    /// Lower side; w: needle width (m).
    under: [f32; 4],
    /// Transmittance; w: needles per metre of shoot.
    trans: [f32; 4],
    /// Bark of old wood; w: angle between needle and twig (rad).
    bark: [f32; 4],
    /// Young twig; w: how strongly needles comb to the upper side.
    twig: [f32; 4],
    /// Cone; w: 1 round needles (spruce), 0 flat ones.
    cone: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
struct InstU {
    pos: [f32; 4],
    rot: [f32; 2],
    seed: u32,
    /// Archetype (8 bits), the tree's place in the frame's table of winds (24).
    tree: u32,
    /// First shoot, shoots in this chunk, quads per shoot, rank of the first shoot in the tree.
    chunk: [u32; 4],
    /// Needles per shoot, shoots drawn of the tree, shoots it has, least quad edge (m).
    lod: [f32; 4],
}

/// How far down the sun's ray a tree's shadow may matter (m): past the sun map's far side.
const SHADOW_REACH_M: f32 = 600.0;

/// Can the shadow of a tree (bounding sphere at `c`) reach the view? It fills the sphere swept
/// along `away`, down the sun's ray; outside one of the view's planes at both ends, it cannot.
fn shadow_in_view(c: Vec3, r: f32, away: Vec3, planes: &[(Vec3, f32)]) -> bool {
    planes.iter().all(|(n, _)| n.dot(c).max(n.dot(c + away)) > -r)
}

/// Quads per shoot of each draw (one is the twig): the shader draws a continuous number below,
/// so close steps leave few vertices without a needle. Two: twigs that carry nothing.
const QUADS: [u32; 24] = [1, 2, 4, 5, 6, 7, 8, 9, 11, 13, 15, 17, 20, 23, 27, 32, 37, 43, 51, 60, 69, 81, 95, 111];
const MAX_INST: usize = 1 << 18;
const MAX_TREES: usize = 1 << 16;
/// The wind at each tree's foot, this frame and the last.
const GUSTS: ResourceId = ResourceId::Shared("trees_conifer.gusts");
/// Shoots of a single element are drawn in steps of this many: a tree's last chunk is rarely full.
const STEP: usize = 16;
/// Draw classes: elements per shoot, then the single elements by steps of [`STEP`] shoots.
const CLASSES: usize = QUADS.len() - 1 + CHUNK / STEP;

/// Elements per shoot and shoots per chunk of a draw class. Near shoots first, then full chunks.
fn class(k: usize) -> (u32, usize) {
    let near = QUADS.len() - 1;
    if k < near { (QUADS[near - k], CHUNK) } else { (1, CHUNK - (k - near) * STEP) }
}

fn specs() -> Vec<SpecU> {
    let v = |c: [f32; 3], w: f32| [c[0], c[1], c[2], w];
    // Needle numbers from the README: AF 20.2 per cm and ES 21.6 per cm on sun shoots (Sanchez,
    // Hughes and Smith 2016), lengths and widths from the Gymnosperm Database. Colours are
    // estimates in the range of the measured spectra, PLACEHOLDER until the optics lane's fit.
    let s = |refl: [f32; 3], under, trans, len: f32, wid: f32, per_m: f32, ang: f32, comb: f32, bark, twig, cone, round: f32| SpecU {
        refl: v(refl, len),
        under: v(under, wid),
        trans: v(trans, per_m),
        bark: v(bark, ang),
        twig: v(twig, comb),
        cone: v(cone, round),
    };
    vec![
        s([0.058, 0.080, 0.031], [0.066, 0.092, 0.060], [0.012, 0.030, 0.005], 0.025, 0.0014, 1500.0, 1.05, 0.10, [0.118, 0.100, 0.084], [0.17, 0.115, 0.065], [0.20, 0.115, 0.06], 0.0),
        s([0.066, 0.090, 0.055], [0.080, 0.106, 0.080], [0.012, 0.028, 0.008], 0.046, 0.0022, 850.0, 1.10, 0.55, [0.150, 0.138, 0.120], [0.16, 0.14, 0.08], [0.16, 0.17, 0.09], 0.0),
        s([0.054, 0.075, 0.034], [0.064, 0.090, 0.064], [0.010, 0.025, 0.006], 0.025, 0.0016, 1900.0, 0.95, 0.75, [0.172, 0.165, 0.150], [0.17, 0.135, 0.095], [0.060, 0.045, 0.075], 0.0),
        s([0.060, 0.080, 0.037], [0.052, 0.074, 0.050], [0.007, 0.016, 0.004], 0.022, 0.0013, 2000.0, 0.80, 0.25, [0.128, 0.100, 0.081], [0.23, 0.14, 0.07], [0.30, 0.19, 0.09], 1.0),
        s([0.05, 0.08, 0.03], [0.05, 0.08, 0.03], [0.0, 0.0, 0.0], 0.02, 0.0013, 1000.0, 0.9, 0.2, [0.170, 0.150, 0.130], [0.24, 0.22, 0.20], [0.2, 0.15, 0.1], 0.0),
    ]
}

struct WoodDraw {
    index: std::ops::Range<u32>,
    base_vertex: i32,
    inst: std::ops::Range<u32>,
}

struct Draw {
    quads: u32,
    shoots: u32,
    inst: std::ops::Range<u32>,
}

struct Shared {
    pipe: wgpu::RenderPipeline,
    /// Shoots drawn as one element.
    spray_pipe: wgpu::RenderPipeline,
    sun_pipe: Option<wgpu::RenderPipeline>,
    frame: wgpu::Buffer,
    sun_frame: wgpu::Buffer,
    archs: wgpu::Buffer,
    specs: wgpu::Buffer,
    shoots: wgpu::Buffer,
    index: wgpu::Buffer,
    /// One triangle a shoot, for shoots drawn as one element.
    tri_index: wgpu::Buffer,
    inst: wgpu::Buffer,
    feet: wgpu::Buffer,
    gusts: wgpu::Buffer,
    trees: Cell<u32>,
    draws: RefCell<[Vec<Draw>; 2]>,
    wood_pipe: wgpu::RenderPipeline,
    wood_sun_pipe: Option<wgpu::RenderPipeline>,
    wood_vertices: wgpu::Buffer,
    wood_index: wgpu::Buffer,
    wood: RefCell<[Vec<WoodDraw>; 2]>,
}

/// Shoots of one kind that lie close together, for the range where single needles are drawn.
struct Near {
    centre: Vec3,
    radius: f32,
    first: u32,
    count: u32,
    /// Most quads a shoot of this kind uses.
    quads: u32,
}

/// Sorts a tree's shoots by the quads they use (needles and cones all, dead twigs a few side
/// twigs or up to 28 strands of lichen, bare wood none), keeps their order along the boughs
/// and cuts them into chunks. `first`: index of the first shoot in `all`.
fn near_chunks(t: &Tree, all: &mut Vec<Shoot>) -> Vec<Near> {
    let quads = |s: &Shoot| match (s.c >> 16) & 15 {
        2 => 2,
        3 => 32,
        _ => QUADS[QUADS.len() - 1],
    };
    let mut out = Vec::new();
    for q in [QUADS[QUADS.len() - 1], 32, 2] {
        let group: Vec<Shoot> = t.shoots.iter().filter(|s| quads(s) == q).copied().collect();
        for part in group.chunks(CHUNK) {
            let at = |s: &Shoot| t.corner + t.edge * Vec3::new((s.a & 65_535) as f32, (s.a >> 16) as f32, (s.b & 65_535) as f32) / 65_535.0;
            let centre = part.iter().map(at).sum::<Vec3>() / part.len() as f32;
            let radius = part.iter().map(|s| (at(s) - centre).length()).fold(0.0, f32::max) + 0.10;
            out.push(Near { centre, radius, first: all.len() as u32, count: part.len() as u32, quads: q });
            all.extend_from_slice(part);
        }
    }
    out
}

/// The near conifers' twig and needle passes, after trees-broadleaf's own.
pub struct Shoots {
    shared: Rc<Shared>,
    /// First shoot of each archetype in random order, and its near chunks.
    first: Vec<(u32, Vec<Near>)>,
    /// Index range and base vertex of each archetype's wood, per level of detail.
    wood: Vec<[(std::ops::Range<u32>, i32); LODS]>,
    quality: f32,
}

fn pipeline(gpu: &GpuContext, module: &wgpu::ShaderModule, vs: &str) -> wgpu::RenderPipeline {
    let (wood, sun) = (vs.starts_with("wood"), vs.ends_with("sun_vs"));
    let mesh = wgpu::vertex_attr_array![6 => Float32x3, 7 => Float32x3, 8 => Float32x2, 9 => Uint32];
    let attrs = wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x2, 2 => Uint32, 3 => Uint32, 4 => Uint32x4, 5 => Float32x4];
    gpu.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(PASS_NAME),
        layout: None,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vs),
            compilation_options: Default::default(),
            buffers: &[
                Some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<InstU>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &attrs }),
                wood.then_some(wgpu::VertexBufferLayout { array_stride: std::mem::size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &mesh }),
            ],
        },
        primitive: wgpu::PrimitiveState { cull_mode: (wood && !sun).then_some(wgpu::Face::Back), ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: (!sun).then_some(wgpu::FragmentState {
            module,
            entry_point: Some(if wood { "wood_fs" } else { "shoots_fs" }),
            compilation_options: Default::default(),
            targets: &[SURFACE_FORMAT, MOTION_FORMAT].map(|format| Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })),
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn bind_group(gpu: &GpuContext, layout: &wgpu::BindGroupLayout, buffers: &[(u32, &wgpu::Buffer)]) -> wgpu::BindGroup {
    let entries: Vec<_> = buffers.iter().map(|&(binding, b)| wgpu::BindGroupEntry { binding, resource: b.as_entire_binding() }).collect();
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some(PASS_NAME), layout, entries: &entries })
}

impl Shoots {
    pub fn new(gpu: &GpuContext, graph: &mut FrameGraph) -> Self {
        use wgpu::util::DeviceExt;
        let lib = library();
        let mut all: Vec<Shoot> = Vec::new();
        let mut first = Vec::new();
        for (k, t) in lib.iter().enumerate() {
            let near = near_chunks(t, &mut all);
            let b = all.len();
            all.extend_from_slice(&t.shoots);
            shuffle(&mut all[b..], &mut Rng::new([crate::LAYER_ID as u32, 0x4641_5253, k as u32, 0]));
            first.push((b as u32, near));
        }
        let (mut verts, mut idx, mut wood) = (Vec::<Vertex>::new(), Vec::<u32>::new(), Vec::new());
        for t in lib {
            wood.push(std::array::from_fn(|l| {
                let m = &t.arch.bark[l];
                let (a, b) = (idx.len() as u32, verts.len() as i32);
                // Each tube starts with a ring at uv.y = 0: its radius goes in the high half.
                let (mut foot, mut last) = (0, 1.0);
                verts.extend(m.vertices.iter().map(|v| {
                    if v.uv[1] == 0.0 && last != 0.0 {
                        foot = v.meta.min(0xffff);
                    }
                    last = v.uv[1];
                    Vertex { meta: v.meta.min(0xffff) | foot << 16, ..*v }
                }));
                idx.extend_from_slice(&m.indices);
                (a..idx.len() as u32, b)
            }));
        }
        let archs: Vec<ArchU> = lib.iter().map(|t| ArchU { corner: t.corner.extend(t.edge).to_array(), crown: [t.arch.height_m, t.arch.crown_c.z, t.arch.crown_r.x, t.arch.species as f32] }).collect();
        let module = gpu.shader_module("trees_conifer.shoots", SPIRV);
        let dev = &gpu.device;
        let buf = |label: &str, data: &[u8], usage| dev.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: data, usage });
        let empty = |label: &str, size: usize, usage| dev.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size: size as u64, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let quads = CHUNK as u32 * QUADS[QUADS.len() - 1];
        let index: Vec<u32> = (0..quads).flat_map(|q| [0, 1, 2, 0, 2, 3].map(|k| 4 * q + k)).collect();
        let tri_index: Vec<u32> = (0..CHUNK as u32).flat_map(|q| [4 * q, 4 * q + 1, 4 * q + 2]).collect();
        let sun = stw_trees_broadleaf::pass::tree_shadows();
        let shared = Rc::new(Shared {
            pipe: pipeline(gpu, &module, "shoots_vs"),
            spray_pipe: pipeline(gpu, &module, "sprays_vs"),
            sun_pipe: sun.then(|| pipeline(gpu, &module, "sprays_sun_vs")),
            wood_pipe: pipeline(gpu, &module, "wood_vs"),
            wood_sun_pipe: sun.then(|| pipeline(gpu, &module, "wood_sun_vs")),
            wood_vertices: buf("trees_conifer.wood.vertices", bytemuck::cast_slice(&verts), wgpu::BufferUsages::VERTEX),
            wood_index: buf("trees_conifer.wood.index", bytemuck::cast_slice(&idx), wgpu::BufferUsages::INDEX),
            wood: Default::default(),
            frame: empty("trees_conifer.shoots.frame", std::mem::size_of::<FrameU>(), wgpu::BufferUsages::UNIFORM),
            sun_frame: empty("trees_conifer.shoots.sun_frame", std::mem::size_of::<FrameU>(), wgpu::BufferUsages::UNIFORM),
            archs: buf("trees_conifer.shoots.archetypes", bytemuck::cast_slice(&archs), wgpu::BufferUsages::STORAGE),
            specs: buf("trees_conifer.shoots.species", bytemuck::cast_slice(&specs()), wgpu::BufferUsages::STORAGE),
            shoots: buf("trees_conifer.shoots.shoots", bytemuck::cast_slice(&all), wgpu::BufferUsages::STORAGE),
            index: buf("trees_conifer.shoots.index", bytemuck::cast_slice(&index), wgpu::BufferUsages::INDEX),
            tri_index: buf("trees_conifer.shoots.tri_index", bytemuck::cast_slice(&tri_index), wgpu::BufferUsages::INDEX),
            inst: empty("trees_conifer.shoots.instances", MAX_INST * std::mem::size_of::<InstU>(), wgpu::BufferUsages::VERTEX),
            feet: empty("trees_conifer.shoots.feet", MAX_TREES * 16, wgpu::BufferUsages::STORAGE),
            gusts: empty("trees_conifer.shoots.gusts", MAX_TREES * 16, wgpu::BufferUsages::STORAGE),
            trees: Default::default(),
            draws: Default::default(),
        });
        graph.import_buffer(GUSTS, shared.gusts.clone());
        let gusts = dev.create_compute_pipeline(&wgpu::ComputePipelineDescriptor { label: Some("trees_conifer.gusts"), layout: None, module: &module, entry_point: Some("gusts_cs"), compilation_options: Default::default(), cache: None });
        let bind = bind_group(gpu, &gusts.get_bind_group_layout(0), &[(0, &shared.frame), (5, &shared.feet), (6, &shared.gusts)]);
        graph.add_pass(Box::new(GustPass { shared: shared.clone(), pipe: gusts, bind }));
        if sun {
            graph.add_pass(Box::new(ShootPass { sun: true, shared: shared.clone(), bind: None }));
        }
        graph.add_pass(Box::new(ShootPass { sun: false, shared: shared.clone(), bind: None }));
        let quality = std::env::var("STW_NEEDLES").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
        Shoots { shared, first, wood, quality }
    }

    /// Picks chunks and needle counts for the conifers trees-broadleaf lists for this frame
    /// (after its `set_frame`).
    pub fn set_frame(&self, gpu: &GpuContext, f: &TreeFrameInput, trees: &TreesBroadleaf) {
        let lib = library();
        let specs = specs();
        let m = f.view_proj;
        let row = |i: usize| DVec4::new(m.x_axis[i], m.y_axis[i], m.z_axis[i], m.w_axis[i]);
        let mut lists: [Vec<Vec<InstU>>; 2] = std::array::from_fn(|_| vec![Vec::new(); CLASSES]);
        let px = f.px_angle as f32 / self.quality;
        let mut wood: [Vec<Vec<InstU>>; 2] = std::array::from_fn(|_| vec![Vec::new(); LODS * lib.len()]);
        let mut feet: Vec<[f32; 4]> = Vec::new();
        let enu = trees.with_extra(|enu, list| {
            let planes: Vec<(Vec3, f32)> = [row(3) + row(0), row(3) - row(0), row(3) + row(1), row(3) - row(1)]
                .iter()
                .map(|pl| {
                    let n = pl.truncate();
                    ((enu.transpose() * n / n.length()).as_vec3(), 0.0)
                })
                .collect();
            let away = -(enu.transpose() * f.sun_dir).as_vec3() * SHADOW_REACH_M;
            // Near trees first: they hide the ones behind.
            let far = |t: &ExtInst| Vec3::from_array(t.rel).length_squared().to_bits();
            let mut order: Vec<(u32, u32)> = list.iter().enumerate().map(|(k, t)| (far(t), k as u32)).collect();
            order.sort_unstable();
            order.truncate(MAX_TREES);
            for (n, &(_, k)) in order.iter().enumerate() {
                let t = &list[k as usize];
                feet.push([t.rel[0], t.rel[1], t.rel[2], 0.0]);
                let h = lib[t.arch as usize].arch.height_m * t.scale;
                let mut t = *t;
                t.casts &= shadow_in_view(Vec3::from_array(t.rel) + Vec3::Z * 0.5 * h, 0.7 * h, away, &planes);
                let t = &t;
                let d = (Vec3::from_array(t.rel) + Vec3::Z * 0.5 * h).length().max(0.5 * h);
                let tall = h / (d * f.px_angle as f32);
                let inst = InstU { pos: [t.rel[0], t.rel[1], t.rel[2], t.scale], rot: t.rot, seed: t.seed, tree: t.arch | (n as u32) << 8, chunk: [0; 4], lod: [0.0; 4] };
                if t.visible {
                    wood[0][t.arch as usize * LODS + if tall > 420.0 { 0 } else if tall > 90.0 { 1 } else { 2 }].push(inst);
                }
                if t.casts {
                    wood[1][t.arch as usize * LODS + 1].push(inst);
                }
                self.tree(t, inst, &lib[t.arch as usize], &specs, px, &planes, &mut lists);
            }
            enu
        });
        let Some(enu) = enu else { return };
        let mut all: Vec<InstU> = Vec::new();
        let mut draws: [Vec<Draw>; 2] = Default::default();
        for (d, l) in draws.iter_mut().zip(&lists) {
            for (k, list) in l.iter().enumerate() {
                let n = list.len().min(MAX_INST - all.len());
                if n > 0 {
                    let (quads, shoots) = class(k);
                    d.push(Draw { quads, shoots: shoots as u32, inst: all.len() as u32..(all.len() + n) as u32 });
                    all.extend_from_slice(&list[..n]);
                }
            }
        }
        let mut wood_draws: [Vec<WoodDraw>; 2] = Default::default();
        for (d, l) in wood_draws.iter_mut().zip(&wood) {
            for (k, list) in l.iter().enumerate().filter(|(_, l)| !l.is_empty()) {
                let n = list.len().min(MAX_INST - all.len());
                let (index, base_vertex) = self.wood[k / LODS][k % LODS].clone();
                d.push(WoodDraw { index, base_vertex, inst: all.len() as u32..(all.len() + n) as u32 });
                all.extend_from_slice(&list[..n]);
            }
        }
        *self.shared.wood.borrow_mut() = wood_draws;
        if std::env::var_os("STW_NEEDLES_LOG").is_some() {
            let q = |d: &Vec<Draw>| d.iter().map(|d| (d.quads, d.inst.len(), d.inst.len() * (d.quads * d.shoots) as usize)).collect::<Vec<_>>();
            eprintln!("shoots: view {:?} sun {:?}", q(&draws[0]), q(&draws[1]));
            let w = |k: usize| self.shared.wood.borrow()[k].iter().fold((0, 0), |a, d| (a.0 + d.inst.len(), a.1 + d.inst.len() * d.index.len() / 3));
            eprintln!("shoots: wood (trees, triangles) view {:?} sun {:?}", w(0), w(1));
        }
        *self.shared.draws.borrow_mut() = draws;
        if !all.is_empty() {
            gpu.queue.write_buffer(&self.shared.inst, 0, bytemuck::cast_slice(&all));
            gpu.queue.write_buffer(&self.shared.feet, 0, bytemuck::cast_slice(&feet));
        }
        self.shared.trees.set(feet.len() as u32);
        let v4 = |v: DVec3, w: f32| [v.x as f32, v.y as f32, v.z as f32, w];
        let sun = enu.transpose() * f.sun_dir;
        // 3 m in the clip units of `|x| - w` (and y).
        let reach = |i: usize| 3.0 * (row(i).truncate().length() + row(3).truncate().length()) as f32;
        let u = FrameU {
            view_proj: f.view_proj.as_mat4().to_cols_array_2d(),
            enu_e: v4(enu.x_axis, reach(0)),
            enu_n: v4(enu.y_axis, reach(1)),
            enu_u: v4(enu.z_axis, 0.0),
            sun: v4(sun, f.px_angle as f32),
            sun_w: [f.sun_w[0], f.sun_w[1], f.sun_w[2], 0.0],
            sky_w: [f.sky_w[0], f.sky_w[1], f.sky_w[2], 1.0 - (-f.snow_depth_m / 0.028).exp()],
            plant_snow: f.plant_snow,
            wind_field: f.wind_field,
            misc: [0.0, self.shared.sun_pipe.is_some() as u32 as f32, std::env::var("STW_NEEDLES_DEBUG").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0), 0.0],
        };
        gpu.queue.write_buffer(&self.shared.frame, 0, bytemuck::bytes_of(&u));
        let clip: DMat4 = trees.sun_projection(f.camera_ecef, f.sun_dir);
        let s = FrameU { view_proj: clip.as_mat4().to_cols_array_2d(), ..u };
        gpu.queue.write_buffer(&self.shared.sun_frame, 0, bytemuck::bytes_of(&s));
    }

    #[allow(clippy::too_many_arguments)]
    fn tree(&self, t: &ExtInst, inst: InstU, a: &Tree, specs: &[SpecU], px: f32, planes: &[(Vec3, f32)], lists: &mut [Vec<Vec<InstU>>; 2]) {
        let [x, y, z] = t.rel;
        let rel = Vec3::new(x, y, z);
        let h = a.arch.height_m * t.scale;
        let (first, chunks) = &self.first[t.arch as usize];
        let full = a.shoots.len() as f32;
        // Distance from the eye to the tree's axis segment.
        let d = (rel + Vec3::Z * (-z).clamp(0.0, h)).length();
        let sp = &specs[a.arch.species as usize];
        let far = |lists: &mut [Vec<InstU>], want: f32, edge: f32| {
            let k = want.clamp(24.0f32.min(full), full);
            let mut r = 0u32;
            while (r as f32) < k {
                let n = ((k.ceil() as u32).min(a.shoots.len() as u32) - r).min(CHUNK as u32);
                lists[CLASSES - (n as usize).div_ceil(STEP)].push(InstU { chunk: [first + r, n, 1, r], lod: [0.0, k, full, edge], ..inst });
                r += CHUNK as u32;
            }
        };
        if t.visible {
            // Needles inside about 20 m (a hash spreads the change), single quads beyond.
            let near = (17.0 + 7.0 * (t.seed >> 24) as f32 / 256.0) * 0.00107 / px;
            if d < near {
                let (s, c) = (t.rot[1], t.rot[0]);
                let per_shoot = 0.058 * sp.trans[3];
                for ch in chunks {
                    let q = ch.centre * t.scale;
                    let p = Vec3::new(q.x * c - q.y * s, q.x * s + q.y * c, q.z) + rel;
                    let r = ch.radius * t.scale + 0.15;
                    if planes.iter().any(|(n, _)| n.dot(p) < -r) {
                        continue;
                    }
                    // Needle width 1.2 pixels or its own.
                    let dc = (p.length() - 0.7 * r).max(0.25);
                    let wide = sp.under[3].max(1.2 * px * dc);
                    let n = (per_shoot * sp.under[3] / wide).clamp(3.0, (QUADS[QUADS.len() - 1] - 1) as f32);
                    let b = QUADS.iter().position(|&q| q as f32 >= n + 1.0 || q >= ch.quads).unwrap_or(QUADS.len() - 1);
                    lists[0][QUADS.len() - 1 - b].push(InstU { chunk: [ch.first, ch.count, QUADS[b], 0], lod: [n, full, full, 0.0], ..inst });
                }
            } else {
                // A quad covers about 2.5 pixels.
                let shoot_px = (0.058 * 0.030) / (px * d * px * d);
                far(&mut lists[0], full * (shoot_px / 2.5).min(1.0), 0.0);
            }
        }
        if t.casts {
            // Quads of a sun map texel (25 cm) or more.
            let edge = if d < 45.0 { 0.30 } else { 0.60 };
            let want = full * (0.058 * 0.030) / (edge * edge * 0.5);
            far(&mut lists[1], want, edge);
        }
    }
}

struct ShootPass {
    sun: bool,
    shared: Rc<Shared>,
    bind: Option<[wgpu::BindGroup; 3]>,
}

struct GustPass {
    shared: Rc<Shared>,
    pipe: wgpu::ComputePipeline,
    bind: wgpu::BindGroup,
}

impl Pass for GustPass {
    fn desc(&self) -> PassDesc {
        PassDesc { name: "trees_conifer.gusts", kind: PassKind::Compute, reads: &[], writes: &[GUSTS], max_dispatches: 1 }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let mut c = ctx.compute();
        c.set_pipeline(&self.pipe);
        c.set_bind_group(0, &self.bind, &[]);
        c.dispatch_workgroups(self.shared.trees.get().div_ceil(64), 1, 1);
    }
}

const TARGET: &[ColorTarget] = &[ColorTarget { id: SURFACE, clear: None }, ColorTarget { id: MOTION, clear: None }];

impl Pass for ShootPass {
    fn desc(&self) -> PassDesc {
        PassDesc {
            name: if self.sun { "trees_conifer.shoots_sun" } else { PASS_NAME },
            kind: PassKind::Raster(if self.sun {
                RasterTargets { color: &[], depth: Some(DepthTarget { id: SUN_DEPTH, clear: None }) }
            } else {
                RasterTargets { color: TARGET, depth: Some(DepthTarget { id: VIS_DEPTH, clear: None }) }
            }),
            reads: &[GUSTS],
            writes: &[],
            max_dispatches: 64,
        }
    }

    fn record(&mut self, ctx: &mut PassContext) {
        let sh = &self.shared;
        let (pipe, spray, wood, frame) = if self.sun {
            let sprays = sh.sun_pipe.as_ref().unwrap();
            (sprays, sprays, sh.wood_sun_pipe.as_ref().unwrap(), &sh.sun_frame)
        } else {
            (&sh.pipe, &sh.spray_pipe, &sh.wood_pipe, &sh.frame)
        };
        let bind = self.bind.get_or_insert_with(|| {
            let all: [(u32, &wgpu::Buffer); 5] = [(0, frame), (1, &sh.archs), (4, &sh.gusts), (2, &sh.specs), (3, &sh.shoots)];
            let mk = |pipe: &wgpu::RenderPipeline, n: usize| bind_group(ctx.gpu, &pipe.get_bind_group_layout(0), &all[..n]);
            [mk(wood, 3), mk(pipe, 5), mk(spray, 5)]
        });
        let mut e = ctx.raster();
        e.set_vertex_buffer(0, sh.inst.slice(..));
        e.set_pipeline(wood);
        e.set_bind_group(0, &bind[0], &[]);
        e.set_vertex_buffer(1, sh.wood_vertices.slice(..));
        e.set_index_buffer(sh.wood_index.slice(..), wgpu::IndexFormat::Uint32);
        for d in &sh.wood.borrow()[self.sun as usize] {
            e.draw_indexed(d.index.clone(), d.base_vertex, d.inst.clone());
        }
        for d in &sh.draws.borrow()[self.sun as usize] {
            let (pipe, bind, index, n) = if d.quads == 1 { (spray, &bind[2], &sh.tri_index, 3) } else { (pipe, &bind[1], &sh.index, 6 * d.quads) };
            e.set_pipeline(pipe);
            e.set_bind_group(0, bind, &[]);
            e.set_index_buffer(index.slice(..), wgpu::IndexFormat::Uint32);
            e.draw_indexed(0..n * d.shoots, 0, d.inst.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trees_are_deterministic_and_fill_the_outline() {
        for s in 0..CONIFERS.len() as u8 {
            let (a, b) = (grow(s, 1, 10.0), grow(s, 1, 10.0));
            assert_eq!(a.shoots, b.shoots);
            let (r, _) = crown_dims(&CONIFERS[s as usize], 1, 10.0);
            let mut reach: Vec<f32> = a.shoots.iter().map(|s| (Vec3::new((s.a & 65_535) as f32, (s.a >> 16) as f32, 0.0) / 65_535.0 * a.edge + a.corner).truncate().length()).collect();
            reach.sort_by(f32::total_cmp);
            let outer = reach[reach.len() * 995 / 1000];
            assert!(outer > 0.7 * r && outer < 1.3 * r, "{s}: {outer} vs {r}");
            assert!(a.shoots.len() > 3_000, "{s}: {}", a.shoots.len());
            assert_eq!(a.chunks.iter().map(|c| c.count as usize).sum::<usize>(), a.shoots.len());
        }
    }

    #[test]
    fn archetypes_match_the_heights() {
        let lib = library();
        for s in 0..=CONIFERS.len() as u32 {
            for v in 0..VARIANTS {
                for h in [2.0f32, 4.9, 6.1, 9.0, 16.0, 27.0] {
                    let a = &lib[archetype_of(s, v, h) as usize].arch;
                    assert_eq!((a.species as u32, a.variant), (s, v));
                }
            }
        }
        for t in lib {
            // The flare once grew without bound below ground on thin stems.
            // The stem is the first tube; the next one starts at uv.y = 0 again.
            let v = &t.arch.bark[0].vertices;
            let ring = v.iter().take_while(|v| v.uv[1] == 0.0).count();
            let end = v[ring..].iter().position(|v| v.uv[1] == 0.0).map_or(v.len(), |k| ring + k);
            let foot = v[..end].iter().filter(|v| v.pos[2] < 0.0).map(|v| v.pos[0].hypot(v.pos[1])).fold(0.0, f32::max);
            assert!(foot < 0.06 * t.arch.height_m, "{} m tree: foot {foot} m", t.arch.height_m);
        }
        assert_eq!(lib.len(), (CONIFERS.len() + 1) * PER_SPECIES as usize);
    }

    #[test]
    fn casters_outside_the_view_still_count_when_their_shadow_enters_it() {
        // Looking east with 45 degrees to each side; the planes pass through the eye.
        let planes = [(Vec3::new(1.0, 1.0, 0.0).normalize(), 0.0), (Vec3::new(1.0, -1.0, 0.0).normalize(), 0.0)];
        let west_sun = Vec3::new(1.0, 0.0, -0.4).normalize() * SHADOW_REACH_M; // shadows run east
        let behind = Vec3::new(-60.0, 0.0, 8.0);
        assert!(shadow_in_view(behind, 5.0, west_sun, &planes));
        assert!(!shadow_in_view(behind, 5.0, Vec3::new(-1.0, 0.0, -0.4).normalize() * SHADOW_REACH_M, &planes));
        assert!(shadow_in_view(Vec3::new(60.0, 0.0, 8.0), 5.0, -west_sun, &planes));
    }

    #[test]
    fn near_chunks_hold_every_shoot_once() {
        for t in library().iter().step_by(7) {
            let mut all = vec![Shoot::zeroed(); 3];
            let chunks = near_chunks(t, &mut all);
            assert_eq!(chunks.iter().map(|c| c.count as usize).sum::<usize>(), t.shoots.len());
            let key = |s: &Shoot| (s.a, s.b, s.c, s.d);
            let (mut a, mut b) = (all[3..].to_vec(), t.shoots.clone());
            a.sort_by_key(key);
            b.sort_by_key(key);
            assert_eq!(a, b);
            for c in &chunks {
                assert!(QUADS.contains(&c.quads) && c.count as usize <= CHUNK);
                let kinds = all[c.first as usize..][..c.count as usize].iter().map(|s| (s.c >> 16) & 15);
                assert!(kinds.into_iter().all(|k| (k == 2) == (c.quads == 2) && (k == 3) == (c.quads == 32)));
            }
        }
    }

    #[test]
    fn draw_classes_hold_their_chunks() {
        assert_eq!((class(0), class(QUADS.len() - 2)), ((QUADS[QUADS.len() - 1], CHUNK), (QUADS[1], CHUNK)));
        for n in 1..=CHUNK {
            let (quads, shoots) = class(CLASSES - n.div_ceil(STEP));
            assert!(quads == 1 && shoots >= n && shoots < n + STEP, "{n}: {shoots}");
        }
    }

    #[test]
    fn octahedral_axis_round_trips() {
        for v in [Vec3::X, Vec3::NEG_Z, Vec3::new(0.3, -0.5, -0.8).normalize()] {
            assert!(unoct(oct(v)).dot(v) > 0.999);
        }
    }
}
