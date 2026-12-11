# Layer: Coordinates, precision, floating origin, time (`core-coords`)

**Maturity:** M1 (Specced)
**Bands:** all (B0-B6)
**Depends on:** `procgen-core` (the `CellKey` type, used opaquely for the camera cell). Uses `planet-shape`'s mapping functions through their published contract for the GPU-driven path.
**Depended on by:** every layer that places or draws anything, plus `flight-camera`, `celestial`, `bench`

## Purpose

`core-coords` answers **where** and **when**. It owns the world frame (f64 Earth-centred, Earth-fixed), local anchors and nested frames, the single blessed path from f64 positions to f32 GPU positions, the precision guarantee every rendered position must meet, the reversed-Z depth and near-plane policy, and simulation time.

It is **not** responsible for: the ellipsoid, geoid and cube-sphere projection math (`planet-shape`), key topology and hashing (`procgen-core`), the flight model and speed policy (`flight-camera`), sun and moon positions or Earth orientation (`celestial`), or transforming source datums (`data-pipeline`, with PROJ).

## What reality looks like

- **The planet.** WGS84: a = 6,378,137 m, 1/f = 298.257223563, b = 6,356,752.314 m. Earth rotates at 7.292115 x 10^-5 rad/s (WGS84 defining constant), so a point at Twin Peaks (40.6 N) moves at 353 m/s in an inertial frame (465 m/s at the equator; computed). Our world frame is Earth-fixed and rotating; the sun moves in it (`celestial`).
- **The range.** 10^7 m (orbit) to 10^-5 m (stomata 20 to 50 µm): 12 decades ([research 02](../../docs/research/02-multiscale-rendering.md)).
- **Number formats against that range.** f32 spacing at Earth radius (6.4 x 10^6 m): 0.5 m. f64 spacing there: 0.93 nm ([research 02](../../docs/research/02-multiscale-rendering.md)). f32 spacing of an absolute height: 0.12 mm at 1,300 m (valley floor), 0.24 mm at 3,453 m (Broads Fork Twin Peaks, [research 03 §2](../../docs/research/03-earth-data-salt-lake-valley.md)), 0.98 mm at 8,848 m (computed). The finest terrain cell is about 2 mm (`procgen-core` addressing), so an f32 absolute height at Twin Peaks quantizes slope by 0.24 / 2.0 = +-0.11, about +-6.5 degrees of normal noise (computed). Absolute heights in f32 are therefore not acceptable at the finest levels.
- **The screen.** 1920x1080 with a 60 degree vertical field of view: 935 px per radian at the centre, one pixel = 1.07 mrad (computed). A precision target of 0.01 px is 1/100 of a pixel.
- **Motion.** 1000 mph = 447 m/s = 4.47 m per 10 ms frame ([ARCHITECTURE §1](../../docs/ARCHITECTURE.md)).
- **Time spans.** A session can last days; the `time-slider` wants the Lake Bonneville highstand at about 18,000 years ago ([research 03 §6](../../docs/research/03-earth-data-salt-lake-valley.md)). An i64 count of microseconds covers +-292,271 years (computed). f32 seconds since session start degrade to 7.8 ms spacing after 1 day and 0.25 s after 30 days (computed), which is why the GPU never sees absolute time.
- **Datums are not static.** NAD83(2011) and ITRF differ by roughly 1 to 1.5 m in Utah ([research 03 §5](../../docs/research/03-earth-data-salt-lake-valley.md), UNVERIFIED), and plates move centimetres per year, so the world frame must name a realization and an epoch.
- **Measured (spike S0).** f64 CPU positions with anchor-relative f32 on the GPU: worst on-screen error 3.4 x 10^-4 to 6.0 x 10^-4 px over 13 decades, 10^7 m to 10^-5 m. Naive absolute f32: 0.6 px at 1 km, 8.5 px at 100 m, 1,050 px at 1 m. Reversed-Z with a near plane at 5% of height showed no z-fighting ([spikes/s0-first-light/README.md](../../spikes/s0-first-light/README.md)).

