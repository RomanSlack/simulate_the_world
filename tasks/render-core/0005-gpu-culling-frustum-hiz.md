---
id: render-core-0005
layer: render-core
title: "GPU culling: frustum plus two-pass Hi-Z occlusion per cluster"
status: claimed
owner: claude-agent-render2
branch:
claimed_at: 2026-12-10
depends: [render-core-0004]
metric: render.cull_false_negative
---

## Goal

Cull cluster instances on the GPU (frustum, then two-pass hierarchical-Z occlusion as in Nanite) into `cull.visible_clusters` with indirect arguments.

## Context

Spec metrics; Karis 2021 (research 02). Coordinate with the S1b result: if S1b's selection kernel already culls, reuse it instead.

## Acceptance criteria

- `render.cull_false_negative` = 0 pixels vs a brute-force (no culling) render on `stress-1000mph-100m` frames 1300, 1800, 2299.
- Culling plus raster stays within `pass.render.cull_visbuffer` <= 2.0 ms p99 on the stress path with S1-style terrain at 4 px.
- At most 4 dispatches for culling per frame.
- Any reported timing taken through `tools/gpu-lock` with the GPU kept busy and the power state recorded (AGENTS.md).
- No em-dashes.
