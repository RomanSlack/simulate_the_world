---
id: terrain-0003
layer: terrain
title: GPU-driven quadtree selection and culling
status: claimed
owner: claude-agent-terrain2
branch: terrain/0003-gpu-selection
claimed_at: 2026-12-11
depends: [terrain-0002, core-coords-0004]
metric: perf/terrain_select_ms_p99
---

## Goal

Replace S1's single-threaded CPU selection (10 to 14 ms per frame) with GPU selection by screen-space error, frustum and horizon culling, 2:1 balance, and generation requests, using the camera cell from `core-coords`.

## Context

Spec: [layers/terrain/README.md](../../layers/terrain/README.md). (How heights are produced, point 8; Budgets).

## Acceptance criteria

- Same leaves as the CPU reference on 100 sampled frames (or a documented, bounded difference).
- `perf/terrain_select_ms_p99` <= 0.2 ms GPU and <= 0.2 ms CPU on the 447 m/s, 100 m stress segment.
- Neighbouring leaves differ by at most one level everywhere (needed by task 0004).
- Missed generation falls back to the nearest resident ancestor: no holes, fallback percentage reported.

## Notes

Incremental CPU selection is an acceptable fallback if it meets the same numbers; say which was built and why.
