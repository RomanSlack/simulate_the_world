---
id: data-pipeline-0007
layer: data-pipeline
title: Human-landform mask v0 for the Salt Lake Valley lidar area
status: open
owner:
branch:
claimed_at:
depends: [data-pipeline-0006, data-pipeline-0009]
metric: pipeline/human_mask_recall
---

## Goal

A versioned raster plus vector mask of human landforms over the lidar area: epoch differencing between collections, federal and state vectors (NLCD developed, UGRC roads/rail/canals, USGS USMIN mine features), and the geometric detector from the quarry spike.

## Context

Spec: pipeline/README.md, Un-humaning track. Quarry spike (`data-pipeline-0009`): epoch change catches recent digging only; the geometric detector alone over-flags natural ground (see that task's results for numbers). OpenStreetMap is ODbL and stays out of the `open` profile (research 03 section 5). Mine polygons (USMIN mine waste, Utah Geological Survey), with the command that fetches them: `docs/research/unhumaning-mines.md`; the mines themselves are `data-pipeline-0016`.

## Acceptance criteria

- `pipeline/human_mask_recall` >= 0.95 by area on a hand-labelled set of at least 20 features (pits, embankments, cut slopes, graded lots), labelled from NAIP in `bench/references/` only.
- False-positive rate <= 2% by area on the natural windows of `terrain-0007` (`pipeline/studies/roughness/windows.json`).
- Mask stored with a version id recorded in every build manifest. No em-dashes.
