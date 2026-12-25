---
id: plant-motion-0002
layer: plant-motion
title: Moving grass as sharp as calm grass
status: open
owner:
branch:
claimed_at:
depends: [plant-motion-0001]
metric: plant-motion/shimmer_vs_reference
---

## Goal

Grass in wind is softer than calm grass even with `vis.motion`: thin blades cross and one pixel holds one vector. Try a tighter history clip where the vectors of neighbours disagree. `STW_TAA_MOTION=0` gives the old behaviour.

## Acceptance criteria

- Lower error against a reference made by averaging several `--taa off` runs with different `STW_REF_SPP`, with no more shimmer.
- No visible change in calm views.

## Notes

- 2026-12-25 (swarm-wind): existing settings do not solve it. Meadow, wind 5,-3, 1 s, against the mean of six runs (error, shimmer): default 7.67, 4.49; without the clip box at rest (`STW_TAA_REST=0,1`) 7.67, 4.49; full weight of the current frame from 8 instead of 24 px per frame (`STW_TAA=0.1,0.4,1.0,8`) 7.53, 4.44. All three are clearly softer than the reference. Likely cause, not proven: every pixel takes the vector of the nearest surface in its 3 by 3, so the ground between blades is dragged along with them.
