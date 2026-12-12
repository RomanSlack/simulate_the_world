---
id: shrubs-0002
layer: shrubs
title: Crate stw-shrubs and the L2 clump pass at vv014
status: claimed
owner: claude-agent-shrubs1
branch: shrubs/0002-crate-and-clump-pass
claimed_at: 2026-12-12
depends: [shrubs-0001, materials-0008]
metric: shrubs/vv014_lower_de, shrubs/vv014_lower_tan_share
---

## Goal

Create `layers/shrubs` from the layer template (crate `stw-shrubs`) and its first pass, `shrubs.surface`. It draws S14b's L2 aggregate clumps (turbid ellipsoids, Kuusk hotspot, clump-correction tables) on a planet-fixed level-23 lattice over the rest, with cover from the lidar shrub share (field v19 `C.cover` until lidar_canopy v2) and oak bush canopy stand-in tones. The resolve composites it before the conifer stand.

## Acceptance criteria

- vv014 lower-slope Delta E (rows 65 to 92%) under 7 (now 10.2), tan share under 0.25 (now 0.50).
- The pass returns early off shrub pixels; fixed cost under 0.05 ms and full-thicket cost under 0.25 ms on the 4070 (shared-lock L40S numbers times the measured ratio until a timing run).
- Default view unchanged without the flag; clippy, tests, orbit_shots_check.
