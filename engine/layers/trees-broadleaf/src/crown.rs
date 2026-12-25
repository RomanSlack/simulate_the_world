//! Broadleaf crowns as wood plus individual leaves (proposed ADR 0094).
//!
//! 1. Attraction points fill the outer shell of a set of overlapping foliage lobes around
//!    the crown envelope. Limbs grow toward them by space colonisation (Runions, Lane and
//!    Prusinkiewicz 2007, "Modeling trees with a space colonization algorithm"), so every
//!    limb leads to foliage and the interior stays open and dark.
//! 2. Limb radii follow the pipe model (r^n summed over children), n solved so the trunk
//!    has the species' diameter.
//! 3. Leafy shoots on the last wood carry single leaves (16 bytes each) up to the
//!    species' leaf area. The list is in random order, so drawing the first k leaves at
//!    sqrt(N / k) times the size keeps leaf area at any distance (Cook et al. 2007,
//!    "Stochastic simplification of aggregate detail").
//! 4. Each leaf stores the optical depth of the foliage near it along six axes.

use glam::{Vec2, Vec3};

use crate::grow::{Archetype, Branch, LODS, Mesh, Rng, tube};
use crate::species::{QUAKING_ASPEN, SPECIES, Species};

/// Thinnest drawn wood per LOD (m).
const WOOD_MIN_R: [f32; LODS] = [0.0045, 0.02, 0.07];
/// Radius of a limb per metre to its farthest twig (m^-1.15, by eye from cottonwood photos).
const LIMB_R_PER_M: f32 = 0.0095;
/// Leaf optical depth per step of the 8 bit values.
pub const TAU_STEP: f32 = 1.0 / 28.0;

/// Reach of the stored optical depth (m): the leaf's own spray and the ones beside it. The
/// sun map, or the crown's mean density, holds what is farther away.
const NEAR_M: f32 = 1.4;

/// Size bytes of twig records: one straight piece of a shoot, drawn as a ribbon in bark
/// colour. TWIG is the thickest piece (at the wood), TWIG + 3 the thinnest (the tip).
pub const TWIG: u32 = 252;

/// One leaf: position (3 x u16 over the crown's box), blade normal (octahedral 2 x u8),
/// blade direction angle about the normal (u8), size (u8, 1 = 128), optical depth along
/// +x -x +y -y +z -z (6 x u8).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Leaf(pub [u32; 4]);

pub struct Crown {
    pub arch: Archetype,
    pub leaves: Vec<Leaf>,
    /// Box of the packed leaf positions: corner and edge (m).
    pub origin: Vec3,
    pub extent: f32,
    /// Length of a twig piece (m).
    pub shoot_m: f32,
}

struct Lobe {
    c: Vec3,
    r: Vec3,
    /// The mass it belongs to.
    mass: usize,
}

struct Node {
    p: Vec3,
    parent: usize,
    d: Vec3,
    kids: u32,
}

/// How a species fills its crown.
struct Habit {
    /// Leafy masses, and their radius over the crown radius.
    masses: (u32, u32),
    mass_r: (f32, f32),
    /// One closed shell of single lobes instead of separate masses.
    shell: bool,
    /// Height of a mass over its width.
    flat: f32,
    /// Shoots hang (1) or stand (-1).
    hang: f32,
    points: usize,
}

fn habit(sp: &Species) -> Habit {
    match sp.symbol {
        "POFR2" => Habit { masses: (6, 10), mass_r: (0.34, 0.60), shell: false, flat: 0.85, hang: 0.3, points: 5600 },
        "POAN3" => Habit { masses: (6, 9), mass_r: (0.42, 0.68), shell: false, flat: 1.15, hang: -0.1, points: 3800 },
        "ACNE2" => Habit { masses: (6, 9), mass_r: (0.38, 0.62), shell: false, flat: 0.75, hang: 0.4, points: 4200 },
        "SAAM2" => Habit { masses: (5, 8), mass_r: (0.40, 0.66), shell: false, flat: 0.9, hang: 0.55, points: 3700 },
        "SAEX" => Habit { masses: (5, 8), mass_r: (0.36, 0.58), shell: false, flat: 1.25, hang: -0.6, points: 1200 },
        "POTR5" => Habit { masses: (9, 14), mass_r: (0.42, 0.72), shell: true, flat: 0.8, hang: 0.15, points: 1500 },
        "ACGR3" => Habit { masses: (10, 16), mass_r: (0.34, 0.6), shell: true, flat: 0.75, hang: 0.1, points: 2600 },
        "BEOC2" => Habit { masses: (9, 14), mass_r: (0.3, 0.55), shell: true, flat: 1.0, hang: 0.5, points: 2400 },
        "PRVI" => Habit { masses: (8, 13), mass_r: (0.34, 0.58), shell: true, flat: 0.9, hang: 0.0, points: 1300 },
        _ => Habit { masses: (6, 9), mass_r: (0.38, 0.60), shell: false, flat: 0.8, hang: 0.0, points: 1900 },
    }
}

/// What became of a tree: the shapes of one species differ in more than their random numbers.
struct Life {
    /// Factors on trunk diameter and crown width.
    girth: f32,
    width: f32,
    /// Lean of the trunk (tangent).
    lean: f32,
    /// Dead spars above the crown; one leading mass lost its leaves with them.
    dead: usize,
    /// Broken limbs on the stem.
    stubs: u32,
    /// Shoots from the root collar.
    suckers: u32,
}

