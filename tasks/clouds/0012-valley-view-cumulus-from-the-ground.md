---
id: clouds-0012
layer: clouds
title: Valley View: fair-weather cumulus seen from the valley floor
status: claimed
owner: claude-agent-clouds6
branch: clouds/0012-valley-view-cumulus
claimed_at: 2026-12-11
depends: []
metric: cloud cover and base height vs ERA5 21 UTC; judge score of cloud crops vs cumulus photos
---

## Goal

Goal and scene: docs/goals/valley-view.md. Profile budget: ADR 0019 (24 FPS floor, 41.7 ms p99 on the 4070 SUPER, aim 33 ms). Standpoint 40.701214 N 111.858794 W, eye 1.7 m, heading 156, pitch 2 (`--stand 40.701214,-111.858794,156,2`), 2012-06-25 21:00 UTC. Render from the live engine (`apps/stw --stand ...`, added by valley-view-0001; until it lands, a fly path to the standpoint).

Scattered summer cumulus over the valley at 15:00 MDT that look real from the ground: rounded, sharp sunlit tops, darker flat bases at the measured base height, silver lining near the sun, cloud shadows on the ranges. S15 found the current clouds read as stacked flat slabs with vertical walls from the ground (2D coverage extruded by a profile; erosion fades at km footprints). Fix the density model for this view, using ERA5 for 2012-06-25 21 UTC (ingest that hour) for where and how much, and generated detail below it.

## Acceptance

- Cover fraction and base height in view vs ERA5 (and vs the ISCCP or GOES record for the hour if reachable).
- Judge set metrics on cloud crops vs a set of real fair-weather cumulus photos; contact sheets in the gallery.
- Cost within the Valley View profile slice (ADR 0019), Dive default not regressed; clouds-0003 path-traced references used where they apply.
