//! Crowns grown from the light inwards (proposed ADR 0179).
//!
//! The first crowns (`crown.rs`) colonise one cloud of points at one step length: the limbs
//! run bare to the foliage, and the middle branches are missing. Here the order is reversed.
//!
//! 1. Hashed points fill the lit outer shell of the crown, denser outside and above. Each one
//!    will carry one leafy branchlet.
//! 2. The points are split into clusters, each cluster into smaller ones, five times. That
//!    is space colonisation (Runions, Lane and Prusinkiewicz 2007) with a kill distance that
//!    shrinks by about half per order, so no order between trunk and branchlet can be missing.
//!    Clusters draw together a little: sprays with gaps between them.
//! 3. Every cluster grows one branch from the branch that serves the cluster around it, at a
//!    fork angle of 32 to 62 degrees, to its farthest point.
//! 4. Shoots sit on the branchlets, leaves on the shoots by their stalks. Nothing floats.
//! 5. Thickness runs from the shoots down by the pipe rule (Shinozaki et al. 1964), then each
//!    piece of wood bends under the weight it carries. Shaded inner limbs keep dead, broken
//!    branches.

use glam::{Quat, Vec2, Vec3};

use crate::crown::{Crown, Raw, close_rings, frame, pack};
use crate::grow::{Branch, LODS, Mesh, Rng, tube};
use crate::species::{BOX_ELDER, FREMONT_COTTONWOOD, NARROWLEAF_COTTONWOOD, PEACHLEAF_WILLOW, SPECIES};

/// Thinnest drawn wood per LOD (m, radius).
const WOOD_MIN_R: [f32; LODS] = [0.0018, 0.02, 0.07];
/// Radius of a leafy shoot at its foot (m): the thickest twig piece of the leaf shader.
pub const SHOOT_R: f32 = 0.003;
/// Orders of wood: trunk 0, limbs 1, down to branchlets 5. Shoots are the seventh.
const ORDERS: usize = 6;

/// What a species adds to `Species`.
struct Form {
    limbs: (u32, u32),
    branchlets: usize,
    /// Height of a spray over its width.
    flat: f32,
    /// Length of a twig piece (m). A shoot has one to three.
    piece: f32,
    /// Leaves hang (1) or stand (0).
    hang: f32,
    /// Leaflets on one leaf stalk: 1 for a simple leaf.
    leaflets: u32,
}

fn form(species: u8) -> Option<Form> {
    Some(match species {
        FREMONT_COTTONWOOD => Form { limbs: (5, 7), branchlets: 6400, flat: 0.6, piece: 0.15, hang: 0.6, leaflets: 1 },
        NARROWLEAF_COTTONWOOD => Form { limbs: (5, 7), branchlets: 2600, flat: 0.8, piece: 0.15, hang: 0.4, leaflets: 1 },
        BOX_ELDER => Form { limbs: (4, 6), branchlets: 1700, flat: 0.6, piece: 0.13, hang: 0.6, leaflets: 5 },
        PEACHLEAF_WILLOW => Form { limbs: (4, 6), branchlets: 2000, flat: 0.8, piece: 0.18, hang: 0.9, leaflets: 1 },
        _ => return None,
    })
}

struct Node {
    p: Vec3,
    parent: usize,
    order: u8,
}

struct Tree {
    nodes: Vec<Node>,
    points: Vec<Vec3>,
    rng: Rng,
    h: f32,
    fork: f32,
    flat: f32,
    limbs: usize,
    /// Parts of a cluster in the middle orders.
    parts: usize,
    /// The trunk divides low: limbs leave it within this height above the fork (m).
    crotch: f32,
}

