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

/// Random key at `level`; one in four is pushed onto a face edge or corner.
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
