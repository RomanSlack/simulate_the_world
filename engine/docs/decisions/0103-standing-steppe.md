# ADR 0103: The valley floor is a standing canopy, not painted ground

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** materials, ecology, water-rivers (read only), terrain (read only), grass (hand-off), apps/stw resolve

## Context

From a standing eye the valley floor 100 m to 15 km away read as motion blur. The cause is geometric. The materials pass and the grass canopy both put zero-mean noise on the ground surface. From 1.7 m, ground 100 m away is seen at about 1 degree, so everything painted on it is foreshortened about 60 times. The filtering was working; a correctly filtered pattern on that surface is still a smear. Real steppe does not smear because what the eye meets is upright.

## Decision

1. Beyond the drawn blades, on ground up to about 26 degrees (plants thin out from 18 degrees), the materials pass marches the view ray from the canopy top to the terrain through plants: sagebrush (0.30 to 1.0 m) and bunchgrass (0.24 to 0.62 m).
2. Plants stand on lattices of the cube-sphere integer grid, one plant kept inside each cell. Each stratum uses two lattices, the second turned by the 3-4-5 triangle so it stays exact in integers, because one lattice shows lanes along its cell edges. Which cells hold a plant is an integer comparison: a hash byte against a density byte baked on the CPU at 8.8 m nodes.
3. Density and colour come from ecology: `landcover.rs` turns the level-18 community states into shrub cover, moisture, salt and the share of the cell that is steppe at all, and wets the ground along the river network. Forest, woodland, chaparral, alpine ground, rock, water and everything off the map have no steppe.
4. Plant feet use one shared height grid around the camera (2.2 m nodes to 550 m, 8.8 m nodes to 2.2 km), filled from terrain's `height_at_key`. Ground heights taken per pixel tear the plants into horizontal slices.
5. Each stratum fades to its projected mean (Boolean canopy) before its plants fall under a pixel. Beyond that, stands and a 1 / sqrt(N) plant-count noise carry the variation.
6. A plant the ray hits is drawn whole, whatever part of the cell is steppe, so densities are shares of the whole cell.
7. A ray that skims a nearer rise is marched there first (16 samples of the grid find it), so crowns on the rise are drawn against the ground behind it.
8. A ray that runs out of steps goes on, up to eight times, before the canopy's mean stands in: on a flat, the mean showed as hard-edged olive strips.
9. A hill the 8.8 m nodes miss stands above the plants marched there. It keeps its painted detail until the grid is finer.
10. Near the eye the plants come in one by one (hash against distance), so none is half transparent.
11. Sagebrush stands in patches of one size (18 to 70 m). This is a design, no map was found. About a third of a salt desert is bare pan, shadscale stands on the rest.
8. It is shading only: no depth and no geometry.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Better anisotropic filtering of the ground noise | The result is still a pattern on a surface seen at 1 degree |
| Instanced shrub geometry to 3 km | Correct silhouettes and shadows, but about 0.1 to 0.2 shrubs per m2 is millions of instances; right for the near range, which `shrubs` owns |
| Displacing the terrain mesh | Same foreshortening unless displaced at plant scale, and it changes geometry another layer owns |

## Consequences

- Plants have no silhouette against the sky or in front of trees, and do not hide the sky, or ground past the grids, behind a ridge line.
- The community shares in `landcover.rs` are estimates from community descriptions, not plot data.
- The first frame fills the grids on the CPU (time printed at start); after that only the rows that come into range.
- materials now depends on ecology and water-rivers.
- Where `shrubs` draws real crowns on flat ground beyond 30 m, the two must agree on a hand-over distance: `Materials::sage_near` holds it, and it stays at 0 until those crowns are merged.

## How we would know we were wrong

- Shimmer in motion along the floor that the same path does not show with `STW_STEPPE=0`.
- The materials pass costing more than its budget slice at a low eye, where the rays through the canopy are longest. Measured by perf at c082f308 (L40S, exclusive, 1920x1080): +1.20 ms at vv009, +0.61 ms at vv001.
- A mean colour from the air that departs from the measured ground albedo.
