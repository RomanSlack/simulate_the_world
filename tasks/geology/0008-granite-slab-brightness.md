---
id: geology-0008
layer: geology
title: Bright granite slabs on the Wasatch faces (valley views vv009, vv001)
status: claimed
owner: claude-agent-forest1
branch: geology/0008-granite-slab-brightness
claimed_at: 2026-12-12
depends: [geology-0004]
metric: bench/mountains vv009 and vv001 Y_p95 ratio (render / photo), target 0.9-1.1
---

## Goal

The valley photos' brightest mountain pixels are bare granite and quartzite slabs (Little Cottonwood stock at Twin Peaks / Broads Fork in vv009; Olympus quartzite in vv001). The live engine's rock is brown-grey and its contrast comes from shading, not albedo: vv009 Y p95 0.282 vs photo 0.380 (0.74), Y p5..p95 also low; vv001 p95 1.08 but chroma and pattern off.

## Context

Scorecard: `bench/mountains/run.sh vv009 NAME` (docs/goals/valley-mountains-vv009.md, valley-view-0004). Contact sheets: gallery/2026-12-12/1345, 1347. Haze at range is a separate gap (atmosphere agent); measure the slab gap on the near bins (9-16 km) and on Y p95 / p95-over-p5, not on mean chroma, so the two do not get confused. Rock albedo should come from measured data where possible (lithology map, NAIP or Landsat reflectance over mapped bare rock), not hand tuning.

## Acceptance

- vv009 and vv001 Y_p95 ratio within 0.9-1.1 and Y_p95_over_p5 within 10%, without pushing Y_p50 past 1.1.
- vv014 rock scores (valley-view-0003) do not regress.
- Gallery side-by-side; frame budget unchanged (L40S).
