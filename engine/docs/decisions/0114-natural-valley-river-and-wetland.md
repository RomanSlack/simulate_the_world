# ADR 0114: The valley river takes a natural course, and its wet ground is cut below the terrain in the view ray

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** `water-rivers` (new module `planform`, course of the Jordan River), `wetland` (new layer), `terrain` (its depth target becomes readable), `apps/stw` (three passes with `--rivers`), `grass` and `trees-broadleaf` (plants near water)

## Context

1. The baked Jordan River follows the present, straightened channel. The project shows the valley without people.
2. The terrain near the river is flat to within a few decimetres: the 10 m elevation data holds no banks. Water lay on the plain like paint.
3. No layer drew emergent plants, mud margins or still water smaller than a mapped lake.
4. Terrain geometry is built from quadtree patches shared by every layer. Cutting a 1 m bank into it means either sub-metre patches for 60 km of river or a new displacement path.

## Decision

1. **Planform.** `Rivers::naturalize` replaces the valley course by sine-generated (Kinoshita) meanders around the smoothed baked course, with wavelength and amplitude scaled by channel width, cut-off loops as oxbows, and a water profile that only falls downstream and stays under the plain. It is a pure function of the baked course, the terrain heights and integer hashes. The baked file is not changed.
2. **One wet field.** `WetField` holds, at 4 m, distance to the channel and to still water, both levels, the side of the bend, the ground, and marsh and meadow density. Placement (CPU) and shading (GPU) read the same bytes.
3. **Cut in the view ray.** `wetland.geometry` marches the view ray below the terrain to the cut bank, bar or basin and writes `vis.depth`. No patch is added. Limits: the silhouette of a bank cannot rise above the plain, and shadows cast inside the cut are approximate.
4. **Small G-buffer.** Banks and plants write albedo, normal and depth once. `wetland.ground` shades them before the water passes, so the river mirrors them. `wetland.plants` shades the plants again over the water. The graph orders passes by resource, so plants cannot write `vis.depth` after the water.

## Alternatives

- Sub-metre terrain patches along the river: correct silhouettes and shadows, but the patch budget is shared and the change crosses terrain, lighting and selection. The right end state for the nearest bank; not yet.
- Rebaking the river product: keeps one course for every reader, but hides an artistic hypothesis in a measured product.

## Consequences

- Everything that asks `Rivers` for the distance to water sees the new course and its oxbows.
- The measured present-day course remains available with `STW_WETLAND=0`.
- Three render targets of 20 bytes per pixel in total (40 MB at 1920x1080).
