---
id: s12c-forest-raster-renderer
layer: spikes
title: S12c, forest renderer change: rasterized needles near, capped mid-range, stand material from 1 km
status: review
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

## Result (2026-12-11, claude-agent-forest3)

Details in [spikes/s12c-forest-raster/README.md](../../spikes/s12c-forest-raster/README.md) and its experiments.jsonl (c00 to c14).

1. p99 per band, L40S, 1080p, S12b to S12c:
   - 16 km: 0.065 to 0.067 ms
   - 4 km: 0.064 to 0.065 ms
   - 1 km: 24.9 to 14.5 ms
   - 200 m: 85.0 to 24.5 ms
   - 30 m: 98.9 to 30.5 ms
   - 3 m: 52.5 to 35.0 ms
   - 0.3 m: 41.6 to 28.1 ms

   This is met as a measurement, not as the 5 to 10 ms milestone. The reference-machine run is for the lead to schedule.
2. 6 of 21 cases are within 3% (S12b re-rendered: 6), so **not met**. The worst case is -9.2%, so **no case is worse than 10% (met)**. The remaining misses are the far F material (6 cases) and the low-sun light-atlas bias.
3. Pop on resolved frames (8 fixed-jitter renders): p99 7.4e-2 abrupt and 4.25e-2 with fades, against the 1e-4 gate. Unchanged from S12b.
