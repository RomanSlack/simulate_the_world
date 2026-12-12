//! Procedural tree archetypes: a branch skeleton grown inside a crown envelope, bark tubes
//! and leaf cards, with three levels of detail.
//!
//! Growth (per species and variant seed, tree-local metres, x east, y north, z up):
//! 1. a crown envelope: a super-ellipsoid of the species' width, crown base and top
//!    exponent, its radius modulated by a few random azimuthal lobes, so no two crowns
//!    share an outline;
//! 2. one or more stems up to the fork, then scaffold limbs, then `levels` levels of
//!    children (golden-angle azimuths, the species' branch angle, tip droop), each branch
//!    as long as the envelope allows;
//! 3. leaf cards along the outer shoots until the crown carries its leaf area index
//!    (cards x card area x leaf coverage = LAI x crown projected area).
//!
//! LODs keep the crown's leaf area: LOD1 keeps one card in 3 (hash order) at sqrt(3) the
//! edge, LOD2 one in 10 at sqrt(10); thin branches drop out (12 mm, 50 mm, 150 mm).

use glam::Vec3;

use crate::species::{SPECIES, Species};

/// Mean opaque fraction of a leaf card at full detail. Measured: mean alpha of the shader's leaf mask inside its round window, 0.29 to 0.35
/// over the species (2026-12-11, Python twin of `leaf_mask`; without the window it was 0.58 to 0.65, so stage 1
/// carried about 20% more leaf area than its LAI). The far-field blob has the same area.
pub const CARD_COVERAGE: f32 = 0.31;

/// Vertex of the archetype meshes (36 bytes, shader `TreeVertex`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub nrm: [f32; 3],
    pub uv: [f32; 2],
    /// Bark: radius in mm. Leaf: card hash (for per-card variation).
    pub meta: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl Mesh {
    fn append(&mut self, v: &[Vertex], idx: &[u32]) {
        let base = self.vertices.len() as u32;
        self.vertices.extend_from_slice(v);
        self.indices.extend(idx.iter().map(|i| i + base));
    }
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }
}

pub const LODS: usize = 3;
/// Thinnest drawn branch per LOD (m).
pub const MIN_RADIUS: [f32; LODS] = [0.012, 0.05, 0.15];
/// One card in `CARD_KEEP[l]` survives at LOD l.
pub const CARD_KEEP: [u32; LODS] = [1, 3, 10];

/// One grown tree shape at a reference height.
#[derive(Clone, Debug)]
pub struct Archetype {
    pub species: u8,
    pub variant: u32,
    pub height_m: f32,
    /// Bark and leaf meshes per LOD.
    pub bark: [Mesh; LODS],
    pub leaves: [Mesh; LODS],
    /// Crown ellipsoid for self-shadowing and occlusion (centre, radii; tree-local m).
    pub crown_c: Vec3,
    pub crown_r: Vec3,
    /// Extinction per metre of crown path (0.5 x clumping 0.7 x leaf area density).
    pub k_ext: f32,
    pub cards: usize,
    pub leaf_area_m2: f32,
    pub crown_area_m2: f32,
    /// Bounding sphere radius around (0, 0, height / 2).
    pub bound_r: f32,
}

