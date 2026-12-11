---
id: core-coords-0004
layer: core-coords
title: GPU-driven path: camera cell uniform and key-relative positions
status: review
owner: claude-agent-coords3
branch: core-coords/0004-camera-cell-stress-path
claimed_at: 2026-12-10
depends: [core-coords-0002, planet-shape-0004, procgen-core-0003]
metric: core-coords/precision_px_max_lateral
---

## Goal

Implement the camera-cell part of `CameraGpu` and show that positions computed on the GPU from integer key differences (no CPU per-node offsets) meet the 0.01 px guarantee. This is the precision prerequisite for GPU-driven terrain selection.

## Context

Spec: [layers/core-coords/README.md](../../layers/core-coords/README.md). (Precision model, point 3). S1's CPU selection cost 10 to 14 ms per frame, so selection must move to the GPU, and a GPU-selected node has no CPU-computed offset.

## Acceptance criteria

- `CameraGpu.cell` and `in_cell` filled every frame; reference level Lc chosen and justified with a measurement (start with 16).
- A compute shader places sample points for nodes it selects itself, using `planet-shape`'s `rel_offset`; the scene `coords-lateral-447` is re-run in this mode.
- `core-coords/precision_px_max_lateral` <= 0.01 px in GPU-driven mode, including a run where the camera crosses a cube-face edge.
- Documented: how the camera cell changes at face edges.

## Notes

If the camera crossing a face edge is hard, measure and report it separately rather than hiding it.