/// Splits `idx` into at most `k` groups of near points (k-means, seeded far apart).
fn cluster(points: &[Vec3], idx: &[usize], k: usize, rng: &mut Rng) -> Vec<Vec<usize>> {
    if idx.len() <= k {
        return idx.iter().map(|&i| vec![i]).collect();
    }
    let mut centres = vec![points[idx[rng.u32() as usize % idx.len()]]];
    while centres.len() < k {
        let d: Vec<f32> = idx.iter().map(|&i| centres.iter().map(|c| c.distance_squared(points[i])).fold(f32::MAX, f32::min)).collect();
        let mut x = rng.f() * d.iter().sum::<f32>();
        let at = d.iter().position(|v| { x -= v; x <= 0.0 }).unwrap_or(idx.len() - 1);
        centres.push(points[idx[at]]);
    }
    let mut groups = Vec::new();
    for _ in 0..7 {
        groups = vec![Vec::new(); k];
        for &i in idx {
            let near = (0..k).min_by(|&a, &b| centres[a].distance_squared(points[i]).total_cmp(&centres[b].distance_squared(points[i]))).unwrap();
            groups[near].push(i);
        }
        for (c, g) in centres.iter_mut().zip(&groups) {
            if !g.is_empty() {
                *c = mean(points, g);
            }
        }
    }
    groups.retain(|g| !g.is_empty());
    groups
}

fn mean(points: &[Vec3], g: &[usize]) -> Vec3 {
    g.iter().map(|&i| points[i]).sum::<Vec3>() / g.len() as f32
}

impl Tree {
    /// A branch from node `from`, leaving along `d0`, to `b`: a Hermite curve that wanders a
    /// little and turns up at its end. Returns its nodes, `from` first.
    fn branch(&mut self, from: usize, d0: Vec3, b: Vec3, seg: f32, wander: f32, order: u8) -> Vec<usize> {
        let a = self.nodes[from].p;
        let l = a.distance(b).max(1e-3);
        let to = (b - a) / l;
        let d1 = (to + Vec3::Z * 0.25).normalize();
        let n = ((l / seg).ceil() as usize).max(3);
        let rng = &mut self.rng;
        let u = d0.cross(rng.unit()).normalize_or(Vec3::X);
        let v = to.cross(u);
        let (f1, f2) = (rng.range(1.2, 3.2), rng.range(1.2, 3.2));
        #[allow(clippy::approx_constant)] // the crowns that were judged grew with this value
        let (p1, p2) = (rng.range(0.0, 6.28), rng.range(0.0, 6.28));
        let mut ids = vec![from];
        for i in 1..=n {
            let s = i as f32 / n as f32;
            let (s2, s3) = (s * s, s * s * s);
            let mut p = a * (2.0 * s3 - 3.0 * s2 + 1.0) + d0 * ((s3 - 2.0 * s2 + s) * l * 1.1) + b * (3.0 * s2 - 2.0 * s3) + d1 * ((s3 - s2) * l * 0.9);
            let w = wander * l * (std::f32::consts::PI * s).sin().max(0.0).powf(0.7);
            p += u * (w * (f1 * std::f32::consts::PI * s + p1).sin()) + v * (w * (f2 * std::f32::consts::PI * s + p2).sin());
            if i < n {
                p += rng.unit() * (0.014 * l).min(0.06);
            }
            self.nodes.push(Node { p, parent: *ids.last().unwrap(), order });
            ids.push(self.nodes.len() - 1);
        }
        ids
    }

    fn tangent(&self, br: &[usize], i: usize) -> Vec3 {
        (self.nodes[br[(i + 1).min(br.len() - 1)]].p - self.nodes[br[i.saturating_sub(1)]].p).normalize_or(Vec3::Z)
    }

    /// Splits a cluster and draws each part toward its centre.
    fn split(&mut self, idx: &[usize], lv: usize) -> Vec<Vec<usize>> {
        let k = if lv == 0 { self.limbs } else if lv == 4 { idx.len() } else { self.parts };
        let parts = cluster(&self.points, idx, k, &mut self.rng);
        let pull = [0.91, 0.88, 0.84, 0.82, 1.0][lv];
        let flat = [1.0, 1.0, self.flat + 0.15, self.flat, 1.0][lv];
        for g in &parts {
            let m = mean(&self.points, g);
            for &i in g {
                self.points[i] = m + (self.points[i] - m) * Vec3::new(pull, pull, pull * flat);
            }
        }
        parts
    }

