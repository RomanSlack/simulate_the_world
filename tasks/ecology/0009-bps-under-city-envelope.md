---
id: ecology-0009
layer: ecology
title: "Distrust LANDFIRE BpS under the city where it falls outside its natural envelope (Gambel oak on the valley floor)"
status: claimed
owner: claude-agent-ecology4
branch: ecology/0009-bps-under-city
claimed_at: 2026-12-11
depends: []
metric: share of the Valley View 2 km disc assigned to communities outside their undeveloped elevation envelope (target near 0); community agreement with historical sources on the valley floor
---

## Goal

At the Valley View standpoint (docs/goals/valley-view.md, 40.701214 N -111.858794 W, 1,328 m) the field says Gambel oak shrubland (BpS 1098), so trees-broadleaf grew 35,000 oaks. Evidence from trees-broadleaf-0001 (journal 2026-12-11): BpS oak below 1,400 m covers 28.9 km2, 80% under developed NLCD (21 to 24) plus 3.2 km2 on NLCD 95 wetland; above 1,525 m 385 km2, only 5% developed. Research 03 puts the valley floor (1,285 to 1,370 m) in grass and sagebrush with riparian corridors and oak from about 1,525 m. communities.csv: 1098 elevation p5 1,321 m, flat-ground p50 1,401 m. BpS Remap likely reads present urban tree canopy.

Fix in ecology (README rule 2 fallback): under NLCD developed or cultivated land, where a BpS class lies outside its natural envelope (estimated from undeveloped pixels of that class: elevation, slope, aspect, moisture), predict the community from environment instead, or downweight that class. Expected result at the standpoint: montane or basin sagebrush steppe / bunchgrass, no tree stratum, riparian along Mill Creek about 1 km south.

## Acceptance

- Envelope method documented with numbers; before/after maps of the 2 km and 10 km discs; share of out-of-envelope assignments before/after.
- Rebuilt field crops (including `$STW_DATA/derived/ecology/field/v1/valley`, used by trees-broadleaf and grass) with a version bump; consumers notified.
- Live-engine stills at the owner's camera with `--trees --grass` before/after in the gallery.
