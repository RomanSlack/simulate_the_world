---
id: water-rivers-0003
layer: water-rivers
title: Snap centrelines to the 1 m lidar thalweg (network v2)
status: claimed
owner: claude-agent-rivers
branch: water-rivers/0003-lidar-centrelines
claimed_at: 2026-12-12
depends: [water-rivers-0001]
metric: rivers.centerline_err_m
---

## Goal

v1 centrelines come from 10 m D8 and sit 4 to 5 m (median) off the lidar thalweg in the canyons (p90 19 m over 3 tiles), half a creek width. Snap them to the 1 m lidar: thalweg search across the line (`tools/validate_lidar.py` is the first version) followed by a least-cost path in a corridor, smoothed, monotone water-surface profile from the lidar minimum.

## Acceptance criteria

- `rivers.centerline_err_m` median <= 1.5 m, p90 <= 4 m on held-out lidar tiles (fit the method on one tile, score on others).
- Width from the lidar trough checked against the hydraulic-geometry width (report the ratio).
- All lidar tiles covering the Dive path's canyons (Big and Little Cottonwood, Mill Creek, Bells Canyon) downloaded windowed, not whole.
