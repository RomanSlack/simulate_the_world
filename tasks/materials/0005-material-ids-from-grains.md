---
id: materials-0005
layer: materials
title: Material ids per pixel (lithology of terrain-micro grains, soil vs rock on terrain)
status: open
owner:
branch:
claimed_at:
depends: [materials-0002]
metric: materials/luma_cv per class (rock vs soil pixels)
---

## Goal

One "talus regolith" material covers all ground in the spike. Give the detail pass a material id per pixel: the lithology of the grain terrain-micro hit (contract request: a spare channel in `terrain_micro.material` or a new R8Uint target), and soil matrix vs rock elsewhere. Until `vis.material_id` (render-core) and `geology` exist, this is the cheapest first id.

## Acceptance

- terrain-micro's contract change agreed in its README (or an ADR if it changes a published output).
- Per-class luma statistics reported on frames 4230 to 5100 (rock pixels vs matrix pixels); each lithology's mean albedo unchanged within 1%.
- Pop gate unchanged (1e-4).
