# ADR 0127: Rock walls are the blocks between their joints, drawn as cut solids

**Status:** Proposed
**Date:** 2026-12-24
**Affects:** `terrain-micro` (owner), `terrain` (its colour, normal and depth targets), `geology` (rock material, joint network), `apps/stw`

## Context

Terrain is a height field: one surface per point. On a wall its 1 m samples are stretched, a ledge is a ramp, and an overhang, a corner or an open crack cannot exist. ADR 0093 draws joints and steps on it, which holds from about 100 m. At the foot of a wall it reads as paint on melted wax.

## Decision

1. **A wall is what is left of a fracture network.** Two joint sets and the beds split space, coarse to fine, into boxes that fill it exactly: the integer walk of scout-fracture's `joints.rs` (levels 64x128x32, 20x40x8, 6x9x2.5 and 1.6x2.4x0.7 m, same cell sizes and constants, measured attitude: beds 52.7 toward 340.1; the walk starts from another key than the drawn joints and the lean differs, so block edges do not yet lie on the cracks drawn on the terrain, see "Open"). `layers/terrain-micro/src/cliff.rs`.
2. **Which blocks are there.** A block exists if its middle lies under the terrain raised by a hashed amount that adds up over the blocks it is part of (0 to 2.6 m). Whole masses stand proud or are missing: ledges, roofs, corners, chimneys and cracks are the outline of the rest. Most amounts are small, so most faces are nearly flush and a few blocks stand out or lie back. A 6 to 9 m mass must reach into the ground, a block longer than 2.4 m needs rock under both ends, and none sticks up over a crest. Only quartzite: the joints were measured there. The raise turns negative off the walls (gentler than about 45 to 55 degrees, or no rock), so blocks sink away there.
3. **Shape.** Each box is skewed, by an amount hashed per 6 to 9 m mass, so joints do not meet at right angles; in half of the masses every other joint of a set is missing, which merges blocks into longer ones. It is then cut by one plane shared by its 6 to 9 m mass (the weathered face, on a joint plane where one lies close to the wall) and by 8 hashed planes (4 edges, 2 corners, 2 spalls). A grid vertex slides along the ray from an inner point to the nearest plane, so every level of detail lies on the same solid. The pixel finds the plane it is on, so edges stay sharp on a coarse grid. Etched thin beds, 0.5 and 0.12 m roughness and a 32 and 8 m bend of the planes are added on top.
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
- Block edges and drawn cracks are two different nets. Lane port-rock measured a median distance of 2.86 m between a mass's side and the nearest drawn joint, as good as random (2.84 m), and wrote the exact planes in `layers/geology/src/joint_net.rs` (branch swarm/port-rock, e762fd250). Blocks should be cut from those planes.
- Below about 2,280 m ADR 0120 covers slopes up to 32 degrees with brush. `Cliff::wall` does not know that line, so rows of blocks lie in the brush of the lower ribs. Seen and measured by mh-3 (bundle-cliffs ac84e0964, poses lowrib and canyon): blocks replace 1.2 to 1.3% of the picture's green pixels, about half of them green even without ADR 0120, so the rock share ramp (full wall from a share of 0.12) is a second suspect. This holds up the merge.
- Sides of near blocks show a dotted pattern, probably the sun map shadowing its own caster (not investigated).
