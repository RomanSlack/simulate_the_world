---
id: geology-0006
layer: geology
title: Calibrated sub-cell rock exposure (lidar bare vs canopy, fitted P(bare) elsewhere)
status: claimed
owner: claude-agent-terrain5
branch: geology/0006-subcell-exposure
claimed_at: 2026-12-12
depends: [geology-0004, terrain-0031]
metric: owner-view band-pass contrast at twin and lone (1-2 px up toward vv001/vv009, 8-16 px down toward 0.049 to 0.052)
---

## Goal

Rock on the Valley View mountains (10 to 25 km) should follow ribs and gullies instead of cell-sized blotches.

Measured on the owner view with `--rock` (terrain-0031):
- At twin, the 1-2 px band rises from 0.045 to 0.061 (vv001 0.064), but the 8-16 px band also rises from 0.068 to 0.072 (photos 0.049 to 0.052).
- At lone, the fine-band gap closes by only 3%.

Cause: M18 masks cover 54% of rock pixels at twin and 3% at lone. There is no 1 m DTM on disk at Lone Peak, so terrain has no level 23/21 pages there and build_rock.py writes no masks.

## Plan (lead, agreed with rock1 and forest1)

1. Labels, `$STW_DATA/derived/geology/lidar_canopy/v2/chm1m/`, from forest1's `chm_tile` (branch trees-conifer/0029): 1 m CHM of the 2013 lidar per 1 km tile. Bare means <= 0.5 m, canopy means > 3 m multi-return (ADR 0025 decision 7).
2. Fit P(bare | TPI and curvature at 7/15/30 m, slope, aspect) on 1 m DTM features, holding out spatial blocks. Report:
   - AUC;
   - calibration;
   - within-cell ranking skill against rock1's q = slope + 0.5 convexity;
   - the 2.4 m pattern's band spectrum against the measured label.
3. `build_rock.py` gets a flag and writes field v21 from v20's inputs:
   - mask scores come from the measured label where 2013 lidar exists and from the fitted P elsewhere;
   - features come from the 1 m DTM tifs directly, including UT_Wasatch_L4_2013 and StatewideNCentral_2020 x43y449 and x44y449 read as COG windows;
   - encoding is unchanged (STWRMK02); a short ADR 0025 decision note covers it.

## Acceptance

- Cell mean exactly f after masking (`tools/check_margins.py`).
- On the owner view at twin and lone, with `--rock` on both sides of the A/B:
  - the 1-2 px band moves toward the photos;
  - the 8-16 px band moves down toward 0.049 to 0.052. If it cannot, because f itself varies too much between cells, that is reported with the lidar comparison.
- No seam where the mask source changes (measured label, fitted P, no mask), at lone, twin and vv014. vv014 also compares the measured label against the held-out fitted P.
- Mask memory stays bounded: only cells with 0 < f < 1 within Valley View range.
- Scored on forest1's matched poses (vv001 at 23:21Z) when they land.

## Notes

- Ground returns are 3 to 13% sparser at crown tops (forest1), so DTM curvature under canopy may be biased. Features come from the same DTM product type on both train and apply.
- Pod disk had about 1.8 GB free on 2026-12-12.
