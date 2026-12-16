//! Streams seed4 output for cell keys walked in Morton order, as raw
//! little-endian u32 on stdout, for statistical test suites:
//!
//! ```sh
//! cargo run --release -p stw-procgen-core --example seed_stream -- [level] [face] [words] \
//!   | RNG_test stdin32 -tlmax 4GB
//! ```
//!
//! `words` = 4 writes all four seed words per key (default); 1 writes only
//! seed[0] (what most generators consume). Stops when stdout closes.

use std::io::Write;
use stw_procgen_core::{CellKey, LayerSeed};

fn compact1by1(mut x: u64) -> u32 {
    x &= 0x5555_5555_5555_5555;
    x = (x | (x >> 1)) & 0x3333_3333_3333_3333;
    x = (x | (x >> 2)) & 0x0f0f_0f0f_0f0f_0f0f;
    x = (x | (x >> 4)) & 0x00ff_00ff_00ff_00ff;
    x = (x | (x >> 8)) & 0x0000_ffff_0000_ffff;
    x = (x | (x >> 16)) & 0x0000_0000_ffff_ffff;
    x as u32
}

fn main() {
    let args: Vec<u64> = std::env::args()
        .skip(1)
        .map(|a| a.parse().expect("integer argument"))
        .collect();
    let level = *args.first().unwrap_or(&16) as u8;
    let face = *args.get(1).unwrap_or(&4) as u8;
    let words = *args.get(2).unwrap_or(&4) as usize;
    let ls = LayerSeed::new(0x4e50_3139_3931_2030, 7, 1, 3);
    let cells = 1u64 << (2 * level as u32);
    let mut out = std::io::BufWriter::with_capacity(1 << 20, std::io::stdout().lock());
    let mut buf = Vec::with_capacity(16 * 4096);
    let mut m = 0u64;
    loop {
        buf.clear();
        for _ in 0..4096 {
            let k = CellKey::new(
                face,
                level,
                compact1by1(m % cells),
                compact1by1((m % cells) >> 1),
            );
            let s = ls.seed4_cell(k.words(), (m / cells) as u32);
            for w in &s[..words] {
                buf.extend_from_slice(&w.to_le_bytes());
            }
            m += 1;
        }
        if out.write_all(&buf).is_err() {
            return;
        }
    }
}
