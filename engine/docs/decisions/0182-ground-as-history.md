# ADR 0182: The ground between plants is the result of a short history

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** terrain-micro (`soil.detail`), app.surface_resolve, grass (its published tuft grid is read)

## Context

Between 0 and 40 m the ground read as one texture. The soil relief of ADR 0128 has the right parts (stones, clods, crust, straw, damp hollows), but each part sat where its own noise put it, so nothing had a reason to be where it was and everything looked scattered evenly. In photos one square metre has straw piled against stems, gravel in the rills, crust where nobody steps and small annuals in the catch spots.

## Decision

1. For each 2 m cell of the soil's region plane a compute pass runs a small history on 31 mm texels: 20 steps in which water runs off, fine soil creeps and washes from rises into hollows, pebbles move only where water runs deep, straw and husks go with water and wind until a stem, a cobble or shelter holds them, and splash lowers what nothing covers.
2. Inputs: terrain slope (`Terrain::height_at` normal, nodes 2 m apart), stone cover from the soil survey, tuft positions from `grass.emergent` (the grass layer's published grid), cobbles from the soil generator's own lattice.
3. The state is integers and every move is an exchange that both texels compute alike, so nothing is created or lost. The first steps work at strides of 4 and 2 texels. A cell is computed with a rim of 44 texels, exactly as far as anything travels, so neighbours agree on their border to the bit.
4. The result (bed height, pebbles, litter, water, movement, what stands there) replaces the noise patches that steered the soil generator. The generator still draws the stones, straw, crust and clods; the history says where. Straw lies along the edge of its heap. Heaps, husks, long dead stems and small annuals are new draws of the same generator.
5. It is not a layer on top: with the history on the soil keeps the litter share for itself, and the relief ends at 36 m instead of 56 m, inside the tuft grid.

Switch while it is proposed: `STW_GROUND_HISTORY=1`.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Better noise for each patch | What ADR 0128 does; its blind reviews kept saying "too even" |
| Closed forms (litter = distance to stem) | No interaction: no rill behind a stone, no heap between two tufts |
| A long erosion run on a large tile | Needs neighbours' results, so the order of baking would show |
| History on the CPU | Tufts exist only on the GPU |

## Consequences

By arithmetic 75 MB more video memory for the field and 35 MB for the running cells (two buffers of 18 MB), on top of 268 MB for the tiles of ADR 0128. Cells are computed only when new ground comes into range. The tuft grid keeps the tallest tuft of each 0.25 m cell of a grid that moves with the camera in 9 m steps, so where two tufts share a cell a revisit can, rarely, see the other one: until the grass publishes tufts by planet address, the field is a pure function of place only up to that choice.

## How we would know we were wrong

A blind reviewer prefers the noise patches, the mean colour moves by more than 3 % (`history::tests::the_mean_colour_stays`), or a border between cells shows.

## Known and not known (2026-12-25, 01:35)

- Soil lab (level plane, no plants drawn, made-up tufts, fallback loam): blind review preferred the history 3 of 3. **Live engine: it lost.** One modest win (1.2 m, 45 degrees down), two clear losses (owner-ground, walk): the shade at the tuft feet goes and the ground turns into one grey-mauve sheet. No slope and no dry-grass pose has been looked at. It must not be merged as the default.
- Likely cause, not tested: point 5 of the decision. With the history on the soil gives the litter share 0, so the resolve drops the shaded, littered floor the grass draws. Next try: keep that floor and its shade, let the history only say where litter is thick, within about a tuft width of the stems.
- The mean reflectance moved by -2.7 % to +5.8 % over four lab views (green), so the goal of 3 % is not met in two of them.
- `history::tests` are written but have never run: no build slot. Border agreement, determinism and the 3 % mean are therefore unproven.
- "The same bits everywhere" holds for the steps. The start does not have it yet: stem bases and shelter come from float distances in the tuft grid's own moving frame, so neighbours started from different anchors can differ by 1 in 255 at a border (reviewer 3). Tuft roots in integer region units would cure it.
- Before it may become the default (reviewer 3): share the terrain normals between neighbouring cells (768 a frame now while cells load) and measure the CPU time; clear the cells when snow depth or season changes; drop the turning of the terrain normal in `soil.slang` and `soil_shade.slang` as the swarm tip did; land `swarm/soil` first, which this branch contains.
