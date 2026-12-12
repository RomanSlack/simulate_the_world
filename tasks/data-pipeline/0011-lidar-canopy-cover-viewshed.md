---
id: data-pipeline-0011
layer: data-pipeline
title: Per-cell lidar canopy product (tree cover, shrub, bare share) over the Valley View viewshed from 3DEP point clouds
status: review
owner: claude-agent-forest1
branch: trees-conifer/0024-stand-on-rock
claimed_at: 2026-12-12
depends: [geology-0001, trees-conifer-0024]
metric: class 1 bare share and tree cover per geology level-18 cell vs lidar (residual); vv014 face crown fraction vs photo
---

## Goal

Publish, per geology level-18 cell (about 38 m, the rock field's grid) over the vv014 / Valley View viewshed, the measured vegetation structure from 3DEP point clouds: tree cover (> 3 m), shrub cover (0.5 to 3 m), bare share (< 0.5 m), all per map-view area. Geology takes the bare share as the rest class 1 f, and the stand (trees-conifer) takes the tree cover directly instead of solving it from the albedo.

## Why (measured 2026-12-12, forest1)

The class 1 rock fraction f comes from a spectral mixture with a shade member. On two lidar windows (3DEP Wasatch L4 2013 points minus the 3DEP 1 m DTM):

| window | cells | f (SMA) | lidar bare | lidar tree > 3 m | shrub |
|---|---|---|---|---|---|
| 1, west face of Olympus (lat 40.6590-40.6644, lon -111.7830 to -111.7759), overpass cos i 0.51 | 324 | 0.50 | 0.67 | 0.23 | 0.10 |
| 2, east-facing quartzite (lat 40.6487-40.6541, lon -111.7502 to -111.7431), cos i 0.87 | 54 | 0.66 | 0.63 | 0.26 | 0.11 |

A single calibration from window 1 (f + 0.167, cover x 1.385) misses window 2 by -0.19 on bare and +0.14 on tree (per-cell RMSE 0.27 / 0.20). The f bias depends on illumination at the 10:45 overpass (sub-30 m facets in shade on west faces go to the shade member), so a global SMA recalibration does not hold. Tree cover is similar on both faces (0.23 to 0.26).

## Method (from the two windows; scripts on the pod: /workspace/chm.py, hag.py, win2.py, hag2.py)

- Points: USGS 3DEP EPT `USGS_LPC_UT_Wasatch_L4_2013_LAS_2016` (public domain), EPSG:3857 with **ellipsoidal Z**. Classes only 1 (unclassified), 2 (ground), 7 (noise). Fetch nodes in parallel (8 threads: 99 nodes in under a minute), cache per node.
- Ground: the 3DEP 1 m DTM tiles terrain already holds (NAVD88), bilinear, vectorised; no TIN (a TIN over 1.4 M ground points took over 35 min).
- Datum: ground points sit about -16 m against the DTM (geoid height; -16.3 window 1, -15.8 window 2). Removed by the median ground-point height per 5 m block (ground median then 0.00, p5/p95 about +-0.3 m).
- Vegetation from multi-return points only: 52% of points above 3 m were single returns, mostly rock steps (without the filter "tree" cover rose with cliff share).
- **Epoch mix:** points are 2013, the DTM tiles 2013 to 2023 (window 1 and 2 used the 2023 Salt Lake County tile x43y451, the 2013 tile does not cover them). The block correction absorbs a steady offset, not real ground change between epochs (rockfall, slides); flag blocks with a large ground residual.
- Per cell: 1 m grid of the highest multi-return height, shares over the cell's 38 x 38 m.

## Acceptance

- Product over the viewshed's class 1 cells (and optionally every stand cell), written under `$STW_DATA` with an index (cell -> tree, shrub, bare, point count, epoch flag), never in git.
- The two windows above reproduced.
- Budget: pod time is limited; estimate cost from the window timings (window 1: 0.36 km2, 7.1 M points) before running.

## Result (2026-12-12, forest1, lead's go: Olympus massif, rock-bearing cells, cap 2 pod hours)

- Run: `/workspace/lidar_canopy.py` on the pod; box lat 40.615 to 40.685, lon -111.815 to -111.735; 49 tiles of 1 km (UTM 12N), 21,467 EPT nodes, 32 fetch threads, about 1 min per tile, 33 min total. Saved per tile (resumable).
- Output: `$STW_DATA/derived/geology/lidar_canopy/v1/` on the pod: `cells.npz` (columns in `index.json`: j, i, lat, lon, class1, f_sma, cliff, tree, shrub, bare, tree_unfiltered, coverage, ground_dev_max_m, ground_dev_gt1m_share, dtm_epoch, tile_offset_m; plus valid, flag_epoch_mix), `index.json`, `tiles/`.
- 20,540 rock-bearing cells, 12,680 valid (coverage > 0.5; the rest lie outside the 2013 point cloud). DTM epoch: 2013 for 5,028 cells, 2023 for 7,652. flag_epoch_mix: 650 cells (5%).
- Class 1 (4,980 cells): f_sma 0.417, bare 0.601, tree 0.258, shrub 0.141 (per-cell rms of bare - f 0.275). Other rock cells (7,700): tree 0.294, shrub 0.155, bare 0.551 (their f_sma 0.06 is a rock share from NDVI and cliff, not comparable with bare, which counts grass and soil).
- Windows reproduced: west 325 cells f 0.499 bare 0.667 tree 0.234 shrub 0.099; east 54 cells bare 0.628 tree 0.265 shrub 0.108 (within 0.004 of the window runs).
- Handed to rock1 (ADR 0025 decision 7, drafted at e7a10d3 on geology/0001-rock-exposure): C18.cover, class 1 f = bare where measured.
