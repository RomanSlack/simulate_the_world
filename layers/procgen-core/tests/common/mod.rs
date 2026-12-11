//! Shared test helpers (not part of the crate API).
#![allow(dead_code)]

use stw_procgen_core::key::neighbor_table;
use stw_procgen_core::{CellKey, Dir};

pub mod gpu;

/// SplitMix64: deterministic test-input generator (never used for content).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed)
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    pub fn f64(&mut self) -> f64 {
        (self.next() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
    }
}

/// One seed4 test vector input.
#[derive(Clone, Debug)]
pub struct SeedCase {
    pub world: u64,
    pub layer: u16,
    pub version: u32,
    pub stream: u32,
    pub words: Vec<u32>,
}

/// The 10^4 golden seed inputs: 8,000 cell keys, 1,500 object keys and 500
/// part keys, over 3 world seeds, varied layers, versions and streams.
pub fn golden_seed_cases() -> Vec<SeedCase> {
    use stw_procgen_core::{ObjectKey, PartKey};
    let worlds = [0u64, 0x4e50_3139_3931_2030, u64::MAX];
    let mut rng = Rng::new(0x601d_0004);
    let mut out = Vec::with_capacity(10_000);
    for n in 0..10_000u32 {
        let level = (rng.next() % 33) as u8;
        let cell = random_key(&mut rng, level);
        let world = worlds[(rng.next() % 3) as usize];
        let layer = (rng.next() % 40) as u16;
        let version = (rng.next() % 4) as u32;
        let stream = if rng.next() & 1 == 0 {
            (rng.next() % 8) as u32
        } else {
            rng.next() as u32
        };
        let words = if n < 8_000 {
            cell.words().to_vec()
        } else {
            let obj = ObjectKey {
                cell,
                layer: (rng.next() % 40) as u16,
                index: rng.next() as u32,
            };
            if n < 9_500 {
                obj.words().to_vec()
            } else {
                PartKey {
                    object: obj,
                    path: rng.next(),
                    surf_level: (rng.next() % 20) as u8,
                    u: rng.next() as u32,
                    v: rng.next() as u32,
                }
                .words()
                .to_vec()
            }
        };
        out.push(SeedCase {
            world,
            layer,
            version,
            stream,
            words,
        });
    }
    out
}

/// Parameters of the 10^7-key `procgen-golden` seed run.
pub const GOLDEN_WORLD: u64 = 0x4e50_3139_3931_2030; // "NP-1991 0" in ASCII, arbitrary
pub const GOLDEN_LAYER: u16 = 7;
pub const GOLDEN_VERSION: u32 = 1;
pub const GOLDEN_KEYS: usize = 10_000_000;

/// The 10^7 cell keys of the golden run (all levels, edges and corners included).
pub fn golden_cell_keys() -> Vec<CellKey> {
    let mut rng = Rng::new(0x601d_e1e7);
    (0..GOLDEN_KEYS)
        .map(|_| {
            let level = (rng.next() % 33) as u8;
            random_key(&mut rng, level)
        })
        .collect()
}

/// Sample point g of the noise parity runs (identical to test_noise.slang).
pub fn sample_point(g: u32) -> stw_procgen_core::noise::LatticePoint {
    let h = stw_procgen_core::pcg4d([g, 0x9e37_79b9, 0x7f4a_7c15, 0x51ed_270b]);
    stw_procgen_core::noise::LatticePoint {
        face: (h[0] % 6) as u8,
        i: h[1],
        j: h[2],
        sub: [
            (h[3] & 0xffff) as f32 / 65536.0,
            (h[3] >> 16) as f32 / 65536.0,
        ],
    }
}

/// Sample point g pushed onto face edges and corners (mode 2 of test_noise.slang).
pub fn sample_point_edge(g: u32) -> stw_procgen_core::noise::LatticePoint {
    let mut p = sample_point(g);
    let h = stw_procgen_core::pcg4d([g, 0x9e37_79b9, 0x7f4a_7c15, 0x51ed_270b]);
    let sh = (h[3] >> 8) & 31;
    p.i = h[1] >> sh;
    if h[3] & 1 != 0 {
        p.i = !p.i;
    }
    if h[3] & 2 != 0 {
        p.j = h[2] >> sh;
    }
    if h[3] & 6 == 6 {
        p.j = !p.j;
    }
    p
}

/// Sample point g of the 3D noise parity runs (identical to
/// test_noise3.slang): integer coordinates over the whole i32 range, sub-unit
/// offsets in 1/1024 steps from the fourth hash word.
pub fn sample_point3(g: u32) -> stw_procgen_core::noise3::LatticePoint3 {
    let h = stw_procgen_core::pcg4d([g, 0x3c6e_f372, 0xa54f_f53a, 0x510e_527f]);
    stw_procgen_core::noise3::LatticePoint3 {
        p: [h[0] as i32, h[1] as i32, h[2] as i32],
        sub: [0, 10, 20].map(|s| ((h[3] >> s) & 0x3ff) as f32 / 1024.0),
    }
}

/// FNV-1a 64 over a word stream (fixture digests).
pub fn fnv1a64(words: impl IntoIterator<Item = u32>) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for w in words {
        for b in w.to_le_bytes() {
            h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    h
}

/// Random key at `level`; 5 in 16 are pushed onto a face edge or corner.
pub fn random_key(rng: &mut Rng, level: u8) -> CellKey {
    let face = (rng.next() % 6) as u8;
    let n = 1u64 << level;
    let mut i = rng.next() % n;
    let mut j = rng.next() % n;
    match rng.next() % 16 {
        0 => i = 0,
        1 => i = n - 1,
        2 => j = 0,
        3 => j = n - 1,
        4 => {
            i = (rng.next() & 1) * (n - 1);
            j = (rng.next() & 1) * (n - 1);
        }
        _ => {}
    }
    CellKey::new(face, level, i as u32, j as u32)
}

/// CPU emulation of the shader's table-driven neighbour (u32 arithmetic only).
pub fn table_neighbor(k: &CellKey, d: Dir) -> (CellKey, u8) {
    let nmax: u32 = if k.level == 0 {
        0
    } else {
        u32::MAX >> (32 - k.level as u32)
    };
    let (i, j) = (k.i, k.j);
    let inside = match d {
        Dir::S => j > 0,
        Dir::E => i < nmax,
        Dir::N => j < nmax,
        Dir::W => i > 0,
    };
    if inside {
        let (ni, nj) = match d {
            Dir::S => (i, j - 1),
            Dir::E => (i + 1, j),
            Dir::N => (i, j + 1),
            Dir::W => (i - 1, j),
        };
        return (
            CellKey {
                face: k.face,
                level: k.level,
                i: ni,
                j: nj,
            },
            0,
        );
    }
    let e = neighbor_table()[k.face as usize][d as usize];
    let par = if matches!(d, Dir::E | Dir::W) { j } else { i };
    let par = if e >> 4 & 1 == 1 { nmax - par } else { par };
    let cross = if e >> 5 & 1 == 1 { nmax } else { 0 };
    let (ni, nj) = if e >> 3 & 1 == 1 {
        (cross, par)
    } else {
        (par, cross)
    };
    (
        CellKey {
            face: (e & 7) as u8,
            level: k.level,
            i: ni,
            j: nj,
        },
        (e >> 6 & 3) as u8,
    )
}
