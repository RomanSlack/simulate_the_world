# Layer: Render core (`render-core`)

**Maturity:** M1 (Specced), code present: crate `stw-render-core` (GPU context, frame graph v0 with grouped or per-pass timing, visibility buffer with the hardware raster path, GPU frustum and two-pass Hi-Z culling, depth-order ladder). Not yet in a Dive, so not M2.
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

`GpuContext { instance, adapter, device, queue, adapter_info, features, limits }`, created once: `GpuContext::headless()` (reference profile), `GpuContext::new(&ContextDesc::software())` (llvmpipe, correctness only), or `GpuContext::windowed(window, w, h, &desc)` which also returns the configured surface (no vsync when available). Required features (`REQUIRED_FEATURES`, all stable in wgpu 31, all reported on this machine): `TIMESTAMP_QUERY`, `TIMESTAMP_QUERY_INSIDE_ENCODERS`, `SHADER_INT64`, `SHADER_INT64_ATOMIC_MIN_MAX`, `SHADER_INT64_ATOMIC_ALL_OPS`, `SHADER_EARLY_DEPTH_TEST`, `MULTI_DRAW_INDIRECT_COUNT`, `BUFFER_BINDING_ARRAY`, `PARTIALLY_BOUND_BINDING_ARRAY`, `SUBGROUP`, `IMMEDIATES`, `SHADER_F16`. Two were added during render-core-0004: `SHADER_INT64_ATOMIC_ALL_OPS` because naga's SPIR-V frontend turns every Slang `InterlockedMax` (SPIR-V `OpAtomicUMax`, which always has a result) into an atomic with a used result, which naga accepts only under ALL_OPS; `SHADER_EARLY_DEPTH_TEST` for the forced early depth test in the visibility raster pass (5x faster at high depth complexity, see Log). Optional behind runtime flags, never required at M2 (ADR 0001): `EXPERIMENTAL_RAY_QUERY`, `EXPERIMENTAL_MESH_SHADER`. Shaders are Slang compiled by `build.rs` (slangc from `$SLANGC` or `$STW_DATA/tools/slang/2026.23.1`, clear error if missing) to one SPIR-V module per file, loaded with `GpuContext::shader_module`: `create_shader_module_trusted` with `force_loop_bounding: false` in release, the checked path in debug (S2). Use `SV_VulkanVertexID` / `SV_VulkanInstanceID`, not `SV_VertexID` / `SV_InstanceID`: the latter emit the `DrawParameters` capability, which naga rejects.

### Frame graph API

```rust
pub enum ResourceId { Shared(&'static str), Transient(&'static str) } // Shared: imported, lives across frames
pub enum PassKind { Compute, Raster(RasterTargets), Copy }            // Raster declares its attachments
pub struct PassDesc {
    pub name: &'static str,          // "<layer>.<pass>", equals the key in bench/budgets.toml
    pub kind: PassKind,
    pub reads: &'static [ResourceId],
    pub writes: &'static [ResourceId],
    pub max_dispatches: u32,         // declared upper bound on dispatches + draws; DEFAULT_MAX_DISPATCHES = 8
}
pub trait Pass {
    fn desc(&self) -> PassDesc;                  // read once, at registration
    fn record(&mut self, ctx: &mut PassContext); // encode into the pass the graph opened
}
pub fn register_pass(graph: &mut FrameGraph, pass: Box<dyn Pass>);
// FrameGraph: import_buffer / import_texture (Shared), declare_transient(id, TransientDesc),
// run_frame(&gpu) -> FrameReport (now), drain_timings() -> Vec<FrameTimings> (later).
// PassContext: gpu, frame_index, generation (rebuild cached bind groups when it changes),
// resources (buffer / binding / view by id), and compute() / raster() / encoder().
```

`TransientDesc` is the argument of `declare_transient`, for any layer that needs a texture or buffer within one frame (today `water-lakes`, `water-rivers`, `lighting-gi`, `camera-optics`): `TransientDesc::Buffer { size, usage }` (bytes) or `TransientDesc::Texture { size, format, usage }` (always 2D, one mip, one sample).
- `usage` must name every use by every pass, readers in other layers included: the graph adds nothing except the flags of transients that share the allocation.
- The contents are undefined at the first use in a frame, because the memory may have served another transient. Write before reading; what must survive a frame is an imported `Shared` resource.
- Declaring the same id again replaces the earlier description, and the size does not follow the render size by itself.

