---
id: ocean-0007
layer: ocean
title: "Ocean coverage pages by connected flood fill over un-humaned terrain"
status: open
owner:
branch:
claimed_at:
depends: [ocean-0001, data-pipeline-0004]
metric: ocean.coast_iou
---

## Goal

Build the `ocean_coverage` page layer in the pipeline: per cell, the fraction of finest samples that lie below the sea surface (geoid) **and** are connected to the open ocean. Inland basins below sea level (Dead Sea, Caspian, Qattara, Death Valley) stay dry; coasts are where terrain and sea level meet. This touches `pipeline/`: coordinate with the data-pipeline owner.

## Acceptance criteria

- Flood fill from open-ocean seeds on GEBCO plus GLO-90 heights relative to EGM2008; area-weighted coverage pyramid (parent equals the mean of its children within one u8 step).
- New metric `ocean.coast_iou`: intersection over union of coverage >= 0.5 vs the Copernicus DEM Water Body Mask ocean class (cross-checked with ESA WorldCover water) on 20 coastal 1 x 1 degree tiles chosen by a fixed script: >= 0.97 (provisional), with polders and reclaimed land listed as expected differences.
- Report the Netherlands with and without dike removal (dikes block the fill; ocean spec Open question 4).
- Add the metric to the ocean spec's Metrics table. No em-dashes.
