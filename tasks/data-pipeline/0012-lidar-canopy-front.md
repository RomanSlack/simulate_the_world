---
id: data-pipeline-0012
layer: data-pipeline
title: Lidar canopy product over the Wasatch front visible from the valley (Olympus to Little Cottonwood and Grandeur), with a canopy height histogram
status: review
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

v1's method (`lidar_canopy.py`), scripts in `pipeline/lidar_canopy/` (v2_tiles.py, v2_run.sh, v2_assemble.py, v2_prior.py; v1 scripts alongside): pass 1 the 2013 points on all tiles, pass 2 the 2023 points on tiles with any cell at 2013 coverage <= 0.5. 3 tiles in parallel, saved per tile, hard cap 2 h (lead, 2026-12-12). 2023 points use the 2023 DTM first. Noise classes 7 and 18 dropped.

New columns: canopy height histogram (rock1, for the shrubs layer, to split 3 to 6 m oak and maple thickets from conifers): shares of 1 m columns by highest multi-return height in 0.5-1, 1-2, 2-3, 3-6, >6 m. Sums equal shrub and tree.

## Acceptance

- cells.npz + index.json with a per-cell source column; count valid by source.
- 2013 vs 2023 step on cells valid in both (tree, shrub, bare: mean difference and RMS), reported as numbers.
- v1 windows 1 and 2 reproduced from the 2013 pass within 0.01.
- Then (lead): propose what unmeasured class 1 cells use instead of the solved cover (0.38, too dense wherever measured): a lidar-derived prior by community, aspect and slope fitted on v2, tested held out by tile.

## Result (2026-12-12, forest1; pod `$STW_DATA/derived/geology/lidar_canopy/v2`)

**Coverage.** 41 min, 3 workers, no failed nodes. Valid lidar on 23,353 of 77,875 front rock cells (6,997 of 28,610 class 1), all from 2013. 100 of 180 tiles have no 2013 points: the 2013 collection stops near -111.75 and has holes south of about 40.61. `NV_USFSR4_2_D23` has points only where 2013 already has them (its index polygon is a hull); it fills nothing. v1 windows reproduce: W1 325 cells, bare 0.667, tree 0.234; W2 bare 0.628, tree 0.265.

**2023 minus 2013 on 4,917 cells valid in both** (class 1, 1,275 cells, in brackets): tree +0.078 (+0.086), shrub +0.150 (+0.169), bare -0.228 (-0.256); RMS 0.10, 0.20, 0.26. Sources disagree far beyond ±0.05, so the product keeps one source per cell (2013 where valid) and a source column; never blended.

**Class 1 height histogram (2013):** 0.5-1 m 0.011, 1-2 m 0.048, 2-3 m 0.082, 3-6 m 0.149, > 6 m 0.097: 61% of "tree" is 3 to 6 m (other rock 0.153 / 0.112).

**2020 statewide (UT_StatewideNCentral_2020_A20).** Covers the gap (TNM: 1 km LAZ tiles 12TVK<E><N>, about 130 MB). Not obtainable inside the 1 h cap: rockyweb answered 429, then served 1.2 MB in 180 s (about 7 kB/s); the S3 mirror (prd-tnm) holds only metadata. Not run, so no calibration. Not yet: retry rockyweb later at low rate, or the state's own lidar host (UGRC), then calibrate on the 2013 overlap with held-out tiles before any use.

**Fallback: prior for the gap** (`v2_prior.py`): group means by rock class, LANDFIRE BpS, aspect quadrant and slope class (< 25, 25-40, > 40 deg; 3DEP 1/3" at ±20 m), fallback to class + BpS, then class (groups of at least 20 cells). Held out by 1 km tile (5 folds by tile hash), class 1 (6,997 cells, 46 tiles with 20+ cells):

| | mean bias | cell RMSE | per-tile bias p10 / p90 | mean abs tile bias |
|---|---|---|---|---|
| tree | +0.004 | 0.183 | -0.21 / +0.12 | 0.087 |
| shrub | +0.002 | 0.076 | -0.054 / +0.040 | 0.032 |
| bare | -0.005 | 0.210 | -0.16 / +0.21 | 0.104 |

The class mean alone gives cell RMSE tree 0.192, bare 0.220: the groups add little (5%). The prior gets the mean right (bias within ±0.01) but not the place: a held-out tile is off by about ±0.1 on average. Still far closer than the stand's solve (0.38 everywhere against a measured class 1 mean of 0.246).

**Filled product** `cells_filled.npz` (j, i, lat, lon, class1, source 2013 or 1 = prior, tree, shrub, bare, h_3_6, h_gt6): 23,353 measured, 54,522 prior (21,613 class 1). Gap class 1 prior mean: tree 0.247, shrub 0.133, bare 0.620.