/// Variants of cottonwood, box elder and peachleaf willow: full, veteran, young, leaning, suckering.
const LIVES: [Life; 5] = [
    Life { girth: 1.0, width: 1.05, lean: 0.05, dead: 0, stubs: 1, suckers: 0 },
    Life { girth: 1.35, width: 1.05, lean: 0.10, dead: 2, stubs: 4, suckers: 9 },
    Life { girth: 0.68, width: 0.74, lean: 0.03, dead: 0, stubs: 0, suckers: 0 },
    Life { girth: 0.95, width: 0.95, lean: 0.34, dead: 0, stubs: 2, suckers: 4 },
    Life { girth: 1.12, width: 1.12, lean: 0.12, dead: 0, stubs: 2, suckers: 34 },
];
/// Shape of a placed tree. Where shapes have a [`Life`], a 3 m tree is no veteran with a dead
/// top, and a grown tree is not in its young shape.
pub fn shape_of(species: u8, height_m: f32, look: u32) -> u32 {
    let sp = &SPECIES[species as usize];
    if habit(sp).shell || sp.stem_spread > 0.0 {
        look % VARIANTS
    } else if height_m < 0.6 * sp.height_m.1 {
        [2, 0, 3][(look % 3) as usize]
    } else {
        [0, 1, 3, 4][(look % 4) as usize]
    }
}

const PLAIN: Life = Life { girth: 1.0, width: 1.0, lean: 0.0, dead: 0, stubs: 0, suckers: 0 };

fn oct(n: Vec3) -> (u32, u32) {
    let s = n.x.abs() + n.y.abs() + n.z.abs();
    let mut p = Vec2::new(n.x, n.y) / s;
    if n.z < 0.0 {
        let sg = |v: f32| if v >= 0.0 { 1.0 } else { -1.0 };
        p = Vec2::new((1.0 - p.y.abs()) * sg(p.x), (1.0 - p.x.abs()) * sg(p.y));
    }
    let q = |v: f32| ((v * 0.5 + 0.5) * 255.0).round() as u32;
    (q(p.x), q(p.y))
}

/// Tangent frame shared with the shader (`leaf_frame`).
pub fn frame(n: Vec3) -> (Vec3, Vec3) {
    let a = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    let t = a.cross(n).normalize();
    (t, n.cross(t))
}

/// Crown envelope: centre, radii, height of the lowest foliage and of the tree (m).
struct Envelope {
    c: Vec3,
    rxy: f32,
    rz: f32,
    base: f32,
    h: f32,
}

/// Lobes of the open crowns, and the centre of each mass.
fn masses(sp: &Species, hb: &Habit, env: &Envelope, rng: &mut Rng) -> (Vec<Lobe>, Vec<Vec3>) {
    let &Envelope { c, rxy, rz, base, h } = env;
    let tau = std::f32::consts::TAU;
    // A few separate leafy masses of different heights, each a cluster of lobes: one or
    // two leaders at the top, the rest around them. The gaps between them stay open.
    let (mut lobes, mut centres) = (Vec::new(), Vec::new());
    let az0 = rng.range(0.0, tau);
    // Shade or an old break thins one side.
    let weak = rng.range(0.0, tau);
    let loss = rng.range(0.1, 0.55);
    let masses = hb.masses.0 + rng.u32() % (hb.masses.1 - hb.masses.0 + 1);
    let leaders = 1 + rng.u32() % 2;
    // Smaller masses hang low around the outside, on the heavy limbs.
    let skirt = masses / 2 + 1;
    for i in 0..masses + skirt {
        let az = az0 + i as f32 * 2.399_963 + rng.range(-0.4, 0.4);
        let lead = i < leaders;
        let low = i >= masses;
        let z = if lead { rng.range(0.42, 0.72) } else if low { rng.range(-0.95, -0.55) } else { rng.range(-0.6, 0.42) };
        let e = if z > 0.0 { sp.crown_top_exp } else { 2.0 };
        let side = (1.0 - z.abs().powf(e)).max(0.05).sqrt();
        let r = rxy * rng.range(hb.mass_r.0, hb.mass_r.1) * if lead { 1.1 } else if low { 0.62 } else { 1.0 };
        let reach = (side * rxy - 0.8 * r).max(0.0) * if lead { rng.range(0.1, 0.6) } else { rng.range(0.75, 1.2) };
        let reach = reach * (1.0 - loss * (0.5 + 0.5 * (az - weak).cos()).powi(3));
        let rz_m = (r * hb.flat).min(0.62 * rz);
        let reach = if low { rxy * rng.range(0.3, 0.75) } else { reach };
        let zc = (c.z + z * rz).clamp(base + 0.7 * rz_m, (h - 0.95 * rz_m).max(base + 0.7 * rz_m));
        let mass = Vec3::new(c.x + reach * az.cos(), c.y + reach * az.sin(), zc);
        centres.push(mass);
        for _ in 0..4 + rng.u32() % 4 {
            let d = rng.unit();
            let s = rng.range(0.42, 0.68);
            let q = mass + d * Vec3::new(r, r, rz_m) * (1.0 - s) * 1.15;
            lobes.push(Lobe { c: q, r: Vec3::new(r, r, rz_m) * s, mass: i as usize });
        }
    }
    (lobes, centres)
}

