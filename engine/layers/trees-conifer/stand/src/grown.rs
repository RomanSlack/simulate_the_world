//! Conifers whose boughs grew for light (proposed ADR 0174, rival to ADR 0106's drawn boughs).
//!
//! [`grow`] runs the tree year by year. The leader adds an increment with a whorl of limbs at its
//! end and more, weaker limbs along it. Every year each limb and each stretch of spray looks for
//! light through the leaf area the tree has built so far (Beer's law on a voxel grid, one ray up
//! and six slanted ones; neighbours of a stand darken the slanted ones, except on the open side).
//! A limb extends by the light at its tip, up to the crown outline the far spires have
//! ([`crown_radius`]). A stretch below the light compensation point drops its needles for good,
//! and a limb without needles dies and breaks back. So the needles end up on the outside, the
//! inside holds dead twigs, and the skirt survives where light reaches it.
//!
//! The live stretches then get flat, arched sprays: laterals as old as the wood they stand on,
//! and their own side shoots. The result is a list of **shoots** up to 14 cm long (`Tree::sprays`,
//! drawn as volumes of needles by `shaders/sprays.slang`) and the same shoots cut to 6 cm for the
//! single needles of ADR 0106 within a few metres.

use std::f32::consts::TAU;

use glam::Vec3;
use stw_trees_broadleaf::grow::{Archetype, LODS, Mesh, Rng};

use crate::near::{CONIFERS, ConiferSpecies, crown_dims, crown_radius};
use crate::shoots::{Axis, Bark, CHUNK, Chunk, Depths, Kind, Seg, Shoot, TUBE_RADIUS, Tree, bark_mesh, horizontal, record, shuffle, silhouette};

/// Longest shoot of `Tree::sprays` (m), and the unit of its packed length.
const PIECE: f32 = 0.13;
pub const SPRAY_LEN_UNIT: f32 = 0.0012;

/// How a species grows. Judged against photographs unless a source is named.
struct Habit {
    /// Limbs along a year's increment besides the whorl (Douglas fir: at least 15 per year with
    /// the whorl, Weiskittel et al. 2007).
    between: u32,
    /// Light (0 to 1) under which a stretch of spray drops its needles. Fir and spruce are shade
    /// tolerant, Douglas fir is intermediate (Silvics of North America).
    shade: f32,
    /// Sag of a limb 1.6 m long, and the rise of its young end (radians).
    sag: f32,
    lift: f32,
    /// Spacing of the laterals (m), and how far they leave the spray's plane (radians).
    spacing: f32,
    rough: f32,
    /// Laterals hang by this much (radians), and this share of them.
    hang: f32,
    hung: f32,
    /// Widest half of a spray (m).
    reach: f32,
}

fn habit(species: usize) -> Habit {
    match species {
        0 => Habit { between: 19, shade: 0.020, sag: 0.55, lift: 0.75, spacing: 0.055, rough: 0.70, hang: 0.45, hung: 0.45, reach: 0.38 },
        1 => Habit { between: 13, shade: 0.014, sag: 0.35, lift: 0.45, spacing: 0.060, rough: 0.30, hang: 0.15, hung: 0.2, reach: 0.34 },
        2 => Habit { between: 13, shade: 0.013, sag: 0.45, lift: 0.45, spacing: 0.046, rough: 0.36, hang: 0.25, hung: 0.3, reach: 0.27 },
        _ => Habit { between: 16, shade: 0.013, sag: 0.60, lift: 1.00, spacing: 0.048, rough: 0.45, hang: 0.95, hung: 0.65, reach: 0.30 },
    }
}

/// Numbers from an environment variable (comma separated), for tuning renders.
pub(crate) fn knobs<const N: usize>(name: &str, mut v: [f32; N]) -> [f32; N] {
    if let Ok(s) = std::env::var(name) {
        v.iter_mut().zip(s.split(',')).for_each(|(v, s)| *v = s.parse().unwrap_or(*v));
    }
    v
}

const VOX: f32 = 0.25;
/// Slanted light: six rays at 40 degrees, and the weight of the one from above.
const RAYS: usize = 6;
const ZENITH: f32 = 0.34;

