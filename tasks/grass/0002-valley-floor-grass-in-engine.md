---
id: grass-0002
layer: grass
title: Valley View: valley-floor grassland in the live engine
status: claimed
owner: claude-agent-grass1
branch: grass/0002-valley-floor-grass
claimed_at: 2026-12-11
depends: [grass-0001]
metric: judge set metrics vs natural-analog grassland photos; cover and height vs ecology
---

## Goal

Goal and scene: docs/goals/valley-view.md. Profile budget: ADR 0019 (24 FPS floor, 41.7 ms p99 on the 4070 SUPER, aim 33 ms). Standpoint 40.701214 N 111.858794 W, eye 1.7 m, heading 156, pitch 2 (`--stand 40.701214,-111.858794,156,2`), 2012-06-25 21:00 UTC. Render from the live engine (`apps/stw --stand ...`, added by valley-view-0001; until it lands, a fly path to the standpoint).

The foreground of the view is grass: pre-settlement valley-floor grassland (bunchgrasses such as bluebunch wheatgrass and Sandberg bluegrass on drained flats, basin wildrye 1 to 2 m on moist bottoms, saltgrass near wet ground, scattered basin big sagebrush), late June: partly green, partly curing. Put it in the live engine from the walker's feet to the far field, placed by ecology (ADR 0012), consistent across scales (rule 4) and with no flat surfaces (rule 9). Reuse what spikes S13 (meadow), S13b (cost and handoff), S8b (blade realism) and S14 (shrubland) learned. Write the grass layer spec first (grass-0001) if it helps, but the engine result is the point.

## Acceptance

- Stills from the standpoint at the feet, 10 m, 100 m and the far field: judge set metrics vs natural-analog grassland photos (ecology-0004 reference set, Antelope Island, Red Butte, similar), owner score.
- Wind motion optional; no pops while walking (pop gate).
- Cost in the profile and the Dive default unchanged when off.
