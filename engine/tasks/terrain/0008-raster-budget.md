---
id: terrain-0008
layer: terrain
title: Bring terrain rasterization to 0.7 ms at the stress case
status: open
owner:
branch:
claimed_at:
depends: [terrain-0004]
metric: perf/terrain_raster_ms_p99
---

## Goal

Reduce terrain drawing from S1's 0.8 to 1.1 ms (4 px, forward shading, no occlusion culling) to at most 0.7 ms p99 at the 447 m/s, 100 m stress segment, through occlusion culling and visibility-buffer output.

## Context

Spec: [layers/terrain/README.md](../../layers/terrain/README.md). (Budgets, Open question 6).

## Acceptance criteria

- `perf/terrain_raster_ms_p99` <= 0.7 ms at the stress segment, measured with warm clocks and a pipelined frame loop (not synchronous readback).
- `dive/terrain_px_error_p95` unchanged within noise (no buying speed with error).
- If 0.7 ms is not reachable, report the best number and the trade-offs measured (target px vs distance, culling efficiency).

## Notes

Coordinate with `render-core` for the visibility buffer and hierarchical-Z.
