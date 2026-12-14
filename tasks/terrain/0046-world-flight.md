---
id: terrain-0046
layer: terrain
title: On-demand flight terrain and reflectance outside the Wasatch
status: claimed
owner: codex
branch: terrain/0046-world-flight
claimed_at: 2026-12-14
depends: [terrain-0011, valley-view-0034]
metric: flight/finest_measured_ground_spacing_m
---

Build a bounded local flight patch from measured public data for a launch point.
Use the existing height and albedo page contracts. Integrate via launcher Fly,
keep the Utah presets isolated and retain the global fallback when data is unavailable.
Exercise mountains, cities, coast, arid ground and southern hemisphere launch points.
Report coverage, startup, flight controls, cache behavior and visual failures.
