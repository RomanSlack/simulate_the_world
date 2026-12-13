---
id: weather-0005
layer: weather
title: Near-field wind particles and distant plume handoff
owner: Codex
status: claimed
branch: weather/0005-drift-particles
claimed_at: 2026-12-13T13:58:41-07:00
depends: [weather-0004]
metric: weather.snowfall/p99
---
Replace broad drifting patches near the viewer with independently moving
grains. Preserve distant representations. Test matched low backlight,
moving camera, performance and repeatability. Scope weather, apps/stw and the snow-ice contact fix in ADR 0061.
