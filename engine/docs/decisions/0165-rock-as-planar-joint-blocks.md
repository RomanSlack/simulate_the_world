# ADR 0165. Rock as walked planar joint blocks

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** geology (rock material), app resolve (reads the same targets as before)

## Context

ADR 0093 draws the rock's blocks into the shading of a smooth surface: Voronoi cells give a tone, a tilt and a closed-form step shadow. The surface itself stays one soft skin. At vv014 the photo's slab is thousands of sharp faces with lit fronts, dark sides and open cracks, and several rounds of tuning turned the cracks into blotches or black tears instead.

## Decision

1. **The rock is a solid made of blocks.** A level is a grid of oblique cells cut by three joint sets: bedding (52.7 degrees toward 340.1), a leaning cleft set down the dip, an oblique cross set. Each joint's position is hashed. Bedding joints end on clefts and cross joints end on both. A cell is solid when its centre lies below the surface plus a hashed offset (own, rib of three, whole column; one column in seven is a cleft).
2. **The pixel walks it.** The view ray goes from cell to cell (at most 10) to the first solid one. The plane it entered through is the face: true flat normal, sharp edge, and a ledge hides what is behind it. A second walk toward the sun (at most 6 cells) gives the shadow.
3. **Five sizes**, 11 m to 0.14 m, each a third of the last. The next level cuts the face that was hit, addressed from its block's corner and seeded by its hash, with joints turned up to 13 degrees, so no two blocks share one direction.
4. **Below the footprint** (cells of 3 down to 1.2 footprints) a level becomes the mean of its light. The normal is a sum of the three plane normals weighted by face area, which gives in closed form how much of each set the eye sees and how much sun it gets (`rb_mean_light`). The far face therefore still changes with sun and view the way steps do.
5. The palette, stains and grain of ADR 0093 are unchanged and lie on the faces that were hit.
6. Loose stones and drawn wall blocks start at the 1.2 m level.

Code: `layers/geology/shaders/rockblocks.slang`, CPU twin `src/blocks.rs`.

## Alternatives considered

| Option | Why not |
|---|---|
| More tuning of the shading model (ADR 0093) | Edges have no depth, so faces cannot hide or shade each other |
| Marching a height function | Many small steps, and it blurs exactly the edges that matter; cells are exact in a few steps |
| Geometry for every block (lane cliffs) | Right near by; at 3 km the blocks are 1 to 10 pixels |

## Consequences

- The terrain's silhouette, depth and shadow map do not change. The largest level moves the face by 3 m (rms) on a bedding slab and up to 5.7 m on faces oblique to all joints (mean within 0.8 m of the surface), and the skyline does not show it.
- Large floats lose the block walk its millimetres, so the lattice restarts every 8192 m around the summit; one straight joint runs there.
- Each pixel uses its own tangent plane for the first level, so the first level's edges bend slightly where the terrain curves.
- Pages with their own blocks of 8 m and more (ADR 0092) would show both.

## How we would know we were wrong

Blind reviews at vv014, olympus-air and one near pose prefer ADR 0093; the mean height or light of the walked blocks leaves the smooth surface's (tests in `src/blocks.rs`); blocks shimmer in motion; or the material pass costs more than 1.5 times the old one.
