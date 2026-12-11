//! Cell, object and part keys and their integer topology (spec: Addressing,
//! ADR 0006). Everything here is integer arithmetic; nothing depends on the
//! st-to-uv projection, which belongs to `planet-shape`.

/// Deepest cell level. One level-32 cell is the finest unit (2.1 mm mean).
pub const MAX_LEVEL: u8 = 32;

/// Number of finest units along a face edge, 2^32.
pub const FACE_UNITS: u64 = 1 << 32;

/// S2 face frames as integer unit vectors: `[normal, u axis, v axis]`.
///
/// Copied from `FaceUVtoXYZ` in s2geometry `src/s2/s2coords.h`, lines 368 to
/// 381 at commit eeec3e415ab7 (2026): face 0 = (1, u, v), 1 = (-u, 1, v),
/// 2 = (-u, -v, 1), 3 = (-1, -v, -u), 4 = (v, -1, -u), 5 = (v, u, -1).
/// Our (i, j) run along (u, v), exactly as S2's (i, j) do. Every frame is
/// right-handed (u x v = normal), so cross-face maps are pure rotations.
pub const FACE_AXES: [[[i64; 3]; 3]; 6] = [
    [[1, 0, 0], [0, 1, 0], [0, 0, 1]],
    [[0, 1, 0], [-1, 0, 0], [0, 0, 1]],
    [[0, 0, 1], [-1, 0, 0], [0, -1, 0]],
    [[-1, 0, 0], [0, 0, -1], [0, -1, 0]],
    [[0, -1, 0], [0, 0, -1], [1, 0, 0]],
    [[0, 0, -1], [0, 1, 0], [1, 0, 0]],
];

/// Edge directions, numbered like S2's `EdgeNeighbors` (down, right, up, left).
/// A quarter turn counter-clockwise in (i, j) adds 1 (mod 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Dir {
    /// j - 1
    S = 0,
    /// i + 1
    E = 1,
    /// j + 1
    N = 2,
    /// i - 1
    W = 3,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::S, Dir::E, Dir::N, Dir::W];

    pub fn from_index(d: u8) -> Dir {
        Dir::ALL[(d & 3) as usize]
    }

    /// Unit step in (i, j).
    pub fn step(self) -> (i64, i64) {
        match self {
            Dir::S => (0, -1),
            Dir::E => (1, 0),
            Dir::N => (0, 1),
            Dir::W => (-1, 0),
        }
    }

    /// This direction rotated `rot` quarter turns counter-clockwise.
    pub fn rotated(self, rot: u8) -> Dir {
        Dir::from_index(self as u8 + rot)
    }
}

/// Address of a cell of the cube-sphere quadtree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CellKey {
    pub face: u8,
    pub level: u8,
    pub i: u32,
    pub j: u32,
}

/// Neighbour result: the key plus the number of counter-clockwise quarter
/// turns that map a vector in this cell's (i, j) basis onto the neighbour's
/// (i, j) basis. Moving in direction `d` from `self` means moving in direction
/// `d.rotated(rot)` on the neighbour's face, so the way back is
/// `d.rotated(rot + 2)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Neighbor {
    pub key: CellKey,
    pub rot: u8,
}

/// Canonical form of a finest-unit vertex (see [`canonicalize`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CanonPoint {
    /// Owner face 0..=5, or 6 / 7 for the two cube corners no face owns.
    pub face: u8,
    pub i: u32,
    pub j: u32,
    /// Quarter turns mapping the input face's (i, j) basis onto the owner's
    /// (for faces 6 and 7: onto the frame face, see [`ORPHAN_CORNERS`]).
    pub rot: u8,
}

/// The two cube corners that are (max, 0) or (0, max) on all three of their
/// faces, so no face can hold them with u32 coordinates. They get the reserved
/// faces 6 and 7 with i = j = 0. Entry: (cube corner as signs, reserved face,
/// frame face used for `rot`, the lowest-numbered face touching the corner).
pub const ORPHAN_CORNERS: [([i64; 3], u8, u8); 2] = [([-1, 1, -1], 6, 1), ([1, -1, 1], 7, 0)];

fn dot(a: [i64; 3], b: [i64; 3]) -> i64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn scale_add(acc: &mut [i64; 3], s: i64, v: [i64; 3]) {
    for k in 0..3 {
        acc[k] += s * v[k];
    }
}

fn face_with_normal(n: [i64; 3]) -> u8 {
    (0..6u8)
        .find(|&f| FACE_AXES[f as usize][0] == n)
        .expect("unit axis is a face normal")
}

