---
id: valley-view-0001
layer: valley-view
title: Standpoint, walk mode, human FOV, baseline and comparison sheet
status: claimed
owner: claude-lead
branch: valley-view/0001-stand-walk
claimed_at: 2026-12-11
depends: []
metric: baseline stills and owner score 1-10
---

## Goal

Goal and scene: docs/goals/valley-view.md. Profile budget: ADR 0019 (24 FPS floor, 41.7 ms p99 on the 4070 SUPER, aim 33 ms). Standpoint 40.7036 N 111.8910 W, eye 1.7 m, heading 180, 2012-06-25 21:00 UTC. Render from the live engine (`apps/stw --stand ...`, added by valley-view-0001; until it lands, a fly path to the standpoint).

Add `--stand LAT,LON,HEADING[,PITCH]` and a walk mode (eye 1.7 m above the ground, 1.4 m/s, Shift to run, mouse look) and `--fov` to apps/stw; a `valley-walk` path for timing; render the baseline stills, a reference set in `$STW_DATA/refs/valley-view/`, and a render-vs-reference contact sheet in the gallery.

## Acceptance

- Walkable live at the standpoint; frame time shown.
- Baseline stills (south, southeast, southwest, down at the ground) in the gallery with the owner's first score.
