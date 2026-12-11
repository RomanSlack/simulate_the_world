---
id: s12c-forest-raster-renderer
layer: spikes
title: S12c, forest renderer change: rasterized needles near, capped mid-range, stand material from 1 km
status: claimed
owner: claude-agent-forest3
branch: spikes/s12c-forest-raster
claimed_at: 2026-12-11
depends: [s12b-forest-cost-and-stand-volume]
metric: spikes/s12_forest_ms_p99_per_band
---

## Goal

S12b showed the software tracer cannot reach budget: no band from 1 km to 0.3 m is within 25x of 1 ms (L40S: 1 km 24.9, 200 m 85.0, 30 m 98.9, 3 m 52.5, 0.3 m 41.6 ms p99). Replace the renderer, keeping S12b's accuracy wins.

## Lead decisions carried in (2026-12-11)

- Stand material from about 1 km out: adopted.
- S12b's light atlas (per-sun-direction visibility per voxel, no stored radiance) is allowed under ADR 0010 rule 4; measure and report its error (S12b: -6 to -14% at 30 to 200 m for low and back sun) and reduce it.
- Pop gate for sub-pixel elements is measured on temporally resolved frames (ADR 0010 amendment in progress).
- Realistic milestone: forest 5 to 10 ms per band on the L40S, then the reference machine; the final vegetation budget comes from the vegetation budget ADR.

## Approach (measure each, keep only wins)

1. Near (under about 30 m): rasterize needle and shoot geometry through a visibility buffer, or compute raster for sub-pixel needles (spike S1b and render-core-0004 precedent); hardware ray query only for shadows if it measures cheaper.
2. Mid (30 m to 1 km): a capped representation (crown shells or clustered impostor-free volumes with bounded march steps), rasterized where possible.
3. Far (over 1 km): S12b stand material.

## Acceptance criteria

1. Per-band p99 at 1080p on the L40S, before (S12b) and after, plus one reference-machine confirm run scheduled by the lead at night.
2. Mean luminance vs brute force within 3% in at least 14 of 21 cases (S12b: 7 of 21), no case worse than 10%.
3. Pops reported on temporally resolved frames.
