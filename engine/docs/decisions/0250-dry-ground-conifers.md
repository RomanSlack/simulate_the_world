# ADR 0250: Limber pine and two junipers in the tree map

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** trees-conifer (stand: map, near library, shoots, far spires)

## Context

The tree map (ADR 0090) draws four conifers: Douglas fir, white fir, subalpine fir and Engelmann
spruce. The ground they do not hold in the Wasatch, windy limestone and quartzite ridges and the
dry foothill slopes, carries limber pine and junipers. Their outlines (round, broad, many-stemmed)
are what a spire cannot stand in for. FIA plots give them small shares inside the conifer
communities (limber pine 0.9% of the stems of the subalpine spruce-fir type 10550, Rocky Mountain
juniper 0.6% of the basal area of 10110), so where they stand matters more than how many there are.

A map cell stores the kind in 3 bits. Values 0 to 3 were the four conifers and 4 the snag.

## Decision

1. Kinds 5, 6 and 7 are limber pine, Rocky Mountain juniper and Utah juniper (`near::kind`). The
   first four and the snag keep their numbers, so nothing that names them changes. **The field is
   then full**: an eighth live kind needs another bit (the tint has 3 and could give one).
2. A mapped tree keeps its place, hash and vigour. A second roll of the same integer hash may turn
   a fir or spruce into a dry-ground kind (`map::dry_kind`), by elevation, aspect, convexity and
   rock. No tree is added or removed, so cover and draw count hold.
3. The crown's steepest edge near the top (`tip_slope`) is a number per kind, 0.4 for the spires,
   and more for round tops. The traced spires read the same table (test `spires_share_the_outline`).
4. Kinds with more than one stem grow in `shoots::grow_clump`: stems lean out from one foot, boughs
   end on the shared outline. Reference heights are per kind (`shoots::heights`).

## Alternatives considered

| Option | Why not |
|---|---|
| Append after `CONIFERS`, snag last | Moves the snag from 4 to 7 in three shaders that other lanes are editing |
| Own placement and pass for junipers | A second set of trees that the far spires, shadows and shrubs do not know |
| Junipers as shrubs | Right for low ones, wrong for trees of 4 to 8 m that are seen from kilometres away |

## Consequences

33 more archetypes in the near library (88 instead of 55). Pinyon-juniper communities still use the
stand's statistical round crowns, not the map. Pinyon and bristlecone pine have no kind.

## How we would know we were wrong

Blind comparisons that prefer the slopes without them, or a count of mapped kinds per elevation
band that leaves the range of the species tables.
