---
id: terrain-0032
layer: terrain
title: Lone Peak 1 m lidar height pages (Central QL1 2018 and StatewideNCentral 2020, x43y449 and x44y449)
status: open
owner:
branch:
claimed_at:
depends: [terrain-0013]
metric: owner view, lone box (x760-1100, y420-480): rock mask alignment with rendered ribs; 1-2 px band contrast
---

## Goal

Lone Peak (about 20 km from the Valley View standpoint) has no 1 m DTM in the terrain pages. `x43y449 2023 SaltLakeCo` is 24% valid and stops north of the peak, so terrain draws it from Copernicus GLO-30 at level 19.

geology-0006 builds sub-cell rock masks there from 1 m DTMs (USGS UT_StatewideNCentral_2020_A20 x43y449 and x44y449, plus UT_Wasatch_L4_2013 x43y449). If geometry and masks come from different sources, the rock pattern can sit beside the rendered ribs instead of on them (lead, 2026-12-12). This task gives both one source.

Measured 2026-12-12 (geology-0006), share of each 1 km tile with valid 1 m heights:

| Source | 435_4486 (Lone Peak) | 436_4487 |
|---|---|---|
| StatewideNCentral 2020 | 0.12 | 0.74 |
| UT_Central_QL1_B1_2018 | 0.95 | 0.36 |
| Both together | 1.00 | 1.00 |

2023 SLCo and the 2013 L3, L4 and L5 tiles have no data there. So the source is mostly **UT_Central_QL1_B1_2018** x43y449 and x44y449 (project tag 3, already named in `build_pages.py`'s checkpoint record), with the 2020 tiles where they reach. Check the geoid of the 2018 project (GEOID12B or GEOID18) from its project report.

## Work

1. Download the 2018 Central QL1 tiles from `.../Projects/UT_Central_QL1_B1_2018/TIFF/` and the two 2020 tiles from `https://prd-tnm.s3.amazonaws.com/StagedProducts/Elevation/1m/Projects/UT_StatewideNCentral_2020_A20/TIFF/` to `$STW_DATA/raw/usgs_3dep_1m/`. Each is about 180 MB. Desktop /data had 31 GB free and the pod 1.8 GB on 2026-12-12.
2. Add them to the data manifest with their sha256.
3. Add them to `LIDAR` in `layers/terrain/tools/build_pages.py` with geoid `us_noaa_g2012bu0.tif` and project tag 1 (the same project as x43y450).
4. Rebuild the level 23 and 21 pages for the new area.

## Acceptance

- New pages cover Lone Peak, with the feather to Copernicus at the outline and no step at the seam with the existing x43y450 pages: check `checkpoint_floor.py` and an owner-view still.
- On the owner view, rock masks (geology-0006 v21) lie on the rendered ribs at lone. Check this in the A/B with the geology field built on the same DTM.
- Frame budget and residency counts are unchanged beyond noise on the owner view and the dive.