/// Lobes of the closed crowns of aspen and its companions. Separate masses starve a single
/// leader of side limbs: the leaves then sit on the bare stem.
fn shell(sp: &Species, hb: &Habit, env: &Envelope, rng: &mut Rng) -> Vec<Lobe> {
    let &Envelope { c, rxy, rz, h, .. } = env;
    let tau = std::f32::consts::TAU;
    // Lobes around the envelope: golden-angle azimuths, heights over the whole crown.
    let n_lobes = hb.masses.0 + rng.u32() % (hb.masses.1 - hb.masses.0 + 1);
    let mut lobes = Vec::new();
    let az0 = rng.range(0.0, tau);
    // Shade or an old break thins one side.
    let weak = rng.range(0.0, tau);
    let loss = rng.range(0.1, 0.5);
    for i in 0..n_lobes {
        let u = ((i as f32 + rng.range(-0.8, 1.8)) / n_lobes as f32).clamp(0.0, 1.0);
        let z = -0.8 + 1.72 * u;
        let e = if z > 0.0 { sp.crown_top_exp } else { 2.0 };
        let side = (1.0 - z.abs().min(1.0).powf(e)).max(0.02).sqrt();
        let az = az0 + i as f32 * 2.399_963 + rng.range(-0.5, 0.5);
        let r = rxy * rng.range(hb.mass_r.0, hb.mass_r.1) * (0.75 + 0.35 * side);
        let reach = (side * rxy - 0.7 * r).max(0.0) * rng.range(0.6, 1.25) * (1.0 - loss * (0.5 + 0.5 * (az - weak).cos()).powi(3));
        let rzz = (r * hb.flat).min(0.6 * rz);
        let zc = (c.z + z * (rz - 0.6 * rzz)).max(rzz * 0.9 + 0.02 * h);
        lobes.push(Lobe { c: Vec3::new(c.x + reach * az.cos(), c.y + reach * az.sin(), zc.min(h - 0.9 * rzz)), r: Vec3::new(r, r, rzz), mass: i as usize });
    }
    lobes
}