/// Leaf silhouette per volume on a grid, and the light that is left at a point.
struct Shade {
    n: [usize; 3],
    lo: Vec3,
    a: Vec<f32>,
    /// Neighbours: how closed the stand is (0 to 1), its crown base and top (m), the open side.
    closed: f32,
    base: f32,
    top: f32,
    open: f32,
}

impl Shade {
    fn cell(&self, p: Vec3) -> Option<usize> {
        let c = (p - self.lo) / VOX;
        let ok = |v: f32, n: usize| v >= 0.0 && (v as usize) < n;
        (ok(c.x, self.n[0]) && ok(c.y, self.n[1]) && ok(c.z, self.n[2])).then(|| (c.z as usize * self.n[1] + c.y as usize) * self.n[0] + c.x as usize)
    }
    fn add(&mut self, p: Vec3, area: f32) {
        if let Some(k) = self.cell(p) {
            self.a[k] += area / (VOX * VOX * VOX);
        }
    }
    fn through(&self, p: Vec3, d: Vec3) -> f32 {
        let mut q = p + d * (0.75 * VOX);
        let mut sum = 0.0;
        while let Some(k) = self.cell(q) {
            sum += self.a[k];
            if sum * VOX > 6.0 {
                return 0.0;
            }
            q += d * VOX;
        }
        (-sum * VOX).exp()
    }
    fn light(&self, p: Vec3) -> f32 {
        let mut l = ZENITH * self.through(p, Vec3::Z);
        for k in 0..RAYS {
            let az = (k as f32 + 0.5) * TAU / RAYS as f32;
            let d = Vec3::new(az.cos() * 0.766, az.sin() * 0.766, 0.643);
            // A neighbour stands about 3 m off: the ray passes 2.5 m higher there.
            let under = ((self.top - p.z - 2.5) / (self.top - self.base).max(1.0)).clamp(0.0, 1.0);
            let side = 1.0 - 0.8 * (az - self.open).cos().max(0.0);
            l += (1.0 - ZENITH) / RAYS as f32 * (-2.6 * self.closed * side * under).exp() * self.through(p, d);
        }
        l
    }
}

struct Limb {
    z: f32,
    az: f32,
    /// Angle above horizontal where it leaves the stem.
    a0: f32,
    /// Share of the outline it can reach, and of a whorl limb's yearly growth.
    share: f32,
    /// Length at the end of each year since it sprouted.
    years: Vec<f32>,
    /// Needles start here (m from the stem).
    bare: f32,
    dead: Option<u32>,
    sag: f32,
    lift: f32,
    seed: u32,
}

impl Limb {
    fn len(&self) -> f32 {
        *self.years.last().unwrap_or(&0.0)
    }
    /// Its line in space at length `len`, in `n` pieces: it sags with its own weight and the young
    /// end turns up to the light.
    fn axis(&self, start: Vec3, len: f32, n: usize) -> Axis {
        let mut rng = Rng::new([self.seed, 1, 0, 0]);
        let heavy = (len / 1.6).min(1.5);
        let (sag, lift) = (self.sag * heavy, self.lift * heavy.min(1.0));
        let (mut p, mut pts, mut wander, mut az) = (start, vec![start], 0.0, self.az);
        for k in 0..n {
            let t = (k as f32 + 0.5) / n as f32;
            wander = 0.75 * wander + rng.range(-0.07, 0.07);
            az += wander * 0.6;
            let e = ((t - 0.45) / 0.55).max(0.0);
            let a = self.a0 - sag * (1.0 - (1.0 - t) * (1.0 - t)) + (sag * 0.8 + lift) * e * e + wander;
            p += Vec3::new(a.cos() * az.cos(), a.cos() * az.sin(), a.sin()) * (len / n as f32);
            pts.push(p);
        }
        Axis { pts, len }
    }
}

/// Half width of a spray `x` m behind the limb's tip.
fn half_width(hb: &Habit, x: f32, len: f32) -> f32 {
    (0.06 + 0.60 * x).min(hb.reach * (0.45 + 0.55 * (len / 1.6).min(1.0)))
}