## Representation per scale band

| Band | Representation | Source | Handoff to next band |
|---|---|---|---|
| B0 (10,000 to 200 km) | Camera in f64 ECEF. Every node has an anchor (f64 ECEF origin plus local ENU basis). The GPU receives `anchor - camera` as f32 (S0 scheme). Near plane = 5% of distance to the surface, upper clamp 50 m. | Analytic | None needed: same scheme at every level |
| B1 (200 to 10 km) | Same | Analytic | Same |
| B2 (10 to 1 km) | Same, plus the **GPU-driven path**: when node selection runs on the GPU, the camera is uploaded as a camera cell (`CellKey`) plus an f32 offset, and node offsets come from integer key differences (see Precision model, point 3) | Analytic | Same |
| B3 (1 km to 100 m) | Same | Analytic | Same |
| B4 (100 to 1 m) | Same. Terrain node anchors go down to level 29 (1.7 cm nodes of 8 x 8 cells). Heights are carried relative to a per-node reference height. Near plane down to 5 cm. | Analytic | **Hero frame:** when an object (grass blade) becomes the nearest surface, an anchor attached to its `ObjectKey` takes over as the reference for that object's geometry. Its origin is an ordinary f64 ECEF point, so nothing jumps: the object was already drawn relative to its own anchor. |
| B5 (1 m to 1 mm) | Object frame: f32 coordinates relative to the blade's anchor; f32 spacing at 1 m from the origin is about 60 nm ([research 01 §6](../../docs/research/01-language-and-gpu-stack.md)) | Analytic | Nested part frame, re-centred on the leaf patch under the camera |
| B6 (1 mm to 10 µm) | Nested part frame; at 1 mm from its origin f32 spacing is about 0.1 nm | Analytic | Terminal band |

## Precision model (normative)

