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
| to about 45 m | trees, near shrubs | fine sun map: 56 m wide, 2.7 cm texels, leaves of at most 10 cm |
| to 215 to 255 m | trees, near shrubs | the 25 cm sun map |
| to 2.55 km | broadleaves | two rings of leaf optical depth (valley-trees, `far_shadow.rs`) |
| from 180 to 250 m on | mapped conifers | traced in the stand (conifer-b, ADR 0091) |
| beyond | far stands | the stand's own ground and gap terms |

Both depth maps are read by `plant_sun.slang`. A blocker d metres up the ray
hides the sun's disc only within 0.00465 d of the ray, so each sample is
weighed for the disc at its own blocker's distance. No separate blocker search
and no average blocker height: a low twig and a high crown over the same point
each get their own edge. The samples are fixed in map space and the map is
snapped to whole texels, so nothing crawls when the camera moves.

Another layer casts by drawing into both maps with the two projections
(`sun_projection`, `near_projection`). `shrubs.near` does.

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
