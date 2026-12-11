---
id: terrain-0006
layer: terrain
title: Procedural refinement below data with the consistency test
status: open
owner:
branch:
claimed_at:
depends: [terrain-0005, procgen-core-0006]
metric: terrain/consistency_height_bias
---

## Goal

Add zero-mean procedural octaves below the data level, modulated by data-derived slope and roughness, and add the consistency-contract test for terrain nodes.

## Context

Spec: [layers/terrain/README.md](../../layers/terrain/README.md). (How heights are produced, point 3; Outputs guarantee 4).

## Acceptance criteria

- Unit bench over 10^4 random nodes at every level plus nodes on the Dive path: `terrain/consistency_height_bias` <= 1% of node cell size and mean normal <= 1 degree.
- Negative control: S1's ridged construction fails the test (expected about +289 m at level 1).
- Refinement amplitudes come from a table (placeholder until task 0007 measures the lidar spectrum).

## Notes

Also check the data levels: the pipeline's pyramid must already pass this test.
