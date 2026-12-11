---
id: water-lakes-0002
layer: water-lakes
title: "Great Salt Lake natural level through the lakebed's datum chain, and its extent vs USGS tables"
status: open
owner:
branch:
claimed_at:
depends: [water-lakes-0001, data-pipeline-0003]
metric: lakes.gsl_area_err
---

## Goal

Turn 4,207.0 ft NGVD29 (plus the measured monthly cycle) into an ellipsoidal water surface that uses exactly the same datum chain as the USGS half-meter topobathymetric model (NAVD88, GEOID18, ITRF2020 at 2020.0 per the pipeline), and measure the resulting lake extent.

## Context

Water-lakes spec, Decisions 1 and 2. On the flat margins 1 ft of level is hundreds of metres to kilometres of shoreline. The NGVD29 to NAVD88 offset at the lake is not confirmed (Open question 2).

## Acceptance criteria

- NGVD29 to NAVD88 offset at the lake from the USGS "Great Salt Lake elevation datum corrections" file and NGS VERTCON, both reported; if they differ by more than 0.05 m, stop and record why.
- Level converted once in the pipeline, recorded in the build manifest's body table with its provenance.
- `lakes.gsl_area_err`: area at the level from the water coverage pages vs the USGS elevation-area-volume table at the same NAVD88 level: **<= 1%**. Also report volume, mean depth and the area at 4,197.2 ft (the measured 1991 to 2020 mean) for comparison, and replace the interpolated area (about 5,500 km^2) and volume in the spec with the table values.
- Shoreline sensitivity chart: area vs level from 4,195 to 4,212 ft, copied to `gallery/YYYY-MM-DD/` with a caption.
- Datum test by known-offset injection (pipeline rule), not by agreement with another product. No em-dashes.
