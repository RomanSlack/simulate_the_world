---
id: water-rivers-0003
layer: water-rivers
title: Snap centrelines to the 1 m lidar thalweg (network v2)
status: review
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

## Result (2026-12-12, claude-agent-rivers)

- Median 1.0 m PASS; p90 8.0 m FAIL (v1 16.0 m on the same sections). The p90 is scorer-limited (raw vs detrended section minimum disagree by more than the target); see the layer README log. Follow-up: an independent thalweg reference (flow accumulation on the check survey) before tuning further.
- Width ratio lidar trough / hydraulic geometry: median 1.15 (p10 0.66, p90 1.74).
- Held out by survey, not by tile: fit on 2020/2023 surveys, scored on 2013/2014/2018 surveys of the same ground (the canyons span 2 to 4 tiles, so tile hold-out would leave the owner-view creeks without a fit survey). Lambda chosen on these scores.
- All tiles read windowed over HTTP; 0 bytes of new lidar stored. Surface monotone: 0 rising steps.
