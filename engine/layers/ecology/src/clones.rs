//! Quaking aspen clones (proposed ADR 0113): which genet owns a point, and whether it carries
//! a closed grove. Integers only, so every distance and every machine agrees; the GPU twin is
//! `shaders/clones.slang`.
//!
//! One genet is a set of ramets from one root system: about even aged, with one phenology
//! (Barnes 1975, "Phenotypic variation of trembling aspen in western North America", Forest
//! Science 21:319-328, separates neighbouring clones by leaf-out, autumn colour and bark).
//! The clone size, about 0.5 ha, is a choice and not fitted. A power diagram of jittered level-17 cells
//! (about 70 m), warped by two octaves of lattice noise, divides aspen communities.

use stw_procgen_core::pcg4d;

/// Lattice of the clone centres.
pub const CLONE_LEVEL: u8 = 17;
/// Clones that hold a grove, of 256. The rest are glades.
pub const GROVE_Q8: u32 = 200;
const SALT: u32 = 0x4153_504e;

/// Whether aspen groves, canyon maples and birches are planted (`STW_ASPEN=1`). Off by default
/// (train F3): beyond the near groves the crowns read as floating plates on white stilts, too
/// large, too bright in shade, and stand on bare rock.
pub fn groves_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("STW_ASPEN").is_ok_and(|v| v == "1"))
}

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
    let warp = |s: u32| (((noise(face, px, py, 9, s) - 512) * 5) >> 3) + ((noise(face, px, py, 7, s + 1) - 512) >> 2);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `clones.slang` as it is written, on the CPU: its text is also C++.
    #[test]
    fn the_gpu_twin_finds_the_same_clones() {
        use std::{fmt::Write, process::Command};
        let base = std::env::temp_dir().join(format!("stw-clones-{}", std::process::id()));
        let cpp = base.with_extension("cpp");
        let head = "#include <cstdio>\n#include <cstdint>\ntypedef uint32_t uint;\n\
            struct uint2 { uint x, y; uint2(uint a, uint b) : x(a), y(b) {} };\n\
            struct uint4 { uint x, y, z, w; uint4(uint a, uint b, uint c, uint d) : x(a), y(b), z(c), w(d) {} };\n\
            uint4 pcg4d(uint4 v) {\n\
            v.x = v.x * 1664525u + 1013904223u; v.y = v.y * 1664525u + 1013904223u;\n\
            v.z = v.z * 1664525u + 1013904223u; v.w = v.w * 1664525u + 1013904223u;\n\
            v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;\n\
            v.x ^= v.x >> 16; v.y ^= v.y >> 16; v.z ^= v.z >> 16; v.w ^= v.w >> 16;\n\
            v.x += v.y * v.w; v.y += v.z * v.x; v.z += v.x * v.y; v.w += v.y * v.z;\n\
            return v; }\n";
        let main = "int main() { for (uint k = 0; k < 20000u; k++) {\n\
            uint i = 1000000000u + k * 7919u, j = 2000000000u + k * 104729u;\n\
            uint2 c = clone_at(4u, i, j);\n\
            printf(\"%u %u %d\\n\", c.x, c.y, int(aspen_edge(4u, i, j, k & 255u))); } }\n";
        std::fs::write(&cpp, format!("{head}{}{main}", include_str!("../shaders/clones.slang"))).unwrap();
        let Ok(built) = Command::new("c++").arg(&cpp).arg("-o").arg(&base).output() else {
            eprintln!("skipped: no c++ on this machine");
            return;
        };
        assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
        let gpu = String::from_utf8(Command::new(&base).output().unwrap().stdout).unwrap();
        std::fs::remove_file(&cpp).ok();
        std::fs::remove_file(&base).ok();
        let mut cpu = String::new();
        for k in 0..20000u32 {
            let (i, j) = (1_000_000_000 + k * 7919, 2_000_000_000 + k * 104_729);
            let c = clone_at(4, i, j);
            writeln!(cpu, "{} {} {}", c.traits, c.grove as u32, aspen_edge(4, i, j, k & 255) as u32).unwrap();
        }
        assert!(gpu == cpu, "clones.slang and clones.rs disagree");
    }

    /// The search looks at 3 x 3 cells. A clone that reaches farther would be cut along a straight
    /// lattice line, so a wider search must find the same clone.
    #[test]
    fn no_clone_is_cut_by_the_search_window() {
        let (mut wrong, mut n) = (0, 0);
        for y in 0..500u32 {
            for x in 0..500u32 {
                let (i, j) = (1_000_000_000 + x * 3301, 2_000_000_000 + y * 3307);
                let (px, py) = (i >> 4, j >> 4);
                let warp = |s: u32| (((noise(4, px, py, 9, s) - 512) * 5) >> 3) + ((noise(4, px, py, 7, s + 1) - 512) >> 2);
                let (wx, wy) = ((px as i32 + warp(1)) as i64, (py as i32 + warp(3)) as i64);
                let wide = (-3..=3)
                    .flat_map(|dj| (-3..=3).map(move |di| ((wx >> 11) + di, (wy >> 11) + dj)))
                    .map(|(a, b)| {
                        let h = hash(4, a as u32, b as u32, 0);
                        let (dx, dy) = ((a << 11) + (h[0] & 2047) as i64 - wx, (b << 11) + (h[0] >> 11 & 2047) as i64 - wy);
                        (dx * dx + dy * dy - ((h[1] & 1023) * 900) as i64, h[2])
                    })
                    .min()
                    .unwrap();
                n += 1;
                wrong += (wide.1 != clone_at(4, i, j).traits) as u32;
            }
        }
        assert!(wrong * 1000 <= n, "{wrong} of {n} points belong to a clone outside the window");
    }

    /// Both sides of the blended ecotone agree with the blend at its ends, and more aspen in the
    /// blend never takes aspen away.
    #[test]
    fn the_edge_follows_the_blend() {
        for k in 0..20_000u32 {
            let (i, j) = (1_000_000_000 + k * 7919, 2_000_000_000 + k * 104_729);
            let first = (0..=255).find(|&s| aspen_edge(4, i, j, s)).expect("full aspen is aspen");
            assert!((64..=191).contains(&first) && aspen_edge(4, i, j, 255) && !aspen_edge(4, i, j, 0));
            assert!((first..=255).step_by(9).all(|s| aspen_edge(4, i, j, s)));
        }
    }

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
