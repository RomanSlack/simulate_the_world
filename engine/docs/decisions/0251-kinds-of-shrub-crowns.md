# ADR 0251: A shrub crown is one of up to 20 kinds

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** `shrubs`; read by `autumn` (ADR 0130) and by the species tables in `docs/research/species/`

## Context

`shrubs` drew every crown outside the steppe as Gambel oak with a tone that runs toward maple. Real foothill
brush mixes oak, bigtooth maple, two mountain mahoganies, serviceberry, chokecherry, snowberry, ninebark,
elderberry, sumac, bitterbrush, rabbitbrush, willow, dogwood and rose, which differ in height, leaf, colour and
season. The lidar cover, the height classes and the measured canopy colour of each cell must stay as they are.

## Decision

1. A kind is one constant, `ShrubKind` (`src/kinds.rs`, values in `src/forms/` from the measured tables): sizes, leaf, reflectance, days, flowers or fruit, and
   its share of the canopy per community, elevation range and aspect. `src/table.rs` lists them.
2. The CPU turns the shares into rows of 64 slots: one row per community (6), 125 m elevation band (12) and
   aspect (3), for each of the 4 lidar height classes. Every 38 m cell of the cover grid holds a row number.
3. A crown reads its slot from 6 bits of an integer hash: its clone's for two crowns in three (as its height
   class), its own otherwise. `shrubs.surface` and `shrubs.near` read the same rows, so a crown is the same kind
   near and far. No float decides a kind on the GPU, except that the crown's position names its cell (float32
   error about 0.5 m in 38 m).
4. A kind's share within a height class is its share times the part of its height distribution in that class.
   Each row and class is normalised to unit mean height, unit cover and the base kind's mean colour: a kind
   divides what a cell holds and never adds to it (rule 4).
5. The kinds' colours of the day (leaves, autumn, flowers, fruit) are computed on the CPU when the day changes.
   Oak and maple (0 and 1) keep their summer colour there, because ADR 0130 turns them.
6. The tables sit behind the cover grid in the same storage buffer: no new binding.

Sagebrush stays out (`SAGE_ON` false; `sage` and `materials` own it). `STW_SHRUB_KINDS=1` turns the kinds on; the default is oak everywhere, as before.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Weights evaluated in the shader from slope and height | Near reads a height raster and far the depth buffer: they would pick different kinds at the thresholds |
| One crown lattice per species | Several times the crown walk, and the cell's cover would have to be split between lattices |
| Species from `ecology/data/composition.csv` alone | Its site descriptions list no maple, mahogany, serviceberry or chokecherry as shrubs; good for snowberry and bitterbrush, used as a check |

## Consequences

A new species is one constant. Outside the lidar box every crown is oak, as before. The tables cost about 75 kB and one
`u32` per cell (1 MB). Where crowns are under a pixel only the cell's mean shows, so the kinds' clone colours fade
with distance.

## How we would know we were wrong

A crown that changes colour or height between `shrubs.near` and `shrubs.surface`; a cell whose mean colour moves by
more than 1% when the mix changes (`mix::tests::a_mix_keeps_the_cell`); a blind critic who prefers plain oak.
