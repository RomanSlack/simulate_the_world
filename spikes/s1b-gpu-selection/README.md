# Spike S1b: GPU-driven selection and a compute rasterizer for tiny triangles

Throwaway code. Never imported by engine code. Task: [tasks/spikes/s1b-gpu-selection-and-micro-raster.md](../../tasks/spikes/s1b-gpu-selection-and-micro-raster.md). Starting point: [spikes/s1-live-geometry](../s1-live-geometry/README.md) (same terrain, camera path, generator, shading).

## Run

```sh
cargo build --release
../../tools/gpu-lock ./bench.sh                    # full set, about 4 min, writes ../../out/s1b/<tag>/ and pstate logs
./target/release/s1b-gpu-selection --target-px 4 --quick --tag dev   # quick check, about 10 s, no lock needed for visuals
python3 charts.py                                  # gallery chart and contact sheet (needs bench.sh and S1 baseline outputs)
```

Flags: `--target-px P` (screen-space error target, as S1), `--sel v1|v2` (traversal kernel, default v2), `--sw-px S` (send clusters whose cells are at most S px to the compute rasterizer; 0 = hardware only), `--reps N` (repeat selection and raster passes N times per frame to keep GPU clocks up; timings use the warm repeats; `--reps 1` gives the CPU cost of a real single-pass frame), `--ids` (colour compute-rasterized clusters by id), `--video`, `--quick` (2 repeats).

`bench.sh` also reruns the S1 binary (`../s1-live-geometry`) on the same machine state, with its own GPU power-state log, so the baseline is like for like.

## What it does

Per frame the CPU does only this: read back last frame's list of missing node keys, allocate pool slots for them, evict old nodes (CLOCK sweep over 16,384 slots per frame, at most 1,500 evictions), upload generation jobs and child-table edits, write camera uniforms, encode, submit. Everything else is on the GPU, in this order in one command buffer:

1. **Child-table scatter + generation** (compute): apply the CPU's slot edits, then generate new clusters exactly as S1 (one workgroup per cluster). The generator also writes each slot's anchor height, which S1 computed on the CPU.
2. **Selection** (compute, `select.wgsl`): level-by-level quadtree traversal, 21 levels, ping-pong node lists, one indirect dispatch per level. The traversal kernel writes the next level's dispatch arguments itself (`atomicMax` on the workgroup count), and two argument buffers alternate so a buffer is never both indirect source and storage in one dispatch. Per node: the S1 screen-space-error test with the same bounds (centre height from the same integer noise, recomputed on the GPU in f32), frustum culling of the four children at the parent, residency lookup through a child table (slot to 4 child slots), and output to an indirect draw list or a request list.
   - **No holes:** a node splits for drawing only if all its *visible* children are resident; otherwise it draws itself. Its children are still traversed as non-drawable "virtual" nodes, so the whole missing path down to the ideal cut is requested in one frame and arrives one frame later. The root is pinned.
   - **v1** uses one thread per node (four child height evaluations in series). **v2** uses one thread per child (four threads per node, reduction in workgroup memory). The levels are small and latency-bound, so v2 is about 2x faster.
3. **Draw**: `draw_indexed_indirect` from the GPU-written instance list (hardware), or, with `--sw-px`, part 2 below.

Camera path, resolution (1920x1080), terrain, LOD rule, 128 triangles per cluster, and shading are identical to S1.

## Results (2026-12-10, RTX 4070 SUPER, driver 580, Vulkan, final run under `tools/gpu-lock`)

GPU numbers are timestamp queries on warm repeats (4 repeats per frame). The GPU sat in P0 at 2,835 MHz median for the whole S1b set (power-state log, 278 samples, 274 at P0). CPU numbers come from a machine with load average 45 to 70 on 16 threads from unrelated work: treat them as upper bounds, and treat p99 as mostly scheduler noise.

### Part 1: GPU selection, 4 px target (the S1 configuration)

Stress segment (447 m/s at 100 m), p50 / p99:

| | S1 (CPU selection), rerun today | S1b (GPU selection) |
|---|---|---|
| CPU ms per frame | 11.5 / 34.2 (selection + residency only) | **0.53 / 2.1** whole frame: residency, uploads, encode, submit (`--reps 1`). Residency logic alone 0.08 / 0.20 |
| GPU selection ms | (on CPU) | **0.174 / 0.186** (v2); 0.400 / 0.406 (v1) |
| GPU generation ms | 0.034 / 0.040 | 0.015 / 0.019 |
| GPU draw ms (2.7 M triangles) | 1.01 / 1.16 | 0.234 / 0.249 |
| New clusters per frame | 192 / 259 | 192 / 259 |
| Clusters drawn | 21,551 | 21,406 |

