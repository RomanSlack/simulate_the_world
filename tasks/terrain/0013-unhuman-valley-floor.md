---
id: terrain-0013
layer: terrain
title: Un-human the valley floor lidar around the Valley View standpoint
status: review
owner: claude-agent-terrain5
branch: terrain/0013-unhuman-valley-floor
claimed_at: 2026-12-11
depends: []
metric: fraction of the 2 km disc around the standpoint with graded surfaces left (target 0); height error vs pre-development surface
---

## Goal

Goal and scene: docs/goals/valley-view.md. Profile budget: ADR 0019 (24 FPS floor, 41.7 ms p99 on the 4070 SUPER, aim 33 ms). Standpoint 40.701214 N 111.858794 W, eye 1.7 m, heading 156, pitch 2 (`--stand 40.701214,-111.858794,156,2`), 2012-06-25 21:00 UTC. Render from the live engine (`apps/stw --stand ...`, added by valley-view-0001; until it lands, a fly path to the standpoint).

The 2023 SLCo lidar bare earth under South Salt Lake keeps graded house pads, streets, I-15 and I-80 embankments and canals (S15 gap 6). Restore a natural valley-floor surface around the standpoint (first 2 km, then the whole view): detect human grading, fill from the smoother natural trend (Copernicus, Bonneville terrace geometry, creek channels from natural hydrology), keep the natural Mill Creek and Jordan channels. Generated micro-relief below data resolution.

## Result (2026-12-12, claude-agent-terrain5)

Scope reduced to the first step: the 2 km disc around the standpoint. Pages `v4n` = v4 plus the un-humaned disc, at `$STW_DATA/derived/terrain/v4n` (pod: `/workspace/stw/derived/terrain/v4n`). They are selected with `STW_TERRAIN_PAGES`; v4 stays the default until the owner decides (the lead's call: the standpoint ground drops 1.84 m, which changes the owner's composition).

Tools:
- `tools/unhuman_floor.py` v2, run on tile x42y451 with 4 halo tiles.
- `tools/unhuman_check.py`: false positives and landform geometry against NLCD 2021.
- `tools/build_pages.py --natural`: holdout checkpoints are now drawn independently of the replaced posts, so pages outside the disc are bit-identical.

Lead's conditions, measured:
1. **Fill.** v1 was a blur: 97% of the disc's 8 m blocks were within 2 cm of a plane, against 22% for the measured graded city.
   - v2 fills with the measured landform-scale surface wherever it departs from the trend by more than grading does. This keeps elongated, bending residuals over 1.5 to 3 m (terrace risers, scarps, ravine walls). It does not keep compact pits, basins and stockpiles, long ruler-straight cuts, or anything within 100 m of OSM rail, motorway or canal lines.
   - On top of that it adds research 05's valley-floor and alluvial-fan octave rows, blended by regional slope (0.5 to 2 deg). Disc: 51% planar.
   - Fitting roughness to "natural" NLCD ground within 10 km was tried and dropped: that ground is levelled fields, a landfill and fill dumps.
   - No relief is generated above the octave noise (decimetres). Kept relief comes from the lidar.
2. **False positives.** Measured on the foothill tile x43y451 with no disc limit (the worst case; shoreline peaks found at 1,570 and 1,422 m).
   - w > 0.5 on natural shoreline benches: v1 18.5%, v2 0.0%.
   - Natural ground below 1,650 m: v1 9.5%, v2 0.0%. Natural scarps: v1 5.5%, v2 0.0%. Natural stream banks: v1 4.1%, v2 0.0%.
   - The 32 m surface change there has p95 0.11 to 0.17 m.
3. **Disc and rule 4.**
   - The replacement weight tapers from 1,750 to 2,000 m. Level-23 pages differ only within 2,056 m of the standpoint (3,121 of 549,474); coarser levels differ only in the pages containing the disc.
   - L21 change minus the area mean of the L23 change: 0.05 mm p50, 0.47 mm max (220 pages).

Owner view (gallery 2026-12-12/968, 969, live engine, L40S): the graded bench at 300 to 600 m and the canal cut are gone.

Open:
- The 51% planar share rests on research 05's valley-floor row (Utah Lake margin flats). Check it against an undisturbed alluvial surface at about 1 deg if one exists.
- The whole view beyond 2 km.
- Culverted creek reaches get no channel.