/// Grows live conifer `species` (index into [`CONIFERS`]), `variant`, `h` m tall.
pub fn grow(species: u8, variant: u32, h: f32) -> Tree {
    let sp: &ConiferSpecies = &CONIFERS[species as usize];
    let mut hb = habit(species as usize);
    let tune = knobs("STW_GROW", [1.0; 6]);
    hb.shade *= tune[0];
    hb.between = (hb.between as f32 * tune[1]) as u32;
    hb.reach *= tune[2];
    hb.spacing *= tune[3];
    hb.sag *= tune[4];
    hb.rough *= tune[5];
    let mut rng = Rng::new([crate::LAYER_ID as u32, 0x4752_4f57 ^ species as u32, variant ^ (h * 16.0) as u32, 1]);
    let (r_max, base) = crown_dims(sp, variant, h);
    let envelope = |z: f32| crown_radius(sp, r_max, h - base, ((z - base) / (h - base)).max(0.0));
    let (lean, lean_az, sweep) = (rng.range(0.0, 0.04), rng.range(0.0, TAU), rng.range(-0.02, 0.02));
    let r_dbh = 0.5 * sp.dbh_over_h * h;
    let stem_at = |z: f32| Vec3::new(lean_az.cos(), lean_az.sin(), 0.0) * (lean * z + sweep * z * z / h) + Vec3::Z * z;
    let stem_r = |z: f32| r_dbh * (1.12 * (1.0 - z / h)).max(0.012).powf(0.9) + r_dbh * 0.38 * (-z.max(-0.5 * r_dbh) / (1.8 * r_dbh)).exp();
    let foot = |l: &Limb| stem_at(l.z) + Vec3::new(l.az.cos(), l.az.sin(), 0.0) * stem_r(l.z) * 0.85;

    // Years: the leader's increments, good and bad ones.
    let inc = sp.whorl_m * (h / 12.0).clamp(0.5, 1.0);
    let mut nodes = vec![0.0f32];
    while *nodes.last().unwrap() < h {
        nodes.push(nodes.last().unwrap() + inc * rng.range(0.7, 1.3));
    }
    let k = h / nodes.last().unwrap();
    nodes.iter_mut().for_each(|z| *z *= k);
    let last = nodes.len() - 1;

    let side = 1.3 * r_max + 1.0;
    let n = [(2.0 * side / VOX) as usize + 1, (2.0 * side / VOX) as usize + 1, (h / VOX) as usize + 4];
    let mut shade = Shade { n, lo: Vec3::new(-side, -side, 0.0), a: vec![0.0; n[0] * n[1] * n[2]], closed: [1.0, 0.6, 0.0, 0.1][variant as usize % 4], base, top: h * 0.92, open: rng.range(0.0, TAU) };
    let mut limbs: Vec<Limb> = Vec::new();
    let mut az0 = rng.range(0.0, TAU);
    for y in 1..=last {
        let (z0, z1) = (nodes[y - 1], nodes[y]);
        // The light the tree has made for itself.
        shade.a.fill(0.0);
        // The neighbours are as old as the tree.
        shade.top = (0.92 * z0).max(1.0);
        shade.base = base * z0 / h;
        for l in limbs.iter().filter(|l| l.dead.is_none()) {
            let len = l.len();
            let ax = l.axis(foot(l), len, 6);
            let mut s = l.bare + 0.1;
            while s < len {
                let (p, d) = ax.at(s);
                let w = half_width(&hb, len - s, len);
                let across = horizontal(d);
                for o in [-0.6, 0.0, 0.6] {
                    shade.add(p + across * o * w, 0.2 * 2.0 * w * 1.15 / 3.0);
                }
                s += 0.2;
            }
        }
        // Limbs grow, lose needles from the inside, and die.
        for l in limbs.iter_mut().filter(|l| l.dead.is_none()) {
            let len = l.len();
            let ax = l.axis(foot(l), len.max(0.05), 6);
            let tip = shade.light(ax.at(len).0 + Vec3::Z * 0.1);
            let vigour = ((tip - hb.shade) / (0.6 - hb.shade)).clamp(0.0, 1.0).powf(0.6);
            let mut s = l.bare + 0.1;
            while s < len {
                if shade.light(ax.at(s).0) < hb.shade {
                    l.bare = s + 0.1;
                }
                s += 0.2;
            }
            let out = Vec3::new(ax.pts[6].x, ax.pts[6].y, 0.0) - stem_at(l.z) * Vec3::new(1.0, 1.0, 0.0);
            let want = envelope(l.z) * l.share;
            let grown = if out.length() < want { inc * 0.55 * l.share.min(1.0) * vigour } else { 0.0 };
            l.years.push(len + grown);
            // Below the crown the far spires have, only the open side keeps its skirt.
            let skirt = base * (0.92 - 0.42 * (l.az - shade.open).cos().max(0.0));
            if l.bare > 0.85 * len.max(0.12) || (z1 > 0.7 * h && l.z < skirt) {
                l.dead = Some(y as u32);
            }
        }
        // New limbs: a whorl under the bud, weaker ones along the year's shoot.
        if y < last {
            let whorl = sp.per_whorl.0 + rng.u32() % (sp.per_whorl.1 - sp.per_whorl.0 + 1);
            az0 += 137.5f32.to_radians();
            let year = rng.range(0.82, 1.08);
            let few = ((z1 - z0) / 0.45).min(1.0);
            let between = (hb.between as f32 * few + rng.f()) as u32;
            for k in 0..whorl + between {
                let main = k < whorl;
                if rng.f() < if main { sp.missing.1 + 0.06 } else { 0.1 } {
                    continue;
                }
                let az = if main { az0 + k as f32 * TAU / whorl as f32 + rng.range(-0.3, 0.3) } else { rng.range(0.0, TAU) };
                let z = if main { z1 - rng.range(0.0, 0.05) } else { rng.range(z0, z1) };
                let t = ((z - base) / (h - base)).clamp(0.0, 1.0);
                let a0 = (sp.angle_base + (sp.angle_top + 6.0 - sp.angle_base) * t.powf(0.8)).to_radians() + rng.range(-0.22, 0.22);
                limbs.push(Limb {
                    z,
                    az,
                    a0,
                    // Between the whorls two in five stay short and hide the stem.
                    share: if main { year * rng.range(0.80, 1.12) } else if rng.f() < 0.4 { rng.range(0.12, 0.35) } else { rng.range(0.35, 0.88) },
                    years: vec![0.04],
                    bare: 0.0,
                    dead: None,
                    sag: hb.sag * (1.0 - 0.75 * t) * rng.range(0.7, 1.3),
                    lift: hb.lift * (1.0 - 0.6 * t) * rng.range(0.6, 1.3),
                    seed: rng.u32(),
                });
            }
        }
    }

    // Wood and sprays of the limbs that are left.
    let zs: Vec<f32> = {
        let mut v: Vec<f32> = vec![-0.9, -0.55, -0.3, -0.14];
        v.extend((0..10).map(|k| 6.0 * r_dbh * (k as f32 / 10.0).powf(1.6)));
        let (z0, n) = (6.0 * r_dbh, ((h - 6.0 * r_dbh) / 0.5).ceil().max(4.0) as usize);
        v.extend((0..=n).map(|k| z0 + (h - z0) * k as f32 / n as f32));
        v
    };
    let mut bark = vec![Bark { pts: zs.iter().map(|&z| stem_at(z)).collect(), radii: zs.iter().map(|&z| stem_r(z)).collect() }];
    let mut segs: Vec<Seg> = Vec::new();
    for l in &limbs {
        let mut rng = Rng::new([l.seed, 2, 0, 0]);
        let full = l.len();
        let gone = l.dead.map_or(0.0, |y| (last as u32 - y) as f32);
        // Dead limbs break back and fall, the thin ones first.
        if l.dead.is_some() && (full < 0.15 || rng.f() > sp.stubs * (0.5 + full) * (1.0 - gone / (20.0 + 25.0 * sp.stubs))) {
            continue;
        }
        let len = if l.dead.is_some() { full * (1.0 - 0.9 * rng.f() * (gone / 25.0).min(1.0)).max(0.15) } else { full };
        let ax = l.axis(foot(l), full, ((full / 0.09).ceil() as usize).clamp(3, 40));
        let r0 = (0.0035 + 0.0075 * full).min(0.55 * stem_r(l.z));
        let radius = |s: f32| r0 + (0.0016f32.min(r0) - r0) * (s / full).powf(0.8);
        if r0 > TUBE_RADIUS[0] {
            let m = (len / 0.25).ceil().max(2.0) as usize;
            bark.push(Bark { pts: (0..=m).map(|k| ax.at(len * k as f32 / m as f32).0).collect(), radii: (0..=m).map(|k| radius(len * k as f32 / m as f32)).collect() });
        }
        limb_sprays(&mut segs, &hb, l, &ax, len, [r0, radius(len)], &mut rng);
    }
    let top = Axis { pts: vec![stem_at(h - 0.45), stem_at(h - 0.2), stem_at(h)], len: 0.45 };
    pieces(&mut segs, &top, 0.0, 0.45, [0.006, 0.002], Vec3::X, |_| Kind::Live);

    // The last word on light, now with the real shoots: what is too dark is dead, and most of
    // that has fallen.
    let depth = Depths::new(&segs, sp.needle_m);
    segs.retain_mut(|s| {
        if !matches!(s.kind, Kind::Live | Kind::Tip) {
            return true;
        }
        let d = depth.at(s.p + s.dir * 0.5 * s.len);
        let light = 0.45 * (-d[4]).exp() + 0.1375 * d[..4].iter().map(|v| (-v).exp()).sum::<f32>();
        if light < hb.shade * rng.range(0.25, 0.8) {
            s.kind = Kind::Dead;
            return rng.f() < 0.35;
        }
        true
    });
    cones(&mut segs, species, h, &mut rng);
    pack(sp, species, variant, h, (r_max, base), stem_at(0.5 * (base + h)), segs, bark, &mut rng)
}

