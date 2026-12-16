---
id: terrain-micro-0007
layer: terrain-micro
title: Antialiased block silhouettes
status: open
owner:
branch:
claimed_at:
depends: [terrain-micro-0005]
metric: silhouette-edge high-pass against the harness 8-jitter resolve
---

## Goal

Block silhouettes are stair-stepped in the live engine (gallery 981, both main and
terrain-micro-0005): one primary sample per pixel decides grain or background on the edge,
so the edge is a binary step. Pre-existing.

## Notes

- Measure: on the 981 frames (4700, 5300), the high-pass along silhouette pixels in a single
  sample against the 8-jitter resolve.
- Options: a coverage estimate from the miss distance (the ray's clearance above the grain at
  its closest approach, already near at hand in the per-grain Newton) blended with what lies
  behind; or the engine's TAA if it is accepted for this pass. Measure the cost.