/// Quarter turns mapping face `a`'s (i, j) basis onto adjacent face `b`'s
/// when folding across their shared edge. The fold keeps vectors parallel to
/// the edge and turns the direction pointing towards `b` (b's normal) into
/// the direction pointing away from the edge on `b` (minus a's normal).
pub fn fold_rot(a: u8, b: u8) -> u8 {
    let [na, ua, _] = FACE_AXES[a as usize];
    let [nb, ub, vb] = FACE_AXES[b as usize];
    debug_assert!(dot(na, nb) == 0, "faces {a} and {b} are not adjacent");
    let neg = |v: [i64; 3]| [-v[0], -v[1], -v[2]];
    let img = if ua == nb {
        neg(na)
    } else if ua == neg(nb) {
        na
    } else {
        ua
    };
    match (dot(img, ub), dot(img, vb)) {
        (1, 0) => 0,
        (0, 1) => 1,
        (-1, 0) => 2,
        (0, -1) => 3,
        other => unreachable!("not a rotation: {other:?}"),
    }
}

impl CellKey {
    /// Panics if the key is invalid (face > 5, level > 32, i or j out of range).
    pub fn new(face: u8, level: u8, i: u32, j: u32) -> CellKey {
        let k = CellKey { face, level, i, j };
        assert!(k.is_valid(), "invalid CellKey {k:?}");
        k
    }

    pub fn face_root(face: u8) -> CellKey {
        CellKey::new(face, 0, 0, 0)
    }

    pub fn is_valid(&self) -> bool {
        self.face < 6
            && self.level <= MAX_LEVEL
            && (self.i as u64) < (1u64 << self.level)
            && (self.j as u64) < (1u64 << self.level)
    }

    /// Cells along an edge at this level, 2^level (u64 because level 32 is 2^32).
    pub fn cells_per_edge(&self) -> u64 {
        1u64 << self.level
    }

    /// Parent key. The parent of a face root is itself.
    pub fn parent(&self) -> CellKey {
        if self.level == 0 {
            return *self;
        }
        CellKey {
            face: self.face,
            level: self.level - 1,
            i: self.i >> 1,
            j: self.j >> 1,
        }
    }

    /// Child `q` (0..4): `di = q & 1`, `dj = q >> 1`. A level-32 key has no
    /// children; it returns itself (total function, no panic).
    pub fn child(&self, q: u8) -> CellKey {
        if self.level >= MAX_LEVEL {
            return *self;
        }
        CellKey {
            face: self.face,
            level: self.level + 1,
            i: (self.i << 1) | (q as u32 & 1),
            j: (self.j << 1) | ((q as u32 >> 1) & 1),
        }
    }

    pub fn children(&self) -> [CellKey; 4] {
        [self.child(0), self.child(1), self.child(2), self.child(3)]
    }

    /// Edge neighbour, crossing face edges. Integer fold on the cube in
    /// half-cell units (exact at every level, including 32).
    pub fn neighbor(&self, dir: Dir) -> Neighbor {
        let n = self.cells_per_edge() as i64;
        let (dx, dy) = dir.step();
        let s = 2 * self.i as i64 + 1 + 2 * dx;
        let t = 2 * self.j as i64 + 1 + 2 * dy;
        if s > 0 && s < 2 * n && t > 0 && t < 2 * n {
            return Neighbor {
                key: CellKey {
                    face: self.face,
                    level: self.level,
                    i: (s >> 1) as u32,
                    j: (t >> 1) as u32,
                },
                rot: 0,
            };
        }
        let [nf, uf, vf] = FACE_AXES[self.face as usize];
        // Centre of the neighbour cell, one half-cell beyond the edge.
        let mut p = [0i64; 3];
        scale_add(&mut p, n, nf);
        scale_add(&mut p, s - n, uf);
        scale_add(&mut p, t - n, vf);
        // The overflowing axis becomes the new face's normal; fold the excess
        // half-cell down the old normal.
        let e = if s <= 0 || s >= 2 * n {
            if s <= 0 { [-uf[0], -uf[1], -uf[2]] } else { uf }
        } else if t <= 0 {
            [-vf[0], -vf[1], -vf[2]]
        } else {
            vf
        };
        scale_add(&mut p, -1, e);
        scale_add(&mut p, -1, nf);
        let g = face_with_normal(e);
        let [_, ug, vg] = FACE_AXES[g as usize];
        let s2 = n + dot(p, ug);
        let t2 = n + dot(p, vg);
        Neighbor {
            key: CellKey {
                face: g,
                level: self.level,
                i: ((s2 - 1) >> 1) as u32,
                j: ((t2 - 1) >> 1) as u32,
            },
            rot: fold_rot(self.face, g),
        }
    }

