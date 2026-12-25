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
    /// Bark: radius in mm, plus [`DEAD_WOOD`]. Leaf: card hash (for per-card variation).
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

pub(crate) struct Branch {
    pub pts: Vec<Vec3>,
    pub radii: Vec<f32>,
    /// Root ribs at the foot (0 none, 1 an old tree, below 0: a round stem without lumps) and where the lumps lie (rad).
    pub ribs: f32,
    pub phase: f32,
    /// Weathered grey wood without bark.
    pub dead: bool,
}

/// Set in `Vertex::meta` of dead wood on a living tree.
pub const DEAD_WOOD: u32 = 1 << 31;

/// Radius factor of old wood at angle `a` around a stem, `z` m above the ground: a few lumps
/// and flutes, and near the ground ribs that run out into the roots. `ribs` below 0: a round stem.
fn swell(a: f32, z: f32, r: f32, ribs: f32, phase: f32) -> f32 {
    if r < 0.12 || ribs < 0.0 {
        return 1.0;
    }
    let lumps = 0.022 * (2.0 * a + 1.3 * z + phase).sin() + 0.022 * (3.0 * a - 0.9 * z + 2.1 * phase).sin() + 0.014 * (7.0 * a + 2.3 * z + 0.7 * phase).sin();
    let foot = ribs * (-z.max(0.0) / 0.45).exp();
    let rib = (0.5 + 0.5 * (5.0 * a + 0.8 * (2.0 * a + phase).sin() + phase).cos()).powi(2);
    1.0 + lumps * ((r - 0.12) / 0.1).min(1.0) + foot * (0.55 * rib - 0.12)
}

fn perpendicular(d: Vec3) -> Vec3 {
    let a = if d.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    d.cross(a).normalize()
}

/// Appends a branch's tube (rings at each polyline node) if it is at least `min_r` thick.
pub(crate) fn tube(m: &mut Mesh, b: &Branch, min_r: f32, lod: usize) {
    if b.radii[0] < min_r {
        return;
    }
    let r_max = b.radii[0];
    let sides = (match r_max {
        r if r > 0.18 => 22,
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
            let shape = |a: f32| swell(a, p.z, r, b.ribs, b.phase);
            let q = *p + n * (r * shape(a));
            // The normal leans away from where the stem swells.
            let around = up * a.cos() - side * a.sin();
            let n = (n - around * ((shape(a + 0.05) - shape(a - 0.05)) / 0.1)).normalize();
            verts.push(Vertex { pos: q.to_array(), nrm: n.to_array(), uv: [s as f32 / sides as f32, along], meta: (r * 1000.0) as u32 | if b.dead { DEAD_WOOD } else { 0 } });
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
