# ADR 0127: Rock walls are the blocks between their joints, drawn as cut solids

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** `terrain-micro` (owner), `terrain` (its colour, normal and depth targets), `geology` (rock material, joint network), `apps/stw`

## Context

Terrain is a height field: one surface per point. On a wall its 1 m samples are stretched, a ledge is a ramp, and an overhang, a corner or an open crack cannot exist. ADR 0093 draws joints and steps on it, which holds from about 100 m. At the foot of a wall it reads as paint on melted wax.

## Decision

1. **A wall is what is left of a fracture network.** Two joint sets and the beds split space, coarse to fine, into blocks that fill it exactly: geology's joint network, the same one the rock material draws (levels 64x128x32, 20x40x8, 6x9x2.5 and 1.6x2.4x0.7 m, measured attitude: beds 52.7 toward 340.1). `geology/src/blocks.rs` gives its blocks and where each point of a block lies in the ground; `terrain-micro/src/cliff.rs` decides which are there. (Until 2026-12-25 cliffs walked a tree of its own that shared no block with the drawn one.)
2. **Which blocks are there.** A block exists if its middle lies under the terrain raised by a hashed amount that adds up over the blocks it is part of (0 to 2.6 m). Where the terrain pages already hold the 64 and 20 m blocks (`rock1` page sets, terrain ADR 0092), those two levels add nothing. Whole masses stand proud or are missing: ledges, roofs, corners, chimneys and cracks are the outline of the rest. Most amounts are small, so most faces are nearly flush and a few blocks stand out or lie back. A 6 to 9 m mass must reach into the ground, a block longer than 2.4 m needs rock under both ends, and none sticks up over a crest. Only quartzite: the joints were measured there. The raise turns negative off the walls (gentler than about 45 to 55 degrees, or no rock), so blocks sink away there.
3. **Shape.** A block carries a grid of up to 66 points that says where it lies in the ground, along the lean, bow, stray and bend of its joints. A block longer than 2.4 m is drawn in pieces; where they meet there is no joint, so no gap, rounding or chip shows. It is cut by one plane shared by its 6 to 9 m mass (the weathered face, on a joint plane where one lies close to the wall) and by 8 hashed planes (4 edges, 2 corners, 2 spalls). A grid vertex slides along the ray from an inner point to the nearest plane, so every level of detail lies on the same solid. The pixel finds the plane it is on, so edges stay sharp on a coarse grid. Etched thin beds, and 0.5 and 0.12 m roughness are added on top.
4. **The terrain stays underneath** and closes every gap. With distance the blocks sink into it between 55% and 95% of the range where a 2 m block covers 4 pixels (700 m at most); ADR 0093 carries the look from there with the same frame and palette.
5. **Drawing.** Tiles of about 19 m are built on worker threads and uploaded once; blocks are culled one by one on all cores (smaller than 1.5 pixels: not drawn) and drawn instanced at 6 grid sizes (40 to 1 quads per edge) into terrain's targets before the depth copy, and into the loose rock's sun depth map.
6. **Material.** Alpha 2/3 in `terrain.normal` marks a stone (ADR 0093, 0112). `terrain.color` alpha is 128 + 8 x sky seen between the blocks (0 to 15) + the face's past (0 to 7: fresh break, grey, iron stain, varnish, lichen crust); loose rock uses 0 to 127. Three masses in seven have one coating of their own, the others change with the wall over a few metres; scars and bites out of the edges are fresh, and dark streaks run down steep faces. The big drawn facets of ADR 0093 are off on these blocks, the small ones at 40%.
7. **Plants.** Within 45 m, some blocks carry a grass tuft or a cushion plant, rooted in the crack at the upper edge of their outer face.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Displaced wall patches | Still one surface per point of the patch: no undercut deeper than the patch normal allows, seams where patches meet at corners |
| Local signed distance field, meshed per tile | Real caves and rounded rock are possible, but joints are planes: at 5 cm cells a 19 m tile needs 50 M samples, and sharp edges need dual contouring. Right for limestone caves, not for quartzite |
| Ray-marched joints in the terrain pixel | No silhouette, no shadow on plants, cost grows with the depth of the relief |

## Consequences

- True overhangs, corners and cracks with depth and shadows; loose rock, grass and trees meet them through depth.
- Only the pass's own small plants root on blocks. Shrubs, trees and loose rock still stand on the terrain: one on a wall can stand up to 2.6 m inside a block and is hidden.
- Collision and walking use the terrain. Blocks within 0.6 m of the eye are not drawn.
- Block shadows reach as far as the loose rock's sun map: +-20 m at eye level.

## How we would know we were wrong

- A blind reviewer prefers the wall without blocks at 2 m, 20 m or 1 km.
- Blocks visibly slide or pop on approach between 300 and 700 m.
- The pass costs more than its slice (layer README) at the wall-foot poses on the reference machine.

## Open (2026-12-25)

- The first test above fails today: blind reviewers prefer the blocks at 50 to 700 m, and the plain wall at 1 to 30 m. Close up, a few boxes several metres wide stand on the wall instead of growing out of it.
- Block edges and drawn cracks are one net since `geology/src/blocks.rs` (before: a median of 2.86 m apart, as good as random, measured by lane port-rock). The goal of 5 cm at 1,000 random edges on real slopes is not met everywhere: 39 of 1,000 edges are farther off, 23 of them more than 10 cm (`terrain-micro/tests/joint_union.rs`). Probably the 66 grid points of a block are too few where the joints bend most.
- Cutting blocks to the network is slow: 82 to 91 ms a tile on a loaded pod, and the view from 120 m wants 4,134 tiles, of which the pool of 8,192 pages (243 MB) holds 2,560. GPU p50 of the pass on an RTX PRO 4500 (shared, indicative): 2.11 ms at 20 m, 1.89 at 120 m, 0.46 at 300 m, 0.003 at vv014.
- Blocks repeat one bed thickness over a whole peak and stand as straight planks with black slots at 20 m (blind critic).
- Below about 2,280 m ADR 0120 covers slopes up to 32 degrees with brush. `Cliff::wall` does not know that line, so rows of blocks lie in the brush of the lower ribs. Seen and measured by mh-3 (bundle-cliffs ac84e0964, poses lowrib and canyon): blocks replace 1.2 to 1.3% of the picture's green pixels, about half of them green even without ADR 0120, so the rock share ramp (full wall from a share of 0.12) is a second suspect. This holds up the merge.
- Sides of near blocks show a dotted pattern, probably the sun map shadowing its own caster (not investigated).
