---
id: data-pipeline-0015
layer: data-pipeline
title: Lidar canopy cover on every front cell from 1,450 to 2,700 m (not only rock cells), for terrain-0033's albedo un-mix
status: claimed
owner: claude-agent-rock1
branch: terrain/0033-albedo-lidar-unmix
claimed_at: 2026-12-12
depends: [data-pipeline-0012]
metric: cells with measured cover; held-out tile bias of the prior fill
---

## Goal

terrain-0033 un-mixes the June albedo into open ground and thicket using lidar canopy cover per level-18 cell. data-pipeline-0012 (lidar_canopy v2) measured only the 77,875 geology rock cells. This task runs the same method on every land cell of the same front box (lat 40.555 to 40.735, lon -111.845 to -111.700) between 1,450 and 2,700 m.

## Method

forest1's v2 scripts with the cell selection widened: `pipeline/lidar_canopy/v3_tiles.py`, `v3_assemble.py`, `v3_prior.py` and the `v3_run.sh` driver, with output in `$STW_DATA/derived/terrain/lidar_cover/v1`.
- Cells come from `select` (3DEP 1/3 arc-second elevation at the cell centre).
- The two passes are the same as v2: 2013 Wasatch L4, then 2023 USFS D23 where 2013 coverage is 0.5 or less.
- One source per cell, with the source column kept. The prior (BpS, aspect, slope, rock class) fills cells without 2013 lidar, as in v2.
- Columns are the same as v2, including the height bins, so cover >= 2 m = h_2_3 + h_3_6 + h_gt6 (the NEON CHM definition used in terrain-0033).

## Acceptance

- cells.npz, cells_filled.npz, index.json and prior_report.json, with counts by source.
- Prior held out by tile: mean absolute tile bias of tree and bare reported.
- Hard cap 2.5 h of pod time.

## Known gap

NEON REDB (Red Butte, about 40.78 N) is outside the box, and the pod has no 1 m DTM north of y451. terrain-0033 therefore calibrates its end members on NEON's own CHM cover. A cross-check of 3DEP cover against NEON CHM cover needs the y452 DTM tile.
