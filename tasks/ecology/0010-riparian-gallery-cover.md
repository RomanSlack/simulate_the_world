---
id: ecology-0010
layer: ecology
title: "Riparian galleries: per-stand tree cover near the channel instead of a 13.5% landscape mean"
status: open
owner:
branch:
claimed_at:
depends: [ecology-0007]
metric: ecology/cover_err_pp for riparian communities (tree canopy cover within 30 m of the channel vs natural analog LANDFIRE EVC / GEDI cover)
---

## Goal

Inter-Mountain Basins Montane Riparian (community 12, BpS 11540) gives every cell 13.5% tree cover (q16 8847), so Mill Creek at the Valley View reads as a sparse scatter of cottonwoods (trees-broadleaf-0001: 14 trees per ha). Real Wasatch Front creek galleries look closer to closed canopy along the channel (lead's estimate 40 to 70%, unsourced; to be measured).

## What 13.5% is (ecology-0009 check, 2026-12-11)

- **Not dilution over a wide polygon.** Near the standpoint the BpS riparian strip along Mill Creek is 2 to 4 px (60 to 120 m) wide; interior distance p50 30 m, max 67 m within 2 km. It is the class value.
- **It is a landscape mean over succession classes.** `community_table.py` gives each class the midpoint of its upper-layer cover range times its reference share. The LANDFIRE model (11540_6_12_16_17, Aug 2020) has A Early (22%, herb/shrub), B Mid Open (51%, shrub 1 to 3+ m, "tall shrubs and small trees (cottonwood, aspen, conifer)", sapling max), C Late Closed (27%, tree, "mature, large cottonwood; conifer; etc. woodlands", large 21 to 33" DBH). Tree stratum = C only: 0.27 x 50% = 13.5%; class B's saplings count as shrub (33.8%).
- **50% is not a measured cover.** C's 0 to 100% range is the model's mapping rule (any tree cover maps to C), not a canopy statistic. The label says Closed.
- Model text: "a mosaic of multiple communities that are tree dominated, with a diverse shrub component"; "small to large linear features"; "require flooding and some gravels for reestablishment". Research 03: Clayton 1847 willows over 20 ft; Fremont cottonwood, box elder, willows, water birch on the valley reaches; README estimate of corridor width 50 to 500 m.

## Proposed change

1. Per-cell succession class from ecology-0007, with riparian classes ordered by distance to channel (C nearest the flowline, B next, A on bars), at the BpS reference proportions per reach.
2. Class C cover from natural riparian analogs (LANDFIRE EVC or GEDI L2B cover on never-developed riparian pixels in MLRA 028A and 047; evaluation data used to set a class statistic, as `ecology/cover_err_pp` already does), replacing the 50% midpoint.
3. Channel from the un-humaned hydrology (data-pipeline), not the urban DEM: ecology-0009 found the BpS strip 120 m (median) from the 30 m D8 channel in the city.

## Acceptance

- Tree cover within 30 m of the Mill Creek channel near the standpoint and over all AOI riparian reaches, before and after, vs analog cover with its spread.
- Community-level mean cover preserved within 1 pp (pyramid rule 4) or the change explained.
- trees-broadleaf stills at the Valley View before and after.
