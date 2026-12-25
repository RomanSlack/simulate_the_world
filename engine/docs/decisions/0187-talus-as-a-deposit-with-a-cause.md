# ADR 0187: Talus is a deposit with a source, a chute, an age and a size law

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** `terrain-micro` (owner), `geology` (rock material: packed weathering, shadow and rock type of loose rock), `apps/stw`

## Context

ADR 0112 supplies loose rock by hashed rockfall walks and draws the blocks as solids. Two faults were left. Between the blocks, and everywhere beyond the distance where blocks are drawn, the ground is terrain's own smooth cream surface, so a fan reads as a dune with specks. And each block has its own random weathering, so a slope has no old and no fresh parts.

## Decision

1. **Cause.** On the level-21 lattice (4.7 m) rock steeper than it can hold releases two fluxes, small stones and blocks. Cells are visited from high to low. Each keeps the share its slope can hold and hands on the rest by its lower neighbours' slopes, sharply in chutes, broadly on the pile. Small stones stop at 35 to 38 degrees, blocks at 17 to 32, so the largest lie at the foot.
2. **Structure.** Fans are convex, so today's flux runs down their flanks: a second value, the reach from the wall, covers the whole apron at 14 to 40 degrees. The field holds cover, coarseness, age and rock type. A cell takes over the release that brought most of its rock, so ages run down the real fall lines in tongues: quiet margins are old, a fifth of the releases are fresh.
3. **No raised ground.** The lidar surface already is the top of the pile. Thickness only decides cover.
4. **No seams.** A solve covers 4 x 4 level-15 tiles. A cell blends the four solves around it with weights that are 0 at their rims.
5. **Size law.** Blocks per volume follow N(>V) ~ V^-0.92, a scar value in the review of Corominas et al. (2017, doi 10.1007/978-3-319-59469-9_4), so area per octave of size falls by 1.7. Taken from search results of that review, not checked in its full text; deposits there are steeper (1.2). The largest size grows from the wall to the foot so that the median b axis is about 0.13 m high up and 0.35 m at the foot, as measured at the Sundial fan (`docs/research/talus-fans.md`, lane scout-talusfans).
6. **Resting.** A block lies with its broad face on the lowest plane that lies over all ground and block samples under it and whose three contacts enclose its middle. It is dropped if that plane is steeper than about 42 degrees.
7. **One world at every distance.** A pass before the solids shades the terrain pixels under the deposit. It rebuilds the stones of four size octaves around the pixel from the same integer addresses, sizes and turns as the solids, with their shadows; smaller ones count as a mean shade.
8. **Weathering** follows age and which way a face looks: fresh, iron, varnish, lichen. The rock type is the source cliff's.

## What is known and what is not (2026-12-25, 01:10)

- **Tested on the CPU:** fines lie higher than blocks on a synthetic wall and apron, the wall stays clean, the result does not depend on order, resting blocks touch within 5 cm.
- **Found by a test and repaired:** the ground returned 0.74 to 0.83 of the light with its stones drawn and 0.97 from afar. The unseen shade is now per pixel and fitted (0.20 + 0.033 / rise); a separate numeric copy (random numbers of its own) gives near to far ratios of 1.004 to 1.018 at the three suns of the test `near_and_far_mean_agree`. The Rust test itself has not run since the repair. Last compiled: this crate and geology at 7fe5eacae, before the repair; the app not since the merge b47aeb0e.
- **Not judged:** no blind pair exists. An early build looked better at the `talus` pose and unchanged on the far fan (author's eye, against a faulty baseline). The apron, the measured sizes and the repaired shade have never been seen in a picture.
- **Not measured:** GPU time (4 octaves x 9 stones per talus pixel) and CPU time of the solve in flight.
- **Off by default** (`STW_DEPOSIT=1` turns it on). Off, loose rock is drawn as in ADR 0112.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| More hashed walks (ADR 0112) | Noise per walk, no age, no streaks, cost grows with cover |
| Raising the ground by the deposit's thickness | The survey already holds the pile |
| Rigid-body piles | Pose depends on order; not yet, could be baked per archetype |
| A blurred talus colour at a distance | No grain and no tongues, and it would not be the same rock as near |

## Consequences

- `terrain_micro.deposit` is a full-screen pass that costs time only on talus pixels, and 32 MB of field on the GPU.
- The alpha of `terrain.color` on loose rock is packed: 3 bits weathering, 3 bits shadow, 2 bits rock type.
- The pass ends 4.3 km from the camera.

## How we would know we were wrong

- A blind reviewer prefers the walks at eye level, or the smooth fan at 1 to 2 km.
- The mean colour of a fan changes with distance by more than a few percent.
- Tongues change where two solves meet.
