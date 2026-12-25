# ADR 0350: Landforms below the survey live in generated height pages

**Status:** Proposed
**Date:** 2026-12-25
**Affects:** `terrain` (page store, new `landforms` module); read by lighting-gi, grass, shrubs, trees, terrain-micro, flowers, water-lakes, water-rivers, wind, flight-camera through their existing calls

## Context

The height pages (v4) hold measured lidar down to level 23 (1.1 m cells) on about 2,600 km2 and Copernicus GLO-30 on level 19 (17 m cells, true resolution about 30 m) on about 100,000 km2 around it. Outside the lidar everything finer than level 19 is isotropic gradient noise scaled by slope. The `form-*` lanes write generators for real landforms between 32 m and 2 m: a raw height and a weight from a `Site` (slope, curvature, drainage area, ground).

The height has many readers: cluster mesh and vertex normals (`cs_generate`), normal tiles (`fs_bake`), the horizon and near sun march (lighting-gi, reads the same pages), and `height_at` on the CPU for grass, shrubs, conifers, flowers, talus and blocks, lakes and rivers, runoff, snow, wind and the camera's ground. A form that only some of them see gives floating or buried plants.

## Decision

1. The relief is written into ordinary height pages at levels 19 to 23. `PageStore` looks in the generated set first, then in the measured one. No reader changes, and CPU and GPU agree because they read the same u16 samples.
2. Generated pages exist only where no page finer than level 19 is measured. The lidar is never overlaid, so its relief is not counted twice.
3. `landforms::blend` sums `weight x raw` over the generators and divides by the sum of weights where that passes 1. Along channels the height is bent so that no form dams the water (`falling::keep_falling`). The mean is taken out once per level-18 cell, after the blend, by a smooth spline and never by the bump in `site.rs`, which adds 30% false power at 16 to 32 m (band-30-10 `9bec49292`; real relief keeps all its power at 8 to 32 m under the spline). The share of ground without a landform keeps today's noise octaves, so with no generator the pages hold the surface drawn today. Those octaves have a mean of their own: in the test region the mean of a level-18 cell is up to 0.58 m off the data at level 23 today.
4. Generators stay in Rust. There is no Slang port: nothing on the GPU would call it.
5. Switch: `STW_LANDFORMS` unset or 0 is off, 1 loads `$STW_DATA/derived/terrain/landforms`, a path loads that set. Off, and no form is recommended as default yet. Before one may be on: (a) a number check in which real relief clearly beats noise of the same strength (check-forms `73a98ea18`: longest connected hollow and local grain at 4 m on 256 m windows; it still needs bands per landform and fresh windows); (b) noise with the measured strength of each kind of ground is the baseline, and the form beats it in that check and in a blind look. Order: moraines and ribs first, less combing down the fall second.
6. For now `terrain-landforms LAT LON N OUT` writes a square ahead of time. The same page function can run in the page loader later (see Consequences).

## Alternatives considered

| Option | Why not (or why later) |
|---|---|
| Octaves in `cs_generate` | Reaches the mesh and its vertex normals only. The normal tiles, the sun march and every CPU reader need their own copy, each a Slang or Rust twin of each generator to keep in step. The mean of a cell costs 64 more calls per vertex unless it is cached. |
| Displacement in the material pass | Shading only: silhouettes, shadows and plants would not see it. |
| Overlay on the lidar too | Doubles relief that was measured. Below 2 m, which the lidar pages do not hold, is the band lanes' work. |

## Open: how forms are combined

Today's rule is `sum(w raw) / max(1, sum w)`. The suspicion, not proven, is that it averages the relief away: the weights of 28 forms sum to 2 to 4 almost everywhere, near-silent forms take part of the share, and the noise is removed at the same time. With the survey hidden (form-port-water, 12 windows, factor off the lidar from Copernicus) the coarse surface scores 3.50, landforms 2.25 and today's noise 1.68, and the forms reach only 0.25 to 0.5 of the real slope and curvature.

The test that would settle it: the same forms, places and weights with only the rule changed, chosen on `fit` squares and then run once on the 12 windows. If slope and curvature do not rise clearly towards the lidar's, the forms themselves are too weak and the rule is not the cause. Candidates:

- a stack, `w * raw + (1 - w) * the rest`, specific forms first (form-landslides; form-place has it as `shares.rs`);
- `sum(w raw) / max(1, sqrt(sum w^2))`, which keeps the strength of independent reliefs (form-nivation, derived, not run).

## Open: the coarse surface itself (for the owner, not decided)

One correction of the 30 m heights outside the lidar before any form: minus 112 m2 times the Laplacian, at most 2 m, only over 13 degrees. On 9 test windows crests go from -1.40 to -0.15 m and hollows from +1.68 to +0.57 m, but the total error is only 3 to 15% smaller, and there is no picture yet (band-30-10, `docs/research/bands/0350-question-cell-means.md`). Fault scarps ask for the same place in the order: form-faults wants them added to the coarse surface, because taking the cell mean out moves the ground beside a tall scarp by about 1 m.

## Consequences

- Frame cost: no added GPU pass. More pages are resident near the ground outside the lidar, as inside it today.
- Level 23 cells are 1.1 m: relief shorter than 2.2 m is averaged out of the pages.
- Disk: about 3.2 MB per level-19 page of ground (341 pages of 9.2 KB for levels 19 to 23, plus directory entries, estimate from the format). The whole level-19 area would need about 250 GB, so writing ahead of time suits chosen places only. Coverage everywhere needs the page function in the loader threads, with an answer for the CPU queries that need a page at once.
- The set must be rebuilt when the measured pages, the seed or a generator changes.

## How we would know we were wrong

`tests/landforms.rs` fails: the surface moves without generators, a level-18 cell's mean moves, or page borders do not join. Plants float or sink on generated ground in the app. Or a blind critic prefers the noise.
