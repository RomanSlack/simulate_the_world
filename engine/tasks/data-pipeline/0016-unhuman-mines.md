---
id: data-pipeline-0016
layer: data-pipeline
title: "Undo the mines: Bingham pit and dumps, Magna tailings, small dumps"
status: open
owner:
branch:
claimed_at:
depends: [data-pipeline-0007, data-pipeline-0009]
metric: pipeline/unhuman_holdout_rmse_m
---

## Goal

No mine is visible in the Natural Present (ADR 0004). Today the Bingham pit (1,330 ha, 1,250 m from rim to floor), its dumps and the Magna tailings are in the default terrain, and the pit walls are drawn as 401 ha of natural cliff.

## Context

Places, areas, what the engine draws and what was there before: `docs/research/unhumaning-mines.md`. Polygons: `python3 -I pipeline/studies/unhuman/mine_polygons.py OUT.geojsonl`. `data-pipeline-0007` builds the mask in general, `data-pipeline-0009` found how to fill a 59 ha pit. This task is the "large excavations and fills" that `pipeline/README.md` left for later.

## Steps

Each can ship alone; the first two need no new terrain.

1. **Mask of mine ground**, a first part of `data-pipeline-0007`: union of the two vector sources. The outline of the pit is missing there; draw it from the lidar or from NLCD 31 joined to the pit. OpenStreetMap (ODbL) may check it, not make it.
2. **Rock and colour.** In the mask, `build_rock.py` takes no rock from steepness, and `build_albedo.py` treats the ground as `HUMAN`. That also takes the mine out of the oak colour fit (15% of oak cells are NLCD 31). Changes in `geology` and `terrain`: agree with their owners.
3. **Pit and the dumps on the map.** Contours (50 ft, surveyed 1899 to 1900) of USGS PP 38 plate 1 to a surface, placed on undisturbed ridges, blended at the mask edge.
4. **Magna tailings.** A plane through the ring, with the roughness of `layers/terrain/tools/unhuman_floor.py`.
5. **Dumps off the plate, and the small dumps** of Alta, Brighton and Park City: the fill of `data-pipeline-0009`, with drainage.

## Acceptance criteria

- Rock share in the pit mask at most 0.05 (now 0.30; ring 0.01).
- Mean June albedo of Gambel oak changes by less than 2% when all NLCD 31 cells in the mask are left out (now 19% in red over all class 31 cells).
- Rebuilt pit against the plate's printed spot heights: RMSE at most 15 m, one contour; on undisturbed ridges of the plate, median error at most 8 m against today's terrain.
- No closed depression over 100 m^3 in the mask; streams of Bingham Canyon and Carr Fork run downhill to the valley.
- Slope median in the mask within 3 degrees of the ring.
- Before and after stills from the Valley View toward the Oquirrhs, and from above the pit.

## Notes

- The limits are proposals, not measured noise.
- The plate is in the public domain (US Government work, 1905). Its scan and the digitized contours are data: `$STW_DATA`, not git.
- Conifers of the district were cut before 1900 (PP 38), so the 1900 plant cover is not the natural one either.
