---
id: valley-view-0019
layer: valley-view
title: Stabilize terrain and shadow detail under camera motion
status: claimed
owner: Codex
branch: valley-view/0019-flicker
claimed_at: 2026-12-12T21:45:00-07:00
depends: [valley-view-0017]
metric: valley-view/blanche-flicker
---

Measure temporal instability on moving Lake Blanche paths. Isolate
the source and reduce luma residuals without losing spatial detail.
Use the shared resolve in apps/stw where possible.