/// Small deterministic generator (splitmix64), seeded from the appearance seed.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: [u32; 4]) -> Self {
        Rng((seed[0] as u64) << 32 ^ seed[1] as u64 ^ (seed[2] as u64) << 17 ^ (seed[3] as u64) << 41)
    }
    pub fn u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 32) as u32
    }
    pub fn f(&mut self) -> f32 {
        (self.u32() >> 8) as f32 / (1u32 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    pub fn unit(&mut self) -> Vec3 {
        let z = self.range(-1.0, 1.0);
        let a = self.range(0.0, std::f32::consts::TAU);
        let r = (1.0 - z * z).max(0.0).sqrt();
        Vec3::new(r * a.cos(), r * a.sin(), z)
    }
}

/// The crown envelope: super-ellipsoid with azimuthal lobes.
struct Envelope {
    c: Vec3,
    rxy: f32,
    rz: f32,
    exp: f32,
    lobes: [(f32, f32); 3],
}

impl Envelope {
    fn radius_scale(&self, az: f32) -> f32 {
        let mut m = 1.0;
        for (k, &(a, ph)) in self.lobes.iter().enumerate() {
            m += a * ((k as f32 + 2.0) * az + ph).cos();
        }
        m
    }
    /// < 1 inside.
    fn value(&self, p: Vec3) -> f32 {
        let d = p - self.c;
        let r = self.rxy * self.radius_scale(d.y.atan2(d.x));
        let h = (d.x * d.x + d.y * d.y) / (r * r);
        // Lower half an ellipsoid, upper half the species' exponent (flat tops).
        let e = if d.z > 0.0 { self.exp } else { 2.0 };
        h + (d.z.abs() / self.rz).powf(e)
    }
    fn distance(&self, p: Vec3, dir: Vec3, max: f32) -> f32 {
        let step = 0.1 * self.rxy.min(self.rz);
        let mut t = 0.0;
        // A start outside the crown (stems below the crown base) first walks in.
        while t < max && self.value(p + dir * t) > 1.0 {
            t += step;
        }
        if t >= max {
            return 0.0;
        }
        while t < max {
            if self.value(p + dir * (t + step)) > 1.0 {
                return t;
            }
            t += step;
        }
        max
    }
}

struct Branch {
    pts: Vec<Vec3>,
    radii: Vec<f32>,
    level: u32,
}

fn perpendicular(d: Vec3) -> Vec3 {
    let a = if d.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    d.cross(a).normalize()
}

fn rotate_about(v: Vec3, axis: Vec3, ang: f32) -> Vec3 {
    let (s, c) = ang.sin_cos();
    v * c + axis.cross(v) * s + axis * axis.dot(v) * (1.0 - c)
}

/// Grows a polyline from `start` along `dir` for `len` m, tip bending by the species' droop.
#[allow(clippy::too_many_arguments)]
fn grow_branch(start: Vec3, dir: Vec3, len: f32, r0: f32, r1: f32, level: u32, sp: &Species, rng: &mut Rng) -> Branch {
    let n = ((len / 0.8).ceil() as usize).clamp(2, 7);
    let seg = len / n as f32;
    let mut pts = vec![start];
    let mut radii = vec![r0];
    let mut d = dir;
    let mut p = start;
    for k in 1..=n {
        let wander = rng.unit() * 0.12;
        d = (d + Vec3::NEG_Z * sp.droop * seg * (k as f32 / n as f32) * 2.0 + wander).normalize();
        p += d * seg;
        pts.push(p);
        radii.push(r0 + (r1 - r0) * k as f32 / n as f32);
    }
    Branch { pts, radii, level }
}

fn point_at(b: &Branch, t: f32) -> (Vec3, Vec3, f32) {
    let n = b.pts.len() - 1;
    let x = (t * n as f32).min(n as f32 - 1e-4);
    let k = x.floor() as usize;
    let f = x - k as f32;
    let p = b.pts[k].lerp(b.pts[k + 1], f);
    let d = (b.pts[k + 1] - b.pts[k]).normalize();
    (p, d, b.radii[k] + (b.radii[k + 1] - b.radii[k]) * f)
}

fn length(b: &Branch) -> f32 {
    b.pts.windows(2).map(|w| (w[1] - w[0]).length()).sum()
}

/// Grows species `species` variant `variant` at height `height_m`.
pub fn grow(species: u8, variant: u32, height_m: f32) -> Archetype {
    let sp = &SPECIES[species as usize];
    let mut rng = Rng::new([crate::LAYER_ID as u32, species as u32, variant, crate::GENERATOR_VERSION]);
    let h = height_m;
    let base = sp.crown_base * h;
    let lobes = [(rng.range(-0.14, 0.14), rng.range(0.0, std::f32::consts::TAU)), (rng.range(-0.10, 0.10), rng.range(0.0, std::f32::consts::TAU)), (rng.range(-0.07, 0.07), rng.range(0.0, std::f32::consts::TAU))];
    // Crown centre drifts off the stem a little (trees lean toward light and away from
    // neighbours).
    let off = Vec3::new(rng.range(-0.08, 0.08), rng.range(-0.08, 0.08), 0.0) * h;
    let env = Envelope { c: Vec3::new(off.x, off.y, base + 0.5 * (h - base)), rxy: sp.crown_radius(h), rz: 0.5 * (h - base), exp: sp.crown_top_exp, lobes };
    let mut branches: Vec<Branch> = Vec::new();

    // Stems to the fork.
    let stems = sp.stems.0 + rng.u32() % (sp.stems.1 - sp.stems.0 + 1);
    let r_dbh = 0.5 * sp.dbh_over_h * h / (stems as f32).sqrt();
    let fork_h = sp.fork * h * rng.range(0.8, 1.2);
    let mut tops = Vec::new();
    for s in 0..stems {
        // Single trunks lean (light, wind, bank undercut): riparian cottonwoods visibly so.
        let lean = if stems > 1 { rng.range(0.15, 0.4) } else { rng.range(0.03, 0.2) };
        let az = (s as f32 + rng.range(-0.3, 0.3)) * std::f32::consts::TAU / stems as f32;
        let dir = Vec3::new(lean * az.cos(), lean * az.sin(), 1.0).normalize();
        let rs = if sp.stem_spread > 0.0 { sp.stem_spread * env.rxy * rng.range(0.2, 1.0).sqrt() } else { 0.15 };
        let start = Vec3::new(rs * az.cos(), rs * az.sin(), -0.3) * (stems > 1) as u32 as f32;
        let len = (fork_h + 0.3) / dir.z;
        let mut b = grow_branch(start, dir, len, r_dbh * 1.25, r_dbh * 0.85, 0, &Species { droop: 0.0, ..*sp }, &mut rng);
        // Butt flare: the first segment widens toward the ground.
        b.radii[0] = r_dbh * 1.6;
        tops.push((*b.pts.last().unwrap(), dir, r_dbh * 0.85));
        branches.push(b);
    }

    // Scaffold limbs at each fork; one nearly vertical leader keeps the crown centre full.
    let mut frontier: Vec<usize> = Vec::new();
    for &(top, sdir, r_top) in &tops {
        let n = sp.scaffolds.0 + rng.u32() % (sp.scaffolds.1 - sp.scaffolds.0 + 1);
        let az0 = rng.range(0.0, std::f32::consts::TAU);
        for k in 0..=n {
            let leader = k == n;
            let ang = if leader { sp.scaffold_deg * 0.25 } else { sp.scaffold_deg + rng.range(-10.0, 10.0) };
            let az = az0 + k as f32 * std::f32::consts::TAU / n as f32 + rng.range(-0.35, 0.35);
            let side = Vec3::new(az.cos(), az.sin(), 0.0);
            let dir = (sdir * ang.to_radians().cos() + side * ang.to_radians().sin()).normalize();
            let room = env.distance(top, dir, 2.0 * h);
            let len = (room * rng.range(0.75, 0.95)).min(0.8 * h);
            if len < 0.5 {
                continue;
            }
            let r0 = r_top * if leader { 0.6 } else { (1.0 / n as f32).sqrt() * 0.95 };
            branches.push(grow_branch(top, dir, len, r0, r0 * 0.25, 1, sp, &mut rng));
            frontier.push(branches.len() - 1);
        }
    }

    // Children, level by level.
    for level in 2..=sp.levels + 1 {
        let mut next = Vec::new();
        for &bi in &frontier {
            let parent_len = length(&branches[bi]);
            let nc = sp.children + rng.u32() % 3;
            let mut az = rng.range(0.0, std::f32::consts::TAU);
            for k in 0..nc {
                let t = 0.25 + 0.7 * (k as f32 + rng.range(0.0, 0.8)) / nc as f32;
                let (p, d, r) = point_at(&branches[bi], t);
                az += 137.5f32.to_radians() + rng.range(-0.3, 0.3);
                let perp = perpendicular(d);
                let axis = rotate_about(perp, d, az);
                let ang = (sp.child_deg + rng.range(-12.0, 12.0)).to_radians();
                let mut dir = rotate_about(d, axis, ang);
                dir = (dir + Vec3::Z * 0.15 * (1.0 - sp.droop * 10.0).max(0.0)).normalize();
                let want = parent_len * rng.range(0.45, 0.7) * (1.0 - 0.4 * t);
                let room = env.distance(p, dir, 2.0 * h);
                let len = want.min(room * rng.range(0.85, 1.05));
                if len < 0.25 {
                    continue;
                }
                let rc = (r * (len / parent_len.max(1e-3)).powf(0.9)).min(0.7 * r);
                branches.push(grow_branch(p, dir, len, rc, rc * 0.3, level, sp, &mut rng));
                next.push(branches.len() - 1);
            }
        }
        frontier = next;
    }
    let leaf_level = sp.levels + 1;

    // Leaf cards along the outer shoots.
    let crown_area = std::f32::consts::PI * env.rxy * env.rxy;
    let card = sp.card_m * (h / 0.5 / (sp.height_m.0 + sp.height_m.1)).sqrt();
    let leaf_area = sp.crown_lai * crown_area;
    let n_cards = (leaf_area / (CARD_COVERAGE * card * card)).round() as usize;
    let deepest = branches.iter().map(|b| b.level).max().unwrap_or(0).min(leaf_level);
    let shoots: Vec<(usize, f32, f32)> = branches
        .iter()
        .enumerate()
        // Clonal thickets (stem_spread > 0) carry leaves down every branch and stem to
        // near the ground; trees only on their outer shoots.
        .filter(|(_, b)| if sp.stem_spread > 0.0 { true } else { b.level + 1 >= deepest && b.level > 0 })
        .map(|(i, b)| (i, if b.level == deepest { 0.0 } else if b.level == 0 { 0.1 } else { 0.5 }, length(b)))
        .collect();
    let total: f32 = shoots.iter().map(|s| s.2 * (1.0 - s.1)).sum();
    let mut cards: Vec<(Vec3, Vec3, Vec3, u32)> = Vec::with_capacity(n_cards);
    let mut tries = 0;
    while cards.len() < n_cards && tries < n_cards * 12 {
        tries += 1;
        let mut x = rng.f() * total;
        let mut pick = shoots[0];
        for s in &shoots {
            let w = s.2 * (1.0 - s.1);
            if x < w {
                pick = *s;
                break;
            }
            x -= w;
        }
        let (centre, d, out) = if sp.stem_spread > 0.0 {
            // Clonal thicket: foliage fills the crown volume as one mass down to the
            // ground (outer half of the envelope, where light reaches), not clumps strung
            // along the stems.
            let q = env.c + Vec3::new(rng.range(-1.2, 1.2) * env.rxy, rng.range(-1.2, 1.2) * env.rxy, rng.range(-1.0, 1.0) * env.rz);
            let v = env.value(q);
            if !(0.35..=1.0).contains(&v) || q.z < 0.15 {
                continue;
            }
            let out = (q - env.c).normalize_or_zero();
            (q, (Vec3::Z + rng.unit() * 0.6).normalize(), out)
        } else {
            let t = pick.1 + (1.0 - pick.1) * rng.f();
            let (p, d, _) = point_at(&branches[pick.0], t);
            let out = (p - env.c).normalize_or_zero();
            let centre = p + (rng.unit() * 0.25 + out * 0.15) * card;
            if env.value(centre) > 1.1 {
                continue;
            }
            (centre, d, out)
        };
        let n = (rng.unit() + out * 0.6 + Vec3::Z * 0.4).normalize();
        // Card "up" (uv v axis) follows the shoot, projected into the card plane.
        let mut v = d - n * n.dot(d);
        if v.length_squared() < 1e-4 {
            v = perpendicular(n);
        }
        let v = v.normalize();
        let u = n.cross(v);
        cards.push((centre, u, v, rng.u32()));
    }

    // Meshes.
    let mut bark: [Mesh; LODS] = Default::default();
    let mut leaves: [Mesh; LODS] = Default::default();
    for (l, m) in bark.iter_mut().enumerate() {
        for b in &branches {
            tube(m, b, MIN_RADIUS[l], l);
        }
    }
    for (l, m) in leaves.iter_mut().enumerate() {
        let s = card * (CARD_KEEP[l] as f32).sqrt() * 0.5;
        for &(c, u, v, hash) in &cards {
            if hash % CARD_KEEP[l] != 0 {
                continue;
            }
            let nrm = u.cross(v).to_array();
            let vx = |a: f32, b: f32| Vertex { pos: (c + u * (a * s) + v * (b * s)).to_array(), nrm, uv: [0.5 + 0.5 * a, 0.5 + 0.5 * b], meta: hash };
            m.append(&[vx(-1.0, -1.0), vx(1.0, -1.0), vx(1.0, 1.0), vx(-1.0, 1.0)], &[0, 1, 2, 0, 2, 3]);
        }
    }

    let crown_c = env.c;
    let crown_r = Vec3::new(env.rxy, env.rxy, env.rz);
    let volume = 4.0 / 3.0 * std::f32::consts::PI * env.rxy * env.rxy * env.rz;
    let lad = cards.len() as f32 * CARD_COVERAGE * card * card / volume;
    let bound_r = branches.iter().flat_map(|b| b.pts.iter()).chain(cards.iter().map(|c| &c.0)).map(|p| (*p - Vec3::new(0.0, 0.0, 0.5 * h)).length()).fold(0.0f32, f32::max) + card;
    Archetype {
        species,
        variant,
        height_m: h,
        bark,
        leaves,
        crown_c,
        crown_r,
        k_ext: 0.5 * 0.7 * lad,
        cards: cards.len(),
        leaf_area_m2: cards.len() as f32 * CARD_COVERAGE * card * card,
        crown_area_m2: crown_area,
        bound_r,
    }
}

/// Appends a branch's tube (rings at each polyline node) if it is at least `min_r` thick.
fn tube(m: &mut Mesh, b: &Branch, min_r: f32, lod: usize) {
    if b.radii[0] < min_r {
        return;
    }
    let r_max = b.radii[0];
    let sides = (match r_max {
        r if r > 0.25 => 12,
        r if r > 0.08 => 7,
        r if r > 0.03 => 5,
        _ => 3,
    } >> lod.min(1))
    .max(3);
    let mut verts = Vec::new();
    let mut idx = Vec::new();
    let mut along = 0.0;
    let d0 = (b.pts[1] - b.pts[0]).normalize();
    let mut side = perpendicular(d0);
    for (k, p) in b.pts.iter().enumerate() {
        let d = if k + 1 < b.pts.len() { (b.pts[k + 1] - *p).normalize() } else { (*p - b.pts[k - 1]).normalize() };
        // Parallel transport of the ring frame.
        side = (side - d * d.dot(side)).normalize();
        let up = d.cross(side);
        if k > 0 {
            along += (*p - b.pts[k - 1]).length();
        }
        let r = b.radii[k].max(0.002);
        for s in 0..=sides {
            let a = s as f32 / sides as f32 * std::f32::consts::TAU;
            let n = side * a.cos() + up * a.sin();
            verts.push(Vertex { pos: (*p + n * r).to_array(), nrm: n.to_array(), uv: [s as f32 / sides as f32, along], meta: (r * 1000.0) as u32 });
        }
    }
    let ring = sides + 1;
    for k in 0..b.pts.len() as u32 - 1 {
        for s in 0..sides {
            let a = k * ring + s;
            let c = a + ring;
            idx.extend_from_slice(&[a, a + 1, c + 1, a, c + 1, c]);
        }
    }
    m.append(&verts, &idx);
}

/// Archetypes per species.
pub const VARIANTS: u32 = 4;

/// All archetypes, species-major: index = species * VARIANTS + variant. Each is grown at
/// its species' mid height; instances scale it to their own height.
pub fn library() -> Vec<Archetype> {
    let mut out = Vec::new();
    for (s, sp) in SPECIES.iter().enumerate() {
        for v in 0..VARIANTS {
            out.push(grow(s as u8, v, 0.5 * (sp.height_m.0 + sp.height_m.1)));
        }
    }
    out
}