Frame graph guarantees (implemented, `src/graph.rs`):
- **Order.** For each resource, passes that write it without reading it run first, then passes that read and write it, then passes that only read it. Raster attachments count as writes, and a loaded (not cleared) attachment also counts as a read. Ties, including passes in the same phase, keep registration order. A cycle is an error.
- **One wgpu pass per registered pass**, with timestamps at its begin and end (copy passes get encoder timestamps). The whole command buffer is bracketed by two encoder timestamps, so `gpu_ms_total` includes work outside passes and `render.timer_coverage` exposes it.
- **Transients** declared with `declare_transient` are pooled by greedy interval assignment over their first and last use in execution order: buffers with disjoint lifetimes share one allocation (sized to the largest; bind with `resources.binding(id)` for the declared size); textures share only when size and format match, because wgpu cannot alias different textures without `wgpu-hal`.
- **Dispatch guard.** Passes only see wrappers (`ComputeEncoder`, `RasterEncoder`) that count dispatches and draws. Over `max_dispatches`: panic in debug (`GuardMode::Panic`), listed in `FrameReport::guard_violations` in release (`GuardMode::Report`). Rules from S2: no pass loops many dispatches over one read-write buffer; use indirect dispatch, or split into passes.
- **No readback waits.** Timestamps resolve into a ring of 8 query buffers mapped asynchronously; `run_frame` only polls. Frame pacing: before recording frame N the graph waits until frame N - `max_frames_in_flight` (default 3) has finished, as a swapchain would; it never waits on the current or previous frame. Lead decision (2026-12-10): waiting on frame N-3's fence is allowed; the rule forbids blocking on the current frame. Windowed loops are paced by present as usual.
- **Timing groups.** Each timestamp costs about 2 us of GPU time (render-core-0002), so normal frames time pass groups and full per-pass timing is a profiling mode (lead decision, 2026-12-10). `FrameGraph::set_timing_group(pass, group)` puts a pass in a group; with `timing = TimingMode::Groups` (the default) a run of adjacent passes of one group is one timed span reported under the group name (a split group reports the sum of its spans); passes without a group are timed alone, so graphs that declare no groups behave as before. `TimingMode::PerPass` times every pass. Name groups like budget lines: the culled visibility path is the group `render.cull_visbuffer`. A group span also covers the gaps between its passes, which per-pass timing does not see (0.02 ms on the culled path, see Metrics), so group numbers are the honest budget numbers.
- **Ordering limit of v0.** The three-phase rule cannot express "read the state between two read-write passes" or "read last frame's contents before this frame's writer". The culled path works around it by declaring read-only uses as read-write (same-phase passes keep registration order; a test asserts the resulting order). An explicit ordering edge (`add_order(before, after)`) is the clean fix when a second layer needs it.

### Shared frame resources (names and formats are the contract)

