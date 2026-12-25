# ADR 0190: Great walls are a surface of their own, meshed in the wall's frame

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** `terrain-micro` (owner), `terrain` (its colour, normal and depth targets), `geology` (rock material), `apps/stw`

## Context

Terrain is a height field: one surface per point of the map. On a wall its samples are stretched two to four times, a ledge is a ramp, and a roof cannot exist. ADR 0127 (lane `cliffs`) answers with separate blocks between joints. That is strong at arm's length, but it stops at 700 m, and from the lake Sundial stands about a kilometre away. This is the rival method: one closed surface that also carries the wall at a distance.

## Decision

1. **Where.** Tiles of the planet lattice, levels 17 to 20 (76 to 9.5 m, 32 quads a side), wherever the ground's lie over about 5 m is steeper than 46 degrees on rock. The wall is complete at 53 degrees. `layers/terrain-micro/src/wall.rs`.
2. **Frame.** Each vertex starts on the terrain (its level 22 surface at every level of detail) and moves outwards along a nearly level direction. Because the push is level and not vertical, a step between two beds is a real roof or ledge.
3. **Shape.** The push is a function of the point's place in the bedding frame, with three sizes of bed (about 13, 3.6 and 1.1 m) and two sets of joints. Hard beds stand out with upright faces, weak ones recede, some great joints open into chimneys, and joints lean differently in each bed. Limit: 6 m.
4. **Edges.** A vertex within half a step of a bed plane or joint moves onto it, on its own side, so an edge is a line on any grid. Beds thinner than the grid can show fade out.
5. **Borders.** Where the ground is no wall the mesh lies 0.9 m under the terrain, so the border is where the two surfaces cross. Neighbours of one level share their rim vertices; between levels a skirt covers the step. The terrain stays underneath and closes everything else.
6. **Light.** Each vertex stores its horizon in eight directions around the outward one. The shader reads from it the sun and the sky that pass the wall's own roofs and buttresses, at every distance. Near the eye the wall is also drawn into the loose rock's sun map.
7. **Material.** Pixels are stones for `geology.rock` (alpha 2/3 in `terrain.normal`). `terrain.color` alpha is 128 + sky (0 to 7) x 16 + sun (0 to 3) x 4 + weathering (0 to 3). Loose rock keeps 0 to 127. Ledges give up most of their rock cover to soil and plants.

## What is known on 2026-12-25

- Tested on ideal slopes, on the CPU: closed rims, the same mesh for the same address, the 6 m limit, roofs and ledges on a 65 degree plane.
- Not known: how it looks, what it costs, whether it beats ADR 0127. No picture was made. The streaming code after the first review has not been compiled.
- Off unless `STW_WALLS=1`. Its alpha packing excludes ADR 0127 in the same build.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Blocks between joints (ADR 0127) | Truer cracks and corners close up, but ends at 700 m. The two could be joined: blocks near, this surface beyond |
| One flat frame per patch | Patches with different frames do not meet at corners. A push that depends on the place alone needs no seam |
| Signed distance field, meshed per tile | Real caves, at far more samples per tile |

## Known limits

- The bed attitude at Lake Blanche (24 degrees toward 50) is read by eye from two photos, to about 10 degrees. Olympus uses the lidar value.
- One surface per point of the wall: a roof goes as deep as the step between two beds, a crack does not go behind a block.
- Walking and collision use the terrain. Trees and shrubs stand on the terrain and can be up to 6 m inside the wall.
- A change of tile level is a step, not a morph.

## How we would know we were wrong

- A blind reviewer prefers the wall without it, or with ADR 0127, at 20 m or at 1 km.
- Tiles visibly pop on approach.
- The pass costs more than its slice on the reference machine.