    /// `br` serves the points `parts`: the part at its tip stays with it, every other one gets
    /// a branch of its own.
    fn colonise(&mut self, parts: Vec<Vec<usize>>, br: &[usize], lv: usize) {
        let tip = self.nodes[*br.last().unwrap()].p;
        let gap = |t: &Self, g: &[usize]| g.iter().map(|&i| t.points[i].distance_squared(tip)).fold(f32::MAX, f32::min);
        let own = (0..parts.len()).min_by(|&a, &b| gap(self, &parts[a]).total_cmp(&gap(self, &parts[b]))).unwrap();
        let mut order: Vec<usize> = (0..parts.len()).collect();
        order.sort_by_key(|&j| (std::cmp::Reverse(parts[j].len()), j));
        let mut used = vec![0.0f32; br.len() + 1];
        // Least rise toward the cluster (sine): limbs climb, twigs go anywhere.
        let need = [0.62, 0.30, 0.05, -0.3, -1.0][lv];
        for j in order {
            let g = &parts[j];
            if j == own {
                self.deeper(g, br, lv + 1);
                continue;
            }
            let centre = mean(&self.points, g);
            let org = self.nodes[br[br.len() / 3]].p;
            let far = |i: usize| self.points[i].distance(org) + 0.15 * self.points[i].z;
            let target = self.points[g.iter().copied().max_by(|&a, &b| far(a).total_cmp(&far(b))).unwrap()];
            let mut best = (f32::MAX, br.len() - 1);
            for i in 1..br.len() {
                let n = self.nodes[br[i]].p;
                if if lv == 0 { n.z < self.fork } else { (i as f32) < 0.11 * br.len() as f32 } {
                    continue;
                }
                let v = centre - n;
                let l = v.length().max(1e-3);
                let along = v.dot(self.tangent(br, i)) / l;
                // Limbs never share a node of the trunk.
                let crowd = if lv < 2 { 3.0 } else { 1.0 };
                let high = if lv == 0 { (n.z - self.fork - self.crotch).max(0.0) * 2.0 } else { 0.0 };
                let cost = high + l * (1.8 * (need - v.z / l).max(0.0) + 1.0 + 1.76 * (0.6 - along).max(0.0) + 0.35 * (along - 0.9).max(0.0) + crowd * (0.22 * used[i] + 0.1 * (used[i - 1] + used[i + 1])));
                if cost < best.0 {
                    best = (cost, i);
                }
            }
            let i = best.1;
            used[i] += 1.0;
            let from = br[i];
            let along = self.tangent(br, i);
            let v = (target - self.nodes[from].p).normalize_or(Vec3::Z);
            let side = (v - along * v.dot(along) + self.rng.unit() * 1e-3).normalize();
            let ang = if lv == 0 { self.rng.range(32.0, 55.0) } else { self.rng.range(35.0, 62.0) }.to_radians();
            let s = (self.h / 20.0).clamp(0.6, 1.1);
            let seg = [0.44, 0.36, 0.26, 0.2, 0.15][lv] * s;
            let child = self.branch(from, along * ang.cos() + side * ang.sin(), target, seg, 0.035, lv as u8 + 1);
            self.deeper(g, &child, lv + 1);
        }
    }

    fn deeper(&mut self, g: &[usize], br: &[usize], lv: usize) {
        if lv + 1 < ORDERS {
            let parts = self.split(g, lv);
            self.colonise(parts, br, lv);
        }
    }
}

/// Wood and foliage before packing, for the tests.
pub struct Grown {
    pub chains: Vec<Branch>,
    /// Order of each chain's first own node.
    pub orders: Vec<u8>,
    pub raw: Vec<Raw>,
    /// Where every shoot starts.
    pub shoots: Vec<Vec3>,
    /// Pipe exponent.
    pub exponent: f32,
    centre: Vec3,
    radii: Vec3,
    /// Length of a twig piece (m).
    pub piece: f32,
    rng: Rng,
}

