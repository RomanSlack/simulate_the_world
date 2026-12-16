//! procgen-core-0004: seed derivation goldens (CPU). Any change that alters
//! a seed alters world content, so these fixtures fail on it. Re-record only
//! together with a generator_version bump: `STW_BLESS=1 cargo test --test seeds`.

mod common;
use common::*;
use stw_procgen_core::{CellKey, LayerSeed, WorldSeeds, rand01};

const GOLDEN_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/seed4_golden.txt"
);
const DIGEST_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/seed4_golden_digest.txt"
);

fn bless() -> bool {
    std::env::var("STW_BLESS").is_ok_and(|v| v == "1")
}

fn hex_words(w: &[u32]) -> String {
    w.iter()
        .map(|x| format!("{x:x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The fixture holds a digest of all 10^4 golden vectors (inputs and
/// outputs) plus every 10th vector written out, 1,000 lines (about 90 KB; all
/// 10^4 as text would be 885 KB, too large for a repo fixture). Any change to
/// any of the 10^4 seeds changes the digest.
fn render_golden() -> String {
    let mut lines = Vec::new();
    for c in golden_seed_cases() {
        let seed =
            LayerSeed::new(c.world, c.layer, c.version, c.words.len()).seed4(&c.words, c.stream);
        lines.push(format!(
            "{:x} {:x} {:x} {:x} {:x} {} : {} {:x}",
            c.world,
            c.layer,
            c.version,
            c.stream,
            c.words.len(),
            hex_words(&c.words),
            hex_words(&seed),
            rand01(seed[0]).to_bits()
        ));
    }
    let digest = fnv1a64(lines.iter().flat_map(|l| l.bytes().map(u32::from)));
    let mut s = format!(
        "# procgen-core seed4 golden vectors (procgen-core-0004).\n\
         # Inputs: tests/common/mod.rs golden_seed_cases() (10^4 vectors).\n\
         # digest = FNV-1a 64 over the bytes of all 10^4 vector lines, joined without newlines (format below; only every 10th is listed).\n\
         digest {digest:016x}\n\
         # Every 10th vector, hex: world layer version stream n_words words... : s0 s1 s2 s3 rand01(s0)_bits\n"
    );
    for l in lines.iter().step_by(10) {
        s.push_str(l);
        s.push('\n');
    }
    s
}

#[test]
fn golden_vectors_unchanged() {
    let now = render_golden();
    if bless() {
        std::fs::write(GOLDEN_PATH, &now).unwrap();
    }
    let committed =
        std::fs::read_to_string(GOLDEN_PATH).expect("fixture missing: run with STW_BLESS=1");
    let diff = now
        .lines()
        .zip(committed.lines())
        .filter(|(a, b)| a != b)
        .count();
    assert_eq!(now.lines().count(), 1_005);
    assert_eq!(
        diff, 0,
        "{diff} seed4 golden lines changed: world content would change"
    );
    assert_eq!(now, committed);
}

#[test]
fn golden_10m_digest_unchanged() {
    let ls = LayerSeed::new(GOLDEN_WORLD, GOLDEN_LAYER, GOLDEN_VERSION, 3);
    let keys = golden_cell_keys();
    let digest = fnv1a64(
        keys.iter()
            .enumerate()
            .flat_map(|(n, k)| ls.seed4_cell(k.words(), (n & 7) as u32)),
    );
    let line = format!("{digest:016x}\n");
    if bless() {
        std::fs::write(DIGEST_PATH, &line).unwrap();
    }
    let committed =
        std::fs::read_to_string(DIGEST_PATH).expect("fixture missing: run with STW_BLESS=1");
    println!(
        "procgen-golden seed4 digest over {} keys: {digest:016x}",
        keys.len()
    );
    assert_eq!(
        line, committed,
        "10^7-key seed digest changed: world content would change"
    );
}

#[test]
fn fast_paths_equal_generic() {
    let mut rng = Rng::new(17);
    for _ in 0..10_000 {
        let level = (rng.next() % 33) as u8;
        let k = random_key(&mut rng, level);
        let (world, layer, ver, stream) = (
            rng.next(),
            (rng.next() % 50) as u16,
            rng.next() as u32,
            rng.next() as u32,
        );
        let ls = LayerSeed::new(world, layer, ver, 3);
        assert_eq!(
            ls.seed4_cell(k.words(), stream),
            ls.seed4(&k.words(), stream)
        );
        let ws = WorldSeeds {
            world_seed: world,
            generator_version: vec![ver; 64],
            placement_version: vec![],
        };
        assert_eq!(
            ws.seed4(&k.words(), layer, stream),
            ls.seed4(&k.words(), stream)
        );
    }
}

#[test]
fn version_bump_changes_only_that_layer() {
    let base = WorldSeeds {
        world_seed: GOLDEN_WORLD,
        generator_version: vec![1; 16],
        placement_version: vec![1; 16],
    };
    let mut bumped = base.clone();
    bumped.generator_version[5] = 2;
    let mut rng = Rng::new(5);
    let (mut changed_5, mut changed_other) = (0, 0);
    for _ in 0..20_000 {
        let level = (rng.next() % 33) as u8;
        let k = random_key(&mut rng, level);
        for layer in 0..16u16 {
            let differs = base.seed4(&k.words(), layer, 0) != bumped.seed4(&k.words(), layer, 0);
            if layer == 5 {
                changed_5 += differs as u32;
            } else {
                changed_other += differs as u32;
            }
        }
    }
    assert_eq!(changed_5, 20_000);
    assert_eq!(changed_other, 0);
}

#[test]
fn neighbouring_cells_and_streams_do_not_collide() {
    // Injective by construction for one layer state; spot-check a dense block.
    let ls = LayerSeed::new(1, 2, 3, 3);
    let mut seen = std::collections::HashSet::new();
    for i in 0..256u32 {
        for j in 0..256u32 {
            for stream in 0..4u32 {
                assert!(seen.insert(ls.seed4_cell(CellKey::new(4, 20, i, j).words(), stream)));
            }
        }
    }
}

#[test]
fn rand01_is_exact_and_in_range() {
    assert_eq!(rand01(0), 0.0);
    assert_eq!(rand01(u32::MAX), 1.0 - 2f32.powi(-24));
    assert_eq!(rand01(0x8000_0000), 0.5);
}
