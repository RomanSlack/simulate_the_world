# ADR 0135. Plant shadows: one owner per distance, with the sun's real size

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** trees-broadleaf, shrubs, trees-conifer, apps/stw

## Context

One 2048 x 2048 sun depth map of 25 cm texels drew every plant shadow within
250 m, with leaves enlarged to 42 cm and an edge as hard at the end of a
shadow as at the stem's foot. Under a crown that gives blotches, not the round
sun images and soft edges that a 0.533 degree sun makes. Past 250 m broadleaves
cast nothing (audit-continuity gap 1).

## Decision

Each caster has one method per distance, and the methods cross-fade, so no
shadow is counted twice:

| Distance | Caster | Method |
|---|---|---|
| to about 45 m | trees, near shrubs, conifer twigs | fine sun map: 56 m wide, 2.7 cm texels, leaves of at most 6 cm |
| to 215 to 255 m | trees; oak and maple to 110 to 160 m, sage to 60 to 90 m | the 25 cm sun map |
| to 2.55 km | broadleaves | two rings of leaf optical depth (valley-trees, `far_shadow.rs`) |
| from 180 to 250 m on | mapped conifers | traced in the stand (conifer-b, ADR 0091) |
| beyond | far stands | the stand's own ground and gap terms |

Both depth maps are read by `plant_sun.slang`. A blocker d metres up the ray
hides the sun's disc only within 0.00465 d of the ray, so each sample is
weighed for the disc at its own blocker's distance. No separate blocker search
and no average blocker height: a low twig and a high crown over the same point
each get their own edge. Every texel within reach counts, and the map is
snapped to whole texels, so nothing crawls when the camera moves.

Another layer casts by drawing into both maps with the two projections
(`sun_projection`, `near_projection`). `shrubs.near` and the conifers' twigs
(ADR 0106) do. Both maps are snapped to whole texels from a point within 32 m
of the camera; snapping from the Earth's centre moves every edge at random as
the sun turns.

Ground receives from 2 cm up the ray on. A crown receives from 0.4 to 0.9 m on,
and from the far rings only leaves 8 to 16 m up the vertical, because its own
leaves already shade it.

`shrubs.surface` holds its own crowns' shadows and `light.sun_vis` in one radiance,
so the resolve cannot shade it by taller plants: scaling it darkens its sky light
too (tried: ground under firs and oaks went black). Not yet: `shrubs.slang` should
read the maps itself, for its direct light only.

## Who casts on what

Read from the code on 2026-12-24, after this change. F: fine map, C: 25 cm map,
R: rings, T: traced in the stand, S: statistics of the drawn canopy, none: a gap.

| Caster | Receiver | 10 m | 100 m | 500 m | 3 km |
|---|---|---|---|---|---|
| Broadleaves | ground, grass, shrubs | F | C | R | S |
| Broadleaves | broadleaf crowns | F | C | R, neighbours only | S |
| Broadleaves | mapped conifers | F | C | none | none |
| Conifers | ground | F | C | T | T, S |
| Conifers | conifer crowns | F | C | T | T |
| Conifers | broadleaf crowns | F | C | none | none |
| Oak, maple, sage | ground, themselves, trees | F | C, oak only | S | S |
| Grass, forbs | ground | contact march and the tuft's own shade | S | S | S |
| Any plant | rock, the bed under water | F | C | R, T | T |
| Any plant | water surfaces, wetland ground | none | none | none | none |

## Alternatives considered

| Option | Why not |
|---|---|
| Percentage closer soft shadows with an averaged blocker distance | wrong edge where low and high plants overlap, which is everywhere under a tree |
| One larger map | 2.7 cm over 512 m needs 19,000 texels a side |
| Ray traced shadows against leaf geometry | the reference to compare with, kept for lane raytrace |

## How we would know we were wrong

A sun image under a crown at height h should measure 0.0093 h / sin(elevation)
across. The mean light under a crown must not change where one map hands over
to the next (rings of 5 m, step under 5 percent). Reject if either fails, or if
the fine map costs more than 0.5 ms on the reference machine.

## Measured against these limits (2026-12-25)

RTX PRO 4500, shared card, indicative, median of 120 frames; not yet on the reference machine.

- Step between the maps (mean light, fine over 25 cm map, exposure taken out): owner-ground
  -1.0%, 5 m from a cottonwood +0.7%, straight under its crown +13.7%. **Fails** the 5 percent
  under a crown: the 25 cm map's 42 cm leaves close gaps that the fine map leaves open.
- Fine map cost: 0.42 and 0.77 ms at a cottonwood, 1.17 ms inside scrub oak, 1.56 ms among firs
  and oaks (twigs 1.07, shrubs 0.49). **Over** the 0.5 ms, unless the reference machine is two
  to three times faster. Next: cull casters behind the camera (fast-sunmaps).
- Resolve: +0.19 ms at owner-ground, +0.19 to +0.22 ms at trees and oak, +0.02 to +0.03 ms from the air.
