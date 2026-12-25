# ADR 0111: Skip work that cannot change the picture

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** clouds, grass, trees-broadleaf, app (timing runs)

## Context

The frame is near its 10 ms budget and many layers add cost at once. Half-rate shading and coarser steps save more, but each needs its own visual proof. Some passes also did work whose result was always thrown away.

## Decision

1. **A bound comes before a fetch.** Noise is bounded (cloud noise: 128 / 106 of its amplitude per octave), so a sum of octaves stops once the remaining ones cannot lift it above the lowest value that still matters. The caller passes that value (`cl_cover_excess`, `floor_`). A caller that changes its thresholds must keep the floor below the lowest useful one: -0.75 for the cold deck, -0.12 for the high sheet, -0.25 for cumulus.
2. **Light only what is hit.** The cloud march evaluates a column's sun and sky light at its first lit sample, not at each column fetch.
3. **A shadow map holds casters whose shadow can be seen.** The trees' sun map is read at visible points only, so a tree is drawn into it if its bounding sphere, swept down the sun ray through the map's 1024 m of depth, can reach the view frustum. A new reader of the map at points outside the view must remove this test.
4. **Strips are indexed.** Grass blades share the two vertices of each level. A blade vertex may depend on its level (`seg + cs.y`), never on the segment alone.
5. **Timing runs hold the exclusive GPU lock only while they are measured.** With `STW_GATE` set, `stw` loads and warms up, waits idle, and draws its last 400 frames when told to (`bench/swarm_perf.sh`).

## Evidence

L40S, exclusive lock, 1920x1080, all layers, gpu total p50 before and after: owner 6.90 and 6.31 ms, valley-trees 6.26 and 5.78, vv014 9.19 and 7.87, olympus-air 9.60 and 8.95. Not measured on the RTX 4070 SUPER.

After merging grass and valley-trees (2dfc6989 against 5c5bb9d5): owner 8.01 and 7.21 ms, vv014 9.31 and 7.95, olympus-air 9.55 and 8.99.

Images at fixed exposure differ as much as two runs of the same build at owner, owner-ground, valley-trees, vv014 and four headings at low sun (mean 0.12 to 0.54 of 255). At olympus-air the mean was 0.027 against 0.014 for the repeat. A blind review of the owner view was a tie. Only stills were compared.

Two runs of one build can differ by about 2% on all ground, because the clouds' sky-light ratio is read back a frame earlier or later. Repeat both builds before calling a flat tone shift a change.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| March the far clouds for one pixel in four (`far_interleave` 4) | Later: it changes the picture and depends on the reconstruction the clouds lane is rewriting (ADR 0098) |
| Fewer sun samples per lit cloud sample | Changes the lighting. Without any, the owner view saves 1.1 ms |
| Lower tree detail in the sun map | Changes the shadows' edges |

## Consequences

No setting and no visual change. The bounds are now part of the cloud thresholds, and point 3 ties the tree sun map to the view.

## How we would know we were wrong

A cloud edge, a grass blade or a tree shadow that appears only when the bound is removed, or a shadow that pops in while the camera turns. `bench/swarm_ab.sh` compares two builds at the same poses.
