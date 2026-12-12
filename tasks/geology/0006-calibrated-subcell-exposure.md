---
id: geology-0006
layer: geology
title: Calibrated sub-cell rock exposure (lidar bare vs canopy, fitted P(bare) elsewhere)
status: review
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

## Result (2026-12-12, terrain5)

Owner view, `--rock` on in every arm. Bands at 1-2 / 2-4 / 4-8 / 8-16 px:

| Arm | twin | lone |
|---|---|---|
| v20 | 0.061 / 0.055 / 0.063 / 0.072 | 0.030 / 0.029 / 0.034 / 0.037 |
| v21q (coverage: masks everywhere, ranked by q) | 0.062 / 0.056 / 0.063 / 0.072 | 0.030 / 0.029 / 0.034 / 0.037 |
| v21 (coverage plus placement: measured label + P) | 0.062 / 0.056 / 0.063 / 0.072 | 0.030 / 0.029 / 0.034 / 0.037 |

- **Coverage:** twin +0.0017 in the 1-2 px band, lone 0.
- **Placement:** 0 at both.
- **8-16 px:** unchanged, as expected. Masks keep each cell's mean, and the cell-to-cell spread of f (neighbour difference 0.139) is close to the lidar bare share's (0.123).

Why lone does not move:
1. The rock pass's footprint there is one 38 m cell or more, so it shows the cell's bilinear f and no sub-cell pattern. A minor-axis footprint (experiment, reverted) lifts twin's 1-2 px band to 0.069 and leaves lone at 0.030.
2. f itself misses the granite. Independent check against the 2018 Central QL1 lidar on 5,694 Lone Peak cells:
   - f mean 0.17 against a bare share of 0.66;
   - rank correlation of f with bare -0.31;
   - f is 0.03 on cells over 0.8 bare.

   The cliff-share term (q over 47 deg) excludes slabs and talus. Taking the cliff share from the 1 m DTM on cells without lidar pages moved f only from 0.168 to 0.174.

Other results:
- **Held-out fit (22 tiles):** within-cell IoU 0.611 for P, 0.549 for q, 0.564 for random. Calibrated within 0.03.
- **vv014:** measured-label placement (v21) and fitted-only (v21f) look alike, so there is no visible style seam between the two sources. Against q they scatter rock finely over bare ground (grass included), and the 2 to 8 px bands drop 8 to 13%. Not proposed as the default.
- **Rule 4:** fixed. Masks keep exactly round(256 f) sub-cells; the mask-vs-cell mean absolute error went from 0.0049 to 0.0002.

Next, for the far range:
- f for bare granite and talus: decision 7's measured bare share extended to the 2018 Central QL1 collection at Lone, or a rock label that is not cliff-only (geology-0008, forest1, granite).
- An anisotropic footprint in `geology.rock` for twin. It needs an ADR 0010 shimmer check.
