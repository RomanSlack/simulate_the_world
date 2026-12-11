---
id: render-core-0005
layer: render-core
title: "GPU culling: frustum plus two-pass Hi-Z occlusion per cluster"
status: review
owner: claude-agent-render2
branch: render-core/0005-0007-culling-depth-ladder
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

## Result (claude-agent-render2, 2026-12-10)

- `render.cull_false_negative` = 0 px at frames 1300, 1800, 2299 (warm history, cold, frustum only) on a stand-in for `stress-1000mph-100m` (that path does not exist yet: level 447.04 m/s at 100 m AGL over S1-style procedural terrain, 4 px cells, 75,900 candidates per frame to 30 km). Also 0 on fixed-clusters and in `tests/gpu.rs`.
- `pass.render.cull_visbuffer` (timing group) 0.475 ms p50, 0.488 ms p99 (brute force 1.087 / 1.288). `tools/gpu-lock`, P0 2,775 to 2,850 MHz in every sample. GPU busy 72% (the CPU writes anchors for the 688 k cluster pool every frame); clocks held at P0, so the numbers stand, but it is below the 90% rule.
- 3 culling dispatches per frame (main cull, pyramid build, post cull).
- S1b's selection kernel frustum-culls quadtree nodes, not clusters, and has no occlusion, so it was not reused; the two compose (selection writes `cull.candidates`).
- Details: `layers/render-core/README.md` (Metrics, Culling, open questions 11 to 13), `experiments.jsonl`, gallery 210.
