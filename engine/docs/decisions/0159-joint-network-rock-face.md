# ADR 0159: The Rock Face Is Cut By The Joint Network

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** geology (the rock material)

## Context

At vv014 the rock face looks like clay. Two causes, found by switching parts off in the engine and in a CPU port of the shader:

- The "granular relief" of [ADR 0093](0093-fractured-rock-face.md), two octaves of smooth gradient noise at 3 to 12 pixels, draws soft dents over everything.
- The blocks of 3 to 20 m, which carry the look of the photo (6 m is about 9 pixels there), were bounded by Voronoi cells stretched down the dip. Their clefts never end on each other, no ledge crosses them, and close up they open as black tears.

## Decision

`rock_face` takes its 64, 20, 6 and 1.6 m blocks from the joint network (`joints.slang`, CPU twin `src/joints.rs`): three sets of planes at the measured attitude and spacing, split hierarchically, so a younger joint always ends on an older one. The cells of ADR 0093 keep the blocks of 0.25 m and less, and their 1 m level comes back close up. Loose stones (`stone`) are unchanged.

- Steps between blocks are 1.5 m (20 m blocks), 3.0 m (6 m) and 0.6 m (1.6 m) at most. They turn the normal and cast a shadow from the sun's height.
- A step drawn by shading has no parallax. It fades to a tenth where its block is more than 250 pixels wide, where the `cliffs` geometry can take over.
- Joints stray from their planes by 2 to 7 % of the spacing with the 8 m and 2 m noises. At 12 to 22 % the edges looked like worms from 300 m.
- The smooth noise near the pixel scale becomes flat Voronoi chips, one facet and one tone each.
- `STW_QZ_WEATHERED=2` keeps the cells of ADR 0093 for A/B.

Who draws which scale: terrain-a's pages 16 m and up, this material 6 m and less in height (the 20 m level mostly as joints), `cliffs` the same blocks as geometry within 700 m.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Keep the cells, only drop the smooth noise | The clefts still never end and no ledge crosses a slab |
| Relief walk through the blocks (terrain-b-b2, ADR 0165) | Gives parallax close up, costs hashes per step; can use these same blocks |
| All blocks as geometry (terrain-b-b3, ADR 0177) | Right close up; at 3 km the blocks are 2 to 9 pixels |

## Consequences

- Cost of `geology.material`, p50 on a busy, shared RTX 4090: vv014 0.20 to 0.33 ms (one run), 20 m 0.57 to 0.77 ms (two runs), 300 m 0.39 to 0.63 ms (the quieter of two runs, the other read 1.88). Not timed on the reference machine.
- From 20 m the wide joints of one set read as parallel black stripes. The blind review prefers the old cells there, by a small margin.
- Silhouettes do not move: this is shading. Real edges need `cliffs`, the pages, or ADR 0165 and 0177.
- Changing a spacing, width or activity needs new `GAP_MEAN` and `RATE` tables (the test `far_means_are_measured` prints them).
- The survey mesh has pleats down the slope. They are stronger than the material's own streaks and stay visible from the air.
