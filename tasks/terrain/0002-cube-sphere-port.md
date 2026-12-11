---
id: terrain-0002
layer: terrain
title: Port S1 clusters to the cube-sphere with relative heights
status: review
owner: claude-agent-terrain
branch: terrain/0002-0005-real-wasatch
claimed_at: 2026-12-10
depends: [terrain-0001, planet-shape-0004, procgen-core-0005]
metric: terrain/normal_err_deg
---

## Goal

Move S1's GPU cluster generator from a flat root onto `CellKey` nodes on the ellipsoid, using `planet-shape`'s `rel_offset`, displacement along the geodetic normal, and heights relative to a node reference.

## Context

Spec: [layers/terrain/README.md](../../layers/terrain/README.md). (How heights are produced, points 4 to 6). Prior code: `spikes/s1-live-geometry/` (main checkout).

## Acceptance criteria

- Clusters of 8 x 8 cells at node levels up to 29 render on face 4 around Twin Peaks; CPU selection is acceptable in this task.
- `terrain/normal_err_deg` <= 0.5 degrees at the Twin Peaks summit (3,453 m) for levels 24 to 31 against an f64 reference; a negative control with absolute f32 heights shows the predicted +-6.5 degree noise at level 32.
- Vertex format at most 12 bytes per vertex (S1 used 32).
- Generation time per frame recorded on the S1 camera path transplanted to Twin Peaks.

## Notes

Keep S1's noise for now; data and zero-mean refinement are tasks 0005 and 0006.
