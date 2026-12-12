---
id: clouds-0017
layer: clouds
title: Vertical streak ghosts above the far horizon seen from above the cloud deck
status: open
owner:
branch:
claimed_at:
depends: []
metric: visual; high-pass energy in a band just above the horizon
---

## Goal

From 7 to 10 km over the Wasatch at 02:15 UTC (gallery 1192, cell 2, heading 205 pitch -10; also faint in heading 115), semi-transparent vertical streaks and columns rise above the distant cloud line. Find the cause (candidates: far-segment step aliasing at grazing rays through the global shell, reconstruct history, or the regional / global shell boundary from clouds-0011) and remove them.

## Acceptance

- Root cause stated. Repro: `layers/clouds/tools/above/stills.sh OUT "h205p10:40.701214,-111.858794,205,-10:50"`.
- Streaks gone at 1280x720 and 1920x1080, with no cost increase beyond noise, and orbit_shots_check passing.
