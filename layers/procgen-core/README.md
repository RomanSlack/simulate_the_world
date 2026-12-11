# Layer: Procedural core (`procgen-core`)

**Maturity:** M1 (Specced)
**Bands:** all (B0-B6)
**Depends on:** none at runtime. Shares one constant table (cube face numbering and axes, S2 convention) with `planet-shape`.
**Depended on by:** every generator layer (`planet-shape`, `terrain`, `terrain-micro`, `soil`, `ecology`, `grass`, `shrubs`, `trees-conifer`, `flowers`, `micro-plant`, `clouds`, `wind`), `streaming` (keys), `core-coords` (camera cell), `bench` (determinism hash)

## Purpose

`procgen-core` owns the **identity and randomness of everything**: the integer address keys of the refinement tree (`CellKey`, `ObjectKey`, `PartKey`), their integer topology (parent, children, neighbours across cube-face edges, packing), seed derivation, integer-lattice noise, and refinement-stable placement. Its promise: the same inputs give the same output on every machine, on every visit, on CPU or GPU.

It is **not** responsible for: where a key is in space (`planet-shape` maps keys to the ellipsoid, `core-coords` handles positions and precision), what a generator does with its randomness (each layer), caching payloads (`streaming`), or the statistical targets of any particular phenomenon (the owning layer measures those and feeds them in as parameter tables).

The ROADMAP (Phase 1) puts "address keys, seeded hashing, determinism hash" here; this spec follows it. The section **Addressing (normative)** below is the shared definition that `core-coords`, `planet-shape` and `terrain` cite.

## What reality looks like

For a library, "reality" is the range of things that need an address and the statistics its primitives must be able to reproduce.

