---
id: atmosphere-0013
layer: atmosphere
title: Valley View: sky, sun and haze from the valley floor indistinguishable from a photo
status: claimed
owner: claude-agent-sky7
branch: atmosphere/0013-valley-view-sky
claimed_at: 2026-12-11
depends: []
metric: sky ΔE2000 p95 vs reference sky; range contrast vs distance error
---

## Goal

Goal and scene: docs/goals/valley-view.md. Profile budget: ADR 0019 (24 FPS floor, 41.7 ms p99 on the 4070 SUPER, aim 33 ms). Standpoint 40.701214 N 111.858794 W, eye 1.7 m, heading 156, pitch 2 (`--stand 40.701214,-111.858794,156,2`), 2012-06-25 21:00 UTC. Render from the live engine (`apps/stw --stand ...`, added by valley-view-0001; until it lands, a fly path to the standpoint).

From the standpoint the sky, sun disc and aureole, the haze on the Wasatch (8 to 12 km), the Oquirrhs (about 15 km) and the Traverse Mountains (about 25 km), and the exposure and tone of the whole frame must match a photograph taken on a clear summer afternoon. This task may touch atmosphere, celestial and camera-optics (state each contract change; ADR if a contract changes).

## Acceptance

- Reference: measured or validated-model sky radiance for the date and time and the measured aerosol (AERONET or MERRA-2 AOD for the day if available, else Wasatch summer climatology) and photos of summer valley haze (the reference set, city masked).
- Sky ΔE2000 p95 against elevation and azimuth, ground direct and diffuse illuminance vs a clear-sky model, range contrast vs distance: before and after, every attempt in experiments.jsonl.
- Contact sheets render vs reference in the gallery each iteration. Cost in the Valley View profile and the Dive default unchanged or better.
