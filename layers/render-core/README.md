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
| `color.hdr` | `Rgba16Float` | linear scene radiance multiplied by `pre_exposure` (avoids f16 overflow: Lagarde and de Rousiers, "Moving Frostbite to PBR", 2014) |
| `vis.motion` | `Rg16Float` | screen-space motion vectors for upscaling and temporal filters |
| `cull.candidates` | storage buffer of `u32` | input: cluster pool indices to consider this frame (selection's output). Uploaded by `cull::Culling::set_candidates` until GPU selection (render-core-0006) writes it |
| `cull.visible_clusters`, `cull.draw_args` | storage buffer of `u32` + `[384, count, 0, 0]` | clusters drawn by the main raster pass (instance i draws `cull.visible_clusters[i]`), GPU-written by `render.cull_main`. Without culling (`vis::add_visibility`) only `cull.draw_args` exists, written by `vis::upload_clusters` with the cluster count |
| `cull.visible_clusters_post`, `cull.draw_args_post` | same | clusters hidden in the previous frame's pyramid but visible in this frame's, drawn by the post raster pass |
| `cull.hzb` | storage buffer of `u32` | Hi-Z pyramid of `vis.buffer` after the main raster pass: levels 1 to 6 (2 to 64 px blocks), minimum (farthest) reversed-Z depth per block as float bits, levels packed one after another. Read by the next frame's main cull |
| `cull.status` | storage buffer of `u32` per candidate | 1 outside frustum, 2 drawn main, 3 drawn post, 4 occluded, 5 list overflow (must stay 0). For statistics and the debug view |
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
| `render.cull_false_negative` (data-accuracy test): pixels that differ between culled and brute-force (no culling) renders | `stress-1000mph-100m` frames 1300, 1800, 2299 | 0 pixels | not measured |
| `render.depth_order_errors`: pairs of surfaces separated by 0.1% of camera distance rendered in the wrong order | `bench/scenes/render-core/depth-ladder`, one pair per decade from 10^7 m to 10^-5 m | 0 | not measured (S0: no z-fighting at 5% near plane, visual check only) |
| `render.timer_coverage`: sum of pass times over GPU frame time | all paths | 95% to 100% (no unaccounted GPU work) | 3-pass test frame: **99.0%** p50, 98.2% p1 (4,726 frames; a handful of outliers down to 54%, see Log). Visibility frames: 98.2% p50 |

All numbers above: `rc-bench all --tag full-2`, `tools/gpu-lock`, RTX 4070 SUPER, every power sample in every measured window at P0 2,745 to 2,850 MHz, GPU busy 96 to 99% (bench rule 4), load average 27 to 33 from unrelated work, unlocked clocks. Two other agents' GPU compute processes (`s7-consistency`, `coords-lateral-447`) were seen at the start and end of the run without holding the lock (bench rule 2 would mark it `other_gpu_compute`); the vis numbers match the two earlier locked runs within 1%. Rerun: `cargo build --release -p stw-render-core && tools/gpu-lock target/release/rc-bench all --tag <t>`, then `python3 layers/render-core/tools/rc_report.py out/render-core/<t>`.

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
8. **Timestamp cost is about 2 us each, not free.** The 3-pass frame got 0.8% slower (about 12 us) with 6 pass timestamps (render-core-0002). At that rate the 0.05 ms "frame graph overhead" line covers about 25 timestamps, so about 12 timed passes; a 40-pass frame would cost about 0.16 ms. Measure on a many-pass frame; if it holds, time pass groups instead of every pass in `full`/`gate` modes, or ask whether wgpu adds a barrier around pass timestamps.
9. **CPU record time unverified at low load.** 32 passes record and submit in 0.37 ms p50, 3.8 ms p99 at load average 23 to 40 (target p99 <= 0.3 ms at load <= 8). The machine never got below load 20 during this work; rerun `rc-bench record` on a quiet machine before trusting either number.
10. **Vertex reuse.** The hardware raster pass draws non-indexed (384 vertex invocations per 128-triangle cluster). S1b's indexed instanced draw of the same terrain load (2.7 M triangles) took 0.234 ms vs our 0.35 ms for 2.45 M. When culling (0005) writes per-cluster indirect commands, use `multi_draw_indexed_indirect_count` with `base_vertex` = cluster vertex offset so the post-transform cache works, and measure.
7. **Selection ownership** with `streaming` (see Purpose).

## Log

- 2026-12-10: spec written (claude-agent-specs-b). S1b-dependent parts marked pending. M0 to M1.
- 2026-12-10: tasks 0002 to 0004 (claude-agent-render), crate `stw-render-core`, branch `render-core/0002-0004-gpu-context-graph-vis`. Experiments in `experiments.jsonl`, visuals 100 to 102 in `gallery/2026-12-10`.
  - **0002 GPU context and timer.** Headless reference device, llvmpipe software device, and windowed device (`examples/windowed.rs`, behind feature `windowed-example` so workspace builds do not pull winit; 240 frames presented on the desktop, no validation errors) all work. Timer: coverage 99.0% p50 on a 3-pass frame; overhead +0.78% p50 (+0.72% median of 16 paired A/B rounds), which is about 2 us per timestamp (open question 8).
  - **0003 frame graph v0.** Three-phase ordering, one wgpu pass per registered pass, transient pool with interval aliasing (test asserts it), dispatch guard (panic in debug, report in release). Unit tests for ordering and cycles; GPU tests for aliasing and the guard. The 32-pass CPU record target (p99 <= 0.3 ms at load <= 8) could not be checked: the machine stayed at load 23 to 40 (p50 0.34 ms, p99 2.3 ms).
  - **0004 visibility buffer.** Hardware raster path with vertex pulling and a 64-bit `InterlockedMax` in the fragment shader, resolve to `vis.depth` and `vis.material_id`, exact CPU reference rasterizer (8-bit subpixel snapping, antisymmetric tie rule). Mismatch 0 on fixed-clusters at 1080p and deterministic. Forcing the depth test before the fragment shader made the raster pass 5x faster on fixed-clusters (1.95 to 0.39 ms; depth complexity 57) and 4% faster on terrain, with no change in the buffer.
  - Spec changes: two required features added (Device and features); `vis.material_id` 0xffff means empty; `cull.draw_args` as the interim indirect argument buffer; ordering rule, aliasing limits and frame pacing written down.
  - Gotchas for the next agent: Slang `SV_VertexID`/`SV_InstanceID` break naga (use the `SV_Vulkan*` forms); `float3` in a structured buffer is 16-byte aligned in Slang's std430 layout (the header uses three floats); a short frame (under 1 ms) starves the GPU from a loaded CPU, so the bench adds a ballast pass and 6 frames in flight; coverage outliers (54% minimum, under 1% of frames) are most likely the desktop sharing the GPU between passes.
