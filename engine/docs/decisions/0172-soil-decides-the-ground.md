# ADR 0172: Soil depth decides what covers the ground between the rocks

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** geology (new `soil` window, `geology.ground`, `geology.ground_tone`), shrubs, the app resolve

## Context

Domes on Mount Olympus end in a clean line, with a smooth tan collar around the rock (TOP-FAULTS 6). The cause is in the readers, not in the rock mask:

- `shrubs.surface` draws nothing on a cell of rest class 1 (conifers over bedrock).
- The app resolve paints the ground of cells with much rock one constant, (0.150, 0.124, 0.076).

On a 3.7 km square around the west face, 34% of the ground is class 1. By the 2.4 m lidar masks 39% of that is not rock, so about 13% of the mountain is that one flat tan, up to the 38 m vote where the class ends.

## Decision

1. `stw_geology::soil` computes, per level-20 cell (9.5 m) of a 19.6 km window around the camera, from the height pages only:
   - **soil depth** in steady state: production `P0 exp(-h / H0)` against creep `K S / (1 - (S / SC)^2)` (Heimsath 1997, Roering 1999) and wash, and on slopes over 35 degrees no more than roots hold;
   - **wetness**: the area draining through the cell, within 32 cells;
   - **rubble** rolling down from steep bare ground above, along the steepest way;
   - **sun load** of the slope.
2. `ground_shares.slang` turns them into shares of gravel, bunchgrass, low shrub and brush. The edges between them are frayed by noise at cells of 19 m to 7 cm, each gone before it is a pixel wide (ADR 0010).
3. The rock pass publishes the shares and their colour over the colour of their local mean. The resolve and the shrubs read them. Low cover is also drawn on class 1 cells where the table has soil.
4. The same noise moves the outcrop edge in the rock pass (`soil_margin`, up to about 7 degrees of slope margin per unit of noise, mean -1.5), so soil laps over rock and rock comes through. The mean shift was set by reasoning, and the change in drawn rock share is not measured.
5. Measured data on disk is not changed. The lidar canopy sets how much brush a cell has and where thickets stand. A first version moved thickets to deep soil. It was removed because near crowns (`near.rs`) could not follow and would jump at the hand-over. The measured albedo sets the mean, the table multiplies a ratio on it.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| A cover pass over the terrain colour (ADR 0104) | A second drawn layer beside the plants. It tore up the far forest at vv001 and vv009 |
| Let soil depth place the rock too | The lidar mask knows better: rank correlation with rock is 0.68 for slope and -0.55 for depth |
| Creep alone, without wash and root strength | "Deep" cells then still held 17% rock (now 8%) |
| An offline data product | A window takes seconds to build and needs no new data to publish |

## Consequences

`stw-geology` now depends on `stw-terrain` for its height pages. Outside the window (about 7.5 km from the camera) and on flats with small banks (height spread under 5 m in 150 m) the shares are 0 and every reader does what it did before. So vv001 and vv009 mountains beyond that keep their old ground.

The constants P0, H0, K and SC are literature orders of magnitude, not fitted to soil pits here.

## What is known and not known

Blind reviews on 2026-12-25 (olympus-air domes and vv014 lower slopes, RTX 4090, commit 089c635e plus a lighter grass colour):

- against the old ground of the same program: 2 of 2 won (air clearly, vv014 narrowly);
- against the first lane's cover pass (ADR 0104, program of 23:39): 0 of 4 won, two rounds.

The reviewers name the reason: the shares are a flat tint with no blade, bush or shadow, so a smooth yellow-green ring remains around the rock. The first lane has grain there. **Recommendation: do not merge this as it stands.** Its usable parts are the depth field and the frayed rock edge.

Not known: GPU cost, behaviour in motion (no flight across a window change), the one-frame upload of 22 MB when the window moves, and the look after the last two changes (tuft grain, thickets left in place).

## How we would know we were wrong

The mean colour of a slope shifts by more than 5% against `STW_SOIL_SHARES=0`, the far forest changes at vv001 or vv009, or edges crawl in motion.