- **Range of scales.** 10^7 m (whole Earth) to 10^-5 m (stomata are 20 to 50 µm): 12 decades, about 40 binary levels ([ARCHITECTURE.md §1](../../docs/ARCHITECTURE.md), [research 02](../../docs/research/02-multiscale-rendering.md)).
- **Cube-sphere cell sizes.** The equal-area mean cell edge at level L is 9,220 km / 2^L (sqrt(4 pi R^2 / 6) with R = 6,371.0 km; computed). Level 24 = 0.55 m (the 0.5 m UGRC lidar, [research 03 §1b](../../docs/research/03-earth-data-salt-lake-valley.md)), level 30 = 8.6 mm, level 32 = 2.1 mm, level 40 = 8.4 µm. Under the S2 quadratic projection cell edges vary by a factor of 1.805 across a face (level 32: 1.4 to 2.5 mm; computed at 512 x 512 cells per face).
- **How deep terrain keys must go.** At 1920x1080 with a 60 degree vertical field of view (935 px per radian), S1's split rule (cell size / distance x 935 > target px, `select()` in `spikes/s1-live-geometry/src/main.rs`) needs a 4.3 mm cell at 1 m camera distance for a 4 px target: level 31. A 2 px target needs level 32. Below that, content is object-attached (ARCHITECTURE §3 and §4).
- **How many objects.** Earth has about 1.49 x 10^8 km^2 of land (standard figure, about 29% of the surface). At an assumed order of 10^3 grass blades per m^2 (UNVERIFIED order of magnitude; `grass` will replace it), that is about 10^17 blades, more than 2^56. Object identity therefore has to be hierarchical (cell + local index); a flat global counter or a 32-bit id cannot work. Keys are unique by construction; seeds are hashes and may collide, which is harmless as long as keys do not.
- **Determinism in shipped systems.** Horizon Zero Dawn's GPU placement is "deterministic and locally stable" with 500+ asset types at about 250 µs GPU on average ([research 02 §4](../../docs/research/02-multiscale-rendering.md)). Float-seeded randomness breaks across platforms and with origin shifts (same source). WGSL does not guarantee fused multiply-add behaviour or transcendental rounding across vendors, so only integer paths are bit-reproducible (same source, marked UNVERIFIED there).
- **Hash quality.** Jarzynski and Olano, "Hash Functions for GPU Rendering", JCGT 9(3), 2020, measured GPU hashes for speed against statistical quality (TestU01); their summary recommends the `pcg3d`/`pcg4d` family for multi-dimensional integer input (re-check the ranking before relying on it). S1's hash is a lowbias32-style finalizer (constants 0x7feb352d, 0x846ca68b, from Wellons' "hash prospector") applied to a multiply-xor combination of (x, y, octave); the combination step was never quality-tested.
- **Measured: S1's noise statistics.** On a NumPy replica of S1's noise function (2 x 10^6 samples per octave, same integer lattice and hash), plain gradient octaves have |mean| at most 0.003 of amplitude for octaves 3 and up (octave 2: -0.035, only 4 x 4 lattice cells exist at that octave in S1's root), E|n| = 0.23 to 0.25, range -1.0 to +1.0. S1's ridged transform `0.55 - |n|` (octaves 2 to 7) has a mean of **0.30 to 0.32 of its amplitude**. Because S1 adds octave o only at levels >= o - 2, the level-1 nodes gain octave 3 (amplitude 900 m) and with it a **+289 m mean height shift**; octaves 4, 5, 6 add +135, +68, +34 m at levels 2, 3, 4. That is a direct violation of the consistency contract (children must aggregate to the parent), hidden in S1 because those levels are only ever seen far away.
- **Natural roughness.** Topography is roughly self-affine over a wide band, so per-octave amplitudes follow approximately a power law. No measured slope exists in our research notes yet; `terrain-0007` measures it on Wasatch lidar. The library must therefore take arbitrary per-octave amplitude tables, not a fixed "persistence".

## Representation per scale band

The library is the same in every band. What changes is which key the generators hash and which lattice they evaluate. Level ranges are for the 4 px terrain target (computed above; see `terrain` for the table).

| Band | Keys used | Lattices | Handoff to next band |
|---|---|---|---|
| B0 | `CellKey` levels about 8 to 13 | Face integer lattice (I, J) in finest units, octave wavelengths powers of two | Same key type at finer levels; nothing changes |
| B1 | `CellKey` levels about 13 to 18 | Same | Same |
| B2 | `CellKey` levels about 18 to 21; tree placement at that layer's fixed placement level | Same, plus jittered placement grids | Trees placed at their fixed level get `ObjectKey`s; far views thin them by per-instance hash, never re-place them |
| B3 | `CellKey` levels about 21 to 24; `ObjectKey` for trees and rocks | Same | Grass and shrub placement grids become active at their fixed levels |
| B4 | `CellKey` levels about 24 to 32 (finest unit); `ObjectKey` for blades and shrubs | Same | Hero promotion: the approached blade keeps its `ObjectKey`; B5 lattices hang off it as `PartKey` |
| B5 | `PartKey` = `ObjectKey` + part path + object-surface (u, v) lattice | Object-local integer (u, v) lattices | Epidermal cells use the same (u, v) lattice at deeper surface levels |
| B6 | `PartKey` at deeper surface levels | Same | Terminal band |

## Addressing (normative)

1. **`CellKey { face: u8 (0..=5), level: u8 (0..=32), i: u32, j: u32 }`**, with i, j < 2^level. Parent: (face, L-1, i >> 1, j >> 1). Children: (face, L+1, 2i + di, 2j + dj). "Level" always means the cell level of the key. Note that [research 03 §5](../../docs/research/03-earth-data-salt-lake-valley.md) counts levels of 512-sample tiles: tile level = cell level - 9 (its "level 15, 0.6 m" is cell level 24 here).
2. **Finest unit = one level-32 cell** (2.1 mm mean, 1.4 to 2.5 mm across a face, 2.0 mm at Twin Peaks; computed). Every vertex a terrain-attached generator emits lies on the face's finest-unit grid (face, I, J). This is S1's "finest unit" idea (S1 used 1/64 m on a flat 131 km root, `generate.wgsl` header) scaled to the planet. Vertices on a face's far edge have I or J = 2^32, which does not fit in u32: such coordinates are legal only as (node key, local offset) pairs and are canonicalized onto the neighbouring face (cross-face table below) before anything is hashed. S1 simply wrapped at its root edge ("wrap is fine for a spike"), which on a cube is wrong.
3. **Why 32 levels.** B4 needs level 31 at the 4 px target and level 32 at 2 px (computed above). Finer than 2 mm, ARCHITECTURE already moves content into object frames (B5 and B6), so terrain-attached keys never need to go deeper. If a later layer (for example `soil` grains) wants terrain-attached content finer than 2 mm, it should use `PartKey`s on a soil patch object, or raise this through an ADR.
4. **Packing.** GPU: three u32 words: `w0 = (face << 8) | level` (upper bits reserved, zero), `w1 = i`, `w2 = j`. CPU hash maps: the same struct, or a u128 (face 3 bits, level 6 bits, i 32 bits, j 32 bits, rest zero).
5. **Cross-face topology.** Face numbering, face axes and (i, j) orientation follow S2 exactly. Neighbour lookups across a face edge return the neighbour key plus a rotation (0 to 3 quarter turns) that maps this face's (i, j) axes onto the neighbour's. Cube corners have valence 3; neighbour queries at corners return the two edge neighbours, and the diagonal "neighbour" does not exist.
6. **`ObjectKey { cell: CellKey, layer: u16, index: u32 }`.** `cell` is the cell at the **layer's fixed placement level** that generated the instance, `index` its position in that cell's candidate list. Placement levels are constants per layer and class, never the current render LOD.
7. **`PartKey { object: ObjectKey, path: u64, surf_level: u8, u: u32, v: u32 }`.** `path` packs sub-part indices (branch, leaf, blade segment); its bit layout belongs to the owning layer. (u, v) is an integer lattice on the part's parametric surface (research 02 §5: blade u along length, v across).

### S2 cell ids: recommendation

**Adopt S2's geometry conventions, not S2 CellIds.** Concretely: S2 face numbering, face axes, (i, j) orientation, and the quadratic st-to-uv projection (the projection itself is `planet-shape`'s decision). The engine key is the plain `CellKey` above.