1. **World state** is f64 ECEF metres in a single frame: ITRF2020 at epoch 2020.0 (proposed; WGS84 differs by centimetres). `data-pipeline` transforms every source into it.
2. **Anchors.** Everything the GPU draws has an anchor: an f64 ECEF origin plus an orientation. Vertex data is stored relative to the anchor in f32. The one blessed f64-to-f32 crossing is `rel(anchor, camera) = (anchor.origin - camera.pos) as f32`, computed in f64 first. This is exactly what S0 measured.
3. **GPU-driven selection.** S1's CPU quadtree selection costs 10 to 14 ms per frame and must move to the GPU (`terrain-0003`). Then the CPU never sees most nodes and cannot compute their `rel()`. The camera is therefore also uploaded as a **camera cell**: the `CellKey` at reference level **Lc = 30** (about 8 mm) containing the camera's nadir, the camera's offset from that cell's centre vertex (`in_cell`, f32 metres) and that anchor's ENU basis (`cell_basis`), plus **one camera anchor per cube face** (`planet-shape`'s `CameraFacesGpu`): `rel_offset` works from integer offsets (dI, dJ) on one face, so a node on face 2 cannot be offset from an anchor on face 4. Face f's anchor is the finest vertex of face f nearest the nadir (own face: the camera cell's centre; other faces: the nadir projected onto face f's plane and clamped to the face, so on or next to the shared edge), all six in the camera cell's basis, each with the camera's offset from it computed in f64 on the CPU. The GPU then places any vertex (face, I, J) from integers alone: `camera_rel = rel_offset(anchor[face], I - I0, J - J0, sub, h_rel) - in_cell[face]`, then `cell_clip`. Integer differences are exact (wrapping u32 arithmetic, valid while |dI|, |dJ| < 2^31 finest units, about 4,600 km at mid-face; the GPU culls nodes beyond that, and faces more than about 78 degrees from the nadir are marked invalid, both far beyond the horizon below about 1,000 km altitude). **At a face edge** nothing special happens: the camera cell moves to the other face in the frame the nadir crosses (S2's `face_of`), every anchor is rebuilt from the camera position each frame (no state), and vertices on either face are placed from their own face's anchor. **Why Lc = 30, not 16 (measured, `core-coords-0004`):** the error is a few f32 roundings of the offset from the anchor, about 5e-7 x (|in_cell| + |vertex offset|) / distance x 935 px. With Lc = 16 (140 m cells) the anchor can be 70 m from the nadir, which is fine at 100 m height (7.7e-4 px) but fails below about 3 m (0.011 px at 1 m, 0.22 px at 0.1 m). With Lc >= 24 every case down to 0.1 m is under 1.1e-3 px; Lc = 30 keeps |in_cell| within 6 mm of the camera height, so the scheme holds down to about 1 cm, the bottom of B4, at no cost (the key is the same three u32 at any level). **Measured in GPU-driven mode:** worst 8.7e-4 px over 1.13 G vertices of the 447 m/s flight across the face 4 / face 2 edge, face-edge seams 6.6e-4 px; corner of faces 2, 3, 4 at 0.1 m: 9.6e-4 px.
4. **Heights are relative.** No GPU code adds a small height detail to a large absolute height in f32. Heights are carried as (height - node reference height), where the reference is an f64 value on the CPU or an exact data-page offset on the GPU (see `terrain`).
5. **Nested frames** for B5 and B6 (ARCHITECTURE §5). A frame is entered when its object is the nearest surface; it is just another anchor, so entry is invisible.
6. **Depth.** Reversed-Z, `Depth32Float`, infinite far plane, `CompareFunction::Greater`, no fragment depth writes (research 01 §6). `near = clamp(0.05 x d_nearest, 1e-7 m, 50 m)`, where `d_nearest` is the distance to the nearest surface published by `flight-camera` (terrain height at B0 to B4, the hero object at B5 and B6). S0 used 5% of height with no clamp; S1 clamped to [10^-4 m, 50 m].
7. **Time.** `SimTime` is an i64 count of microseconds since J2000.0 TT. Fixed-step simulations advance in integer ticks (10 ms = 10,000 ticks), so replays are exact. The GPU receives `t_rel`, f32 seconds since a time anchor that is rebased every 2^11 s = 34 min 8 s (`REBASE_US`; then `t_rel` < 2048 s and its f32 spacing is at most 2^-13 s = 0.122 ms; rebasing only every hour would give 2^-12 s = 0.244 ms, just over the 0.24 ms this point used to promise), plus per-phenomenon phases reduced exactly on the CPU (`(ticks mod period) / period`, or `(ticks den mod num) / num` for a period of num/den microseconds). A rebase restarts `t_rel` at 0, so GPU code may use `t_rel` only for differences within a frame and never for periodic motion. **Bit-identical replay holds for CPU state and for integer GPU state only:** f32 GPU state differs on the RTX 4070 SUPER (FMA contraction that Slang's `precise` does not prevent through naga, and subnormal flush; `core-coords-0006`). This differs from research 01 §6, which keeps f64 seconds on the CPU: f64 is fine for display, but integer ticks are exact under accumulation, and determinism needs exactness.

## Inputs

- Camera pose from `flight-camera`: f64 ECEF position and an f64 orientation quaternion; field of view; viewport.
- `d_nearest` from `flight-camera` (which queries `terrain` or the hero object).
- From `planet-shape`: key-to-ECEF anchors, ENU bases, and the GPU relative-offset function.
- From `procgen-core`: `CellKey`.

## Outputs (contract)

Rust crate `stw-core-coords` plus a shader module:

```text
type Ecef = DVec3                                   // metres, ITRF2020 @ 2020.0
struct Anchor { origin: DVec3, basis: DMat3, owner: AnchorOwner }   // owner: CellKey | ObjectKey | PartKey | Free
struct CameraState { pos: DVec3, rot: DQuat, fov_y: f64, viewport: UVec2, near: f64, cell: CellKey /*level Lc*/, in_cell: DVec3 }
fn rel(anchor: &Anchor, cam: &CameraState) -> Vec3  // the only f64 -> f32 crossing for positions
fn near_plane(d_nearest: f64) -> f64
fn view_proj_rte(cam) -> Mat4                        // rotation + reversed-Z infinite projection, no translation, f32

// GPU uniform, one per view
struct CameraGpu {
  view_proj: mat4x4<f32>,     // no translation
  cell: vec3<u32>,            // packed CellKey of the camera cell (procgen-core packing)
  in_cell: vec3<f32>,         // camera offset from the camera cell's anchor, metres, in that anchor's basis
  cell_basis: mat3x3<f32>,    // anchor basis of the camera cell
  t_rel: f32, frame: u32, near: f32, px_per_rad: f32,
}

struct SimTime(i64)                                   // microseconds since J2000.0 TT
fn SimTime::as_jd_tt(self) -> f64
fn SimTime::phase(self, period_us: i64) -> f32        // exact reduction, then cast
fn SimTime::phase_rational(self, num: i64, den: i64) -> f32   // period = num / den µs, exact in i128
fn SimTime::as_jd_tt_split(self) -> (f64, f64)       // (JD of the noon, day fraction), each exact
struct TimeAnchor { origin: SimTime }                 // t_rel(now) -> f32, update(now) -> bool (rebased)
const REBASE_US: i64 = 2_048_000_000
const FIXED_STEP_US: i64 = 10_000

// test utility other layers must use for every new position path
fn precision::truth_rel(anchor: &Anchor, local_f64: DVec3, cam: &CameraState) -> DVec3   // camera-relative f64 truth
fn precision::check(path: &str, truth_cam_rel: &[DVec3], test_clip: &[Vec4], cam: &CameraState) -> PxError  // max, p99 px
struct gpu::GpuClipProbe                              // runs shader rte_clip, reads clip positions back from an Rgba32Float target
fn precision::emulate_clip(cam: &CameraGpu, a: &AnchorRte, local: Vec3) -> Vec4         // CPU f32 emulation, for comparison

// shader module (Slang, shaders/core_coords.slang)
struct AnchorRte { rel: vec4<f32>, basis: [vec4<f32>; 3] }        // CPU-driven path, one per anchor
fn rte_clip(cam: CameraGpu, a: AnchorRte, local: vec3<f32>) -> vec4<f32>
fn cell_clip(cam: CameraGpu, p_cell: vec3<f32>) -> vec4<f32>     // GPU-driven path: camera-relative position in cell_basis
```

**Implemented (`core-coords-0002`, `0005`):** `depth::DepthPairProbe` and the depth constants (`Depth32Float`, `Greater`, clear 0), `Ecef`, `Anchor`, `AnchorOwner` (only `Cell(packed key)` and `Free` until `stw-procgen-core` publishes `ObjectKey` and `PartKey`), `CameraState`, `rel`, `near_plane`, `view_proj_rte`, `CameraGpu`, `AnchorRte`, `precision`, `gpu::GpuClipProbe`, Slang module `rte_clip`. **Implemented (`core-coords-0006`):** `time::{SimTime, TimeAnchor, FIXED_STEP_US, REBASE_US}`, `time::determinism` (replay probe) and `gpu::time_determinism_gpu`; `gpu::headless_device_with(fallback)` selects llvmpipe. `headless_device` and `load_spirv` are now public so `planet-shape` probes share them. **Implemented (`core-coords-0004`):** Slang `cell_clip`; `CameraState.cell`, `in_cell` and `CameraGpu.cell_basis` are filled each frame by `stw_planet_shape::camera::CameraCell::new(pos, CAMERA_CELL_LEVEL, h_ref).apply(&mut cam)` (with `CameraCell::basis` passed to `CameraGpu::new`), and the per-face anchors go to the GPU as `CameraFacesGpu` (`planet-shape` contract). Bench scene: `coords-lateral-447` in GPU-driven mode, `examples/coords-cell-path.rs` with shader `shaders/cell_path_probe.slang` (GPU quadtree selection and vertex placement, compute). Contract changes from the M1 sketch, with reasons:
- `precision::check` takes **camera-relative** f64 truth and the **clip positions the path produced** (`Vec4`), not absolute ECEF truth and f32 inputs. Absolute f64 ECEF is itself quantized to 0.93 nm at Earth radius, which is 0.05 px at 10 µm camera distance, so it cannot serve as truth at B5 and B6; and taking clip output lets the checker score the GPU's own arithmetic (read back by `GpuClipProbe`) instead of an emulation.
- `CameraState.cell` is a packed `[u32; 3]` set by the caller: `core-coords` cannot call `planet-shape`'s `normal_to_key` because `planet-shape` depends on `core-coords`. `flight-camera` (which depends on both) fills it.
- The camera cell alone is not enough at face edges: `CameraGpu` keeps one cell and `in_cell` (the camera's own face), and a second per-view uniform, `planet-shape`'s `CameraFacesGpu` (768 bytes), carries one anchor and `in_cell` per cube face. It lives in `planet-shape` because its records are `AnchorGpu` (`planet-shape` depends on this crate, not the reverse).
- The uniform passes matrices as explicit `float4` columns, so the memory layout equals WGSL `mat4x4`/`mat3x3` regardless of Slang's matrix-layout flags.

**Guarantee:** every position rasterized through this contract lands within **0.01 px** of its f64 truth (1920x1080, 60 degree field of view) at every scale, for every resident node, during lateral flight at up to 447 m/s.

## Budgets

- **GPU time:** no pass of its own. The few ALU operations per vertex for relative positioning are charged to the drawing layer (planned under 0.05 ms in `terrain`'s budget).
- **CPU:** at most 0.1 ms per frame p99 (camera update, near plane, uniforms). Per-node `rel()` in the CPU-driven path is charged to the node's layer; in the GPU-driven path it is zero.
- **VRAM:** at most 1 MB (camera uniforms; node anchors live in the owning layer's node records).
- **Disk:** 0.

This fits the ARCHITECTURE §6 frame plan, which has no `core-coords` line.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `core-coords/precision_px_max` (numerical accuracy) | `coords-decades` (S0 path made a bench scene: 10^7 m to 10^-5 m) | <= 0.01 px | **7.4 x 10^-4 px** (GPU readback from a render target, 241 frames, one anchor with ENU basis, RTX 4070 SUPER, driver 580.178.04; 2026-12-10, `core-coords-0002`) |
| `core-coords/precision_px_max_lateral` (numerical accuracy) | `coords-lateral-447` (new: 60 s at 447 m/s and 100 m above ground, crossing at least 10^4 node anchors) and `dive-orbit-to-grass` | <= 0.01 px, including shared vertices of neighbouring nodes with different anchors | **4.1e-4 px** (`coords-lateral-447`, CPU-driven path: worst vertex vs f64 truth 3.5e-4 px, frame p99 1.4e-4 px; same vertex from two anchors 4.1e-4 px, 3.2e-4 px across the cube face 4 / face 2 edge; every 10th frame of the 60 s flight, 600 frames, 978 M vertices, 1.21 M distinct anchors, 20,100 per frame; RTX 4070 SUPER GPU readback; 2026-12-10, `core-coords-0003`). **GPU-driven camera-cell path (`core-coords-0004`, Lc = 30): 8.7e-4 px** (worst vertex vs f64 truth; frame p99 4.3e-4 px; same vertex from the face 4 and face 2 anchors 6.6e-4 px; GPU selects its own clusters, 600 frames, 1.13 G vertices, 1.32 M distinct clusters, about 23,400 per frame). `dive-orbit-to-grass` not yet |
| `core-coords/zfight_rel_sep` (numerical accuracy) | `coords-depth-pairs` (pairs of parallel surfaces at relative separations 10^-3 to 10^-8 of distance, at every decade 10^7 m to 10^-5 m, both draw orders) | separation of 10^-5 x distance resolved at every decade | **3 x 10^-7** (worst decade; 1 x 10^-7 at 8 of 13 decades; 1e-5 resolved everywhere; 1920x1080, view perpendicular to the surfaces; 2026-12-10, `core-coords-0005`) |
| `core-coords/time_phase_err` (numerical accuracy) | unit bench `coords-time`: 10^5 times each around J2000 + 30 days and +-18,000 years, 8 periods from 0.01 s to 1 tropical year (2 of them non-integer microseconds); 10^6-step replay | phase error <= 10^-6 cycles; replay hash identical | **3.0e-8 cycles** (one f32 rounding); f64 seconds would give 1.2e-5 at 18,000 years and accumulated f64 time 7.4e-2 after 30 days. Replay hash identical across two runs, a second process, debug and release, and llvmpipe (golden `0xed83f2ab`); **RTX 4070 SUPER differs in the f32 words** (integer words identical). `t_rel` <= 2047.99 s, spacing 0.122 ms |
| `perf/core_coords_cpu_ms` | all Dive paths | <= 0.1 ms p99 | not measured |

## Reference material for evaluation

- Unreal Engine 5 Large World Coordinates documentation (camera-relative rendering, failure modes), link in research 02 §8.
- OpenSpace dynamic scene graph (Axelsson et al. 2017) and Fu and Hanson power-scaled coordinates (2007), research 02 §7.
- Nathan Reed, "Depth Precision Visualized" (NVIDIA developer blog, 2015) for reversed-Z float depth behaviour.
- IERS Conventions for time scales (TT, UT1) when `celestial` converts `SimTime`.

## Open questions

1. **GPU-driven selection vs S0's CPU anchors.** S0 proved per-anchor offsets computed on the CPU. S1 showed that CPU selection is far over budget, and a GPU-selected node has no CPU-computed offset. The camera-cell scheme above resolves this on paper only. Nothing in ARCHITECTURE §5 or §6 mentions the conflict: §6 still draws "CPU: refinement tree traversal" as the first step of the frame.
2. ~~Reference level Lc for the camera cell, and how the camera cell changes at a cube-face edge.~~ Answered by `core-coords-0004`: Lc = 30, one anchor per face (Precision model point 3).
3. **World frame realization** (ITRF2020 at 2020.0) needs agreement with `data-pipeline`; research 03 says "WGS84 (realized as ITRF2014/ITRF2020)" without choosing.
4. **Time format:** integer microsecond ticks (this spec) vs f64 seconds (research 01 §6).
5. **Who publishes `d_nearest`** at B4 and B5, when the nearest surface is a grass blade rather than terrain. Proposed: `flight-camera` aggregates queries.
6. **Rotating frame.** A camera hovering in ECEF co-rotates with Earth. Correct for The Dive; inertial flight (orbits) would need a frame switch later.

## What remains unproven

**Now measured (`core-coords-0003`):** thousands of anchors in lateral flight on the WGS84 ellipsoid with CPU-computed offsets, seams between neighbouring anchors (including across a cube-face edge), and (`core-coords-0006`) time anchoring. **`core-coords-0004`:** the GPU-driven camera-cell path with GPU selection, across a face edge and at a cube corner, camera heights 1 km to 0.1 m. Still not measured: the camera-cell path through the rasterizer (it was measured in compute; the vertex stage runs the same ALU, and `coords-decades` showed rasterized and compute paths agree to FMA level), relative heights with real terrain (the face anchors' `h_ref` is 0 in the bench), orbit altitudes (above about 1,000 km the 2^31 reach and the 78 degree face cut-off would need a fallback; the CPU-driven path covers B0 now), nested frames for B5 and B6, and the near-plane clamp at 10^-7 m.

Before that: S0 tested one anchor, a camera always looking at it, a sphere (no ellipsoid), and synchronous readback. Its precision check emulated the GPU's f32 math on the CPU (FMA on the GPU may differ slightly). S1 did fly laterally at 447 m/s with one CPU-computed anchor per node (tens of thousands of nodes), but on a flat plane and without measuring precision or seams. Not measured: precision with thousands of anchors during lateral flight on a curved surface, seams between neighbouring anchors, the GPU-driven camera-cell path, relative heights, nested frames for B5 and B6, the near-plane clamp at 10^-7 m, and time anchoring.

## Log

- 2026-12-10: `core-coords-0004` (claude-agent-coords3). GPU-driven camera-cell path. `planet-shape` gained `camera::CameraCell` (camera cell at level Lc, ENU `cell_basis`, one anchor per cube face with the camera's f64 offset) and Slang `CameraFacesGpu` / `camera_rel`; this crate gained Slang `cell_clip`. Bench scene `coords-lateral-447` in GPU-driven mode: `cargo run --release -p stw-core-coords --example coords-cell-path [-- --quick] [--lc-sweep] [--dump-at FRAME]` (through `tools/gpu-lock --shared`; chart `tools/plot_cell_path.py`, gallery 330). A compute shader walks the quadtree from the 384 level-3 nodes (S1's 4 px rule, frustum, horizon, all distances from `camera_rel`), then writes the clip positions of every leaf cluster's 9 x 9 vertices; the CPU only uploads the camera and scores the read-back result against absolute f64 ECEF truth. **Flight (Lc = 30, every 10th frame, 600 frames): worst 8.7e-4 px, frame p99 4.3e-4 px, face 4 / face 2 seam 6.6e-4 px, 1.13 G vertices, 1.32 M distinct clusters (about 23,400 per frame; the CPU-driven run had 20,100 because its bounding radius differs).** **Lc sweep** (valley, 2 m from the face edge, 3 m from the face 2/3/4 corner; heights 1,000 m to 0.1 m; Lc 16 to 31): Lc = 16 fails below about 3 m (0.011 to 0.030 px at 1 m, 0.16 to 0.22 px at 0.1 m), Lc = 20 fails at 0.1 m (0.016 px), Lc >= 24 stays at or under 1.1e-3 px everywhere; chosen Lc = 30 (error grows as (|in_cell| + d) / d, so the cell must be smaller than the camera height; 8 mm cells cover all of B4 at no cost). Same-face vertices shared by clusters are bit-identical (same integers), so seams exist only across face edges. No contract break: `CameraGpu` layout unchanged.
- 2026-12-10: `core-coords-0006` (claude-agent-geo2). `src/time.rs` (`SimTime`, `TimeAnchor`, `determinism`), shader `shaders/time_determinism.slang`, unit bench `cargo run --release --bin coords-time [-- --quick]` (run it through `tools/gpu-lock --shared`). **Phase error 3.0e-8 cycles** (a single f32 rounding) at 10^5 times each around J2000 + 30 days and +-18,000 years, for 8 periods from 0.01 s to a tropical year, two of them non-integer microseconds (`phase_rational`, exact in i128). Negative controls: phases from f64 seconds since J2000 (research 01 section 6) reach 1.2e-5 cycles at 18,000 years for a 0.01 s period, and f64 time accumulated by adding 0.01 s per step is 7.4e-2 cycles off after 30 days. `t_rel` rebases every 2048 s (not every hour: an hour gives 0.244 ms spacing, over the 0.24 ms the spec promised); max 2047.99 s, spacing 0.122 ms. **Replay of 10^6 fixed steps (ticks, exact residues, 32-bit fixed-point phases, f32 oscillators): bit-identical across two runs, a second process, debug and release builds, and llvmpipe (golden `0xed83f2ab`, now a unit test); the RTX 4070 SUPER matches every integer word but not the f32 words.** Its f32 results equal the CPU evaluating `v DAMP + fx` as a fused multiply-add with subnormals flushed to zero: Slang emits `NoContraction` for `precise`, but it does not survive the naga path to the driver. Consequence: GPU f32 simulation state is not replayable bit for bit; replayable state must be integer on the GPU or owned by the CPU (see journal design questions).
- 2026-12-10: `core-coords-0003` (claude-agent-geo2). Bench scene `coords-lateral-447` (`cargo run --release -p stw-core-coords --example coords-lateral-447 [-- --quick] [--every N]`, through `tools/gpu-lock --shared`; chart `tools/plot_lateral.py`, gallery 162). It is an example because it uses `stw-planet-shape`, which depends on this crate (dev-dependency). 60 s at 447 m/s, 100 m above the WGS84 ellipsoid, due north along 112.52 W across the cube face 4 / face 2 edge (crossed at second 30, 42.730 N), pitch -15 degrees; S1's split rule (4 px cells, clusters of 8 x 8 cells, up to level 21 here), frustum and horizon culling; each cluster is 9 x 9 vertices on the ellipsoid relative to an anchor at its centre (ENU basis, offsets from `planet-shape`'s f64 `rel_offset`), drawn through `rte_clip` and read back. **Worst vertex error 3.5e-4 px, worst shared-vertex seam 4.1e-4 px (3.2e-4 px across the face edge), 1.21 M distinct anchors, about 20,100 per frame.** Measured every 10th frame (600 frames, 978 M vertices, 195 M shared-vertex pairs); an every-frame run was started first, ran at about 3.5 s per frame on the loaded machine (about 6 hours projected, and it was not under `gpu-lock`), and was stopped after 6 s of flight with the same numbers; the per-frame errors are flat over the whole flight (gallery 162), so the frames in between were not run. Not measured: T-junction cracks between LOD levels (geometry, `terrain-0004`), terrain relief, and the GPU-driven camera-cell path.
- 2026-12-10: `core-coords-0005` (claude-agent-geo). Bench scene `coords-depth-pairs` (`cargo run --release --bin coords-depth-pairs [-- --quick]`; chart `tools/plot_depth_pairs.py`, gallery 98): two screen-filling parallel surfaces through the blessed `rte_clip` path, engine depth state (reversed-Z, `Depth32Float`, `Greater`, infinite far, `near_plane`), drawn in both orders, counting pixels where the farther surface wins. **10^-5 x distance resolves at every decade from 10^7 m to 10^-5 m; the floor is 1e-7 to 3e-7 of distance** (8 decades resolve 1e-7, 5 need 3e-7), which is the 2^-23 = 1.2e-7 relative spacing of the f32 depth value near/z plus f32 vertex rounding. The near-plane clamp at 50 m (active from 1 km up) costs nothing: with reversed float depth, resolution is relative and independent of near. Not measured: grazing views (depth varying across the screen), MSAA, and `d_nearest` coming from a real query; the 1e-7 m lower clamp is never reached on this path (it starts below 2 µm).
- 2026-12-10: `core-coords-0002` (claude-agent-geo). Crate `stw-core-coords` and bench scene `coords-decades` (`cargo run --release --bin coords-decades [-- --quick]`; chart: `tools/plot_decades.py`, gallery 95). **GPU readback: worst 7.4e-4 px, frame-p99 2.6e-4 px over 10^7 m to 10^-5 m** (241 frames, 3,344 to 8,360 vertices per frame); CPU f32 emulation 7.1e-4 px; GPU and emulation differ by up to 6.5e-4 px per vertex (FMA contraction and evaluation order), so the S0 caveat is real but irrelevant at the 0.01 px target. Naive absolute f32 for contrast: 0.64 px at 1 km, 8.5 px at 100 m, 1,050 px at 1 m (same as S0). Lessons: Slang's `SV_VertexID` compiles to `VertexIndex - BaseVertex` and needs the `DrawParameters` capability, which naga's SPIR-V frontend rejects; use `SV_VulkanVertexID`. The camera position itself is quantized to 0.93 nm in f64 ECEF, so at 10 µm from a surface the smallest camera step is 1e-4 of the distance: smooth B6 camera motion needs the camera expressed in the nested part frame, not only the geometry. Not measured: the rasterizer's own sub-pixel snapping (8 bits on this GPU, so up to 1/512 px of rounding per vertex, the same for every path) and many anchors in lateral flight (`core-coords-0003`).
- 2026-12-10: Spec written, M0 to M1 (claude-agent-specs-a). Added the GPU-driven camera-cell requirement (from S1's CPU selection cost) and the relative-height rule (f32 at 3,453 m gives about +-6.5 degrees of normal noise on 2 mm cells). Follow-up tasks `core-coords-0002` to `0006`.
