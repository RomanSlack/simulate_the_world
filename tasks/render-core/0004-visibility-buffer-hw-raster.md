---
id: render-core-0004
layer: render-core
title: "Visibility buffer (64-bit atomics) with the hardware raster path and a CPU reference rasterizer"
status: review
owner: claude-agent-render
branch: render-core/0002-0004-gpu-context-graph-vis
claimed_at: 2026-12-10
depends: [render-core-0003]
metric: render.vis_mismatch_frac
---

## Goal

Write `vis.buffer` (depth bits high, cluster and triangle id low) from the hardware raster path, resolve `vis.depth` and `vis.material_id`, and build the CPU reference rasterizer the bench uses to check it.

## Context

Spec: shared frame resources and cluster format. Burns and Hunt 2013; Bevy meshlets (research 02 section 2). Needs `SHADER_INT64_ATOMIC_MIN_MAX` (S2: device creation ok).

## Acceptance criteria

- Bench scene `bench/scenes/render-core/fixed-clusters` (10 k clusters, triangles 0.5 to 50 px) exists.
- `render.vis_mismatch_frac` <= 0.1% of covered pixels vs the CPU reference, edge pixels excluded.
- Same frame rendered twice gives an identical visibility buffer hash.
- GPU ms for the S1 4 px terrain case recorded in the scorecard for comparison with S1's 1.04 ms forward draw.
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.

## Result (claude-agent-render, 2026-12-10)

- Scene: `bench/scenes/render-core/fixed-clusters/scene.toml` (parameters) plus the generator `stw_render_core::scene::fixed_clusters`: 10,000 clusters, 1.28 M triangles, edges 0.5 to 50 px, 5 to 1,000 m, depth complexity 57.
- `render.vis_mismatch_frac` = **0** (0 of 1,443,839 compared pixels at 1080p; 629,761 edge pixels excluded). Max relative depth difference on matching pixels: 0.
- Same frame twice: identical FNV hash (`49c0d4f443fb41cd`).
- GPU ms at 1080p (p50 / p99): fixed-clusters raster 0.391 / 0.447, clear 0.016, resolve 0.049. S1's 4 px terrain load (synthetic heightfield, same camera height and pitch, 19,144 clusters, 2.45 M triangles, no culling): raster 0.349 / 0.394, whole visibility 0.42 / 0.47.
- Comparison caveat (the task's premise is stale): S1's 1.04 ms was measured at a 660 MHz GPU clock; S1b measured the same forward draw at full clock at 0.234 ms for 2.7 M triangles. Ours is about 1.5x that, most likely because the non-indexed vertex-pulling draw runs 384 vertex invocations per cluster instead of about 100 with an index buffer (README open question 10).
- Spec changes: forced early depth test (5x faster on fixed-clusters, needs `SHADER_EARLY_DEPTH_TEST`); `SHADER_INT64_ATOMIC_ALL_OPS` required because of naga's SPIR-V frontend.
- Conditions: `tools/gpu-lock`, P0 2,760 to 2,835 MHz all samples, GPU busy 97 to 99% (ballast pass), load 27 to 33; two other agents' compute processes appeared at the start and end of the run without the lock (results match two earlier locked runs within 1%).