All segments, S1b v2, 4 px:

| Segment | GPU selection ms p50 / p99 | Nodes visited p50 | GPU draw ms p50 / p99 | CPU frame ms p50 / p99 (`--reps 1`) |
|---|---|---|---|---|
| Descent 30 km to 100 m | 0.160 / 0.187 | 12,217 | 0.132 / 0.248 | 0.44 / 2.5 |
| **Stress** | **0.174 / 0.186** | 29,251 | 0.234 / 0.249 | **0.53 / 2.1** |
| Landing to 2 m | 0.200 / 0.220 | 38,564 | 0.309 / 0.351 | 0.51 / 1.7 |

### Part 1 at the 2 px target (4x the triangles)

| Segment | GPU selection ms p50 / p99 | Nodes visited p50 | New clusters p50 / p99 | Hardware draw ms p50 / p99 (triangles) | CPU frame ms p50 / p99 (`--reps 1`) |
|---|---|---|---|---|---|
| Descent | 0.166 / 0.209 | 41,927 | 500 / 1,182 | 0.32 / 0.90 (3.8 M) | 0.64 / 2.1 |
| **Stress** | **0.208 / 0.212** | 109,628 | 745 / 852 | **0.93 / 0.94 (10.4 M)** | 1.06 / 5.2 |
| Landing | 0.248 / 0.263 | 144,468 | 405 / 995 | 1.23 / 1.33 (13.7 M) | 0.76 / 5.3 |

At 2 px the pool (262,144 slots) fills during the stress segment and eviction runs about every other frame. CPU logic is 0.32 ms p50 on frames without eviction and 0.69 ms with (stress, `--reps 1`). The first version scanned all slots and sorted on eviction: up to 8 ms per eviction frame; the CLOCK sweep fixed that.

**Image check.** S1b frames match S1 frames at 50 to 62 dB PSNR (mean absolute difference 0.01 to 0.02 of 255) at both targets; frame 0 differs by less than one level in a million pixels (over 100 dB). Sky-coloured pixel fraction is identical to two decimals in every compared frame, so the GPU path adds no holes. The small differences come from f32 vs f64 bounds at split boundaries and the one-frame residency lag.

### Part 2: compute rasterizer for tiny triangles

wgpu 31 exposes everything needed on this machine: `SHADER_INT64`, `SHADER_INT64_ATOMIC_MIN_MAX`, `SHADER_INT64_ATOMIC_ALL_OPS` and `TEXTURE_INT64_ATOMIC` are all reported by the 4070 SUPER under Vulkan. The spike uses `atomic<u64>` in a storage buffer with `atomicMax` (only min/max without a return value are allowed by the MIN_MAX feature; naga enforces this).

Design (`swr.wgsl`): selection classifies each drawn cluster; clusters whose cells are at most `--sw-px` pixels and that lie entirely in front of the near plane go to a second list. A compute pass (one workgroup of 128 threads per cluster, grid-stride over the list) projects the 81 vertices into workgroup memory, then each thread rasterizes one triangle: 8-bit subpixel fixed point relative to the first vertex, integer edge functions, an antisymmetric tie rule so shared edges are watertight, and `atomicMax` of `(depth bits << 32) | (cluster << 7 | triangle)` into a 1920x1080 64-bit visibility buffer (reversed Z, so max is nearest). Triangles with a bounding box over 64 px are dropped and counted (zero occurred). A full-screen resolve pass decodes the id, refetches the three vertices, computes perspective-correct barycentrics, shades exactly like S1, and writes `frag_depth`, so it composites against the hardware-rasterized clusters through the normal depth test.

2 px target, stress segment, p50 / p99 (`--sw-px 4`: every cluster went to the compute path):

| | Hardware raster (S1b, warm clocks) | Compute raster: clear + raster + resolve | S1 as reported |
|---|---|---|---|
| Stress (10.4 M triangles) | 0.93 / 0.94 | **0.72 / 0.74** (0.012 + 0.530 + 0.178) | 4.4 p50 / 8.4 p95 (S1 README), 4.1 / 5.2 (rerun today) |
| Landing (13.7 M) | 1.23 / 1.33 | **0.89 / 0.99** (0.012 + 0.697 + 0.191) | 5.2 / 6.1 (rerun today) |
| Descent (3.8 M) | 0.32 / 0.90 | 0.39 / 0.71 | |
| 4 px stress (2.7 M) | 0.234 / 0.249 | 0.213 / 0.222 | 1.01 / 1.16 (rerun today) |

