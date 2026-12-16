---
id: terrain-micro-0005
layer: terrain-micro
title: Rock surface texture (owner: rocks are flat colours with no texture)
status: claimed
owner: claude-agent-terrain5
branch: terrain-micro/0005-rock-surface-texture
claimed_at: 2026-12-12
depends: [terrain-micro-0003]
metric: rock_texture A/B vs talus reference photos (bench/references, eval only) and per-block luminance variance vs photos
---

## Goal

The owner flew `--micro` on 2026-12-11 and said the rocks "have no texture, way too flat colours". Confirmed in live stills (gallery 895): each block is a flat facet with one uniform albedo, sharp polygon edges, no weathering, lichen, grain or colour variation, so blocks read as low-poly plastic.

Add procedural rock surface detail inside the ground pass, all from code and planet-fixed 3D noise (ADR 0009), prefiltered by footprint (ADR 0010) so it does not shimmer:
1. Surface micro-relief on each face (fractured-rock noise, small chips) as a normal perturbation, mean-preserving.
2. Albedo variation within a block from lithology (mineral grains, banding for quartzite), weathering rind darker on exposed faces, oxide stains; mean albedo per block unchanged so scale consistency holds.
3. Rounded or chipped edges instead of perfect polygon creases.
4. Lichen patches later with moss-lichen (not in scope).

## Acceptance

- Per-block luminance variance at 1 m and 0.3 m within the range measured on talus reference photos (method written down).
- Pop gate (ADR 0010) still under 1e-4; mean albedo per footprint unchanged within 1%.
- Cost reported (it must fit inside terrain-micro's budget work, terrain-micro-0004).
- Live-engine stills and a descent recording with `--micro`.
