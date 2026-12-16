//! Determinism hashes (bench-0007, bench README "Determinism").
//!
//! Three hashes, split by what AGENTS.md rule 3 says must be identical where:
//! - **pose hash** (cross-machine): flight-camera's `pose_hash`, pure f64 on the CPU.
//! - **node hash** (cross-machine): the set of nodes the GPU selected, by stable identity
//!   (`NodeId`, never pool slots), sorted, plus the CPU reference generator's height at
//!   each node's centre as raw f64 bits. Selection is a discrete decision, so it must be
//!   bit-identical on every device; the CPU mirror is IEEE f64 with no FMA contraction
//!   and no libm, so it is too. GPU float heights are not in it: S2 measured up to
//!   0.37 mm CPU/GPU difference, and quantizing does not help (any grid has values
//!   within 0.37 mm of a rounding boundary; with ~10^6 vertices some always flip).
//! - **image hash** (per GPU model and driver): depth bits of every pixel of the
//!   visibility buffer. An **image id hash** adds each pixel's stable node identity and
//!   triangle index; it is recorded but not gated, because at exactly equal depth the
//!   renderer's atomicMax keeps the larger `slot << 7 | triangle`, and slot order varies
//!   (it differed between renders in 3 of about 20 runs, all while other agents' CUDA
//!   jobs shared the GPU; depth never did).

use crate::standin::{NodeId, Terrain};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// FNV-1a 64 over a stream of words (little-endian bytes).
#[derive(Clone, Copy)]
pub struct Fnv(pub u64);

impl Default for Fnv {
    fn default() -> Self {
        Fnv(FNV_OFFSET)
    }
}

impl Fnv {
    pub fn u32(&mut self, v: u32) {
        for b in v.to_le_bytes() {
            self.0 ^= b as u64;
            self.0 = self.0.wrapping_mul(FNV_PRIME);
        }
    }
    pub fn u64(&mut self, v: u64) {
        self.u32(v as u32);
        self.u32((v >> 32) as u32);
    }
}

/// Node hash of one frame: sorted stable identities plus the CPU reference height at
/// each node's centre. Returns `(hash, duplicate ids)`; duplicates mean two slots
/// generated the same node, which is a bug in selection.
pub fn node_hash(ids: &[NodeId], terrain: &Terrain) -> (u64, usize) {
    let mut v = ids.to_vec();
    v.sort_unstable();
    let n = v.len();
    v.dedup();
    let mut h = Fnv::default();
    h.u32(v.len() as u32);
    for id in &v {
        h.u32(id.shift);
        h.u64(id.x as u64);
        h.u64(id.y as u64);
        let (x, y) = id.centre_m();
        h.u64(terrain.height(x, y).to_bits());
    }
    (h.0, n - v.len())
}

/// Image hashes of one visibility buffer: `(depth hash, id hash, pixels naming a slot
/// outside ids)`. The depth hash covers the depth bits of every pixel; the id hash also
/// the triangle index and the stable identity of the cluster in the slot the pixel names
/// (`ids[slot]`). Empty pixels hash as 0.
pub fn image_hash(vis: &[u64], ids: &[NodeId]) -> (u64, u64, usize) {
    let mut d = Fnv::default();
    let mut h = Fnv::default();
    let mut bad = 0;
    for &v in vis {
        d.u32((v >> 32) as u32);
        if v == 0 {
            h.u32(0);
            continue;
        }
        let lo = v as u32;
        let slot = (lo >> 7) as usize;
        h.u32((v >> 32) as u32);
        h.u32(lo & 127);
        match ids.get(slot) {
            Some(id) => {
                h.u32(id.shift);
                h.u64(id.x as u64);
                h.u64(id.y as u64);
            }
            None => {
                bad += 1;
                h.u32(u32::MAX);
            }
        }
    }
    (d.0, h.0, bad)
}

/// Order-sensitive fold of per-frame hashes into one.
pub fn fold(v: &[u64]) -> u64 {
    let mut h = Fnv::default();
    for &x in v {
        h.u64(x);
    }
    h.0
}
