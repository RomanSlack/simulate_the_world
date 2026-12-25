# ADR 0113: Aspen groves by clone, with a season per clone

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** ecology, trees-broadleaf, trees-conifer (stand), grass

## Context

Quaking aspen covers about 190 km^2 of the area (BpS 10110) and was not drawn. What makes it
recognisable is the clone: stems of one age, one bark and one phenology, ending at a crisp
edge, visible from miles away as pale patches in summer and as gold ones in late September.
Every distance has to show the same groves.

## Decision

1. **Clones belong to ecology** (`src/clones.rs`, GPU twin `shaders/clones.slang`). A power
   diagram of jittered level-17 cells (about 70 m), warped by two octaves of integer lattice
   noise, gives each point a clone and a 32 bit trait word: phenology, autumn hue, stand age,
   density. 78% of the clones hold a closed grove, the rest are glades. The blended ecotone of
   the community field becomes a hard, wandering edge. Integers only.
2. **Season** (`shaders/season.slang`) is a function of the clone's traits and the day of year:
   share of leaves on the tree, fresh or mature, turned colour (gold, a few orange clones).
   Leaves turn and fall one by one. Neighbouring clones differ by up to 18 days in leaf-out and 24 in turning.
3. **Near** (inside 3 km): instanced stems on the single-leaf crowns of ADR 0094, one straight
   leader, white bark drawn by `shaders/aspen.slang`. A stem's appearance seed carries its
   clone's low 16 trait bits. Stems come from ecology's stand model (`stand`), in patches of one
   age, on blocks of the planet's lattice, so they do not depend on the camera. They root in
   soil (the rock field's word) on ground up to 40 degrees. Beyond 450 m a grove shows the share
   450/d of its stems, never under 35%, each at its true size. (Widening the rest to hold the
   cover was tried and made flat plates on white stilts.) Between 550 and 850 m a trunk, by then
   under a pixel, leaves the picture and its crown takes the deep form of a grove's edge. The
   leaves of such crowns are shaded for the neighbours that are not drawn.
4. **Far**: the stand shader evaluates the same clones per pixel, sets the June canopy albedo
   inside groves and applies the season. Full gold is the satellite's mean, 0.09, 0.05, 0.015
   (swarm lane autumn). From 700 to 1200 m it also closes the canopy behind the
   thinned stems.
5. Bigtooth maple, water birch and chokecherry share the season code (maple turns red).

## Alternatives considered

| Option | Why not |
|---|---|
| Clump archetypes of several stems | Stems float or sink on 30 degree slopes |
| Grove masks baked into the ecology pages | New data build; 4 m cells cannot hold a crisp edge |
| Season from the September albedo set | 30 m pixels, one date, no clone structure |

## Consequences

- Phenology ignores elevation for now (real groves run about 3 days later per 100 m).
- Aspen with mixed conifer (BpS 1061) still draws as the stand's mixed crowns.
- `community_species` hands a community to trees-broadleaf inside 3 km, as before.

## How we will know it worked

Blind photo reviews in `layers/trees-broadleaf/experiments.jsonl`. `ecology` unit test for the
grove share; GPU parity of the clone lattice is not tested yet.
