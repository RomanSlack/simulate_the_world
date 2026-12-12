---
id: geology-0009
layer: geology
title: Square rock-cover patches visible from the valley (vv001)
status: open
owner:
branch:
claimed_at:
depends: [geology-0004]
metric: bench/mountains vv001 structure corr 4-16 px; visual (no cell edges at 15 km)
---

## Goal

From West Jordan (vv001, Olympus at 15 km) the live render shows light square patches with straight edges on the faces: the rock cover field's cells read as blocks (gallery/2026-12-12/1347, middle panel). The photo has no straight-edged patches. Remove the cell edges while keeping each cell's mean cover (rule 4).

## Context

terrain5 is building v21 rock masks now; check v21 first, it may remove the squares. Scorecard: `bench/mountains/run.sh vv001 NAME`; first run 4-16 px structure correlation 0.00, 16-64 px 0.23 (docs/goals/valley-mountains-vv009.md). Likely fixes: interpolate cover between cells with a measured-structure sub-cell split (slope, curvature, the lidar exposure where present) instead of a per-cell constant.

## Acceptance

- No straight cell edges visible at vv001, vv009 and vv014 (gallery crops at 2x).
- Cell means preserved within 2% cover.
- vv001 16-64 px structure correlation not lower than 0.23; frame budget unchanged.
