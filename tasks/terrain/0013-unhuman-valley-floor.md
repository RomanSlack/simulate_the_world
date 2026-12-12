---
id: terrain-0013
layer: terrain
title: Un-human the valley floor lidar around the Valley View standpoint
status: claimed
owner: claude-agent-terrain5
branch: terrain/0013-unhuman-valley-floor
claimed_at: 2026-12-11
depends: []
metric: fraction of the 2 km disc around the standpoint with graded surfaces left (target 0); height error vs pre-development surface
---

## Goal

Goal and scene: docs/goals/valley-view.md. Profile budget: ADR 0019 (24 FPS floor, 41.7 ms p99 on the 4070 SUPER, aim 33 ms). Standpoint 40.701214 N 111.858794 W, eye 1.7 m, heading 156, pitch 2 (`--stand 40.701214,-111.858794,156,2`), 2012-06-25 21:00 UTC. Render from the live engine (`apps/stw --stand ...`, added by valley-view-0001; until it lands, a fly path to the standpoint).

The 2023 SLCo lidar bare earth under South Salt Lake keeps graded house pads, streets, I-15 and I-80 embankments and canals (S15 gap 6). Restore a natural valley-floor surface around the standpoint (first 2 km, then the whole view): detect human grading, fill from the smoother natural trend (Copernicus, Bonneville terrace geometry, creek channels from natural hydrology), keep the natural Mill Creek and Jordan channels. Generated micro-relief below data resolution.
