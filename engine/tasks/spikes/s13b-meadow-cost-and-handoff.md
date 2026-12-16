---
id: spikes-s13b
layer: spikes
title: S13b meadow cost and invisible handoff
status: open
owner:
branch: spikes/s13b-meadow
claimed_at:
depends: [spikes-s13]
metric: grass/gpu_ms_p99
---

## Goal

S13 (spikes/s13-meadow-*) works at E1 (0.76 ms, 10 to 2 km, luminance within 2.5% of brute force) but blade bands cost 3.3 to 8.1 ms p99 camera and 15.5 ms eye (2.0 ms grass budget), and the E0 to E1 handoff is 6 levels (gate 0.5). Most of the cost is rasterizing millions of sub-pixel blade strips.

## Try, measuring each as its own experiment

1. Compute rasterization or stochastic coverage splats for sub-pixel blades (S1b: compute raster 0.72 vs 0.93 ms at 2 px).
2. Move E1 closer (E1 below 300 m) once E1 gains per-pixel texture (structure tables already ray-cast from blades).
3. Handoff blend designed against ADR 0010 gates (0.5 levels per handoff, 2 cumulative).

## Acceptance

- Each band at most 2.0 ms p99 at 1080p, exclusive lock, clocks verified.
- Handoff at most 0.5 levels; popping under 2 levels in at least 98% of pixels.
- Luminance vs brute force within 3% mean at 1080p references.

## Lead (2026-12-11)

Paused WIP is on branch `spikes/s13b-meadow` (commit 1de57fa, pushed to origin): meadow cost and handoff measurements. Reopened for whoever continues it.
