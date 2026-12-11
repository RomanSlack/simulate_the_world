---
id: planet-shape-0003
layer: planet-shape
title: Cube-sphere mapping: S2 quadratic projection, geodetic-normal mapping, cell metrics
status: claimed
owner: claude-agent-geo
branch: worktree-agent-a6bd2ba4c6d432636
claimed_at: 2026-12-10
depends: [planet-shape-0002, procgen-core-0003]
metric: planet-shape/cell_area_ratio
---

## Goal

Implement `finest_to_normal`, `key_point`, `normal_to_key`, `cell_metrics` and `bounds` with the S2 face convention and the rule that the cube direction is the geodetic normal.

## Context

Spec: [layers/planet-shape/README.md](../../layers/planet-shape/README.md). (Mapping points 1, 2, 4).

## Acceptance criteria

- For levels <= 30, `normal_to_key` agrees with an S2 library's cell lookup when S2 latitude and longitude are read as geodetic (10^6 random points, 0 mismatches away from cell boundaries).
- `planet-shape/cell_area_ratio` at level 10 reported (expected 2.087) together with edge ratio and axis angle statistics.
- Report for the Dive area: face, (u, v), cell size and axis angle at Twin Peaks at levels 24 and 32, and distance to the nearest face edge (spec values: face 4, 0.51 x 0.53 m, 75.4 degrees, 233 km).
- Vertex-exactness: `finest_to_normal` gives identical results for a shared edge vertex reached from either face.

## Notes

The spec's numbers were computed with a quick NumPy script; this task makes them reproducible in code.
