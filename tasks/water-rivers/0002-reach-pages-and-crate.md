---
id: water-rivers-0002
layer: water-rivers
title: Crate stw-water-rivers, reach table and per-page segment lists for the engine
status: claimed
owner: claude-agent-rivers
branch: water-rivers/0002-crate-segments
claimed_at: 2026-12-12
depends: [water-rivers-0001]
metric: rivers.coverage_consistency
---

## Goal

Turn `reaches.gpkg` into what the engine reads: crate `stw-water-rivers` (reach table, `channel_at`, `distance_to_water_m`, `mouths`) and per-terrain-page segment lists (centreline segments with half-width, surface height, depth, velocity, reach id), plus the GPU layout and Slang `river_at` / `river_coverage`.

## Acceptance criteria

- Segment lists for the region under 50 MB; deterministic (byte-identical rebuild).
- Water surface along every reach chain never rises downstream (`rivers.surface_monotone` = 0 violations).
- CPU vs GPU `river_coverage` within 1e-3; coverage of a reach summed over a coarse footprint equals wetted area within 1%.
- Unit tests for `channel_at` and `distance_to_water_m` against the product.