/// Cones in the upper crown: fir cones stand on the boughs, the others hang.
fn cones(segs: &mut Vec<Seg>, species: u8, h: f32, rng: &mut Rng) {
    let live: Vec<usize> = (0..segs.len()).filter(|&k| h > 9.0 && segs[k].kind == Kind::Tip && segs[k].p.z > h * 0.75).collect();
    let fir = species == 1 || species == 2;
    for _ in 0..(live.len() / 12).min(70) {
        let s = segs[live[rng.u32() as usize % live.len()]];
        let dir = if fir { Vec3::Z } else { (Vec3::NEG_Z + rng.unit() * 0.3).normalize() };
        segs.push(Seg { p: s.p, dir, up: s.dir, len: rng.range(0.05, 0.075) * if fir { 1.25 } else { 1.0 }, r: 0.012, kind: Kind::Cone });
    }
}

/// Cuts `axis` from `x0` to `x1` into shoots of at most [`PIECE`].
fn pieces(out: &mut Vec<Seg>, axis: &Axis, x0: f32, x1: f32, r: [f32; 2], up: Vec3, kind: impl Fn(f32) -> Kind) {
    let span = x1 - x0;
    if span < 0.012 {
        return;
    }
    let n = (span / PIECE).ceil() as usize;
    for k in 0..n {
        let (a, b) = (x0 + span * k as f32 / n as f32, x0 + span * (k + 1) as f32 / n as f32);
        let (p, q) = (axis.at(a).0, axis.at(b).0);
        let len = (q - p).length();
        if len < 1e-3 {
            continue;
        }
        let mut kd = kind(0.5 * (a + b));
        if k + 1 == n && kd == Kind::Live && x1 >= axis.len - 1e-3 {
            kd = Kind::Tip;
        }
        out.push(Seg { p, dir: (q - p) / len, up, len, r: r[0] + (r[1] - r[0]) * (0.5 * (a + b) - x0) / span, kind: kd });
    }
}

