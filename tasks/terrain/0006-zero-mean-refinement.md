---
id: terrain-0006
layer: terrain
title: Procedural refinement below data with the consistency test
status: claimed
owner: claude-agent-sky5
branch: atmosphere/0006-orbit-limb
claimed_at: 2026-12-11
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

ADR 0009 (accepted): the octaves must use `gnoise3` at the planet-fixed base-surface point, not 2D face noise. `terrain-0002/0005` shipped a first refinement (research 05 power law times a slope factor) on 2D `gnoise`, isolated in `refine_noise` (`shaders/terrain.slang`) and `height::refine_noise` (CPU twin). The swap needs per-vertex base-surface offsets in ECEF axes (the face-local `rel_offset` at h = 0, rotated by the face frame, which is a signed permutation and therefore exact), the anchor's base point rounded to 2^-8 m units on the CPU, and the ECEF gradient projected onto the (I, J) tangents for the analytic normals. Meet the ADR's condition that a vertex shared by two nodes gets bit-identical inputs (anchor chosen canonically from the vertex, not per node).
