# Layer: Render core (`render-core`)

**Maturity:** M1 (Specced)
**Bands:** all (B0 to B6)
**Depends on:** `core-coords` (camera-relative f32 offsets, local frames), `flight-camera` (`CameraState`), `streaming` (cluster pools and residency), `procgen-core` (node keys)
**Depended on by:** every layer that draws or computes on the GPU (`terrain`, `atmosphere`, `clouds`, `grass`, `materials`, `lighting-gi`, `camera-optics`, ...), `bench` (frame timings)

> **Pending spike S1b.** GPU-driven selection and the compute rasterizer for tiny triangles are being measured by another agent ([tasks/spikes/s1b-gpu-selection-and-micro-raster.md](../../tasks/spikes/s1b-gpu-selection-and-micro-raster.md)). Their results are not in this spec. Everything marked **(S1b)** below is a design target, not a measured fact, and must be revised when S1b reports.

## Purpose

Owns the GPU: device and feature setup, the frame graph that orders every layer's passes and times them, GPU-driven visibility (node selection, culling, the visibility buffer), and temporal upscaling. It gives layers one way to put triangles and compute work on screen inside the 10 ms frame. It is **not** responsible for what is drawn (generator layers), residency and eviction policy (`streaming`), coordinates and precision (`core-coords`), materials and shading models (`materials`), lighting (`lighting-gi`), volumes (`atmosphere`, `clouds`), or exposure, tone mapping and lens effects (`camera-optics`).

Boundary to confirm with `streaming` (not specced yet): render-core owns the GPU selection kernel (screen-space-error traversal that outputs the visible node list and the missing node list); `streaming` owns the pools, the request queue, eviction, and generation job scheduling.

## What reality looks like

Render-core does not model a physical phenomenon. Its "reality" is the display, the eye, and the GPU's measured behaviour. These numbers bound every design choice below.

| Fact | Number | Source |
|---|---|---|
| Pixels per frame at the gate resolution | 1920 x 1080 = 2,073,600; 207 Mpx/s at 100 FPS | ADR 0005, HARDWARE.md |
| Angular pixel size at 60 deg vertical FOV | 3.3 arcmin, vs about 1 arcmin human acuity (20/20) | arithmetic; standard Snellen definition. The display limits detail, so "1 px of error" is the right LOD unit |
| GPU | RTX 4070 SUPER: 56 SMs, 7,168 FP32 lanes, 48 MB L2, 504 GB/s, 12 GB; observed 2,640 to 2,865 MHz in P0, max 3,105 MHz | NVIDIA spec sheet; [S2](../../spikes/s2-stack/README.md) |
| Memory traffic available per frame | about 5 GB at 504 GB/s over 10 ms; a 64-bit visibility buffer at 1080p is 16.6 MB per write | arithmetic |
| Hardware raster throughput on this GPU | 2.8 M triangles at 4 px cells in 1.04 ms (2.7 G tri/s); 10.4 M at 2 px in 4.4 ms p50, 8.4 ms p95 (2.4 G tri/s) | [S1](../../spikes/s1-live-geometry/README.md) |
| Why tiny triangles are slow | GPUs shade in 2x2 quads, so a 1 px triangle wastes up to 75% of fragment work; Nanite uses a compute rasterizer for small triangles | Fatahalian et al., SIGGRAPH 2010 (quad-fragment merging); Karis et al., Nanite, SIGGRAPH 2021 (research 02 section 2) |
| Live generation of terrain clusters | 192 new clusters per frame p50 at the stress case, 0.035 ms GPU | S1 |
| CPU selection, naive tree walk | 5 to 14+ ms per frame (machine heavily loaded): must move to the GPU | S1 |
| wgpu CPU cost per dispatch or draw | 0.5 to 2.9 us; 2,000 dispatches cost 1 to 6 ms CPU p50, 12 ms p95; the same work as one dispatch 0.07 ms | S2 |
| Barriers on one read-write buffer in one pass | 2,000 dispatches: 4.7 ms GPU with per-dispatch barriers vs 0.20 ms split across passes or buffers | S2 |
| Precision of the camera-relative scheme | 3.4e-4 to 6.0e-4 px worst error from 10^7 m to 10^-5 m; reversed-Z infinite projection, near plane 5% of height, no z-fighting | [S0](../../spikes/s0-first-light/README.md) |
| f64 on the GPU | 1/64 rate on Ada; not used | research 01 section 6 |
| Shader path | Slang to SPIR-V to naga; `force_loop_bounding` off for trusted shaders makes it as fast as passthrough (0.802 vs 0.797 ms) | ADR 0001, S2 |
| Experimental features | ray query and mesh shaders work in smoke tests on driver 580; SER unavailable | S2 |