/// A side shoot from `p` along `d`: `bend` is added to its direction per metre.
fn lateral(p: Vec3, d: Vec3, len: f32, bend: Vec3, rng: &mut Rng) -> Axis {
    let n = ((len / 0.07).ceil() as usize).clamp(1, 8);
    let s = len / n as f32;
    let (mut q, mut d) = (p, d);
    let mut pts = vec![p];
    for _ in 0..n {
        d = (d + bend * s + rng.unit() * 0.06).normalize();
        q += d * s;
        pts.push(q);
    }
    Axis { pts, len }
}

fn limb_sprays(segs: &mut Vec<Seg>, hb: &Habit, l: &Limb, ax: &Axis, len: f32, r: [f32; 2], rng: &mut Rng) {
    let dead = l.dead.is_some();
    let from = if dead { len } else { l.bare.min(len) };
    pieces(segs, ax, 0.0, from, [r[0], r[0] + (r[1] - r[0]) * from / len], Vec3::Z, |_| if dead { Kind::Dead } else { Kind::Bare });
    if !dead {
        pieces(segs, ax, from, len, [r[0] + (r[1] - r[0]) * from / len, r[1]], Vec3::Z, |_| Kind::Live);
    }
    // The spray's plane leans a little to one side, more on strong limbs.
    let roll = rng.range(-0.35, 0.35);
    let mut s = 0.08 * len + rng.range(0.0, 0.05);
    let mut side = 1.0;
    while s < len - 0.02 {
        let (p, d) = ax.at(s);
        side = -side;
        let bare = s < from;
        let step = hb.spacing * rng.range(0.7, 1.3);
        // Dead twigs last a while on the bare wood.
        if bare && rng.f() < 0.72 {
            s += step;
            continue;
        }
        let strong = rng.f() < 0.12;
        let w = half_width(hb, len - s, len) * rng.range(0.55, 1.1) * if strong { 1.45 } else { 1.0 } * if bare { 0.6 } else { 1.0 };
        let flat = horizontal(d) * side;
        let up = flat.cross(d) * side;
        let tilt = roll * side + rng.range(-hb.rough, hb.rough);
        let across = flat * tilt.cos() + up * tilt.sin();
        let open = if strong { 0.65 } else { rng.range(0.80, 1.12) };
        let hang = if rng.f() < hb.hung { hb.hang * rng.range(0.6, 1.4) } else { 0.0 };
        let dir = (d * open.cos() + across * open.sin() - Vec3::Z * hang * 0.5).normalize();
        // Arched: out along the limb, down under their weight, up at the lit ends.
        let bend = d * 1.0 - Vec3::Z * (hang * 2.4 + 0.5) + Vec3::Z * 0.35;
        spray(segs, hb, p, dir, w, bend, up, bare, 0, rng);
        s += step;
    }
}

