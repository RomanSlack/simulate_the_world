---
id: water-lakes-0008
layer: water-lakes
title: "Un-human the lake inventory on the B0-B1 approach: reservoirs out, drained natural lakes back"
status: open
owner:
branch:
claimed_at:
depends: [water-lakes-0003, data-pipeline-0007]
metric: lakes.inventory_area_err
---

## Goal

The orbital and regional views must not show human lakes or miss natural ones. Remove reservoirs (Lake Powell about 400 km SE of Salt Lake City, Lake Mead, Flaming Gorge, and HydroLAKES lakes typed as reservoirs), and restore natural lakes that diversions dried or shrank (Sevier Lake, Owens Lake, and globally the Aral Sea at about its 1960 extent), each with a cited source for the natural extent and level.

## Acceptance criteria

- A reviewed list of every water body over 10 km^2 within 1,000 km of Salt Lake City with its class (natural, reservoir, natural but regulated, natural but drained) and source; global list of the largest human-changed lakes.
- For reservoirs: the terrain under them needs pre-dam surfaces (historical USGS maps or reservoir bathymetry); write the pipeline task for that if the data is not at hand, and render dry (no water) in the meantime.
- New metric `lakes.inventory_area_err`: total natural-lake area in the 1,000 km region vs the sum of the cited natural extents: <= 5%; added to the spec's Metrics.
- HydroLAKES licence verified and recorded in the catalog. No em-dashes.