Compute-raster images match the hardware-raster images at 70 to 78 dB PSNR (mean absolute difference 0.001 to 0.003 of 255) at both targets, with the same sky fraction (no holes, no cracks beyond what hardware raster shows).

### The S1 draw numbers were inflated by GPU clocks

S1 reported 4.4 ms (2 px) and 1.04 ms (4 px) for drawing. S1b draws the identical instanced draw with the identical shader in 0.93 ms and 0.234 ms. The difference is the power state: S1 spends 13 to 75 ms per frame on the CPU, the GPU idles in between and never reaches full clocks even across 6 back-to-back repeats. Power-state log of today's S1 rerun (`pstate-s1.csv`, 200 ms samples): P3 in 513 of 552 samples, median graphics clock 660 MHz. S1b set: P0 in 274 of 278 samples, median 2,835 MHz. AGENTS.md already warns that idle GPUs lie; this shows that "repeat the pass within the frame" is not enough when the frame is mostly CPU time. The fix is a frame loop where the GPU is not starved, which GPU-driven selection gives for free.

## Verdict

- **Targets met at 4 px.** GPU selection 0.17 ms (target 0.5 ms), CPU 0.53 ms per frame p50 (target 1 ms), from 11.5 ms for S1's selection alone in the same session. Under the heavy unrelated load, CPU p99 is 2.1 ms; that tail is most likely the scheduler, not the work (residency logic p99 is 0.2 ms).
- **At 2 px** GPU selection is still 0.21 ms, but CPU p50 is 1.06 ms because about 750 allocations and up to 1,500 evictions per frame go through a hash map on the CPU. Moving slot allocation to the GPU (a free list in a buffer, which the design already permits) would leave the CPU with only uniforms and submission (about 0.45 ms today at 4 px: frame minus residency logic, mostly wgpu encoding and submission).
- **The tiny-triangle premise was mostly a measurement artifact.** With clocks up, hardware raster of 10 to 15 M triangles costs 0.9 to 1.3 ms, already under the 3 ms target. The compute rasterizer is correct, watertight, and 22 to 28% faster at 2 px (0.72 vs 0.93 ms at stress, 0.89 vs 1.23 ms at landing), 9% faster at 4 px stress, and slower in the descent at 2 px (0.39 vs 0.32 ms p50), where the fixed resolve and clear cost dominates a light frame. Worth keeping as the path for sub-pixel content (grass, leaves, far forests), where the gap should widen; not yet a must for terrain at 2 px.
- Total for this terrain at 2 px on GPU: selection 0.21 + generation 0.024 + compute raster 0.72 = **about 0.96 ms** at the stress case, against the 3.5 ms "generation + culling + visibility buffer" budget in ARCHITECTURE.md section 6.

## Limits of this test (read before trusting it)

- Same scene limits as S1: heightfield only, no cracks handling, no planet curvature, cheap content, no occlusion culling (terrain from 100 m up has little self-occlusion anyway; a hierarchical-Z pass would cut drawn clusters in valleys and at landing).
- The frame loop is synchronous (submit, wait, read back). Readback latency is one frame by construction, but a real engine needs ring-buffered readbacks. CPU frame time excludes the wait.
- Level-by-level traversal pays a fixed cost per level: 21 dependent dispatches. Selection still costs 0.11 to 0.13 ms at 30 km altitude with only 5,800 nodes visited, so the floor is about 0.1 ms. A deeper tree (planet plus objects) adds levels; persistent-thread traversal or starting from a cached coarse cut would remove most of it.
- The compute rasterizer has no clipping: clusters that touch the near plane, or whose triangles exceed 64 px, must stay on hardware. Classification uses the cluster's nearest-point cell size; a steep cliff inside a far cluster could still produce long triangles (counted as dropped: zero in this run).
- The resolve pass refetches vertices and recomputes barycentrics per pixel; with real materials the resolve becomes the material pass and its cost will be dominated by material work, not by this.
- 1 px targets were not tested (they need more than 262,144 slots and instances).
- CPU numbers were measured with load average 45 to 70 on 16 threads; S1's CPU numbers from earlier today were under similar load.
