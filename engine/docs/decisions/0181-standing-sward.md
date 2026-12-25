# ADR 0181: Grass past the blades is a layer with depth, followed along the view ray

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** grass (`grass.canopy`, `grass.place`), and the reading of `grass.surface` in `apps/stw` (contract unchanged)

## Context

Explicit tussocks thin out from 22 to 54 m. Past them the canopy pass colours the ground with a Boolean gap fraction, and one far tuft of six wisps per 0.6 m cell stands on it to 285 m. The canopy has the right mean colour and no height. Seen from a standing eye the field therefore turns from upright plants into a painted sheet with single marks on it (TOP-FAULTS 9). In the wide field photos (East Butte series) the same distance shows rows of soft overlapping tufts, light on top and dark at the foot.

## Decision

1. `sward_over` (`layers/grass/shaders/include/sward.slang`) follows the view ray through the grass from 1.9 leaf heights down to the ground, from 22 to 285 m. It starts where the ray comes under that height, also over a rise with other ground behind it.
2. The layer's plants are the far tufts of `grass.place`: one per level-24 cell, with the same integer hash, so the same place, and the same growth field. No second placement.
3. 48 lattice rows, three cells each, constant trip count, no `break` or `continue`. From 46 m on one tuft stands for its group of 2 x 2, from 92 m on for 4 x 4. The others shrink away before the change, so nothing pops.
4. A tuft is a fan of strands with their own height and tone. Strands fade to their mean before they go under a pixel (ADR 0010).
5. Colour is the canopy pass's own mean, sun and sky parts apart. The layer only moves light within it: down the sun ray by depth under the top, over the flanks by the sun's side, and up in the tips against the sun.
6. Coverage goes into `grass.surface` r and g like that of blades, so the resolve treats both alike.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| More wisps as geometry | Overdraw grows with the square of the distance; blending order; each is one mark, not a tuft |
| The standing steppe's march (ADR 0103) for grass too | One hit per ray with a hard edge; right for bushes, grass is mostly partly covered pixels |
| Shell textures or fins | Layers show from the side, which is the only view that matters here |

## Consequences

Tufts over the skyline against the sky are not drawn by the layer (it writes no depth); 80 % of the far tufts stay for that, and because the layer alone lost every review. The ground under the layer comes from the 4.7 m grid of the far tufts, corrected at the pixel's own ground point; on a rise in front of far ground there is no such point and tufts can float or sink by the grid's error.

## What is known and what is not (2026-12-25)

Known: as a replacement for the far tufts the layer lost 5 of 5 blind reviews. Under 80 % of them, with tuft heights varied by .62 to 1.38, it won 3 of 3 narrowly (owner-lowsun, owner, valley-trees). In valley-trees the reviewer finds the old one a little better on the line itself, the fault this ADR is about. Steps between 10 m bands are still 4 to 19 % from 30 to 80 m in low sun.

Not known: time per pass, flicker on a walk, views from the air, and whether the varied heights alone would win without the layer. That last test comes first: it adds no pass. The layer stays off (`STW_SWARD=1` turns it on) until these are answered.
