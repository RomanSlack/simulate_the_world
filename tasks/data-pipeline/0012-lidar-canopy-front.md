---
id: data-pipeline-0012
layer: data-pipeline
title: Lidar canopy product over the Wasatch front visible from the valley (Olympus to Little Cottonwood and Grandeur), with a canopy height histogram
status: claimed
owner: claude-agent-forest1
branch: data-pipeline/0012-lidar-canopy-front
claimed_at: 2026-12-12
depends: [data-pipeline-0011]
metric: share of front rock cells with measured tree cover; 2013 vs 2023 source step on overlap cells; held-out error of the prior for unmeasured cells
---

## Goal

Extend data-pipeline-0011 (Olympus massif, 20,540 rock cells, 62% valid) to the front seen from the valley: lat 40.555 to 40.735, lon -111.845 to -111.700, 77,875 geology rock/v2 level-18 rock cells (28,610 class 1) in 180 UTM 1 km tiles. Output `$STW_DATA/derived/geology/lidar_canopy/v2` on the pod, for geology to build the next rock field.

## Sources (3DEP EPT index, checked 2026-12-12)

- `USGS_LPC_UT_Wasatch_L4_2013_LAS_2016` (v1's source): reaches east only to about -111.74, the cause of v1's invalid cells.
- `NV_USFSR4_2_D23` (USFS Region 4, 2023): covers -111.825 to -111.70, 40.55 to 40.74. Fills the east.
- 2023 Salt Lake County: in 3DEP only as the 1 m DTM (already on the pod), not as an EPT point cloud.

## Method

v1's method (`lidar_canopy.py`), pod script `/workspace/lc2.py`, driver `/workspace/lc2_run.sh`: pass 1 the 2013 points on all tiles, pass 2 the 2023 points on tiles with any cell at 2013 coverage <= 0.5. 3 tiles in parallel, saved per tile, hard cap 2 h (lead, 2026-12-12). 2023 points use the 2023 DTM first. Noise classes 7 and 18 dropped.

New columns: canopy height histogram (rock1, for the shrubs layer, to split 3 to 6 m oak and maple thickets from conifers): shares of 1 m columns by highest multi-return height in 0.5-1, 1-2, 2-3, 3-6, >6 m. Sums equal shrub and tree.

## Acceptance

- cells.npz + index.json with a per-cell source column; count valid by source.
- 2013 vs 2023 step on cells valid in both (tree, shrub, bare: mean difference and RMS), reported as numbers.
- v1 windows 1 and 2 reproduced from the 2013 pass within 0.01.
- Then (lead): propose what unmeasured class 1 cells use instead of the solved cover (0.38, too dense wherever measured): a lidar-derived prior by community, aspect and slope fitted on v2, tested held out by tile.