#[allow(clippy::too_many_arguments)]
fn spray(segs: &mut Vec<Seg>, hb: &Habit, p: Vec3, dir: Vec3, len: f32, bend: Vec3, up: Vec3, dead: bool, order: u32, rng: &mut Rng) {
    let len = len.max(0.055);
    let ax = lateral(p, dir, len, bend, rng);
    let r = [0.0011 + 0.0045 * len, 0.0009];
    pieces(segs, &ax, 0.0, len, r, up, |_| if dead { Kind::Dead } else { Kind::Live });
    if order >= 2 || len < 0.09 {
        return;
    }
    let mut s = 0.03 + rng.range(0.0, 0.03);
    let mut side = 1.0;
    while s < len - 0.025 {
        let (q, d) = ax.at(s);
        side = -side;
        s += hb.spacing * 1.05 * rng.range(0.7, 1.3);
        if dead && rng.f() < 0.6 {
            continue;
        }
        let l2 = (0.55 * (len - s) + 0.03).clamp(0.05, 0.22) * rng.range(0.7, 1.2);
        let tilt = rng.range(-hb.rough, hb.rough);
        let flat = d.cross(up).normalize_or_zero() * side;
        let across = flat * tilt.cos() + up * tilt.sin();
        let a = rng.range(0.75, 1.0);
        spray(segs, hb, q, (d * a.cos() + across * a.sin()).normalize(), l2, d * 1.4 - Vec3::Z * 0.3, up, dead, order + 1, rng);
    }
}

