---
id: data-pipeline-0014
layer: data-pipeline
title: Fill the lidar canopy gap on the Wasatch front with the 2020 statewide collection (UGRC host), calibrated to 2013
status: open
owner:
branch:
claimed_at:
depends: [data-pipeline-0012]
metric: class 1 held-out tile bias of tree and bare (2020 calibrated vs 2013)
---

Low priority.

## Goal

data-pipeline-0012 measured 23,353 of 77,875 front rock cells (2013 Wasatch L4 only); the other 54,522 use a BpS / aspect / slope prior that is right on average but off by about ±0.1 per held-out tile. UT_StatewideNCentral_2020_A20 covers the gap (TNM lists 1 km LAZ tiles 12TVK<E><N>, about 130 MB each), but rockyweb throttled to about 7 kB/s (and 429) on 2026-12-12 and the prd-tnm S3 mirror holds only metadata. Try the Utah Geospatial Resource Center's own lidar downloads for the same collection.

## Method

`pipeline/lidar_canopy/v2_tiles.py` with a LAZ source (NAD83(2011) UTM 12N + NAVD88 Geoid12b, so no datum shift beyond the per-block ground median); stream one tile at a time, delete after use, save per tile; 2020 DTM first. Process about 30 tiles that 2013 also covers for calibration.

## Acceptance

- Per share (tree, shrub, bare, height bins), a calibration 2013 = a + b x 2020 fitted on the overlap and tested on held-out tiles (by 1 km tile hash). Use 2020 only if the class 1 held-out per-tile bias of tree and bare is within ±0.05; otherwise keep the prior and report both.
- One source per cell, source column kept (2013, 2020, prior); never blended inside a cell (lead, 2026-12-12: the 2023 D23 collection differed from 2013 by bare -0.23).
- Hard cap 1 h of pod time; check the pod balance first.
