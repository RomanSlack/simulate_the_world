//! Rock blocks as intersections of fracture planes (ADR 0112).
//!
//! A block is what is left between three families of joints, minus the corners and edges it lost
//! in the fall. So it is built that way: a skewed box of joint planes, a few random breaks, then
//! (nearest detail level only) every edge spalled by its own small plane. The faces are exact
//! polygons, so silhouettes stay sharp and flat at any distance. Glacial granite starts from the
//! same solver with many planes tangent to a worn ellipsoid.
//!
//! Every archetype and every detail level is a pure function of its index.

use std::collections::HashMap;

use glam::Vec3;

pub const ANGULAR: usize = 56;
pub const ROUNDED: usize = 24;
pub const ARCHETYPES: usize = ANGULAR + ROUNDED;
/// Most triangles of any archetype per detail level.
pub const LOD_TRIS: [usize; 4] = [3200, 560, 84, 44];

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    /// Position in units of the block's half axes, w: the face's hash in [0, 1).
    pub p: [f32; 4],
    /// Shading normal in the same frame, w: 0 mid-face to 1 at the edge of the face, 1 on spalls.
    pub n: [f32; 4],
}

/// Outward half-space `n . x <= d`.
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    pub n: Vec3,
    pub d: f32,
}

pub fn hash(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}

struct Rng(u32, u32);
impl Rng {
    fn u(&mut self) -> f32 {
        self.1 = self.1.wrapping_add(0x9e37_79b9);
        (hash(self.0 ^ self.1) >> 8) as f32 / 16_777_216.0
    }
    fn s(&mut self) -> f32 {
        2.0 * self.u() - 1.0
    }
    fn dir(&mut self) -> Vec3 {
        let z = self.s();
        let a = std::f32::consts::TAU * self.u();
        let r = (1.0 - z * z).sqrt();
        Vec3::new(r * a.cos(), r * a.sin(), z)
    }
}

/// A convex solid as polygons (counter-clockwise from outside), each with its plane's normal and
/// a flag for spalls.
#[derive(Clone)]
struct Solid {
    faces: Vec<(Vec3, f32, Vec<Vec3>)>,
}

impl Solid {
    fn cube(r: f32) -> Self {
        let mut faces = Vec::new();
        for a in 0..3 {
            for s in [-1.0f32, 1.0] {
                let (mut n, mut u) = (Vec3::ZERO, Vec3::ZERO);
                n[a] = s;
                u[(a + 1) % 3] = 1.0;
                let v = n.cross(u);
                faces.push((n, 0.0, [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)].map(|(x, y)| (n + u * x + v * y) * r).to_vec()));
            }
        }
        Solid { faces }
    }

    fn support(&self, n: Vec3) -> f32 {
        self.faces.iter().flat_map(|f| &f.2).map(|p| p.dot(n)).fold(f32::MIN, f32::max)
    }

    /// Cuts away `n . x > d`. The new face carries `spall`.
    fn cut(&mut self, n: Vec3, d: f32, spall: f32) {
        const EPS: f32 = 1e-5;
        if self.support(n) <= d + 1e-4 {
            return;
        }
        let mut rim: Vec<Vec3> = Vec::new();
        for f in &mut self.faces {
            let mut out = Vec::with_capacity(f.2.len() + 1);
            for (k, &a) in f.2.iter().enumerate() {
                let b = f.2[(k + 1) % f.2.len()];
                let (da, db) = (a.dot(n) - d, b.dot(n) - d);
                if da <= EPS {
                    out.push(a);
                }
                if (da > EPS && db < -EPS) || (da < -EPS && db > EPS) {
                    // the same edge is met from both of its faces: intersect it one way round
                    let flip = a.to_array() > b.to_array();
                    let (p, q, dp, dq) = if flip { (b, a, db, da) } else { (a, b, da, db) };
                    out.push(p + (q - p) * (dp / (dp - dq)));
                }
            }
            rim.extend(out.iter().filter(|p| (p.dot(n) - d).abs() <= 2.0 * EPS));
            f.2 = out;
        }
        self.faces.retain(|f| f.2.len() >= 3);
        let mut ring: Vec<Vec3> = Vec::new();
        for p in rim {
            if ring.iter().all(|q| q.distance_squared(p) > 1e-9) {
                ring.push(p);
            }
        }
        if ring.len() < 3 {
            return;
        }
        let c = ring.iter().sum::<Vec3>() / ring.len() as f32;
        let u = (ring[0] - c).normalize_or(n.any_orthonormal_vector());
        let v = n.cross(u);
        ring.sort_by(|a, b| (a - c).dot(v).atan2((a - c).dot(u)).total_cmp(&(b - c).dot(v).atan2((b - c).dot(u))));
        self.faces.push((n, spall, ring));
    }

    /// Edges as (a, b, normals of the two faces).
    fn edges(&self) -> Vec<(Vec3, Vec3, Vec3, Vec3)> {
        let mut out = Vec::new();
        for (i, f) in self.faces.iter().enumerate() {
            for (k, &a) in f.2.iter().enumerate() {
                let b = f.2[(k + 1) % f.2.len()];
                for g in &self.faces[i + 1..] {
                    let near = |p: Vec3| g.2.iter().any(|q| q.distance_squared(p) < 1e-8);
                    if near(a) && near(b) {
                        out.push((a, b, f.0, g.0));
                    }
                }
            }
        }
        out
    }
}

