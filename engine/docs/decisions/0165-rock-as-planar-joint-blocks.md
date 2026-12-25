# ADR 0165. Rock as walked planar joint blocks

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** geology (rock material), app resolve (reads the same targets as before)

## Context

ADR 0093 draws the rock's blocks into the shading of a smooth surface: Voronoi cells give a tone, a tilt and a closed-form step shadow. The surface itself stays one soft skin. At vv014 the photo's slab is thousands of sharp faces with lit fronts, dark sides and open cracks, and several rounds of tuning turned the cracks into blotches or black tears instead.

## Decision

1. **The rock is a solid made of blocks.** A level is a grid of oblique cells cut by three joint sets: bedding (52.7 degrees toward 340.1), a leaning cleft set down the dip, an oblique cross set. Each joint's position is hashed. Bedding joints end on clefts and cross joints end on both. A cell is solid when its centre lies below the surface plus a hashed offset (own, rib of three, whole column; one column in seven is a cleft).
2. **The pixel walks it.** The view ray goes from cell to cell (at most 10) to the first solid one. The plane it entered through is the face: true flat normal, sharp edge, and a ledge hides what is behind it. A second walk toward the sun (at most 6 cells) gives the shadow.
3. **Three sizes are walked**, 11, 3.7 and 1.2 m, each a third of the last (rounds 1 and 2 walked five, down to 0.14 m; that broke the near view). Cells under a metre are those of ADR 0093, laid on the face that was hit. The next level cuts the face that was hit, addressed from its block's corner and seeded by its hash, with joints turned up to 13 degrees, so no two blocks share one direction.
4. **Below the footprint** (cells of 3 down to 1.2 footprints) a level becomes the mean of its light. The normal is a sum of the three plane normals weighted by face area, which gives in closed form how much of each set the eye sees and how much sun it gets (`rb_mean_light`). The far face therefore still changes with sun and view the way steps do.
5. The palette, stains and grain of ADR 0093 are unchanged and lie on the faces that were hit.
6. Loose stones keep the material of ADR 0093: their faces are in their mesh.
7. On gentle ground (normal within about 25 to 39 degrees of up) the walked sizes fade to a fifth of their strength.
8. Off by default. `STW_ROCK_BLOCKS=1` turns it on.

Code: `layers/geology/shaders/rockblocks.slang`, CPU twin `src/blocks.rs`.

## What is known (round 2, RTX PRO 4500, shared runs, warm 120)

| Pose | Blind verdict, one review each | `geology.material` p50, old to new |
|---|---|---|
| vv014 (3 km) | blocks win, fair | 0.30 to 0.58 ms |
| olympus-air | blocks win, modest | 0.29 to 0.60 ms |
| 300 m | blocks win, slight, "must not ship with its artefacts" | 0.56 to 1.17 ms |
| 20 m | **blocks lose clearly** | 0.83 to 1.24 ms |

- **Tone spread on the vv014 slab** (box 1290,420 to 1530,680, trees included, display luma): photo 55.1, old 41.0, blocks 39.2. On bare rock (1330,440 to 1510,640, SD of ln luma per pixel): photo 0.387, old 0.219, blocks 0.234. The walk gives edges; it does not give the photo's contrast.
- **Faults seen:** level black slots on the left face at vv014, rows of equal boxes on gentle ground, long clefts of the terrain weakened, striped step sides and square-cut lichen at 20 m.
- **Cost** is 1.5 to 2.1 times the old pass, over the limit set at the end of this record.

**Round 3 is written but not proven.** It changes items 3, 6 and 7 above and stands the cross joints nearly upright (against the level slots). The staircase test now runs at the shader's own limit of 10 steps and lets 0.5 % of rays find no block (round 2 had 1 in 20,000). The shader compiles (slangc); it has not been built into the app, rendered, tested on the CPU or timed. Round 2 is commit 14723848c.

## Alternatives considered

| Option | Why not |
|---|---|
| More tuning of the shading model (ADR 0093) | Edges have no depth, so faces cannot hide or shade each other |
| Marching a height function | Many small steps, and it blurs exactly the edges that matter; cells are exact in a few steps |
| Geometry for every block (lane cliffs) | Right near by; at 3 km the blocks are 1 to 10 pixels |

## Consequences

- The terrain's silhouette, depth and shadow map do not change. The largest level moves the face by 3 m (rms) on a bedding slab and up to 5.7 m on faces oblique to all joints (mean within 0.94 m of the surface in round 1), and the skyline does not show it.
- Large floats lose the block walk its millimetres, so the lattice restarts every 8192 m around the summit; one straight joint runs there.
- Each pixel uses its own tangent plane for the first level, so the first level's edges bend slightly where the terrain curves.
- `joint_net` (port-rock, e762fd250) is another set of joint planes. This lattice is not aligned with it; one of the two has to give way before both are drawn.
- Pages with their own blocks of 8 m and more (ADR 0092) would show both.

## How we would know we were wrong

Blind reviews at vv014, olympus-air and one near pose prefer ADR 0093; the mean height or light of the walked blocks leaves the smooth surface's (tests in `src/blocks.rs`); blocks shimmer in motion; or the material pass costs more than 1.5 times the old one.

## Files only on a pod

Raw frames and timing logs of rounds 1 and 2: pod 8, `/root/raw/terrain-b-b2/` (`base`, `b1`, `b2`). `tools/remote bench/rock_blocks_go.sh ROUND "vv014 near air mid" base` makes them again from the commit that is checked out.
