# ADR 0006: Cell keys are a plain (face, level, i, j) with 32 levels on S2 geometry, not S2 cell ids

**Status:** Accepted (2026-12-10, claude-lead, under Roman's standing delegation; evidence: 0 topology mismatches vs S2 over all keys at levels 0 to 6 and 10^6 random keys at 7 to 30, CPU/GPU bit-identical seeds on 10^7 keys, noise and zero-mean targets met; see procgen-core README)
**Date:** 2026-12-10
**Affects:** `procgen-core` (owner), `planet-shape`, `core-coords`, `terrain`, `streaming`, `data-pipeline`, every generator layer; amends ADR 0002 point 3 (proposed below); coordinates with ADR 0007 (world-state events)

## Context

Every piece of terrain-attached content needs an integer address ([ARCHITECTURE.md section 4](../ARCHITECTURE.md), ADR 0002). ARCHITECTURE section 4 lists S2 cell ids as the candidate, section 11 question 3 defaults to "S2", and [research 03 section 5](../research/03-earth-data-salt-lake-valley.md) proposes S2 ids for the tile scheme. The four world-layer specs (`procgen-core`, `planet-shape`, `core-coords`, `terrain`, written 2026-12-10) instead assume a custom key with S2 geometry. That is cross-cutting, so it needs this ADR before code depends on it.

The numbers that force the choice (sources: [layers/procgen-core/README.md](../../layers/procgen-core/README.md), "What reality looks like"):

- **Depth.** Equal-area mean cell edge at level L is 9,220 km / 2^L (sqrt(4 pi R^2 / 6), R = 6,371.0 km). Level 30 = **8.6 mm**, level 31 = 4.3 mm, level 32 = 2.1 mm. Under the quadratic projection edges vary 1.805x across a face (level 32: 1.4 to 2.5 mm).
- **What B4 needs.** At 1920x1080 and 60 degrees vertical field of view (935 px per radian), S1's split rule needs a 4.3 mm cell at 1 m camera distance for a 4 px target: **level 31**. A 2 px target needs level 32. Capped at level 30, the finest terrain cell at 1 m is 8.6 mm x 935 = 8.0 px.
- **S2 cell ids stop at level 30.** The 64-bit id is 3 face bits, 2 x 30 Hilbert position bits and 1 sentinel bit. Level 32 needs 68 bits.
- **64-bit integers on the GPU are native-only.** `SHADER_INT64` is a native-only wgpu feature, never available on the web ([research 01 section 2](../research/01-language-and-gpu-stack.md), feature table). Shader code that must also serve a future web tier cannot use u64.
- **Generators need arithmetic, not ids.** Neighbours are i +- 1, noise lattice indices are I >> w, footprints are i << (32 - L). With Hilbert-interleaved ids each of those first decodes the id (a 30-step loop or a lookup table per call) and re-encodes the result.

## Decision

1. **Key.** `CellKey { face: u8 (0..=5), level: u8 (0..=32), i: u32, j: u32 }` with i, j < 2^level. Parent (face, L - 1, i >> 1, j >> 1); children (face, L + 1, 2i + di, 2j + dj).
2. **Finest unit** = one level-32 cell (2.1 mm mean). Terrain-attached vertices lie on the per-face finest-unit grid (face, I, J), I, J in [0, 2^32]. Coordinates equal to 2^32 exist only as (node key, local offset) pairs on the GPU (u64 on the CPU) and are canonicalized onto one owner face before hashing. Two cube corners, (-1, 1, -1) and (1, -1, 1), are (2^32, 0) or (0, 2^32) on all three of their faces, so no face holds them in u32: they canonicalize to reserved faces 6 and 7 with i = j = 0 (vertex canonicalization only; cell keys still use faces 0 to 5; found in procgen-core-0003).
3. **Geometry from S2, exactly.** Face numbering, face (u, v) axes and the (i, j) orientation follow S2 (`FaceUVtoXYZ` in `s2coords.h`), so that `to_s2_cell_id(key)` is exact for level <= 30 and S2 libraries are a test oracle. The st-to-uv projection (quadratic, S2's default) is `planet-shape`'s decision and is not fixed by this ADR.
4. **Packing.** GPU: three u32 words, `w0 = (face << 8) | level` (upper 16 bits reserved, zero), `w1 = i`, `w2 = j`. CPU maps: the struct, or a u128 (`face << 70 | level << 64 | i << 32 | j`).
5. **Cross-face neighbours** return the neighbour key plus a rotation (0 to 3 quarter turns) mapping this face's (i, j) axes onto the neighbour's. Corners have valence 3; there is no diagonal neighbour across a cube corner.
6. **Object and part keys** extend the cell key as in the `procgen-core` spec (`ObjectKey { cell, layer, index }`, `PartKey { object, path, surf_level, u, v }`). Content finer than 2 mm uses part keys, never a deeper cell level. **Every individual object is addressable**: a specific tree is `ObjectKey { cell: its placement cell at the layer's fixed placement level, layer, index: its candidate index in that cell }`. Placement levels are per-layer constants, never the render LOD, so this key is the same from every view, visit and machine, and bookmarks and world-state events (ADR 0007) can target it. A part of that tree (a limb, a leaf) is a `PartKey` under it.
7. **No 64-bit integers in shader code** for any key operation.

## Amendment to ADR 0002 (proposed with this ADR)

ADR 0002 point 3 currently reads: "Layers provide pure generators: `generate(parent_payload, key, seed, inputs) -> payload`." Proposed replacement:

> 3. Layers provide pure generators: `generate(key, seed, inputs, events, parent_payload: Option) -> payload`. `events` is the ordered list of world-state events for this key from the event log (ADR 0007), empty by default; the generator computes the base output and then applies the events with versioned deterministic simulations, so with no events the output is the pure base world. A generator whose output is closed-form in (key, data) **must** evaluate absolutely and must not read `parent_payload`. Generators that genuinely refine their parent (for example a simulation that subdivides a parent state) may read it and must document the dependency chain's latency. For absolute generators the consistency contract (point 4) holds by construction: data pyramids are area-weighted means of finer levels, and every procedural detail octave is zero-mean in expectation (`procgen-core` Noise).

Why: S1 generated every node absolutely from its key (no dependency chain) and met its budget; a parent-to-child chain costs one dispatch, or one frame of latency, per level, and at 1000 mph (447 m/s, 4.5 m per frame) the near field turns over several times a second. Absolute evaluation also lets any node be generated alone, which GPU-driven selection needs (`terrain-0003`). The cost is that consistency is no longer automatic by inheritance: S1's ridged octaves were not zero-mean and shifted level-1 nodes by +289 m (measured in the `procgen-core` spec), so the zero-mean rule and its bias test (`procgen-core-0006`) become mandatory.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| S2 cell ids, level cap 30 | Finest terrain cell 8.6 mm mean: 8.0 px at 1 m instead of the 4 px target, so B4 ground near the camera is visibly coarser than every other band. Every generator decodes Hilbert ids before doing arithmetic. 64-bit ids need `SHADER_INT64` (native only) |
| S2-style Hilbert ids extended to 128 bits (levels to 32 or beyond) | Fixes depth, keeps 1D Hilbert locality. Still no arithmetic without decoding (now a 32-step loop over a 128-bit value in u32 words), no library implements it so the "free oracle" argument is gone for levels 31 and 32, and nothing in the engine needs a 1D curve order at runtime |
| Custom (face, level, i, j) with Morton-interleaved packing | Morton packing gives Z-order locality with cheap bit tricks, but generators still want i and j separately. Can be added later as a derived sort key (`pack_u128` is not ordered by locality) without changing the key |
| **Custom (face, level, i, j), S2 geometry (chosen)** | Neighbours, parents, footprints and lattice indices are shifts and adds in u32. Exact S2 interop for level <= 30 through `to_s2_cell_id`. Cost: we write and test our own cross-face topology code (mitigated by exhaustive tests against an S2 implementation, `procgen-core-0003`) |

## Consequences

- `procgen-core` owns the key type, topology, packing and the face table; `planet-shape`, `core-coords` and `terrain` cite it. Research 03's tile levels convert as tile level = cell level - 9.
- The Python pipeline can keep using s2geometry or s2sphere for coverings at level <= 30, converting through `to_s2_cell_id`. Deeper levels need our own code.
- `pack_u128` order is (face, level, i, j) row-major, not spatially local. On-disk indexes that need locality derive a Hilbert (`to_s2_cell_id`) or Morton sort key from the key.
- Cross-face neighbour and canonicalization code becomes a correctness-critical shared component with its own oracle tests.
- Generators that read `parent_payload` must justify it (latency per level); absolute generators must pass the zero-mean bias test.
- **World-state events (ADR 0007, Proposed)** are keyed by these addresses: `CellKey` for regional changes (erosion over a cell range), `ObjectKey` for one object (grow this tree, break limb 17), `PartKey` for a part. Because keys are hierarchical and stable, an event attached to an object survives any change of render LOD, and a region event can be found from any descendant by walking `parent()`. The `events` argument in the amended signature is that ADR's "apply events" step; replay determinism rests on the same integer seeds (`seed4` over key words, with `generator_version` per layer) that this ADR's keys feed. Caches keyed by address must then also include the event-log prefix and simulation versions (ADR 0007 point 3).

## How we would know we were wrong

- A layer needs terrain-attached keys finer than level 32 (2 mm) and part keys cannot express it.
- A measured runtime cost of the custom key (for example cache or storage locality without a Hilbert order) exceeds the cost of decoding Hilbert ids.
- `to_s2_cell_id` cannot be kept exact (an S2 convention we copied turns out to differ), which would remove the oracle.
- A generator family cannot meet the consistency contract by absolute evaluation (zero-mean detail plus area-weighted pyramids) and needs parent inheritance at scale.