## Representation per scale band

The renderer uses one visibility-buffer pipeline in every band (ARCHITECTURE.md section 6). The raster path is chosen per cluster by projected triangle size, not per band; bands change the precision frame and which content types dominate.

| Band | Dominant content | Raster path | Precision frame | Handoff to next band |
|---|---|---|---|---|
| B0 | Planet terrain clusters, ocean, atmosphere volume | hardware raster (large triangles) | ECEF anchors, camera-relative f32 (S0) | none: same pipeline; selection refines by screen-space error |
| B1 | Finer terrain, forest-as-material, clouds | hardware raster | same | none |
| B2 | Terrain clusters, tree aggregates | hardware raster; compute raster for clusters whose triangles project under about 4 px **(S1b)** | same | clusters cross from HW to compute raster individually; both write the same visibility buffer, so the switch is invisible (metric `render.vis_mismatch_frac`) |
| B3 | Per-tree clusters, rocks, dense terrain | mixed HW and compute raster **(S1b)** | same | none |
| B4 | Grass blades, shrubs, micro-relief: the densest band | mostly compute raster **(S1b)** | same | at hero promotion, `core-coords` switches the hero object to its own local frame; render-core rebuilds the camera-relative offsets for that frame in the same frame (no one-frame lag) |
| B5 | Hero plant geometry, soil grains | HW raster for the hero mesh, compute raster for trichomes and grains | hero local frame (micrometre-scale math) | cells hand off to SDF/volume content rendered by the owning layer in the volumes pass |
| B6 | Epidermal cells, stomata: SDF and translucent volumes | volumes pass (owned by `micro-plant`), depth-composited with the visibility buffer | hero frame, possibly re-centred | terminal |

## Inputs

