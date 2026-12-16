---
id: water-rivers-0002
layer: water-rivers
title: Crate stw-water-rivers, reach table and per-page segment lists for the engine
status: review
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

## Result (2026-12-12, claude-agent-rivers)

- Product `$STW_DATA/derived/water-rivers/bake/v1/` (`tools/bake_segments.py`): 155,467 segments, 4,361 reaches, 1,642 km, 14 mouths, 14.2 MB (< 50 MB), byte-identical on rebuild. One region-wide 64 m cell grid in an anchor tangent plane instead of per-terrain-page lists (the whole region fits the 16 MB VRAM budget).
- Surface monotone: 0 rising steps within chains; 62 of 2,011 junctions left as breaks where continuity would lift a tributary more than 2 m (2 in the owner-view canyons, 2.1 and 2.2 m).
- Coverage of a reach integrated at a 16 m footprint = wetted area within 1% (test); cell queries = brute force up to 45 m footprints.
- `channel_at`, `distance_to_water_m`, `coverage`, `mouths` with unit tests on the product (5 tests pass, clippy clean).
- NOT done: CPU vs GPU `river_coverage` within 1e-3. `shaders/river_surface.slang` compiles (slangc 2026.23.1); the GPU comparison runs in the first pod session of 0004.
