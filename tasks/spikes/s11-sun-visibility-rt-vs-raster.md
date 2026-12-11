---
id: spikes-s11
layer: spikes
title: "S11: sun visibility from 1 km to a grass blade on live, wind-animated clusters: ray query vs raster cascades within 0.80 ms p99"
status: review
owner: claude-agent-light2
branch: worktree-agent-aad875f3b86118748
claimed_at: 2026-12-10
depends: []
metric: pass.lighting.sun GPU ms p99 per segment (including acceleration-structure maintenance); lighting.sun_vis_err; CPU ms per frame; acceleration-structure VRAM
---

## Question

The lighting-gi spec ([layers/lighting-gi/README.md](../../layers/lighting-gi/README.md), Decision 1) gives sun shadows for occluders between about 2 m and 10 km to two rasterized cascades at M2, with ray query as the upgrade. Both are unproven on our content, which is generated live, moved by wind, and seen at up to 447 m/s:

1. **Raster cost.** Two 2048^2 cascades re-rasterize every caster in them. Render-core measured 0.33 ms for 2.45 M terrain triangles; B4 adds trees and grass. Wind animation defeats page caching. Does sun visibility (cascades + contact shadows + horizon term + penumbra filter) fit **0.80 ms p99**?
2. **Ray-query cost on wgpu 31.** One shadow ray per pixel (2.07 M at 1080p), plus maintenance: wgpu 31 has no BLAS refit (`ALLOW_UPDATE` "currently unimplemented and will build as normal"), BLAS sizes and TLAS instances are CPU-side. Rebuilding wind-animated BLASes every frame and uploading TLAS instances from the CPU: does it fit 0.80 ms GPU and 0.15 ms CPU?
3. **Accuracy.** Which path matches a ground-truth sun visibility (256 disc samples per pixel) better, inside and outside penumbrae, and with what flicker?
4. **Optional, if 2 fails:** does `VK_NV_cluster_acceleration_structure` (exposed by driver 580.178.04 on the reference machine, checked with `vulkaninfo` on 2026-12-10) through `wgpu-hal` fix maintenance cost with GPU-written build arguments?

## Setup

A standalone wgpu + Slang program like S1, S1b and S8 (throwaway; `spikes/s11-sun-visibility/`):
- **Terrain:** S1-style clusters at 4 px (zero-mean octaves as in S7), heights relative per cluster.
- **Trees:** procedural firs at 0.08 per m^2 within 1.5 km, each a few 128-triangle clusters (trunk plus a cone of needle-clump cards made of real triangles, no alpha textures), 15 to 25 m tall.
- **Grass:** blades of 5 to 7 triangles at 1,000 per m^2 as geometry within 20 m of the camera, swayed by a pure function of (position, time); beyond 20 m a density field shadowed by gap fraction only (not measured here).
- **Camera path** in the `stw.path/1` format: (a) 1 km to 1.7 m landing on a slope at sun elevation 25 deg; (b) standing in grass, looking toward the sun (backlit) and away; (c) 447 m/s at 100 m AGL for 10 s (the `stress-1000mph-100m` stand-in from render-core-0005).
- **Arm A (raster, the M2 path):** two cascades fitted as in the spec, depth-only raster through a cluster cull, a 16-step contact-shadow march in depth, horizon term from a heightfield horizon map, PCSS-style penumbra from the 0.53 deg disc.
- **Arm B (wgpu ray query):** one BLAS per page of 64 clusters (static terrain and trees rebuilt only when a page changes), grass BLASes within 20 m rebuilt every frame, TLAS from the CPU; one ray per pixel at full and at half resolution with a cone-sampled disc direction and a small spatial or temporal filter; plus a variant with grass in the rest pose (no per-frame rebuild) to measure the error that causes.
- **Arm C (optional):** the same with cluster acceleration structures via `wgpu-hal`.
- **Ground truth:** the same arm-B acceleration structures traced with 256 disc samples per pixel and no filtering (history-free), at selected frames.

## Acceptance

- **Timings** per arm and per segment: GPU p50 and p99 for the whole sun-visibility work, split into acceleration-structure build, cascade raster, tracing and filtering; CPU ms per frame for TLAS upload and build encoding. Taken through `tools/gpu-lock`, GPU kept busy, graphics clock sampled every 100 ms (only P0 samples count, AGENTS.md), load average and desktop use recorded.
- **Accuracy:** `lighting.sun_vis_err` (fraction of receiver pixels with abs(V - V_ref) > 0.1) per arm per segment; penumbra width at a pole and a ridge vs 0.0093 d; flicker (consecutive-frame FLIP minus the ground-truth sequence's) for the filtered arms.
- **Memory:** acceleration-structure bytes per triangle and in total for each segment, with and without compaction.
- **Verdict, stated as pass or fail:**
  - Arm B (or C) becomes the default upgrade if, on every segment: p99 <= 0.80 ms including maintenance, CPU <= 0.15 ms, AS memory <= 256 MB, and `sun_vis_err` no worse than arm A.
  - Arm A stays the M2 path if it fits 0.80 ms p99 on every segment; if it does not, report which change closes the gap (one cascade plus longer contact shadows, half-resolution visibility, caster culling by sun-space Hi-Z) and its accuracy cost.
  - If neither fits, propose the budget change with numbers.
- **Write-up:** results in `spikes/s11-sun-visibility/README.md` with rerun steps; contact sheet (ground truth vs arms, error maps) in `gallery/YYYY-MM-DD/`; a journal entry; recommendation for lighting-gi Decision 1 and for the `wgpu-hal` question (ADR 0001).
- No em-dashes.

Result (2026-12-11): spikes/s11-shadows/README.md. Neither arm fits 0.80 ms as specified; B (wgpu ray query) rejected on CPU and memory; A stays with cached scrolling cascades. Claimed through the duplicate file `s11-shadows-rayquery-vs-cascades.md`.