    pub fn neighbors(&self) -> [Neighbor; 4] {
        Dir::ALL.map(|d| self.neighbor(d))
    }

    /// Footprint in finest units: (face, I0, J0, size). u64 because a face
    /// root has size 2^32.
    pub fn footprint(&self) -> (u8, u64, u64, u64) {
        let sh = MAX_LEVEL - self.level;
        (
            self.face,
            (self.i as u64) << sh,
            (self.j as u64) << sh,
            1u64 << sh,
        )
    }

    /// GPU packing: `w0 = (face << 8) | level` (upper bits zero), `w1 = i`, `w2 = j`.
    pub fn pack_gpu(&self) -> [u32; 3] {
        [
            ((self.face as u32) << 8) | self.level as u32,
            self.i,
            self.j,
        ]
    }

    pub fn unpack_gpu(w: [u32; 3]) -> Option<CellKey> {
        if w[0] >> 16 != 0 {
            return None;
        }
        let k = CellKey {
            face: (w[0] >> 8) as u8,
            level: (w[0] & 0xff) as u8,
            i: w[1],
            j: w[2],
        };
        k.is_valid().then_some(k)
    }

    /// CPU packing: `face << 70 | level << 64 | i << 32 | j`.
    pub fn pack_u128(&self) -> u128 {
        ((self.face as u128) << 70)
            | ((self.level as u128) << 64)
            | ((self.i as u128) << 32)
            | self.j as u128
    }

    pub fn unpack_u128(v: u128) -> Option<CellKey> {
        if v >> 73 != 0 {
            return None;
        }
        let k = CellKey {
            face: ((v >> 70) & 7) as u8,
            level: ((v >> 64) & 63) as u8,
            i: (v >> 32) as u32,
            j: v as u32,
        };
        k.is_valid().then_some(k)
    }

    /// The S2 CellId of this cell, exact for level <= 30 (S2's maximum).
    /// Test oracle and pipeline interop only; never used by generators.
    pub fn to_s2_cell_id(&self) -> Option<u64> {
        // Tables from S2 (s2coords.h kIJtoPos / kPosToOrientation).
        const IJ_TO_POS: [[u8; 4]; 4] = [[0, 1, 3, 2], [0, 3, 1, 2], [2, 3, 1, 0], [2, 1, 3, 0]];
        const POS_TO_ORIENTATION: [u8; 4] = [1, 0, 0, 3];
        let l = self.level as u32;
        if l > 30 || !self.is_valid() {
            return None;
        }
        let mut orient = self.face & 1;
        let mut pos: u64 = 0;
        for b in (0..l).rev() {
            let ij = ((((self.i >> b) & 1) << 1) | ((self.j >> b) & 1)) as usize;
            let p = IJ_TO_POS[orient as usize][ij];
            pos = (pos << 2) | p as u64;
            orient ^= POS_TO_ORIENTATION[p as usize];
        }
        let pos_part = if l == 0 { 0 } else { pos << (61 - 2 * l) };
        Some(((self.face as u64) << 61) | pos_part | (1u64 << (60 - 2 * l)))
    }

    /// Key words for hashing (same as the GPU packing).
    pub fn words(&self) -> [u32; 3] {
        self.pack_gpu()
    }
}

