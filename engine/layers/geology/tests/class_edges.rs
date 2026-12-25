//! The 38 m cells of the rock field must not show (rule 4, view-ridge 42cea664): run on the CPU
//! from the shipped text of `sample_level` in `shaders/rock.slang` over a page of made-up cells.

#[path = "../../../tools/slang_cpu.rs"]
mod slang_cpu;

use std::path::Path;
use std::sync::LazyLock;

use slang_cpu::{Shader, item};

const SIDE: u32 = 64;
/// Finest units per cell of level 18.
const CELL: u32 = 1 << 14;
/// `sample_level` places a point to 1/256 of a cell.
const TICK: u32 = CELL / 256;

static SHADER: LazyLock<Shader> = LazyLock::new(|| {
    let src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("shaders/rock.slang")).unwrap();
    let parts: String = ["uint hash3(uint a", "float value_noise(uint3 key", "struct Cell\n", "Cell sample_level(uint level"].iter().map(|h| item(&src, h)).collect();
    let body = format!(
        "static const uint NO_SLOT = 0xFFFFFFFFu;
        static const uint MASK_WORDS = 33u;
        struct Words {{ __subscript(uint i) -> uint {{ get {{ return asuint(a[i >> 2u][i & 3u]); }} }} }};
        struct None {{ __subscript(uint i) -> uint {{ get {{ return NO_SLOT; }} }} }};
        static Words rock_cells;
        static None rock_mask_base;
        uint rock_slot(uint level, uint face, int ci, int cj) {{ return ci < 0 || cj < 0 || ci > 63 || cj > 63 ? NO_SLOT : 0u; }}
        uint rock_word(uint level, uint face, int ci, int cj)
        {{
            uint s = rock_slot(level, face, ci, cj);
            return s == NO_SLOT ? NO_SLOT : rock_cells[(uint(cj) & 63u) * 64u + (uint(ci) & 63u)];
        }}
        {parts}
        void probe(uint i)
        {{
            uint4 at = asuint(a[1024u + i]);
            Cell c = sample_level(18u, 1u, at.xy);
            o[i] = float4(c.f, float(c.lith & 15u), (c.lith & 128u) != 0u ? 1.0 : 0.0, c.ok ? 1.0 : 0.0);
        }}"
    );
    Shader::new("rock_cells", &body, &[])
});

#[derive(Clone, Copy)]
struct Cell {
    f: u32,
    lith: u32,
    on_rock: bool,
}

/// Rock share, rock type and rest class at finest (i, j).
fn sample(cells: impl Fn(u32, u32) -> Cell, at: &[(u32, u32)]) -> Vec<(f32, u32, bool)> {
    let word = |k: u32| {
        let c = cells(k % SIDE, k / SIDE);
        f32::from_bits(c.f | 0xFFFF << 8 | (c.lith | (c.on_rock as u32) << 7) << 24)
    };
    let mut a: Vec<[f32; 4]> = (0..SIDE * SIDE / 4).map(|r| std::array::from_fn(|c| word(4 * r + c as u32))).collect();
    a.extend(at.iter().map(|&(i, j)| [f32::from_bits(i), f32::from_bits(j), 0.0, 0.0]));
    SHADER.run(at.len(), 1, &a).iter().map(|o| { assert_eq!(o[3], 1.0); (o[0], o[1] as u32, o[2] == 1.0) }).collect()
}

fn mess(i: u32, j: u32) -> u32 {
    let h = (i.wrapping_mul(0x9e37_79b9) ^ j.wrapping_mul(0x85eb_ca6b)).wrapping_mul(0xc2b2_ae35);
    h ^ h >> 15
}

/// Points along rows of the page, 60 cm apart, `cells` long from cell 2.
fn rows(n: u32, cells: u32) -> Vec<(u32, u32)> {
    (0..n).flat_map(|r| (0..cells * 64).map(move |k| (2 * CELL + k * 4 * TICK, 2 * CELL + r * (60 * CELL / n) + 77))).collect()
}

#[test]
fn the_rock_share_does_not_jump_at_a_cell_edge() {
    let (n, len) = (64, 40);
    let s = sample(|i, j| Cell { f: mess(i, j) & 255, lith: 2, on_rock: false }, &rows(n, len));
    let (mut edge, mut inside) = (0.0f32, 0.0f32);
    for row in s.chunks((len * 64) as usize) {
        for k in 1..row.len() {
            let d = (row[k].0 - row[k - 1].0).abs();
            if k % 64 == 0 { edge = edge.max(d) } else { inside = inside.max(d) }
        }
    }
    println!("largest step of f over 60 cm: at an edge {edge:.4}, inside a cell {inside:.4}");
    assert!(edge <= inside * 1.05 && inside < 0.04);
}

#[test]
fn a_class_border_strays_from_the_cell_edge() {
    // The class changes between cells 11 and 12 all along the page: where do the rows change?
    let (n, len) = (960, 20); // a row every 2.4 m
    // rock types 2 and 4: a vote that tips odd against even would leave this border straight
    for (name, pick, rock) in [("rest class", 0, 2), ("rock types 2 and 3", 1, 3), ("rock types 2 and 4", 1, 4)] {
        let s = sample(|i, _| Cell { f: 128, lith: if i < 12 { rock } else { 2 }, on_rock: pick == 0 && i < 12 }, &rows(n, len));
        let is = |c: &(f32, u32, bool)| if pick == 0 { c.2 } else { c.1 == rock };
        // metres from the cell edge, by the area the class takes in the row
        let off: Vec<f64> = s.chunks((len * 64) as usize).map(|r| (r.iter().filter(|c| is(c)).count() as f64 / 64.0 - 10.0) * 38.2).collect();
        let rms = (off.iter().map(|v| v * v).sum::<f64>() / off.len() as f64).sqrt();
        let (mut run, mut longest) = (0, 0);
        for v in &off {
            run = if v.abs() < 1.2 { run + 1 } else { 0 };
            longest = longest.max(run);
        }
        let straight = longest as f64 * 60.0 * 38.2 / n as f64;
        println!("{name}: strays {rms:.1} m rms, longest piece within 1.2 m of the edge {straight:.1} m");
        assert!(rms > 2.0, "{name}: the border strays by {rms} m only");
        assert!(straight < 20.0, "{name}: {straight} m of the border run along a cell edge");
    }
}

#[test]
fn a_scatter_of_classes_shows_no_squares() {
    // Cells of either class at random: the share of all changes that fall on a cell edge.
    let (n, len) = (256, 40);
    let s = sample(|i, j| Cell { f: 128, lith: 2 + (mess(j, i) >> 3 & 1), on_rock: mess(i, j) >> 5 & 1 == 1 }, &rows(n, len));
    for (name, is) in [("rest class", (|c| c.2) as fn(&(f32, u32, bool)) -> bool), ("rock type", |c| c.1 == 3)] {
        let (mut all, mut on_edge) = (0, 0);
        for row in s.chunks((len * 64) as usize) {
            for k in 1..row.len() {
                if is(&row[k]) != is(&row[k - 1]) {
                    all += 1;
                    on_edge += !(2..=63).contains(&(k % 64)) as usize; // within 0.6 m
                }
            }
        }
        let share = on_edge as f64 / all as f64;
        println!("{name}: {all} changes, {:.1} % within 0.6 m of a cell edge", 100.0 * share);
        assert!(all > 500 && share < 0.15, "{name}: {on_edge} of {all} changes lie on a cell edge");
    }
}
