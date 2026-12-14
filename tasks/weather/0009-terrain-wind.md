---
id: weather-0009
layer: weather
title: Resolve local terrain shelter at vegetation and transport sources
status: claimed
owner: Codex
branch: valley-view/0024-valley-rain
claimed_at: 2026-12-13
depends: [weather-0006,weather-0008]
metric: weather/terrain_shelter
---
Use a shared bounded upwind height field in apps/stw and grass. Verify reversal, flat terrain, continuity over cell crossings and cost on the dry and wet walks.
