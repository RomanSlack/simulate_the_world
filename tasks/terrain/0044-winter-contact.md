---
id: terrain-0044
layer: terrain
title: Stabilize near terrain and snow contact on the valley walk
status: review
owner: Codex
branch: terrain/0044-winter-contact
claimed_at: 2026-12-13T13:08:20-07:00
depends: [weather-0003]
metric: winter_walk/panel_pixels
---
Repeat grove-77 and 78. Locate the moving seams and test the fix across
both views. Save a replayable check and performance results. Scope
includes the app, terrain, snow, grass, launcher, lighting and front study.
Follow-up checks cover ridge flashes and advected wind snow. See ADR 0059.
