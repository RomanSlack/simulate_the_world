---
id: render-core-0004
layer: render-core
title: "Visibility buffer (64-bit atomics) with the hardware raster path and a CPU reference rasterizer"
status: claimed
owner: claude-agent-render
branch:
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