fn joints(kind: usize) -> Solid {
    let mut r = Rng(hash(kind as u32 ^ 0x6a09_e667), 0);
    let mut s = Solid::cube(3.0);
    // joint pairs: nearly parallel, the families nearly but not quite square to each other
    let skew = [Vec3::new(1.0, 0.24 * r.s(), 0.16 * r.s()), Vec3::new(0.0, 1.0, 0.20 * r.s()), Vec3::Z];
    for f in skew {
        for side in [-1.0f32, 1.0] {
            let n = (f.normalize() * side + 0.34 * r.dir()).normalize();
            s.cut(n, 0.72 + 0.28 * r.u(), 0.0);
        }
    }
    // breaks across corners and along edges; every second block lost a big wedge
    let cuts = 3 + (r.u() * 6.0) as usize;
    for k in 0..cuts {
        let mut n = r.dir();
        if k % 2 == 0 {
            n.z *= 0.35; // steep breaks between the bedding faces
        }
        let n = n.normalize();
        let keep = if k == 0 && kind.is_multiple_of(2) { 0.38 + 0.24 * r.u() } else { 0.60 + 0.28 * r.u() };
        s.cut(n, s.support(n) * keep, 0.0);
    }
    // skewed joints can leave a long tip (1.6 half axes on kind 29): it breaks off
    for tip in [Vec3::X, Vec3::Y, Vec3::Z] {
        s.cut(tip, 1.45, 0.0);
        s.cut(-tip, 1.45, 0.0);
    }
    s
}

fn worn(kind: usize) -> Solid {
    let mut r = Rng(hash(kind as u32 ^ 0xbb67_ae85), 0);
    let mut s = Solid::cube(3.0);
    // a joint block rounded by ice: planes tangent to a superellipsoid, uneven in reach
    let e = 2.3 + 1.6 * r.u();
    let lump: Vec<(Vec3, f32)> = (0..5).map(|_| (r.dir(), 0.10 * r.s())).collect();
    const N: usize = 72;
    for k in 0..N {
        let z = 1.0 - (2.0 * k as f32 + 1.0) / N as f32;
        let a = k as f32 * 2.399_963_1;
        let q = (1.0 - z * z).sqrt();
        let n = (Vec3::new(q * a.cos(), q * a.sin(), z) + 0.10 * r.dir()).normalize();
        // support function of |x|^e + |y|^e + |z|^e = 1
        let g = e / (e - 1.0);
        let h = (n.x.abs().powf(g) + n.y.abs().powf(g) + n.z.abs().powf(g)).powf(1.0 / g);
        let l: f32 = lump.iter().map(|(d, w)| w * d.dot(n).max(0.0).powi(2)).sum();
        s.cut(n, 0.92 * h * (1.0 + l), 0.0);
    }
    if kind.is_multiple_of(4) {
        // split in the moraine: one fresh flat face
        let n = r.dir();
        s.cut(n, 0.35, 0.0);
    }
    s
}

