---
id: plant-motion-0004
layer: plant-motion
title: Measure what tree motion costs
status: open
owner:
branch:
claimed_at:
depends: [plant-motion-0001]
metric: frame/trees_broadleaf_ms
---

## Goal

On a shared GPU one binary read 1.8 to 7.0 ms, so the cost of tree motion is unknown. Time the grove (`wind/tools/clip.sh` cottonwood) with and without the wind on an exclusive GPU.

## Acceptance criteria

- Three alternating runs per variant with the GPU at full clock.
- If the tree pass costs over 1.5 times the base, a plan to reduce it.
