# ADR 0027: Rock relief as a terrain displacement hook

**Status:** Proposed
**Date:** 2026-12-12
**Review:** renumbered from 0026 (forest1 holds 0026). The lead accepted part 2 in principle on 2026-12-12 (silhouettes and ledge shadows need it); terrain owns the generate side and reviews the hook, its budget and its pop gates before it is built. Formal acceptance stays with a human.
**Affects:** terrain, geology, materials (quartzite), terrain-micro (boundary)

## Context

The lead's review of gallery 1061 (2026-12-12): at 0.3 to 3 km the Olympus west face reads as smooth rounded humps, not as stepped quartzite. A quartzite cliff is a staircase: near-vertical joint faces broken by bedding ledges. What makes it read as rock is the shading of that staircase (sunlit treads, shadowed risers) and the shadows the ledges cast.

What terrain exposes today (`layers/terrain/shaders/terrain.slang`, `cs_generate`):

- heights are the lidar data part (Catmull-Rom over the page, 1.2 m at level 23 on Olympus) plus zero-mean refinement octaves below the data level, with the amplitude scaled by slope;
- clusters are selected at about 4 px per cell (`SelectParams::target_px`), so at 1 km (about 1 m per pixel at fov 60) the drawn cells are about 4 m, and at 3 km about 12 m;
- there is no hook for another layer's displacement. The README lists "`terrain-micro` zero-mean displacement field and `geology`/`soil` roughness parameters (contract change via ADR when they exist)" as a later input, and open question 5 ("cliffs and overhangs: who owns cliff geometry") is unanswered.

So from 0.3 to 3 km, 1.5 m beds are below the mesh and only normals can show them. 12 m bed packages are 1 to 3 cells, which geometry can carry. The lidar is a bare-earth DTM and is smoothed at its 1.2 m posting, which is why the faces look rounded.

## Decision

Two parts, staged.

1. **Normals now (geology-0001, inside geology and materials).** `quartzite_eval` returns `n_macro`, the staircase normal. Treads lie on the bedding plane; risers are joint faces: near vertical, turned up to plus or minus 25 deg per joint block, and leaning back up to 2 x 0.05 rad for beds and 2 x 0.1 rad for packages. The riser share of the drawn plane is sin^2(slope), so the area-weighted normal is the drawn surface's normal. There are two nested scales, the 12 m packages and the 1.5 m beds inside them, each faded by footprint (ADR 0010) and antialiased over the footprint at the step edges. The phases come from the same planet-fixed bed and joint planes as the albedo. Confined to rock cover on quartzite; no contract change.

2. **Geometry later (needs this ADR accepted).** terrain adds one published hook to `cs_generate`: `h += geology_relief(point, level, morph)`, owned and implemented by geology (Slang, included by terrain like `rock_unmix`):
   - the height of the same staircase: a zero-mean sawtooth per step (riser and tread from the drawn slope, as in part 1), so every cell's mean height is unchanged (rule 4);
   - only octaves whose step is at least two vertex spacings at the cluster's level, with the last octave following terrain's morph factor, so there is no popping;
   - weighted by the rock cover's cell fraction f, bilinear between cells, so it is confined to rock and fades to zero at the rock edge;
   - geology's rock field tables are bound to `terrain.generate` (read only, about 35 MB on the Olympus box);
   - the normals in part 1 then use the displaced mesh as their base and drop the octaves the mesh carries.
   A height field cannot hold vertical risers or overhangs. At 4 px per cell the riser becomes the steepest slope one cell can draw. True overhangs stay with terrain open question 5.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Displacement in terrain-micro | terrain-micro draws discrete objects on top of the ground; bed steps are part of the ground surface, and terrain's README proposes that terrain owns the continuous height field |
| Parallax occlusion mapping in the resolve | Moves the shading, not the depth; shadows and silhouettes stay smooth, and it is costly at grazing angles |
| Bake steps into the height pages offline | Ties a procedural, footprint-dependent field to one data level; breaks "procedural detail on top of data" and costs disk |
| Normals only, forever | No silhouettes or cast shadows under ledges, which carry much of the look at 0.3 to 1 km |

## Consequences

- Part 1 costs a few ALU ops per rock pixel in `geology.rock_material`, already inside the geology timing group.
- Part 2 adds the rock field reads to `terrain.generate` (per vertex on rock clusters only) and couples terrain to geology through one function. terrain's budget table needs the cost measured.
- light.sun_vis then sees the ledges, so cast shadows under ledges come for free where it traces the mesh.

## How we would know we were wrong

- vv014: the rock's p95/p5 shading contrast and high-pass texture do not move toward the photo (33.5 and 0.187) with part 1, and the west-face stills still read as rounded.
- Part 2: `terrain/pop_px_p99` or `dive/terrain_px_error_p95` regress beyond their gates, or terrain.generate exceeds its slice.