| Resource | Format | Meaning |
|---|---|---|
| `frame.uniforms` | uniform buffer | view rotation (f32, no translation), reversed-Z infinite projection, TAA jitter, frame index, sim time ticks, render and output resolution, `pre_exposure` |
| `frame.anchors` | storage buffer of `vec4<f32>` | camera-relative anchor offsets, indexed by anchor slot |
| `vis.buffer` | storage buffer, one `u64` per render pixel | high 32 bits: reversed-Z depth as float bits (larger is closer, written with `atomicMax`); low 32 bits: cluster pool index (25 bits) and triangle index within the cluster (7 bits). 0 means sky. Changed in render-core-0005 from "visible-cluster index": the pool index is stable across culling and frames, so a culled frame equals a brute-force frame bit for bit and `materials` reads the header directly |
| `vis.depth` | `Depth32Float` | reversed-Z, for hardware raster and volumes; equals `vis.buffer` depth after resolve |
| `vis.material_id` | `R16Uint` | per pixel material id from the cluster header, for `materials` to bin its resolve passes; `0xffff` where nothing was drawn |
| `color.hdr` | `Rgba16Float` | linear scene radiance multiplied by `pre_exposure` (avoids f16 overflow: Lagarde and de Rousiers, "Moving Frostbite to PBR", 2014). Alpha reserved for scotopic radiance and never blend coverage ([ADR 0013](../../docs/decisions/0013-observer-contract-and-rod-channel.md), Proposed) |
| `vis.motion` (`taau::MOTION`, `taau::MOTION_FORMAT`) | `Rg16Float`, render size | How far the drawn surface moved by itself since the last frame, in NDC: last position minus this one, both projected with this frame's matrix (`object_motion` in plant-motion's `sway.slang`, at most 0.2). The camera's own motion is not in it: `render.taau`, the only reader, adds that from depth. `app.terrain_bridge` clears it to 0 before anything moves. Written by grass, flowers, shrubs (near), trees-broadleaf and trees-conifer (shoots); ADR 0100, Proposed |
| `cull.candidates` | storage buffer of `u32` | input: cluster pool indices to consider this frame (selection's output). Uploaded by `cull::Culling::set_candidates` until GPU selection (render-core-0006) writes it |
| `cull.visible_clusters`, `cull.draw_args` | storage buffer of `u32` + `[384, count, 0, 0]` | clusters drawn by the main raster pass (instance i draws `cull.visible_clusters[i]`), GPU-written by `render.cull_main`. Without culling (`vis::add_visibility`) only `cull.draw_args` exists, written by `vis::upload_clusters` with the cluster count |
| `cull.visible_clusters_post`, `cull.draw_args_post` | same | clusters hidden in the previous frame's pyramid but visible in this frame's, drawn by the post raster pass |
| `cull.hzb` | storage buffer of `u32` | Hi-Z pyramid of `vis.buffer` after the main raster pass: levels 1 to 6 (2 to 64 px blocks), minimum (farthest) reversed-Z depth per block as float bits, levels packed one after another. Read by the next frame's main cull |
| `cull.status` | storage buffer of `u32` per candidate | 1 outside frustum, 2 drawn main, 3 drawn post, 4 occluded, 5 list overflow (must stay 0). For statistics and the debug view |
| `select.requests` | readback ring, at most 4,096 node keys per frame | missing nodes in priority order (largest screen-space error first) for `streaming` **(S1b)** |

Rules for `vis.motion`. A pass that draws into `vis.depth` after the plants also writes the motion of the same fragment, 0 when it stands still: TAA takes the vector from the nearest depth of 3 x 3 pixels, so a pass that leaves it out keeps the motion of whatever it covered. Declare it as a colour target with `clear: None` and no blending. Known gaps: `wetland.geometry` sways without writing it ([wetland-0001](../../tasks/wetland/0001-motion-vectors.md)), `micro_plant.blade` draws over the grass without it ([micro-plant-0003](../../tasks/micro-plant/0003-write-motion.md)), shrub crowns are traced in compute and write neither (ADR 0100). Changing sign, unit or format needs plant-motion and those five layers in the same change.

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

### Culling (render-core-0005)

```rust
let mut c = cull::add_culled_visibility(&mut graph, &gpu, w, h, max_candidates); // registers the 8 passes below
vis::upload_clusters(&mut graph, &gpu, &pool);          // pool buffers (unchanged API)
c.set_candidates(&graph, &gpu, &indices);               // when the candidate list changes
vis::write_anchors(&graph, &gpu, &anchors_rel);         // camera-relative anchors, per frame
c.set_camera(&graph, &gpu, view_proj, cam_now - cam_prev, CullMode::FrustumOcclusion, frame); // once per frame
c.reset_history();                                      // camera cut
```

Passes, in graph order, all in timing group `render.cull_visbuffer`: `render.vis_clear` (copy), `render.cull_reset` (copy: indirect arguments and counters), `render.cull_main` (1 dispatch: frustum, then the previous frame's pyramid reprojected with the previous view-projection and the f64 camera delta), `render.vis_raster_hw` (main list, clears depth), `render.cull_hzb` (1 dispatch: one 256-thread group per 64 x 64 tile builds levels 1 to 6), `render.cull_post` (1 indirect dispatch over the clusters the main cull hid, tested against this frame's pyramid), `render.vis_raster_hw_post` (post list, loads depth), `render.vis_resolve` (loads depth in this path). Three culling dispatches per frame.

Rules the implementation keeps (shader comments in `shaders/cull.slang`):
- No false negatives by construction: the post test uses depth drawn this frame, and the post draw only adds closer surfaces, so whatever it rejects is hidden in the final image too. The previous frame's pyramid only decides how much work lands in the post pass. Bounds are the cube around the bounding sphere, radius inflated by 0.1%; anything crossing the near plane, off screen, or wider than 64 px is treated as visible.
- `CullMode::DrawAll` draws every candidate through the same passes (brute force, the reference for `render.cull_false_negative`); `CullMode::Frustum` skips occlusion.
- Not yet: GPU-written candidate count (the main dispatch is sized on the CPU), per-instance transforms (clusters are culled by their own bounds; instanced content such as trees needs an instance level first), wave-aggregated atomics (one global atomic per visible cluster is 0.017 ms for 76 k candidates today).

### What the ground hides (2026-12-25)

The culled visibility path above is not in the app: `apps/stw` never calls `add_visibility` or `add_culled_visibility` (only `bench`, `rc-bench`, this crate's tests and lighting-gi's scenes do), so in the ten review views `render.cull_main`, `cull_hzb`, `cull_post`, `vis_clear`, `vis_raster_hw` and `vis_resolve` run zero times and cost nothing. `vis.depth` is filled by the app's terrain bridge. No layer had a depth pyramid. Two tests serve them now. Neither uses anything from the last frame, so a turn or a cut cannot bring a plant in late.

| Layer picks its instances on | Use | It answers from |
|---|---|---|
| the GPU (grass, flowers) | `hiz::add_hiz` (pass `render.hiz`) after the terrain; in the cull shader `hiz_hides(hiz, view_proj, centre, radius)` from `shaders/hiz_test.slang`; buffer `depth.hiz` in the pass's reads | this frame's terrain depth: farthest depth per 2 to 64 pixel block |
| the CPU (broadleaf trees, conifer shoots, near shrubs, loose rock) | `skyline::GroundMin` once per placement, `skyline::Skyline` once per eye position, `Skyline::hides(foot, radius, height)` | the lowest terrain height per cell: steepest ground per direction and distance, for all headings |

A hidden plant still throws its shadow: apply either test to the camera's draw only. `STW_HIZ=0` turns the GPU test off.

Share hidden by the ground (`cargo run --release -p stw-app --example hidden_share`, engine placement, level 22 heights, 1.7 m or 300 m eye; "by leaves" weighs by squared pixel height; found is `skyline` with 12 m cells and 3 pixels of slack; none of 49,639 marched instances was dropped wrongly):

| View | Layer | In view | Hidden | By leaves | Found by leaves |
|---|---|---|---|---|---|
| owner | broadleaf trees | 1,244 | 18.6% | 2.3% | 0.3% |
| owner | ground 54 to 285 m, 1 m lattice (far tufts) | 45,053 | 46.1% | 37.6% | 3.9% |
| vv001 | ground 54 to 285 m | 10,790 | 9.4% | 6.4% | 0.0% |
| olympus-air | broadleaf trees | 2,186 | 68.6% | 43.4% | 43.1% |
| olympus-air | loose rock | 6,931 | 27.4% | 21.4% | 19.2% |
| vv014 | loose rock | 3,638 | 53.5% | 43.5% | 15.2% |

No conifer or shrub instance stands in the camera's view there (they end at 420 m and 160 m; farther ones are shaded per pixel). Conifer placement in the tool lacks the app's June calibration and rock map; aspen groves are off, as in the app's default.

### Timings for the bench

`FrameTimings { frame_index, cpu_ms_frame, cpu_ms_record, gpu_ms_total, passes: Vec<(name, gpu_ms)>, dispatches, draws }`, `passes` holds groups and ungrouped passes in `TimingMode::Groups` (default) and every pass in `TimingMode::PerPass`, delivered by `FrameGraph::drain_timings` once the GPU has finished the frame (typically 2 to 3 frames late with the default pacing), from a ring of query buffers mapped asynchronously (no waits in the frame loop). Without timestamp support (some software adapters) frames are delivered at once with NaN GPU times. This is what `bench` turns into scorecards.

### Upscaling

Layers before `post` render at `render_resolution`; `camera-optics` and the UI at `output_resolution` (1920x1080 for the gate). Render-core provides a temporal upscaler (TAAU) consuming `color.hdr`, `vis.depth`, `vis.motion`, and jitter. Initial `render_scale` is 1.0 (no upscaling) at M2; DLSS needs interop outside wgpu and is not planned; an FSR 2 port (MIT-licensed algorithm) is the candidate if our TAAU is not good enough.

## Budgets

Lines from ARCHITECTURE.md section 6, at the worst point of The Dive:

| Pass group | GPU ms | Owner note |
|---|---|---|
| Culling + visibility buffer (selection, frustum and occlusion culling, HW and compute raster) | **2.0** | render-core |
| Upscaling (TAAU) | 0.3 of the 0.7 post line | render-core; `camera-optics` keeps 0.4 |
| Frame graph overhead (timestamps, transient clears) | 0.05 | render-core, taken from headroom (0.3) |

Measured in the night to 2026-12-25 (L40S, exclusive, 1920x1080, camera still, p50 / p99 ms, perf lane at 40c8a450), `render.taau`: 0.09 / 0.09 in the review views; off on the Dive. The RTX 4070 SUPER has not been timed on this build.

- CPU (main thread): <= 1.0 ms per frame to record and submit all passes. At S2's 0.5 to 2.9 us per dispatch that allows about 300 dispatches and draws in the worst case; the target is under 64 per frame.
- VRAM: about 75 MB of fixed frame resources at 1080p (visibility buffer 16.6 MB, depth 8.3, HDR 16.6, motion 8.3, TAA history 16.6, material id 4.1, Hi-Z pyramid 5.5) plus a 256 MB transient pool. Cluster pools are `streaming`'s budget.
- Disk: 0 (Slang SPIR-V caches only, under 50 MB).

**Is 2.0 ms enough? Not proven.** Terrain alone at 4 px cells took 1.04 ms (S1). Grass, shrubs and trees in B4 will multiply triangle counts, and S1's 2 px case took 4 to 8 ms with hardware raster. S1b's target for the 2 px case is under 3 ms, which by itself exceeds this line. Options if S1b confirms that: (a) a 4 px target with sub-pixel detail carried by materials, (b) `render_scale` 0.67 (0.92 Mpx, 2.25x fewer pixels), (c) moving 0.5 ms from the generation line (1.5 ms, of which terrain used 0.035 ms in S1). Proposed: decide after S1b and the first grass generator are measured; keep 2.0 until then.

## Metrics

| Metric | Bench scene / camera path | Target | Current |
|---|---|---|---|
| `pass.render.cull_visbuffer` GPU ms p99 | `stress-1000mph-100m` (stress segment), `dive-orbit-to-valley` | <= 2.0 ms | paths not built yet. Proxy, S1's 4 px stress load (`scene::terrain_grid`, 19,144 clusters, 2.45 M triangles, no culling): clear + HW raster + resolve **0.42 / 0.47 ms** p50 / p99 (raster 0.349 / 0.394). S1 reported 1.04 ms for its forward draw, but S1b showed that was 4x clock-inflated: 0.234 ms for 2.7 M triangles at full clock (see open question 10) |
| `render.cpu_record_ms` p99 | same paths | <= 1.0 ms, and `render.dispatches_per_frame` p99 <= 64 | 32-pass test frame (task 0003 target p99 <= 0.3 ms at load <= 8): 0.34 ms p50, 2.26 ms p99, **at load 29 to 30, so `cpu_loaded`, not valid for the gate** |
| `render.vis_mismatch_frac` (data-accuracy test): visibility buffer vs a CPU reference rasterizer on a fixed cluster set, edge pixels excluded | `bench/scenes/render-core/fixed-clusters` (10 k clusters, mixed triangle sizes from 0.5 to 50 px) | <= 0.1% of covered pixels | **0** (0 of 1,443,839 compared pixels; 629,761 edge pixels excluded; 2,073,600 covered). Same frame twice: identical hash. GPU: raster 0.391 / 0.447 ms, clear 0.016, resolve 0.049 |
| `render.cull_false_negative` (data-accuracy test): pixels that differ between culled and brute-force (no culling) renders | `stress-1000mph-100m` frames 1300, 1800, 2299 | 0 pixels | **0** at all three frames (of 1.51 M covered px), with 8 frames of history, cold (no history) and frustum only. Stand-in path: level 447.04 m/s at 100 m AGL over S1-style procedural terrain, 4 px cells, candidates in every direction out to 30 km (75,900 per frame). Also 0 on fixed-clusters (depth complexity 57) and in `tests/gpu.rs` |
| `pass.render.cull_visbuffer` with culling, GPU ms p50 / p99 | same stand-in, frames 1300 to 2299 in order, 2,442 frames | <= 2.0 ms p99 | **0.475 / 0.488** (brute force over the same candidates: 1.087 / 1.288). Per pass (profiling mode, p50): clear 0.020, reset 0.004, cull_main 0.020, raster main 0.328, cull_hzb 0.018, cull_post 0.011, raster post 0.003, resolve 0.049. 3 culling dispatches per frame (limit 4). Frustum removes 77% of candidates; occlusion only 17 to 60 clusters per frame (0.1 to 0.3%): terrain seen from 100 m hides almost nothing |
| same, high depth complexity | fixed-clusters, static camera | none | culled 0.482 / 0.606 vs brute force 0.523 / 0.580: occlusion removes 30% of clusters (3,039 of 10,000) and frustum 18%, but the forced early depth test already made hidden fragments cheap, so the pass is only 8% faster at p50 and 5% slower at p99 |
| `render.depth_order_errors`: pairs of surfaces separated by 0.1% of camera distance rendered in the wrong order | `bench/scenes/render-core/depth-ladder`, one pair per decade from 10^7 m to 10^-5 m | 0 | **0** at all 13 decades at 1080p with the near plane at 5% and with the core-coords policy (5%, clamp 50 m). Fault injections: conventional float depth with near 1e-6 of distance 2,823,028 px; f32 camera-relative subtraction 651,468 px; near 1e-6 with reversed Z **0** (see Log). Resolution floor of the engine path: 3e-8 to 3e-7 of the distance from 10^7 m to 1 cm, 1e-6 to 1e-5 from 1 mm to 10 um (f64 ECEF quantization, 0.93 nm) |
| `render.timer_coverage`: sum of pass times over GPU frame time | all paths | 95% to 100% (no unaccounted GPU work) | 3-pass test frame: **99.0%** p50, 98.2% p1 (4,726 frames; a handful of outliers down to 54%, see Log). Visibility frames: 98.2% p50 |

Culling numbers: `rc-bench cull --tag cull-full-1`, `tools/gpu-lock`, P0 2,775 to 2,850 MHz in every sample, GPU busy 62 to 96% (below the 90% rule on the stress path: the CPU writes anchors for the whole 688 k cluster pool every frame on a machine at load 26 to 29; clocks stayed at P0 throughout, so pass times are valid), ballast pass 3 ms. Depth ladder: `rc-bench ladder --tag ladder-1` (no timings). Raster experiment: `rc-bench rasterexp --quick --tag rasterexp-1`. Other numbers: `rc-bench all --tag full-2`, `tools/gpu-lock`, RTX 4070 SUPER, every power sample in every measured window at P0 2,745 to 2,850 MHz, GPU busy 96 to 99% (bench rule 4), load average 27 to 33 from unrelated work, unlocked clocks. Two other agents' GPU compute processes (`s7-consistency`, `coords-lateral-447`) were seen at the start and end of the run without holding the lock (bench rule 2 would mark it `other_gpu_compute`); the vis numbers match the two earlier locked runs within 1%. Rerun: `cargo build --release -p stw-render-core && tools/gpu-lock target/release/rc-bench all --tag <t>`, then `python3 layers/render-core/tools/rc_report.py out/render-core/<t>`.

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
6. ~~**wgpu-profiler or our own timer?**~~ Resolved in render-core-0002: our own timer (`src/timer.rs`, about 200 lines with docs), coverage 99% and overhead under 1% measured. Revisit when Tracy GPU zones are wanted.
8. ~~**Timestamp cost is about 2 us each.**~~ Decided (lead, 2026-12-10): timing groups by default, per-pass timing as a profiling mode (render-core-0005, frame graph guarantees). Confirmed on the culled frame: per-pass mode adds 14 timestamps and 0.020 ms of GPU frame time (3.535 vs 3.514 ms p50), about 1.5 us each.
9. **CPU record time unverified at low load.** 32 passes record and submit in 0.37 ms p50, 3.8 ms p99 at load average 23 to 40 (target p99 <= 0.3 ms at load <= 8). The machine never got below load 20 during this work; rerun `rc-bench record` on a quiet machine before trusting either number.
10. ~~**Vertex reuse.**~~ Measured in render-core-0005 (experiments.jsonl): of the gap to S1b's 0.234 ms, about 0.07 ms is vertex reuse and 0.03 ms the 64-bit atomic. A shared-topology instanced indexed draw gets 0.282 ms (vs 0.353), but only works when every cluster has the same index list. The general indexed form, one multi-draw-indirect command per cluster, is 10% faster at p50 and 1.5x slower at p99 (0.61 vs 0.39 ms), so it was not adopted. Open: a "topology class" in the cluster format (heightfield clusters share one index list) would allow the instanced indexed path; decide with `terrain` and `streaming`.
11. **Occlusion culling earns little so far.** On the stress path it hides 0.1 to 0.3% of the frustum-visible terrain clusters, and at depth complexity 57 it saves 8% at p50 because early depth already rejects hidden fragments. It costs 0.03 ms (pyramid, post cull, post draw). It should pay off once B3/B4 content (trees, grass, rocks with their own vertex cost) sits behind terrain, and in valleys and at landing; measure there before deciding whether to keep the two-pass scheme on by default. `CullMode::Frustum` is the switch.
12. **Candidates per frame.** The stand-in hands culling every cluster within 30 km in every direction (75,900). GPU selection (render-core-0006) already frustum-culls nodes, so the real candidate list is about 4x smaller and `render.cull_main` cheaper; the main cull dispatch is still sized on the CPU and must become indirect when selection writes the list.
13. **Frame graph v0 ordering** cannot express "between two read-write passes" or "last frame's contents"; culling works around it by over-declaring writes (Frame graph guarantees). Add explicit ordering edges when a second user appears.
7. **Selection ownership** with `streaming` (see Purpose).

## Log

- 2026-12-10: spec written (claude-agent-specs-b). S1b-dependent parts marked pending. M0 to M1.
- 2026-12-10: tasks 0002 to 0004 (claude-agent-render), crate `stw-render-core`, branch `render-core/0002-0004-gpu-context-graph-vis`. Experiments in `experiments.jsonl`, visuals 100 to 102 in `gallery/2026-12-10`.
  - **0002 GPU context and timer.** Headless reference device, llvmpipe software device, and windowed device (`examples/windowed.rs`, behind feature `windowed-example` so workspace builds do not pull winit; 240 frames presented on the desktop, no validation errors) all work. Timer: coverage 99.0% p50 on a 3-pass frame; overhead +0.78% p50 (+0.72% median of 16 paired A/B rounds), which is about 2 us per timestamp (open question 8).
  - **0003 frame graph v0.** Three-phase ordering, one wgpu pass per registered pass, transient pool with interval aliasing (test asserts it), dispatch guard (panic in debug, report in release). Unit tests for ordering and cycles; GPU tests for aliasing and the guard. The 32-pass CPU record target (p99 <= 0.3 ms at load <= 8) could not be checked: the machine stayed at load 23 to 40 (p50 0.34 ms, p99 2.3 ms).
  - **0004 visibility buffer.** Hardware raster path with vertex pulling and a 64-bit `InterlockedMax` in the fragment shader, resolve to `vis.depth` and `vis.material_id`, exact CPU reference rasterizer (8-bit subpixel snapping, antisymmetric tie rule). Mismatch 0 on fixed-clusters at 1080p and deterministic. Forcing the depth test before the fragment shader made the raster pass 5x faster on fixed-clusters (1.95 to 0.39 ms; depth complexity 57) and 4% faster on terrain, with no change in the buffer.
  - Spec changes: two required features added (Device and features); `vis.material_id` 0xffff means empty; `cull.draw_args` as the interim indirect argument buffer; ordering rule, aliasing limits and frame pacing written down.
  - Gotchas for the next agent: Slang `SV_VertexID`/`SV_InstanceID` break naga (use the `SV_Vulkan*` forms); `float3` in a structured buffer is 16-byte aligned in Slang's std430 layout (the header uses three floats); a short frame (under 1 ms) starves the GPU from a loaded CPU, so the bench adds a ballast pass and 6 frames in flight; coverage outliers (54% minimum, under 1% of frames) are most likely the desktop sharing the GPU between passes.
- 2026-12-10: tasks 0005 and 0007 (claude-agent-render2), branch `render-core/0005-0007-culling-depth-ladder`. Experiments in `experiments.jsonl`, visuals 210 and 211 in `gallery/2026-12-10`.
  - **Timing groups** (lead decision on open question 8): `TimingMode::Groups` default, `PerPass` for profiling, `FrameGraph::set_timing_group`. Graphs that declare no groups are timed exactly as before. A group span includes the gaps between its passes (0.475 ms grouped vs 0.453 ms summed per pass on the culled path).
  - **Frame pacing** (lead decision): waiting on frame N-3 is allowed; written into the guarantees, no code change.
  - **0005 GPU culling.** `cull::add_culled_visibility`: frustum plus two-pass Hi-Z per cluster, 3 dispatches, main and post raster passes, pyramid levels 1 to 6 built in one dispatch. `render.cull_false_negative` 0 on the stress stand-in at frames 1300, 1800, 2299 (warm, cold, frustum only) and on fixed-clusters. `render.cull_visbuffer` 0.475 / 0.488 ms p50 / p99 vs 1.087 / 1.288 brute force. Spec change: `vis.buffer` stores the cluster pool index, not a visible-list index.
  - **Raster speed vs S1b** (open question 10): explained (vertex reuse 0.07 ms, atomic 0.03 ms), not changed: the only general fix regresses p99 by 1.5x.
  - **0007 depth ladder.** `ladder::run` and bench scene `depth-ladder`: 0 wrong-order pixels at all 13 decades with the near plane at 5%. The task's fault (near at 1e-6 of the distance) does **not** fail, and should not: with reversed-Z float depth, z = near / w is a normal float whatever near is, with 2^-24 relative spacing, so the near plane does not set precision (Reed 2015, "Depth Precision Visualized"; core-coords-0005 found the same floor). The test does catch the faults that matter: conventional float depth at near 1e-6 (2.8 M px wrong) and f32 camera-relative subtraction (0.65 M px). Acceptance criterion 2 is met by those injections, not as written.
  - Compatibility for other crates: additive only. New: `cull` and `ladder` modules, `vis::create_resources`, `vis::write_anchors`, `FrameGraph::set_timing_group`, `FrameGraph::timing`, `TimingMode`, `GpuTimer::reserve`/`query_set`. Changed behaviour: pool and `cull.draw_args` buffers from `vis::upload_clusters` gained `COPY_DST` (and `COPY_SRC` for the arguments). New dependency: `stw-core-coords` (the ladder uses its `rel`, `near_plane`, `view_proj_rte`).
- 2026-12-11: render-core-0009 (claude-agent-skeleton1). **The Dive skeleton app** `apps/stw` (crate `stw-app`, binary `stw`): one window, one frame graph of 22 passes with terrain, atmosphere (LUT, sky, composite), camera-optics (6 passes), celestial sun, flight-camera playback and flight, a material-resolve stand-in, an overlay with per-group GPU ms against budgets, and 8 named empty slots for the missing layers. Golden path on the reference machine (1080p, windowed, exclusive lock, desktop in use, clocks partly low): frame p50 2.76 ms (276 FPS), **p99 15.9 ms (fails the 10 ms gate)**, GPU total p50 0.45 p99 2.15 ms. The p99 comes from CPU terrain prepare after new CPU selections (B3 p99 24 ms) and should go with terrain-0003. Holes 0. Contract notes: `vis.depth` lacks `COPY_DST` (the app imports its own), and terrain targets lack `TEXTURE_BINDING`. Details, porting guide and contract requests: [apps/stw/README.md](../../apps/stw/README.md). Maturity stays M1 until the Dive meets the frame gate.

- 2026-12-11: render-core-0010 (claude-agent-skeleton2). Dive app integration round 1 (`apps/stw`, README "Measured (render-core-0010)"). (1) terrain-0003 GPU-driven selection replaces the async CPU selector: terrain CPU on the render thread p99 5.05 -> 0.43 ms, golden-path frame p99 5.80 -> 3.12 ms (RTX 4070 SUPER, desktop in use, headless, load 13; 10.3 -> 1.9 ms at load 42 to 46), no selection lag. (2) The "near ground vanishes at 0.7 m" bug was the camera inside the rock: the distance query used terrain `height_at` level 20, 0.72 m under the drawn level-32 summit, and `dive-orbit-to-summit` took its target from it; query at level 32, path fixed, ground drawn down to 2.4 cm. (3) Aerial perspective from `atmosphere.composite` (terrain haze off; the app had been hazing twice since atmosphere-0005), sun from the atmosphere transmittance and sky light from `atmosphere.sky_sh9` (read back), slot `atmosphere.aerial` removed. (4) `dive-orbit-to-valley-wgs84` (unpinned, `make_paths.py`) is the app default. Gallery 780 to 784. Maturity unchanged (reference-machine gate run pending).
- 2026-12-11: render-core-0012 step 1: `render.taau` (`src/taau.rs`, `shaders/taau.slang`), moved unchanged from apps/stw's `app.taa` (ADR 0024, Proposed): rotation jitter (`taau::taa_jitter`, Halton 2,3 x 8), camera-motion reprojection from `vis.depth`, Catmull-Rom history, YCoCg variance clip; resolves in place over the colour resource it is given. 0.12 ms p50 GPU (live replay, 4070 SUPER, shared). Flicker is scored as tflick against a 16-spp truth (ADR 0024 update): valley-walk 300:450, no AA 30.8, TAA 12.8 before the move and 12.76 after. `vis.motion` deferred until a measured case.
- **2026-12-12 render-core-0013 (claude-agent-clouds15): audit of function-scope arrays in every Slang module.**
  - **The problem.** Runtime-indexed local arrays and static const tables compile to function-scope SPIR-V arrays. naga zero-initialises them per invocation, and that was 3.4 ms of the 5.4 ms clouds march (clouds-0011).
  - **The tool.** `tools/spv_local_arrays.py <*.spv>` lists them per module. On main, 15 of 40 modules had some.
  - **Main source.** Three procgen-core tables, fixed there (see the procgen-core log). After that fix, 10 modules have some left, none in a hot pass except terrain `select` (3) and trees-conifer `stand` (3; filed as trees-conifer-0030).
  - **Measured on the L40S** (exclusive lock, 2,520 MHz):
    - lighting.sun: 0.310 to 0.238 ms at the owner view, 0.443 to 0.357 ms at vv014.
    - Stand: 0.068 to 0.063 ms at the owner view, 0.388 to 0.358 ms at vv014.
    - Frame: 6.15 to 6.06 ms at the owner view, 4.93 to 4.79 ms at vv014.
    - Terrain, geology and camera-optics: no change beyond noise.
  - **Image.** The owner view is bit-identical. vv014 is within its own run-to-run noise.
  - **Lesson.** The arrays cost time only where they sit in a long, register-heavy kernel. Terrain's 8 arrays cost nothing measurable. Measure before rewriting.
  - `tools/timing.sh` and `tools/passes.py` time pass groups at a `--stand` view.
- 2026-12-24 (scout-streaming): `memory::MemoryReport` groups the allocator's live allocations by layer (the label up to the first dot). The app writes `gpu_mem_mb` into its summary, warns above the 10 GB budget, and `STW_GPU_MEM=40` prints the table with the 40 largest. Measured on an RTX 4090 pod at 1920x1080 with clouds, trees, grass, shrubs, rock, forest and rivers: 1,569 MB allocated, 1,888 MB reserved on the swarm branch at 9aa6c7e2. Largest layers: terrain 483, trees-broadleaf 187, clouds 154, geology 116, trees-conifer 106, shrubs 103 MB.
- 2026-12-24, swarm scout-antialias: `render.taau` history follows pre-exposure (`tune.w`; 17% too bright before while exposure fell 8% a frame, 1% now). Below 0.5 px/frame the clip box is at least 3 sigma of the history's own spread (`rest`; off by default since the sky train of 2026-12-24, because it kept sparks on far skylines as white dots; `STW_TAA_REST=3,0.5` turns it on): settled still meadow, error to a 16-sample reference 1.85 to 1.61 levels, flicker unchanged (1.17 to 1.15). Price: the first 8 frames after a change of light settle more slowly. `tests/taau.rs`; every attempt is in experiments.jsonl.
- 2026-12-25, swarm scout-antialias: the rest rule stays off. The skyline dots were not made by TAA: they were in the raw frames (all 8 jitter phases, history off), from `shrubs.surface`, and are gone since 424b9f93; the two known dots now measure the same with the rule on and off. Without them the rule is no clear win: settled error 1.94 to 1.68 levels, but a pan of 0.2 px/frame is unchanged (3.09 to 3.08), frames 10 to 27 are 5% worse, and three blind reviews gave one new, one tie, one old, all slight (more single stray pixels). `render.taau` costs 0.089 ms without it and 0.096 with it (perf, L40S exclusive).
- 2026-12-25 (doc-core, docs only): published `taau::MOTION` and `taau::MOTION_FORMAT` under Outputs, with the rules their users already rely on (hard rule 6). `vis.motion` was described as full screen-space motion; it holds only the motion of the object itself. Two passes that draw into `vis.depth` without it became tasks wetland-0001 and micro-plant-0003.
