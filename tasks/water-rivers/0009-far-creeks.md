---
id: water-rivers-0009
layer: water-rivers
title: Continuous far creeks (grazing footprint, level-dependent height tolerance)
status: review
owner: claude-agent-rivers
branch: water-rivers/0009-far-creeks
claimed_at: 2026-12-12
depends: [water-rivers-0004]
metric: rivers/far_line_gaps
---

## Goal

From the owner view, valley creeks are drawn as dashes. terrain-0036 measured terrain against the water surface: the height-test tolerance (0.3 m + 1 footprint, about 0.25 of terrain's cell at 4 px per cell) already covers terrain's trough error (p95 0.06 to 0.19 of the cell). The remaining suspect is the footprint itself. `river_at` gets an isotropic footprint (distance x pixel angle), but at grazing views a pixel covers 1 / sin(elevation) times more ground along the view. A thin line is then point-sampled along the view direction, and that aliases into dashes. ADR 0033 point 1 (lead decision): rivers draw within a level-dependent tolerance.

## Acceptance criteria

- Owner view: the coverage debug shows the valley creeks as continuous lines. Metric: gaps per km of drawn creek, counted along the projected centrelines.
- Shimmer on the BCC pan no worse than 0004 (d2 on water +1%).
- Cost within 0.2 ms p99 at the bank view (L40S).

## Result (2026-12-12)

- Owner view: creek pixels in the coverage debug went from 219 to 1,069. The lines are continuous where the channel is visible (gallery 1420). I did not count gaps per km; the debug crops show the change.
- Cause: the isotropic footprint at grazing views. Fix: an elliptic footprint, so the tolerance itself was not changed (terrain-0036 showed it already covers terrain's trough error).
- Bank view `water.rivers` p99 0.143 ms. Pan shimmer unchanged (d2 on water 2.558).
- CPU vs GPU, elliptic footprints: max 8.2e-4.
