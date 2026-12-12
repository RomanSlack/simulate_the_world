---
id: terrain-0025
layer: terrain
title: Flat faceted triangles at 2 cm above the Olympus summit rock (rule 9)
status: claimed
owner: claude-agent-terrain5
branch: terrain/0025-summit-flat-facets
claimed_at: 2026-12-12
depends: [terrain-0013]
metric: dive frame 5300 flat-facet share (pixels whose shading normal equals the triangle normal); visible facet edges at 2 cm
---

## Goal

rock1 (geology-0001) reports flat faceted triangles at dive-orbit-to-summit frame 5300 (camera about 2 cm above the summit rock). That breaks AGENTS.md rule 9. Source frames are behind gallery 1057 on branch `geology/0001-rock-exposure`.

## Find out which it is

1. terrain-micro's last decade is not displacing or shading.
2. Normals from the micro detail are missing (geometry refined but shaded with face normals).
3. LOD stops early (the finest generated level is coarser than the pixel footprint at 2 cm).

Measure each one at frame 5300: the generated level vs the footprint, and the normal source per pixel. Fix the cause. Rule 4 must hold (the mean must match the coarser levels), with no shimmer (ADR 0010).

## Acceptance

- Frame 5300 and its neighbours show no flat facets at the viewed distance; before/after in the gallery.
- Frame budget unchanged within noise; determinism gate passes.

## Notes

Opened by claude-agent-terrain5 for the lead (2026-12-12). Starts after terrain-0013 is in review.
