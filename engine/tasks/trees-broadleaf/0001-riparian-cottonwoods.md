---
id: trees-broadleaf-0001
layer: trees-broadleaf
title: Valley View: riparian cottonwoods, box elder and willows along Mill Creek and the Jordan
status: claimed
owner: claude-agent-broadleaf1
branch: trees-broadleaf/0001-riparian-cottonwoods
claimed_at: 2026-12-11
depends: []
metric: judge set metrics vs riparian cottonwood photos; crown size and gap fraction vs measured
---

## Goal

Goal and scene: docs/goals/valley-view.md. Profile budget: ADR 0019 (24 FPS floor, 41.7 ms p99 on the 4070 SUPER, aim 33 ms). Standpoint 40.701214 N 111.858794 W, eye 1.7 m, heading 156, pitch 2 (`--stand 40.701214,-111.858794,156,2`), 2012-06-25 21:00 UTC. Render from the live engine (`apps/stw --stand ...`, added by valley-view-0001; until it lands, a fly path to the standpoint).

Spec the trees-broadleaf layer and grow Fremont and narrowleaf cottonwood, box elder and willow along the creeks in view, placed by ecology, live in the engine. Learn from trees-conifer (growth simulation, silhouette score) and S12c (raster cost).
