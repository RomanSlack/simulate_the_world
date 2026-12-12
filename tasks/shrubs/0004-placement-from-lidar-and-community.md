---
id: shrubs-0004
layer: shrubs
title: Placement from lidar heights and the community (oak, maple, mahogany, sage)
status: open
owner:
branch:
claimed_at:
depends: [shrubs-0002, data-pipeline-0012, ecology-0005]
metric: shrubs/vv014_lower_tan_share, shrubs/vv014_clump_band
---

## Goal

Read lidar_canopy v2's height histogram and ecology's community per cell: clump sizes from the 0.5-1, 1-2, 2-3 and 3-6 m classes, species from the community. The 3-6 m class counts as shrub in oak and maple communities (ADR 0031).

## Acceptance criteria

- Per-cell drawn cover within 0.03 of the lidar share (CPU twin over the HLS box).
- vv014 clump band energy (2 to 8 px, lower slopes) within 0.7 to 1.4 of the photo.