- `CameraState` from `flight-camera` (f64 pose, FOV, near plane, band).
- Camera-relative anchor offsets from `core-coords`: for each resident anchor, `(anchor - camera)` computed in f64 and cast to f32, uploaded once per frame as one buffer.
- Cluster pools from `streaming`: GPU buffers of `ClusterHeader` plus vertex and index data, written by generator layers (format in Outputs).
- Pass registrations from every layer (frame graph API below).
- Pre-exposure value from `camera-optics` (previous frame's exposure).

## Outputs (contract)

### Device and features

`GpuContext { device, queue, adapter_info, features, limits }`, created once, headless or windowed. Required features (all stable in wgpu 31, all reported on this machine by S2): `TIMESTAMP_QUERY`, `TIMESTAMP_QUERY_INSIDE_ENCODERS`, `SHADER_INT64`, `SHADER_INT64_ATOMIC_MIN_MAX`, `MULTI_DRAW_INDIRECT_COUNT`, `BUFFER_BINDING_ARRAY`, `PARTIALLY_BOUND_BINDING_ARRAY`, `SUBGROUP`, `IMMEDIATES`, `SHADER_F16`. Optional behind runtime flags, never required at M2 (ADR 0001): `EXPERIMENTAL_RAY_QUERY`, `EXPERIMENTAL_MESH_SHADER`. Shaders enter through `create_shader_module_trusted` with `force_loop_bounding: false` in release and the checked path in debug (S2).

### Frame graph API

```rust
pub struct PassDesc {
    pub name: &'static str,          // "<layer>.<pass>", equals the key in bench/budgets.toml
    pub kind: PassKind,              // Compute | Raster | Copy
    pub reads: &'static [ResourceId],
    pub writes: &'static [ResourceId],
    pub max_dispatches: u32,         // declared upper bound; default 8
}
pub trait Pass {
    fn desc(&self) -> PassDesc;
    fn record(&mut self, ctx: &mut PassContext); // encode into the pass the graph opened
}
pub fn register_pass(graph: &mut FrameGraph, pass: Box<dyn Pass>);
```

Frame graph guarantees: passes are ordered by declared reads and writes (stable order for ties: registration order); each pass gets its own wgpu pass with timestamp queries at begin and end; transient textures and buffers declared as `ResourceId::Transient` are allocated from a pool and may alias between non-overlapping passes; a pass that issues more dispatches or draws than `max_dispatches` fails in debug and is reported in release. Rules from S2: no pass loops many dispatches over one read-write buffer; use indirect dispatch, or split into passes.

### Shared frame resources (names and formats are the contract)

| Resource | Format | Meaning |
|---|---|---|
| `frame.uniforms` | uniform buffer | view rotation (f32, no translation), reversed-Z infinite projection, TAA jitter, frame index, sim time ticks, render and output resolution, `pre_exposure` |
| `frame.anchors` | storage buffer of `vec4<f32>` | camera-relative anchor offsets, indexed by anchor slot |
| `vis.buffer` | storage buffer, one `u64` per render pixel | high 32 bits: reversed-Z depth as float bits (larger is closer, written with `atomicMax`); low 32 bits: visible-cluster index (25 bits) and triangle index within the cluster (7 bits). 0 means sky |
| `vis.depth` | `Depth32Float` | reversed-Z, for hardware raster and volumes; equals `vis.buffer` depth after resolve |
| `vis.material_id` | `R16Uint` | per pixel material id from the cluster header, for `materials` to bin its resolve passes |
| `color.hdr` | `Rgba16Float` | linear scene radiance multiplied by `pre_exposure` (avoids f16 overflow: Lagarde and de Rousiers, "Moving Frostbite to PBR", 2014) |
| `vis.motion` | `Rg16Float` | screen-space motion vectors for upscaling and temporal filters |
| `cull.visible_clusters` | storage buffer + indirect args | visible cluster instances this frame (GPU-written) |
| `select.requests` | readback ring, at most 4,096 node keys per frame | missing nodes in priority order (largest screen-space error first) for `streaming` **(S1b)** |

### Cluster format (what generator layers write into `streaming`'s pools)

```rust
#[repr(C)] pub struct ClusterHeader {
    pub anchor_slot: u32,      // index into frame.anchors
    pub center: [f32; 3],      // bounding sphere centre relative to the anchor, metres
    pub radius: f32,
    pub lod_error_m: f32,      // geometric error of this cluster; selection projects it to pixels
    pub parent_error_m: f32,   // error of the coarser node; a cluster is drawn when its parent's projected error > target and its own <= target
    pub vertex_offset: u32, pub vertex_count: u32,   // <= 256
    pub index_offset: u32,  pub triangle_count: u32, // <= 128 (S1 used 81 vertices, 128 triangles)
    pub material_id: u16, pub layer_id: u16,
}
```

Limits (128 triangles, 256 vertices, 8-bit local indices) are provisional until S1b and the first non-heightfield generator (grass) confirm them.

### Timings for the bench

`FrameTimings { frame_index, cpu_ms_frame, cpu_ms_record, gpu_ms_total, passes: Vec<(name, gpu_ms)>, dispatches, draws }`, delivered 2 frames late from a ring of query buffers (no waits in the frame loop). This is what `bench` turns into scorecards.

### Upscaling

Layers before `post` render at `render_resolution`; `camera-optics` and the UI at `output_resolution` (1920x1080 for the gate). Render-core provides a temporal upscaler (TAAU) consuming `color.hdr`, `vis.depth`, `vis.motion`, and jitter. Initial `render_scale` is 1.0 (no upscaling) at M2; DLSS needs interop outside wgpu and is not planned; an FSR 2 port (MIT-licensed algorithm) is the candidate if our TAAU is not good enough.

## Budgets

Lines from ARCHITECTURE.md section 6, at the worst point of The Dive:

| Pass group | GPU ms | Owner note |
|---|---|---|
| Culling + visibility buffer (selection, frustum and occlusion culling, HW and compute raster) | **2.0** | render-core |
| Upscaling (TAAU) | 0.3 of the 0.7 post line | render-core; `camera-optics` keeps 0.4 |
| Frame graph overhead (timestamps, transient clears) | 0.05 | render-core, taken from headroom (0.3) |

- CPU (main thread): <= 1.0 ms per frame to record and submit all passes. At S2's 0.5 to 2.9 us per dispatch that allows about 300 dispatches and draws in the worst case; the target is under 64 per frame.
- VRAM: about 75 MB of fixed frame resources at 1080p (visibility buffer 16.6 MB, depth 8.3, HDR 16.6, motion 8.3, TAA history 16.6, material id 4.1, Hi-Z pyramid 5.5) plus a 256 MB transient pool. Cluster pools are `streaming`'s budget.
- Disk: 0 (Slang SPIR-V caches only, under 50 MB).

**Is 2.0 ms enough? Not proven.** Terrain alone at 4 px cells took 1.04 ms (S1). Grass, shrubs and trees in B4 will multiply triangle counts, and S1's 2 px case took 4 to 8 ms with hardware raster. S1b's target for the 2 px case is under 3 ms, which by itself exceeds this line. Options if S1b confirms that: (a) a 4 px target with sub-pixel detail carried by materials, (b) `render_scale` 0.67 (0.92 Mpx, 2.25x fewer pixels), (c) moving 0.5 ms from the generation line (1.5 ms, of which terrain used 0.035 ms in S1). Proposed: decide after S1b and the first grass generator are measured; keep 2.0 until then.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `pass.render.cull_visbuffer` GPU ms p99 | `stress-1000mph-100m` (stress segment), `dive-orbit-to-valley` | <= 2.0 ms | not measured (S1 forward draw of terrain only: 1.04 / 1.19 ms p50 / p99 at 4 px) |
| `render.cpu_record_ms` p99 | same paths | <= 1.0 ms, and `render.dispatches_per_frame` p99 <= 64 | not measured |
| `render.vis_mismatch_frac` (data-accuracy test): visibility buffer vs a CPU reference rasterizer on a fixed cluster set, edge pixels excluded | `bench/scenes/render-core/fixed-clusters` (10 k clusters, mixed triangle sizes from 0.5 to 50 px) | <= 0.1% of covered pixels | not measured |
| `render.cull_false_negative` (data-accuracy test): pixels that differ between culled and brute-force (no culling) renders | `stress-1000mph-100m` frames 1300, 1800, 2299 | 0 pixels | not measured |
| `render.depth_order_errors`: pairs of surfaces separated by 0.1% of camera distance rendered in the wrong order | `bench/scenes/render-core/depth-ladder`, one pair per decade from 10^7 m to 10^-5 m | 0 | not measured (S0: no z-fighting at 5% near plane, visual check only) |
| `render.timer_coverage`: sum of pass times over GPU frame time | all paths | 95% to 100% (no unaccounted GPU work) | not measured |

## Reference material for evaluation

- Karis, Stubbe, Wihlidal, "Nanite: A Deep Dive", SIGGRAPH 2021 Advances: https://advances.realtimerendering.com/s2021/Karis_Nanite_SIGGRAPH_Advances_2021_final.pdf
- Burns and Hunt, "The Visibility Buffer", JCGT 2013: https://jcgt.org/published/0002/02/04/paper.pdf
- jms55, virtual geometry in Bevy (Rust/wgpu, the closest existing code): https://jms55.github.io/posts/2025-03-27-virtual-geometry-bevy-0-16
- Fatahalian et al., "Reducing Shading on GPUs using Quad-Fragment Merging", SIGGRAPH 2010.
- Lagarde and de Rousiers, "Moving Frostbite to Physically Based Rendering", SIGGRAPH 2014 course notes (pre-exposure).
- Spikes S0, S1, S2 (all measured numbers above).
- Correctness reference: a CPU rasterizer in the bench (exact coverage rules), not another GPU.

## Open questions

1. **S1b results** decide the compute-raster threshold, the selection design, and whether 2.0 ms is enough. Everything marked (S1b) is pending.
2. **ARCHITECTURE.md section 6 still shows CPU refinement-tree traversal** in the frame anatomy ("CPU: camera update -> refinement tree traversal"). S1 measured that at 5 to 14+ ms; it must be GPU-driven. Section 6 should be updated after S1b.
3. **ARCHITECTURE.md section 7 says layer shaders are "WESL modules"**; ADR 0001 (accepted) chose Slang. Section 7 should say Slang.
4. **Single queue (ADR 0001).** Generation, LUT updates and raster all serialize. If a frame is GPU-bound with idle units during raster (likely in B0 to B2), async compute through `wgpu-hal` is the escape hatch; unmeasured.
5. **Gate resolution vs render resolution** (see bench open question 3). Render-core assumes output 1080p with `render_scale` recorded.
6. **wgpu-profiler or our own timer?** Research 01 notes a wgpu-31-compatible wgpu-profiler release is unverified. S0 used its own timestamp code. Proposed: our own minimal timer in the frame graph (about 100 lines), revisit when Tracy GPU zones are wanted.
7. **Selection ownership** with `streaming` (see Purpose).

## Log

- 2026-12-10: spec written (claude-agent-specs-b). S1b-dependent parts marked pending. M0 to M1.
