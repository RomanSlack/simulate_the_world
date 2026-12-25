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