Reasons:
- **Depth.** S2 CellIds stop at level 30, a mean cell of 8.6 mm (computed). B4 terrain needs level 31 at the 4 px target and 32 at 2 px.
- **GPU arithmetic.** Generators need (face, i, j) arithmetic: neighbours are additions, noise lattice indices are shifts. S2 interleaves i and j along a Hilbert curve; converting back costs a lookup table or a loop on every call, and the 64-bit id needs `SHADER_INT64`, which wgpu exposes only natively, never on the web ([research 01 §2](../../docs/research/01-language-and-gpu-stack.md)).
- **What we keep from S2.** Exact interoperability. With identical face, axis and (i, j) conventions, `to_s2_cell_id(key)` is exact for level <= 30, so the Python pipeline can use s2geometry or s2sphere for coverings and as a test oracle for our topology code.
- **Cost.** We write and maintain our own topology code (cross-face neighbours, canonicalization). Mitigation: exhaustive tests against an S2 implementation for levels <= 30 (`procgen-core-0003`).

This **disagrees with** ARCHITECTURE §4 ("candidate: S2 cell ids"), §11 question 3 (default "S2"), and research 03 §5 and open question 3. It is cross-cutting, so it needs an ADR (`procgen-core-0002`). If the owner prefers S2 ids anyway, the minimum change is to raise the cap: S2 ids cannot express level 31 or 32.

## Seeds (normative)

- `seed4(key, layer_id, stream) = H(words(key), layer_id, generator_version[layer_id], world_seed_lo, world_seed_hi, stream)` returns four u32. H is a `pcg4d`-style permutation over 32-bit words: multiply, add, xor, shift only, so Rust and the shader language give bit-identical results.
- `world_seed` is a u64 per world build (one per `NP-1991-2020` build id, ADR 0004). `generator_version` is a u32 per layer, bumped on any change to output; per [research 02 risk 4](../../docs/research/02-multiscale-rendering.md), a generator change is a world change, and the bench's determinism goldens are re-recorded in the same PR.
- **Forbidden:** seeds from float positions (ARCHITECTURE §4), `fract(sin(x))`, permutation tables or any hash that needs uploaded state, wall-clock or frame-count inputs.
- **Two classes of output.**
  - *Discrete decisions* (does an instance exist, which species, how many leaves, which part topology): pure functions of integer keys and seeds. Bit-identical on every device.
  - *Continuous fields* (height, colour, wetness): may evaluate f32 math on integer-exact lattice coordinates (the S1 scheme). They are not bit-identical across vendors, so they carry a tolerance: GPU f32 vs CPU f64 within 1e-6 of the field's amplitude. Because the field is continuous, a lattice cell boundary flipping between vendors changes the value by only that tolerance.
  - A discrete decision that thresholds a continuous float field can flip between devices. Allowed inputs for such thresholds: integer data from the pipeline, or fields quantized on an agreed integer grid. See Open questions.

## Noise (normative sketch)