pub fn grow_crown(species: u8, variant: u32, h: f32) -> Crown {
    let sp = &SPECIES[species as usize];
    let hb = habit(sp);
    // Species with several stems over one root, shrubs and aspens keep their plain shapes.
    let life = if hb.shell || sp.stem_spread > 0.0 { &PLAIN } else { &LIVES[(variant as usize) % LIVES.len()] };
    let mut rng = Rng::new([crate::LAYER_ID as u32, 900 + species as u32, variant, crate::GENERATOR_VERSION]);
    let tau = std::f32::consts::TAU;
    let mut base = sp.crown_base * h * rng.range(0.75, 1.35);
    if species == QUAKING_ASPEN {
        // Stems at a grove's edge and young ones keep their low branches; inside, the crown is
        // the upper third (measured crown ratio 20, 35 and 60% at the 10th, 50th and 90th).
        base = if variant < ASPEN_OPEN { 0.62 * base } else { base.clamp(0.54 * h, 0.70 * h) };
    }
    let rxy = sp.crown_radius(h) * life.width * rng.range(if life.width == 1.0 { 0.82 } else { 0.92 }, if life.width == 1.0 { 1.12 } else { 1.05 });
    let rz = 0.5 * (h - base);
    let toward = rng.range(0.0, tau);
    let off = Vec2::from_angle(toward) * (rng.range(0.0, 0.09) + 0.45 * life.lean) * h;
    let c = Vec3::new(off.x, off.y, base + rz);

    let e = Envelope { c, rxy, rz, base, h };
    let (lobes, mut centres) = if hb.shell { (shell(sp, &hb, &e, &mut rng), Vec::new()) } else { masses(sp, &hb, &e, &mut rng) };
    let lobe_vol: Vec<f32> = lobes.iter().map(|l| l.r.x * l.r.y).collect();
    let vol: f32 = lobe_vol.iter().sum();
    let mut points = Vec::with_capacity(hb.points);
    while points.len() < hb.points {
        let mut x = rng.f() * vol;
        let mut k = 0;
        while k + 1 < lobes.len() && x >= lobe_vol[k] {
            x -= lobe_vol[k];
            k += 1;
        }
        // Outer shell of the lobe, thin below: light comes from above and outside.
        let d = rng.unit();
        let q = lobes[k].c + d * lobes[k].r * rng.range(0.5, 1.0).sqrt();
        if d.z < -0.35 && rng.f() < 0.65 || q.z < 0.04 * h {
            continue;
        }
        // Skip points buried deep inside another lobe or the crown core.
        let core = (q - c) / Vec3::new(rxy, rxy, rz);
        if core.length_squared() < 0.16 && rng.f() < 0.8 {
            continue;
        }
        points.push(q);
    }

    // Stems up to the fork, then colonise.
    let step = (0.021 * h).clamp(0.09, 0.42);
    let kill = 1.45 * step;
    let stems = sp.stems.0 + rng.u32() % (sp.stems.1 - sp.stems.0 + 1);
    // Species without scaffold limbs (aspen) keep one straight leader through the crown.
    let leader = sp.scaffolds.1 == 0;
    let fork = (sp.fork * h * if leader { rng.range(0.94, 1.06) } else { rng.range(0.8, 1.35) }).max(2.0 * step);
    let mut nodes: Vec<Node> = Vec::new();
    for s in 0..stems {
        let az = (s as f32 + rng.range(-0.3, 0.3)) * tau / stems as f32 + if life.lean > 0.0 { toward } else { 0.0 };
        let lean = if leader { rng.range(0.0, 0.05) } else if stems > 1 { rng.range(0.2, 0.5) } else { life.lean + rng.range(0.0, 0.08) };
        let side = Vec3::new(az.cos(), az.sin(), 0.0);
        let rs = if stems > 1 { sp.stem_spread * rxy * rng.range(0.2, 1.0).sqrt() + 0.012 * h } else { 0.0 };
        let mut p = side * rs - Vec3::Z * 0.3;
        let mut d = (Vec3::Z + side * lean).normalize();
        let mut parent = usize::MAX;
        let top = fork * rng.range(0.85, 1.15);
        let mut tip = None;
        while p.z < top {
            nodes.push(Node { p, parent, d, kids: 0 });
            parent = nodes.len() - 1;
            if nodes.len() > 1 && nodes[parent].parent != usize::MAX {
                let q = nodes[parent].parent;
                nodes[q].kids += 1;
            }
            d = if leader { (d + rng.unit() * 0.035 + Vec3::Z * 0.06).normalize() } else { (d + rng.unit() * 0.10 + Vec3::Z * 0.03).normalize() };
            p += d * step;
            tip = Some((parent, p, d));
        }
        // Heavy scaffold limbs leave the fork together and curve up.
        let Some((fork_node, _, _)) = tip.filter(|_| sp.stem_spread == 0.0) else { continue };
        let limbs = sp.scaffolds.0 + rng.u32() % (sp.scaffolds.1 - sp.scaffolds.0 + 1);
        let az1 = rng.range(0.0, tau);
        for k in 0..limbs {
            let az = az1 + (k as f32 + rng.range(-0.25, 0.25)) * tau / limbs as f32;
            let ang = (sp.scaffold_deg * rng.range(0.55, 1.15)).to_radians();
            let away = (nodes[fork_node].d * ang.cos() + Vec3::new(az.cos(), az.sin(), 0.0) * ang.sin()).normalize();
            // The limb sweeps out of the trunk's line instead of leaving it at a corner.
            let mut d = (nodes[fork_node].d + away * 0.6).normalize();
            let mut parent = fork_node;
            let len = rng.range(0.14, 0.30) * h;
            for _ in 0..(len / step) as u32 {
                let p = nodes[parent].p + d * step;
                nodes[parent].kids += 1;
                nodes.push(Node { p, parent, d, kids: 0 });
                parent = nodes.len() - 1;
                d = (d + away * 0.35 + rng.unit() * 0.16 + Vec3::Z * 0.06).normalize();
            }
        }
    }
    // Limbs leave a leader all through the crown.
    let low = if leader { base } else { 0.9 * fork };
    // One limb leads into each mass, so that a bundle of thin ones does not. It leaves the
    // nearest wood that is not above it.
    centres.sort_by(|a, b| a.z.total_cmp(&b.z));
    for m in centres {
        let cost = |q: &Node| {
            let way = m - q.p;
            let turn = 1.0 - q.d.dot(way.normalize_or_zero());
            way.length() * (1.0 + 0.9 * turn) + 3.0 * (0.04 * h - way.z).max(0.0)
        };
        let from = (0..nodes.len()).filter(|&i| nodes[i].p.z > low && nodes[i].kids < 3).min_by(|&a, &b| cost(&nodes[a]).total_cmp(&cost(&nodes[b])));
        let Some(mut parent) = from else { continue };
        let mut d = (nodes[parent].d + (m - nodes[parent].p).normalize_or(Vec3::Z)).normalize();
        for _ in 0..(1.1 * (m - nodes[parent].p).length() / step) as u32 {
            let p = nodes[parent].p + d * step;
            nodes[parent].kids += 1;
            nodes.push(Node { p, parent, d, kids: 0 });
            parent = nodes.len() - 1;
            d = (d + (m - p).normalize_or(d) * 0.3 + rng.unit() * 0.18).normalize();
        }
    }
    // Nearest live node of every point, kept up to date as nodes appear.
    let mut near: Vec<(usize, f32)> = points
        .iter()
        .map(|q| {
            nodes.iter().enumerate().filter(|(_, n)| n.p.z > low).map(|(i, n)| (i, (n.p - *q).length_squared())).fold((usize::MAX, f32::MAX), |a, b| if b.1 < a.1 { b } else { a })
        })
        .collect();
    for _ in 0..260 {
        let mut pull: std::collections::BTreeMap<usize, (Vec3, u32)> = Default::default();
        for (q, &(i, d2)) in points.iter().zip(&near) {
            if i != usize::MAX {
                let e = pull.entry(i).or_insert((Vec3::ZERO, 0));
                e.0 += (*q - nodes[i].p) / d2.sqrt().max(1e-3);
                e.1 += 1;
            }
        }
        if pull.is_empty() {
            break;
        }
        for (i, (sum, n)) in pull {
            let old = nodes[i].d;
            let d = (sum / n as f32 + old * 0.45 + Vec3::Z * 0.08 + rng.unit() * 0.22).normalize();
            let p = nodes[i].p + d * step * rng.range(0.85, 1.15);
            let stuck = nodes[i].kids >= 4;
            if !stuck {
                nodes[i].kids += 1;
                nodes.push(Node { p, parent: i, d, kids: 0 });
            }
            let id = nodes.len() - 1;
            for (q, m) in points.iter().zip(near.iter_mut()) {
                if m.0 == usize::MAX {
                    continue;
                }
                if stuck {
                    if m.0 == i {
                        m.0 = usize::MAX;
                    }
                    continue;
                }
                let d2 = (p - *q).length_squared();
                if d2 < m.1 {
                    *m = (id, d2);
                }
                if m.1 < kill * kill {
                    m.0 = usize::MAX;
                }
            }
        }
    }

    // Pipe model. Nodes are in growth order, parents first.
    let n = nodes.len();
    let mut tips = vec![0u32; n];
    for i in (0..n).rev() {
        tips[i] = tips[i].max(1);
        if nodes[i].parent != usize::MAX {
            tips[nodes[i].parent] += tips[i];
        }
    }
    let r_dbh = 0.5 * sp.dbh_over_h * life.girth * h / (stems as f32).sqrt();
    let r_tip = 0.0045f32.min(0.1 * r_dbh);
    let t0 = tips.iter().copied().max().unwrap() as f32;
    let inv_n = ((r_dbh / r_tip).ln() / t0.ln()).clamp(0.36, 0.66);
    let mut radius: Vec<f32> = tips.iter().map(|&t| r_tip * (t as f32).powf(inv_n)).collect();
    if !hb.shell {
        // A limb also carries its own length: thickness follows the way to its farthest twig.
        let mut reach = vec![0.0f32; n];
        for i in (0..n).rev() {
            let q = nodes[i].parent;
            if q != usize::MAX {
                reach[q] = reach[q].max(reach[i] + nodes[i].p.distance(nodes[q].p));
            }
            radius[i] = radius[i].max((LIMB_R_PER_M * reach[i].powf(1.15)).min(0.62 * r_dbh));
        }
    }
    // Straighten the kinks of colonisation, most on thick wood: it cannot turn within its width.
    for pass in 0..10 {
        let old: Vec<Vec3> = nodes.iter().map(|k| k.p).collect();
        let mut main = vec![usize::MAX; n];
        for i in 0..n {
            let q = nodes[i].parent;
            if q != usize::MAX && (main[q] == usize::MAX || tips[i] > tips[main[q]]) {
                main[q] = i;
            }
        }
        for i in 0..n {
            let q = nodes[i].parent;
            if q != usize::MAX && main[i] != usize::MAX && (pass < 2 || radius[i] > (0.1 + 0.04 * pass as f32) * step) {
                nodes[i].p = old[i] * 0.5 + (old[q] + old[main[i]]) * 0.25;
            }
        }
    }
    // Chains along the thickest child.
    let mut kids: Vec<Vec<usize>> = vec![Vec::new(); n];
    for i in 0..n {
        if nodes[i].parent != usize::MAX {
            kids[nodes[i].parent].push(i);
        }
    }
    for k in &mut kids {
        k.sort_by_key(|&i| std::cmp::Reverse((tips[i], i)));
    }
    // The leader of a dying top.
    let gone = if life.dead > 0 { 0..1 } else { 0..0 };
    let dead = |p: Vec3| {
        let far = |l: &Lobe| ((p - l.c) / l.r).length_squared();
        !gone.is_empty() && lobes.iter().min_by(|a, b| far(a).total_cmp(&far(b))).is_some_and(|l| gone.contains(&l.mass))
    };
    let mut chains: Vec<Branch> = Vec::new();
    let mut starts: Vec<(usize, bool)> = (0..n).filter(|&i| nodes[i].parent == usize::MAX).map(|i| (i, true)).collect();
    while let Some((s, root)) = starts.pop() {
        let (mut pts, mut radii) = (Vec::new(), Vec::new());
        if !root {
            // A limb leaves the wood below it with a collar.
            let below = nodes[s].parent;
            pts.push(nodes[below].p);
            radii.push((radius[s] * 1.8).min(radius[below] * 0.85).max(radius[s]));
        } else if sp.stem_spread > 0.0 {
            // The stems of a clump stand off its base point: carry each one down to the
            // ground of a 35 degree slope.
            let p = nodes[s].p;
            pts.push(p - Vec3::Z * 0.7 * p.truncate().length());
            radii.push(radius[s]);
        }
        let mut i = s;
        let mut wood = radii.last().copied().unwrap_or(0.0);
        loop {
            pts.push(nodes[i].p);
            // Buttressed foot over the lowest metre or so.
            let foot = if root || pts.len() > 1 && nodes[i].p.z < 0.12 * h { 0.75 * (-(nodes[i].p.z.max(0.0)) / (0.03 * h)).exp() } else { 0.0 };
            // Wood narrows by at most a fifth of its length, so a fork has no shoulder.
            wood = radius[i].max(wood - 0.2 * pts[pts.len().max(2) - 2].distance(nodes[i].p));
            radii.push(wood * (1.0 + foot));
            for &k in kids[i].iter().skip(1) {
                starts.push((k, false));
            }
            let Some(&k) = kids[i].first() else { break };
            i = k;
        }
        if pts.len() > 1 {
            let ribs = if root && sp.stem_spread == 0.0 && !hb.shell { 1.0 } else { 0.0 };
            // Rings closer than the ribs are high.
            if ribs > 0.0 {
                let mut k = 0;
                while k + 1 < pts.len() && pts[k].z < 1.2 {
                    if pts[k].distance(pts[k + 1]) > 0.16 {
                        pts.insert(k + 1, (pts[k] + pts[k + 1]) * 0.5);
                        radii.insert(k + 1, (radii[k] + radii[k + 1]) * 0.5);
                    } else {
                        k += 1;
                    }
                }
            }
            let phase = 1.7 * chains.len() as f32 + variant as f32;
            // Dead limbs lost their twigs and bark long ago; the thick wood stands, broken off.
            let gray = !root && dead(pts[pts.len() / 2]);
            if gray {
                let keep = radii.iter().take_while(|&&r| r > 0.05 * r_dbh).count();
                if keep < 2 {
                    continue;
                }
                pts.truncate(keep);
                radii.truncate(keep);
                *radii.last_mut().unwrap() *= 0.1;
            }
            chains.push(Branch { pts, radii, ribs: if hb.shell { -1.0 } else { ribs }, phase, dead: gray });
        }
    }
    // Limbs that broke off leave a stub on the stem or a heavy limb.
    let heavy: Vec<usize> = (0..n).filter(|&i| radius[i] > 0.45 * r_dbh && nodes[i].p.z > 0.12 * h && nodes[i].p.z < 0.6 * h).collect();
    for _ in 0..if heavy.is_empty() { 0 } else { life.stubs } {
        let i = heavy[rng.u32() as usize % heavy.len()];
        let az = rng.range(0.0, tau);
        let mut d = (Vec3::new(az.cos(), az.sin(), rng.range(0.4, 1.3)) + nodes[i].d * 0.2).normalize();
        let r = radius[i] * rng.range(0.14, 0.32);
        let len = radius[i] + rng.range(1.0, 5.0) * r;
        let (mut pts, mut radii) = (Vec::new(), Vec::new());
        let mut p = nodes[i].p;
        for k in 0..5 {
            pts.push(p);
            radii.push(r * (1.5 - 0.15 * k as f32));
            p += d * (len / 4.0);
            d = (d + rng.unit() * 0.12).normalize();
        }
        // A splintered end instead of an open tube.
        let end = *pts.last().unwrap();
        pts.push(end + d * 0.5 * r);
        radii.push(0.45 * r);
        pts.push(end + d * 1.4 * r);
        radii.push(0.02 * r);
        chains.push(Branch { pts, radii, ribs: 0.0, phase: az, dead: false });
    }
    // Dead tops: bare spars that still stand above the leaves (a stag-headed tree).
    let high: Vec<usize> = (0..n).filter(|&i| radius[i] > 0.14 * r_dbh && nodes[i].p.z > 0.5 * h && nodes[i].p.z < 0.72 * h).collect();
    for _ in 0..if high.is_empty() { 0 } else { life.dead } {
        let i = high[rng.u32() as usize % high.len()];
        let az = rng.range(0.0, tau);
        let out = Vec3::new(az.cos(), az.sin(), 0.0);
        let r0 = (0.26 * r_dbh).min(0.9 * radius[i]);
        let mut d = (Vec3::Z + out * rng.range(0.15, 0.6)).normalize();
        let len = (h * rng.range(1.0, 1.09) - nodes[i].p.z) / d.z;
        let mut p = nodes[i].p;
        let mut spar = Vec::new();
        for k in 0..9 {
            spar.push((p, d));
            // The last piece is the splintered end.
            p += d * if k < 7 { len / 7.0 } else { 2.0 * r0 };
            d = (d + rng.unit() * if k < 8 { 0.22 } else { 0.0 } + Vec3::Z * 0.03).normalize();
        }
        // Side branches, most of them broken short.
        for (k, &(a, along)) in spar.iter().enumerate().skip(3).take(4) {
            let side = frame(along);
            let ang = rng.range(0.0, tau);
            let mut d = (along * 0.6 + side.0 * ang.cos() + side.1 * ang.sin()).normalize();
            let r = r0 * (1.0 - 0.09 * k as f32) * rng.range(0.45, 0.75);
            let reach = len * rng.range(0.05, 0.25);
            let (mut pts, mut radii, mut p) = (Vec::new(), Vec::new(), a);
            for j in 0..5 {
                pts.push(p);
                radii.push(r * [1.0, 0.9, 0.8, 0.68, 0.05][j]);
                p += d * (reach / 4.0);
                d = (d + rng.unit() * 0.3 + Vec3::Z * 0.12).normalize();
            }
            chains.push(Branch { pts, radii, ribs: 0.0, phase: ang, dead: true });
        }
        let radii = (0..9).map(|k| r0 * [1.0, 0.93, 0.86, 0.79, 0.72, 0.64, 0.56, 0.47, 0.03][k]).collect();
        chains.push(Branch { pts: spar.iter().map(|s| s.0).collect(), radii, ribs: 0.0, phase: az, dead: true });
    }
    let mut bark: [Mesh; LODS] = Default::default();
    for (l, m) in bark.iter_mut().enumerate() {
        for b in &chains {
            let keep = b.radii.iter().take_while(|&&r| r >= WOOD_MIN_R[l]).count();
            if keep > 1 {
                // The far level (trees under 70 px, and the sun map) needs one ring in four.
                let ring = |k: &usize| l < 2 || k.is_multiple_of(4) || *k == keep - 1;
                let far = Branch { pts: (0..keep).filter(ring).map(|k| b.pts[k]).collect(), radii: (0..keep).filter(ring).map(|k| b.radii[k]).collect(), ribs: b.ribs, phase: b.phase, dead: b.dead };
                tube(m, &far, WOOD_MIN_R[l], l);
            }
        }
    }

    // Leafy shoots on the last wood.
    let crown_area = std::f32::consts::PI * rxy * rxy;
    let one = sp.blade_m * sp.blade_m * sp.blade_w * 0.5;
    let count = (sp.crown_lai * crown_area / one) as usize;
    let leafy: Vec<usize> = (0..n).filter(|&i| tips[i] <= 5 && nodes[i].parent != usize::MAX && nodes[i].p.z > 0.05 * h).collect();
    // A shoot is a chain of straight pieces that bends under its load.
    let piece = (1.1 * step + 0.2).min(0.75) / 3.0;
    let load = 0.12 + 0.3 * hb.hang.max(0.0);
    // (position, blade direction, normal, size; twig pieces: minus their class less one)
    let mut raw: Vec<(Vec3, Vec3, Vec3, f32)> = Vec::with_capacity(count + 32);
    let shoot = |raw: &mut Vec<(Vec3, Vec3, Vec3, f32)>, a: Vec3, dir: Vec3, pieces: u32, load: f32, rng: &mut Rng| {
        let (mut p, mut d) = (a, dir);
        let mut joints = Vec::new();
        for s in 0..pieces {
            raw.push((p + d * (0.5 * piece), d, frame(d).0, -(4.0 - (pieces - 1 - s).min(3) as f32)));
            p += d * piece;
            joints.push((p, d));
            d = (d + rng.unit() * 0.3 - Vec3::Z * (load * (s + 1) as f32)).normalize();
        }
        joints
    };
    // How far blades hang below the shoot's direction; peachleaf willow's fall to 10 to 25 degrees
    // from straight down (docs/research/species/peachleaf-willow.md).
    let pull = if sp.symbol == "SAAM2" { (1.4, 3.0) } else { (0.1, 0.9) };
    // Short shoots carry the leaves in bunches along a shoot, the largest at the tip.
    let bunches = |raw: &mut Vec<(Vec3, Vec3, Vec3, f32)>, joints: &[(Vec3, Vec3)], out: Vec3, rng: &mut Rng| {
        let phase = rng.range(0.0, tau);
        let stalk = 0.4 + sp.leaf.petiole();
        let mut id = 0;
        for (k, &(q, d)) in joints.iter().enumerate() {
            let (u, v) = frame(d);
            let end = k + 1 == joints.len();
            for _ in 0..if end { 5 } else { 3 } {
                let ang = phase + id as f32 * 2.4;
                id += 1;
                let side = u * ang.cos() + v * ang.sin();
                // Blades lie on their petioles: outward from the shoot, drooping, the
                // upper face turned up and out to the light.
                let blade = (side * 0.8 + d * if end { 0.6 } else { 0.35 } - Vec3::Z * rng.range(pull.0, pull.1) + rng.unit() * 0.3).normalize();
                let face = Vec3::Z * 0.75 + out * 0.45 + rng.unit() * 0.75;
                let nrm = (face - blade * face.dot(blade)).normalize_or(Vec3::Z);
                let size = rng.range(0.7, 1.25);
                // The stalk ends on the shoot, 0.4 of the blade and the petiole behind this point.
                let p = q - d * (rng.range(0.0, 0.35) * piece) + blade * (sp.blade_m * size * stalk);
                raw.push((p, blade, nrm, size));
            }
        }
    };
    // Vigour differs from bough to bough: some are nearly bare, so the sky shows between
    // clusters of leaves.
    let clump = 0.045 * h;
    let salt = rng.u32();
    let vigour: Vec<f32> = leafy
        .iter()
        .map(|&i| {
            let q = (nodes[i].p / clump).floor().as_ivec3();
            let bough = Rng::new([q.x as u32, q.y as u32, q.z as u32, salt]).f();
            if dead(nodes[i].p) || rng.f() < 0.07 {
                0.0
            } else if !hb.shell && bough < 0.3 {
                0.12
            } else {
                rng.f() * 1.3 + 0.3
            }
        })
        .collect();
    let total: f32 = vigour.iter().sum();
    for (&i, &w) in leafy.iter().zip(&vigour) {
        if w == 0.0 {
            // A dead tip keeps a spray of bare twigs.
            for _ in 0..if dead(nodes[i].p) { 0 } else { 5 } {
                let dir = (nodes[i].d + rng.unit() * 0.8).normalize();
                let a = nodes[i].p.lerp(nodes[nodes[i].parent].p, rng.f());
                shoot(&mut raw, a, dir, 2 + rng.u32() % 2, load, &mut rng);
            }
        }
        // Leaves of the mean shoot.
        let per = 11.0;
        let want = w / total * count as f32;
        for _ in 0..(want / per + rng.f()) as u32 {
            let a = nodes[i].p.lerp(nodes[nodes[i].parent].p, rng.f());
            let out = (a - c).normalize_or_zero();
            let dir = (nodes[i].d * 0.5 + out * 0.4 + rng.unit() * 0.75 + Vec3::Z * (0.3 - 0.45 * hb.hang)).normalize();
            let joints = shoot(&mut raw, a, dir, 2 + rng.u32() % 3, load, &mut rng);
            bunches(&mut raw, &joints, out, &mut rng);
        }
    }
    // Suckers around the foot.
    for _ in 0..life.suckers {
        let az = rng.range(0.0, tau);
        let away = Vec3::new(az.cos(), az.sin(), 0.0);
        let a = away * (r_dbh * 1.4 + rng.range(0.05, 1.1)) - Vec3::Z * 0.08;
        let joints = shoot(&mut raw, a, (Vec3::Z + away * rng.range(0.05, 0.4)).normalize(), 5 + rng.u32() % 6, 0.01, &mut rng);
        bunches(&mut raw, &joints[1..], away, &mut rng);
        // Side shoots, longest in the middle.
        for &(q, d) in &joints[1..joints.len() - 1] {
            let az = rng.range(0.0, tau);
            let dir = (d * 0.6 + Vec3::new(az.cos(), az.sin(), 0.2)).normalize();
            let side = shoot(&mut raw, q, dir, 1 + rng.u32() % 3, 0.05, &mut rng);
            bunches(&mut raw, &side, away, &mut rng);
        }
    }
    // Random order: any prefix is a fair sample of the crown.
    for i in (1..raw.len()).rev() {
        raw.swap(i, rng.u32() as usize % (i + 1));
    }

    let lo = raw.iter().fold(Vec3::MAX, |a, l| a.min(l.0)) - 0.01;
    let hi = raw.iter().fold(Vec3::MIN, |a, l| a.max(l.0)) + 0.01;
    let extent = (hi - lo).max_element();
    let cell = (0.02 * h).clamp(0.12, 0.4);
    let depth = Depth::new(&raw, lo, hi, cell, one);
    let leaves: Vec<Leaf> = raw
        .iter()
        .map(|&(p, blade, nrm, size)| {
            let q = ((p - lo) / extent * 65535.0).round();
            let (ox, oy) = oct(nrm);
            // The decoded normal defines the frame the angle is measured in.
            let (t, b) = frame(unoct(ox, oy));
            let ang = (blade.dot(b).atan2(blade.dot(t)) / tau).rem_euclid(1.0);
            let d = depth.at(p + rng.unit() * 0.5 * cell);
            Leaf([
                q.x as u32 | (q.y as u32) << 16,
                q.z as u32 | ox << 16 | oy << 24,
                (ang * 256.0) as u32 & 255 | (if size < 0.0 { TWIG + (-size) as u32 - 1 } else { ((size * 128.0) as u32).min(TWIG - 1) }) << 8 | d[0] << 16 | d[1] << 24,
                d[2] | d[3] << 8 | d[4] << 16 | d[5] << 24,
            ])
        })
        .collect();

    let volume = 4.0 / 3.0 * std::f32::consts::PI * rxy * rxy * rz;
    let blades = raw.iter().filter(|l| l.3 > 0.0).count();
    let leaf_area = blades as f32 * one;
    let mid = Vec3::new(0.0, 0.0, 0.5 * h);
    let bound_r = raw.iter().map(|l| l.0).chain(nodes.iter().map(|k| k.p)).chain(chains.iter().flat_map(|b| b.pts.iter().copied())).map(|p| (p - mid).length()).fold(0.0f32, f32::max) + 0.3;
    Crown {
        arch: Archetype {
            species,
            variant,
            height_m: h,
            bark,
            leaves: Default::default(),
            crown_c: c,
            crown_r: Vec3::new(rxy, rxy, rz),
            k_ext: 0.5 * 0.7 * leaf_area / volume,
            cards: blades,
            leaf_area_m2: leaf_area,
            crown_area_m2: crown_area,
            bound_r,
        },
        leaves,
        origin: lo,
        extent,
        shoot_m: 1.03 * piece,
    }
}