pub fn grow(species: u8, variant: u32, h: f32) -> Option<Grown> {
    let f = form(species)?;
    let sp = &SPECIES[species as usize];
    let tau = std::f32::consts::TAU;
    let mut rng = Rng::new([crate::LAYER_ID as u32, 1790 + species as u32, variant, crate::GENERATOR_VERSION]);

    // The lit shell. Crown width and height as before (ADR 0094).
    let base = sp.crown_base * h * rng.range(0.8, 1.3);
    let rxy = sp.crown_radius(h) * rng.range(0.82, 1.12);
    let rz = 0.5 * (h - base);
    let lean = Vec2::from_angle(rng.range(0.0, tau)) * rng.range(0.0, 0.05) * h;
    let c = lean.extend(base + rz);
    let radii = Vec3::new(rxy, rxy, rz);
    let bulges: Vec<(Vec3, f32)> = (0..12).map(|_| (rng.unit(), rng.range(-0.32, 0.28))).collect();
    // Shade or an old break thins one side.
    let (weak, loss) = (Vec2::from_angle(rng.range(0.0, tau)), rng.range(0.1, 0.7));
    let mut points = Vec::with_capacity(f.branchlets);
    while points.len() < f.branchlets {
        let d = rng.unit();
        let out = 1.0 + bulges.iter().map(|(b, a)| a * (-6.0 * (1.0 - d.dot(*b))).exp()).sum::<f32>();
        let e = if d.z > 0.0 { sp.crown_top_exp } else { 2.0 };
        let r = (d.x.hypot(d.y).powf(e) + d.z.abs().powf(e)).powf(-1.0 / e);
        let depth = 0.62 * rng.f().powf(1.4);
        let p = c + d * radii * (r * (1.0 - depth) * out);
        // The underside is in shade.
        let thin = loss * d.truncate().dot(weak).max(0.0).powi(2);
        if d.z < -0.25 && rng.f() < 0.5 || rng.f() < thin || p.z < 0.09 * h {
            continue;
        }
        // No skirt around the trunk: the lowest foliage hangs at the ends of the limbs.
        let q = (p - c) / radii;
        if q.z < -0.3 && q.truncate().length() < 0.55 && rng.f() < 0.92 {
            continue;
        }
        points.push(p);
    }

    // Several stems divide just above the ground.
    let many = sp.stems.0 + rng.u32() % (sp.stems.1 - sp.stems.0 + 1) > 1;
    let fork = if many { rng.range(0.02, 0.06) } else { sp.fork * rng.range(0.8, 1.3) } * h;
    let limbs = (f.limbs.0 + rng.u32() % (f.limbs.1 - f.limbs.0 + 1)) as usize;
    // Old valley cottonwoods and box elders mostly divide low into several big stems; the rest
    // keep one trunk up through the crown.
    let divides = many || species != NARROWLEAF_COTTONWOOD && rng.f() < 0.65;
    let (lead, crotch) = if divides { (rng.range(-0.9, -0.3), 0.10 * h) } else { (rng.range(0.3, 0.9), h) };
    let mut t = Tree { nodes: vec![Node { p: Vec3::NEG_Z * 0.3, parent: usize::MAX, order: 0 }], points, rng, h, fork, flat: f.flat, limbs, parts: if f.branchlets > 4000 { 5 } else { 4 }, crotch };
    let all: Vec<usize> = (0..f.branchlets).collect();
    let parts = t.split(&all, 0);
    let top = |g: &Vec<usize>| { let m = mean(&t.points, g) - c; m.z - lead * m.truncate().length() };
    let leader = parts.iter().max_by(|a, b| top(a).total_cmp(&top(b))).unwrap();
    let high = |i: usize| { let q = t.points[i] - c; q.z - 0.3 * q.truncate().length() };
    let tip = t.points[leader.iter().copied().max_by(|&a, &b| high(a).total_cmp(&high(b))).unwrap()];
    let up = (Vec3::Z + t.rng.unit() * if divides { 0.26 } else { 0.14 }).normalize();
    let trunk = t.branch(0, up, tip, 0.03 * h, if divides { 0.022 } else { 0.014 }, 0);
    t.colonise(parts, &trunk, 0);
    let Tree { mut nodes, mut rng, .. } = t;
    let n = nodes.len();

    // Leafy shoots: how many each node carries.
    let mut kids = vec![0u32; n];
    nodes.iter().skip(1).for_each(|k| kids[k.parent] += 1);
    let sprout: Vec<u32> = (0..n)
        .map(|i| match (nodes[i].order, kids[i]) {
            (0..=2, _) => 0,
            (_, 0) => 3,
            (5, _) => 1 + rng.u32() % 2,
            (4, _) => rng.u32() % 2,
            _ => 0,
        })
        .collect();

    // Pipe rule from the shoots down. The exponent that gives the measured trunk is lower than
    // the 2.3 of young crowns, because old wood keeps pipes of lost branches.
    let mut pipes: Vec<f32> = sprout.iter().map(|&s| s as f32).collect();
    let mut pull: Vec<Vec3> = (0..n).map(|i| nodes[i].p * (pipes[i] + 0.1)).collect();
    let mut load: Vec<f32> = pipes.iter().map(|p| p + 0.1).collect();
    for i in (1..n).rev() {
        pipes[i] = pipes[i].max(0.6);
        let (a, b, c) = (pipes[i], pull[i], load[i]);
        let q = nodes[i].parent;
        pipes[q] += a;
        pull[q] += b;
        load[q] += c;
    }
    let trunk_r = 0.5 * sp.dbh_over_h * h;
    let exponent = pipes[0].ln() / (trunk_r / SHOOT_R).ln();
    let radius: Vec<f32> = pipes.iter().map(|p| SHOOT_R * p.powf(1.0 / exponent)).collect();

    // Bending under the load each piece carries, less where wood is thick.
    let old: Vec<Vec3> = nodes.iter().map(|k| k.p).collect();
    let mut turn = vec![Quat::IDENTITY; n];
    for i in 1..n {
        let q = nodes[i].parent;
        let arm = (pull[i] / load[i] - old[i]) * Vec3::new(1.0, 1.0, 0.0);
        let ds = old[i].distance(old[q]);
        let ang = (0.0011 * arm.length() * radius[i].powf(-1.25) * ds).min(0.1);
        let axis = Vec3::Z.cross(arm).normalize_or(Vec3::X);
        turn[i] = Quat::from_axis_angle(axis, ang) * turn[q];
        nodes[i].p = nodes[q].p + turn[i] * (old[i] - old[q]);
    }

    // Tubes along the thickest child.
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); n];
    for i in 1..n {
        children[nodes[i].parent].push(i);
    }
    for k in &mut children {
        k.sort_by(|&a, &b| pipes[b].total_cmp(&pipes[a]).then(a.cmp(&b)));
    }
    let (mut chains, mut orders) = (Vec::new(), Vec::new());
    let mut starts = vec![0usize];
    while let Some(s) = starts.pop() {
        let (mut pts, mut rad) = (Vec::new(), Vec::new());
        if s > 0 {
            // A collar where a branch leaves the wood below it.
            let below = nodes[s].parent;
            pts.push(nodes[below].p);
            rad.push((radius[s] * 1.7).min(radius[below] * 0.85).max(radius[s]));
        }
        let mut i = s;
        let mut way = 0.0;
        let mut wood = rad.last().copied().unwrap_or(0.0);
        loop {
            let p = nodes[i].p;
            let foot = if s == 0 { 0.75 * (-p.z.max(0.0) / (0.03 * h)).exp() } else { 0.0 };
            // Wood narrows by at most a seventh of its length, so a fork has no shoulder.
            wood = radius[i].max(wood - 0.14 * pts.last().map_or(0.0, |q: &Vec3| q.distance(p)));
            // Where it comes out of the wood below, a branch swells.
            way += pts.last().map_or(0.0, |q: &Vec3| q.distance(p));
            let collar = if s > 0 {
                let below = radius[nodes[s].parent];
                (0.55 * (-(way - below).max(0.0) / (2.2 * radius[s])).exp()).min((0.95 * below / wood - 1.0).max(0.0))
            } else {
                0.0
            };
            pts.push(p);
            rad.push(wood * (1.0 + foot + collar));
            starts.extend(children[i].iter().skip(1));
            let Some(&k) = children[i].first() else { break };
            i = k;
        }
        if s == 0 {
            close_rings(&mut pts, &mut rad);
        }
        orders.push(nodes[s].order);
        chains.push(Branch { pts, radii: rad, ribs: if s == 0 { 1.0 } else { 0.0 }, phase: 1.7 * chains.len() as f32 + variant as f32 });
    }

    // Shade kills inner branches: bare, crooked, broken off, some across the others.
    let inner: Vec<usize> = (1..n).filter(|&i| (1..=2).contains(&nodes[i].order) && radius[i] > 0.02 && ((nodes[i].p - c) / radii).length() < 0.62).collect();
    if !inner.is_empty() {
        for _ in 0..10 + rng.u32() % 12 {
            let i = inner[rng.u32() as usize % inner.len()];
            let along = (nodes[i].p - nodes[nodes[i].parent].p).normalize_or(Vec3::Z);
            let mut stubs = vec![(nodes[i].p, (along * 0.4 + rng.unit()).normalize(), radius[i] * rng.range(0.25, 0.5), rng.range(0.05, 0.13) * h)];
            for _ in 0..rng.u32() % 4 {
                let (p, d, r, l) = stubs[0];
                stubs.push((p, d, r * 0.45, l * rng.range(0.25, 0.6)));
            }
            let mut limb: Vec<Vec3> = Vec::new();
            for (j, (mut p, mut d, r, l)) in stubs.into_iter().enumerate() {
                if j > 0 {
                    p = limb[1 + rng.u32() as usize % (limb.len() - 1)];
                    d = (d * 0.7 + rng.unit()).normalize();
                }
                let steps = ((l / 0.2) as usize).max(2);
                let (mut pts, mut rad) = (vec![p], vec![r * 1.4]);
                for s in 1..=steps {
                    p += d * (l / steps as f32);
                    d = (d + rng.unit() * 0.24 - Vec3::Z * 0.05).normalize();
                    pts.push(p);
                    rad.push(r * (1.0 - 0.75 * s as f32 / steps as f32));
                }
                // The broken end closes in a ragged point.
                pts.push(p + d * (2.5 * r));
                rad.push(0.05 * r);
                if j == 0 {
                    limb = pts.clone();
                }
                orders.push(nodes[i].order + 1 + (j > 0) as u8);
                chains.push(Branch { pts, radii: rad, ribs: 0.0, phase: j as f32 });
            }
        }
    }

    // Shoots and leaves. Light decides how many leaves a shoot keeps.
    let one = sp.blade_m * sp.blade_m * sp.blade_w * 0.5;
    let count = sp.crown_lai * std::f32::consts::PI * rxy * rxy / one / f.leaflets as f32;
    let mut shoots = Vec::new();
    // Boughs differ: some are dense, some thin, a few dead.
    let mut bough = vec![1.0f32; n];
    for i in 1..n {
        let q = nodes[i].parent;
        bough[i] = if nodes[i].order == 4 && nodes[q].order < 4 {
            if rng.f() < 0.05 { 0.0 } else { 0.25 + 1.5 * rng.f() }
        } else {
            bough[q]
        };
        let along = (nodes[i].p - nodes[nodes[i].parent].p).normalize_or(Vec3::Z);
        let q = (nodes[i].p - c) / radii;
        let lit = ((q.length() - 0.3) / 0.55).clamp(0.0, 1.0) * (0.75 + 0.25 * q.z.clamp(-1.0, 1.0));
        // A dead bough has lost most of its fine twigs.
        let dead = bough[i] == 0.0;
        for _ in 0..if dead { sprout[i] / 3 } else { sprout[i] } {
            let end = kids[i] == 0;
            let d = (along * if end { 1.1 } else { 0.6 } + rng.unit() * 0.9 + Vec3::Z * 0.12).normalize();
            let pieces = if dead { 1 } else { 1 + rng.u32() % 3 };
            let vigour = bough[i] * (0.12 + lit) * rng.range(0.5, 1.4) * (0.6 + 0.2 * pieces as f32);
            shoots.push((nodes[i].p, d, pieces, vigour));
        }
    }
    let total: f32 = shoots.iter().map(|s| s.3).sum();
    let mut raw: Vec<Raw> = Vec::new();
    // A straight piece of twig from `a`, of thickness class 0 (at the wood) to 3 (the tip).
    let twig = |raw: &mut Vec<Raw>, a: Vec3, d: Vec3, class: u32| {
        raw.push((a + d * (0.5 * f.piece), d, frame(d).0, -(class as f32 + 1.0)));
        a + d * f.piece
    };
    for &(foot, d, pieces, vigour) in &shoots {
        // The shoot bends under its leaves.
        let mut joints = vec![(foot, d)];
        for s in 0..pieces {
            let (p, d) = joints[s as usize];
            let p = twig(&mut raw, p, d, 4 - pieces + s);
            joints.push((p, (d + rng.unit() * 0.25 - Vec3::Z * (0.12 + 0.25 * f.hang * s as f32)).normalize()));
        }
        let leaves = (vigour / total * count + rng.f()) as u32;
        let (u, v) = frame(d);
        let phase = rng.range(0.0, tau);
        let paired = f.leaflets > 1;
        for j in 0..leaves {
            // Leaves crowd toward the tip; one ends the shoot.
            let s = (j as f32 + rng.range(0.2, 0.8)) / leaves as f32;
            let s = if j == 0 { 1.0 } else { 0.1 + 0.9 * s.powf(0.7) } * pieces as f32;
            let k = (s as usize).min(pieces as usize - 1);
            let node = joints[k].0.lerp(joints[k + 1].0, s - k as f32);
            let d = joints[k].1;
            // Alternate leaves turn 2/5 of a circle, opposite pairs a quarter.
            let ang = phase + if paired { (j / 2) as f32 * 0.25 * tau + (j % 2) as f32 * 0.5 * tau } else { j as f32 * 0.4 * tau } + rng.range(-0.3, 0.3);
            let side = u * ang.cos() + v * ang.sin();
            let out = ((node - c) / radii).normalize_or(Vec3::Z);
            let hang = f.hang * rng.range(0.2, 1.5);
            let stalk = (side * 0.8 + d * if j == 0 { 0.9 } else { 0.4 } - Vec3::Z * hang).normalize();
            let face = Vec3::Z * 0.75 + out * 0.45 + rng.unit() * 0.75;
            let blade = |raw: &mut Vec<Raw>, foot: Vec3, dir: Vec3, rng: &mut Rng| {
                let size = rng.range(0.5, 1.4);
                let nrm = (face - dir * face.dot(dir)).normalize_or(Vec3::Z);
                // The shader draws the petiole from the foot, then the blade.
                raw.push((foot + dir * ((0.4 + sp.leaf.petiole()) * size * sp.blade_m), dir, nrm, size));
            };
            if !paired {
                blade(&mut raw, node, stalk, &mut rng);
                continue;
            }
            // A pinnate leaf: a stalk with pairs of leaflets and one at the end.
            let tip = twig(&mut raw, node, stalk, 3);
            let across = stalk.cross(face).normalize_or(Vec3::X);
            for k in 0..f.leaflets {
                let (at, turn) = if k + 1 == f.leaflets { (1.0, 0.0) } else { (0.45 + 0.35 * (k / 2) as f32, if k % 2 == 0 { 1.0 } else { -1.0 }) };
                let dir = (stalk + across * (turn * 1.1) - Vec3::Z * 0.15).normalize();
                blade(&mut raw, node.lerp(tip, at), dir, &mut rng);
            }
        }
    }
    let shoots = shoots.iter().map(|s| s.0).collect();
    Some(Grown { chains, orders, raw, shoots, exponent, centre: c, radii, piece: f.piece, rng })
}

pub fn crown(species: u8, variant: u32, h: f32) -> Option<Crown> {
    let g = grow(species, variant, h)?;
    let mut bark: [Mesh; LODS] = Default::default();
    for (l, m) in bark.iter_mut().enumerate() {
        for b in &g.chains {
            let keep = b.radii.iter().take_while(|&&r| r >= WOOD_MIN_R[l]).count();
            if keep > 1 {
                tube(m, &Branch { pts: b.pts[..keep].to_vec(), radii: b.radii[..keep].to_vec(), ribs: b.ribs, phase: b.phase }, WOOD_MIN_R[l], l);
            }
        }
    }
    let reach: Vec<Vec3> = g.chains.iter().flat_map(|b| b.pts.iter().copied()).collect();
    Some(pack(species, variant, h, g.raw, bark, g.centre, g.radii, &reach, g.piece, g.rng))
}