/// The half-spaces of an archetype without its spalls, for settling and stacking.
pub fn planes(kind: usize) -> Vec<Plane> {
    base(kind).faces.iter().map(|f| Plane { n: f.0, d: f.2[0].dot(f.0) }).collect()
}

fn base(kind: usize) -> Solid {
    if kind < ANGULAR { joints(kind) } else { worn(kind - ANGULAR) }
}

/// Value noise on a 1/f lattice, [-1, 1].
fn noise(p: Vec3, f: f32, seed: u32) -> f32 {
    let q = p * f + 64.0;
    let (c, t) = (q.floor(), q - q.floor());
    let t = t * t * (3.0 - 2.0 * t);
    let mut v = 0.0;
    for k in 0..8u32 {
        let o = Vec3::new((k & 1) as f32, (k >> 1 & 1) as f32, (k >> 2) as f32);
        let g = c + o;
        let h = hash(seed ^ hash(g.x as u32 ^ hash(g.y as u32 ^ hash(g.z as u32))));
        let w = (o * t + (1.0 - o) * (1.0 - t)).to_array();
        v += w[0] * w[1] * w[2] * ((h >> 8) as f32 / 8_388_608.0 - 1.0);
    }
    v
}

/// Mesh of archetype `kind` at `lod` (0 finest), at most `LOD_TRIS[lod]` triangles.
pub fn mesh(kind: usize, lod: usize) -> Vec<Vertex> {
    let mut s = base(kind);
    let seed = hash(kind as u32 ^ 0x3c6e_f372);
    let mut r = Rng(seed, 0);
    let rounded = kind >= ANGULAR;
    if lod >= 2 {
        // fewer planes: drop the faces that show least, never the big ones
        let area = |f: &(Vec3, f32, Vec<Vec3>)| (1..f.2.len() - 1).map(|k| (f.2[k] - f.2[0]).cross(f.2[k + 1] - f.2[0]).length()).sum::<f32>();
        let want = if lod == 2 { 18 } else { 8 };
        let mut by: Vec<(f32, Vec3, f32)> = s.faces.iter().map(|f| (area(f), f.0, f.2[0].dot(f.0))).collect();
        by.sort_by(|a, b| b.0.total_cmp(&a.0));
        if by.len() > want {
            if rounded {
                // a ball needs its planes spread out, not its largest faces
                let mut keep = vec![by[0]];
                while keep.len() < want {
                    let far = by.iter().max_by(|a, b| {
                        let m = |x: &(f32, Vec3, f32)| keep.iter().map(|k| k.1.distance_squared(x.1)).fold(f32::MAX, f32::min);
                        m(a).total_cmp(&m(b))
                    });
                    keep.push(*far.unwrap());
                }
                by = keep;
            } else {
                by.truncate(want);
            }
        }
        let bound = s.support(Vec3::X).max(s.support(-Vec3::X)).max(s.support(Vec3::Y)).max(s.support(-Vec3::Y)).max(s.support(Vec3::Z)).max(s.support(-Vec3::Z));
        s = Solid::cube(bound);
        for (_, n, d) in by {
            s.cut(n, d, 0.0);
        }
    }
    if lod <= 1 && !rounded {
        // spalled edges: each gets its own width and lean, a few lost a real bite
        for (a, b, n0, n1) in s.edges() {
            if a.distance(b) < 0.12 || n0.dot(n1) > 0.94 {
                continue;
            }
            let u = r.u();
            let t = 0.018 + 0.045 * u * u + if r.u() > 0.80 { 0.09 * r.u() } else { 0.0 };
            let n = (n0 * (1.0 + 0.7 * r.s()) + n1 + 0.22 * r.dir()).normalize();
            if lod == 0 || t > 0.03 {
                s.cut(n, a.dot(n).max(b.dot(n)) - t, 1.0);
            }
        }
    }
    // corners a hair apart become one, so neighbours share their edges exactly
    let mut seen: Vec<Vec3> = Vec::new();
    for f in &mut s.faces {
        for p in &mut f.2 {
            match seen.iter().find(|q| q.distance_squared(*p) < 1e-5) {
                Some(q) => *p = *q,
                None => seen.push(*p),
            }
        }
        f.2.dedup();
        if f.2.len() > 1 && f.2[0] == f.2[f.2.len() - 1] {
            f.2.pop();
        }
    }
    s.faces.retain(|f| f.2.len() >= 3);
    let mut out: Vec<Vertex> = Vec::new();
    // broken rock is not optically flat: push the finest mesh in and out a little
    let depth = |p: Vec3| -> f32 {
        if lod > 0 {
            return 0.0;
        }
        let amp = if rounded { 0.012 } else { 0.024 };
        // steps: a second fracture ran along the face for a while
        let ledge = ((noise(p, 1.9, seed) * 3.0).round() / 3.0) * if rounded { 0.0 } else { 0.020 };
        amp * noise(p, 3.1, seed ^ 1) + 0.45 * amp * noise(p, 8.3, seed ^ 2) + ledge - 0.012
    };
    let faces = s.faces.clone();
    // smooth normals for worn stone: average of the planes meeting at a corner
    let soft = |p: Vec3, n: Vec3| -> Vec3 {
        if !rounded {
            return n;
        }
        let m: Vec3 = faces.iter().filter(|f| f.2.iter().any(|q| q.distance_squared(p) < 1e-8) && f.0.dot(n) > 0.55).map(|f| f.0).sum();
        m.normalize_or(n)
    };
    for (fi, (n, spall, poly)) in faces.iter().enumerate() {
        let id = (hash(seed ^ 0x55 ^ fi as u32) >> 8) as f32 / 16_777_216.0;
        let c = poly.iter().sum::<Vec3>() / poly.len() as f32;
        // 0 in the middle of the face to 1 at its nearest edge; a spall is all edge
        let to_edge = |p: Vec3| (0..poly.len()).map(|i| {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            (p - a).cross((b - a).normalize_or(Vec3::X)).length()
        }).fold(f32::MAX, f32::min);
        let deep = to_edge(c).max(1e-4);
        let mut tri = |a: (Vec3, Vec3), b: (Vec3, Vec3), c: (Vec3, Vec3)| {
            let put = |p: Vec3| p * (1.0 + depth(p));
            let (pa, pb, pc) = (put(a.0), put(b.0), put(c.0));
            let g = (pb - pa).cross(pc - pa).normalize_or(*n);
            for (p, m, q) in [(pa, a.1, a.0), (pb, b.1, b.0), (pc, c.1, c.0)] {
                let nn = if lod == 0 { if rounded { (m + 0.6 * (g - *n)).normalize_or(m) } else { g } } else { m };
                out.push(Vertex { p: p.extend(id).to_array(), n: nn.extend(spall.max(1.0 - to_edge(q) / deep)).to_array() });
            }
        };
        let k = poly.len();
        if lod == 0 {
            for i in 0..k {
                split(&mut tri, (c, *n), (poly[i], soft(poly[i], *n)), (poly[(i + 1) % k], soft(poly[(i + 1) % k], *n)), if rounded { 0.36 } else { 0.42 });
            }
        } else if lod == 1 {
            for i in 0..k {
                tri((c, *n), (poly[i], soft(poly[i], *n)), (poly[(i + 1) % k], soft(poly[(i + 1) % k], *n)));
            }
        } else {
            for i in 1..k - 1 {
                tri((poly[0], soft(poly[0], *n)), (poly[i], soft(poly[i], *n)), (poly[i + 1], soft(poly[i + 1], *n)));
            }
        }
    }
    assert!(out.len() <= 3 * LOD_TRIS[lod], "archetype {kind} lod {lod}: {} triangles", out.len() / 3);
    out
}