#[allow(clippy::too_many_arguments)]
fn pack(sp: &ConiferSpecies, species: u8, variant: u32, h: f32, (r_max, base): (f32, f32), crown_c: Vec3, segs: Vec<Seg>, wood: Vec<Bark>, rng: &mut Rng) -> Tree {
    let depth = Depths::new(&segs, sp.needle_m);
    let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
    for s in &segs {
        lo = lo.min(s.p).min(s.p + s.dir * s.len);
        hi = hi.max(s.p).max(s.p + s.dir * s.len);
    }
    let edge = (hi - lo).max_element() + 1e-3;
    let (mut shoots, mut sprays, mut chunks) = (Vec::<Shoot>::new(), Vec::<Shoot>::new(), Vec::<Chunk>::new());
    let mut k = 0;
    while k < segs.len() {
        // A chunk is full when either list is.
        let (first, first_spray, k0) = (shoots.len(), sprays.len(), k);
        while k < segs.len() && sprays.len() - first_spray < CHUNK {
            let s = &segs[k];
            let m = if s.kind == Kind::Cone { 1 } else { (s.len / 0.065).ceil().max(1.0) as usize };
            if shoots.len() - first + m > CHUNK {
                break;
            }
            let id = rng.u32() >> 24;
            sprays.push(record(s, lo, edge, &depth, id, SPRAY_LEN_UNIT));
            for j in 0..m {
                let kind = if s.kind == Kind::Tip && j + 1 < m { Kind::Live } else { s.kind };
                let part = Seg { p: s.p + s.dir * (s.len * j as f32 / m as f32), len: s.len / m as f32, kind, ..*s };
                shoots.push(record(&part, lo, edge, &depth, rng.u32() >> 24, 0.0006));
            }
            k += 1;
        }
        let part = &segs[k0..k];
        let centre = part.iter().map(|s| s.p).sum::<Vec3>() / part.len() as f32;
        let radius = part.iter().map(|s| (s.p - centre).length()).fold(0.0, f32::max) + 0.17;
        shuffle(&mut shoots[first..], rng);
        shuffle(&mut sprays[first_spray..], rng);
        chunks.push(Chunk { centre, radius, first: first as u32, count: (shoots.len() - first) as u32, spray: [first_spray as u32, (sprays.len() - first_spray) as u32] });
    }
    let bark: [Mesh; LODS] = bark_mesh(&wood, rng.range(0.0, TAU));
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
    Tree { arch, shoots, sprays, chunks, corner: lo, edge }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grown_trees_repeat_and_keep_the_outline() {
        for s in 0..CONIFERS.len() as u8 {
            for (v, h) in [(0, 17.0), (1, 10.0), (3, 2.6)] {
                let (a, b) = (grow(s, v, h), grow(s, v, h));
                assert_eq!(a.sprays, b.sprays);
                assert_eq!(a.shoots, b.shoots);
                assert_eq!(a.chunks.iter().map(|c| c.spray[1] as usize).sum::<usize>(), a.sprays.len());
                assert!(a.chunks.iter().all(|c| c.count as usize <= CHUNK && c.spray[1] as usize <= CHUNK));
                let (r, _) = crown_dims(&CONIFERS[s as usize], v, h);
                let mut reach: Vec<f32> = a.sprays.iter().map(|s| (Vec3::new((s.a & 65_535) as f32, (s.a >> 16) as f32, 0.0) / 65_535.0 * a.edge + a.corner).truncate().length()).collect();
                reach.sort_by(f32::total_cmp);
                let outer = reach[reach.len() * 99 / 100];
                assert!(outer > 0.65 * r && outer < 1.35 * r, "{s} v{v} {h} m: {outer} vs {r}");
            }
        }
    }

    /// Needles live on the outside: the inner half of the crown's radius holds few of them.
    #[test]
    fn the_core_of_a_wide_crown_is_bare() {
        let t = grow(0, 2, 17.0);
        let (r, base) = crown_dims(&CONIFERS[0], 2, 17.0);
        let (mut inner, mut all) = (0, 0);
        for s in &t.sprays {
            let p = Vec3::new((s.a & 65_535) as f32, (s.a >> 16) as f32, (s.b & 65_535) as f32) / 65_535.0 * t.edge + t.corner;
            if (s.c >> 16) & 15 <= 1 && p.z > base && p.z < 8.0 {
                all += 1;
                inner += (p.truncate().length() < 0.4 * r) as usize;
            }
        }
        assert!(all > 1000 && inner * 8 < all, "{inner} of {all}");
    }
}
