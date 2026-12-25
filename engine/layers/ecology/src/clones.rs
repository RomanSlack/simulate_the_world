//! Quaking aspen clones (proposed ADR 0113): which genet owns a point, and whether it carries
//! a closed grove. Integers only, so every distance and every machine agrees; the GPU twin is
//! `shaders/clones.slang`.
//!
//! One genet is a set of ramets from one root system: about even aged, with one phenology
//! (Barnes 1975, "Phenotypic variation of trembling aspen in western North America", Forest
//! Science 21:319-328, separates neighbouring clones by leaf-out, autumn colour and bark).
//! Wasatch clones are mostly 0.02 to 1.5 ha. Here a power diagram of jittered level-17 cells
//! (about 70 m), warped by two octaves of lattice noise, divides aspen communities.

use stw_procgen_core::pcg4d;

/// Lattice of the clone centres.
pub const CLONE_LEVEL: u8 = 17;
/// Clones that hold a grove, of 256. The rest are glades.
pub const GROVE_Q8: u32 = 200;
const SALT: u32 = 0x4153_504e;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clone {
    /// Traits: bits 0..8 phenology, 8..16 autumn hue, 16..24 stand age, 24..32 stem density.
    pub traits: u32,
    /// The clone holds a closed grove here.
    pub grove: bool,
}

fn hash(face: u32, i: u32, j: u32, stream: u32) -> [u32; 4] {
    pcg4d([face | stream << 8, i, j, SALT])
}

/// Lattice noise 0..=1023 with cells of `2^shift` steps.
fn noise(face: u32, x: u32, y: u32, shift: u32, stream: u32) -> i32 {
    let (ci, cj) = (x >> shift, y >> shift);
    let (fx, fy) = ((x >> (shift - 6)) & 63, (y >> (shift - 6)) & 63);
    let v = |a: u32, b: u32| hash(face, ci + a, cj + b, stream)[0] & 1023;
    ((v(0, 0) * (64 - fx) * (64 - fy) + v(1, 0) * fx * (64 - fy) + v(0, 1) * (64 - fx) * fy + v(1, 1) * fx * fy) >> 12) as i32
}

/// The clone at a finest-lattice point.
pub fn clone_at(face: u32, i: u32, j: u32) -> Clone {
    // 16 lattice steps: about 3.4 cm; a clone cell is 2048 of them.
    let (px, py) = (i >> 4, j >> 4);
    let warp = |s: u32| ((noise(face, px, py, 9, s) - 512) * 5 >> 3) + ((noise(face, px, py, 7, s + 1) - 512) >> 2);
    let (x, y) = (px as i32 + warp(1), py as i32 + warp(3));
    let (ci, cj) = (x >> 11, y >> 11);
    let mut best = i32::MAX;
    let mut own = [0u32; 4];
    for dj in -1..=1 {
        for di in -1..=1 {
            let (a, b) = (ci + di, cj + dj);
            let h = hash(face, a as u32, b as u32, 0);
            let (dx, dy) = ((a << 11) + (h[0] & 2047) as i32 - x, (b << 11) + (h[0] >> 11 & 2047) as i32 - y);
            // Vigorous clones take ground from their neighbours.
            let d = dx * dx + dy * dy - ((h[1] & 1023) * 900) as i32;
            if d < best {
                best = d;
                own = h;
            }
        }
    }
    Clone { traits: own[2], grove: own[3] >> 24 < GROVE_Q8 }
}

/// Is an aspen community with `share` (0..=255) of the ground drawn as aspen at this point?
/// Clones end within a stem or two, so the blended ecotone becomes a crisp wandering edge.
pub fn aspen_edge(face: u32, i: u32, j: u32, share: u32) -> bool {
    let (x, y) = (i >> 4, j >> 4);
    let n = (noise(face, x, y, 10, 5) + noise(face, x, y, 8, 6)) >> 4; // 0..=127
    share as i32 >= 64 + n
}

/// Day-of-year offset of a clone's phenology, about -9 to 9.
pub fn phenology_days(traits: u32) -> f32 {
    ((traits & 255) as f32 / 255.0 - 0.5) * 18.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groves_cover_their_share_and_keep_one_trait_word() {
        let (mut groves, mut traits) = (0, std::collections::BTreeSet::new());
        // 1.4 km square at 7 m.
        for y in 0..200u32 {
            for x in 0..200u32 {
                let c = clone_at(4, 1_000_000_000 + x * 3300, 2_000_000_000 + y * 3300);
                groves += c.grove as u32;
                traits.insert(c.traits);
            }
        }
        let share = groves as f64 / 40000.0;
        assert!((share - GROVE_Q8 as f64 / 256.0).abs() < 0.08, "grove share {share}");
        assert!((200..500).contains(&traits.len()), "{} clones", traits.len());
    }
}