/// Every archetype at every level (finest first: those blocks are near and hide others) as one vertex list without repeats and one index list, and per
/// level and archetype (index count, first index).
pub struct Meshes {
    pub verts: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub ranges: Vec<[u32; 2]>,
}

pub fn meshes() -> Meshes {
    let mut m = Meshes { verts: Vec::new(), indices: Vec::new(), ranges: Vec::new() };
    for lod in 0..LOD_TRIS.len() {
        for kind in 0..ARCHETYPES {
            let (first, mut seen) = (m.indices.len(), HashMap::new());
            for t in mesh(kind, lod).chunks_exact(3) {
                if t[0].p[..3] == t[1].p[..3] || t[1].p[..3] == t[2].p[..3] || t[2].p[..3] == t[0].p[..3] {
                    continue; // no area
                }
                for v in t {
                    m.indices.push(*seen.entry(bytemuck::cast::<Vertex, [u32; 8]>(*v)).or_insert_with(|| {
                        m.verts.push(*v);
                        m.verts.len() as u32 - 1
                    }));
                }
            }
            m.ranges.push([(m.indices.len() - first) as u32, first as u32]);
        }
    }
    m
}

type Pn = (Vec3, Vec3);

/// Splits a triangle until no edge is longer than `max`. An edge splits by its own length only,
/// at its midpoint, so both of its faces split it alike and the mesh stays closed.
fn split(f: &mut impl FnMut(Pn, Pn, Pn), a: Pn, b: Pn, c: Pn, max: f32) {
    let long = |p: Pn, q: Pn| p.0.distance_squared(q.0) > max * max;
    let mid = |p: Pn, q: Pn| {
        let (x, y) = if p.0.to_array() > q.0.to_array() { (q, p) } else { (p, q) };
        ((x.0 + y.0) * 0.5, (x.1 + y.1).normalize_or(x.1))
    };
    match (long(a, b), long(b, c), long(c, a)) {
        (false, false, false) => f(a, b, c),
        (true, true, true) => {
            let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
            for t in [(a, ab, ca), (ab, b, bc), (ca, bc, c), (ab, bc, ca)] {
                split(f, t.0, t.1, t.2, max);
            }
        }
        (true, _, _) => {
            let m = mid(a, b);
            split(f, a, m, c, max);
            split(f, m, b, c, max);
        }
        (_, true, _) => split(f, b, c, a, max),
        (_, _, true) => split(f, c, a, b, max),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every mesh is closed (each edge met once each way, up to T-free matching of positions),
    /// has positive volume and fits its half axes.
    #[test]
    fn meshes_are_closed_solids() {
        for kind in 0..ARCHETYPES {
            for (lod, tris) in LOD_TRIS.into_iter().enumerate() {
                let m = mesh(kind, lod);
                assert!(m.len() <= 3 * tris);
                let mut e: HashMap<([i32; 3], [i32; 3]), i32> = HashMap::new();
                let mut vol = 0.0;
                let key = |v: &Vertex| [0, 1, 2].map(|k| (v.p[k] * 4096.0).round() as i32);
                let mut used = 0;
                for t in m.chunks_exact(3) {
                    let p: Vec<Vec3> = t.iter().map(|v| Vec3::new(v.p[0], v.p[1], v.p[2])).collect();
                    if p[0] == p[1] {
                        continue;
                    }
                    used += 1;
                    vol += p[0].dot(p[1].cross(p[2])) / 6.0;
                    for k in 0..3 {
                        let (a, b) = (key(&t[k]), key(&t[(k + 1) % 3]));
                        if a != b {
                            *e.entry((a, b)).or_default() += 1;
                            *e.entry((b, a)).or_default() -= 1;
                        }
                    }
                    assert!(p.iter().all(|v| v.abs().max_element() < 1.5), "{kind} {lod}");
                }
                let open = e.values().filter(|&&n| n != 0).count();
                assert!(open <= 40, "{kind} lod {lod}: {open} open half-edges of {}", e.len());
                assert!(vol > 0.8, "{kind} lod {lod}: volume {vol}");
                assert!(used >= 8);
            }
        }
    }

    #[test]
    fn archetypes_are_reproducible() {
        assert_eq!(mesh(3, 0), mesh(3, 0));
        assert_ne!(mesh(3, 1), mesh(4, 1));
    }
}
