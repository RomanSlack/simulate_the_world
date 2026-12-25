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

1. **Planform.** `Rivers::naturalize` replaces the valley course by sine-generated (Kinoshita) meanders around the smoothed baked course, with wavelength and amplitude scaled by channel width, cut-off loops as oxbows, and a water profile that only falls downstream (a running minimum of the plain, less the bank height). Necks under 48 m are cut through. Each loop has one level, close under the ground around it, and loops that would climb a bluff are left out. It is a pure function of the baked course, the terrain heights and integer hashes. The baked file is not changed.
2. **One wet field.** `WetField` holds, at 4 m, distance to the channel and to still water, both levels, the side of the bend, the ground, and marsh and meadow density. Placement (CPU) and shading (GPU) read the same bytes.
3. **Cut in the view ray.** `wetland.geometry` marches the view ray below the terrain to the cut bank, bar or basin and writes `vis.depth`. No patch is added. Limits: the silhouette of a bank cannot rise above the plain, and shadows cast inside the cut are approximate.
4. **Small G-buffer.** Banks and plants write albedo, normal and depth once. `wetland.ground` shades them before the water passes, so the river mirrors them. `wetland.plants` shades the plants again over the water. The graph orders passes by resource, so plants cannot write `vis.depth` after the water.

5. **Exact waterline on slow reaches.** `rivers.slang` lets water stand up to 0.6 m above its level to hide survey error. Where the course is regenerated and the grade is under 0.2 to 0.5 % the banks are cut to the river's own level, so that margin is 0.06 m there.
6. **Great Salt Lake margin.** Colour and wetness by height above the lake level (-0.6 to 3.6 m), faded out 20 to 28 km from the camera. Terrain depth is kept.
7. **Other plants keep out.** Grass is masked where the wet field's own cover passes 0.45, and trees are not placed in water.

## Alternatives

- Sub-metre terrain patches along the river: correct silhouettes and shadows, but the patch budget is shared and the change crosses terrain, lighting and selection. The right end state for the nearest bank; not yet.
- Rebaking the river product: keeps one course for every reader, but hides an artistic hypothesis in a measured product.

## Consequences

- Everything that asks `Rivers` for the distance to water sees the new course and its oxbows.
- The old straight bed is still in the elevation data (median 1.1 m deep) and may read as a dry channel beside the new river.
- The measured present-day course remains available with `STW_WETLAND=0`.
- Three render targets of 20 bytes per pixel in total (40 MB at 1920x1080).