- Octave o has a wavelength of 2^w_o finest units. Lattice index = I >> w_o (exact). The in-cell fraction (I & mask) / 2^w_o is exact in f32 when w_o <= 24; for longer wavelengths use the top 24 bits of the remainder (relative error 6e-8 of one wavelength). S1's root was 2^23 units, so it never met this case.
- Band limit: an octave is included at a node only if its wavelength is at least 2 vertex spacings (S1's rule `o <= level + 2`), and the last included octave is weighted by a continuous morph factor in [0, 1] driven by the same screen-space quantity that drives geometry morphing. S1 used a hard cutoff, which pops.
- Every detail octave must be **zero-mean in expectation** (|mean| <= 0.01 of amplitude over 10^6 samples). Non-linear transforms (ridged, billow, terraced) subtract their measured expectation. S1's ridged octaves fail this by 0.30 of amplitude (measured above).
- Analytic derivatives are returned with every value, for normals without finite differences (iq "morenoise", research 02 §4).
- Gradient vectors are defined in face-local axes. Across a face edge, lattice points are canonicalized to one owner face and their gradients rotated by the cross-face rotation, so both sides see the same lattice values (C0) and as close to C1 as the projection allows. **Unproven** (`procgen-core-0007`).
- Projection anisotropy: under the quadratic projection a face-lattice cell is not square on the ground. At Twin Peaks a level-24 cell is 0.51 m x 0.53 m with its axes 75.4 degrees apart (computed), and cell size varies 1.805x across a face. Noise wavelengths in metres vary accordingly and are sheared near face edges. Accepted for M2; measured by an isotropy metric before M4.
- Time-varying noise uses integer `SimTime` ticks from `core-coords` as an extra lattice dimension.

## Placement (normative sketch)

- Jittered grid at a fixed placement level per layer and class: each placement cell has 2^k candidates whose offsets are integers in finest units (exact, no float), drawn from `seed4(cell, layer, stream)`.
- Candidate n survives if `rand01(seed(n)) < density x cell_area / candidates`, where density comes from data or other layers' fields at the cell (see the float-threshold caveat).
- Coarser views show the survivors with the smallest hash first and fade the rest in by hash order (research 02 §4). Instances never move and never change identity when the view refines.

## Inputs

Constants only: `world_seed`, the `generator_version` table, the face orientation table (shared with `planet-shape`), and per-layer octave and placement tables passed in by callers. No runtime data, no other layer's outputs.

## Outputs (contract)

A Rust crate `stw-procgen-core` and a shader module (Slang or WGSL, depending on spike S2) with identical semantics:

```text
// keys
struct CellKey { face: u8, level: u8, i: u32, j: u32 }
fn parent(k) -> CellKey
fn child(k, q: 0..4) -> CellKey
fn neighbor(k, dir: N|E|S|W) -> (CellKey, rot: u8)        // crosses face edges
fn footprint(k) -> (face, I0: u64, J0: u64, size: u64)     // in finest units (u64 on CPU)
fn canonicalize(face, I: u64, J: u64) -> (face, I: u32, J: u32, rot)  // edge and corner owner
fn pack_gpu(k) -> [u32; 3]
fn pack_u128(k) -> u128
fn to_s2_cell_id(k) -> Option<u64>                          // CPU only, level <= 30, test oracle
struct ObjectKey { cell: CellKey, layer: u16, index: u32 }
struct PartKey  { object: ObjectKey, path: u64, surf_level: u8, u: u32, v: u32 }

// seeds
fn seed4(key_words: &[u32], layer: u16, stream: u32) -> [u32; 4]  // reads world_seed and generator_version from a WorldSeeds context
fn rand01(s: u32) -> f32                                    // (s >> 8) * 2^-24, exact

// noise
struct OctaveSpec { w: u32, amp: f32, transform: Plain | RidgedZeroMean | ... }
fn gnoise(p: LatticePoint, w: u32, layer: u16, stream: u32) -> (value: f32, d_dI: f32, d_dJ: f32)
fn fbm(p: LatticePoint, table: &[OctaveSpec], vertex_spacing_w: u32, morph: f32, layer, stream) -> (f32, f32, f32)
// LatticePoint = (face, I: u32, J: u32, edge_flags, sub: vec2<f32> in finest units)

// placement
fn candidates(cell: CellKey, layer: u16, log2_count: u32) -> impl Iterator<(index: u32, dI: u32, dJ: u32)>
fn survives(object_seed: u32, density_times_area_over_count: f32) -> bool

// determinism
fn determinism_hash(bytes) -> u64                           // CPU; used by the bench hygiene gate
```

Guarantees a dependent layer may rely on:
1. Integer outputs (keys, seeds, `rand01`, candidate offsets, survivals on integer inputs) are bit-identical across CPU (x86-64, aarch64) and GPU (Vulkan on the reference NVIDIA driver, and llvmpipe).
2. Continuous outputs agree with the CPU f64 reference within 1e-6 of amplitude.
3. No global state, no tables in memory, nothing to upload.
4. Every function is total over valid keys, including face edges and corners (no panics, no undefined shifts).

## Budgets

- **GPU time:** no pass of its own. The cost is charged to the calling layer's pass. Reference throughput target, for other layers' planning: at least 5 x 10^9 gradient-octave evaluations per second on the RTX 4070 SUPER. S1 implies at most 8.8 x 10^9/s (190 new clusters x 121 samples x at most 23 octaves in 0.06 ms); it is an upper bound because many nodes summed fewer octaves. To be measured (`procgen-core-0005`).
- **VRAM:** 0 MB (hash-only design, no tables).
- **CPU:** negligible of its own; used inside other layers' jobs.
- **Disk:** 0.

This fits the ARCHITECTURE §6 frame plan, which has no `procgen-core` line.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `procgen-core/hash_cpu_gpu_mismatch` (correctness test) | `procgen-golden` (new, isolated: 10^7 keys over all faces, levels 0 to 32, edges, corners) | 0 mismatches | not measured |
| `procgen-core/noise_cpu_gpu_max_err` (numerical accuracy) | `procgen-golden` | <= 1e-6 x amplitude | not measured |
| `procgen-core/octave_mean_bias` (statistical test) | `procgen-golden`, 10^6 samples per octave and transform | <= 0.01 x amplitude | S1 ridged: 0.30 to 0.32 (replica, measured 2026-12-10) |
| `procgen-core/face_seam_jump` (geometric test) | `procgen-cube-edges` (new: all 12 edges, 8 corners) | value jump 0 (bit-identical shared lattice values); normal kink <= 1 degree | not measured (S1: one flat root) |
| `procgen-core/placement_moves` (stability test) | `procgen-placement-zoom` (new: zoom from B2 to B4 over a fixed patch) | 0 instances change position or id | not measured |
| `dive/determinism_hash` (hygiene gate) | `dive-orbit-to-grass` vs `dive-grass-to-orbit` | identical per node | not measured |
| `procgen-core/noise_gevals_per_s` (perf reference) | microbench | >= 5 x 10^9 | <= 8.8 x 10^9 implied by S1 |

## Reference material for evaluation

- Jarzynski and Olano 2020, "Hash Functions for GPU Rendering", JCGT 9(3).
- Wellons, "Prospecting for Hash Functions" (hash prospector, lowbias32).
- iq: band-limiting, noise derivatives, filtering (links in research 02 §4).
- Horizon Zero Dawn GPU placement, GDC 2017 (research 02 §4).
- S2 Geometry: `s2coords.h` (projections, face axes), cell id definition. Used as a test oracle only.
- Statistical test suites (PractRand, TestU01) for seed streams.

## Open questions

1. **S2 ids vs custom key** (see the recommendation). Contradicts ARCHITECTURE §4, §11 question 3 and research 03. Needs an ADR.
2. **Generator signature.** ARCHITECTURE §4 and ADR 0002 define `generate(parent_payload, key, seed, inputs)`, which suggests each node is generated from its parent's payload. S1 generated every node by **absolute evaluation** (data plus octaves directly from the key), with no dependency chain; at 1000 mph a chain would cost one dispatch (or one frame of latency) per level. Proposal: `parent_payload` becomes optional, and generators whose output is closed-form in (key, data) must not read it. The consistency contract then holds by construction of the octave sum (zero-mean detail) instead of by inheritance. Needs an amendment to ADR 0002.
3. **Discrete decisions on float fields.** Thresholding a float field (slope > 35 degrees means talus) can flip between GPU vendors at the boundary. Options: quantize inputs on an agreed integer grid, or accept rare flips and count them in the bench. Undecided.
4. **Lattice anisotropy** (1.805x size range, 14.6 degree shear at Twin Peaks). Accept, or correct per cell with the local metric from `planet-shape`? Measure first.
5. **Seed width.** 128 bits per `seed4` call is generous; 32-bit seeds collide about once per 2^16 objects in a cell family, which matters only for visible repetition. Decide per use.
6. **Shader language** (Slang vs WGSL, spike S2). The golden vectors must pass in whichever is chosen, and in the CPU crate.

## What remains unproven

S1 tested one flat 131 km root with 20 levels. Not tested anywhere yet: the 32-level planet key, cross-face edges and corners, `pcg4d` seed derivation, CPU/GPU bit-identity of the hash, zero-mean transforms, wavelengths longer than 2^24 finest units, morph-weighted octaves, placement stability, object and part keys, and throughput with real data reads mixed in.

## Log

- 2026-12-10: Spec written, M0 to M1 (claude-agent-specs-a). Measured S1's ridged-octave bias (0.30 to 0.32 of amplitude, +289 m mean shift at level 1) on a NumPy replica. Follow-up tasks `procgen-core-0002` to `0008`.