/// Canonical owner of a vertex on the finest-unit grid of `face`, with
/// I, J in [0, 2^32]. Every point of the cube surface gets exactly one
/// (face, i, j) with u32 coordinates, so hashing it gives the same value from
/// every face that touches it:
///
/// * interior points: unchanged, rot 0;
/// * edge points: the face on which both coordinates are below 2^32 (S2's
///   layout pairs a 0 side with a 2^32 side on all 12 edges, so this face is
///   unique);
/// * corners: the face that sees the corner as (0, 0) (6 of the 8 corners);
///   the other two corners get reserved faces 6 and 7 ([`ORPHAN_CORNERS`]).
///
/// Panics if I or J exceed 2^32 or face > 5.
pub fn canonicalize(face: u8, ii: u64, jj: u64) -> CanonPoint {
    assert!(
        face < 6 && ii <= FACE_UNITS && jj <= FACE_UNITS,
        "canonicalize out of range"
    );
    if ii < FACE_UNITS && jj < FACE_UNITS && ii > 0 && jj > 0 {
        return CanonPoint {
            face,
            i: ii as u32,
            j: jj as u32,
            rot: 0,
        };
    }
    let m = FACE_UNITS as i64;
    let [nf, uf, vf] = FACE_AXES[face as usize];
    let mut p = [0i64; 3];
    scale_add(&mut p, m, nf);
    scale_add(&mut p, 2 * ii as i64 - m, uf);
    scale_add(&mut p, 2 * jj as i64 - m, vf);
    let rot_to = |g: u8| if g == face { 0 } else { fold_rot(face, g) };
    let mut frame = None;
    for g in 0..6u8 {
        let [ng, ug, vg] = FACE_AXES[g as usize];
        if dot(p, ng) != m {
            continue;
        }
        frame.get_or_insert(g);
        let gi = (m + dot(p, ug)) / 2;
        let gj = (m + dot(p, vg)) / 2;
        if gi < m && gj < m {
            return CanonPoint {
                face: g,
                i: gi as u32,
                j: gj as u32,
                rot: rot_to(g),
            };
        }
    }
    let signs = p.map(|c| c.signum());
    let &(_, reserved, frame_face) = ORPHAN_CORNERS
        .iter()
        .find(|c| c.0 == signs)
        .expect("only the two orphan corners have no owner");
    debug_assert_eq!(frame, Some(frame_face));
    CanonPoint {
        face: reserved,
        i: 0,
        j: 0,
        rot: rot_to(frame_face),
    }
}

/// Address of a placed object: the cell at the layer's fixed placement level
/// that generated it, and its index in that cell's candidate list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ObjectKey {
    pub cell: CellKey,
    pub layer: u16,
    pub index: u32,
}

impl ObjectKey {
    /// Hash words: cell words, layer, index.
    pub fn words(&self) -> [u32; 5] {
        let c = self.cell.words();
        [c[0], c[1], c[2], self.layer as u32, self.index]
    }
}

/// Address of a lattice point on a part of an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PartKey {
    pub object: ObjectKey,
    pub path: u64,
    pub surf_level: u8,
    pub u: u32,
    pub v: u32,
}

impl PartKey {
    /// Hash words: object words, path (lo, hi), surf_level, u, v.
    pub fn words(&self) -> [u32; 10] {
        let o = self.object.words();
        [
            o[0],
            o[1],
            o[2],
            o[3],
            o[4],
            self.path as u32,
            (self.path >> 32) as u32,
            self.surf_level as u32,
            self.u,
            self.v,
        ]
    }
}

/// The 24-entry neighbour table the shader uses, derived from [`FACE_AXES`]
/// (see `shaders/procgen.slang`, `NEIGHBOR_TABLE`). Entry for (face, dir):
/// `nface | swap << 3 | flip << 4 | edge_max << 5 | rot << 6`, meaning: the
/// coordinate parallel to the crossed edge, `p`, becomes `flip ? N-1-p : p`;
/// the crossing coordinate becomes `edge_max ? N-1 : 0`; and with `swap` the
/// pair is (crossing, parallel) instead of (parallel, crossing).
pub fn neighbor_table() -> [[u32; 4]; 6] {
    let mut out = [[0u32; 4]; 6];
    for face in 0..6u8 {
        for d in Dir::ALL {
            // Use level 2 (4 x 4 cells) and probe two cells along the edge.
            let n = 4u32;
            let (dx, dy) = d.step();
            let edge = |p: u32| -> (u32, u32) {
                match (dx, dy) {
                    (1, 0) => (n - 1, p),
                    (-1, 0) => (0, p),
                    (0, 1) => (p, n - 1),
                    _ => (p, 0),
                }
            };
            let (i0, j0) = edge(0);
            let (i1, j1) = edge(1);
            let a = CellKey::new(face, 2, i0, j0).neighbor(d);
            let b = CellKey::new(face, 2, i1, j1).neighbor(d);
            // Which coordinate of the neighbour varies with p?
            let swap = a.key.i == b.key.i; // parallel coordinate went to j
            let (pa, pb, cross) = if swap {
                (a.key.j, b.key.j, a.key.i)
            } else {
                (a.key.i, b.key.i, a.key.j)
            };
            let flip = pb < pa;
            debug_assert!(if flip { pa == n - 1 } else { pa == 0 });
            let edge_max = cross == n - 1;
            out[face as usize][d as usize] = a.key.face as u32
                | (swap as u32) << 3
                | (flip as u32) << 4
                | (edge_max as u32) << 5
                | (a.rot as u32) << 6;
        }
    }
    out
}
