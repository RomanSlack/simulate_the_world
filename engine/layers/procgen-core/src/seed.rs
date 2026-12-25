//! Seed derivation (spec: Seeds). 32-bit multiply, add, xor and shift only,
//! so Rust and the shader give bit-identical results.
//!
//! `seed4(words, layer, stream)`:
//!
//! ```text
//! s = pcg4d([world_lo, world_hi, generator_version[layer], layer | len(words) << 16])
//! for each 4-word chunk c of [words..., stream] (zero padded):  s = pcg4d(s ^ c)
//! return pcg4d(s)                      // finalization round
//! ```
//!
//! The first line depends only on (world, layer, version, key length), so it
//! is precomputed once per layer ([`LayerSeed`]); a `CellKey` seed is then two
//! `pcg4d` (3 key words + stream fill exactly one chunk, plus finalization).
//! The finalization round is required: with one round, seeds of cell keys
//! walked in Morton order fail PractRand by 256 MB (measured 2026-12-10,
//! experiments.jsonl); with it they pass to 4 GB. `pcg4d` is a
//! permutation of (Z/2^32)^4, so for a fixed layer state the map from
//! (CellKey, stream) to seed is injective: distinct cells never share a seed.

/// Jarzynski and Olano, "Hash Functions for GPU Rendering", JCGT 9(3) 2020,
/// `pcg4d` listing: an LCG step per lane, two rounds of cross-lane
/// multiply-adds around one xorshift.
///
/// Called on bare cell numbers (without [`LayerSeed`]) its lowest 3 bits, and those of
/// `pcg3d`, still repeat from cell to cell: use the high bits, never `& 3` or `% n`
/// (`tests/hash_quality.rs`).
#[inline]
pub fn pcg4d(v: [u32; 4]) -> [u32; 4] {
    let mut v = v.map(|x| x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[3]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v[3] = v[3].wrapping_add(v[1].wrapping_mul(v[2]));
    v = v.map(|x| x ^ (x >> 16));
    v[0] = v[0].wrapping_add(v[1].wrapping_mul(v[3]));
    v[1] = v[1].wrapping_add(v[2].wrapping_mul(v[0]));
    v[2] = v[2].wrapping_add(v[0].wrapping_mul(v[1]));
    v[3] = v[3].wrapping_add(v[1].wrapping_mul(v[2]));
    v
}

/// Per-world seed context: the world seed (one per world build, ADR 0004),
/// the generator version of every layer and its placement version, indexed
/// by layer id.
///
/// * `generator_version`: bump on any change to a layer's output (shape,
///   appearance); that changes only its generator seeds.
/// * `placement_version`: drives only object placement (which candidate
///   exists where, [`crate::placement`]). Kept separate so generators can
///   evolve without moving any object or orphaning the world-state events and
///   bookmarks that target `ObjectKey`s (ADR 0006 point 6, ADR 0007). Bumping
///   it is a breaking change that needs an event-log migration.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorldSeeds {
    pub world_seed: u64,
    pub generator_version: Vec<u32>,
    pub placement_version: Vec<u32>,
}

/// Domain bit in the last word of a layer seed's initial state: set for
/// placement seeds, so they never equal a generator seed of the same layer,
/// key and stream even when the two versions are equal.
pub const PLACEMENT_DOMAIN: u32 = 1 << 31;

/// Precomputed absorbing state for one (world, layer, version, key length).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerSeed {
    pub state: [u32; 4],
    pub n_words: u32,
}

impl LayerSeed {
    pub fn new(world_seed: u64, layer: u16, version: u32, n_words: usize) -> LayerSeed {
        Self::with_domain(world_seed, layer, version, n_words, 0)
    }

    /// Placement seed state for `ObjectKey`s (5 words) of `layer` at its
    /// `placement_version` (see [`WorldSeeds`]).
    pub fn placement(world_seed: u64, layer: u16, placement_version: u32) -> LayerSeed {
        Self::with_domain(world_seed, layer, placement_version, 5, PLACEMENT_DOMAIN)
    }

    fn with_domain(
        world_seed: u64,
        layer: u16,
        version: u32,
        n_words: usize,
        domain: u32,
    ) -> LayerSeed {
        assert!(n_words < 1 << 15, "key too long");
        let state = pcg4d([
            world_seed as u32,
            (world_seed >> 32) as u32,
            version,
            layer as u32 | (n_words as u32) << 16 | domain,
        ]);
        LayerSeed {
            state,
            n_words: n_words as u32,
        }
    }

    /// Seed for `words` (length must equal `n_words`) and `stream`.
    pub fn seed4(&self, words: &[u32], stream: u32) -> [u32; 4] {
        assert_eq!(
            words.len() as u32,
            self.n_words,
            "key length differs from the layer seed's"
        );
        let mut s = self.state;
        let total = words.len() + 1;
        let mut k = 0;
        while k < total {
            let mut c = [0u32; 4];
            for (lane, slot) in c.iter_mut().enumerate() {
                let idx = k + lane;
                *slot = if idx < words.len() {
                    words[idx]
                } else if idx == words.len() {
                    stream
                } else {
                    0
                };
            }
            s = pcg4d([s[0] ^ c[0], s[1] ^ c[1], s[2] ^ c[2], s[3] ^ c[3]]);
            k += 4;
        }
        pcg4d(s)
    }

    /// Fast path for cell keys (3 words): absorb one chunk, finalize.
    #[inline]
    pub fn seed4_cell(&self, w: [u32; 3], stream: u32) -> [u32; 4] {
        debug_assert_eq!(self.n_words, 3);
        let s = self.state;
        pcg4d(pcg4d([
            s[0] ^ w[0],
            s[1] ^ w[1],
            s[2] ^ w[2],
            s[3] ^ stream,
        ]))
    }
}

impl WorldSeeds {
    pub fn version(&self, layer: u16) -> u32 {
        self.generator_version
            .get(layer as usize)
            .copied()
            .unwrap_or(0)
    }

    pub fn layer(&self, layer: u16, n_words: usize) -> LayerSeed {
        LayerSeed::new(self.world_seed, layer, self.version(layer), n_words)
    }

    pub fn placement_version(&self, layer: u16) -> u32 {
        self.placement_version
            .get(layer as usize)
            .copied()
            .unwrap_or(0)
    }

    /// Placement seed state of a layer (independent of `generator_version`).
    pub fn placement(&self, layer: u16) -> LayerSeed {
        LayerSeed::placement(self.world_seed, layer, self.placement_version(layer))
    }

    /// Four u32 of seed for a key (its hash words), a layer and a stream.
    pub fn seed4(&self, key_words: &[u32], layer: u16, stream: u32) -> [u32; 4] {
        self.layer(layer, key_words.len()).seed4(key_words, stream)
    }
}

/// Uniform in [0, 1) with 24 bits: `(s >> 8) * 2^-24`, exact in f32 on every device.
#[inline]
pub fn rand01(s: u32) -> f32 {
    (s >> 8) as f32 * (1.0 / 16_777_216.0)
}
