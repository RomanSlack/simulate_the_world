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

2. **Geometry below the data level (shape agreed with terrain on 2026-12-12).** terrain calls one geology function in `cs_generate`, owned and implemented by geology:
   `float3 geology_relief(LatticePoint p, uint V, uint P, float finest_m, out float3 last)`
   - returns (h, dI, dJ) summed over the octaves w = 33 - V .. 32 - P, i.e. only **below the data level** (V > P). Analytic derivatives are per lattice unit; terrain scales them by `step`. `last` is the finest octave (w = 33 - V) alone, so that terrain's parent surface hc drops it like its own refinement octaves. Octaves are chosen by level only, never by footprint, so it is deterministic and pop-free under terrain's per-vertex morph;
   - on rock it **replaces** terrain's slope-scaled refinement octaves, it does not add to them: `h += (1 - f) * terrain_octaves + f * geology_octaves`, with f the rock fraction (one bilinear fetch per vertex). The per-octave RMS stays on research 05's steep-terrain curve (A0 0.047 m at 1.41 m, beta 1.07): the shape becomes a staircase, the energy per octave does not, so terrain/spectrum_slope_err holds;
   - each octave is a zero-mean staircase from the bed and joint planes (phases from integer hashes, rule 3). Every riser is smoothed over at least one vertex spacing of its octave: C0 height with continuous analytic derivatives, no aliasing;
   - a CPU twin in f64 Rust (a small no-GPU crate, so stw-terrain can call it from `height_at` and the bench's node_hash without depending on render-core);
   - terrain owns the call, the morph, the per-job "page has rock" flag (non-rock clusters pay nothing) and the bounds: page_bounds and h_min/h_max include f x the maximum amplitude over the octaves;
   - the 12 m packages and anything else above the 1.2 m posting are **not** in this hook: the lidar measured that band, and invented height there would fail terrain/lidar_rmse_m. Whether the lidar holds the ledges is checked with a hillshade of the 1 m west-face data; a data-level correction, if one is ever needed, is a separate ADR. Checked 2026-12-12 (gallery 1105, `layers/geology/tools/hillshade_pages.py`): the ledges and ribs are in the 1 m DTM and in terrain's level 23 pages at 3 to 20 m, so no data-level correction is needed. What hides them at range is shading at the drawn mesh level: the 3 to 15 m band keeps 0.77 of its hillshade contrast at level 21 and 0.35 at level 19. Per-pixel normals from the finest resident data under the mesh are terrain's item, outside this hook.
   A height field cannot hold vertical risers or overhangs. True overhangs stay with terrain open question 5.
   Budget: at most +0.02 ms p99 on terrain.generate on dive-orbit-to-grass's 447 m/s segment and +0.05 ms on dive-orbit-to-summit (A/B interleaved). Gates: terrain/lidar_rmse_m, spectrum_slope_err, normal_err_deg <= 0.5 (CPU twin vs GPU), README guarantee 4 (node vs children: mean height within 1% of the cell, mean normal within 1 deg; a new test), pop_px_p99, dive/terrain_px_error_p95, crack_px_max 0, determinism, frame budget A/B. node_hash expectations change and are updated only with the lead's sign-off.

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Displacement in terrain-micro | terrain-micro draws discrete objects on top of the ground; bed steps are part of the ground surface, and terrain's README proposes that terrain owns the continuous height field |
| Parallax occlusion mapping in the resolve | Moves the shading, not the depth; shadows and silhouettes stay smooth, and it is costly at grazing angles |
| Bake steps into the height pages offline | Ties a procedural, footprint-dependent field to one data level; breaks "procedural detail on top of data" and costs disk |
| Normals only, forever | No silhouettes or cast shadows under ledges, which carry much of the look at 0.3 to 1 km |

## Consequences

- Part 1 costs a few ALU ops per rock pixel in `geology.rock_material`, already inside the geology timing group.
- Part 2 adds one rock-fraction fetch and at most 9 octaves of ALU per vertex to `terrain.generate` on rock clusters only, and couples terrain to geology through one function and its CPU twin. terrain's budget table needs the cost measured.
- terrain.normal (ADR 0028) carries the relief's analytic derivatives, so the resolve, terrain-micro and materials see them. light.sun_vis then sees the ledges, so cast shadows under ledges come for free where it traces the mesh.

## How we would know we were wrong

- vv014: the rock's p95/p5 shading contrast and high-pass texture do not move toward the photo (33.5 and 0.187) with part 1, and the west-face stills still read as rounded.
- Part 2: `terrain/pop_px_p99` or `dive/terrain_px_error_p95` regress beyond their gates, or terrain.generate exceeds its slice.