pub fn unoct(x: u32, y: u32) -> Vec3 {
    let f = Vec2::new(x as f32, y as f32) / 255.0 * 2.0 - 1.0;
    let mut n = Vec3::new(f.x, f.y, 1.0 - f.x.abs() - f.y.abs());
    let t = (-n.z).max(0.0);
    n.x += if n.x >= 0.0 { -t } else { t };
    n.y += if n.y >= 0.0 { -t } else { t };
    n.normalize()
}

/// Leaf optical depth (G = 0.5) of the foliage near each cell along the six axes.
struct Depth {
    lo: Vec3,
    cell: f32,
    n: [usize; 3],
    tau: Vec<[f32; 6]>,
}

impl Depth {
    fn new(raw: &[(Vec3, Vec3, Vec3, f32)], lo: Vec3, hi: Vec3, cell: f32, one: f32) -> Self {
        let n = ((hi - lo) / cell).ceil().to_array().map(|v| v as usize + 1);
        let id = |x: usize, y: usize, z: usize| x + n[0] * (y + n[1] * z);
        let mut dens = vec![0.0f32; n[0] * n[1] * n[2]];
        for l in raw.iter().filter(|l| l.3 > 0.0) {
            let q = (l.0 - lo) / cell;
            dens[id(q.x as usize, q.y as usize, q.z as usize)] += 0.5 * one * l.3 * l.3 / (cell * cell);
        }
        let mut tau = vec![[0.0f32; 6]; dens.len()];
        for axis in 0..3 {
            let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
            for i in 0..n[a] {
                for j in 0..n[b] {
                    let at = |k: usize| {
                        let mut v = [0; 3];
                        v[axis] = k;
                        v[a] = i;
                        v[b] = j;
                        id(v[0], v[1], v[2])
                    };
                    for (dir, slot) in [(true, 2 * axis), (false, 2 * axis + 1)] {
                        // Only leaves within NEAR_M count, fading with distance.
                        for s in 0..n[axis] {
                            let at_step = |t: usize| at(if dir { n[axis] - 1 - t } else { t });
                            let k = at_step(s);
                            let mut acc = 0.35 * dens[k];
                            for t in s.saturating_sub((NEAR_M / cell) as usize)..s {
                                acc += dens[at_step(t)] * (1.0 - (s - t) as f32 * cell / (NEAR_M + cell));
                            }
                            tau[k][slot] = acc;
                        }
                    }
                }
            }
        }
        Depth { lo, cell, n, tau }
    }
    fn at(&self, p: Vec3) -> [u32; 6] {
        let q = ((p - self.lo) / self.cell).max(Vec3::ZERO);
        let k = [(q.x as usize).min(self.n[0] - 1), (q.y as usize).min(self.n[1] - 1), (q.z as usize).min(self.n[2] - 1)];
        self.tau[k[0] + self.n[0] * (k[1] + self.n[1] * k[2])].map(|t| ((t / TAU_STEP).round() as u32).min(255))
    }
}

/// Shapes per species.
pub const VARIANTS: u32 = 5;
/// Aspen variants below this one are open grown: deep crowns.
pub const ASPEN_OPEN: u32 = 2;

/// All crowns, species-major: index = species * VARIANTS + variant.
pub fn library() -> Vec<Crown> {
    use rayon::prelude::*;
    (0..SPECIES.len() as u32 * VARIANTS)
        .into_par_iter()
        .map(|i| {
            let sp = &SPECIES[(i / VARIANTS) as usize];
            grow_crown((i / VARIANTS) as u8, i % VARIANTS, 0.5 * (sp.height_m.0 + sp.height_m.1))
        })
        .collect()
}
